mod common;

use hiko_vm::value::Value;
use hiko_vm::vm::VM;

fn bridge(name: &str, arg: &str) -> VM {
    VM::new(common::compile_source(&format!(
        "import __Builtin.IntegerDomain
val _ = BuiltinIntegerDomain.{name} ({arg})"
    )))
}

#[test]
fn natural_positive_overrides_cannot_publish_invalid_results() {
    for (name, arg, domain) in [
        ("natural_of_int", "0", "Natural"),
        ("positive_of_int", "1", "Positive"),
        (
            "positive_to_natural",
            "BuiltinIntegerDomain.positive_of_int 1",
            "Natural",
        ),
    ] {
        bridge(name, arg).run().unwrap();
        let mut vm = bridge(name, arg);
        vm.register_builtin(
            name,
            if domain == "Natural" {
                |_, _| Ok(Value::Int(-1))
            } else {
                |_, _| Ok(Value::Int(0))
            },
        );
        let err = vm.run().unwrap_err();
        assert!(
            err.message.contains(&format!("invalid {domain}")),
            "{err:?}"
        );

        let mut vm = bridge(name, arg);
        vm.register_builtin(name, |_, _| Ok(Value::Unit));
        assert!(
            vm.run()
                .unwrap_err()
                .message
                .contains(&format!("invalid {domain}"))
        );

        let mut vm = bridge(name, arg);
        vm.register_async_builtin(name, |_, _| panic!("must not prepare"));
        assert!(
            vm.run()
                .unwrap_err()
                .message
                .contains("async integer domain")
        );
    }
    let mut vm = bridge("natural_to_int", "BuiltinIntegerDomain.natural_of_int 1");
    vm.register_builtin("natural_to_int", |_, _| Ok(Value::Int(-1)));
    vm.run().unwrap();
}
