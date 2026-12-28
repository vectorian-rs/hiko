//! Fixed profiles for #203, not wall-clock benchmarks or global quota minima.
//!
//! Setup imports and tail-builds input, roots both input and thunk in globals,
//! completes main, then collects with normal VM roots. Only that completed main's
//! frames/stack are removed. Input remains rooted for the ENTIRE operation and
//! output stays on the VM stack during iterative Rust validation. This deliberately
//! retains more than a consuming caller might. Result-returning profiles include
//! constant work to eliminate the outer Result. Log keys/values have fixed one-byte width.
//!
//! Each phase uses one completed, generously fueled slice. Snapshots precede Rust
//! validation: weighted stack-opcode fuel and host-work units are separate, not
//! register instruction counts/time. Successful GC-object allocations are cumulative
//! across GC; phase peak is absolute estimated retained bytes INCLUDING garbage,
//! initialized at entry bytes. Lifetime peak is never reset; neither peak is RSS.
//!
//! Growth uses 25k/50k/100k. Fresh quota trials use a separately labeled 1k profile
//! to keep repeated CI searches bounded, varying just one absolute quota at a time.
//! Expansion caps are 4M objects/512MiB, followed by bisection and reproduction of
//! an adjacent observed fail/pass. GC is not proved monotone: this is NOT a global
//! minimum or a CLI minimum. Each phase pass is separately verified from VM creation
//! (expanded if setup needs more); 100k growth runs also use creation-time caps.
//! No exporter, GC/scheduling changes, refunds, or live-count allocation estimates.

use super::*;
use crate::test_support::compile_source_hermetic;

const WORK: u64 = 500_000_000;
const OBJECT_CAP: usize = 4_000_000;
const BYTE_CAP: usize = 512 * 1024 * 1024;
const QUOTA_SIZE: usize = 1_000;

#[derive(Clone, Copy, Debug)]
enum Output {
    Count,
    FirstError,
    Errors,
    List,
    Append,
    Pairs,

    Text,
}

struct Profile {
    name: &'static str,
    element: &'static str,
    expression: &'static str,
    output: Output,
}

const LIST: &[Profile] = &[
    Profile {
        name: "length",
        element: "n",
        expression: "List.length input",
        output: Output::Count,
    },
    Profile {
        name: "map",
        element: "n",
        expression: "List.map (fn x => x) input",
        output: Output::List,
    },
    Profile {
        name: "filter",
        element: "n",
        expression: "List.filter (fn _ => true) input",
        output: Output::List,
    },
    Profile {
        name: "append",
        element: "n",
        expression: "List.append input [~1]",
        output: Output::Append,
    },
    Profile {
        name: "take",
        element: "n",
        expression: "List.take size input",
        output: Output::List,
    },
    Profile {
        name: "zip",
        element: "n",
        expression: "List.zip input input",
        output: Output::Pairs,
    },
    Profile {
        name: "foldr",
        element: "n",
        expression: "List.foldr (fn (_, acc) => acc + 1) 0 input",
        output: Output::Count,
    },
];
const RESULTS: &[Profile] = &[
    Profile {
        name: "all",
        element: "Result.Ok n",
        expression: "Result.all input",
        output: Output::List,
    },
    Profile {
        name: "sequence",
        element: "Result.Ok n",
        expression: "Result.sequence input",
        output: Output::List,
    },
    Profile {
        name: "traverse",
        element: "n",
        expression: "Result.traverse (fn x => Result.Ok x) input",
        output: Output::List,
    },
    Profile {
        name: "validate_all",
        element: "Result.Ok n",
        expression: "Result.validate_all input",
        output: Output::List,
    },
    Profile {
        name: "validate_traverse",
        element: "n",
        expression: "Result.validate_traverse (fn x => Result.Ok x) input",
        output: Output::List,
    },
    Profile {
        name: "validate_all_errors",
        element: "Result.Err n",
        expression: "Result.validate_all input",
        output: Output::Errors,
    },
    Profile {
        name: "validate_traverse_errors",
        element: "n",
        expression: "Result.validate_traverse (fn x => Result.Err x) input",
        output: Output::Errors,
    },
    Profile {
        name: "all_first_error",
        element: "if n = 1 then Result.Err n else Result.Ok n",
        expression: "Result.all input",
        output: Output::FirstError,
    },
    Profile {
        name: "sequence_first_error",
        element: "if n = 1 then Result.Err n else Result.Ok n",
        expression: "Result.sequence input",
        output: Output::FirstError,
    },
    Profile {
        name: "traverse_first_error",
        element: "n",
        expression: "Result.traverse (fn x => Result.Err x) input",
        output: Output::FirstError,
    },
];
const KV: &[Profile] = &[Profile {
    name: "kv",
    element: "(\"k\", \"v\")",
    expression: "Log.kv \"m\" input",
    output: Output::Text,
}];

#[derive(Clone, Copy, Debug)]
enum Fixture {
    List,
    Result,
    Testing,
    Log,
}

impl Fixture {
    fn profiles(self) -> &'static [Profile] {
        let (profiles, names): (_, &[&str]) = match self {
            Self::List => (
                LIST,
                &["length", "map", "filter", "append", "take", "zip", "foldr"],
            ),
            Self::Result | Self::Testing => (
                RESULTS,
                &[
                    "all",
                    "sequence",
                    "traverse",
                    "validate_all",
                    "validate_traverse",
                    "validate_all_errors",
                    "validate_traverse_errors",
                    "all_first_error",
                    "sequence_first_error",
                    "traverse_first_error",
                ],
            ),
            Self::Log => (KV, &["kv"]),
        };
        assert_eq!(profiles.iter().map(|p| p.name).collect::<Vec<_>>(), names);
        profiles
    }

    fn imports(self) -> &'static str {
        match self {
            Self::List => "import Std.List",
            Self::Result => "import Std.Result",
            Self::Testing => "import Std.Testing\nimport Std.Result",
            Self::Log => "import Std.Log",
        }
    }
}

fn eliminate(fixture: Fixture, profile: &Profile, operation: &str) -> String {
    let testing = matches!(fixture, Fixture::Testing);
    let trap = match (testing, profile.output) {
        (true, _) => r#"Testing.fail "unexpected Ok""#,
        (false, Output::FirstError) => "1 / 0",
        (false, _) => "[1 / 0]",
    };
    if matches!(profile.output, Output::FirstError) {
        format!("Result.fold (fn _ => {trap}) (fn err => err) ({operation})")
    } else if matches!(profile.output, Output::Errors) {
        format!("Result.fold (fn _ => {trap}) (fn errs => errs) ({operation})")
    } else {
        let trap = if testing {
            r#"Testing.fail "unexpected Err""#
        } else {
            trap
        };
        format!("Result.unwrap_or_else (fn _ => {trap}) ({operation})")
    }
}

