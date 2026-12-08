use std::collections::{BTreeMap, BTreeSet, VecDeque};

use hiko_compile::chunk::{Chunk, CompiledProgram, Constant, FunctionProto};
use hiko_compile::decode::{CaptureSource, HandlerClause, Instr, Operands};
use hiko_compile::op::Op;

#[derive(Debug, Clone)]
pub struct VerificationError {
    message: String,
}

impl VerificationError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for VerificationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for VerificationError {}

/// One verified instruction: the shared decoder's instruction plus the
/// verifier's stack rule and successors. The register VM's translator
/// consumes these, so it never reads operand bytes itself.
#[derive(Debug, Clone)]
pub(crate) struct VerifiedInst {
    pub(crate) instr: Instr,
    pub(crate) stack: StackRule,
    /// Where control goes next, not counting handler clauses. A terminal
    /// `Panic` keeps its next instruction here only so the boundary check
    /// covers it.
    pub(crate) successors: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(crate) enum StackRule {
    Exact { min_depth: usize, delta: isize },
    Terminal { min_depth: usize },
}

pub fn verify_program(program: &CompiledProgram) -> Result<(), VerificationError> {
    verify_program_map(program, |_, _, _| ()).map(drop)
}

/// Verify every chunk, main first and then each function by index, mapping
/// each chunk's verified instructions through `f` as soon as the chunk
/// passes. The instructions are dropped after `f`, so load holds one chunk's
/// decoding at a time, and a failure returns none of `f`'s results.
pub(crate) fn verify_program_map<T>(
    program: &CompiledProgram,
    mut f: impl FnMut(&Chunk, Option<&FunctionProto>, &[VerifiedInst]) -> T,
) -> Result<Vec<T>, VerificationError> {
    let effect_tags = program
        .effects
        .iter()
        .map(|effect| effect.tag)
        .collect::<BTreeSet<_>>();
    let chunks = std::iter::once((None, &*program.main, program.main_n_locals)).chain(
        program
            .functions
            .iter()
            .enumerate()
            .map(|(idx, proto)| (Some((idx, proto)), &proto.chunk, proto.n_locals)),
    );
    let mut mapped = Vec::with_capacity(program.functions.len() + 1);
    for (function, chunk, n_locals) in chunks {
        let proto = function.map(|(_, proto)| proto);
        let cx = ChunkContext {
            chunk,
            n_locals: n_locals as usize,
            proto,
            functions: &program.functions,
            effect_tags: &effect_tags,
            n_globals: program.globals.len(),
        };
        let verified = check_chunk(&cx).map_err(|err| {
            let name = match function {
                None => "main chunk".to_string(),
                Some((idx, proto)) => proto
                    .name
                    .as_deref()
                    .map(|name| format!("function {idx} ('{name}')"))
                    .unwrap_or_else(|| format!("function {idx}")),
            };
            VerificationError::new(format!("{name}: {err}"))
        })?;
        mapped.push(f(chunk, proto, &verified));
    }
    Ok(mapped)
}

/// What an instruction's references are checked against.
struct ChunkContext<'a> {
    chunk: &'a Chunk,
    n_locals: usize,
    proto: Option<&'a FunctionProto>,
    functions: &'a [FunctionProto],
    effect_tags: &'a BTreeSet<u16>,
    n_globals: usize,
}

/// Decode and check one chunk: references, instruction boundaries, then
/// stack effects along every path.
fn check_chunk(cx: &ChunkContext) -> Result<Vec<VerifiedInst>, String> {
    #[cfg(test)]
    CHUNK_CHECKS.with(|count| count.set(count.get() + 1));
    let mut verified = Vec::with_capacity(cx.chunk.code.len() / 2);
    let mut starts = BTreeSet::new();
    for instr in hiko_compile::decode::instructions(cx.chunk) {
        let instr = instr.map_err(|e| e.to_string())?;
        starts.insert(instr.offset);
        verified.push(check_instruction(cx, instr)?);
    }

    for inst in &verified {
        for target in inst
            .successors
            .iter()
            .copied()
            .chain(abort_targets(&inst.instr))
        {
            if !starts.contains(&target) {
                return Err(format!(
                    "control-flow target {target} does not point to an instruction boundary"
                ));
            }
        }
    }

    let initial_depth = cx.proto.map_or(0usize, |p| p.arity as usize);
    verify_stack_effects(&verified, initial_depth)?;
    Ok(verified)
}

#[cfg(test)]
thread_local! {
    /// Chunks checked on this thread. `check_chunk` is the shared decoder's
    /// only caller on the load path, so this also counts decodes.
    pub(crate) static CHUNK_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where an `InstallHandler`'s abort clauses enter.
fn abort_targets(instr: &Instr) -> impl Iterator<Item = usize> + '_ {
    instr
        .operands
        .handler_clauses()
        .iter()
        .filter_map(|clause| match clause {
            HandlerClause::Abort { target, .. } => Some(*target),
            HandlerClause::Provider { .. } => None,
        })
}

