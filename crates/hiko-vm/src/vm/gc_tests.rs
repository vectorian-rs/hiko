//! Abstract-work, transaction and entry-lifetime regressions for #201/#206/#242.
use super::dispatch::CONCAT_BUF_KEEP_BYTES;
use super::tests::compile_vm as machine;
use super::*;
use crate::builtins::test_helpers::heap_string;
use crate::heap::GcStage;
use std::panic::{AssertUnwindSafe, catch_unwind};
fn garbage(vm: &mut VM, count: usize) {
    for _ in 0..count {
        vm.heap.alloc(HeapObject::String("garbage".into())).unwrap();
    }
}
#[test]
fn reordered_record_fields_are_rooted_across_gc() {
    let source = r#"
fun make s = {z = {name = s ^ "!"}, a = let val item = {label = s ^ "?"} in item end}
val r = make "record"
val result = r.z.name = "record!" andalso r.a.label = "record?"
"#;
    let run = |mut vm: VM| {
        // Put the first field near the threshold and allocate again while
        // its value is held only by the record-construction temporaries.
        garbage(&mut vm, 1022);
        vm.run().unwrap();
        assert!(matches!(vm.get_global("result"), Some(Value::Bool(true))));
        assert!(vm.heap_live_count() < 1022, "collection did not run");
    };

    #[cfg(feature = "register-vm")]
    {
        let program = crate::test_support::compile_source_hermetic(source);
        for code in register_check::both_codes(&program).unwrap() {
            run(VM::from_parts(program.clone(), None, code));
        }
    }
    #[cfg(not(feature = "register-vm"))]
    run(machine(source));
}

fn reserved_vm(budget: &Arc<crate::budget::SharedBudget>, requested: u64) -> VM {
    let mut vm = machine("val unused = 0");
    vm.fuel_remaining = Some(budget.reserve_up_to(requested));
    vm.fuel_entry = Some(ActiveFuel {
        grant: Some(budget.clone()),
    });
    vm
}
fn debit(vm: &mut VM, cost: Option<u64>) -> Result<(), &'static str> {
    vm.fuel_entry
        .as_ref()
        .unwrap()
        .debit_gc(&mut vm.fuel_remaining, cost)
}
pub(super) fn assert_settled(vm: &VM) {
    assert!(vm.fuel_remaining.is_none());
    assert!(vm.fuel_entry.is_none());
}
#[test]
fn credit_100_10_20_refunds_70_and_never_double_charges() {
    let budget = crate::budget::SharedBudget::new(1000);
    let mut vm = reserved_vm(&budget, 100);
    debit(&mut vm, Some(10)).unwrap();
    debit(&mut vm, Some(20)).unwrap();
    assert_eq!(vm.fuel_remaining, Some(70));
    assert_eq!(budget.used(), 100);
    drop(vm);
    assert_eq!(budget.used(), 30);
}
#[test]
fn deficit_is_atomic_before_local_credit_and_only_unspent_grant_refunds() {
    let budget = crate::budget::SharedBudget::new(105);
    let mut vm = reserved_vm(&budget, 100);
    assert!(debit(&mut vm, Some(110)).is_err());
    assert_eq!(vm.fuel_remaining, Some(100));
    assert_eq!(budget.used(), 100);
    drop(vm);
    assert_eq!(budget.used(), 0);
    let budget = crate::budget::SharedBudget::new(200);
    let mut vm = reserved_vm(&budget, 10);
    debit(&mut vm, Some(15)).unwrap();
    assert_eq!(vm.fuel_remaining, Some(0));
    drop(vm);
    assert_eq!(budget.used(), 15);
}
#[test]
fn credit_exact_zero_overflow_and_no_cap_quantum_are_distinct() {
    let budget = crate::budget::SharedBudget::new(u64::MAX);
    let mut vm = reserved_vm(&budget, u64::MAX);
    assert!(debit(&mut vm, None).is_err());
    assert_eq!(vm.fuel_remaining, Some(u64::MAX));
    debit(&mut vm, Some(u64::MAX)).unwrap();
    assert_eq!(vm.fuel_remaining, Some(0));
    assert!(debit(&mut vm, Some(1)).is_err());
    debit(&mut vm, Some(0)).unwrap();
    drop(vm);
    assert_eq!(budget.used(), u64::MAX);
    let mut quantum = machine("val unused = 0");
    {
        let entry = FuelEntry::new(&mut quantum, Some(1)).unwrap();
        debit(entry.vm, Some(20)).unwrap();
        assert_eq!(entry.vm.fuel_remaining, Some(0));
        debit(entry.vm, None).unwrap();
    }
    assert_settled(&quantum);
    let mut unlimited = machine("val unused = 0");
    {
        let entry = FuelEntry::new(&mut unlimited, None).unwrap();
        debit(entry.vm, None).unwrap();
        assert_eq!(entry.vm.fuel_remaining, None);
        assert!(entry.vm.fuel_entry.is_some());
    }
    assert_settled(&unlimited);
}
#[test]
fn sibling_leases_share_one_cap_and_refund_once() {
    let budget = crate::budget::SharedBudget::new(100);
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            let budget = &budget;
            let barrier = &barrier;
            scope.spawn(move || {
                let mut vm = reserved_vm(budget, 60);
                barrier.wait();
                debit(&mut vm, Some(40)).unwrap();
            });
        }
    });
    assert_eq!(budget.used(), 80);
}
const BRIDGE: &str = "natural_to_int";
const CALL: &str = "BuiltinIntegerDomain.natural_to_int 7";

#[test]
fn integer_domain_dispatch_before_and_after_override() {
    let source = format!("import __Builtin.IntegerDomain\nval result = {CALL}");
    let mut plain = super::tests::trusted_vm(&source);
    plain.run().unwrap();
    assert!(matches!(plain.get_global("result"), Some(Value::Int(7))));
    let mut vm = super::tests::trusted_vm(&source);
    vm.register_builtin(BRIDGE, |args, _| {
        assert!(matches!(args, [Value::Int(7)]));
        Ok(Value::Int(42))
    })
    .unwrap();
    vm.run().unwrap();
    assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
    assert_eq!(vm.heap.host_work_used(), 1);
}

#[test]
fn actual_run_and_slice_unwind_refund_with_vm_surviving() {
    check_unwind(
        &format!("import __Builtin.IntegerDomain\nval _ = {CALL}"),
        BRIDGE,
    );
}