fn wrong_arms(fixture: Fixture) {
    for profile in fixture.profiles() {
        let unexpected_ok = matches!(profile.output, Output::Errors | Output::FirstError);
        let (input, message) = if unexpected_ok {
            ("Result.Ok [1]", "unexpected Ok")
        } else {
            ("Result.Err 1", "unexpected Err")
        };
        let message = if matches!(fixture, Fixture::Testing) {
            message
        } else {
            "division by zero"
        };
        let program = compile_source_hermetic(&format!(
            "{}\nval answer = {}",
            fixture.imports(),
            eliminate(fixture, profile, input)
        ));
        for engine in engines() {
            let mut vm = vm_for(&program, engine);
            expect_error(&mut vm, message);
            println!(
                "wrong-arm {fixture:?} {engine:?} {} {message}",
                profile.name
            );
        }
    }
}

fn expect_error(vm: &mut VM, expected: &str) {
    match vm.run_slice(WORK) {
        RunResult::Failed(ProcessFailure::RuntimeError(message)) => assert_eq!(message, expected),
        other => panic!("expected {expected}: {other:?}"),
    }
}

#[derive(Clone, Copy, Debug)]
enum Engine {
    Stack,
    #[cfg(feature = "register-vm")]
    Translated,
}

fn engines() -> Vec<Engine> {
    vec![
        Engine::Stack,
        #[cfg(feature = "register-vm")]
        Engine::Translated,
    ]
}

fn vm_for(program: &CompiledProgram, engine: Engine) -> VM {
    #[cfg(feature = "register-vm")]
    let mut vm = {
        let codes = register_check::both_codes(program).unwrap();
        let code = match engine {
            Engine::Stack => &codes[0],
            Engine::Translated => &codes[1],
        };
        VM::from_parts(program.clone(), None, Arc::clone(code))
    };
    #[cfg(not(feature = "register-vm"))]
    let mut vm = {
        let _ = engine;
        VM::new(program.clone())
    };
    vm.register_builtins();
    vm
}

fn profile_source(fixture: Fixture, profile: &Profile, size: usize) -> String {
    let expression = match fixture {
        Fixture::Result | Fixture::Testing => eliminate(fixture, profile, profile.expression),
        _ => profile.expression.to_owned(),
    };
    format!(
        "{}\n\
         val size : Natural = {size}\n\
         fun build (n, acc) = if n = 0 then acc else build (n - 1, ({}) :: acc)\n\
         val input = build (size, [])\n\
         val thunk = fn () => {}\n",
        fixture.imports(),
        profile.element,
        expression
    )
}

#[derive(Clone, Copy, Debug)]
enum Quota {
    Objects,
    Bytes,
}

impl Quota {
    fn cap(self) -> usize {
        match self {
            Self::Objects => OBJECT_CAP,
            Self::Bytes => BYTE_CAP,
        }
    }

    fn install(self, vm: &mut VM, limit: usize) {
        match self {
            Self::Objects => vm.set_max_heap(limit),
            Self::Bytes => vm.set_max_memory_bytes(limit),
        }
    }

    fn entry(self, vm: &VM) -> usize {
        match self {
            Self::Objects => vm.heap.live_count(),
            Self::Bytes => vm.heap.live_bytes(),
        }
    }

    fn expected_failure(self, failure: &ProcessFailure) -> bool {
        match (self, failure) {
            (Self::Objects, ProcessFailure::HeapObjectLimitExceeded { .. }) => true,
            (Self::Bytes, ProcessFailure::RuntimeError(message)) => message
                .strip_prefix("string_join: ")
                .unwrap_or(message)
                .starts_with("memory limit exceeded:"),
            _ => false,
        }
    }
}

fn prepared(
    program: &CompiledProgram,
    engine: Engine,
    creation_quota: Option<(Quota, usize)>,
) -> Result<VM, ProcessFailure> {
    let mut vm = vm_for(program, engine);
    vm.set_max_heap(OBJECT_CAP);
    vm.set_max_memory_bytes(BYTE_CAP);
    if let Some((quota, limit)) = creation_quota {
        quota.install(&mut vm, limit);
    }
    match vm.run_slice(WORK) {
        RunResult::Done => (),
        RunResult::Failed(failure) => return Err(failure),
        other => panic!("setup did not complete: {other:?}"),
    }
    assert!(vm.pending_runtime_request.is_none());
    assert!(
        !vm.cancelled
            && vm.fuel_remaining.is_none()
            && vm.fuel_entry.is_none()
            && vm.fuel_budget.is_none()
    );
    #[cfg(feature = "register-vm")]
    assert_eq!(vm.register_paid, 0);
    // Only a completed main frame may be discarded; no suspended call state.
    assert_eq!(vm.frames.len(), 1);
    assert_eq!(vm.frames[0].proto_idx, usize::MAX);
    vm.frames.clear();
    vm.stack.clear();
    for name in ["input", "thunk"] {
        let slot = vm
            .global_names
            .iter()
            .position(|s| s.as_ref() == name)
            .unwrap();
        assert!(matches!(vm.globals[slot], Some(Value::Heap(_))));
    }
    vm.gc_collect_with_extra_roots(std::iter::empty()).unwrap();
    Ok(vm)
}

#[derive(Debug)]
struct Sample {
    fuel: u64,
    host_work: u64,
    allocations: u64,
    entry_objects: usize,
    entry_bytes: usize,
    phase_peak_bytes: usize,
    lifetime_peak_bytes: usize,
}