/// Check one decoded instruction's references and give its stack rule and
/// successors. The decoder has already checked the encoding.
fn check_instruction(cx: &ChunkContext, instr: Instr) -> Result<VerifiedInst, String> {
    let (start, op) = (instr.offset, instr.op);
    let n_locals = cx.n_locals;
    let current_captures = cx.proto.map_or(0usize, |p| p.n_captures as usize);
    let function = |proto_idx: u16| {
        cx.functions.get(usize::from(proto_idx)).ok_or_else(|| {
            format!(
                "{op:?} at offset {start} references function proto {proto_idx}, but only {} function(s) exist",
                cx.functions.len()
            )
        })
    };
    let exact = |min_depth: usize, delta: isize| StackRule::Exact { min_depth, delta };

    let stack = match (op, &instr.operands) {
        (Op::Halt, _) => StackRule::Terminal { min_depth: 0 },
        (Op::Const, &Operands::Index(idx)) => {
            let idx = usize::from(idx);
            if idx >= cx.chunk.constants.len() {
                return Err(format!(
                    "Const at offset {start} uses constant index {idx}, but constant pool length is {}",
                    cx.chunk.constants.len()
                ));
            }
            exact(0, 1)
        }
        (Op::Unit | Op::True | Op::False, _) => exact(0, 1),
        (Op::GetLocal | Op::GetLocal0 | Op::GetLocal1 | Op::GetLocal2 | Op::GetLocal3, _) => {
            let slot = instr.local_slot().ok_or_else(|| operand_shape(op, start))?;
            check_local_slot("GetLocal", start, slot, n_locals)?;
            exact(slot + 1, 1)
        }
        (Op::SetLocal | Op::SetLocal0 | Op::SetLocal1 | Op::SetLocal2 | Op::SetLocal3, _) => {
            let slot = instr.local_slot().ok_or_else(|| operand_shape(op, start))?;
            check_local_slot("SetLocal", start, slot, n_locals)?;
            exact(slot + 2, -1)
        }
        (Op::GetUpvalue, &Operands::Index(idx)) => {
            let idx = usize::from(idx);
            if idx >= current_captures {
                return Err(format!(
                    "GetUpvalue at offset {start} uses capture index {idx}, but function only declares {current_captures} capture(s)"
                ));
            }
            exact(0, 1)
        }
        (Op::GetGlobal | Op::SetGlobal, &Operands::Index(slot)) => {
            let slot = usize::from(slot);
            if slot >= cx.n_globals {
                return Err(format!(
                    "{op:?} at offset {start} uses global slot {slot}, but the program has {} global(s)",
                    cx.n_globals
                ));
            }
            if op == Op::GetGlobal {
                exact(0, 1)
            } else {
                exact(1, -1)
            }
        }
        (Op::Panic, &Operands::Index(idx)) => {
            let idx = usize::from(idx);
            match cx.chunk.constants.get(idx) {
                Some(Constant::String(_)) => {}
                Some(_) => {
                    return Err(format!(
                        "{op:?} at offset {start} expects a string constant at index {idx}"
                    ));
                }
                None => {
                    return Err(format!(
                        "{op:?} at offset {start} uses constant index {idx}, but constant pool length is {}",
                        cx.chunk.constants.len()
                    ));
                }
            }
            StackRule::Terminal { min_depth: 0 }
        }
        (Op::Pop, _) => exact(1, -1),
        (
            Op::AddInt
            | Op::SubInt
            | Op::MulInt
            | Op::DivInt
            | Op::ModInt
            | Op::AddFloat
            | Op::SubFloat
            | Op::MulFloat
            | Op::DivFloat
            | Op::AddWord
            | Op::SubWord
            | Op::MulWord
            | Op::DivWord
            | Op::ModWord
            | Op::Eq
            | Op::Ne
            | Op::LtInt
            | Op::GtInt
            | Op::LeInt
            | Op::GeInt
            | Op::LtFloat
            | Op::GtFloat
            | Op::LeFloat
            | Op::GeFloat
            | Op::LtWord
            | Op::GtWord
            | Op::LeWord
            | Op::GeWord
            | Op::ConcatString
            | Op::MakeCons,
            _,
        ) => exact(2, -1),
        (Op::Neg | Op::NegFloat | Op::Not | Op::GetField | Op::GetField0 | Op::GetField1, _) => {
            exact(1, 0)
        }
        (Op::GetLocalField0 | Op::GetLocalField1, &Operands::Index(slot)) => {
            let slot = usize::from(slot);
            let what = if op == Op::GetLocalField0 {
                "GetLocalField0"
            } else {
                "GetLocalField1"
            };
            check_local_slot(what, start, slot, n_locals)?;
            exact(slot + 1, 1)
        }
        (Op::MakeTuple, &Operands::Byte(arity)) | (Op::MakeData, &Operands::Data { arity, .. }) => {
            let arity = usize::from(arity);
            exact(arity, 1 - arity as isize)
        }
        (Op::Jump, &Operands::Target(_)) => exact(0, 0),
        (Op::JumpIfNotTag, &Operands::TagTest { .. }) => exact(1, -1),
        (
            Op::JumpIfLocalNotTag,
            &Operands::TagTest {
                slot: Some(slot), ..
            },
        ) => {
            let slot = usize::from(slot);
            check_local_slot("JumpIfLocalNotTag", start, slot, n_locals)?;
            exact(slot + 1, 0)
        }
        (
            Op::JumpIfNotEq
            | Op::JumpIfEq
            | Op::JumpIfNotLtInt
            | Op::JumpIfNotGtInt
            | Op::JumpIfNotLeInt
            | Op::JumpIfNotGeInt,
            &Operands::Target(_),
        ) => exact(2, -2),
        (Op::JumpIfFalse, &Operands::Target(_)) => exact(1, -1),
        (Op::MakeClosure, Operands::Closures(closures)) => {
            let [closure] = closures.as_slice() else {
                return Err(operand_shape(op, start));
            };
            let target_proto = function(closure.proto)?;
            let n_captures = closure.captures.len();
            if n_captures != target_proto.n_captures as usize {
                return Err(format!(
                    "MakeClosure at offset {start} captures {n_captures} value(s), but target function expects {} capture(s)",
                    target_proto.n_captures
                ));
            }
            for (capture_idx, &(source, index)) in closure.captures.iter().enumerate() {
                let index = usize::from(index);
                if source == CaptureSource::Local {
                    if index >= n_locals {
                        return Err(format!(
                            "MakeClosure at offset {start} capture #{capture_idx} references local slot {index}, but current chunk only has {n_locals} local(s)"
                        ));
                    }
                } else if index >= current_captures {
                    return Err(format!(
                        "MakeClosure at offset {start} capture #{capture_idx} references upvalue {index}, but current function only has {current_captures} capture(s)"
                    ));
                }
            }
            exact(0, 1)
        }
        (Op::MakeRecClosures, Operands::Closures(closures)) => {
            let n_closures = closures.len();
            if n_closures == 0 {
                return Err(format!(
                    "MakeRecClosures at offset {start} creates no closures"
                ));
            }
            for (member, closure) in closures.iter().enumerate() {
                let target_proto = cx.functions.get(usize::from(closure.proto)).ok_or_else(|| {
                    format!(
                        "MakeRecClosures at offset {start} member #{member} references function proto {}, but only {} function(s) exist",
                        closure.proto,
                        cx.functions.len()
                    )
                })?;
                let n_captures = closure.captures.len();
                if n_captures != target_proto.n_captures as usize {
                    return Err(format!(
                        "MakeRecClosures at offset {start} member #{member} captures {n_captures} value(s), but target function expects {} capture(s)",
                        target_proto.n_captures
                    ));
                }
                for (capture_idx, &(source, index)) in closure.captures.iter().enumerate() {
                    let index = usize::from(index);
                    let (what, limit) = match source {
                        CaptureSource::Upvalue => ("upvalue", current_captures),
                        CaptureSource::Local => ("local slot", n_locals),
                        CaptureSource::Group => ("group member", n_closures),
                    };
                    if index >= limit {
                        return Err(format!(
                            "MakeRecClosures at offset {start} member #{member} capture #{capture_idx} references {what} {index}, but only {limit} exist"
                        ));
                    }
                }
            }
            exact(0, n_closures as isize)
        }
        (Op::Call, &Operands::Byte(arity)) => {
            let arity = usize::from(arity);
            exact(arity + 1, -(arity as isize))
        }
        (Op::TailCall, &Operands::Byte(arity)) => StackRule::Terminal {
            min_depth: usize::from(arity) + 1,
        },
        (Op::Return, _) => StackRule::Terminal { min_depth: 1 },
        (Op::CallSelf | Op::TailCallSelf, _) => {
            let Some(proto) = cx.proto else {
                return Err(format!("{op:?} at offset {start} outside a function"));
            };
            let arity = proto.arity as usize;
            if op == Op::CallSelf {
                exact(arity, 1 - arity as isize)
            } else {
                StackRule::Terminal { min_depth: arity }
            }
        }
        (Op::CallDirect | Op::TailCallDirect, &Operands::Index(proto_idx)) => {
            let arity = function(proto_idx)?.arity as usize;
            if op == Op::CallDirect {
                exact(arity, 1 - arity as isize)
            } else {
                StackRule::Terminal { min_depth: arity }
            }
        }
        (Op::InstallHandler, Operands::Handler(clauses)) => {
            for clause in clauses {
                let (HandlerClause::Provider { tag, .. } | HandlerClause::Abort { tag, .. }) =
                    *clause;
                validate_effect_tag(tag, cx.effect_tags, "InstallHandler clause")?;
            }
            exact(0, 0)
        }
        (Op::RemoveHandler, _) => exact(0, 0),
        (Op::Perform, &Operands::Index(tag)) => {
            validate_effect_tag(tag, cx.effect_tags, "Perform")?;
            exact(1, 0)
        }
        _ => return Err(operand_shape(op, start)),
    };

    // Control flow follows from the operands and the stack rule: a taken
    // jump first, then the next instruction unless control cannot reach it.
    // `Panic` stops but keeps its next instruction, which is boundary-checked.
    let jump_target = instr.operands.jump_target();
    let falls_through = match stack {
        StackRule::Exact { .. } => op != Op::Jump,
        StackRule::Terminal { .. } => op == Op::Panic,
    };
    let successors = jump_target
        .into_iter()
        .chain(falls_through.then_some(instr.end))
        .collect();

    Ok(VerifiedInst {
        instr,
        stack,
        successors,
    })
}