#[cfg(feature = "builtin-testing")]
#[test]
fn actual_run_and_slice_unwind_refund_with_vm_surviving_testing() {
    check_unwind(
        "import __Builtin.Testing\nval _ = BuiltinTesting.panic \"rust panic\"",
        "panic",
    );
}

// The always-on bridge takes a Natural; the original Testing fixtures take strings.
fn injection_result(args: &[Value], heap: &Heap, expected: &str) -> Value {
    match args {
        [Value::Int(7)] => Value::Int(7),
        [v @ Value::Heap(_)] if heap_string(*v, heap) == expected => Value::Unit,
        _ => panic!("unexpected injection {args:?}"),
    }
}

fn check_unwind(source: &str, builtin: &str) {
    for slice in [false, true] {
        let mut vm = super::tests::trusted_vm(source);
        vm.register_builtin(builtin, |args, heap| {
            injection_result(args, heap, "rust panic");
            panic!("injected Rust panic")
        })
        .unwrap();
        vm.set_fuel(100);
        let original = vm.fuel_budget().unwrap().clone();
        let payload = catch_unwind(AssertUnwindSafe(|| {
            if slice {
                let _ = vm.run_slice(100);
            } else {
                let _ = vm.run();
            }
        }))
        .unwrap_err();
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"injected Rust panic"));
        assert_eq!(vm.heap.host_work_used(), 1);
        check_refund(vm, original);
    }
}

#[test]
fn ordinary_fault_refunds_with_vm_surviving() {
    let mut vm = machine("val result = \"new\"");
    garbage(&mut vm, 1024);
    vm.gc_test_trace = Some(vec![]);
    vm.gc_test_fault = Some(GcStage::Commit);
    vm.set_fuel(100);
    let original = vm.fuel_budget().unwrap().clone();
    assert_eq!(vm.run().unwrap_err().message, SCRATCH);
    assert_commit_failure(&vm);
    check_refund(vm, original);
}

fn check_refund(mut vm: VM, original: Arc<crate::budget::SharedBudget>) {
    assert_settled(&vm);
    let spent = original.used();
    assert!((1..100).contains(&spent));
    vm.set_fuel(500);
    assert_eq!(vm.fuel_budget().unwrap().used(), 0);
    assert_eq!(original.used(), spent);
    drop(vm);
    assert_eq!(original.used(), spent);
    eprintln!("settled {spent}/100, unchanged after replacement and drop");
}
#[test]
fn lease_refunds_the_original_arc_even_if_vm_budget_is_replaced() {
    let mut vm = machine("val x = 1");
    vm.set_fuel(100);
    let original = vm.fuel_budget().unwrap().clone();
    {
        let entry = FuelEntry::new(&mut vm, Some(100)).unwrap();
        debit(entry.vm, Some(30)).unwrap();
        entry.vm.fuel_budget = Some(crate::budget::SharedBudget::new(1000));
    }
    assert_settled(&vm);
    assert_eq!(original.used(), 30);
    assert_eq!(vm.fuel_budget().unwrap().used(), 0);
}
#[test]
fn set_fuel_and_repeated_settlement_clear_both_fields_and_refund_once() {
    let mut vm = machine("val unused = 0");
    vm.set_fuel(100);
    let original = vm.fuel_budget().unwrap().clone();
    {
        let entry = FuelEntry::new(&mut vm, Some(100)).unwrap();
        debit(entry.vm, Some(30)).unwrap();
        entry.vm.set_fuel(1000);
        assert_settled(entry.vm);
        assert_eq!(original.used(), 30);
        // Entry Drop will call the same helper again, without a second refund.
        entry.vm.settle_fuel_entry();
    }
    assert_settled(&vm);
    assert_eq!(original.used(), 30);
    assert_eq!(vm.fuel_budget().unwrap().used(), 0);
    drop(vm);
    assert_eq!(original.used(), 30);
}
#[test]
fn active_uncapped_gc_does_not_debit_a_replacement_budget() {
    let mut vm = machine("val unused = 0");
    garbage(&mut vm, 1);
    let replacement = crate::budget::SharedBudget::new(1000);
    {
        let entry = FuelEntry::new(&mut vm, None).unwrap();
        assert!(entry.vm.fuel_remaining.is_none());
        assert!(entry.vm.fuel_entry.is_some());
        entry.vm.fuel_budget = Some(replacement.clone());
        entry.vm.gc_collect_checked(&[], true).unwrap();
        assert_eq!(replacement.used(), 0);
    }
    assert_settled(&vm);
    garbage(&mut vm, 1);
    // Without an active entry, direct forced GC must charge the budget.
    vm.gc_collect_checked(&[], true).unwrap();
    assert!(replacement.used() > 0);
}
fn root_fixture() -> (VM, GcRef, Arc<crate::sendable::SendableValue>) {
    let mut vm = machine("val unused = 0");
    let leaf = vm.heap.alloc(HeapObject::String("live".into())).unwrap();
    let root = vm
        .heap
        .alloc(HeapObject::Tuple(
            vec![Value::Int(1), Value::Heap(leaf), Value::Heap(leaf)].into(),
        ))
        .unwrap();
    garbage(&mut vm, 1);
    vm.stack = vec![
        Value::Int(0),
        Value::Unit,
        Value::Heap(root),
        Value::Heap(root),
    ];
    vm.globals = vec![None, Some(Value::Int(7)), Some(Value::Heap(leaf))];
    vm.frames.push(CallFrame {
        proto_idx: usize::MAX,
        ip: 0,
        base: 0,
        captures: Captures::Closure(vec![Value::Unit, Value::Heap(leaf), Value::Heap(leaf)].into()),
    });
    vm.string_cache.rows = vec![vec![None, Some(leaf), None], vec![]];
    let (cached, fresh) =
        crate::sendable::serialize_shared(Value::Heap(root), &mut vm.heap).unwrap();
    assert!(fresh);
    (vm, root, cached)
}
#[test]
fn raw_root_containers_scalar_none_duplicate_edges_and_scalar_cached_nodes_are_paid() {
    let (mut vm, root, _) = root_fixture();
    vm.gc_test_trace = Some(Vec::new());
    vm.set_fuel(100_000);
    vm.gc_collect_checked(&[root, root], true).unwrap();
    let trace = vm.gc_test_trace.as_ref().unwrap();
    assert!(trace.contains(&(GcStage::Stack, Some(5))));
    assert!(trace.contains(&(GcStage::Globals, Some(4))));
    assert!(trace.contains(&(GcStage::Frames, Some(2))));
    assert!(trace.contains(&(GcStage::Captures, Some(4))));
    assert_eq!(
        trace
            .iter()
            .filter(|(s, _)| *s == GcStage::Cache)
            .map(|(_, n)| *n)
            .collect::<Vec<_>>(),
        vec![Some(3), Some(4), Some(1)]
    );
    assert!(trace.contains(&(GcStage::ExtraRoots, Some(3))));
    assert_eq!(
        trace
            .iter()
            .filter(|(s, _)| *s == GcStage::Reference)
            .count(),
        10
    );
    assert_eq!(
        trace
            .iter()
            .filter(|(s, _)| *s == GcStage::WorkItem)
            .count(),
        2
    );
    assert!(trace.contains(&(GcStage::Outgoing, Some(3))));
    assert!(trace.contains(&(GcStage::Outgoing, Some(0))));
    let footprint = 4 * std::mem::size_of::<crate::sendable::SendableValue>() + 8;
    let commit = trace
        .iter()
        .find(|(s, _)| *s == GcStage::Commit)
        .unwrap()
        .1
        .unwrap();
    assert!(commit > 2 * 3 + footprint as u64 + 1);
    assert_eq!(
        vm.fuel_budget().unwrap().used(),
        trace.iter().map(|(_, n)| n.unwrap()).sum::<u64>()
    );
    assert_eq!(vm.heap.live_count(), 2);
    assert!(vm.heap.sent(root).is_none());
}
#[test]
fn every_checked_scan_fault_is_atomic_and_first_cause_terminal() {
    for stage in [
        GcStage::Stack,
        GcStage::Globals,
        GcStage::Frames,
        GcStage::Captures,
        GcStage::Cache,
        GcStage::ExtraRoots,
        GcStage::ClearMarks,
        GcStage::Reference,
        GcStage::WorkItem,
        GcStage::Outgoing,
        GcStage::Commit,
    ] {
        let (mut vm, root, cached) = root_fixture();
        let before = (
            vm.heap.live_count(),
            vm.heap.live_bytes(),
            vm.heap.successful_allocations(),
        );
        vm.set_fuel(100_000);
        vm.gc_test_fault = Some(stage);
        let error = vm.gc_collect_checked(&[root], true).unwrap_err();
        assert_eq!(error.message, "GC scratch allocation failed", "{stage:?}");
        assert_eq!(
            before,
            (
                vm.heap.live_count(),
                vm.heap.live_bytes(),
                vm.heap.successful_allocations()
            )
        );
        assert!(Arc::ptr_eq(&cached, &vm.heap.sent(root).unwrap()));
        let frames = vm.frames.len();
        vm.set_fuel(200_000);
        vm.cancelled = true;
        vm.startup_error = Some("later startup failure".into());
        vm.pending_runtime_request = Some(RuntimeRequest::Await(99));
        assert_eq!(vm.run().unwrap_err().message, error.message);
        assert!(
            matches!(vm.run_slice(10), RunResult::Failed(ProcessFailure::RuntimeError(ref m)) if m == &error.message)
        );
        assert_eq!(
            vm.alloc(HeapObject::String("blocked".into()))
                .unwrap_err()
                .message,
            error.message
        );
        assert_eq!(vm.frames.len(), frames);
        assert_eq!(vm.fuel_budget().unwrap().used(), 0);
    }
}
#[cfg(feature = "builtin-http")]
fn pending_upload_vm() -> VM {
    let mut vm = VM::new(crate::test_support::compile_source_hermetic(
        r#"import Http.Client
val _ = Client.request ("POST", "http://127.0.0.1/", [], "data")"#,
    ));
    vm.set_http_allowed_hosts(vec!["127.0.0.1".into()]);
    vm.set_async_io(true);
    vm.set_max_io_bytes(4);
    vm
}