fn invoke(vm: &mut VM) -> Result<Sample, ProcessFailure> {
    let slot = vm
        .global_names
        .iter()
        .position(|s| s.as_ref() == "thunk")
        .unwrap();
    let Some(Value::Heap(reference)) = vm.globals[slot] else {
        panic!("missing thunk")
    };
    let HeapObject::Closure {
        proto_idx,
        captures,
    } = vm.heap.get(reference).unwrap()
    else {
        panic!("not a closure")
    };
    let (proto_idx, captures) = (*proto_idx, Arc::clone(captures));
    let allocations = vm.heap.successful_allocations();
    let host_work = vm.heap.host_work_used();
    let entry_objects = vm.heap.live_count();
    let entry_bytes = vm.heap.live_bytes();
    vm.heap.begin_test_phase();
    vm.set_max_work(WORK);
    vm.setup_closure_call(proto_idx, &captures);
    let outcome = vm.run_slice(WORK);
    let sample = Sample {
        fuel: vm.fuel_budget.as_ref().unwrap().used(),
        host_work: vm.heap.host_work_used() - host_work,
        allocations: vm.heap.successful_allocations() - allocations,
        entry_objects,
        entry_bytes,
        phase_peak_bytes: vm.heap.end_test_phase(),
        lifetime_peak_bytes: vm.heap.peak_bytes(),
    };
    match outcome {
        RunResult::Done => {
            assert!(vm.frames.is_empty());
            assert_eq!(vm.stack.len(), 1);
            assert!(sample.entry_objects > 0);
            assert!(sample.phase_peak_bytes >= sample.entry_bytes);
            assert!(sample.lifetime_peak_bytes >= sample.phase_peak_bytes);
            Ok(sample)
        }
        RunResult::Failed(failure) => Err(failure),
        other => panic!("operation did not complete: {other:?}"),
    }
}

fn int(value: Value) -> i64 {
    match value {
        Value::Int(n) => n,
        other => panic!("expected integer: {other:?}"),
    }
}

fn text<'a>(vm: &'a VM, value: &Value) -> &'a str {
    match value {
        Value::Heap(reference) => match vm.heap.get(*reference).unwrap() {
            HeapObject::String(s) => s,
            other => panic!("expected string: {other:?}"),
        },
        other => panic!("expected heap value: {other:?}"),
    }
}

fn validate(vm: &VM, profile: &Profile, size: usize) {
    let value = *vm.stack.last().unwrap();
    if matches!(profile.output, Output::Count | Output::FirstError) {
        let expected = if matches!(profile.output, Output::FirstError) {
            1
        } else {
            size as i64
        };
        assert_eq!(int(value), expected);
        return;
    }
    if matches!(profile.output, Output::Text) {
        let bytes = text(vm, &value).as_bytes();
        assert_eq!(bytes.len(), 1 + size * 4);
        assert_eq!(bytes[0], b'm');
        let (chunks, remainder) = bytes[1..].as_chunks::<4>();
        assert!(remainder.is_empty());
        assert!(chunks.iter().all(|chunk| chunk == b" k=v"));
        return;
    }
    let mut tail = value;
    let mut count = 0;
    loop {
        let Value::Heap(reference) = tail else {
            panic!("expected list")
        };
        let HeapObject::Data { tag, fields } = vm.heap.get(reference).unwrap() else {
            panic!("expected list data")
        };
        if *tag == TAG_NIL {
            assert!(fields.is_empty());
            break;
        }
        assert_eq!(*tag, TAG_CONS);
        assert_eq!(fields.len(), 2);
        match profile.output {
            Output::Pairs => {
                let Value::Heap(pair) = fields[0] else {
                    panic!("expected pair")
                };
                let HeapObject::Tuple(pair) = vm.heap.get(pair).unwrap() else {
                    panic!("expected tuple")
                };
                assert_eq!(pair.len(), 2);
                assert_eq!(int(pair[0]), (count + 1) as i64);
                assert_eq!(int(pair[1]), (count + 1) as i64);
            }

            Output::Append if count == size => assert_eq!(int(fields[0]), -1),
            _ => assert_eq!(int(fields[0]), (count + 1) as i64),
        }
        count += 1;
        assert!(count <= size * 4 + 1, "cyclic/oversized output");
        tail = fields[1];
    }
    let expected = match profile.output {
        Output::Append => size + 1,
        _ => size,
    };
    assert_eq!(count, expected, "{}", profile.name);
}

// Only tiny callback VMs get a private dispatch entry. The observer is scoped to
// the synchronous calling thread; never retain a TLS borrow across delegation.
use crate::value::BuiltinFn;
use std::cell::RefCell;

struct Recording {
    saved: BuiltinFn,
    visits: Vec<i64>,
}
thread_local! {
    static RECORDING: RefCell<Option<Recording>> = const { RefCell::new(None) };
}

fn record_visit(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let saved = RECORDING.with_borrow_mut(|state| {
        let recording = state.as_mut().expect("visit outside recorder scope");
        let [Value::Int(x)] = args else {
            panic!("unexpected visit {args:?}")
        };
        recording.visits.push(*x);
        recording.saved
    });
    saved(args, heap)
}

struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        RECORDING.take();
    }
}

fn recorded(mut vm: VM, run: impl FnOnce(&mut VM, BuiltinFn)) -> Vec<i64> {
    let table = Arc::make_mut(&mut vm.builtins);
    let id = table.by_name["natural_to_int"] as usize;
    assert_eq!(table.kinds[id], BuiltinKind::Plain);
    let entry = &mut table.entries[id];
    assert_eq!(entry.name.as_ref(), "natural_to_int");
    let saved = entry.func;
    RECORDING.with_borrow_mut(|state| {
        assert!(state.is_none(), "nested recorder");
        *state = Some(Recording {
            saved,
            visits: Vec::new(),
        });
    });
    let _reset = Scope;
    entry.func = record_visit;
    run(&mut vm, saved);
    RECORDING.take().unwrap().visits
}

#[test]
fn stdlib_recorder_isolation() {
    let program = compile_source_hermetic("val answer = 1");
    for engine in engines() {
        let trace = recorded(vm_for(&program, engine), |vm, saved| {
            let id = vm.builtins.by_name["natural_to_int"] as usize;
            for call in [saved, vm.builtins.entries[id].func] {
                assert_eq!(
                    call(&[Value::Int(-1)], &mut vm.heap).unwrap_err(),
                    "expected an integer in the Natural range"
                );
            }
            // Another thread must be able to enter while this scope is live.
            std::thread::spawn(move || {
                let other = vm_for(&compile_source_hermetic("val answer = 1"), engine);
                assert_eq!(
                    recorded(other, |vm, _| {
                        assert_eq!(
                            int(record_visit(&[Value::Int(7)], &mut vm.heap).unwrap()),
                            7
                        );
                    }),
                    [7]
                );
            })
            .join()
            .unwrap();
        });
        assert_eq!(trace, [-1]);
        // Catch only a synthetic scope unwind, never a language outcome.
        let unwind = std::panic::catch_unwind(|| {
            let vm = vm_for(&compile_source_hermetic("val answer = 1"), engine);
            recorded(vm, |_, _| {
                std::panic::resume_unwind(Box::new("scope unwind"))
            });
        });
        assert_eq!(
            unwind.unwrap_err().downcast_ref::<&str>(),
            Some(&"scope unwind")
        );
        assert!(RECORDING.with_borrow(Option::is_none));
        assert!(recorded(vm_for(&program, engine), |_, _| {}).is_empty());
    }
}

