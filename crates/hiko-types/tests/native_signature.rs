use hiko_builtin_meta::BuiltinTypeSignature;
use hiko_types::infer::InferCtx;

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
    ] {
        let error = ctx.bind_extension_builtin(name, signature(ty)).unwrap_err();
        assert!(
            error.contains("result type variable 'a' is not supplied by an argument"),
            "{error}"
        );
        assert!(ctx.lookup_type(name).is_none());
    }
    let error = ctx
        .bind_extension_builtin(name, signature("string -> 'b"))
        .unwrap_err();
    assert!(error.contains("unknown type variable 'b'"), "{error}");

    for (name, ty) in [
        (name, "'a list -> 'a"),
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