#[cfg(feature = "builtin-http")]
#[test]
fn dropping_vm_refunds_only_an_unclaimed_upload() {
    for handed_off in [false, true] {
        let mut vm = pending_upload_vm();
        let sibling = vm.create_child();
        assert!(vm.run().unwrap_err().is_runtime_request());
        assert_eq!(sibling.heap.remaining_io_bytes(), Some(0));
        assert!(vm.run().unwrap_err().is_runtime_request());
        vm.set_max_io_bytes(5);
        let intermediate = vm.create_child();
        vm.set_max_io_bytes(6);
        let current = vm.create_child();
        let request = handed_off.then(|| {
            let RunResult::Io(request) = vm.run_slice(1000) else {
                panic!("lost upload")
            };
            request
        });
        drop(vm);
        let check_remaining = |charged: u64| {
            for (child, limit) in [(&sibling, 4u64), (&intermediate, 5), (&current, 6)] {
                assert_eq!(child.heap.remaining_io_bytes(), Some(limit - charged));
            }
        };
        check_remaining(if handed_off { 4 } else { 0 });
        if let Some(request) = request {
            request.cancel_before_dispatch();
            check_remaining(0);
        }
    }
}

#[cfg(feature = "builtin-http")]
#[test]
fn boundary_gc_failure_refunds_an_unclaimed_upload() {
    let mut vm = pending_upload_vm();
    garbage(&mut vm, 512);
    vm.gc_test_fault = Some(GcStage::Commit);
    assert!(matches!(vm.run_slice(1000), RunResult::Failed(_)));
    assert_eq!(
        vm.gc_failure.as_deref(),
        Some("GC scratch allocation failed")
    );
    assert!(vm.take_runtime_request().is_none());
    assert_eq!(vm.heap.remaining_io_bytes(), Some(4));
    assert_eq!(vm.heap.io_bytes_used(), 0);
}