const PURE_IMPORTS: &str =
    "import Std.List\nimport Std.Natural\nimport Std.Option\nimport Std.Result";
// HML equality does not cover lists or variants. Pin both sides to the same
// concrete type and compare the rooted globals structurally, as for callbacks.
fn check_values(mut source: String, cases: &[(&str, &str, &str)]) {
    use std::fmt::Write;
    for (i, (ty, actual, expected)) in cases.iter().enumerate() {
        writeln!(
            source,
            "\nval actual{i} : {ty} = {actual}\nval expected{i} : {ty} = {expected}"
        )
        .unwrap();
    }
    let program = compile_source_hermetic(&source);
    for engine in engines() {
        let mut vm = vm_for(&program, engine);
        completed(&mut vm);
        for (i, (_, actual, expected)) in cases.iter().enumerate() {
            assert!(
                values_equal(
                    *vm.get_global(&format!("actual{i}")).unwrap(),
                    *vm.get_global(&format!("expected{i}")).unwrap(),
                    &vm.heap
                ),
                "{engine:?} {actual} expected {expected}"
            );
            println!("{engine:?} {actual} = {expected}");
        }
    }
}
const EMPTY_TRAPS: &str = r#"
fun empty_predicate () = (1 / 0) = 0
fun empty_fold () = 1 / 0
fun empty_traverse () = Result.Ok (1 / 0)
fun empty_validate () = Result.Ok (1 / 0)
"#;

fn completed(vm: &mut VM) {
    let outcome = vm.run_slice(WORK);
    assert!(matches!(outcome, RunResult::Done), "{outcome:?}");
}

#[test]
fn stdlib_semantic_controls_and_callback_order() {
    check_values(
        format!(
            r#"{PURE_IMPORTS}
{EMPTY_TRAPS}
fun range (n, acc) = if n = 0 then acc else range (n - 1, n :: acc)
val input = range (100000, [])"#
        ),
        &[
            ("Int", "Natural.to_int (List.length input)", "100000"),
            ("Natural", "List.length []", "Natural.zero"),
            ("List(Int)", "List.map (fn x => x + 1) []", "[]"),
            (
                "List(Int)",
                "List.filter (fn _ => empty_predicate ()) []",
                "[]",
            ),
            ("List(Int)", "List.filter (fn _ => false) [1, 2]", "[]"),
            ("Int", "List.foldr (fn _ => empty_fold ()) 7 []", "7"),
            ("List(Int)", "List.append [] [4]", "[4]"),
            ("List(Int)", "List.append [1, 2] [3, 4]", "[1, 2, 3, 4]"),
            ("List(Int)", "List.take 0 [1, 2, 3]", "[]"),
            ("List(Int)", "List.take 2 [1, 2, 3]", "[1, 2]"),
            ("List(Int)", "List.take 4 [1, 2, 3]", "[1, 2, 3]"),
            (
                "Option.Option(Int)",
                "List.nth 99999 input",
                "Option.Some 100000",
            ),
            (
                "Option.Option(Int)",
                "List.last input",
                "Option.Some 100000",
            ),
            ("List(Int)", "List.drop 99999 input", "[100000]"),
            ("List(Int * Int)", "List.zip [] [1]", "[]"),
            ("List(Int * Int)", "List.zip [1, 2] [3]", "[(1, 3)]"),
            ("List(Int * Int)", "List.zip [1] [2, 3]", "[(1, 2)]"),
            (
                "Result.Result(List(Int), String)",
                "Result.all []",
                "Result.Ok []",
            ),
            (
                "Result.Result(List(Int), String)",
                "Result.sequence []",
                "Result.Ok []",
            ),
            (
                "Result.Result(List(Int), String)",
                "Result.traverse (fn _ => empty_traverse ()) []",
                "Result.Ok []",
            ),
            (
                "Result.Result(List(Int), List(Int))",
                "Result.validate_all []",
                "Result.Ok []",
            ),
            (
                "Result.Result(List(Int), List(Int))",
                "Result.validate_traverse (fn _ => empty_validate ()) []",
                "Result.Ok []",
            ),
            (
                "Result.Result(List(Int), String)",
                "Result.all [Result.Err \"first\", Result.Err \"second\"]",
                "Result.Err \"first\"",
            ),
            (
                "Result.Result(List(Int), String)",
                "Result.sequence [Result.Ok 1, Result.Err \"first\", Result.Err \"second\"]",
                "Result.Err \"first\"",
            ),
            (
                "Result.Result(List(Int), String)",
                "Result.all [Result.Ok 1, Result.Ok 2]",
                "Result.Ok [1, 2]",
            ),
            (
                "Result.Result(List(Int), List(Int))",
                "Result.validate_all [Result.Ok 0, Result.Err 1, Result.Ok 2, Result.Err 3]",
                "Result.Err [1, 3]",
            ),
            (
                "Result.Result(List(Int), List(Int))",
                "Result.validate_all [Result.Ok 1, Result.Ok 2]",
                "Result.Ok [1, 2]",
            ),
        ],
    );
    for call in [
        "List.filter (fn _ => empty_predicate ()) [1]",
        "List.foldr (fn _ => empty_fold ()) 7 [1]",
        "Result.traverse (fn _ => empty_traverse ()) [1]",
        "Result.validate_traverse (fn _ => empty_validate ()) [1]",
    ] {
        let program = compile_source_hermetic(&format!(
            "{PURE_IMPORTS}\n{EMPTY_TRAPS}\nval answer = {call}"
        ));
        for engine in engines() {
            expect_error(&mut vm_for(&program, engine), "division by zero");
        }
    }
    for &(call, value, visits) in SEMANTICS {
        paired(call, Ok(value), visits);
    }
}

