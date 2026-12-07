//! Bytecode decoding for tools: `hiko disasm` and the CLI's static scans.
//!
//! The decoder checks only that operands are present. The VM verifier checks
//! that they are valid.

use std::fmt::Write;

use hiko_syntax::span::Span;

use crate::chunk::{Chunk, CompiledProgram, Constant};
use crate::op::{HANDLER_CLAUSE_PROVIDER, Op};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instr {
    pub offset: usize,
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
    /// The absolute target of a relative jump.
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

struct Reader<'a> {
    code: &'a [u8],
    ip: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Result<u8, String> {
        let byte = *self.code.get(self.ip).ok_or("unexpected end of bytecode")?;
        self.ip += 1;
        Ok(byte)
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    /// A relative `i16` offset, resolved against the position after it.
    fn target(&mut self) -> Result<usize, String> {
        let offset = self.u16()? as i16;
        self.ip
            .checked_add_signed(offset as isize)
            .ok_or_else(|| "jump target before the start of the chunk".to_string())
    }

    fn closure(&mut self) -> Result<ClosureOperand, String> {
        let proto = self.u16()?;
        let n = self.u8()?;
        let captures = (0..n)
            .map(|_| Ok((self.u8()?, self.u16()?)))
            .collect::<Result<_, String>>()?;
        Ok(ClosureOperand { proto, captures })
    }
}

/// Decode every instruction of `chunk`, in order.
pub fn decode(chunk: &Chunk) -> Result<Vec<Instr>, String> {
    let mut reader = Reader {
        code: &chunk.code,
        ip: 0,
    };
    let mut instrs = Vec::new();
    while reader.ip < reader.code.len() {
        let offset = reader.ip;
        let op = Op::try_from(reader.u8()?)
            .map_err(|byte| format!("invalid opcode {byte} at offset {offset}"))?;
        let operands = decode_operands(&mut reader, op)?;
        instrs.push(Instr {
            offset,
            op,
            operands,
        });
    }
    Ok(instrs)
}

fn decode_operands(r: &mut Reader, op: Op) -> Result<Operands, String> {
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
        Op::MakeClosure => Operands::Closures(vec![r.closure()?]),
        Op::MakeRecClosures => {
            let n = r.u8()?;
            Operands::Closures((0..n).map(|_| r.closure()).collect::<Result<_, _>>()?)
        }
        Op::InstallHandler => {
            let n = r.u16()?;
            let clauses = (0..n)
                .map(|_| {
                    let tag = r.u16()?;
                    Ok(if r.u8()? & HANDLER_CLAUSE_PROVIDER != 0 {
                        HandlerClause::Provider {
                            tag,
                            slot: r.u16()?,
                        }
                    } else {
                        HandlerClause::Abort {
                            tag,
                            target: r.target()?,
                        }
                    })
                })
                .collect::<Result<_, String>>()?;
            Operands::Handler(clauses)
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

/// The main chunk (`None`), then every function's chunk by proto index.
pub fn chunks(program: &CompiledProgram) -> impl Iterator<Item = (Option<usize>, &Chunk)> {
    std::iter::once((None, &*program.main)).chain(
        program
            .functions
            .iter()
            .enumerate()
            .map(|(i, f)| (Some(i), &f.chunk)),
    )
}

/// Display names for every function proto. A function created by another
/// function is named under it, as `List.length/loop` or `Option.map/<lambda>`.
/// Functions created by the main chunk keep their own name, whether top-level
/// or local to a top-level expression; a lambda there is `<main>/<lambda>`.
/// See [`selects`].
pub fn function_names(program: &CompiledProgram) -> Result<Vec<String>, String> {
    let functions = &program.functions;
    let mut parent = vec![None; functions.len()];
    for (owner, chunk) in chunks(program) {
        for instr in decode(chunk)? {
            if let Operands::Closures(closures) = &instr.operands {
                for closure in closures {
                    if let Some(slot) = parent.get_mut(closure.proto as usize) {
                        *slot = Some(owner);
                    }
                }
            }
        }
    }
    let names = (0..functions.len())
        .map(|idx| {
            let mut segments = Vec::new();
            let mut current = idx;
            loop {
                let name = functions[current].name.as_deref();
                segments.push(name.unwrap_or("<lambda>"));
                match parent[current] {
                    // Valid bytecode has no creation cycles; stop anyway.
                    Some(Some(owner)) if segments.len() <= functions.len() => current = owner,
                    Some(None) if name.is_none() => {
                        segments.push("<main>");
                        break;
                    }
                    _ => break,
                }
            }
            segments.reverse();
            segments.join("/")
        })
        .collect();
    Ok(names)
}

/// Whether `--function <selector>` selects the function `name`: the function
/// with the functions it creates (`List.length` selects `List.length/loop`),
/// or, for a selector ending in `.` such as `List.`, a module.
pub fn selects(selector: &str, name: &str) -> bool {
    name.strip_prefix(selector)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/') || selector.ends_with('.'))
}

/// How a call site reaches its callee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallPath {
    /// `CallDirect` to a one-argument function: no closure lookup.
    Direct,
    /// `CallDirect` to a flat entry: each argument in its own slot, so no
    /// tuple and no intermediate closures.
    DirectFlat,
    /// `CallSelf`: a local recursive function calling itself.
    SelfCall,
    /// `Call`: through a closure value.
    Closure,
}

impl CallPath {
    pub fn as_str(self) -> &'static str {
        match self {
            CallPath::Direct => "direct",
            CallPath::DirectFlat => "direct-flat",
            CallPath::SelfCall => "self",
            CallPath::Closure => "closure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    /// The calling function's proto index; `None` for the main chunk.
    pub function: Option<usize>,
    pub op: Op,
    pub path: CallPath,
    pub argc: usize,
    /// The callee's proto index, when the call names it.
    pub target: Option<usize>,
    /// The single argument is a tuple built just before the call on every
    /// path: the previous instruction is `MakeTuple` and no jump lands on
    /// the call.
    pub tuple_arg: bool,
    /// The call expression's span; `None` for a call the compiler generated,
    /// such as a wrapper forwarding to its flat entry.
    pub span: Option<Span>,
}

/// Every call site in the program, main chunk first.
pub fn call_sites(program: &CompiledProgram) -> Result<Vec<CallSite>, String> {
    let functions = &program.functions;
    let mut sites = Vec::new();
    for (function, chunk) in chunks(program) {
        let instrs = decode(chunk)?;
        let targets: std::collections::HashSet<usize> =
            instrs.iter().flat_map(jump_targets).collect();
        for (i, instr) in instrs.iter().enumerate() {
            let (path, argc, target) = match (instr.op, &instr.operands) {
                (Op::CallDirect | Op::TailCallDirect, Operands::Index(proto)) => {
                    let proto = *proto as usize;
                    let arity = functions
                        .get(proto)
                        .ok_or_else(|| format!("call to missing function {proto}"))?
                        .arity as usize;
                    let path = if arity >= 2 {
                        CallPath::DirectFlat
                    } else {
                        CallPath::Direct
                    };
                    (path, arity, Some(proto))
                }
                (Op::CallSelf | Op::TailCallSelf, _) => {
                    let arity = function.map_or(0, |f| functions[f].arity as usize);
                    (CallPath::SelfCall, arity, function)
                }
                (Op::Call | Op::TailCall, Operands::Byte(argc)) => {
                    (CallPath::Closure, *argc as usize, None)
                }
                _ => continue,
            };
            let tuple_arg = argc == 1
                && i > 0
                && instrs[i - 1].op == Op::MakeTuple
                && !targets.contains(&instr.offset);
            sites.push(CallSite {
                function,
                op: instr.op,
                path,
                argc,
                target,
                tuple_arg,
                span: chunk
                    .spans
                    .binary_search_by_key(&instr.offset, |(offset, _)| *offset)
                    .ok()
                    .map(|i| chunk.spans[i].1),
            });
        }
    }
    Ok(sites)
}

fn jump_targets(instr: &Instr) -> Vec<usize> {
    match &instr.operands {
        Operands::Target(target) | Operands::TagTest { target, .. } => vec![*target],
        Operands::Handler(clauses) => clauses
            .iter()
            .filter_map(|clause| match clause {
                HandlerClause::Abort { target, .. } => Some(*target),
                HandlerClause::Provider { .. } => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Ops that build a heap value, counted per chunk: `MakeTuple`, `MakeData`
/// with fields, `MakeCons`, `MakeClosure` and `MakeRecClosures`. Counts are
/// static; how often each runs depends on the program.
pub fn construct_counts(chunk: &Chunk) -> Result<Vec<(Op, usize)>, String> {
    let mut counts: Vec<(Op, usize)> = Vec::new();
    for instr in decode(chunk)? {
        let builds = match (instr.op, &instr.operands) {
            (Op::MakeData, Operands::Data { arity, .. }) => *arity > 0,
            (op, _) => matches!(
                op,
                Op::MakeTuple | Op::MakeCons | Op::MakeClosure | Op::MakeRecClosures
            ),
        };
        if builds {
            match counts.iter_mut().find(|(op, _)| *op == instr.op) {
                Some((_, n)) => *n += 1,
                None => counts.push((instr.op, 1)),
            }
        }
    }
    Ok(counts)
}

/// A human-readable listing: the main chunk, then every function with its
/// constants and decoded instructions. The format is not stable.
pub fn listing(program: &CompiledProgram, only: Option<&str>) -> Result<String, String> {
    let names = function_names(program)?;
    let mut out = String::new();
    if only.is_none_or(|selector| selects(selector, "<main>")) {
        writeln!(out, "<main> locals={}", program.main_n_locals).unwrap();
        write_chunk(&mut out, program, &names, &program.main)?;
    }
    for (idx, proto) in program.functions.iter().enumerate() {
        if only.is_some_and(|selector| !selects(selector, &names[idx])) {
            continue;
        }
        writeln!(
            out,
            "fn {idx} {} arity={} captures={} locals={}",
            names[idx], proto.arity, proto.n_captures, proto.n_locals
        )
        .unwrap();
        write_chunk(&mut out, program, &names, &proto.chunk)?;
    }
    Ok(out)
}

fn write_chunk(
    out: &mut String,
    program: &CompiledProgram,
    names: &[String],
    chunk: &Chunk,
) -> Result<(), String> {
    for (idx, constant) in chunk.constants.iter().enumerate() {
        writeln!(out, "  const {idx} = {}", constant_text(constant)).unwrap();
    }
    let function = |idx: u16| {
        names.get(idx as usize).map_or_else(
            || format!("fn {idx} (missing)"),
            |n| format!("fn {idx} {n}"),
        )
    };
    for instr in decode(chunk)? {
        write!(out, "  {:>5} {:?}", instr.offset, instr.op).unwrap();
        match &instr.operands {
            Operands::None => {}
            Operands::Byte(n) => write!(out, " {n}").unwrap(),
            Operands::Index(idx) => match instr.op {
                Op::Const => {
                    let value = chunk.constants.get(*idx as usize).map(constant_text);
                    write!(out, " {idx} ({})", value.as_deref().unwrap_or("missing")).unwrap()
                }
                Op::GetGlobal | Op::SetGlobal => {
                    let name = program.globals.get(*idx as usize);
                    write!(out, " {idx} ({})", name.map_or("missing", |n| n)).unwrap()
                }
                Op::CallDirect | Op::TailCallDirect => write!(out, " {}", function(*idx)).unwrap(),
                _ => write!(out, " {idx}").unwrap(),
            },
            Operands::Target(target) => write!(out, " -> {target}").unwrap(),
            Operands::Data { tag, arity } => write!(out, " tag={tag} arity={arity}").unwrap(),
            Operands::TagTest { slot, tag, target } => {
                if let Some(slot) = slot {
                    write!(out, " local={slot}").unwrap();
                }
                write!(out, " tag={tag} -> {target}").unwrap()
            }
            Operands::Closures(closures) => {
                for closure in closures {
                    write!(out, " [{}", function(closure.proto)).unwrap();
                    for (source, index) in &closure.captures {
                        write!(out, " {source}:{index}").unwrap();
                    }
                    write!(out, "]").unwrap();
                }
            }
            Operands::Handler(clauses) => {
                for clause in clauses {
                    match clause {
                        HandlerClause::Provider { tag, slot } => {
                            write!(out, " [effect {tag} provider local={slot}]").unwrap()
                        }
                        HandlerClause::Abort { tag, target } => {
                            write!(out, " [effect {tag} -> {target}]").unwrap()
                        }
                    }
                }
            }
        }
        writeln!(out).unwrap();
    }
    Ok(())
}

fn constant_text(constant: &Constant) -> String {
    match constant {
        Constant::Int(n) => n.to_string(),
        Constant::Float(x) => format!("{x:?}"),
        Constant::Word(w) => format!("0w{w}"),
        Constant::String(s) => format!("{s:?}"),
        Constant::Char(c) => format!("#{:?}", c.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::Compiler;
    use hiko_syntax::lexer::Lexer;
    use hiko_syntax::parser::Parser;

    fn compile(source: &str) -> CompiledProgram {
        let tokens = Lexer::new(source, 0).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        Compiler::compile(program).expect("compile").0
    }

    /// The decoder agrees with the compiler on where every instruction
    /// starts, across a program using most op shapes.
    #[test]
    fn decode_finds_every_emitted_instruction() {
        let program = compile(
            r#"
datatype shape = Dot | Box of int * int
effect Visit of int
fun area s = case s of Dot => 0 | Box (w, h) => w * h
fun add (a : int) b = a + b
fun pair (a : int, b : int) = (a, b)
val words = ("x" ^ "y", #"c", 1.5, 0w7, [1, 2])
val curried = add 1 2
val tupled = pair (3, 4)
fun visits f = handle f () with return r => r | Visit x k => resume k (x + 1)
val v = visits (fn () => perform Visit 1)
val parity =
  let
    fun even n = if n = 0 then true else odd (n - 1)
    and odd n = if n = 0 then false else even (n - 1)
  in
    even 10
  end
val a = area (Box (2, 3)) < 7
"#,
        );
        let mut seen = std::collections::HashSet::new();
        for (_, chunk) in chunks(&program) {
            let instrs = decode(chunk).unwrap();
            let offsets: Vec<usize> = instrs.iter().map(|i| i.offset).collect();
            assert_eq!(offsets, chunk.op_starts);
            seen.extend(instrs.iter().map(|i| i.op as u8));
        }
        for op in [
            Op::MakeData,
            Op::MakeTuple,
            Op::MakeClosure,
            Op::MakeRecClosures,
            Op::InstallHandler,
            Op::Perform,
            Op::CallDirect,
            Op::JumpIfLocalNotTag,
        ] {
            assert!(seen.contains(&(op as u8)), "{op:?} not exercised");
        }
    }

    #[test]
    fn selector_matches_whole_names_and_modules() {
        assert!(selects("sum", "sum"));
        assert!(selects("sum", "sum/<lambda>"));
        assert!(!selects("sum", "summary"));
        assert!(selects("List.", "List.length/loop"));
        assert!(!selects("List", "List.length"));
    }

    #[test]
    fn call_sites_name_paths_and_lambdas() {
        let program = compile(
            "fun add (a : int) b = a + b\nval r = add 1 2\nval f = fn (x : int) => x\nval s = f 3\n",
        );
        let names = function_names(&program).unwrap();
        assert!(names.contains(&"add/<lambda>".to_string()), "{names:?}");
        assert!(names.contains(&"<main>/<lambda>".to_string()), "{names:?}");
        let main_paths: Vec<_> = call_sites(&program)
            .unwrap()
            .into_iter()
            .filter(|site| site.function.is_none())
            .map(|site| (site.path, site.argc))
            .collect();
        assert_eq!(
            main_paths,
            [(CallPath::DirectFlat, 2), (CallPath::Closure, 1)]
        );
    }
}