#[test]
fn ordinary_gc_scratch_failure_is_terminal_without_publishing_allocation() {
    let mut vm = machine("val unused = 0");
    garbage(&mut vm, 1024);
    let before = (
        vm.heap.live_count(),
        vm.heap.live_bytes(),
        vm.heap.successful_allocations(),
    );
    vm.gc_test_fault = Some(GcStage::Commit);
    assert_eq!(
        vm.allocation_safepoint(1, HeapObject::String("pending".into()).estimated_bytes())
            .unwrap_err()
            .message,
        "GC scratch allocation failed"
    );
    assert_eq!(
        before,
        (
            vm.heap.live_count(),
            vm.heap.live_bytes(),
            vm.heap.successful_allocations()
        )
    );
    assert_eq!(
        vm.run().unwrap_err().message,
        "GC scratch allocation failed"
    );
}
#[test]
fn rooted_operand_slots_are_prepaid_before_scanning() {
    let mut vm = machine("val unused = 0");
    garbage(&mut vm, 1);
    vm.set_max_heap(1);
    vm.set_fuel(3);
    vm.gc_test_trace = Some(Vec::new());
    vm.stack = vec![Value::Unit; 8];
    assert!(
        vm.allocation_safepoint(1, std::mem::size_of::<HeapObject>())
            .unwrap_err()
            .is_fuel_exhausted()
    );
    // Same nine-unit/three-fuel refusal as the old pending-object test,
    // but the actual operand stack is now prepaid before filtering roots.
    assert_eq!(
        vm.gc_test_trace.as_ref().unwrap(),
        &vec![(GcStage::Stack, Some(9))]
    );
    assert_eq!(vm.heap.live_count(), 1);
    assert_eq!(vm.fuel_budget().unwrap().used(), 0);
}
#[test]
fn ordinary_boundary_fault_overrides_yield_but_done_never_adds_gc() {
    let mut vm = machine("val value = 1");
    garbage(&mut vm, 300);
    vm.gc_test_fault = Some(GcStage::Commit);
    vm.set_fuel(1000);
    assert!(
        matches!(vm.run_slice(1), RunResult::Failed(ProcessFailure::RuntimeError(ref m)) if m == "GC scratch allocation failed")
    );
    assert_settled(&vm);
    assert!(vm.fuel_budget().unwrap().used() < 1000);
    let mut done = machine("val value = 1");
    garbage(&mut done, 300);
    done.gc_test_fault = Some(GcStage::Commit);
    assert!(matches!(done.run_slice(1000), RunResult::Done));
    assert_eq!(done.gc_test_fault, Some(GcStage::Commit));
    assert_eq!(done.heap.live_count(), 300);
}

fn force_machine(bytes: bool, fuel: u64) -> VM {
    let mut vm = machine("val pair = (1, 2)");
    garbage(&mut vm, 5);
    if bytes {
        vm.set_max_memory_bytes(vm.heap.live_bytes());
    } else {
        vm.set_max_heap(5);
    }
    vm.set_fuel(fuel);
    vm.gc_test_trace = Some(Vec::new());
    vm
}
#[test]
fn forced_object_and_byte_gc_use_reserved_credit_exactly_in_run_and_slice() {
    for bytes in [false, true] {
        for slice in [false, true] {
            let mut plain = machine("val pair = (1, 2)");
            plain.set_fuel(100_000);
            if slice {
                assert!(matches!(plain.run_slice(100_000), RunResult::Done));
            } else {
                plain.run().unwrap();
            }
            let opcodes = plain.fuel_budget().unwrap().used();
            let mut vm = force_machine(bytes, 100_000);
            if slice {
                assert!(matches!(vm.run_slice(100_000), RunResult::Done));
            } else {
                vm.run().unwrap();
            }
            let gc: u64 = vm
                .gc_test_trace
                .as_ref()
                .unwrap()
                .iter()
                .map(|(_, n)| n.unwrap())
                .sum();
            assert!(gc > 0);
            assert_eq!(vm.fuel_budget().unwrap().used(), opcodes + gc);
            assert_settled(&vm);
            assert!(vm.gc_failure.is_none());
            let exact = opcodes + gc;
            let mut equal = force_machine(bytes, exact);
            equal.run().unwrap();
            assert_eq!(equal.fuel_budget().unwrap().used(), exact);
            // Stop immediately AFTER the allocating instruction, before its
            // tail opcodes: the one-short control must refuse GC, not a later op.
            let mut through_gc = force_machine(bytes, 100_000);
            assert!(matches!(through_gc.run_slice(3), RunResult::Yielded));
            assert_eq!(through_gc.heap.live_count(), 1);
            let through_gc_cost = through_gc.fuel_budget().unwrap().used();
            let mut short = force_machine(bytes, through_gc_cost - 1);
            assert!(short.run().unwrap_err().is_fuel_exhausted());
            assert!(short.gc_failure.is_some());
            assert_eq!(short.heap.live_count(), 5); // No precommit collection/publication.
        }
    }
}
#[test]
fn quantum_alone_and_persistent_deficit_can_overrun_synchronously_then_yield() {
    for persistent in [false, true] {
        let mut vm = machine("val pair = (1, 2)");
        garbage(&mut vm, 5);
        vm.set_max_heap(5);
        if persistent {
            vm.set_fuel(1000);
        }
        vm.gc_test_trace = Some(Vec::new());
        assert!(matches!(vm.run_slice(3), RunResult::Yielded));
        assert!(vm.gc_failure.is_none());
        assert_eq!(vm.heap.live_count(), 1);
        if persistent {
            assert!(vm.fuel_budget().unwrap().used() > 3);
        }
        assert_settled(&vm);
        assert!(matches!(vm.run_slice(1000), RunResult::Done));
        assert_settled(&vm);
    }
}

#[test]
fn allocation_itself_never_collects_or_consumes_a_collection_fault() {
    let mut vm = machine("val unused = 0");
    garbage(&mut vm, 1024);
    vm.gc_test_fault = Some(GcStage::Commit);
    vm.alloc(HeapObject::String("native".into())).unwrap();
    assert_eq!(vm.heap.live_count(), 1025);
    vm.set_max_heap(1025);
    assert!(
        vm.alloc(HeapObject::String("refused".into()))
            .unwrap_err()
            .is_heap_limit()
    );
    assert_eq!(vm.gc_test_fault, Some(GcStage::Commit));
    assert!(vm.gc_failure.is_none());
}

const GROUP: &str = "val result = let
    fun first 0 = 7 | first k = second (k - 1)
    and second k = first k
    in first 2 end";

fn assert_quota_refusal(error: RuntimeError, bytes: bool) {
    if bytes {
        assert!(
            error.message.starts_with("memory limit exceeded"),
            "{error:?}"
        );
    } else {
        assert!(error.is_heap_limit(), "{error:?}");
    }
}