const SEMANTICS: &[(&str, &str, &[i64])] = &[
    ("List.map visit [1, 2, 3]", "[1, 2, 3]", &[1, 2, 3]),
    (
        "List.filter (fn x => visit x mod 2 = 1) [1, 2, 3]",
        "[1, 3]",
        &[1, 2, 3],
    ),
    (
        "List.foldr (fn (x, acc) => visit x :: acc) [] [1, 2, 3]",
        "[1, 2, 3]",
        &[3, 2, 1],
    ),
    (
        "Result.traverse (fn x => if visit x = 2 then Result.Err x else Result.Ok x) [1, 2, 3]",
        "Result.Err 2",
        &[1, 2],
    ),
    (
        "Result.validate_traverse (fn x => if visit x mod 2 = 1 then Result.Err x else Result.Ok x) [1, 2, 3, 4, 5]",
        "Result.Err [1, 3, 5]",
        &[1, 2, 3, 4, 5],
    ),
    ("List.map visit [1, 2, 3]", "[1, 2, 3]", &[1, 2, 3]),
    (
        "List.find (fn x => (visit x) > 1) [1, 2, 3]",
        "Option.Some 2",
        &[1, 2],
    ),
    ("Option.get_or (visit 7) (Option.Some 42)", "42", &[7]),
    ("Option.or_else fallback Option.None", "Option.Some 8", &[8]),
    (
        "Option.or_else fallback (Option.Some 42)",
        "Option.Some 42",
        &[],
    ),
    ("Option.unwrap_or_else default Option.None", "9", &[9]),
    ("Option.unwrap_or_else default (Option.Some 42)", "42", &[]),
    ("Result.tee tap (Result.Ok 10)", "Result.Ok 10", &[10]),
    ("Result.tee tap (Result.Err 11)", "Result.Err 11", &[]),
    ("Result.tee_err tap (Result.Ok 12)", "Result.Ok 12", &[]),
    ("Result.tee_err tap (Result.Err 13)", "Result.Err 13", &[13]),
    ("List.map visit []", "[]", &[]),
    ("List.map visit [1]", "[1]", &[1]),
    ("List.map visit [1,1]", "[1,1]", &[1, 1]),
];

// Err is a terminal exception, not an HML Result.Err value.
type Outcome = Result<&'static str, &'static str>;
const DIV_ZERO: &str = "division by zero";
const SENTINEL: &str = "sentinel";
const CONVERSION: &str = "Natural.to_int n";
const PRINT: &str = r#"Stdio.println (case x of
    1 => "1" | 2 => "2" | 3 => "3" | 4 => "4" | 5 => "5" | 6 => "6" | 7 => "7"
    | 8 => "8" | 9 => "9" | 10 => "10" | 11 => "11" | 12 => "12" | 13 => "13" | _ => "unexpected")"#;
const FORMATTED: &str = "Stdio.println (Int.to_string x)";

fn callback_source(call: &str, outcome: Outcome, observer: &str) -> String {
    let mut imports = String::new();
    let visit = match observer {
        PRINT | FORMATTED => {
            imports.push_str("import Std.Stdio\n");
            if observer == FORMATTED {
                imports.push_str("import Std.Int\n");
            }
            observer.to_owned()
        }
        _ => format!("case x of n in Natural => {observer} | _ => 1 / 0"),
    };
    let result = match outcome {
        Err(SENTINEL) => {
            imports.push_str("import Std.Testing\n");
            r#"if x = 2 then Testing.fail "sentinel" else x"#
        }
        Err(DIV_ZERO) => "if x = 2 then 1 / 0 else x",
        Err(other) => panic!("unknown terminal error {other}"),
        Ok(_) => "x",
    };
    if observer == FORMATTED {
        return format!(
            "{imports}import Std.List\nimport Std.Result\n\
            fun visit (x : Int) = let val _ = {visit} in\n\
            {result} end\nval answer = {call}"
        );
    }
    let expected = match outcome {
        Ok(value) => format!("\nval expected = {value}"),
        Err(_) => String::new(),
    };
    format!(
        "{imports}{PURE_IMPORTS}\n\
        fun visit (x : Int) = let val _ = {visit} in {result} end\n\
        fun fallback () = Option.Some (visit 8)\n\
        fun default () = visit 9\n\
        fun tap x = let val _ = visit x in () end\n\
        val answer = {call}{expected}"
    )
}

fn check_callback(vm: &mut VM, outcome: Outcome) {
    match outcome {
        Ok(_) => {
            completed(vm);
            assert!(values_equal(
                *vm.get_global("answer").unwrap(),
                *vm.get_global("expected").unwrap(),
                &vm.heap
            ));
        }
        Err(error) => {
            expect_error(vm, error);
            assert!(vm.get_global("answer").is_none());
        }
    }
}

fn paired(call: &str, outcome: Outcome, visits: &[i64]) {
    let program = compile_source_hermetic(&callback_source(call, outcome, CONVERSION));
    let background = compile_source_hermetic(&callback_source(call, outcome, "x"));
    for engine in engines() {
        let vm = vm_for(&program, engine);
        #[cfg(feature = "register-vm")]
        {
            let index = program
                .functions
                .iter()
                .position(|p| p.name.as_deref() == Some("visit"))
                .unwrap();
            println!(
                "{engine:?} visit translated={}",
                vm.register_code.is_register(index)
            );
        }
        let trace = recorded(vm, |vm, _| check_callback(vm, outcome));
        assert_eq!(trace, visits, "{engine:?} {call}");
        // The same workload without the visit conversion must be silent. Run
        // the original in an untouched VM while the recorder is still live.
        let interference = recorded(vm_for(&background, engine), |vm, _| {
            check_callback(vm, outcome);
            check_callback(&mut vm_for(&program, engine), outcome);
        });
        assert_eq!(
            interference,
            Vec::<i64>::new(),
            "background {engine:?} {call}"
        );
        println!("{engine:?} {call} {outcome:?} visits={trace:?} background={interference:?}");
    }
}

#[cfg(feature = "builtin-stdio")]
fn printed(call: &str, outcome: Outcome, visits: &[i64], observer: &str) {
    let program = compile_source_hermetic(&callback_source(call, outcome, observer));
    let expected: Vec<_> = visits.iter().map(|x| format!("{x}\n")).collect();
    for engine in engines() {
        let mut vm = vm_for(&program, engine);
        vm.enable_output_capture();
        check_callback(&mut vm, outcome);
        assert_eq!(vm.get_output(), expected, "{engine:?} {call}");
        println!("{engine:?} {call} {outcome:?} output={:?}", vm.get_output());
    }
}

#[cfg(feature = "builtin-stdio")]
#[test]
fn stdlib_semantic_controls_and_callback_order_stdio() {
    for &(call, value, visits) in SEMANTICS {
        printed(call, Ok(value), visits, PRINT);
    }
}