/// The decoder gives each opcode one operand shape; anything else is a bug.
fn operand_shape(op: Op, start: usize) -> String {
    format!("{op:?} at offset {start} has operands the decoder does not produce for it")
}

/// Reject a local slot outside the chunk's declared locals.
fn check_local_slot(what: &str, start: usize, slot: usize, n_locals: usize) -> Result<(), String> {
    if slot >= n_locals {
        return Err(format!(
            "{what} at offset {start} uses local slot {slot}, but chunk only has {n_locals} local(s)"
        ));
    }
    Ok(())
}

fn validate_effect_tag(
    effect_tag: u16,
    effect_tags: &BTreeSet<u16>,
    context: &str,
) -> Result<(), String> {
    if effect_tags.contains(&effect_tag) {
        Ok(())
    } else {
        Err(format!(
            "{context} references unknown effect tag {effect_tag}"
        ))
    }
}

fn verify_stack_effects(decoded: &[VerifiedInst], initial_depth: usize) -> Result<(), String> {
    if decoded.is_empty() {
        return Ok(());
    }

    let mut by_start = BTreeMap::new();
    for (idx, inst) in decoded.iter().enumerate() {
        by_start.insert(inst.instr.offset, idx);
    }

    let mut pending = VecDeque::new();
    let mut depths = BTreeMap::new();
    pending.push_back((decoded[0].instr.offset, initial_depth));

    while let Some((start, depth)) = pending.pop_front() {
        match depths.get(&start).copied() {
            Some(existing) if depth >= existing => continue,
            Some(_) => {
                depths.insert(start, depth);
            }
            None => {
                depths.insert(start, depth);
            }
        }

        // `check_chunk` checks every target; this is a second line of
        // defence, so a verifier bug rejects the program instead of panicking.
        let inst = &decoded[*by_start.get(&start).ok_or_else(|| {
            format!("control-flow target {start} does not point to an instruction boundary")
        })?];

        let provider_slot = inst
            .instr
            .operands
            .handler_clauses()
            .iter()
            .find_map(|clause| match *clause {
                HandlerClause::Provider { slot, .. } if usize::from(slot) >= depth => Some(slot),
                _ => None,
            });
        if let Some(slot) = provider_slot {
            return Err(format!(
                "{:?} at offset {} names provider closure slot {slot}, but the stack depth is {depth}",
                inst.instr.op, inst.instr.offset
            ));
        }

        let successor_depth = match &inst.stack {
            StackRule::Exact { min_depth, delta } => {
                if depth < *min_depth {
                    return Err(format!(
                        "{:?} at offset {} requires stack depth >= {}, but verifier reached it with depth {}",
                        inst.instr.op, inst.instr.offset, min_depth, depth
                    ));
                }
                apply_delta(inst, depth, *delta)?
            }
            StackRule::Terminal { min_depth } => {
                if depth < *min_depth {
                    return Err(format!(
                        "{:?} at offset {} requires stack depth >= {}, but verifier reached it with depth {}",
                        inst.instr.op, inst.instr.offset, min_depth, depth
                    ));
                }
                continue;
            }
        };

        for target in &inst.successors {
            pending.push_back((*target, successor_depth));
        }
        let mut aborts = abort_targets(&inst.instr).peekable();
        if aborts.peek().is_some() {
            // An abort clause enters with the payload and a Unit
            // continuation slot.
            let clause_depth = successor_depth.checked_add(2).ok_or_else(|| {
                format!(
                    "{:?} at offset {} overflows stack depth for handler clause entry",
                    inst.instr.op, inst.instr.offset
                )
            })?;
            for target in aborts {
                pending.push_back((target, clause_depth));
            }
        }
    }

    Ok(())
}
fn apply_delta(inst: &VerifiedInst, depth: usize, delta: isize) -> Result<usize, String> {
    if delta >= 0 {
        depth.checked_add(delta as usize).ok_or_else(|| {
            format!(
                "{:?} at offset {} overflows stack depth",
                inst.instr.op, inst.instr.offset
            )
        })
    } else {
        depth.checked_sub((-delta) as usize).ok_or_else(|| {
            format!(
                "{:?} at offset {} underflows stack depth while applying verifier delta {}",
                inst.instr.op, inst.instr.offset, delta
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{CHUNK_CHECKS, verify_program};
    use hiko_compile::chunk::{Chunk, CompiledProgram, Constant, EffectMeta, FunctionProto};
    use hiko_compile::op::{HANDLER_CLAUSE_PROVIDER, Op, REC_CAPTURE_GROUP, REC_CAPTURE_UPVALUE};
    use std::sync::Arc;

    fn empty_program(code: Vec<u8>) -> CompiledProgram {
        program_with_effects(code, 0, Vec::new())
    }

    fn program_with_effects(
        code: Vec<u8>,
        main_n_locals: u16,
        effects: Vec<EffectMeta>,
    ) -> CompiledProgram {
        CompiledProgram {
            main: Arc::new(Chunk {
                code,
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals,
            functions: Arc::from([]),
            effects: Arc::from(effects),
            globals: Arc::from([]),
        }
    }

    fn proto(code: Vec<u8>, arity: u8, n_captures: u8, n_locals: u16) -> FunctionProto {
        FunctionProto {
            name: None,
            arity,
            n_captures,
            n_locals,
            chunk: Chunk {
                code,
                constants: Vec::new(),
                spans: Vec::new(),
            },
        }
    }

    fn effect_zero() -> EffectMeta {
        EffectMeta {
            name: "Test".into(),
            tag: 0,
        }
    }

    #[test]
    fn rejects_out_of_bounds_constant_index() {
        let program = empty_program(vec![Op::Const as u8, 0, 0, Op::Halt as u8]);
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("constant index 0"));
    }

    #[test]
    fn rejects_jump_outside_chunk() {
        let program = empty_program(vec![Op::Jump as u8, 0xff, 0x7f]);
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("lands outside chunk"));
    }

    #[test]
    fn rejects_string_constant_type_mismatch() {
        let program = CompiledProgram {
            main: Arc::new(Chunk {
                code: vec![Op::Panic as u8, 0, 0],
                constants: vec![Constant::Int(1)],
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("expects a string constant"));
    }

    fn global_program(code: Vec<u8>, globals: &[&str]) -> CompiledProgram {
        CompiledProgram {
            main: Arc::new(Chunk {
                code,
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([]),
            effects: Arc::from([]),
            globals: globals.iter().map(|&g| Arc::from(g)).collect(),
        }
    }

    #[test]
    fn accepts_global_slots_in_the_table() {
        let code = vec![
            Op::GetGlobal as u8,
            1,
            0,
            Op::SetGlobal as u8,
            0,
            0,
            Op::Halt as u8,
        ];
        verify_program(&global_program(code, &["x", "y"])).expect("slots 0 and 1 exist");
    }

    #[test]
    fn rejects_global_slot_outside_the_table() {
        for op in [Op::GetGlobal, Op::SetGlobal] {
            let mut code = vec![Op::Unit as u8, op as u8, 2, 0];
            if op == Op::GetGlobal {
                code.push(Op::Pop as u8);
            }
            code.extend([Op::Unit as u8, Op::Halt as u8]);
            let err = verify_program(&global_program(code, &["x", "y"]))
                .expect_err("slot 2 is out of range");
            assert!(
                err.message()
                    .contains("uses global slot 2, but the program has 2 global(s)"),
                "{op:?}: {}",
                err.message()
            );
        }
    }

    #[test]
    fn accepts_jump_if_not_tag_with_both_successors() {
        // Unit; JumpIfNotTag 1 +1; Unit; Halt. Both paths reach Halt with
        // the same depth only if the fall-through pushes one value, so
        // this checks the pop and both successors.
        let program = empty_program(vec![
            Op::Unit as u8,
            Op::JumpIfNotTag as u8,
            1,
            0,
            0,
            0,
            Op::Unit as u8,
            Op::Pop as u8,
            Op::Unit as u8,
            Op::Halt as u8,
        ]);
        verify_program(&program).expect("JumpIfNotTag should verify");
    }

    #[test]
    fn rejects_compare_and_branch_with_one_operand() {
        for op in [
            Op::JumpIfNotEq,
            Op::JumpIfEq,
            Op::JumpIfNotLtInt,
            Op::JumpIfNotGtInt,
            Op::JumpIfNotLeInt,
            Op::JumpIfNotGeInt,
        ] {
            let program = empty_program(vec![
                Op::Unit as u8,
                op as u8,
                0,
                0,
                Op::Unit as u8,
                Op::Halt as u8,
            ]);
            let err = verify_program(&program).expect_err("needs two operands");
            assert!(err.message().contains("stack"), "{op:?}: {}", err.message());
        }
    }

    #[test]
    fn accepts_compare_and_branch_with_two_operands() {
        let program = empty_program(vec![
            Op::Unit as u8,
            Op::Unit as u8,
            Op::JumpIfNotLtInt as u8,
            0,
            0,
            Op::Unit as u8,
            Op::Halt as u8,
        ]);
        verify_program(&program).expect("both successors have depth 0");
    }

    #[test]
    fn rejects_jump_if_not_tag_on_empty_stack() {
        let program = empty_program(vec![
            Op::JumpIfNotTag as u8,
            1,
            0,
            0,
            0,
            Op::Unit as u8,
            Op::Halt as u8,
        ]);
        let err = verify_program(&program).expect_err("nothing to pop");
        assert!(err.message().contains("JumpIfNotTag"), "{}", err.message());
    }

    #[test]
    fn rejects_jump_if_not_tag_into_an_operand() {
        let program = empty_program(vec![
            Op::Unit as u8,
            Op::JumpIfNotTag as u8,
            1,
            0,
            1,
            0,
            Op::Jump as u8,
            0,
            0,
            Op::Halt as u8,
        ]);
        let err = verify_program(&program).expect_err("target is inside Jump's operand");
        assert!(
            err.message().contains("instruction boundary"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn rejects_main_get_local_out_of_bounds() {
        let program = empty_program(vec![Op::GetLocal as u8, 0, 0, Op::Halt as u8]);
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("GetLocal"));
        assert!(err.message().contains("local slot 0"));
    }

    #[test]
    fn accepts_main_get_local_with_declared_local_slot() {
        let program = program_with_effects(
            vec![
                Op::Unit as u8,
                Op::GetLocal as u8,
                0,
                0,
                Op::Pop as u8,
                Op::Halt as u8,
            ],
            1,
            Vec::new(),
        );
        verify_program(&program).expect("declared main local slot should verify");
    }

    #[test]
    fn accepts_quick_local_and_make_cons_stack_rules() {
        let program = program_with_effects(
            vec![
                Op::Unit as u8,
                Op::Unit as u8,
                Op::GetLocal0 as u8,
                Op::GetLocal1 as u8,
                Op::MakeCons as u8,
                Op::Pop as u8,
                Op::Halt as u8,
            ],
            2,
            Vec::new(),
        );
        verify_program(&program).expect("quick local and MakeCons should verify");
    }

    #[test]
    fn rejects_quick_local_out_of_bounds() {
        let program =
            program_with_effects(vec![Op::GetLocal3 as u8, Op::Halt as u8], 3, Vec::new());
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("GetLocal"));
        assert!(err.message().contains("local slot 3"));
    }

    #[test]
    fn rejects_set_local_out_of_bounds_in_main() {
        let cases = [
            (vec![Op::Unit as u8, Op::SetLocal3 as u8, Op::Halt as u8], 3),
            (
                vec![Op::Unit as u8, Op::SetLocal as u8, 2, 0, Op::Halt as u8],
                2,
            ),
        ];
        for (code, slot) in cases {
            let program = program_with_effects(code, slot, Vec::new());
            let err = verify_program(&program).expect_err("program should fail verification");
            assert!(err.message().contains("SetLocal"), "{}", err.message());
            assert!(
                err.message().contains(&format!("local slot {slot}")),
                "{}",
                err.message()
            );
        }
    }

    #[test]
    fn rejects_local_slot_not_yet_on_the_stack() {
        // Found by fuzzing: these pass the slot-count check, but the slot is
        // not on the stack (for `SetLocal`, not below its own operand).
        let cases = [
            (
                vec![Op::Unit as u8, Op::SetLocal0 as u8, Op::Halt as u8],
                "SetLocal0",
            ),
            (
                vec![Op::Unit as u8, Op::SetLocal as u8, 1, 0, Op::Halt as u8],
                "SetLocal",
            ),
            (
                vec![Op::Unit as u8, Op::GetLocal1 as u8, Op::Halt as u8],
                "GetLocal1",
            ),
        ];
        for (code, op) in cases {
            let program = program_with_effects(code, 2, Vec::new());
            let err = verify_program(&program).expect_err("program should fail verification");
            assert!(
                err.message()
                    .contains(&format!("{op} at offset 1 requires stack depth")),
                "{}",
                err.message()
            );
        }
    }

    #[test]
    fn local_field_reads_need_their_local_on_the_stack() {
        for op in [Op::GetLocalField0, Op::GetLocalField1] {
            let ok = program_with_effects(
                vec![
                    Op::Unit as u8,
                    op as u8,
                    0,
                    0,
                    Op::Pop as u8,
                    Op::Halt as u8,
                ],
                1,
                Vec::new(),
            );
            verify_program(&ok).unwrap_or_else(|e| panic!("{op:?}: {e}"));

            let not_on_stack =
                program_with_effects(vec![op as u8, 0, 0, Op::Halt as u8], 1, Vec::new());
            let err = verify_program(&not_on_stack).expect_err("slot 0 is not on the stack");
            assert!(
                err.message().contains("requires stack depth"),
                "{}",
                err.message()
            );

            let out_of_range = program_with_effects(
                vec![Op::Unit as u8, op as u8, 5, 0, Op::Halt as u8],
                1,
                Vec::new(),
            );
            let err = verify_program(&out_of_range).expect_err("slot 5 is out of range");
            assert!(err.message().contains("local slot 5"), "{}", err.message());
        }
    }

    #[test]
    fn local_tag_jumps_check_slot_and_target() {
        // Unit; JumpIfLocalNotTag slot 0, tag 0, offset 0; Halt
        let ok = program_with_effects(
            vec![
                Op::Unit as u8,
                Op::JumpIfLocalNotTag as u8,
                0,
                0,
                0,
                0,
                0,
                0,
                Op::Halt as u8,
            ],
            1,
            Vec::new(),
        );
        verify_program(&ok).unwrap_or_else(|e| panic!("{e}"));

        let not_on_stack = program_with_effects(
            vec![
                Op::JumpIfLocalNotTag as u8,
                0,
                0,
                0,
                0,
                0,
                0,
                Op::Halt as u8,
            ],
            1,
            Vec::new(),
        );
        let err = verify_program(&not_on_stack).expect_err("slot 0 is not on the stack");
        assert!(
            err.message().contains("requires stack depth"),
            "{}",
            err.message()
        );

        // Offset -2 lands inside the instruction.
        let inside = program_with_effects(
            vec![
                Op::Unit as u8,
                Op::JumpIfLocalNotTag as u8,
                0,
                0,
                0,
                0,
                0xfe,
                0xff,
                Op::Halt as u8,
            ],
            1,
            Vec::new(),
        );
        let err = verify_program(&inside).expect_err("target inside an instruction");
        assert!(
            err.message().contains("instruction boundary"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn rejects_function_get_local_out_of_bounds() {
        let function = proto(vec![Op::GetLocal as u8, 1, 0, Op::Return as u8], 0, 0, 1);
        let program = CompiledProgram {
            main: Arc::new(Chunk {
                code: vec![Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([function]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("GetLocal"));
        assert!(err.message().contains("local slot 1"));
    }

    #[test]
    fn rejects_function_set_local_out_of_bounds() {
        let function = proto(
            vec![Op::Unit as u8, Op::SetLocal as u8, 1, 0, Op::Return as u8],
            0,
            0,
            1,
        );
        let program = CompiledProgram {
            main: Arc::new(Chunk {
                code: vec![Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([function]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("SetLocal"));
        assert!(err.message().contains("local slot 1"));
    }

    #[test]
    fn rejects_make_closure_local_capture_out_of_bounds() {
        let captured = proto(vec![Op::GetUpvalue as u8, 0, 0, Op::Return as u8], 0, 1, 0);
        let maker = proto(
            vec![Op::MakeClosure as u8, 0, 0, 1, 1, 1, 0, Op::Return as u8],
            0,
            0,
            1,
        );
        let program = CompiledProgram {
            main: Arc::new(Chunk {
                code: vec![Op::Halt as u8],
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 0,
            functions: Arc::from([captured, maker]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        };
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("MakeClosure"));
        assert!(err.message().contains("local slot 1"));
    }

    /// Main chunk running `code` with one function that has one capture.
    fn rec_closures_program(code: Vec<u8>) -> CompiledProgram {
        let member = proto(vec![Op::GetUpvalue as u8, 0, 0, Op::Return as u8], 1, 1, 1);
        CompiledProgram {
            main: Arc::new(Chunk {
                code,
                constants: Vec::new(),
                spans: Vec::new(),
            }),
            main_n_locals: 2,
            functions: Arc::from([member]),
            effects: Arc::from([]),
            globals: Arc::from([]),
        }
    }

    #[test]
    fn accepts_make_rec_closures_group() {
        // Two closures of function 0, each capturing the other.
        let program = rec_closures_program(vec![
            Op::MakeRecClosures as u8,
            2,
            0,
            0,
            1,
            REC_CAPTURE_GROUP,
            1,
            0,
            0,
            0,
            1,
            REC_CAPTURE_GROUP,
            0,
            0,
            Op::Pop as u8,
            Op::Pop as u8,
            Op::Halt as u8,
        ]);
        verify_program(&program).expect("MakeRecClosures group should verify");
    }

    #[test]
    fn rejects_make_rec_closures_bad_captures() {
        let cases: [(Vec<u8>, &str); 4] = [
            // Group member index past the group size.
            (
                vec![
                    Op::MakeRecClosures as u8,
                    1,
                    0,
                    0,
                    1,
                    REC_CAPTURE_GROUP,
                    1,
                    0,
                ],
                "group member 1",
            ),
            // Main chunk has no upvalues.
            (
                vec![
                    Op::MakeRecClosures as u8,
                    1,
                    0,
                    0,
                    1,
                    REC_CAPTURE_UPVALUE,
                    0,
                    0,
                ],
                "upvalue 0",
            ),
            // Unknown capture source.
            (
                vec![Op::MakeRecClosures as u8, 1, 0, 0, 1, 3, 0, 0],
                "unknown source 3",
            ),
            // Capture count differs from the function's.
            (
                vec![Op::MakeRecClosures as u8, 1, 0, 0, 0],
                "expects 1 capture",
            ),
        ];
        for (mut code, expected) in cases {
            code.push(Op::Halt as u8);
            let err = verify_program(&rec_closures_program(code))
                .expect_err("program should fail verification");
            assert!(
                err.message().contains(expected),
                "expected '{expected}' in: {}",
                err.message()
            );
        }
        let err = verify_program(&rec_closures_program(vec![
            Op::MakeRecClosures as u8,
            0,
            Op::Halt as u8,
        ]))
        .expect_err("empty group should fail verification");
        assert!(err.message().contains("creates no closures"));
    }

    #[test]
    fn rejects_perform_without_payload() {
        let program = program_with_effects(
            vec![Op::Perform as u8, 0, 0, Op::Halt as u8],
            0,
            vec![effect_zero()],
        );
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("requires stack depth >= 1"));
    }

    #[test]
    fn rejects_perform_unknown_effect_tag() {
        let program = empty_program(vec![
            Op::Unit as u8,
            Op::Perform as u8,
            7,
            0,
            Op::Halt as u8,
        ]);
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("unknown effect tag 7"));
    }

    #[test]
    fn rejects_install_handler_unknown_effect_tag() {
        let program = empty_program(vec![
            Op::InstallHandler as u8,
            1,
            0,
            7,
            0,
            0,
            0,
            0,
            Op::Halt as u8,
        ]);
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(err.message().contains("unknown effect tag 7"));
    }

    /// One-clause handler for effect tag 0 whose clause pops `clause_pops`
    /// values and halts. The clause starts at offset 10.
    fn one_clause_handler(flags: u8, clause_pops: usize) -> CompiledProgram {
        let mut code = vec![
            Op::InstallHandler as u8,
            1,
            0,
            0,
            0,
            flags,
            2,
            0,
            Op::Unit as u8,
            Op::Halt as u8,
        ];
        code.extend(std::iter::repeat_n(Op::Pop as u8, clause_pops));
        code.push(Op::Halt as u8);
        program_with_effects(code, 0, vec![effect_zero()])
    }

    #[test]
    fn rejects_handler_clause_target_inside_an_instruction() {
        // Found by fuzzing: clause targets were not checked against
        // instruction boundaries, and the stack pass panicked on one.
        // Offset -3 from the end of the InstallHandler (8) is its flags byte.
        let code = vec![
            Op::InstallHandler as u8,
            1,
            0,
            0,
            0,
            0,
            0xfd,
            0xff,
            Op::Unit as u8,
            Op::Halt as u8,
        ];
        let program = program_with_effects(code, 0, vec![effect_zero()]);
        let err = verify_program(&program).expect_err("program should fail verification");
        assert!(
            err.message()
                .contains("control-flow target 5 does not point to an instruction boundary"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn accepts_abort_clause() {
        verify_program(&one_clause_handler(0, 2)).unwrap_or_else(|err| panic!("{err}"));
    }

    /// A provider clause for effect tag 0 whose closure is in local `slot`,
    /// installed with one value on the stack.
    fn provider_handler(slot: u8) -> CompiledProgram {
        let code = vec![
            Op::Unit as u8,
            Op::InstallHandler as u8,
            1,
            0,
            0,
            0,
            HANDLER_CLAUSE_PROVIDER,
            slot,
            0,
            Op::Halt as u8,
        ];
        program_with_effects(code, 0, vec![effect_zero()])
    }

    #[test]
    fn provider_clause_slot_must_be_on_the_stack() {
        verify_program(&provider_handler(0)).unwrap_or_else(|err| panic!("{err}"));
        let err = verify_program(&provider_handler(1)).expect_err("slot 1 is above the stack");
        assert!(
            err.message().contains("provider closure slot 1"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn rejects_install_handler_invalid_clause_flags() {
        for flags in [0x02, 0x80, 0xff] {
            let err = verify_program(&one_clause_handler(flags, 2))
                .expect_err("program should fail verification");
            assert!(
                err.message().contains("invalid flags"),
                "flags {flags}: {}",
                err.message()
            );
        }
    }

    #[test]
    fn abort_clause_entry_has_payload_and_continuation_slots() {
        // An abort clause enters with two values: the payload and a Unit
        // continuation slot.
        let err = verify_program(&one_clause_handler(0, 3))
            .expect_err("program should fail verification");
        assert!(
            err.message().contains("Pop at offset 12"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn rejects_removed_resume_opcode() {
        // Opcode 55 was `Resume`; continuations are no longer values.
        let program = empty_program(vec![55, Op::Halt as u8]);
        verify_program(&program).expect_err("opcode 55 is not an instruction");
    }

    /// The main chunk is not a function, so it has nothing to call again.
    #[test]
    fn rejects_call_self_outside_a_function() {
        for op in [Op::CallSelf, Op::TailCallSelf] {
            let program = empty_program(vec![Op::Unit as u8, op as u8, Op::Halt as u8]);
            let err = verify_program(&program).expect_err("CallSelf in main");
            assert!(err.to_string().contains("outside a function"), "{err}");
        }
    }

    /// Loading checks each chunk once, with or without `register-vm`: the
    /// translator reuses the verifier's instructions instead of decoding
    /// again. (`check_chunk` is the load path's only decoder call.)
    #[test]
    fn loading_checks_each_chunk_once() {
        let source = "fun add (a : int) b = a + b\n\
                      fun twice f x = f (f x)\n\
                      val r = twice (add 1) 2";
        let program = crate::test_support::compile_source_hermetic(source);
        let chunks = 1 + program.functions.len();
        assert!(chunks > 2, "{chunks}");
        CHUNK_CHECKS.with(|count| count.set(0));
        let _vm = crate::vm::VM::new(program);
        assert_eq!(CHUNK_CHECKS.with(std::cell::Cell::get), chunks);
    }

    /// Malformed encodings fail verification with the instruction, the bad
    /// byte and the cause.
    #[test]
    fn rejects_malformed_encodings_with_offset_and_cause() {
        let mut closure = rec_closures_program(vec![
            Op::MakeClosure as u8,
            0,
            0,
            1,
            2,
            0,
            0,
            Op::Pop as u8,
            Op::Halt as u8,
        ]);
        closure.main_n_locals = 2;
        for (program, expected) in [
            (
                closure,
                "MakeClosure at offset 0 capture #0 has unknown source 2 at byte 4",
            ),
            (
                empty_program(vec![Op::Const as u8, 0]),
                "Const: truncated bytecode at offset 0, expected u16 operand at byte 1",
            ),
            (
                empty_program(vec![Op::InstallHandler as u8, 1, 0, 0, 0]),
                "InstallHandler: truncated bytecode at offset 0, expected u8 operand at byte 5",
            ),
        ] {
            let err = verify_program(&program).expect_err(expected);
            assert!(err.message().contains(expected), "{}", err.message());
        }
    }
}
