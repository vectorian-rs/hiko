//! S1 deliberately accepts no caller-supplied program, handles, grants or callbacks.
use super::{CompiledProgram, FuelEntry, RuntimeError, VM, Value};
use crate::config::RunConfig;
use hiko_compile::compiler::Compiler;
use hiko_syntax::{lexer::Lexer, parser::Parser};
use std::time::Instant;

/// Pin S1 independently of the checkout; Cargo packages only crate-local files.
pub const FIXTURE: &str = include_str!("bench/local_tuple.hml");
pub const POLICY: &str = "[limits]
max_work=50000000
max_host_work=1000000
max_heap=100000
max_memory_bytes=16777216
max_io_bytes=0
max_spawns=0
";
pub const MAX_SIZE: u64 = 1_000_000;
pub const METRICS: bool = cfg!(feature = "heap-metrics");
pub const REGISTER: bool = cfg!(feature = "register-vm");
pub const OPCODES: bool = cfg!(feature = "opcode-stats");

#[derive(Debug, serde::Serialize)]
pub struct Counters {
    pub vm: u64,
    pub host: u64,
    pub allocations: u64,
    pub entry_bytes: usize,
    pub phase_peak_bytes: usize,
    pub lifetime_peak_bytes: usize,
}

#[derive(Debug)]
pub enum Reading {
    Untimed,
    Elapsed(u64),
    Counts(Counters),
}

/// Only compiled code and finite policy are reusable between executions.
pub struct LocalTuple {
    program: CompiledProgram,
    config: RunConfig,
}

impl LocalTuple {
    pub fn compile(size: u64) -> Result<Self, String> {
        if size > MAX_SIZE || OPCODES {
            return Err("unsupported size or opcode instrumentation".into());
        }
        // Like CLI probe, typecheck a generated suffix, but the client is sealed:
        // no project resolution, user declarations, imports or extension surface.
        let source = format!(
            "{FIXTURE}\nval benchInput : Int = setup {size}\nval benchThunk : Unit -> Int = fn () => probe benchInput\n"
        );
        let tokens = Lexer::new(&source, 0).tokenize().map_err(|e| e.message)?;
        let ast = Parser::new(tokens).parse_program().map_err(|e| e.message)?;
        let (program, _) = Compiler::compile(ast).map_err(|e| format!("{e:?}"))?;
        Ok(Self {
            program,
            config: RunConfig::from_toml(POLICY)?,
        })
    }

    /// Preflight and warmups use exactly the same execution without readings.
    pub fn execute(&self, measure: bool) -> Result<(i64, Reading), String> {
        let mut vm = self.config.build_vm(self.program.clone())?;
        vm.enable_output_capture();
        vm.run().map_err(|e| format!("setup: {}", e.message))?;
        Prepared::stage(vm)
            .and_then(|op| op.once(measure, Instant::now))
            .map_err(|e| e.message)
    }
}

fn invalid(message: &str) -> RuntimeError {
    RuntimeError {
        message: message.into(),
    }
}

fn settled(vm: &VM) -> Result<(), RuntimeError> {
    vm.gc_failed()?;
    if vm.cancelled
        || vm.pending_runtime_request.is_some()
        || vm.fuel_budget.is_none()
        || vm.fuel_entry.is_some()
        || vm.fuel_remaining.is_some()
        || !vm.get_output().is_empty()
    {
        return Err(invalid("expected settled pure execution"));
    }
    #[cfg(feature = "register-vm")]
    if vm.register_paid != 0 {
        return Err(invalid("unsettled register work"));
    }
    Ok(())
}

struct Prepared(VM);
impl Prepared {
    fn stage(mut vm: VM) -> Result<Self, RuntimeError> {
        settled(&vm)?;
        if vm.frames.len() != 1
            || vm.frames[0].proto_idx != usize::MAX
            || vm.frames[0].base != 0
            || vm.frames[0]
                .ip
                .checked_sub(1)
                .and_then(|i| vm.main_chunk.code.get(i))
                != Some(&(hiko_compile::op::Op::Halt as u8))
        {
            return Err(invalid("expected only halted main"));
        }
        vm.frames.clear();
        vm.stack.clear();
        vm.gc_collect_checked(&[], false)?;
        // Do not fall back to a builtin or the latest shadow version.
        let mut slots =
            vm.global_names.iter().enumerate().filter(|(_, name)| {
                name.as_ref() == "benchThunk" || name.starts_with("benchThunk$")
            });
        let Some((slot, name)) = slots.next() else {
            return Err(invalid("missing benchThunk"));
        };
        if name.as_ref() != "benchThunk" || slots.next().is_some() {
            return Err(invalid("shadowed benchThunk"));
        }
        let thunk = vm.globals[slot].ok_or_else(|| invalid("undefined benchThunk"))?;
        vm.push(thunk)?;
        vm.push(Value::Unit)?;
        vm.enter_closure(0, 1)?;
        settled(&vm)?;
        Ok(Self(vm))
    }

    fn once(
        mut self,
        measure: bool,
        now: impl Fn() -> Instant,
    ) -> Result<(i64, Reading), RuntimeError> {
        let vm = &mut self.0;
        #[cfg(feature = "heap-metrics")]
        let before = measure.then(|| {
            vm.heap.begin_test_phase();
            snapshot(vm)
        });
        let start = (measure && !METRICS).then(&now);
        {
            let entry = FuelEntry::new(vm, None)?;
            entry.vm.dispatch()?;
        } // refund the unused grant before stopping
        let interval = start.map(|start| (start, now()));
        settled(vm)?;
        let reading = if let Some((start, end)) = interval {
            let ns = end
                .checked_duration_since(start)
                .and_then(|d| u64::try_from(d.as_nanos()).ok())
                .filter(|&n| n > 0)
                .ok_or_else(|| invalid("invalid monotonic interval"))?;
            Reading::Elapsed(ns)
        } else {
            #[cfg(feature = "heap-metrics")]
            if let Some(before) = before {
                Reading::Counts(delta(vm, before)?)
            } else {
                Reading::Untimed
            }
            #[cfg(not(feature = "heap-metrics"))]
            Reading::Untimed
        };
        match vm.stack.as_slice() {
            [Value::Int(n)] if vm.frames.is_empty() => Ok((*n, reading)),
            _ => Err(invalid("expected one returned Int")),
        }
    }
}

#[cfg(feature = "heap-metrics")]
fn snapshot(vm: &VM) -> (u64, u64, u64, usize) {
    (
        vm.fuel_budget().expect("checked by settled").used(),
        vm.heap.host_work_used(),
        vm.heap.successful_allocations(),
        vm.heap.live_bytes(),
    )
}

#[cfg(feature = "heap-metrics")]
fn delta(vm: &mut VM, before: (u64, u64, u64, usize)) -> Result<Counters, RuntimeError> {
    let (fuel, host, allocations, _) = snapshot(vm);
    let sub = |end: u64, start| {
        end.checked_sub(start)
            .ok_or_else(|| invalid("counter decreased"))
    };
    let phase_peak_bytes = vm.heap.end_test_phase();
    let lifetime_peak_bytes = vm.heap.peak_bytes();
    if vm.heap.metrics_overflow()
        || before.3 > phase_peak_bytes
        || phase_peak_bytes > lifetime_peak_bytes
    {
        return Err(invalid("invalid heap metrics"));
    }
    Ok(Counters {
        vm: sub(fuel, before.0)?,
        host: sub(host, before.1)?,
        allocations: sub(allocations, before.2)?,
        entry_bytes: before.3,
        phase_peak_bytes,
        lifetime_peak_bytes,
    })
}

#[cfg(test)]
mod tests;