const FAILURES: &[(&str, &str, &[i64])] = &[
    ("List.map visit [1, 2, 3]", "[1, 2, 3]", &[1, 2, 3]),
    (
        "List.filter (fn x => visit x = 1) [1, 2, 3]",
        "[1]",
        &[1, 2, 3],
    ),
    (
        "List.find (fn x => visit x > 1) [1, 2, 3]",
        "Option.Some 2",
        &[1, 2],
    ),
    (
        "Result.traverse (fn x => Result.Ok (visit x)) [1, 2, 3]",
        "Result.Ok [1, 2, 3]",
        &[1, 2, 3],
    ),
    (
        "Result.validate_traverse (fn x => Result.Ok (visit x)) [1, 2, 3]",
        "Result.Ok [1, 2, 3]",
        &[1, 2, 3],
    ),
    (
        "List.foldr (fn (x, acc) => visit x + acc) 0 [1, 2, 3]",
        "6",
        &[3, 2, 1],
    ),
];

#[test]
fn stdlib_callback_failure_order() {
    for &(call, value, visits) in FAILURES {
        paired(call, Err(DIV_ZERO), &visits[..2]);
        paired(call, Ok(value), visits);
    }
}
#[cfg(feature = "builtin-testing")]
#[test]
fn stdlib_callback_failure_order_testing() {
    for &(call, _, visits) in FAILURES {
        paired(call, Err(SENTINEL), &visits[..2]);
    }
}
#[cfg(feature = "builtin-stdio")]
#[test]
fn stdlib_callback_failure_order_stdio() {
    for &(call, _, visits) in FAILURES {
        printed(call, Err(DIV_ZERO), &visits[..2], PRINT);
    }
}
#[cfg(all(feature = "builtin-stdio", feature = "builtin-testing"))]
#[test]
fn stdlib_callback_failure_order_stdio_testing() {
    for &(call, _, visits) in FAILURES {
        printed(call, Err(SENTINEL), &visits[..2], PRINT);
    }
}
#[cfg(all(
    feature = "builtin-stdio",
    feature = "builtin-testing",
    feature = "builtin-convert"
))]
#[test]
fn stdlib_callback_failure_order_formatted() {
    for &(call, _, visits) in FAILURES {
        printed(call, Err(SENTINEL), &visits[..2], FORMATTED);
    }
}

#[cfg(all(
    feature = "builtin-env",
    feature = "builtin-stdio",
    feature = "builtin-time",
    feature = "builtin-convert",
    feature = "builtin-string"
))]
#[test]
fn stdlib_semantic_controls_and_callback_order_kv() {
    check_values(
        "import Std.Log".into(),
        &[
            ("String", r#"Log.kv "m" []"#, r#""m""#),
            (
                "String",
                r#"Log.kv "m" [("a", "1"), ("b", "2")]"#,
                r#""m a=1 b=2""#,
            ),
        ],
    );
}

fn full_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/run/test_stdlib_stack_safe.hml")
}

#[cfg(all(
    all(
        feature = "builtin-env",
        feature = "builtin-stdio",
        feature = "builtin-time",
        feature = "builtin-convert",
        feature = "builtin-string"
    ),
    feature = "builtin-testing",
    feature = "builtin-system"
))]
#[test]
fn stdlib_semantic_controls_and_callback_order_full_file() {
    let program = crate::test_support::compile_file_hermetic(&full_path());
    let expected = [
        "map",
        "1",
        "2",
        "3",
        "filter",
        "1",
        "2",
        "3",
        "foldr",
        "3",
        "2",
        "1",
        "traverse",
        "1",
        "2",
        "validate",
        "1",
        "2",
        "3",
        "4",
        "5",
        "visit-map",
        "1",
        "2",
        "3",
        "visit-find",
        "1",
        "2",
        "visit-fallback",
        "7",
        "8",
        "9",
        "visit-taps",
        "10",
        "13",
    ];
    for engine in engines() {
        let mut vm = vm_for(&program, engine);
        vm.enable_output_capture();
        assert!(matches!(vm.run_slice(WORK), RunResult::Done));
        let expected: Vec<_> = expected.iter().map(|line| format!("{line}\n")).collect();
        assert_eq!(vm.get_output(), expected, "{engine:?}");
        println!("full-file {engine:?} {:?}", vm.get_output());
    }
}

// Exercise the actual disabled fixtures as well as each isolated public
// import, so the first missing dependency cannot mask another missing leaf.
#[cfg(not(all(
    all(
        feature = "builtin-env",
        feature = "builtin-stdio",
        feature = "builtin-time",
        feature = "builtin-convert",
        feature = "builtin-string"
    ),
    feature = "builtin-testing",
    feature = "builtin-system"
)))]
mod unavailable {
    use super::*;
    use hiko_compile::compiler::{CompileError, Compiler};
    use hiko_syntax::{lexer::Lexer, parser::Parser};

    fn rejected(source: &str, path: &std::path::Path, leaf: &str) {
        let (feature, name) = match leaf {
            "Env" => ("env", "getenv"),
            "Int" => ("convert", "int_to_string"),
            "Stdio" => ("stdio", "println"),
            "Time" => ("time", "epoch"),
            "String" => ("string", "string_join"),
            "Testing" | "SystemPanic" => ("testing", "panic"),
            "SystemExit" => ("system", "exit"),
            _ => panic!("unknown leaf {leaf}"),
        };
        let tokens = Lexer::new(source, 0).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let result = Compiler::compile_file_with_options(
            program,
            path,
            crate::test_support::hermetic_loader_options(),
        );
        let Err(CompileError::Codegen(message)) = result else {
            panic!("expected missing {leaf}: {:?}", result.err())
        };
        assert_eq!(
            message,
            format!(
                "internal builtin module '__Builtin.{leaf}' is not available in this build of hiko; enable cargo feature 'builtin-{feature}'"
            )
        );
        // No executable was produced. Check registration separately, without running a VM.
        let vm = vm_for(&compile_source_hermetic("val answer = 1"), Engine::Stack);
        assert!(!vm.builtins.by_name.contains_key(name));
        println!("{message}; {name} absent");
    }

