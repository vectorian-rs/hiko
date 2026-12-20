use super::*;
#[cfg(not(feature = "opcode-stats"))]
use std::{cell::Cell, time::Duration};

#[cfg(feature = "opcode-stats")]
#[test]
fn rejects_opcode_stats() {
    assert!(LocalTuple::compile(0).is_err());
}

#[cfg(not(feature = "opcode-stats"))]
fn halted() -> VM {
    let input = LocalTuple::compile(10).unwrap();
    let mut vm = input.config.build_vm(input.program).unwrap();
    vm.run().unwrap();
    vm
}

#[cfg(not(feature = "opcode-stats"))]
#[test]
fn boundary_and_answers() {
    for measure in [false, true] {
        let reads = Cell::new(0);
        let vm = halted();
        let budget = vm.fuel_budget().unwrap().clone();
        let setup = budget.used();
        assert!(setup > 0);
        let prepared = Prepared::stage(vm).unwrap();
        let base = Instant::now();
        let (answer, reading) = prepared
            .once(measure, || {
                let i = reads.get();
                reads.set(i + 1);
                if i == 0 {
                    assert_eq!(budget.used(), setup);
                } else {
                    assert!(budget.used() > setup && budget.used() < 50000000);
                }
                base + Duration::from_nanos(i * 37)
            })
            .unwrap();
        assert_eq!(answer, 10);
        assert_eq!(reads.get(), if measure && !METRICS { 2 } else { 0 });
        match reading {
            Reading::Untimed => assert!(!measure),
            Reading::Elapsed(ns) => assert_eq!(ns, 37),
            Reading::Counts(c) => {
                assert_eq!(c.host, 0);
                assert_eq!(c.vm, budget.used() - setup);
                assert!(c.allocations > 0);
            }
        }
    }
    for n in [0, 10, 100, 1000] {
        let p = LocalTuple::compile(n).unwrap();
        for measure in [false, true] {
            assert_eq!(p.execute(measure).unwrap().0, n as i64);
        }
    }
}

#[cfg(not(feature = "opcode-stats"))]
#[test]
fn fuel_is_shared_by_setup_and_operation() {
    let vm = halted();
    let budget = vm.fuel_budget().unwrap().clone();
    Prepared::stage(vm)
        .unwrap()
        .once(false, Instant::now)
        .unwrap();
    let total = budget.used();
    for limit in [total - 1, total, total + 1] {
        let mut p = LocalTuple::compile(10).unwrap();
        p.config.limits.max_work = Some(limit);
        assert_eq!(p.execute(false).is_ok(), limit >= total);
    }
}

#[cfg(not(any(feature = "opcode-stats", feature = "heap-metrics")))]
#[test]
fn zero_and_reverse_intervals_are_invalid() {
    let end = Instant::now();
    for delta in [0, 1] {
        let start = Cell::new(end + Duration::from_nanos(delta));
        assert!(
            Prepared::stage(halted())
                .unwrap()
                .once(true, || start.replace(end))
                .is_err()
        );
    }
}

#[cfg(not(feature = "opcode-stats"))]
#[test]
fn refuses_nonterminal_or_invalid_setup() {
    let faults: &[fn(&mut VM)] = &[
        |v| v.gc_failure = Some("failed".into()),
        |v| v.frames.clear(),
        |v| v.frames[0].ip = 0,
        |v| v.gc_test_fault = Some(crate::heap::GcStage::Commit),
        |v| {
            for proto in std::sync::Arc::make_mut(&mut v.protos) {
                proto.arity = 2;
            }
        },
        |v| v.request_cancellation(),
        |v| v.pending_runtime_request = Some(super::super::RuntimeRequest::Await(1)),
        |v| v.fuel_remaining = Some(1),
        |v| v.globals.fill(Some(Value::Unit)),
        |v| {
            let mut names = v.global_names.to_vec();
            names.push("benchThunk$1".into());
            v.global_names = names.into();
        },
    ];
    for fault in faults {
        let mut vm = halted();
        fault(&mut vm);
        assert!(Prepared::stage(vm).is_err());
    }
    let p = Prepared::stage(halted()).unwrap();
    let budget = p.0.fuel_budget().unwrap().clone();
    budget.reserve_up_to(u64::MAX);
    assert!(p.once(false, Instant::now).unwrap_err().is_fuel_exhausted());
}
