mod common;

use hiko_vm::value::Value;
use hiko_vm::vm::VM;

fn bridge(name: &str, arg: &str) -> VM {
    let program = common::native::compile_native(&format!(
        "import __Builtin.IntegerDomain
val _ = BuiltinIntegerDomain.{name} ({arg})"
    ));
    let host = hiko_vm::extension::NativeHost::Trusted {
        max_live_calls: 1,
        max_calls: 4,
    };
    hiko_vm::builder::VMBuilder::new_with_host(program, host)
        .with_core()
        .build()
}

#[test]
fn natural_positive_overrides_cannot_publish_invalid_results() {
    use hiko_vm::value::BuiltinFn;
    let negative: BuiltinFn = |_, _| Ok(Value::Int(-1));
    let zero: BuiltinFn = |_, _| Ok(Value::Int(0));
    for (name, arg, domain, invalid) in [
        ("natural_of_int", "0", "Natural", negative),
        ("positive_of_int", "1", "Positive", zero),
        (
            "positive_to_natural",
            "BuiltinIntegerDomain.positive_of_int 1",
            "Natural",
            negative,
        ),
    ] {
        bridge(name, arg).run().unwrap();
        for result in [invalid, |_, _| Ok(Value::Unit)] {
            let mut vm = bridge(name, arg);
            vm.register_builtin(name, result).unwrap();
            let err = vm.run().unwrap_err();
            assert!(
                err.message.contains(&format!("invalid {domain}")),
                "{err:?}"
            );
        }

        let mut vm = bridge(name, arg);
        let error = vm
            .register_async_builtin(name, |_, _| panic!("must not prepare"))
            .unwrap_err();
        assert!(error.contains("async integer domain"));
        vm.run().unwrap();
    }
    let mut vm = bridge("natural_to_int", "BuiltinIntegerDomain.natural_of_int 1");
    vm.register_builtin("natural_to_int", |_, _| Ok(Value::Int(-1)))
        .unwrap();
    vm.run().unwrap();
}