    #[cfg(not(all(
        all(
            feature = "builtin-env",
            feature = "builtin-stdio",
            feature = "builtin-time",
            feature = "builtin-convert",
            feature = "builtin-string"
        ),
        feature = "builtin-testing"
    )))]
    fn inline(source: &str, leaf: &str) {
        rejected(
            source,
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("inline.hml"),
            leaf,
        );
    }

    #[cfg(not(feature = "builtin-env"))]
    #[test]
    fn env_unavailable() {
        inline("import Std.Env", "Env");
    }
    #[cfg(not(feature = "builtin-convert"))]
    #[test]
    fn int_unavailable() {
        inline("import Std.Int", "Int");
    }
    #[cfg(not(feature = "builtin-stdio"))]
    #[test]
    fn stdio_unavailable() {
        inline("import Std.Stdio", "Stdio");
    }
    #[cfg(not(feature = "builtin-time"))]
    #[test]
    fn time_unavailable() {
        inline("import Std.Time", "Time");
    }
    #[cfg(not(feature = "builtin-string"))]
    #[test]
    fn string_unavailable() {
        inline("import Std.String", "String");
    }
    #[cfg(not(feature = "builtin-testing"))]
    #[test]
    fn testing_unavailable() {
        inline("import Std.Testing", "Testing");
    }
    #[cfg(not(feature = "builtin-testing"))]
    #[test]
    fn testing_result_and_callback_unavailable() {
        inline(
            &profile_source(Fixture::Testing, &RESULTS[0], QUOTA_SIZE),
            "Testing",
        );
        inline(
            &callback_source(FAILURES[0].0, Err(SENTINEL), CONVERSION),
            "Testing",
        );
    }
    #[cfg(not(feature = "builtin-stdio"))]
    #[test]
    fn stdio_semantics_and_callback_unavailable() {
        inline(
            &callback_source(SEMANTICS[0].0, Ok(SEMANTICS[0].1), PRINT),
            "Stdio",
        );
        inline(
            &callback_source(FAILURES[0].0, Err(DIV_ZERO), PRINT),
            "Stdio",
        );
    }
    #[cfg(not(all(feature = "builtin-stdio", feature = "builtin-testing")))]
    #[test]
    fn stdio_testing_unavailable() {
        let leaf = if cfg!(feature = "builtin-stdio") {
            "Testing"
        } else {
            "Stdio"
        };
        inline(&callback_source(FAILURES[0].0, Err(SENTINEL), PRINT), leaf);
    }
    #[cfg(not(all(
        feature = "builtin-stdio",
        feature = "builtin-testing",
        feature = "builtin-convert"
    )))]
    #[test]
    fn formatted_unavailable() {
        let leaf = if !cfg!(feature = "builtin-stdio") {
            "Stdio"
        } else if !cfg!(feature = "builtin-convert") {
            "Int"
        } else {
            "Testing"
        };
        inline(
            &callback_source(FAILURES[0].0, Err(SENTINEL), FORMATTED),
            leaf,
        );
    }

    // Std.Log imports in traversal order. Also covers the register-only kv sibling.
    fn log_missing() -> Option<&'static str> {
        if !cfg!(feature = "builtin-env") {
            Some("Env")
        } else if !cfg!(feature = "builtin-convert") {
            Some("Int")
        } else if !cfg!(feature = "builtin-stdio") {
            Some("Stdio")
        } else if !cfg!(feature = "builtin-time") {
            Some("Time")
        } else if !cfg!(feature = "builtin-string") {
            Some("String")
        } else {
            None
        }
    }
    #[cfg(not(all(
        feature = "builtin-env",
        feature = "builtin-stdio",
        feature = "builtin-time",
        feature = "builtin-convert",
        feature = "builtin-string"
    )))]
    #[test]
    fn kv_unavailable() {
        inline(
            &profile_source(Fixture::Log, &KV[0], QUOTA_SIZE),
            log_missing().unwrap(),
        );
    }
    #[test]
    fn full_file_unavailable() {
        let path = full_path();
        let leaf = log_missing().unwrap_or(if cfg!(feature = "builtin-system") {
            "SystemPanic"
        } else {
            "SystemExit"
        });
        rejected(&std::fs::read_to_string(&path).unwrap(), &path, leaf);
    }
}

// A separately labeled feasible comparison for the immutable pre-change library.
// Run with baseline module sources/pins as well as the candidate; never assign
// measurements to a failed large baseline run.
#[test]
fn stdlib_small_profile_comparison() {
    small(Fixture::List);
    small(Fixture::Result);
    wrong_arms(Fixture::Result);
}
#[cfg(feature = "builtin-testing")]
#[test]
fn stdlib_small_profile_comparison_testing_result() {
    small(Fixture::Testing);
    wrong_arms(Fixture::Testing);
}
#[cfg(all(
    feature = "builtin-env",
    feature = "builtin-stdio",
    feature = "builtin-time",
    feature = "builtin-convert",
    feature = "builtin-string"
))]
#[test]
fn stdlib_small_profile_comparison_kv() {
    small(Fixture::Log);
}

fn small(fixture: Fixture) {
    for engine in engines() {
        for profile in fixture.profiles() {
            let program = compile_source_hermetic(&profile_source(fixture, profile, QUOTA_SIZE));
            let mut vm = prepared(&program, engine, None).unwrap();
            let sample = invoke(&mut vm).unwrap();
            validate(&vm, profile, QUOTA_SIZE);
            println!(
                "small-profile fixture={fixture:?} engine={engine:?} op={} n={QUOTA_SIZE} {sample:?}",
                profile.name
            );
        }
    }
}

#[test]
fn stdlib_growth_and_100k_scale() {
    growth(Fixture::List);
    growth(Fixture::Result);
}
#[cfg(feature = "builtin-testing")]
#[test]
fn stdlib_growth_and_100k_scale_testing_result() {
    growth(Fixture::Testing);
}
#[cfg(all(
    feature = "builtin-env",
    feature = "builtin-stdio",
    feature = "builtin-time",
    feature = "builtin-convert",
    feature = "builtin-string"
))]
#[test]
fn stdlib_growth_and_100k_scale_kv() {
    growth(Fixture::Log);
}

fn growth(fixture: Fixture) {
    for engine in engines() {
        for profile in fixture.profiles() {
            let mut previous = None;
            for size in [25_000, 50_000, 100_000] {
                let program = compile_source_hermetic(&profile_source(fixture, profile, size));
                let mut vm = prepared(&program, engine, None).unwrap();
                let sample = invoke(&mut vm)
                    .unwrap_or_else(|e| panic!("{} {size} {engine:?}: {e:?}", profile.name));
                validate(&vm, profile, size);
                let total = sample.fuel + sample.host_work;
                if let Some(prior) = previous {
                    assert!(
                        10 * total <= 22 * prior + 320,
                        "{}: {prior} -> {total}",
                        profile.name
                    );
                }
                assert!(sample.allocations > 0);
                println!(
                    "growth fixture={fixture:?} engine={engine:?} op={} n={size} {sample:?}",
                    profile.name
                );
                previous = Some(total);
            }
        }
    }
}

