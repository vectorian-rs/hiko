use super::*;
use hiko_builtin_meta::builtins;
use hiko_syntax::lexer::Lexer;
use hiko_syntax::parser::Parser;

#[test]
fn source_names_do_not_inherit_caller_bindings_or_host_bridges() {
    let mut ctx = InferCtx::new();
    ctx.bind("caller".into(), Scheme::mono(Type::int()));
    ctx.add_opaque_type("host_handle").unwrap();
    ctx.bind_extension_builtin(
        "host_make",
        hiko_builtin_meta::BuiltinTypeSignature {
            vars: &[],
            ty: "unit -> host_handle",
        },
    )
    .unwrap();
    let mut saved = SourceNames::default();
    ctx.swap_source_names(&mut saved);
    assert!(!ctx.has_value("caller"));
    assert!(!ctx.has_value("host_make"));
    assert!(!ctx.names.type_arities.contains_key("HostHandle"));
    assert!(ctx.names.opaque_types.is_empty());
    assert_eq!(ctx.names.type_arities.get("List"), Some(&1));
    ctx.bind("module_value".into(), Scheme::mono(Type::float()));
    ctx.swap_source_names(&mut saved);
    assert!(ctx.has_value("caller"));
    assert!(ctx.has_value("host_make"));
    assert!(!ctx.has_value("module_value"));
}

