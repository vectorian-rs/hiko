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
    /// `MakeClosure` has one closure, `MakeRecClosures` one or more.
    Closures(Vec<ClosureOperand>),
    Handler(Vec<HandlerClause>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureOperand {
    pub proto: u16,
    /// (source, index): `MakeClosure` uses 1 for a local and 0 for a capture;
    /// `MakeRecClosures` uses the `REC_CAPTURE_*` constants.
    pub captures: Vec<(u8, u16)>,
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
    /// The opcode, once it is known.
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
        let offset = self.offset;
        let op = self
            .op
            .map_or_else(|| "bytecode".to_string(), |op| format!("{op:?}"));
        match &self.cause {
            DecodeCause::InvalidOpcode(byte) => {
                write!(f, "invalid opcode {byte} at offset {offset}")
            }
            DecodeCause::Truncated(width) => write!(
                f,
                "{op}: truncated bytecode at offset {offset}, expected {width} operand"
            ),
            DecodeCause::JumpOutsideChunk(target) => write!(
                f,
                "{op}: relative jump from offset {offset} lands outside chunk at {target}"
            ),
            DecodeCause::InvalidHandlerFlags(flags) => write!(
                f,
                "{op} at offset {offset} has clause with invalid flags {flags:#04x}"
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
                write!(f, " capture #{capture} has unknown source {source}")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

struct Reader<'a> {
    code: &'a [u8],
    ip: usize,
    /// The instruction being decoded, for errors.
    offset: usize,
    op: Option<Op>,
}

impl Reader<'_> {
    fn fail(&self, cause: DecodeCause) -> DecodeError {
        DecodeError {
            offset: self.offset,
            op: self.op,
            cause,
        }
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        let byte = *self
            .code
            .get(self.ip)
            .ok_or_else(|| self.fail(DecodeCause::Truncated("u8")))?;
        self.ip += 1;
        Ok(byte)
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        let bytes = self
            .code
            .get(self.ip..self.ip + 2)
            .ok_or_else(|| self.fail(DecodeCause::Truncated("u16")))?;
        self.ip += 2;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// A relative `i16` offset, resolved against the position after it. The
    /// target may be the chunk's end, which is never an instruction start.
    fn target(&mut self) -> Result<usize, DecodeError> {
        let offset = self.u16()? as i16;
        let target = self.ip as isize + offset as isize;
        if target < 0 || target as usize > self.code.len() {
            return Err(self.fail(DecodeCause::JumpOutsideChunk(target)));
        }
        Ok(target as usize)
    }

    /// One closure: its function, then `(source, index)` per capture. `valid`
    /// says which sources the opcode encodes.
    fn closure(
        &mut self,
        member: Option<usize>,
        valid: &[u8],
    ) -> Result<ClosureOperand, DecodeError> {
        let proto = self.u16()?;
        let n = self.u8()?;
        let mut captures = Vec::with_capacity(usize::from(n));
        for capture in 0..usize::from(n) {
            let source = self.u8()?;
            if !valid.contains(&source) {
                return Err(self.fail(DecodeCause::UnknownCaptureSource {
                    member,
                    capture,
                    source,
                }));
            }
            captures.push((source, self.u16()?));
        }
        Ok(ClosureOperand { proto, captures })
    }

    fn handler_clause(&mut self) -> Result<HandlerClause, DecodeError> {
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
            flags => Err(self.fail(DecodeCause::InvalidHandlerFlags(flags))),
        }
    }
}

/// `MakeClosure` capture sources: 0 for a capture, 1 for a local.
const CLOSURE_SOURCES: &[u8] = &[0, 1];
const REC_CLOSURE_SOURCES: &[u8] = &[REC_CAPTURE_UPVALUE, REC_CAPTURE_LOCAL, REC_CAPTURE_GROUP];

/// Decode every instruction of `chunk`, in order, stopping at the first
/// encoding error.
pub fn decode_chunk(chunk: &Chunk) -> Result<Vec<Instr>, DecodeError> {
    let mut reader = Reader {
        code: &chunk.code,
        ip: 0,
        offset: 0,
        op: None,
    };
    let mut instrs = Vec::with_capacity(chunk.code.len() / 2);
    while reader.ip < reader.code.len() {
        reader.offset = reader.ip;
        reader.op = None;
        let byte = reader.u8()?;
        let op =
            Op::try_from(byte).map_err(|byte| reader.fail(DecodeCause::InvalidOpcode(byte)))?;
        reader.op = Some(op);
        let operands = operands(&mut reader, op)?;
        instrs.push(Instr {
            offset: reader.offset,
            end: reader.ip,
            op,
            operands,
        });
    }
    Ok(instrs)
}

fn operands(r: &mut Reader, op: Op) -> Result<Operands, DecodeError> {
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
                captures: vec![(1, 2), (0, 0)],
            }])
        );
        assert_eq!(
            instrs[1].operands,
            Operands::Closures(vec![
                ClosureOperand {
                    proto: 1,
                    captures: vec![(REC_CAPTURE_GROUP, 1)],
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
        assert_eq!((err.offset, err.op), (1, Some(Op::Const)));
        assert_eq!(
            err.to_string(),
            "Const: truncated bytecode at offset 1, expected u16 operand"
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