fn trial(
    fixture: Fixture,
    program: &CompiledProgram,
    engine: Engine,
    quota: Quota,
    limit: usize,
    from_creation: bool,
    profile: &Profile,
) -> bool {
    let creation = from_creation.then_some((quota, limit));
    let mut vm = match prepared(program, engine, creation) {
        Ok(vm) => vm,
        Err(failure) => {
            assert!(
                from_creation && quota.expected_failure(&failure),
                "unexpected setup error: {failure:?}"
            );
            return false;
        }
    };
    assert!(
        from_creation || limit >= quota.entry(&vm),
        "infeasible phase setup"
    );
    if !from_creation {
        quota.install(&mut vm, limit);
    }
    match invoke(&mut vm) {
        Ok(_) => {
            validate(&vm, profile, QUOTA_SIZE);
            true
        }
        Err(failure) => {
            assert!(
                quota.expected_failure(&failure),
                "wrong quota failure: {failure:?}"
            );
            println!(
                "quota-error fixture={fixture:?} engine={engine:?} op={} {quota:?} limit={limit} from-creation={from_creation} cause={failure:?}",
                profile.name
            );
            false
        }
    }
}

#[test]
fn stdlib_observed_quota_transitions() {
    quotas(Fixture::List);
    quotas(Fixture::Result);
}
#[cfg(feature = "builtin-testing")]
#[test]
fn stdlib_observed_quota_transitions_testing_result() {
    quotas(Fixture::Testing);
}
#[cfg(all(
    feature = "builtin-env",
    feature = "builtin-stdio",
    feature = "builtin-time",
    feature = "builtin-convert",
    feature = "builtin-string"
))]
#[test]
fn stdlib_observed_quota_transitions_kv() {
    quotas(Fixture::Log);
}

fn quotas(fixture: Fixture) {
    for engine in engines() {
        for profile in fixture.profiles() {
            let program = compile_source_hermetic(&profile_source(fixture, profile, QUOTA_SIZE));
            for quota in [Quota::Objects, Quota::Bytes] {
                let vm = prepared(&program, engine, None).unwrap();
                let entry = quota.entry(&vm);
                drop(vm);
                // Below entry is infeasible retained setup, NOT an operation failure.
                let mut low = entry;
                if trial(fixture, &program, engine, quota, low, false, profile) {
                    assert!(trial(fixture, &program, engine, quota, low, false, profile));
                    println!(
                        "quota fixture={fixture:?} engine={engine:?} op={} n={QUOTA_SIZE} {quota:?} entry={entry} feasibility-bound/pass={low}; no failing operation transition",
                        profile.name
                    );
                } else {
                    let mut high = (entry + 1).min(quota.cap());
                    while !trial(fixture, &program, engine, quota, high, false, profile) {
                        low = high;
                        assert!(high < quota.cap(), "no passing quota below cap");
                        high = high.saturating_mul(2).min(quota.cap());
                    }
                    while high - low > 1 {
                        let mid = low + (high - low) / 2;
                        if trial(fixture, &program, engine, quota, mid, false, profile) {
                            high = mid;
                        } else {
                            low = mid;
                        }
                    }
                    assert!(!trial(
                        fixture, &program, engine, quota, low, false, profile
                    ));
                    assert!(trial(
                        fixture, &program, engine, quota, high, false, profile
                    ));
                    println!(
                        "quota fixture={fixture:?} engine={engine:?} op={} n={QUOTA_SIZE} {quota:?} entry={entry} observed-fail={low} observed-pass={high}; NOT global minimum",
                        profile.name
                    );
                    low = high;
                }
                let phase_pass = low;
                let mut full_pass = phase_pass;
                while !trial(fixture, &program, engine, quota, full_pass, true, profile) {
                    assert!(
                        full_pass < quota.cap(),
                        "setup-inclusive passing quota unmet"
                    );
                    full_pass = full_pass.saturating_mul(2).min(quota.cap());
                }
                println!(
                    "quota-full fixture={fixture:?} engine={engine:?} op={} n={QUOTA_SIZE} {quota:?} phase-pass={phase_pass} creation-time-pass={full_pass}",
                    profile.name
                );
            }
        }
    }
}

#[cfg(feature = "register-vm")]
#[test]
fn stdlib_named_translation_coverage() {
    let program = compile_source_hermetic("import Std.List\nimport Std.Result\nval answer = 1");
    translations(
        &program,
        &[
            "List.length",
            "List.map",
            "List.filter",
            "List.append",
            "List.take",
            "List.zip",
            "List.foldr",
            "Result.all",
            "Result.sequence",
            "Result.traverse",
            "Result.validate_all",
            "Result.validate_traverse",
        ],
    );
    let scalar = compile_source_hermetic("fun scalar (x : Int) = x + 1\nval answer = scalar 41");
    let codes = register_check::both_codes(&scalar).unwrap();
    let index = scalar
        .functions
        .iter()
        .position(|p| p.name.as_deref() == Some("scalar"))
        .unwrap();
    assert!(codes[1].is_register(index));
    let mut vm = vm_for(&scalar, Engine::Translated);
    assert!(matches!(vm.run_slice(WORK), RunResult::Done));
    let slot = vm
        .global_names
        .iter()
        .position(|s| s.as_ref() == "answer")
        .unwrap();
    assert_eq!(int(vm.globals[slot].unwrap()), 42);
}

#[cfg(all(
    feature = "register-vm",
    all(
        feature = "builtin-env",
        feature = "builtin-stdio",
        feature = "builtin-time",
        feature = "builtin-convert",
        feature = "builtin-string"
    )
))]
#[test]
fn stdlib_named_translation_coverage_kv() {
    let program = compile_source_hermetic(&profile_source(Fixture::Log, &KV[0], 1));
    translations(&program, &["Log.kv"]);
}

#[cfg(feature = "register-vm")]
fn translations(program: &CompiledProgram, names: &[&str]) {
    let codes = register_check::both_codes(program).unwrap();
    let mut found = 0;
    for (index, proto) in program.functions.iter().enumerate() {
        if let Some(name) = &proto.name {
            println!(
                "translation name={name} translated={}",
                codes[1].is_register(index)
            );
            found += 1;
        }
    }
    assert!(found > 0);
    for &name in names {
        assert!(
            program
                .functions
                .iter()
                .any(|p| p.name.as_deref() == Some(name)),
            "missing coverage row: {name}"
        );
    }
}