#[test]
fn extension_type_diagnostics_use_the_source_name_without_rebinding_the_type() {
    let source = "val h : Int = host_make ()";
    let program = Parser::new(Lexer::new(source, 7).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let mut ctx = InferCtx::new();
    ctx.interner = program.interner.clone();
    ctx.add_opaque_type("host_handle").unwrap();
    ctx.bind_extension_builtin(
        "host_make",
        hiko_builtin_meta::BuiltinTypeSignature {
            vars: &[],
            ty: "unit -> host_handle",
        },
    )
    .unwrap();
    let error = ctx.infer_program(&program).unwrap_err();
    assert!(error.message.contains("HostHandle"), "{error:?}");
    assert!(!error.message.contains("host_handle"), "{error:?}");
    assert_eq!(ctx.names.type_identities["HostHandle"], "host_handle");
    assert_eq!(error.span.file_id, 7);
}

#[test]
fn conflicting_extension_spellings_do_not_rebind_the_existing_type() {
    let mut ctx = InferCtx::new();
    ctx.add_opaque_type("foo_bar").unwrap();
    let error = ctx.add_opaque_type("fooBar").unwrap_err();
    assert!(error.contains("'fooBar' maps to 'FooBar'"), "{error}");
    assert_eq!(ctx.names.type_identities["FooBar"], "foo_bar");
}

#[test]
fn source_names_preserve_the_type_arena_and_sticky_cumulative_budget() {
    let mut ctx = InferCtx::new();
    let first = ctx.fresh_id();
    ctx.bind_var(first, Type::int());
    let context = WorkContext {
        construct: WorkConstruct::Inference,
        span: Span::dummy(),
    };
    let limit = ctx.type_work() + 2;
    ctx.set_max_type_work(limit);
    ctx.charge_at(context, 1).unwrap();
    let mut saved = SourceNames::default();
    ctx.swap_source_names(&mut saved);
    assert_eq!(ctx.fresh_id(), first + 1);
    assert_eq!(ctx.subst.get(&first), Some(&Type::int()));
    assert_eq!(ctx.levels.len(), 2);
    ctx.charge_at(context, 1).unwrap();
    assert_eq!(ctx.type_work(), limit);
    assert!(ctx.charge_at(context, 1).is_err());
    ctx.swap_source_names(&mut saved);
    assert_eq!(ctx.type_work(), limit);
    assert_eq!(ctx.subst.get(&first), Some(&Type::int()));
    assert!(
        ctx.charge_at(context, 0).is_err(),
        "exhaustion must remain sticky"
    );
}

/// A context with every builtin signature bound, including module-only
/// ones, as a compiler-owned module scope sees them. These tests exercise
/// the signatures; the public naming boundary has its own tests.
fn trusted_ctx(interner: StringInterner) -> InferCtx {
    let mut ctx = InferCtx::new();
    ctx.interner = interner;
    for (name, sig) in hiko_builtin_meta::builtin_type_signatures() {
        let scheme = ctx
            .parse_builtin_scheme(sig)
            .unwrap_or_else(|err| panic!("invalid builtin type signature for {name}: {err}"));
        ctx.bind(name.to_string(), scheme);
    }
    ctx
}

fn infer(input: &str) -> InferCtx {
    let tokens = Lexer::new(input, 0).tokenize().expect("lex error");
    let program = Parser::new(tokens).parse_program().expect("parse error");
    let program = hiko_syntax::desugar::desugar_program(program);
    let mut ctx = trusted_ctx(program.interner.clone());
    ctx.infer_program(&program).expect("type error");
    ctx
}

fn infer_error(input: &str) -> TypeError {
    let tokens = Lexer::new(input, 0).tokenize().expect("lex error");
    let program = Parser::new(tokens).parse_program().expect("parse error");
    let program = hiko_syntax::desugar::desugar_program(program);
    let mut ctx = trusted_ctx(program.interner.clone());
    ctx.infer_program(&program).unwrap_err()
}

fn infer_err(input: &str) -> String {
    infer_error(input).message
}

#[test]
fn test_template_holes_are_plain_string_references() {
    let ctx = infer(
        r#"val staging = "s" val hh = "07"
               val path = $"{staging}/hour={hh}"
               fun f staging = $"{staging}""#,
    );
    assert_eq!(type_of(&ctx, "path"), "String");
    assert_eq!(type_of(&ctx, "f"), "String -> String");
}

#[test]
fn test_template_use_errors_point_at_the_template() {
    for src in [
        r#"val x = "s" val b = if $"{x}" then 1 else 2"#,
        r#"val x = "s" val b = if $"a{x}" then 1 else 2"#,
        r#"val b = if $"a" then 1 else 2"#,
    ] {
        let err = infer_error(src);
        let start = src.find("$\"").unwrap() as u32;
        let end = src.find(" then").unwrap() as u32;
        assert_eq!((err.span.start, err.span.end), (start, end), "{src}");
    }
}

#[test]
fn test_template_errors_point_at_the_hole() {
    for (src, message) in [
        (r#"val x = 1 val s = $"{x}""#, "type mismatch"),
        (r#"val x = 1 val s = $"a{x}b""#, "type mismatch"),
        (r#"val x = 1 val s = $"\n\x41{x}""#, "type mismatch"),
        (r#"val s = $"a{x}""#, "unbound variable: x"),
    ] {
        let err = infer_error(src);
        assert!(err.message.contains(message), "{src}: {}", err.message);
        let hole = src.find("{x}").unwrap() as u32 + 1;
        assert_eq!((err.span.start, err.span.end), (hole, hole + 1), "{src}");
    }
}

#[test]
fn record_mismatches_point_to_available_field_syntax() {
    for (input, message, highlighted) in [
        ("val r : {x : Int} = {x = true}", "record field 'x'", "true"),
        (
            "val r = ({x = 0, z = 1} : {x : Int})",
            "unmatched field 'z'",
            "z",
        ),
        (
            "val r : {x : Int, z : Int} = {x = 0}",
            "unmatched field 'z'",
            "z",
        ),
        (
            "val r = ({outer = {x = true}} : {outer : {x : Int}})",
            "record field 'x'",
            "true",
        ),
        (
            "type T = {x : Int, z : Int} val r : T = {x = 0}",
            "unmatched field 'z'",
            "{x = 0}",
        ),
        (
            "val x = case {x = 0} of {x = true} => 0",
            "record field 'x'",
            "true",
        ),
    ] {
        let error = infer_error(input);
        assert!(error.message.contains(message), "{input}: {error:?}");
        assert_eq!(
            &input[error.span.start as usize..error.span.end as usize],
            highlighted,
            "{input}: {error:?}",
        );
    }
}

#[test]
fn record_shapes_and_projection_diagnostics() {
    let ctx = infer(
        "type T = {label : String, n : Int} val r : T = {n = 2, label = \"two\"} val x = r.label",
    );
    assert_eq!(type_of(&ctx, "r"), "{label : String, n : Int}");
    assert_eq!(type_of(&ctx, "x"), "String");
    for (src, message) in [
        ("fun f x = x.name", "annotate the receiver"),
        (
            "val x = {name = \"ok\"}.missing",
            "unknown record field 'missing'",
        ),
        ("val x = (1, 2).name", "projection requires a record"),
        (
            "datatype T = T of {name : String} val x = (T {name = \"ok\"}).name",
            "projection requires a record",
        ),
        (
            "val x : {x : Int, y : Int} = {x = 0}",
            "unmatched field 'y'",
        ),
        ("val x : {x : Int} = {x = 0, y = 1}", "unmatched field 'y'"),
        ("val x : {x : Int} = {x = true}", "record field 'x'"),
        ("val x : Int * Int = {x = 0, y = 1}", "type mismatch"),
        ("val x : Unit = {}", "type mismatch"),
        (
            "val x = {f = fn x => x} = {f = fn x => x}",
            "equality types",
        ),
        ("val x = {xs = [1]} <> {xs = [1]}", "equality types"),
        ("fun f {flag = true} = 1", "non-exhaustive"),
        (
            "signature S = sig type T val r : T end structure M :> S = struct type T = {x : Int} val r = {x = 1} end val y = M.r.x",
            "projection requires a record",
        ),
    ] {
        let error = infer_err(src);
        assert!(error.contains(message), "{src}: {error}");
    }

    let ctx = infer("fun f {x = _, y = _} = 1 | f {y = _, x = _} = 2");
    assert!(ctx.warnings.iter().any(|w| w.message.contains("redundant")));
}

#[test]
fn record_type_work_is_cumulative_and_bounded() {
    // Use the CLI's stack size for the near-limit nested fixture.
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(|| {
            for shape in [
                (|size: usize| {
                    let fields = (0..size)
                        .rev()
                        .map(|i| format!("f{i:03} = 1"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("val r = {{{fields}}} val projected = r.f000")
                }) as fn(usize) -> String,
                |size| format!("val r = {}1{}", "{field = ".repeat(size), "}".repeat(size)),
                |size| {
                    format!(
                        "val r = {{b = 2, a = 1}}\n{}",
                        "val projected = r.b\n".repeat(size)
                    )
                },
            ] {
                let work = [32, 64, 128].map(|size| infer(&shape(size)).type_work());
                eprintln!("record type work at 32/64/128: {work:?}");
                assert!(work[0] < work[1] && work[1] < work[2], "{work:?}");
                assert!(work[2] <= 6 * work[0], "{work:?}");
            }
        })
        .unwrap()
        .join()
        .unwrap();

    let source =
        "val r = {z = 1, a = true} val x = case r of {a = true, z = n} => n | {z = n, a = _} => n";
    let program = hiko_syntax::desugar::desugar_program(
        Parser::new(Lexer::new(source, 0).tokenize().unwrap())
            .parse_program()
            .unwrap(),
    );
    let used = infer(source).type_work();
    let mut ctx = trusted_ctx(program.interner.clone());
    ctx.set_max_type_work(used);
    ctx.infer_program(&program).unwrap();
    let mut ctx = trusted_ctx(program.interner.clone());
    ctx.set_max_type_work(used - 1);
    assert!(
        ctx.infer_program(&program)
            .unwrap_err()
            .message
            .contains("work limit")
    );
    let work = ctx.type_work();
    ctx.set_max_type_work(u64::MAX);
    assert!(
        ctx.infer_program(&program)
            .unwrap_err()
            .message
            .contains("work limit")
    );
    assert_eq!(ctx.type_work(), work);
}

/// `val x0 = 0 val x1 = (x0, x0) ...`: the type of `xn` has 2^n leaves.
fn doubling_tuples(n: usize) -> String {
    let mut src = String::from("val x0 = 0\n");
    for i in 1..=n {
        src.push_str(&format!("val x{i} = (x{}, x{})\n", i - 1, i - 1));
    }
    src
}

#[test]
fn test_exponential_type_hits_the_work_limit() {
    let start = std::time::Instant::now();
    let msg = infer_err(&doubling_tuples(30));
    assert!(
        msg.contains("type checking exceeded its work limit: max_type_work (10000000)"),
        "{msg}"
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn test_exponential_let_polymorphism_hits_the_work_limit() {
    let mut src = String::from("fun f0 x = (x, x)\n");
    for i in 1..10 {
        src.push_str(&format!("fun f{i} x = f{} (f{} x)\n", i - 1, i - 1));
    }
    let msg = infer_err(&src);
    assert!(msg.contains("exceeded its work limit"), "{msg}");
}

#[test]
fn test_type_work_limit_is_configurable() {
    let tokens = Lexer::new(&doubling_tuples(8), 0)
        .tokenize()
        .expect("lex error");
    let program = Parser::new(tokens).parse_program().expect("parse error");
    let program = hiko_syntax::desugar::desugar_program(program);

    let mut ctx = InferCtx::new();
    ctx.interner = program.interner.clone();
    ctx.infer_program(&program).expect("type error");
    let used = ctx.type_work();

    let mut ctx = InferCtx::new();
    ctx.interner = program.interner.clone();
    ctx.set_max_type_work(used - 1);
    let msg = ctx.infer_program(&program).unwrap_err().message;
    assert!(
        msg.contains(&format!("max_type_work ({})", used - 1)),
        "{msg}"
    );
}

#[test]
fn test_many_declarations_do_not_rescan_closed_bindings() {
    // Generalizing used to walk every binding in scope, so work grew with
    // the square of the number of declarations.
    let src: String = (0..2000)
        .map(|i| format!("fun f{i} x = (x, {i})\nval v{i} = f{i} \"s\"\n"))
        .collect();
    let ctx = infer(&src);
    assert!(ctx.type_work() < 2_000_000, "{}", ctx.type_work());
}

#[test]
fn test_weak_bindings_do_not_make_generalization_quadratic() {
    // A value-restricted binding keeps a free type variable, so walking
    // the environment at each generalization never got to skip it.
    // 1,000 pairs cost 133,000 work by levels; walking the environment
    // cost 8,130,700.
    let src: String = (0..1000)
        .map(|i| format!("val w{i} = (fn x => x) (fn y => y)\nfun f{i} x = (x, w{i})\n"))
        .collect();
    let ctx = infer(&src);
    assert!(ctx.type_work() < 500_000, "{}", ctx.type_work());
}

#[test]
fn test_weak_type_variable_is_not_generalized_by_a_later_declaration() {
    // `w`'s type variable belongs to the environment: `g` must not
    // generalize it, so its first use fixes it for the second.
    let msg = infer_err(
        "val w = (fn x => x) (fn y => y)
             fun g z = w z
             val a = g 1
             val b = g \"s\"",
    );
    assert!(msg.contains("mismatch"), "got: {msg}");
}

#[test]
fn test_weak_type_variable_inside_a_let_is_not_generalized() {
    let msg = infer_err(
        "fun f u =
               let
                 val w = (fn x => x) (fn y => y)
                 fun g z = w z
               in
                 (g 1, g \"s\")
               end",
    );
    assert!(msg.contains("mismatch"), "got: {msg}");
}

#[test]
fn test_effect_result_type_is_never_generalized() {
    // One unknown type shared by every `perform` and handler.
    let msg = infer_err(
        "effect Ask of Unit
             fun ask () = perform Ask ()
             val a = ask () + 1
             val b = ask () ^ \"s\"",
    );
    assert!(msg.contains("mismatch"), "got: {msg}");
}

#[test]
fn test_inner_function_generalizes_over_its_own_variables_only() {
    let ctx = infer(
        "fun pair x =
               let fun with_x y = (x, y)
               in (with_x 1, with_x \"s\") end",
    );
    let ty = type_of(&ctx, "pair");
    let var = ty.split(' ').next().unwrap();
    assert_eq!(ty.replace(var, "a"), "a -> (a * Int) * (a * String)");
}

#[test]
fn test_bindings_sharing_one_variable_do_not_chain() {
    // Each `val u = y` unifies two variables; binding the older one to
    // the newer made `y`'s type a chain every later lookup walked.
    let src = format!(
        "fun f y = let\n{}\nin u0 end",
        (0..800)
            .map(|i| format!("val u{i} = y\n"))
            .collect::<String>()
    );
    let ctx = infer(&src);
    assert!(ctx.type_work() < 50_000, "{}", ctx.type_work());
}

#[test]
fn test_effect_payload_row_is_never_generalized() {
    // A function-typed payload has a row variable that every `perform`
    // and handler shares, wherever the effect is declared.
    let ctx = infer(
        "effect E of Int -> Int
             fun g f = perform E f",
    );
    assert!(type_of(&ctx, "g").starts_with("(Int -> Int) -> "));
    infer(
        "fun h u = let effect E of Int -> Int in u end
             fun g f = perform E f",
    );
}

#[test]
fn test_a_failed_declaration_leaves_no_scope_behind() {
    let tokens = Lexer::new("fun f x = x + \"a\"", 0).tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let program = hiko_syntax::desugar::desugar_program(program);
    let mut ctx = InferCtx::new();
    ctx.interner = program.interner.clone();
    let scopes = ctx.names.scopes.len();
    assert!(ctx.infer_program(&program).is_err());
    assert_eq!(ctx.names.scopes.len(), scopes);
}

#[test]
fn test_a_structure_is_one_declaration_for_operators() {
    let ctx = infer(
        "structure S = struct
               fun sq x = x * x
               val n = sq 3
             end",
    );
    assert_eq!(type_of(&ctx, "S.sq"), "Int -> Int");
    let ctx = infer(
        "signature T = sig val f : Float -> Float end
             structure S :> T = struct fun f x = x * x end",
    );
    assert_eq!(type_of(&ctx, "S.f"), "Float -> Float");
    let msg = infer_err(
        "signature T = sig val f : a -> a end
             structure S :> T = struct fun f x = x * x end",
    );
    assert!(msg.contains("less polymorphic"), "{msg}");
}

#[test]
fn test_undecided_equality_names_no_internal_variable() {
    let msg = infer_err("fun f (x, y) = if x = y then [x] else []");
    assert!(msg.contains("decides the type of its operands"), "{msg}");
    assert!(!msg.contains('\''), "{msg}");
}

#[test]
fn infer_ctx_hides_all_metadata_builtins() {
    let ctx = InferCtx::new();
    for meta in builtins() {
        assert!(
            ctx.lookup_type(meta.name).is_none(),
            "raw builtin leaked into ordinary inference: {}",
            meta.name
        );
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn runtime_alias_scope_is_owned_and_restored() {
    let numeric = hiko_builtin_meta::internal_builtin_module("Numeric").unwrap();
    let other = hiko_builtin_meta::internal_builtin_module("Int").unwrap();
    let mut ctx = InferCtx::new();
    let tokens = Lexer::new("val captured = numeric_int32_add", 0)
        .tokenize()
        .unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    ctx.interner = program.interner;
    // A different compiler-owned module does not gain Numeric authority.
    assert!(ctx.infer_builtin_module(other, &program.decls).is_err());
    assert!(ctx.lookup_type("numeric_int32_add").is_none());
    ctx.infer_builtin_module(numeric, &program.decls).unwrap();
    assert!(ctx.lookup_type("captured").is_some());
    assert!(ctx.lookup_type("numeric_int32_add").is_none());

    // Restore an existing user binding even after an inference failure.
    let mut ctx = infer("val numeric_int32_add = fn (x : Int) => x");
    let tokens = Lexer::new("val bad = missing", 0).tokenize().unwrap();
    let program = Parser::with_interner(tokens, ctx.interner.clone())
        .parse_program()
        .unwrap();
    ctx.interner = program.interner;
    assert!(ctx.infer_builtin_module(numeric, &program.decls).is_err());
    assert_eq!(type_of(&ctx, "numeric_int32_add"), "Int -> Int");
}

/// The VM builds `BuiltinFiber.await_result` and `BuiltinFiber.error`
/// values from the tags in `hiko_builtin_meta`; those tags must match the
/// declaration order of the datatypes in the `__Builtin.Fiber` source.
#[cfg(feature = "builtin-process")]
#[test]
fn builtin_process_constructor_tags_match_runtime_abi() {
    use hiko_builtin_meta::{
        PROCESS_AWAIT_RESULT_CONSTRUCTORS, PROCESS_JOIN_ERROR_CONSTRUCTORS, internal_builtin_module,
    };
    let module = internal_builtin_module("Fiber").expect("Fiber module");
    let tokens = Lexer::new(module.source, 0).tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let program = hiko_syntax::desugar::desugar_program(program);
    let mut ctx = InferCtx::new();
    ctx.interner = program.interner;
    ctx.infer_builtin_module(module, &program.decls)
        .expect("trusted Process source");
    for &(name, arity) in hiko_builtin_meta::PROCESS_RUNTIME_TYPES {
        let source = hiko_builtin_meta::runtime_source_type_name(name);
        assert_eq!(ctx.names.type_arities.get(source), Some(&arity));
        assert_eq!(ctx.names.type_identities[source], name);
    }
    for &(name, tag, arity) in PROCESS_AWAIT_RESULT_CONSTRUCTORS
        .iter()
        .chain(PROCESS_JOIN_ERROR_CONSTRUCTORS)
    {
        let qualified = format!("BuiltinFiber.{name}");
        assert_eq!(ctx.constructor_tag(&qualified), Some(tag), "tag of {name}");
        let scheme = ctx
            .constructor_scheme(&qualified)
            .unwrap_or_else(|| panic!("missing constructor {qualified}"));
        let has_payload = matches!(scheme.ty, Type::Arrow(..));
        assert_eq!(has_payload, arity == 1, "arity of {name}");
    }
}

fn type_of(ctx: &InferCtx, name: &str) -> String {
    let scheme = ctx
        .lookup_type(name)
        .unwrap_or_else(|| panic!("no binding: {name}"));
    format!("{}", scheme.ty)
}

// ── Literals ─────────────────────────────────────────────────────

#[test]
fn test_int_lit() {
    let ctx = infer("val x = 42");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_float_lit() {
    let ctx = infer("val x = 3.14");
    assert_eq!(type_of(&ctx, "x"), "Float");
}

#[test]
fn test_string_lit() {
    let ctx = infer(r#"val x = "hello""#);
    assert_eq!(type_of(&ctx, "x"), "String");
}

#[test]
fn test_bool_lit() {
    let ctx = infer("val x = true");
    assert_eq!(type_of(&ctx, "x"), "Bool");
}

#[test]
fn test_unit() {
    let ctx = infer("val x = ()");
    assert_eq!(type_of(&ctx, "x"), "Unit");
}

// ── Functions ────────────────────────────────────────────────────

#[test]
fn test_identity() {
    let ctx = infer("val id = fn x => x");
    let scheme = ctx.lookup_type("id").unwrap();
    assert!(!scheme.vars.is_empty(), "id should be polymorphic");
}

#[test]
fn test_const_fn() {
    let ctx = infer("fun f (x : Int) y = x + y");
    assert_eq!(type_of(&ctx, "f"), "Int -> Int -> Int");
}

#[test]
fn test_higher_order() {
    let ctx = infer("fun twice f x = f (f x)");
    let scheme = ctx.lookup_type("twice").unwrap();
    assert!(!scheme.vars.is_empty());
}

#[test]
fn test_structure_qualified_call() {
    let ctx = infer(
        "structure Math = struct
               fun add (x : Int) y = x + y
             end
             val result = Math.add 1 2",
    );
    assert_eq!(type_of(&ctx, "result"), "Int");
}

#[test]
fn test_structure_internal_reference() {
    let ctx = infer(
        "structure M = struct
               fun f x = x + 1
               fun g y = f y
             end
             val result = M.g 41",
    );
    assert_eq!(type_of(&ctx, "result"), "Int");
}

#[test]
fn test_structure_signature_checked() {
    let ctx = infer(
        "signature LIST = sig
               val fold : (Int * Int -> Int) -> Int -> List(Int) -> Int
             end
             structure List : LIST = struct
               fun fold f acc xs =
                 case xs of
                     [] => acc
                   | x :: rest => fold f (f (x, acc)) rest
             end
             val result = List.fold (fn (x, acc) => x + acc) 0 [1, 2, 3]",
    );
    assert_eq!(type_of(&ctx, "result"), "Int");
}

#[test]
fn test_structure_signature_missing_export_rejected() {
    let msg = infer_err(
        "signature LIST = sig
               val fold : Int -> Int
             end
             structure List : LIST = struct
               fun map x = x
             end",
    );
    assert!(msg.contains("unbound variable: List.fold"), "got: {msg}");
}

#[test]
fn test_opaque_ascription_hides_datatype_representation() {
    let ctx = infer(
        "signature BOX = sig
               type T
               val make : Int -> T
               val get : T -> Int
             end
             structure Box :> BOX = struct
               datatype T = Box of Int
               fun make x = Box x
               fun get (Box x) = x
             end
             val result = Box.get (Box.make 41)",
    );
    assert_eq!(type_of(&ctx, "result"), "Int");
}

#[test]
fn test_opaque_ascription_hides_type_alias_equality() {
    let msg = infer_err(
        "signature QUEUE = sig
               type T(a)
               val empty : T(a)
             end
             structure Queue :> QUEUE = struct
               type T(a) = List(a) * List(a)
               val empty = ([], [])
             end
             val bad : List(Int) * List(Int) = Queue.empty",
    );
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_transparent_ascription_keeps_type_equalities() {
    let ctx = infer(
        "signature COUNTER = sig
               type T
               type Box(a)
               val zero : T
               val wrap : a -> Box(a)
             end
             structure C : COUNTER = struct
               type T = Int
               type Box(a) = List(a)
               val zero = 0
               fun wrap x = [x]
               val hidden = 1
             end
             val n = C.zero + 1
             val xs : List(Int) = C.wrap 1
             val z : C.T = 5",
    );
    assert_eq!(type_of(&ctx, "n"), "Int");
    assert_eq!(type_of(&ctx, "xs"), "List(Int)");
    // Transparency only reveals types; unlisted values stay hidden.
    let msg = infer_err(
        "signature S = sig type T val zero : T end
             structure C : S = struct type T = Int val zero = 0 val hidden = 1 end
             val h = C.hidden",
    );
    assert!(msg.contains("unbound variable: C.hidden"), "got: {msg}");
}

#[test]
fn test_opaque_ascription_hides_type_equalities() {
    for use_site in ["val n = C.zero + 1", "val z : C.T = 5"] {
        let msg = infer_err(&format!(
            "signature COUNTER = sig type T val zero : T end
                 structure C :> COUNTER = struct type T = Int val zero = 0 end
                 {use_site}"
        ));
        assert!(msg.contains("type mismatch"), "{use_site}: got: {msg}");
    }
}

#[test]
fn test_transparent_ascription_checks_type_specs() {
    let msg = infer_err(
        "signature S = sig type T val x : T end
             structure M : S = struct val x = 1 end",
    );
    assert!(msg.contains("unknown type"), "got: {msg}");
}

#[test]
fn test_opaque_ascription_hides_constructors() {
    let msg = infer_err(
        "signature BOX = sig
               type T
               val make : Int -> T
             end
             structure Box :> BOX = struct
               datatype T = Box of Int
               fun make x = Box x
             end
             val bad = Box.Box 1",
    );
    assert!(msg.contains("unknown constructor: Box.Box"), "got: {msg}");
}

/// Rows unify as sets with a tail. Stage 1 adds no labels, so these
/// cases are checked here directly.
#[test]
fn rows_unify_as_sets_with_a_tail() {
    let span = Span::dummy();
    let labels = |ls: &[&str]| ls.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    let mut ctx = InferCtx::new();
    let (a, b) = (ctx.fresh_id(), ctx.fresh_id());
    let r1 = Type::row(labels(&["A"]), Some(Type::Var(a)));
    let r2 = Type::row(labels(&["B"]), Some(Type::Var(b)));
    ctx.unify(&r1, &r2, span).unwrap();
    assert_eq!(ctx.apply(&r1), ctx.apply(&r2));
    let Type::Row(both, Some(_)) = ctx.apply(&r1) else {
        panic!("an open row with A and B")
    };
    assert_eq!(both, labels(&["A", "B"]));

    // A closed row gives an open one its extra labels, and closes it.
    let mut ctx = InferCtx::new();
    let b = ctx.fresh_id();
    let closed = Type::row(labels(&["A", "B"]), None);
    let open = Type::row(labels(&["A"]), Some(Type::Var(b)));
    ctx.unify(&closed, &open, span).unwrap();
    assert_eq!(ctx.apply(&open), closed);

    // A closed row cannot take labels.
    let mut ctx = InferCtx::new();
    let b = ctx.fresh_id();
    let closed = Type::row(labels(&["A"]), None);
    let open = Type::row(labels(&["B"]), Some(Type::Var(b)));
    assert!(ctx.unify(&closed, &open, span).is_err());
    assert!(ctx.unify(&open, &closed, span).is_err());

    // The same tail: the labels must agree.
    let mut ctx = InferCtx::new();
    let a = ctx.fresh_id();
    let r1 = Type::row(labels(&["A"]), Some(Type::Var(a)));
    let r2 = Type::row(labels(&["B"]), Some(Type::Var(a)));
    assert!(ctx.unify(&r1, &r2, span).is_err());
    assert!(ctx.unify(&r1, &r1.clone(), span).is_ok());
}

#[test]
fn extend_row_merges_sorted_labels() {
    let labels = |ls: &[&str]| ls.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    let tail = Type::row(labels(&["B", "D"]), Some(Type::Var(7)));
    assert_eq!(
        extend_row(&labels(&["A", "B", "C"]), tail),
        Type::row(labels(&["A", "B", "C", "D"]), Some(Type::Var(7)))
    );
    assert_eq!(
        extend_row(&labels(&["A"]), Type::Var(3)),
        Type::row(labels(&["A"]), Some(Type::Var(3)))
    );
}

#[test]
fn test_signature_type_variables_are_rigid() {
    for ascription in [":", ":>"] {
        let msg = infer_err(&format!(
            "signature S = sig
                   val coerce : a -> b
                 end
                 structure M {ascription} S = struct
                   fun coerce x = x
                 end
                 val s : String = M.coerce 42"
        ));
        assert!(msg.contains("does not match its signature"), "got: {msg}");
    }
}

#[test]
fn test_signature_rejects_weak_value_at_polymorphic_type() {
    let msg = infer_err(
        "signature S = sig
               val f : a -> a
             end
             structure M : S = struct
               val f = (fn x => x) (fn y => y)
             end",
    );
    assert!(msg.contains("less polymorphic"), "got: {msg}");
}

#[test]
fn test_signature_accepts_more_general_value() {
    let ctx = infer(
        "signature S = sig
               type Box(a)
               val wrap : a -> Box(a)
               val pair : Int -> Int * Int
             end
             structure M :> S = struct
               type Box(a) = List(a)
               fun wrap x = [x]
               fun pair x = (x, x)
             end
             val b = M.wrap true",
    );
    assert_eq!(type_of(&ctx, "b"), "M.Box(Bool)");
}

// ── Let-polymorphism ─────────────────────────────────────────────

#[test]
fn test_let_poly() {
    let ctx = infer("val r = let val id = fn x => x in (id 42, id true) end");
    assert_eq!(type_of(&ctx, "r"), "Int * Bool");
}

// ── Value restriction ────────────────────────────────────────────

#[test]
fn test_value_restriction() {
    let ctx = infer("val f = fn x => x val r = f 42");
    // f is polymorphic, r is int
    assert_eq!(type_of(&ctx, "r"), "Int");
}

// ── Datatypes ────────────────────────────────────────────────────

#[test]
fn test_option() {
    let ctx = infer("datatype Option(a) = None | Some of a val x = Some 42");
    assert_eq!(type_of(&ctx, "x"), "Option(Int)");
}

#[test]
fn test_option_none() {
    let ctx = infer("datatype Option(a) = None | Some of a val x = None");
    let scheme = ctx.lookup_type("x").unwrap();
    assert!(!scheme.vars.is_empty(), "None should be polymorphic");
}

// ── Pattern matching ─────────────────────────────────────────────

#[test]
fn test_case_option() {
    let ctx = infer(
        "datatype Option(a) = None | Some of a
             fun get_or_default opt d = case opt of None => d | Some x => x",
    );
    let scheme = ctx.lookup_type("get_or_default").unwrap();
    assert!(!scheme.vars.is_empty());
}

#[test]
fn test_pattern_tuple() {
    let ctx = infer("val (x, y) = (1, true)");
    assert_eq!(type_of(&ctx, "x"), "Int");
    assert_eq!(type_of(&ctx, "y"), "Bool");
}

// ── Lists ────────────────────────────────────────────────────────

#[test]
fn test_list_literal() {
    let ctx = infer("val xs = [1, 2, 3]");
    assert_eq!(type_of(&ctx, "xs"), "List(Int)");
}

#[test]
fn test_list_literal_elements_must_agree() {
    assert_eq!(
        infer_err("val xs = [1, 2, \"a\"]"),
        "type mismatch: expected String, found Int"
    );
    let ctx = infer("val xss = [[], [1], [2, 3]]");
    assert_eq!(type_of(&ctx, "xss"), "List(List(Int))");
}

#[test]
fn test_list_literal_of_values_is_generalized() {
    let ctx = infer("val xs = [[], []]");
    assert_eq!(ctx.lookup_type("xs").unwrap().vars.len(), 1);
}

#[test]
fn test_cons() {
    let ctx = infer("val xs = 1 :: [2, 3]");
    assert_eq!(type_of(&ctx, "xs"), "List(Int)");
}

#[test]
fn test_list_pattern() {
    // Note: hd returns 0 for empty list, so type is int list -> int
    let ctx = infer("fun hd (x :: _) = x | hd [] = 0");
    assert!(ctx.lookup_type("hd").is_some());
}

// ── Operators ────────────────────────────────────────────────────

#[test]
fn test_int_arith() {
    let ctx = infer("val x = 1 + 2 * 3");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_float_arith() {
    let ctx = infer("val x = 1.0 + 2.0");
    assert_eq!(type_of(&ctx, "x"), "Float");
}

#[test]
fn test_comparison() {
    let ctx = infer("val b = 1 < 2");
    assert_eq!(type_of(&ctx, "b"), "Bool");
}

#[test]
fn test_equality() {
    let ctx = infer("val b = 42 = 42");
    assert_eq!(type_of(&ctx, "b"), "Bool");
}

// ── Type errors ──────────────────────────────────────────────────

#[test]
fn test_type_mismatch() {
    let msg = infer_err("val x = 1 + true");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_occurs_check() {
    let msg = infer_err("val f = fn x => x x");
    assert!(msg.contains("infinite type"), "got: {msg}");
}

#[test]
fn test_unbound_var() {
    let msg = infer_err("val x = y");
    assert!(msg.contains("unbound variable"), "got: {msg}");
}

#[cfg(not(feature = "builtin-json"))]
#[test]
fn test_builtin_left_out_of_build_names_its_feature() {
    let msg = infer_err(r#"val x = json_parse "[]""#);
    assert!(
        msg.contains("builtin `json_parse` is not in this build") && msg.contains("`builtin-json`"),
        "got: {msg}"
    );
}

#[test]
fn test_equality_on_list() {
    let msg = infer_err("val b = [1] = [1]");
    assert!(msg.contains("equality"), "got: {msg}");
}

// ── If/then/else ─────────────────────────────────────────────────

#[test]
fn test_if() {
    let ctx = infer("val x = if true then 1 else 2");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_if_branch_mismatch() {
    let msg = infer_err("val x = if true then 1 else true");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

// ── Mutual recursion ─────────────────────────────────────────────

#[test]
fn test_mutual_recursion() {
    let ctx = infer(
        "fun is_even 0 = true | is_even n = is_odd (n - 1)
             and is_odd 0 = false | is_odd n = is_even (n - 1)",
    );
    assert_eq!(type_of(&ctx, "is_even"), "Int -> Bool");
    assert_eq!(type_of(&ctx, "is_odd"), "Int -> Bool");
}

// ── Type annotations ─────────────────────────────────────────────

#[test]
fn natural_positive_annotations_point_at_the_mismatched_value() {
    for (input, expected) in [
        ("val (x : Natural, y) = (3, 4)", "Natural"),
        ("val (x, (y : Positive, z)) = (1, (3, 4))", "Positive"),
        ("val {a = (x, y : Positive)} = {a = (4, 3)}", "Positive"),
        ("val p : Natural * Int = (3, 4)", "Natural"),
        ("val (x, {b = y : Positive}) = (4, {b = 3})", "Positive"),
        ("val x = (3 : Natural)", "Natural"),
    ] {
        let error = infer_error(input);
        assert!(
            error
                .message
                .ends_with(&format!("type mismatch: expected {expected}, found Int")),
            "{input}: {error:?}"
        );
        assert_eq!(
            &input[error.span.start as usize..error.span.end as usize],
            "3",
            "{input}"
        );
    }
}

#[test]
fn natural_positive_are_distinct_non_operator_primitives() {
    let ctx = infer("fun natural (x : Natural) = x fun positive (x : Positive) = x");
    assert_eq!(type_of(&ctx, "natural"), "Natural -> Natural");
    assert_eq!(type_of(&ctx, "positive"), "Positive -> Positive");
    for (host, source) in [("natural", "Natural"), ("positive", "Positive")] {
        assert_eq!(Type::primitive(host), Some(Type::Con(source.into())));
        assert!(InferCtx::new().add_opaque_type(host).is_err());
        let literal = format!("val x : {source} = 3");
        let TypeError { message, span, .. } = infer_error(&literal);
        assert_eq!(
            message,
            format!("type mismatch: expected {source}, found Int")
        );
        assert_eq!(&literal[span.start as usize..span.end as usize], "3");
        for expr in [
            "x + x",
            "x < x",
            "x = x",
            "~x",
            "case x of 0 => true | _ => false",
        ] {
            infer_error(&format!("fun f (x : {source}) = {expr}"));
        }
        infer_error(&format!("type {source} = Int"));
        infer_error(&format!("datatype {source} = Fake"));
        assert_eq!(
            infer_err(&format!("fun f (x : {source}) = (x : Int)")),
            format!("type mismatch: expected Int, found {source}")
        );
    }
    assert_eq!(
        infer_err("fun f (p : Positive) = let val n : Natural = p in n end"),
        "type mismatch: expected Natural, found Positive"
    );
    infer_error("fun f (p : Positive) = (p : Natural)");
    infer_error("fun f (n : Natural) = (n : Positive)");
}

#[test]
fn test_annotation() {
    let ctx = infer("val x = (42 : Int)");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_annotation_mismatch() {
    let msg = infer_err("val x = (42 : Bool)");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_nonparameterized_primitive_rejects_type_arguments() {
    let msg = infer_err("val x : Int(String) = 42");
    assert_eq!(msg, "type Int expects 0 argument(s), got 1");
}

// ── Val rec ──────────────────────────────────────────────────────

#[test]
fn test_val_rec() {
    let ctx = infer("val rec f = fn n => if n = 0 then 1 else n * f (n - 1)");
    assert_eq!(type_of(&ctx, "f"), "Int -> Int");
}

// ── Complex programs ─────────────────────────────────────────────

#[test]
fn test_map() {
    let ctx = infer("fun map f xs = case xs of [] => [] | x :: xs => f x :: map f xs");
    let scheme = ctx.lookup_type("map").unwrap();
    // map should be polymorphic: ('a -> 'b) -> 'a list -> 'b list
    assert!(scheme.vars.len() >= 2, "map should have ≥2 type vars");
}

#[test]
fn test_complex_program() {
    let ctx = infer(
        "datatype Option(a) = None | Some of a
             fun map_opt f opt = case opt of None => None | Some x => Some (f x)
             val result = map_opt (fn x => x + 1) (Some 42)",
    );
    assert_eq!(type_of(&ctx, "result"), "Option(Int)");
}

// ── Constructor shadowing ────────────────────────────────────────

#[test]
fn test_constructor_pattern_type_mismatch() {
    // `val Red = 42` where Red is a constructor pattern of type color, not int
    let msg = infer_err("datatype Color = Red | Blue val Red = 42");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

// ── Equality on polymorphic vars ─────────────────────────────────

#[test]
fn test_equality_polymorphic_rejected() {
    // Polymorphic equality (unresolved type variables) is unsound:
    // it would allow comparing functions. Conservative fix: reject.
    let msg = infer_err("fun f x y = x = y");
    assert!(msg.contains("equality"), "got: {msg}");
}

#[test]
fn test_equality_on_functions_rejected() {
    let msg = infer_err("val b = (fn x => x) = (fn x => x)");
    assert!(msg.contains("equality"), "got: {msg}");
}

#[test]
fn test_equality_on_option_rejected() {
    let msg = infer_err(
        "datatype Option(a) = None | Some of a
             val b = Some 1 = Some 2",
    );
    assert!(msg.contains("equality"), "got: {msg}");
}

// ── Type alias with parameters ───────────────────────────────────

#[test]
fn test_type_alias_param() {
    let ctx = infer(
        "type Pair(a) = a * a
             val x = (1, 2) : Pair(Int)",
    );
    assert_eq!(type_of(&ctx, "x"), "Int * Int");
}

// ── Unary neg ────────────────────────────────────────────────────

#[test]
fn test_neg_int() {
    let ctx = infer("val x = ~42");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_neg_float() {
    let ctx = infer("val x = ~3.14");
    assert_eq!(type_of(&ctx, "x"), "Float");
}

#[test]
fn test_neg_bool_rejected() {
    let msg = infer_err("val x = ~true");
    assert!(msg.contains("Int or Float"), "got: {msg}");
}

// ── Local exports body bindings ──────────────────────────────────

#[test]
fn test_local_exports_body() {
    let ctx = infer("local val x = 1 in val y = x end val z = y");
    assert_eq!(type_of(&ctx, "z"), "Int");
}

#[test]
fn test_local_hides_private() {
    let msg = infer_err("local val x = 1 in val y = x end val z = x");
    assert!(msg.contains("unbound variable"), "got: {msg}");
}

// ── Unbound type variables rejected ──────────────────────────────

#[test]
fn test_unbound_tyvar_in_datatype() {
    let msg = infer_err("datatype Bad(a) = Bad of b");
    assert!(msg.contains("unbound type variable"), "got: {msg}");
}

#[test]
fn test_unbound_tyvar_in_type_alias() {
    let msg = infer_err("type Bad(a) = b");
    assert!(msg.contains("unbound type variable"), "got: {msg}");
}

// ── Duplicate type/constructor names rejected ────────────────────

#[test]
fn test_duplicate_constructor() {
    let msg = infer_err("datatype A = Red datatype B = Red");
    assert!(msg.contains("duplicate constructor"), "got: {msg}");
}

#[test]
fn test_duplicate_type_name() {
    let msg = infer_err("datatype Color = Red type Color = Int");
    assert!(msg.contains("duplicate type"), "got: {msg}");
}

#[test]
fn test_runtime_process_type_names_are_reserved() {
    for source in [
        "structure BuiltinFiber = struct datatype AwaitResult(a) = Forged of Int end",
        "structure BuiltinFiber = struct type AwaitResult(a) = Int end",
        "structure BuiltinFiber = struct datatype Error = Forged end",
        "structure BuiltinFiber = struct type Error = Int end",
        "signature S = sig type AwaitResult(a) end
             structure BuiltinFiber :> S = struct type AwaitResult(a) = Int end",
        "signature S = sig type AwaitResult(a) end
             structure BuiltinFiber : S = struct type AwaitResult(a) = Int end",
    ] {
        let msg = infer_err(source);
        assert!(
            msg.contains("runtime-owned type 'BuiltinFiber."),
            "{source}: {msg}"
        );
    }
}

#[test]
fn test_constructor_reexports_keep_the_nominal_type_and_patterns() {
    let ctx = infer(
        "structure Original = struct datatype T = Empty | Item of Int end
             structure Public = struct
               type T = Original.T
               val Empty = Original.Empty
               val Item = Original.Item
             end
             val x : Public.T = Public.Item 42
             val n = case x of Public.Empty => 0 | Public.Item n => n",
    );
    assert_eq!(type_of(&ctx, "n"), "Int");
    assert!(ctx.warnings.is_empty(), "{:?}", ctx.warnings);
    assert_eq!(
        ctx.constructor_tag("Public.Item"),
        ctx.constructor_tag("Original.Item")
    );
    let message = infer_err(
        "datatype Original = Item of Int
             datatype Other = Other of String
             structure Public = struct val Copy = Item end
             val x : Other = Public.Copy 42",
    );
    assert!(message.contains("type mismatch"), "{message}");
}

#[test]
fn test_constructor_reexports_do_not_escape_their_scope() {
    for outside in [
        "val x = Hidden 42",
        "val x = case Original 42 of Hidden n => n",
        "val Escaped = Hidden",
    ] {
        let message = infer_err(&format!(
            "datatype Original = Original of Int
                 fun f () = let val Hidden = Original in Hidden 1 end
                 {outside}"
        ));
        assert!(message.contains("Hidden"), "{message}");
    }
}

#[cfg(feature = "builtin-json")]
#[test]
fn test_failed_builtin_inference_restores_json_privacy_and_ownership() {
    let module = hiko_builtin_meta::internal_builtin_module("Json").unwrap();
    let tokens = Lexer::new("val bad = missing", 0).tokenize().unwrap();
    let program = Parser::new(tokens).parse_program().unwrap();
    let mut ctx = InferCtx::new();
    ctx.interner = program.interner;
    assert!(ctx.infer_builtin_module(module, &program.decls).is_err());
    assert!(ctx.lookup_type("json_parse").is_none());
    assert!(ctx.lookup_type("json_to_string").is_none());
    assert_eq!(ctx.names.type_arities.get("BuiltinJson.Json"), Some(&0));
    assert_eq!(
        ctx.names.type_identities["BuiltinJson.Json"],
        "BuiltinJson.json"
    );
}

#[test]
fn test_datatype_cannot_reuse_primitive_name() {
    // `Int` is the internal name of `int`; a datatype with that name
    // would make its constructors usable as integers.
    let msg = infer_err("datatype Int = A val x : Int = A val y = x + 1");
    assert!(msg.contains("reserved for a primitive"), "got: {msg}");
    let msg = infer_err("datatype Bool = X | Y val c = if X then 1 else 2");
    assert!(msg.contains("reserved for a primitive"), "got: {msg}");
    let msg = infer_err("datatype Int = A");
    assert!(msg.contains("reserved for a primitive"), "got: {msg}");
    let msg = infer_err("type String = Int");
    assert!(msg.contains("reserved for a primitive"), "got: {msg}");
    // Inside a structure too, where `$"{x}"` relies on `string`.
    for src in [
        r#"structure S = struct type String = Int val x = 1 val s = $"{x}" end"#,
        "structure S = struct datatype Int = A end",
        "signature T = sig type String end structure S :> T = struct type String = Int end",
    ] {
        let msg = infer_err(src);
        assert!(msg.contains("reserved for a primitive"), "{src}: {msg}");
    }
}

// ── val rec polymorphism ─────────────────────────────────────────

#[test]
fn test_val_rec_polymorphic() {
    let ctx = infer("val rec id = fn x => x val a = id 1 val b = id true");
    assert_eq!(type_of(&ctx, "a"), "Int");
    assert_eq!(type_of(&ctx, "b"), "Bool");
}

// ── Duplicate pattern variables rejected ─────────────────────────

#[test]
fn test_duplicate_pat_var() {
    let msg = infer_err("val (x, x) = (1, 2)");
    assert!(msg.contains("duplicate variable"), "got: {msg}");
}

// ── Builtins are typed ───────────────────────────────────────────

#[test]
fn test_builtin_int_to_string() {
    let ctx = infer("val s = int_to_string 42");
    assert_eq!(type_of(&ctx, "s"), "String");
}

#[test]
fn test_spawn_returns_pid() {
    let ctx = infer("val child = spawn (fn () => 42)");
    assert_eq!(type_of(&ctx, "child"), "Pid(Int)");
}

#[test]
fn test_await_process_returns_the_spawned_type() {
    let ctx = infer("val n = await_process (spawn (fn () => 42))");
    assert_eq!(type_of(&ctx, "n"), "Int");
}

#[test]
fn test_await_process_rejects_another_result_type() {
    let msg = infer_err("val s : String = await_process (spawn (fn () => 42))");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_wait_any_needs_children_of_one_type() {
    let msg = infer_err("val p = wait_any [spawn (fn () => 1), spawn (fn () => \"text\")]");
    assert!(msg.contains("type mismatch"), "got: {msg}");
    assert!(msg.contains("Pid(Int)"), "got: {msg}");
    assert!(msg.contains("Pid(String)"), "got: {msg}");
}

#[test]
fn test_pids_of_one_type_compare() {
    let ctx = infer(
        "val a = spawn (fn () => 1)
             val same = a = a",
    );
    assert_eq!(type_of(&ctx, "same"), "Bool");
}

#[test]
fn test_a_pid_annotation_needs_its_result_type() {
    for source in [
        "fun f (p : Pid) = cancel p",
        "val p : Pid = spawn (fn () => 1)",
        "type P = Pid",
        "type P = List(Pid)",
        "datatype P = P of Pid",
    ] {
        let message = infer_err(source);
        assert!(message.contains("Pid(Int)"), "{message}");
        assert!(message.contains("Pid(a)"), "{message}");
    }
    let ctx = infer("fun f (p : Pid(Int)) = cancel p");
    assert_eq!(type_of(&ctx, "f"), "Pid(Int) -> Unit");
    let ctx = infer("fun f (p : Pid(a)) = await_process p");
    assert!(!ctx.lookup_type("f").unwrap().vars.is_empty());
    let msg = infer_err("type P = Pid(Int, String)");
    assert!(
        msg.contains("type Pid expects 1 argument(s), got 2"),
        "{msg}"
    );
}

#[test]
fn test_await_process_rejects_int() {
    let msg = infer_err("val x = await_process 123");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_panic_instantiates_per_call_site() {
    let ctx = infer(
        "datatype Option(a) = None | Some of a
             val n = case Some 1 of Some x => x | None => panic \"missing int\"
             val b = case Some true of Some x => x | None => panic \"missing bool\"",
    );
    assert_eq!(type_of(&ctx, "n"), "Int");
    assert_eq!(type_of(&ctx, "b"), "Bool");
}

#[test]
fn test_assert_eq_instantiates_per_call_site() {
    let ctx = infer(
        r#"val int_check = assert_eq (1, 1, "int")
               val bool_check = assert_eq (true, true, "bool")"#,
    );
    assert_eq!(type_of(&ctx, "int_check"), "Unit");
    assert_eq!(type_of(&ctx, "bool_check"), "Unit");
}

#[test]
fn test_await_process_instantiates_per_call_site() {
    let ctx = infer(
        "fun wait_int p = await_process p + 1
             fun wait_bool p = if await_process p then 1 else 0",
    );
    assert_eq!(type_of(&ctx, "wait_int"), "Pid(Int) -> Int");
    assert_eq!(type_of(&ctx, "wait_bool"), "Pid(Bool) -> Int");
}

#[test]
fn test_pipeline_desugars_before_inference() {
    let ctx = infer(
        "fun inc x = x + 1
             val y = 1 |> inc",
    );
    assert_eq!(type_of(&ctx, "y"), "Int");
}

// ── Algebraic effects ────────────────────────────────────────────

#[test]
fn test_perform_undeclared_effect_rejected() {
    let msg = infer_err("val x = perform Missing ()");
    assert!(msg.contains("undeclared effect: Missing"), "got: {msg}");
}

#[test]
fn test_perform_payload_type_checked() {
    let msg = infer_err("effect Log of String val x = perform Log 1");
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_perform_result_type_flows_to_context() {
    let ctx = infer(
        "effect Get of Unit
             val x = (perform Get ()) + 1",
    );
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_handler_undeclared_effect_rejected() {
    let msg = infer_err(
        "val x = handle
               1
             with
               return y => y
             | Missing payload k => 0",
    );
    assert!(msg.contains("undeclared effect: Missing"), "got: {msg}");
}

#[test]
fn test_handler_body_return_type_checked() {
    let msg = infer_err(
        "effect Fail of String
             val x = handle
               1
             with
               return y => y
             | Fail message k => true",
    );
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_resume_argument_type_checked() {
    let msg = infer_err(
        "effect Get of Unit
             val x = handle
               (perform Get ()) + 1
             with
               return y => y
             | Get _ k => resume k true",
    );
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_resume_result_matches_handled_body_type() {
    let ctx = infer(
        "effect Get of Unit
             val x = handle
               (perform Get ()) + 1
             with
               return y => y
             | Get _ k => resume k 41",
    );
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_resume_result_allows_generator_wrapper() {
    let ctx = infer(
        "effect Yield of Int
             fun collect f = handle
               f ()
             with
               return _ => []
             | Yield n k => n :: collect (fn _ => resume k ())
             val xs = collect (fn _ => perform Yield 1)",
    );
    assert_eq!(type_of(&ctx, "xs"), "List(Int)");
}

#[test]
fn test_effect_result_type_not_generalized() {
    // The handler resumes Get with an int, so `f ()` must not also be
    // usable as a string.
    let msg = infer_err(
        "effect Get of Unit
             val f = fn () => perform Get ()
             val s : String = f ()
             val r = handle string_length (f ()) with
                 return x => x
               | Get _ k => resume k 42",
    );
    assert!(msg.contains("type mismatch"), "got: {msg}");
}

#[test]
fn test_effect_payload_type_variable_rejected() {
    let msg = infer_err(
        "effect Put of a
             val f = fn x => perform Put x
             val r = handle f \"str\" with
                 return _ => 0
               | Put v k => v + 1",
    );
    assert!(msg.contains("unbound type variable"), "got: {msg}");
}

// ── Exhaustiveness checking ──────────────────────────────────────

#[test]
fn test_non_exhaustive_case_bool() {
    let msg = infer_err("val x = case true of false => 0");
    assert!(msg.contains("non-exhaustive"), "got: {msg}");
}

#[test]
fn test_non_exhaustive_clausal_fun() {
    let msg = infer_err("fun f 0 = 1");
    assert!(msg.contains("non-exhaustive"), "got: {msg}");
}

#[test]
fn test_exhaustive_bool() {
    let ctx = infer("val x = case true of true => 1 | false => 0");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_exhaustive_option() {
    let _ctx = infer(
        "datatype Option(a) = None | Some of a
             fun f opt = case opt of None => 0 | Some x => x",
    );
}

#[test]
fn test_qualified_constructor_expr_and_exhaustive_case() {
    let ctx = infer(
        "structure Option = struct
               datatype Option(a) = None | Some of a
             end
             val result =
               case Option.Some 41 of
                   Option.None => 0
                 | Option.Some x => x",
    );
    assert_eq!(type_of(&ctx, "result"), "Int");
}

#[test]
fn test_qualified_constructor_case_non_exhaustive() {
    let msg = infer_err(
        "structure Option = struct
               datatype Option(a) = None | Some of a
             end
             fun unwrap opt =
               case opt of
                   Option.Some x => x",
    );
    assert!(msg.contains("non-exhaustive"), "got: {msg}");
}

#[test]
fn test_exhaustive_wildcard() {
    let ctx = infer("val x = case 42 of _ => 1");
    assert_eq!(type_of(&ctx, "x"), "Int");
}

#[test]
fn test_exhaustive_list() {
    let _ctx = infer("fun f xs = case xs of [] => 0 | _ :: _ => 1");
}

#[test]
fn test_non_exhaustive_list() {
    let msg = infer_err("fun f (x :: _) = x");
    assert!(msg.contains("non-exhaustive"), "got: {msg}");
}

#[test]
fn test_exhaustive_3way_adt() {
    let _ctx = infer(
            "datatype Expr = Num of Int | Add of Expr * Expr | Mul of Expr * Expr
             fun eval e = case e of Num n => n | Add (a, b) => eval a + eval b | Mul (a, b) => eval a * eval b
             val result = eval (Add (Num 1, Mul (Num 2, Num 3)))",
        );
}

#[test]
fn test_redundant_clause_warning() {
    let tokens = hiko_syntax::lexer::Lexer::new("val x = case true of _ => 1 | false => 2", 0)
        .tokenize()
        .unwrap();
    let program = hiko_syntax::parser::Parser::new(tokens)
        .parse_program()
        .unwrap();
    let program = hiko_syntax::desugar::desugar_program(program);
    let mut ctx = InferCtx::new();
    ctx.interner = program.interner.clone();
    ctx.infer_program(&program).unwrap();
    assert!(!ctx.warnings.is_empty(), "expected redundancy warning");
    assert!(
        ctx.warnings[0].message.contains("redundant"),
        "got: {}",
        ctx.warnings[0].message
    );
}

// ── Nested ADT payload exhaustiveness ────────────────────────────

#[test]
fn test_nested_adt_non_exhaustive() {
    let msg = infer_err(
        "datatype Flag = On | Off
             datatype T = A of Flag | B
             val x = case A Off of A On => 1 | B => 0",
    );
    assert!(msg.contains("non-exhaustive"), "got: {msg}");
}

#[test]
fn test_nested_adt_exhaustive() {
    let _ctx = infer(
        "datatype Flag = On | Off
             datatype T = A of Flag | B
             val x = case A Off of A On => 1 | A Off => 2 | B => 0",
    );
}

#[test]
fn test_constructor_alias_nested_non_exhaustive() {
    // `X1`/`X2` alias `A1`/`A2`, as named imports do. `A3` is missing, so
    // the match must be rejected whichever datatype shares their tags.
    // Repeat with fresh contexts so HashMap iteration order varies.
    let src = "datatype A = A1 | A2 | A3
                   datatype B = B1 | B2
                   datatype Box(x) = Box of x
                   val f = fn v => case v of Box X1 => 1 | Box X2 => 2";
    for _ in 0..32 {
        let tokens = Lexer::new(src, 0).tokenize().expect("lex error");
        let program = Parser::new(tokens).parse_program().expect("parse error");
        let program = hiko_syntax::desugar::desugar_program(program);
        let mut ctx = InferCtx::new();
        ctx.interner = program.interner.clone();
        let (types, rest) = program.decls.split_at(3);
        for decl in types {
            ctx.infer_decl(decl).expect("type error");
        }
        ctx.bind_constructor_alias("X1", "A1").unwrap();
        ctx.bind_constructor_alias("X2", "A2").unwrap();
        let msg = ctx.infer_decl(&rest[0]).unwrap_err().message;
        assert!(msg.contains("non-exhaustive"), "got: {msg}");
    }
}

// ── fn pattern exhaustiveness ────────────────────────────────────

#[test]
fn test_fn_non_exhaustive() {
    let msg = infer_err("val f = fn true => 1");
    assert!(msg.contains("non-exhaustive"), "got: {msg}");
}

#[test]
fn test_fn_exhaustive() {
    let _ctx = infer("val f = fn _ => 1");
}

// ── Distinct literal redundancy ──────────────────────────────────

#[test]
fn test_distinct_literals_not_redundant() {
    let tokens = hiko_syntax::lexer::Lexer::new("val x = case 2 of 1 => 1 | 2 => 2 | _ => 3", 0)
        .tokenize()
        .unwrap();
    let program = hiko_syntax::parser::Parser::new(tokens)
        .parse_program()
        .unwrap();
    let program = hiko_syntax::desugar::desugar_program(program);
    let mut ctx = InferCtx::new();
    ctx.interner = program.interner.clone();
    ctx.infer_program(&program).unwrap();
    assert!(
        ctx.warnings.is_empty(),
        "distinct literals should not be redundant, got: {:?}",
        ctx.warnings
    );
}

// ── Overloaded operators decided later in the declaration ────────

#[test]
fn arithmetic_waits_for_a_later_float() {
    let ctx = infer("fun f (a, b) = let val d = a - b in d * sqrt d end");
    assert_eq!(type_of(&ctx, "f"), "Float * Float -> Float");
}

#[test]
fn comparison_waits_for_a_later_float() {
    let ctx = infer("fun f (a, b) = if a < b then a else b + 1.0");
    assert_eq!(type_of(&ctx, "f"), "Float * Float -> Float");
}

#[test]
fn negation_waits_for_a_later_float() {
    let ctx = infer("fun f x = let val y = ~x in y * 2.0 end");
    assert_eq!(type_of(&ctx, "f"), "Float -> Float");
}

#[test]
fn equality_waits_for_a_later_type() {
    let ctx = infer("fun f (i, j) = if i = j then 0 else j + 1");
    assert_eq!(type_of(&ctx, "f"), "Int * Int -> Int");
    let ctx = infer("fun f (x, y) = x = y andalso x ^ y = \"ab\"");
    assert_eq!(type_of(&ctx, "f"), "String * String -> Bool");
}

#[test]
fn an_inner_function_is_decided_by_a_later_use() {
    let ctx = infer("fun g y = let fun f x = x + x in f 1.5 end");
    assert!(type_of(&ctx, "g").ends_with(" -> Float"));
    let ctx = infer("fun f x = let fun g y = y + x in g 1.5 end");
    assert_eq!(type_of(&ctx, "f"), "Float -> Float");
}

#[test]
fn an_undecided_operator_is_not_generalized() {
    let msg = infer_err("fun g y = let fun f x = x + x in (f 1, f 1.5) end");
    assert!(msg.contains("mismatch"), "{msg}");
}

#[test]
fn an_operator_left_undecided_is_an_error() {
    let msg = infer_err("fun double x = x + x");
    assert!(
        msg.contains("cannot tell whether this arithmetic operator is on Int, Float or Word"),
        "{msg}"
    );
    let msg = infer_err("fun less (a, b) = a < b");
    assert!(msg.contains("this comparison operator"), "{msg}");
    let msg = infer_err("fun neg x = ~x");
    assert!(
        msg.contains("whether this ~ operator is on Int or Float"),
        "{msg}"
    );
    let msg = infer_err("fun eq (x, y) = x = y");
    assert!(
        msg.contains("cannot tell what type = or <> compares"),
        "{msg}"
    );
}

#[test]
fn a_later_declaration_does_not_decide() {
    let msg = infer_err("fun add (a, b) = a + b val n = add (1, 2)");
    assert!(msg.contains("cannot tell whether"), "{msg}");
    let ctx = infer("fun add (a : Int, b) = a + b val n = add (1, 2)");
    assert_eq!(type_of(&ctx, "add"), "Int * Int -> Int");
}

#[test]
fn a_monomorphic_value_is_decided_within_its_declaration() {
    let ctx = infer("val n = let val f = (fn x => x) (fn y => y + y) in f 2 end");
    assert_eq!(type_of(&ctx, "n"), "Int");
    let msg = infer_err("val f = (fn x => x) (fn y => y + y)");
    assert!(msg.contains("cannot tell whether"), "{msg}");
}

#[test]
fn a_concrete_wrong_type_still_fails_at_once() {
    let msg = infer_err("val x = \"a\" + \"b\"");
    assert!(
        msg.contains("arithmetic operators require Int, Float or Word, found String"),
        "{msg}"
    );
    let msg = infer_err("val x = ~ 0w1");
    assert!(msg.contains("cannot negate word value"), "{msg}");
    let msg = infer_err("fun f x = let val y = ~x in y ^ \"a\" end");
    assert!(
        msg.contains("~ requires Int or Float, found String"),
        "{msg}"
    );
    let msg = infer_err("val b = (fn (x : Int) => x) = (fn x => x)");
    assert!(msg.contains("= and <> require equality types"), "{msg}");
}

#[test]
fn budget_counter_refuses_overflow_and_keeps_first_context() {
    let mut ctx = InferCtx::new();
    ctx.work.set(u64::MAX - 1);
    ctx.set_max_type_work(u64::MAX);
    let first = WorkContext {
        construct: WorkConstruct::Alias,
        span: Span::new(17, 4, 9),
    };
    ctx.charge_at(first, 1).unwrap();
    assert_eq!(ctx.type_work(), u64::MAX);
    let error = ctx.charge_at(first, 1).unwrap_err();
    assert_eq!(error.span, first.span);
    assert!(error.message.contains("type alias expansion"));
    let outer = WorkContext {
        construct: WorkConstruct::Pattern,
        span: Span::new(17, 0, 100),
    };
    assert_eq!(ctx.charge_at(outer, 0).unwrap_err().span, first.span);
    assert_eq!(ctx.type_work(), u64::MAX);
    assert!(ctx.work_exhausted());
}

#[test]
fn alias_definition_is_not_cloned_after_refusal() {
    let mut ctx = InferCtx::new();
    ctx.names.type_aliases.insert(
        "large".into(),
        (vec![], None, Type::Tuple(vec![Type::int(); 100])),
    );
    ctx.work.set(0);
    ctx.set_max_type_work(0);
    let span = Span::new(3, 10, 15);
    assert!(ctx.alias_definition("large", span).is_none());
    assert!(ctx.work_exhausted());
    assert_eq!(ctx.budget_error(Span::dummy()).span, span);
}

#[test]
fn unused_alias_arguments_and_mapped_subtrees_are_still_paid() {
    let span = Span::new(3, 10, 15);
    let big = Type::Tuple(vec![Type::int(); 100]);
    let mut ctx = InferCtx::new();
    ctx.work.set(0);
    ctx.set_max_type_work(10);
    // Even an unused parameter would otherwise hide a deep arg clone.
    ctx.instantiate_alias(
        &Type::unit(),
        &[0],
        None,
        std::slice::from_ref(&big),
        &mut Annotation::default(),
        span,
    );
    assert!(ctx.work_exhausted());
    assert_eq!(ctx.budget_error(Span::dummy()).span, span);
    let mut ctx = InferCtx::new();
    ctx.work.set(0);
    ctx.set_max_type_work(1);
    ctx.work_context.set(Some(WorkContext {
        construct: WorkConstruct::Alias,
        span,
    }));
    let mapping = HashMap::from([(0, big)]);
    let error = ctx
        .substitute_vars_checked(&Type::Var(0), &mapping)
        .unwrap_err();
    assert_eq!(error.span, span);
    assert!(error.message.contains("type alias expansion"));
}

#[test]
fn copied_type_nodes_and_buffers_are_prepaid_exactly() {
    let context = WorkContext {
        construct: WorkConstruct::Alias,
        span: Span::new(1, 3, 8),
    };
    for limit in [0, 4, 5] {
        let mut ctx = InferCtx::new();
        ctx.work.set(0);
        ctx.set_max_type_work(limit);
        let result = ctx.copy_type(&Type::bool(), context);
        assert!(ctx.type_work() <= limit);
        if limit == 5 {
            assert_eq!(result.unwrap(), Type::bool());
        } else {
            assert_eq!(result.unwrap_err().span, context.span);
        }
    }
}

#[test]
fn a_deferred_operator_records_its_resolved_type() {
    let ctx = infer("fun f (a, b) = let val d = a - b in d * sqrt d end");
    assert!(ctx.codegen.expr_types.values().all(|t| *t == Type::float()));
    assert_eq!(ctx.codegen.expr_types.len(), 2);
}