#[test]
fn recursive_group_preflight_checks_all_members_before_publishing_any() {
    for bytes in [false, true] {
        let mut vm = machine(GROUP);
        if bytes {
            vm.set_max_memory_bytes(std::mem::size_of::<HeapObject>());
        } else {
            vm.set_max_heap(1);
        }
        assert_quota_refusal(vm.run().unwrap_err(), bytes);
        assert_eq!(vm.heap.successful_allocations(), 0);
        assert_eq!(vm.heap.live_count(), 0);
        assert!(
            vm.gc_failure.is_none(),
            "quota refusal is not a collector failure"
        );
    }
}

#[test]
fn spilled_fields_preflight_exact_capacity_before_consuming_operands() {
    let fields = Fields::from_slice(&[Value::Unit; 6]);
    assert!(fields.spilled());
    let footprint = HeapObject::Tuple(fields).estimated_bytes();
    assert!(footprint > std::mem::size_of::<HeapObject>());
    for data in [false, true] {
        for limit in [footprint - 1, footprint, footprint + 1] {
            let mut vm = machine("val unused = 0");
            let mut code = vec![Op::Unit as u8; 6];
            if data {
                code.extend([Op::MakeData as u8, 3, 0, 6]);
            } else {
                code.extend([Op::MakeTuple as u8, 6]);
            }
            code.push(Op::Halt as u8);
            Arc::make_mut(&mut vm.main_chunk).code = code;
            vm.startup_error = None;
            #[cfg(feature = "register-vm")]
            {
                vm.register_code = Arc::new(RegisterCode::default());
            }
            vm.set_max_memory_bytes(limit);
            if limit < footprint {
                assert_quota_refusal(vm.run().unwrap_err(), true);
                // An under-sized preflight would consume the operands and only
                // fail at Heap::alloc; the instruction must refuse before that.
                assert_eq!(vm.stack.len(), 6);
                assert_eq!(vm.heap.successful_allocations(), 0);
            } else {
                vm.run().unwrap();
                assert_eq!(vm.stack.len(), 1);
                assert_eq!(vm.heap.live_bytes(), footprint);
                assert_eq!(vm.heap.successful_allocations(), 1);
            }
        }
    }
}

#[test]
fn recursive_group_limit_pressure_is_forced_when_one_member_would_fit() {
    for bytes in [false, true] {
        let mut vm = machine(GROUP);
        garbage(&mut vm, 1024);
        if bytes {
            vm.set_max_memory_bytes(vm.heap.live_bytes() + std::mem::size_of::<HeapObject>());
        } else {
            vm.set_max_heap(1025);
        }
        vm.set_fuel(100_000);
        vm.gc_test_trace = Some(Vec::new());
        vm.run().unwrap();
        assert!(matches!(vm.get_global("result"), Some(Value::Int(7))));
        assert!(
            vm.gc_test_trace
                .as_ref()
                .unwrap()
                .iter()
                .any(|(_, units)| units.is_some())
        );
        // Scheduled-only GC is uncharged. With insufficient persistent fuel,
        // whole-group pressure must fail before publishing a member.
        let mut short = machine(GROUP);
        garbage(&mut short, 1024);
        if bytes {
            short.set_max_memory_bytes(short.heap.live_bytes() + std::mem::size_of::<HeapObject>());
        } else {
            short.set_max_heap(1025);
        }
        // Enough for instruction dispatch, but not a forced arena scan.
        short.set_fuel(100);
        assert!(short.run().unwrap_err().is_fuel_exhausted());
        assert!(short.gc_failure.is_some());
        assert_eq!(short.heap.successful_allocations(), 1024);
        assert_eq!(short.heap.live_count(), 1024);
    }
}

#[test]
fn recursive_group_has_no_mid_group_scheduled_collection() {
    let mut vm = machine(GROUP);
    garbage(&mut vm, 1023);
    vm.gc_test_fault = Some(GcStage::Commit);
    vm.run().unwrap();
    assert!(matches!(vm.get_global("result"), Some(Value::Int(7))));
    assert_eq!(vm.heap.live_count(), 1025);
    assert_eq!(vm.gc_test_fault, Some(GcStage::Commit));
}

#[test]
fn later_local_capture_is_resolved_only_after_earlier_member_exists() {
    let mut vm = machine("fun first x = x fun second x = x");
    Arc::make_mut(&mut vm.main_chunk).code = vec![
        Op::MakeRecClosures as u8,
        2,
        0,
        0,
        0, // member zero, no captures
        1,
        0,
        1,
        REC_CAPTURE_LOCAL,
        0,
        0, // capture member zero's new local slot
        Op::Halt as u8,
    ];
    // Exercise stack dispatch metadata independently of compiler/translation metadata.
    vm.startup_error = None;
    #[cfg(feature = "register-vm")]
    {
        vm.register_code = Arc::new(RegisterCode::default());
    }
    vm.set_max_heap(2);
    vm.run().unwrap();
    let Value::Heap(second) = vm.stack[1] else {
        panic!("missing second member")
    };
    let HeapObject::Closure { captures, .. } = vm.heap.get(second).unwrap() else {
        panic!("not a closure")
    };
    assert_eq!(captures.len(), 1);
    let (Value::Heap(expected), Value::Heap(actual)) = (vm.stack[0], captures[0]) else {
        panic!("capture is not the earlier closure")
    };
    assert_eq!(actual, expected);
}

#[test]
fn later_shared_charge_refuses_without_collection_or_unwrap_after_preflight() {
    let mut vm = machine("val unused = 0");
    let h = std::mem::size_of::<HeapObject>();
    vm.set_max_memory_bytes(2 * h);
    vm.gc_test_fault = Some(GcStage::Commit);
    vm.allocation_safepoint(2, 2 * h).unwrap();
    let member = || HeapObject::Closure {
        proto_idx: 0,
        captures: Arc::from([]),
    };
    let first = vm.alloc(member()).unwrap();
    let budget = vm.heap.memory_budget().unwrap().clone();
    // Deterministically model a sibling admission between group members.
    budget.try_charge(h as u64).unwrap();
    assert_quota_refusal(vm.alloc(member()).unwrap_err(), true);
    assert_eq!(vm.heap.successful_allocations(), 1);
    assert_eq!(budget.used(), (2 * h) as u64);
    assert!(matches!(first, Value::Heap(r) if vm.heap.get(r).is_ok()));
    assert_eq!(vm.gc_test_fault, Some(GcStage::Commit));
    drop(vm);
    assert_eq!(budget.used(), h as u64);
    budget.refund(h as u64);
    assert_eq!(budget.used(), 0);
}

