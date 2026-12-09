//! The bytecode instruction decoder shared by tools and the VM (#306).
//!
//! It checks the encoding only: a known opcode, operands that are present,
//! jumps that land inside the chunk, and exact encoding discriminants (handler
//! clause flags, capture sources). It does not resolve constants, slots,
//! functions or effects: a decoded chunk is not a verified one.

use std::fmt;

use crate::chunk::Chunk;
use crate::op::{
    HANDLER_CLAUSE_PROVIDER, Op, REC_CAPTURE_GROUP, REC_CAPTURE_LOCAL, REC_CAPTURE_UPVALUE,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instr {
    pub offset: usize,
    /// The offset just past this instruction's operands.
    pub end: usize,
    pub op: Op,
    pub operands: Operands,
}

impl Instr {
    /// The local slot a `GetLocal*` or `SetLocal*` reads or writes: in the
    /// opcode, or as its operand.
    pub fn local_slot(&self) -> Option<usize> {
        match (self.op, &self.operands) {
            (Op::GetLocal0 | Op::SetLocal0, _) => Some(0),
            (Op::GetLocal1 | Op::SetLocal1, _) => Some(1),
            (Op::GetLocal2 | Op::SetLocal2, _) => Some(2),
            (Op::GetLocal3 | Op::SetLocal3, _) => Some(3),
            (Op::GetLocal | Op::SetLocal, &Operands::Index(slot)) => Some(usize::from(slot)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operands {
    None,
    /// A field index, tuple size or argument count.
    Byte(u8),
    /// A constant, local, capture, global, function or effect index.
    Index(u16),
    /// The absolute target of a relative jump, within the chunk.
    Target(usize),
    Data {
        tag: u16,
        arity: u8,
    },
    /// `JumpIfNotTag`, or `JumpIfLocalNotTag` with its local slot.
    TagTest {
        slot: Option<u16>,
        tag: u16,
        target: usize,
    },
    /// `MakeClosure` has one closure. `MakeRecClosures` may encode any
    /// number; the verifier rejects zero.
    Closures(Vec<ClosureOperand>),
    Handler(Vec<HandlerClause>),
}

impl Operands {
    /// Where a jump or tag test goes when taken.
    pub fn jump_target(&self) -> Option<usize> {
        match *self {
            Operands::Target(target) | Operands::TagTest { target, .. } => Some(target),
            _ => None,
        }
    }

    /// An `InstallHandler`'s clauses; empty for any other instruction.
    pub fn handler_clauses(&self) -> &[HandlerClause] {
        match self {
            Operands::Handler(clauses) => clauses,
            _ => &[],
        }
    }

    /// Where an `InstallHandler`'s abort clauses enter.
    pub fn abort_targets(&self) -> impl Iterator<Item = usize> + '_ {
        self.handler_clauses()
            .iter()
            .filter_map(|clause| match *clause {
                HandlerClause::Abort { target, .. } => Some(target),
                HandlerClause::Provider { .. } => None,
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureOperand {
    pub proto: u16,
    pub captures: Vec<(CaptureSource, u16)>,
}

/// Where a closure capture comes from. `MakeClosure` encodes `Upvalue` (0)
/// and `Local` (1); `MakeRecClosures` also encodes `Group` (2), a closure of
/// the group it creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CaptureSource {
    Upvalue = REC_CAPTURE_UPVALUE,
    Local = REC_CAPTURE_LOCAL,
    Group = REC_CAPTURE_GROUP,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandlerClause {
    Provider { tag: u16, slot: u16 },
    Abort { tag: u16, target: usize },
}

/// Why a chunk does not decode, at the instruction starting at `offset`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub offset: usize,
    /// Where the bad operand (or opcode) byte starts, so a multi-clause or
    /// multi-capture instruction shows which part is wrong.
    pub byte: usize,
    /// The opcode; `None` only for `InvalidOpcode`.
    pub op: Option<Op>,
    pub cause: DecodeCause,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeCause {
    InvalidOpcode(u8),
    /// An operand of this width (`u8` or `u16`) runs past the chunk's end.
    Truncated(&'static str),
    /// A relative jump lands before the chunk or past its end.
    JumpOutsideChunk(isize),
    /// A handler clause flag other than 0 or `HANDLER_CLAUSE_PROVIDER`.
    InvalidHandlerFlags(u8),
    /// A capture source outside the opcode's encoding. `member` is the
    /// closure's position in a `MakeRecClosures` group.
    UnknownCaptureSource {
        member: Option<usize>,
        capture: usize,
        source: u8,
    },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (offset, byte) = (self.offset, self.byte);
        let op = self.op.map(|op| format!("{op:?}")).unwrap_or_default();
        match &self.cause {
            DecodeCause::InvalidOpcode(opcode) => {
                write!(f, "invalid opcode {opcode} at offset {offset}")
            }
            DecodeCause::Truncated(width) => write!(
                f,
                "{op}: truncated bytecode at offset {offset}, expected {width} operand at byte {byte}"
            ),
            DecodeCause::JumpOutsideChunk(target) => write!(
                f,
                "{op}: relative jump from offset {offset} lands outside chunk at {target} (operand at byte {byte})"
            ),
            DecodeCause::InvalidHandlerFlags(flags) => write!(
                f,
                "{op} at offset {offset} has clause with invalid flags {flags:#04x} at byte {byte}"
            ),
            DecodeCause::UnknownCaptureSource {
                member,
                capture,
                source,
            } => {
                write!(f, "{op} at offset {offset}")?;
                if let Some(member) = member {
                    write!(f, " member #{member}")?;
                }
                write!(
                    f,
                    " capture #{capture} has unknown source {source} at byte {byte}"
                )
            }
        }
    }
}

impl std::error::Error for DecodeError {}

struct Reader<'a> {
    code: &'a [u8],
    ip: usize,
    /// Where the last operand read began, for errors.
    operand: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Result<u8, DecodeCause> {
        self.operand = self.ip;
        let byte = *self.code.get(self.ip).ok_or(DecodeCause::Truncated("u8"))?;
        self.ip += 1;
        Ok(byte)
    }

    fn u16(&mut self) -> Result<u16, DecodeCause> {
        self.operand = self.ip;
        let bytes = self
            .code
            .get(self.ip..self.ip + 2)
            .ok_or(DecodeCause::Truncated("u16"))?;
        self.ip += 2;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// A relative `i16` offset, resolved against the position after it. The
    /// target may be the chunk's end, which is never an instruction start.
    fn target(&mut self) -> Result<usize, DecodeCause> {
        let offset = self.u16()? as i16;
        let target = self.ip as isize + offset as isize;
        if target < 0 || target as usize > self.code.len() {
            return Err(DecodeCause::JumpOutsideChunk(target));
        }
        Ok(target as usize)
    }

    /// One closure: its function, then `(source, index)` per capture. `valid`
    /// lists the sources the opcode encodes.
    fn closure(
        &mut self,
        member: Option<usize>,
        valid: &[CaptureSource],
    ) -> Result<ClosureOperand, DecodeCause> {
        let proto = self.u16()?;
        let n = self.u8()?;
        let mut captures = Vec::with_capacity(usize::from(n));
        for capture in 0..usize::from(n) {
            let byte = self.u8()?;
            let source = valid
                .iter()
                .copied()
                .find(|source| *source as u8 == byte)
                .ok_or(DecodeCause::UnknownCaptureSource {
                    member,
                    capture,
                    source: byte,
                })?;
            captures.push((source, self.u16()?));
        }
        Ok(ClosureOperand { proto, captures })
    }

    fn handler_clause(&mut self) -> Result<HandlerClause, DecodeCause> {
        let tag = self.u16()?;
        match self.u8()? {
            HANDLER_CLAUSE_PROVIDER => Ok(HandlerClause::Provider {
                tag,
                slot: self.u16()?,
            }),
            0 => Ok(HandlerClause::Abort {
                tag,
                target: self.target()?,
            }),
            flags => Err(DecodeCause::InvalidHandlerFlags(flags)),
        }
    }

    /// The instruction at `ip`, with the error context only on failure.
    fn instr(&mut self) -> Result<Instr, DecodeError> {
        let offset = self.ip;
        let fail = |reader: &Self, op, cause| DecodeError {
            offset,
            byte: reader.operand,
            op,
            cause,
        };
        let byte = self.u8().map_err(|cause| fail(self, None, cause))?;
        let op = Op::try_from(byte)
            .map_err(|byte| fail(self, None, DecodeCause::InvalidOpcode(byte)))?;
        let operands = operands(self, op).map_err(|cause| fail(self, Some(op), cause))?;
        Ok(Instr {
            offset,
            end: self.ip,
            op,
            operands,
        })
    }
}

const CLOSURE_SOURCES: &[CaptureSource] = &[CaptureSource::Upvalue, CaptureSource::Local];
const REC_CLOSURE_SOURCES: &[CaptureSource] = &[
    CaptureSource::Upvalue,
    CaptureSource::Local,
    CaptureSource::Group,
];

/// The instructions of `chunk`, in order, decoded one at a time; iteration
/// ends after the first encoding error.
pub fn instructions(chunk: &Chunk) -> impl Iterator<Item = Result<Instr, DecodeError>> + '_ {
    let mut reader = Reader {
        code: &chunk.code,
        ip: 0,
        operand: 0,
    };
    std::iter::from_fn(move || {
        if reader.ip >= reader.code.len() {
            return None;
        }
        let instr = reader.instr();
        if instr.is_err() {
            // Nothing after an encoding error can be decoded reliably.
            reader.ip = reader.code.len();
        }
        Some(instr)
    })
}

/// Decode every instruction of `chunk`, stopping at the first encoding error.
pub fn decode_chunk(chunk: &Chunk) -> Result<Vec<Instr>, DecodeError> {
    let mut instrs = Vec::with_capacity(chunk.code.len() / 2);
    for instr in instructions(chunk) {
        instrs.push(instr?);
    }
    Ok(instrs)
}

fn operands(r: &mut Reader, op: Op) -> Result<Operands, DecodeCause> {
    Ok(match op {
        Op::Const
        | Op::GetLocal
        | Op::GetLocalField0
        | Op::GetLocalField1
        | Op::SetLocal
        | Op::GetUpvalue
        | Op::GetGlobal
        | Op::SetGlobal
        | Op::CallDirect
        | Op::TailCallDirect
        | Op::Panic
        | Op::Perform => Operands::Index(r.u16()?),
        Op::Jump
        | Op::JumpIfFalse
        | Op::JumpIfNotEq
        | Op::JumpIfEq
        | Op::JumpIfNotLtInt
        | Op::JumpIfNotGtInt
        | Op::JumpIfNotLeInt
        | Op::JumpIfNotGeInt => Operands::Target(r.target()?),
        Op::GetField | Op::Call | Op::TailCall | Op::MakeTuple => Operands::Byte(r.u8()?),
        Op::MakeData => Operands::Data {
            tag: r.u16()?,
            arity: r.u8()?,
        },
        Op::JumpIfNotTag => Operands::TagTest {
            slot: None,
            tag: r.u16()?,
            target: r.target()?,
        },
        Op::JumpIfLocalNotTag => Operands::TagTest {
            slot: Some(r.u16()?),
            tag: r.u16()?,
            target: r.target()?,
        },
        Op::MakeClosure => Operands::Closures(vec![r.closure(None, CLOSURE_SOURCES)?]),
        Op::MakeRecClosures => {
            let n = r.u8()?;
            Operands::Closures(
                (0..usize::from(n))
                    .map(|member| r.closure(Some(member), REC_CLOSURE_SOURCES))
                    .collect::<Result<_, _>>()?,
            )
        }
        Op::InstallHandler => {
            let n = r.u16()?;
            Operands::Handler(
                (0..n)
                    .map(|_| r.handler_clause())
                    .collect::<Result<_, _>>()?,
            )
        }
        Op::Unit
        | Op::True
        | Op::False
        | Op::Pop
        | Op::AddInt
        | Op::SubInt
        | Op::MulInt
        | Op::DivInt
        | Op::ModInt
        | Op::Neg
        | Op::AddFloat
        | Op::SubFloat
        | Op::MulFloat
        | Op::DivFloat
        | Op::NegFloat
        | Op::Eq
        | Op::Ne
        | Op::LtInt
        | Op::GtInt
        | Op::LeInt
        | Op::GeInt
        | Op::AddWord
        | Op::SubWord
        | Op::LtFloat
        | Op::GtFloat
        | Op::LeFloat
        | Op::GeFloat
        | Op::MulWord
        | Op::DivWord
        | Op::ModWord
        | Op::LtWord
        | Op::GtWord
        | Op::LeWord
        | Op::GeWord
        | Op::ConcatString
        | Op::Not
        | Op::Return
        | Op::Halt
        | Op::RemoveHandler
        | Op::GetLocal0
        | Op::GetLocal1
        | Op::GetLocal2
        | Op::GetLocal3
        | Op::SetLocal0
        | Op::SetLocal1
        | Op::SetLocal2
        | Op::SetLocal3
        | Op::GetField0
        | Op::GetField1
        | Op::MakeCons
        | Op::CallSelf
        | Op::TailCallSelf => Operands::None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(code: Vec<u8>) -> Chunk {
        Chunk {
            code,
            ..Chunk::default()
        }
    }

    fn decode(code: Vec<u8>) -> Result<Vec<Instr>, DecodeError> {
        decode_chunk(&chunk(code))
    }

    fn cause(code: Vec<u8>) -> DecodeCause {
        decode(code).unwrap_err().cause
    }

    /// Each variable-length family, with its operands and end offset.
    #[test]
    fn variable_length_families_decode_to_their_boundaries() {
        let code = vec![
            // 0: MakeClosure proto 3, captures (local 2), (capture 0).
            Op::MakeClosure as u8,
            3,
            0,
            2,
            1,
            2,
            0,
            0,
            0,
            0,
            // 10: MakeRecClosures, 2 members: proto 1 (group 1); proto 2 (none).
            Op::MakeRecClosures as u8,
            2,
            1,
            0,
            1,
            REC_CAPTURE_GROUP,
            1,
            0,
            2,
            0,
            0,
            // 21: InstallHandler, 2 clauses: provider (tag 4, slot 5); abort
            // (tag 6, +0 to the end of this instruction).
            Op::InstallHandler as u8,
            2,
            0,
            4,
            0,
            HANDLER_CLAUSE_PROVIDER,
            5,
            0,
            6,
            0,
            0,
            0,
            0,
            // 34: JumpIfLocalNotTag slot 1, tag 2, back to 0.
            Op::JumpIfLocalNotTag as u8,
            1,
            0,
            2,
            0,
            0xD7,
            0xFF,
            // 41: Halt.
            Op::Halt as u8,
        ];
        let instrs = decode(code).unwrap();
        let shape: Vec<(usize, usize)> = instrs.iter().map(|i| (i.offset, i.end)).collect();
        assert_eq!(shape, [(0, 10), (10, 21), (21, 34), (34, 41), (41, 42)]);
        assert_eq!(
            instrs[0].operands,
            Operands::Closures(vec![ClosureOperand {
                proto: 3,
                captures: vec![(CaptureSource::Local, 2), (CaptureSource::Upvalue, 0)],
            }])
        );
        assert_eq!(
            instrs[1].operands,
            Operands::Closures(vec![
                ClosureOperand {
                    proto: 1,
                    captures: vec![(CaptureSource::Group, 1)],
                },
                ClosureOperand {
                    proto: 2,
                    captures: vec![],
                },
            ])
        );
        assert_eq!(
            instrs[2].operands,
            Operands::Handler(vec![
                HandlerClause::Provider { tag: 4, slot: 5 },
                HandlerClause::Abort { tag: 6, target: 34 },
            ])
        );
        assert_eq!(
            instrs[3].operands,
            Operands::TagTest {
                slot: Some(1),
                tag: 2,
                target: 0,
            }
        );
    }

    #[test]
    fn encoding_errors_name_the_instruction_and_cause() {
        assert_eq!(cause(vec![255]), DecodeCause::InvalidOpcode(255));
        assert_eq!(
            cause(vec![Op::Const as u8, 0]),
            DecodeCause::Truncated("u16")
        );
        assert_eq!(cause(vec![Op::Call as u8]), DecodeCause::Truncated("u8"));
        // From after the operand (offset 3): -4 is before the chunk, +1 past it.
        assert_eq!(
            cause(vec![Op::Jump as u8, 0xFC, 0xFF]),
            DecodeCause::JumpOutsideChunk(-1)
        );
        assert_eq!(
            cause(vec![Op::Jump as u8, 1, 0]),
            DecodeCause::JumpOutsideChunk(4)
        );
        // A handler flag is an exact value, not a bitmask.
        assert_eq!(
            cause(vec![Op::InstallHandler as u8, 1, 0, 0, 0, 3, 0, 0]),
            DecodeCause::InvalidHandlerFlags(3)
        );
        assert_eq!(
            cause(vec![Op::MakeClosure as u8, 0, 0, 1, 2, 0, 0]),
            DecodeCause::UnknownCaptureSource {
                member: None,
                capture: 0,
                source: 2,
            }
        );
        assert_eq!(
            cause(vec![Op::MakeRecClosures as u8, 1, 0, 0, 1, 3, 0, 0]),
            DecodeCause::UnknownCaptureSource {
                member: Some(0),
                capture: 0,
                source: 3,
            }
        );
        let err = decode(vec![Op::Halt as u8, Op::Const as u8, 0]).unwrap_err();
        assert_eq!((err.offset, err.byte, err.op), (1, 2, Some(Op::Const)));
        assert_eq!(
            err.to_string(),
            "Const: truncated bytecode at offset 1, expected u16 operand at byte 2"
        );
        // The second clause's flags byte is the bad one.
        let err = decode(vec![
            Op::InstallHandler as u8,
            2,
            0,
            0,
            0,
            HANDLER_CLAUSE_PROVIDER,
            0,
            0,
            0,
            0,
            9,
        ])
        .unwrap_err();
        assert_eq!(
            (err.byte, err.cause),
            (10, DecodeCause::InvalidHandlerFlags(9))
        );
    }

    /// A jump may target the chunk's end: the decoder leaves boundary checks
    /// to the verifier.
    #[test]
    fn a_jump_to_the_end_of_the_chunk_decodes() {
        let instrs = decode(vec![Op::Jump as u8, 0, 0]).unwrap();
        assert_eq!(instrs[0].operands, Operands::Target(3));
    }
}
