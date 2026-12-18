use hiko_builtin_meta::BuiltinTypeSignature;
use hiko_types::infer::InferCtx;

#[test]
fn natural_positive_extension_types_are_rejected_before_binding() {
    let mut ctx = InferCtx::new();
    for name in ["natural", "positive"] {
        assert!(ctx.add_opaque_type(name).is_err());
    }
    for ty in [
        "unit -> natural",
        "positive -> int",
        "int -> natural list",
        "(unit -> positive) -> unit",
        "int * natural pid -> unit",
    ] {
        let error = ctx
            .bind_extension_builtin("ext_domain", BuiltinTypeSignature { vars: &[], ty })
            .unwrap_err();
        assert!(error.contains("reserved for core"), "{ty}: {error}");
        assert!(ctx.lookup_type("ext_domain").is_none());
    }
}

#[test]
fn extension_builtin_cannot_bind_an_unsupplied_result_variable() {
    let mut ctx = InferCtx::new();
    let name = "ext_decode";
    let signature = |ty| BuiltinTypeSignature { vars: &["a"], ty };

    // Extension functions only read argument data: they cannot call a
    // callback or await a process.
    for ty in [
        "string -> 'a",
        "('a -> unit) -> 'a",
        "('a -> unit) Option.option -> 'a",
        "(unit -> 'a) -> 'a",
        "'a pid -> 'a",
        "'a pid -> 'a pid * 'a",
        "'a pid list -> 'a Option.option",
    ] {
        let error = ctx.bind_extension_builtin(name, signature(ty)).unwrap_err();
        assert!(
            error.contains("result type variable 'a' is not supplied by an argument"),
            "{error}"
        );
        assert!(ctx.lookup_type(name).is_none());
    }
    // Supplying 'b separately does not let the extension change a PID's type.
    let relabel = BuiltinTypeSignature {
        vars: &["a", "b"],
        ty: "'a pid * 'b -> 'b pid",
    };
    let error = ctx.bind_extension_builtin(name, relabel).unwrap_err();
    assert!(error.contains("result pid must match"), "{error}");
    assert!(ctx.lookup_type(name).is_none());

    let error = ctx
        .bind_extension_builtin(name, signature("string -> 'b"))
        .unwrap_err();
    assert!(error.contains("unknown type variable 'b'"), "{error}");
    assert!(ctx.lookup_type(name).is_none());

    for (name, ty) in [
        (name, "'a list -> 'a"),
        ("ext_pid", "'a pid -> 'a pid"),
        ("ext_pids", "'a pid list -> 'a pid list"),
        ("ext_nested", "'a pid Option.option -> 'a pid list"),
        ("ext_option", "'a Option.option -> 'a Option.option"),
        (
            "ext_await",
            "'a BuiltinFiber.await_result -> 'a BuiltinFiber.await_result",
        ),
    ] {
        ctx.bind_extension_builtin(name, signature(ty)).unwrap();
        assert!(ctx.lookup_type(name).is_some());
    }
}