// The public cutover adds rooted module objects to builtin imports. Measure
// their setup separately so the concat witness remains R+2 versus R+1, rather
// than silently replacing the old absolute cap with a looser arbitrary limit.
fn builtin_module_setup(module: &str) -> (usize, u64) {
    setup(&format!("import __Builtin.{module}"))
}

fn setup(prefix: &str) -> (usize, u64) {
    let mut vm = machine(&format!("{prefix}\nval unused = 0"));
    vm.run().unwrap();
    (vm.heap.live_count(), vm.heap.successful_allocations())
}

const COMPONENTS: &str = r#"val a = "1" val b = "2" val c = "3" val d = "4""#;
const DYNAMIC: &str = "(a ^ b) ^ (c ^ d)";
const SCRATCH: &str = "GC scratch allocation failed";

pub(super) fn committed(vm: &VM) -> bool {
    vm.gc_test_trace
        .as_ref()
        .unwrap()
        .iter()
        .any(|(stage, _)| *stage == GcStage::Commit)
}

pub(super) fn assert_commit_failure(vm: &VM) {
    assert!(committed(vm));
    assert_eq!(vm.gc_test_fault, None);
    assert_eq!(vm.gc_failure.as_deref(), Some(SCRATCH));
    assert!(vm.get_global("result").is_none());
}

fn next_op(vm: &VM) -> Op {
    let frame = vm.frames.last().unwrap();
    Op::try_from(vm.chunk_for_checked(frame.proto_idx).unwrap().code[frame.ip]).unwrap()
}

#[test]
fn dynamic_concat_needs_two_input_slots_but_no_extra_pending_root_slot() {
    check_concat(
        &format!("{COMPONENTS} val result = {DYNAMIC}"),
        setup(COMPONENTS),
    );
}

#[cfg(feature = "builtin-convert")]
#[test]
fn dynamic_concat_needs_two_input_slots_but_no_extra_pending_root_slot_convert() {
    check_concat(
        "import __Builtin.Int\nval result = BuiltinInt.to_string 12 ^ BuiltinInt.to_string 34",
        builtin_module_setup("Int"),
    );
}

fn check_concat(source: &str, (roots, setup_allocations): (usize, u64)) {
    let mut short = machine(source);
    short.set_max_heap(roots + 1);
    assert!(short.run().unwrap_err().is_heap_limit());
    assert_eq!(short.heap.successful_allocations(), setup_allocations + 1);
    assert!(short.get_global("result").is_none());
    assert!(short.gc_failure.is_none());
    let mut vm = machine(source);
    vm.gc_test_trace = Some(vec![]);
    vm.set_max_heap(roots + 2);
    vm.run().unwrap();
    let Value::Heap(r) = *vm.get_global("result").unwrap() else {
        panic!("missing result")
    };
    assert!(matches!(vm.heap.get(r).unwrap(), HeapObject::String(s) if s.as_ref() == "1234"));
    assert_eq!(vm.heap.successful_allocations(), setup_allocations + 3);
    assert_eq!(vm.heap.live_count(), roots + 1);
    assert!(committed(&vm));
    eprintln!(
        "concat R={roots} A={setup_allocations} short refused; commit live={} allocations={}",
        vm.heap.live_count(),
        vm.heap.successful_allocations()
    );
}

#[test]
fn concat_restores_only_keepable_buffer_even_when_safepoint_fails() {
    let source = format!("{COMPONENTS} val result = {DYNAMIC}");
    let (roots, allocations) = setup(COMPONENTS);
    let mut full = machine(&source);
    full.set_max_heap(roots + 2);
    full.gc_test_trace = Some(vec![]);
    full.gc_test_fault = Some(GcStage::Commit);
    assert_eq!(full.run().unwrap_err().message, SCRATCH);
    assert_commit_failure(&full);
    assert_eq!(full.heap.successful_allocations(), allocations + 2);

    // Both inner concats use the same scratch buffer. Install it only at the outer one.
    for capacity in [32, CONCAT_BUF_KEEP_BYTES + 1] {
        let mut vm = machine(&source);
        vm.set_max_heap(roots + 2);
        vm.gc_test_trace = Some(vec![]);
        let mut concats = 0;
        for _ in 0..100 {
            assert!(matches!(vm.run_slice(1), RunResult::Yielded));
            if next_op(&vm) == Op::ConcatString {
                assert_eq!(vm.heap.successful_allocations(), allocations + concats);
                assert_eq!(vm.heap.live_count(), roots + concats as usize);
                concats += 1;
                if concats == 3 {
                    break;
                }
            }
        }
        assert_eq!(concats, 3);
        assert!(vm.gc_test_trace.as_ref().unwrap().is_empty());
        let [.., Value::Heap(a), Value::Heap(b)] = vm.stack() else {
            panic!("expected two operands")
        };
        assert_ne!(a, b);
        assert_eq!(heap_string(Value::Heap(*a), &vm.heap), "12");
        assert_eq!(heap_string(Value::Heap(*b), &vm.heap), "34");
        vm.concat_buf = String::with_capacity(capacity);
        let actual = vm.concat_buf.capacity();
        assert_eq!(actual <= CONCAT_BUF_KEEP_BYTES, capacity == 32);
        vm.gc_test_fault = Some(GcStage::Commit);
        assert!(
            matches!(vm.run_slice(1), RunResult::Failed(ProcessFailure::RuntimeError(m)) if m == SCRATCH)
        );
        assert_commit_failure(&vm);
        assert_eq!(vm.heap.successful_allocations(), allocations + 2);
        assert_eq!(
            vm.concat_buf.capacity(),
            if actual <= CONCAT_BUF_KEEP_BYTES {
                actual
            } else {
                0
            }
        );
        eprintln!(
            "outer concat: {actual} -> {} after {SCRATCH}",
            vm.concat_buf.capacity()
        );
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn concat_restores_only_keepable_buffer_even_when_safepoint_fails_convert() {
    let (roots, setup_allocations) = builtin_module_setup("Int");
    for capacity in [32, CONCAT_BUF_KEEP_BYTES + 1] {
        let mut vm = machine(
            "import __Builtin.Int
            val result = BuiltinInt.to_string 12 ^ BuiltinInt.to_string 34",
        );
        vm.concat_buf = String::with_capacity(capacity);
        let actual = vm.concat_buf.capacity();
        vm.set_max_heap(roots + 2);
        vm.gc_test_fault = Some(GcStage::Commit);
        assert_eq!(
            vm.run().unwrap_err().message,
            "GC scratch allocation failed"
        );
        assert_eq!(
            vm.concat_buf.capacity(),
            if actual <= CONCAT_BUF_KEEP_BYTES {
                actual
            } else {
                0
            }
        );
        assert_eq!(vm.heap.successful_allocations(), setup_allocations + 2);
    }
}

#[test]
fn constant_cache_hit_does_not_enter_a_safepoint() {
    check_cache("IntegerDomain", CALL, BRIDGE);
}

#[cfg(feature = "builtin-testing")]
#[test]
fn constant_cache_hit_does_not_enter_a_safepoint_testing() {
    check_cache("Testing", "BuiltinTesting.panic first", "panic");
}

fn check_cache(module: &str, call: &str, builtin: &str) {
    use hiko_compile::decode::{Operands, decode_chunk};
    let (roots, allocations) = builtin_module_setup(module);
    for second in ["cached", "different"] {
        let mut vm = super::tests::trusted_vm(&format!(
            r#"import __Builtin.{module}
        val first = "cached" val _ = {call}
        val result = if first = "{second}" then 7 else 0"#
        ));
        let mut slots = Vec::new();
        for instr in decode_chunk(&vm.main_chunk).unwrap() {
            if let (Op::Const, Operands::Index(n)) = (instr.op, instr.operands)
                && matches!(&vm.main_chunk.constants[n as usize], Constant::String(s) if s == "cached" || s == "different")
            {
                slots.push(n as usize);
            }
        }
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0] == slots[1], second == "cached");
        vm.register_builtin(builtin, |args, heap| {
            for _ in 0..1024 {
                heap.alloc(HeapObject::String("garbage".into()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(injection_result(args, heap, "cached"))
        })
        .unwrap();
        vm.gc_test_trace = Some(vec![]);
        vm.gc_test_fault = Some(GcStage::Commit);
        let outcome = vm.run();
        assert_eq!(vm.heap.live_count(), roots + 1025);
        assert_eq!(vm.heap.successful_allocations(), allocations + 1025);
        assert!(vm.heap.should_collect());
        assert!(vm.string_cache.get(usize::MAX, slots[0]).is_some());
        if second == "cached" {
            outcome.unwrap();
            assert!(matches!(vm.get_global("result"), Some(Value::Int(7))));
            assert_eq!(vm.gc_test_fault, Some(GcStage::Commit));
            assert!(vm.gc_test_trace.as_ref().unwrap().is_empty());
        } else {
            assert_eq!(outcome.unwrap_err().message, SCRATCH);
            assert_commit_failure(&vm);
            assert!(vm.string_cache.get(usize::MAX, slots[1]).is_none());
        }
        eprintln!(
            "{module} slots={slots:?} live={} due, fault={:?}",
            vm.heap.live_count(),
            vm.gc_test_fault
        );
    }
}

#[test]
fn limit_pressure_is_forced_even_when_cadence_is_also_due() {
    let mut costs = Vec::new();
    for forced in [false, true] {
        let mut vm = machine("val result = \"live\"");
        garbage(&mut vm, 1024);
        if forced {
            vm.set_max_heap(1024);
        }
        vm.set_fuel(100_000);
        vm.gc_test_trace = Some(Vec::new());
        vm.run().unwrap();
        let gc: u64 = vm
            .gc_test_trace
            .as_ref()
            .unwrap()
            .iter()
            .map(|(_, n)| n.unwrap())
            .sum();
        assert!(gc > 0);
        costs.push((vm.fuel_budget().unwrap().used(), gc));
    }
    assert_eq!(costs[1].0, costs[0].0 + costs[1].1);
}

#[test]
fn spilled_field_roots_survive_translated_caller_to_allocating_fallback() {
    check_spill(false, false);
}
#[cfg(feature = "builtin-convert")]
#[test]
fn spilled_field_roots_survive_translated_caller_to_allocating_fallback_convert() {
    check_spill(true, false);
}
#[cfg(feature = "builtin-testing")]
#[test]
fn spilled_field_roots_survive_translated_caller_to_allocating_fallback_testing() {
    check_spill(false, true);
}
#[cfg(all(feature = "builtin-convert", feature = "builtin-testing"))]
#[test]
fn spilled_field_roots_survive_translated_caller_to_allocating_fallback_convert_testing() {
    check_spill(true, true);
}

fn check_spill(convert: bool, testing: bool) {
    let (formatting, argument) = if convert {
        ("import __Builtin.Int", "BuiltinInt.to_string 7")
    } else {
        (r#"fun fresh s = s ^ """#, r#"fresh "7""#)
    };
    let (module, builtin, call) = if testing {
        ("Testing", "panic", r#"BuiltinTesting.panic "inject""#)
    } else {
        ("IntegerDomain", BRIDGE, CALL)
    };
    let source = format!(
        "import __Builtin.{module}
        {formatting}
        fun allocating s = let
        val _ = {call} val tuple = (s,s,s,s,s,s)
        in case tuple of (a,b,c,d,e,f) => a end
        fun caller s = let val _ = allocating s in s end
        val result = caller ({argument})"
    );
    for bytes in [false, true] {
        for slice in [false, true] {
            for fault in [false, true] {
                let mut vm = super::tests::trusted_vm(&source);
                vm.register_builtin(
                    builtin,
                    if bytes {
                        |args, heap| spill_pressure(args, heap, true)
                    } else {
                        |args, heap| spill_pressure(args, heap, false)
                    },
                )
                .unwrap();
                let proto = |name| {
                    vm.protos
                        .iter()
                        .position(|p| p.name.as_deref() == Some(name))
                        .unwrap()
                };
                let caller = proto("caller");
                let allocating = proto("allocating");
                #[cfg(feature = "register-vm")]
                {
                    assert!(vm.register_code.is_register(caller));
                    assert!(!vm.register_code.is_register(allocating));
                }
                vm.gc_test_trace = Some(vec![]);
                vm.gc_test_fault = fault.then_some(GcStage::Commit);
                if slice {
                    run_spill_slices(&mut vm, caller, allocating, fault);
                } else if fault {
                    assert_eq!(vm.run().unwrap_err().message, SCRATCH);
                } else {
                    vm.run().unwrap();
                }
                assert!(committed(&vm));
                assert_eq!(vm.heap.host_work_used(), 1);
                let garbage = vm
                    .heap
                    .count_objects(|obj| matches!(obj, HeapObject::String(s) if s.len() == 1024));
                assert_eq!(garbage, usize::from(fault));
                if fault {
                    assert_commit_failure(&vm);
                } else {
                    let result = *vm.get_global("result").unwrap();
                    assert_eq!(heap_string(result, &vm.heap), "7");
                    assert_eq!(
                        vm.heap.successful_allocations(),
                        vm.heap.live_count() as u64 + 1
                    );
                    if !convert {
                        assert!(
                            vm.string_cache
                                .values()
                                .any(|r| heap_string(Value::Heap(r), &vm.heap) == "7")
                        );
                        assert_eq!(
                            vm.heap.count_objects(
                                |obj| matches!(obj, HeapObject::String(s) if s.as_ref() == "7")
                            ),
                            2
                        );
                    }
                }
                eprintln!(
                    "spill C={convert} T={testing} register={} bytes={bytes} slice={slice} fault={fault} commit live={} allocated={}",
                    cfg!(feature = "register-vm"),
                    vm.heap.live_count(),
                    vm.heap.successful_allocations()
                );
            }
        }
    }
}

fn spill_pressure(args: &[Value], heap: &mut Heap, bytes: bool) -> Result<Value, String> {
    heap.alloc(HeapObject::String("g".repeat(1024).into()))
        .map_err(|e| e.to_string())?;
    if bytes {
        heap.set_max_bytes(heap.live_bytes());
        assert!(heap.ensure_can_allocate_bytes(1).is_err());
    } else {
        heap.set_max_objects(heap.live_count());
        assert_eq!(heap.max_objects(), Some(heap.live_count()));
    }
    assert!(!heap.should_collect() && !heap.should_collect_at_boundary());
    Ok(injection_result(args, heap, "inject"))
}

fn run_spill_slices(vm: &mut VM, caller: usize, allocating: usize, fault: bool) {
    let mut at_tuple = false;
    for _ in 0..1000 {
        let outcome = vm.run_slice(1);
        if at_tuple {
            assert!(committed(vm));
        }
        match outcome {
            RunResult::Yielded => (),
            RunResult::Failed(ProcessFailure::RuntimeError(m))
                if fault && m == SCRATCH && at_tuple =>
            {
                return;
            }
            RunResult::Done if !fault && at_tuple => return,
            other => panic!("unexpected sliced outcome: {other:?}"),
        }
        if !at_tuple {
            assert!(vm.gc_test_trace.as_ref().unwrap().is_empty());
            if next_op(vm) == Op::MakeTuple {
                let [.., outer, inner] = vm.frames.as_slice() else {
                    panic!("missing caller")
                };
                assert_eq!((outer.proto_idx, inner.proto_idx), (caller, allocating));
                let fields = &vm.stack()[vm.stack().len() - 6..];
                let Value::Heap(r) = fields[0] else {
                    panic!("missing argument")
                };
                assert!(
                    fields
                        .iter()
                        .all(|v| matches!(v, Value::Heap(s) if *s == r))
                );
                assert_eq!(heap_string(fields[0], &vm.heap), "7");
                assert!(!vm.string_cache.values().any(|s| s == r));
                assert!(
                    !vm.globals
                        .iter()
                        .flatten()
                        .any(|v| matches!(v, Value::Heap(s) if *s == r))
                );
                at_tuple = true;
            }
        }
    }
    panic!("spill fixture did not finish in 1000 slices");
}

#[test]
fn seven_allocating_families_preserve_results_at_adjacent_limits() {
    let concat = format!(r#"{COMPONENTS} val result = if {DYNAMIC} = "1234" then 7 else 0"#);
    let sources = [
        "val result = if \"constant\" = \"constant\" then 7 else 0",
        &concat,
        "fun first t = case t of (a,b,c,d,e,f) => a val result = first (7,2,3,4,5,6)",
        "datatype T = Box of Int * Int * Int * Int * Int * Int
         fun first (Box (a,b,c,d,e,f)) = a val result = first (Box (7,2,3,4,5,6))",
        "val result = case [7] of x :: _ => x | _ => 0",
        "fun mk (n : Int) = fn x => n + x val f = mk 3 val result = f 4",
        GROUP,
    ];
    for source in sources {
        check_adjacent(source);
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn seven_allocating_families_preserve_results_at_adjacent_limits_convert() {
    check_adjacent(
        r#"import __Builtin.Int
         val result = if (BuiltinInt.to_string 12 ^ BuiltinInt.to_string 34) = "1234" then 7 else 0"#,
    );
}

fn check_adjacent(source: &str) {
    let mut plain = machine(source);
    plain.run().unwrap();
    assert!(matches!(plain.get_global("result"), Some(Value::Int(7))));
    let allocations = plain.heap.successful_allocations() as usize;
    // Bounded deterministic quota-boundary tests, not performance sampling.
    for bytes in [false, true] {
        let mut low = 0;
        let mut high = if bytes {
            plain.heap.peak_bytes()
        } else {
            allocations
        };
        while low < high {
            let mid = low + (high - low) / 2;
            let mut vm = machine(source);
            if bytes {
                vm.set_max_memory_bytes(mid);
            } else {
                vm.set_max_heap(mid);
            }
            match vm.run() {
                Ok(()) => {
                    assert!(matches!(vm.get_global("result"), Some(Value::Int(7))));
                    high = mid;
                }
                Err(e) => {
                    assert_quota_refusal(e, bytes);
                    low = mid + 1;
                }
            }
        }
        assert!(low > 0);
        eprintln!("{source}: bytes={bytes} boundary={low}");
        for limit in [low - 1, low, low + 1] {
            let mut vm = machine(source);
            if bytes {
                vm.set_max_memory_bytes(limit);
            } else {
                vm.set_max_heap(limit);
            }
            if limit < low {
                assert_quota_refusal(vm.run().unwrap_err(), bytes);
            } else {
                vm.run().unwrap();
                assert!(matches!(vm.get_global("result"), Some(Value::Int(7))));
            }
        }
    }
}
