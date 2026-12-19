use super::*;

const OCTET: &str = "type Octet = Int range 0 .. 255";

#[test]
fn signed_literals_and_constructor_errors_point_to_the_leaf() {
    let prelude = format!("{OCTET} datatype Ip = Ipv4 of Octet * Octet * Octet * Octet");
    let ctx = infer(&format!(
        "{prelude}
        val lo : Octet = 0 val hi = (255 : Octet)
        val ip = Ipv4 (192,0,2,255)
        type Offset = Int range ~10 .. ~2 val offset : Offset = (~10)
        type Exactly = Int range 3 .. 3 val three : Exactly = 3"
    ));
    assert_eq!(type_of(&ctx, "lo"), "Octet");
    assert_eq!(type_of(&ctx, "hi"), "Octet");
    for (rhs, leaf) in [
        ("val b : Octet = ~1", "~1"),
        ("val b = (256 : Octet)", "256"),
        ("val ip = Ipv4 (192,0,2,256)", "256"),
        ("val r : {a : Int, z : Octet} = {z = 256, a = 0}", "256"),
    ] {
        let source = format!("{prelude} {rhs}");
        let err = infer_error(&source);
        assert_eq!(
            &source[err.span.start as usize..err.span.end as usize],
            leaf
        );
        assert!(err.message.contains("Octet (0 .. 255)"), "{}", err.message);
    }
}

#[test]
fn widening_is_directional_and_only_at_known_scalar_sites() {
    let ctx = infer(&format!(
        "{OCTET}
        val p : Positive = 3 val n : Natural = p val i : Int = n
        val b : Octet = 255 val nb : Natural = b
        fun consume (x : Natural) = x
        val from_call = consume p val literal = consume 0
        val pair : Natural * Int = (p, b)
        val fields : {{a : Octet, z : Int}} = {{z = p, a = 255}}
        fun id x = x val still_positive = id p val plain = id 3"
    ));
    for (name, ty) in [
        ("p", "Positive"),
        ("n", "Natural"),
        ("i", "Int"),
        ("nb", "Natural"),
        ("from_call", "Natural"),
        ("literal", "Natural"),
        ("still_positive", "Positive"),
        ("plain", "Int"),
    ] {
        assert_eq!(type_of(&ctx, name), ty);
    }
    for source in [
        "val x : Positive = 0",
        "val x : Positive = b",
        "val i = 3 val x : Octet = i",
        "val x : Octet = 2 + 1",
        "type Other = Int range 2 .. 256 val x : Other = b",
        "val x : List(Natural) = [p]",
        "val pair = (p, p) val x : Int * Int = pair",
        "val r = {x = p} val x : {x : Natural} = r",
        "fun g (i : Int) = i val x : Positive -> Int = g",
        "fun g i = p val x : Int -> Natural = g",
        "val x = if true then p else b",
        "fun f (x : Positive) = x val i = 3 val x = f i",
        "fun id x = x val x : Octet = id 3",
        "signature S = sig val x : Int end structure M : S = struct val x = p end",
    ] {
        let msg = infer_err(&format!(
            "{OCTET} val p : Positive = 1 val b : Octet = 1 {source}"
        ));
        assert!(
            msg.contains("does not fit") || msg.contains("mismatch") || msg.contains("signature"),
            "{source}: {msg}"
        );
    }
}

#[test]
fn structural_equality_survives_exact_unification() {
    infer(&format!(
        "{OCTET} type Byte = Int range 0 .. 255
        type Whole = Int range Int.min .. Int.max type Count = Int range 0 .. Int.max
        val b : Byte = 1 val same : List(Octet) = [b]
        val all : List(Whole) = [1] val n : Count = 2 val ns : List(Natural) = [n]"
    ));
    let msg = infer_err(
        "type Whole = Int range Int.min .. Int.max
         val x = case 1 of b in Whole => b | bad => bad",
    );
    assert!(
        msg.contains("expected a constrained integer range"),
        "{msg}"
    );
    let msg = infer_err(&format!("{OCTET} type Byte = Octet val b : Byte = ~1"));
    assert_eq!(msg, "~1 does not fit Byte (0 .. 255)");
    for name in ["Natural", "Positive"] {
        assert!(infer_err(&format!("type {name} = Int")).contains("reserved"));
    }
    let mut ctx = InferCtx::new();
    assert!(ctx.add_opaque_type("natural").is_err());
}

#[test]
fn checked_case_narrows_one_binder_and_preserves_input() {
    let ctx = infer(&format!(
        "{OCTET}
        datatype Outcome(a,b) = Ok of a | Err of b
        fun octet n = case n of b in Octet => Ok b | bad => Err bad
        val result : Outcome(Octet,Int) = octet 256
        val p : Positive = 1
        val other : Outcome(Octet,Positive) = case p of p in Octet => Ok p | bad => Err bad"
    ));
    assert!(ctx.warnings.is_empty());
    assert_eq!(ctx.codegen.range_checks.len(), 2);
    assert!(ctx.codegen.range_checks.values().all(|b| *b == (0, 255)));
    for source in [
        "val x = case true of b in Octet => 1 | _ => 0",
        "val x = case 1 of b in Int => 1 | _ => 0",
        "val x = case 1 of b in Bool => 1 | _ => 0",
        "val x = case 1 of b in Octet => b | bad => bad",
        "val x = case 1 of b in Octet => b | _ => b",
        "fun f (i : Int) = case i of b in Octet => (i : Octet) | _ => (0 : Octet)",
    ] {
        infer_err(&format!("{OCTET} {source}"));
    }
}

#[test]
fn operators_use_int_without_narrowing_the_result() {
    let ctx = infer(&format!(
        "{OCTET} val p : Positive = 3 val n : Natural = p val b : Octet = 255
        val eq = p = n val lt = n < b val sum = p + n val diff = n - 7
        val next = b + 1 val neg = ~p val quotient = b / p val r = b mod n"
    ));
    for name in ["sum", "diff", "next", "neg", "quotient", "r"] {
        assert_eq!(type_of(&ctx, name), "Int");
    }
    assert_eq!(type_of(&ctx, "lt"), "Bool");
    assert_eq!(type_of(&ctx, "eq"), "Bool");
    assert_eq!(ctx.codegen.expr_types.len(), 7);
    assert!(ctx.codegen.expr_types.values().all(|t| *t == Type::int()));
    for source in [
        "val x : Natural = p + p",
        "val x = p + 1.0",
        "val x = 0w1 < p",
        "val x : Positive = ~p",
    ] {
        infer_err(&format!("val p : Positive = 1 {source}"));
    }
}

#[test]
fn later_context_can_decide_operand_but_not_narrow_arithmetic() {
    let ctx = infer(
        "fun f x = let val y = x + x val z : Positive = x in y end
        val p : Positive = 3 val i = f p
        fun g x = ((x + x) * x : Float) val a = g 1.0",
    );
    assert_eq!(type_of(&ctx, "i"), "Int");
    assert_eq!(type_of(&ctx, "a"), "Float");
    assert!(infer_err("fun f x = (x + x : Natural)").contains("arithmetic"));
    assert!(infer_err("fun f x = x + x").contains("cannot tell"));
}

#[test]
fn later_non_range_conflicts_still_point_at_the_conflicting_annotation() {
    for (first, last) in [("x", "y"), ("y", "x")] {
        let source = format!(
            "fun f x = let val y = x + x val a : Float = {first} val b : Int = {last} in b end"
        );
        let err = infer_error(&source);
        assert_eq!(err.message, "type mismatch: expected Float, found Int");
        assert_eq!(
            &source[err.span.start as usize..err.span.end as usize],
            format!("val b : Int = {last}")
        );
    }
}

#[test]
fn imports_preserve_bounds_without_exposing_sealed_representations() {
    let module = program(&format!(
        "structure Net = struct {OCTET} val first : Octet = 1 end"
    ));
    let mut producer = InferCtx::new();
    producer.interner = module.interner.clone();
    producer.infer_program(&module).unwrap();
    let interface = producer.export_source_interface(1, &module.decls).unwrap();
    let caller = program(
        "type Byte = Int range 0 .. 255 val b : Byte = Net.first
        val x : Octet = 255 val n : Natural = b
        val ok = case 256 of child in Net.Octet => true | _ => false",
    );
    let mut consumer = InferCtx::new();
    consumer.interner = caller.interner.clone();
    consumer
        .install_source_interface(&interface, Span::dummy())
        .unwrap();
    consumer
        .bind_source_type(&interface, "Net", "Octet", Span::dummy())
        .unwrap();
    consumer.infer_program(&caller).unwrap();
    assert_eq!(
        consumer.codegen.range_checks.values().next(),
        Some(&(0, 255))
    );
    infer_err(
        "signature S = sig type T val x : T end structure M :> S = struct
        type T = Int range 1 .. 4 val x : T = 1 end val i : Int = M.x",
    );
}

#[test]
fn deferred_chains_respect_every_work_cutoff() {
    let source = program("fun f x = let val y = x + x val z = ~y val p : Positive = x in z end");
    let check = |limit| {
        let mut ctx = InferCtx::new();
        ctx.interner = source.interner.clone();
        ctx.set_max_type_work(limit);
        let result = ctx.infer_program(&source);
        (ctx.type_work(), result)
    };
    let (used, result) = check(u64::MAX);
    result.unwrap();
    for limit in 0..used {
        let (spent, result) = check(limit);
        assert!(spent <= limit);
        assert!(result.unwrap_err().message.contains("max_type_work"));
    }
}

#[test]
fn nested_range_fitting_obeys_type_work_limit() {
    let mut ty = "Positive".to_owned();
    let mut rhs = "1".to_owned();
    for _ in 0..24 {
        ty = format!("{{field : {ty}}}");
        rhs = format!("{{field = {rhs}}}");
    }
    let source = program(&format!("val x : {ty} = {rhs}"));
    let mut ctx = InferCtx::new();
    ctx.interner = source.interner.clone();
    ctx.infer_program(&source).unwrap();
    let mut limited = InferCtx::new();
    limited.interner = source.interner.clone();
    limited.set_max_type_work(ctx.type_work() - 1);
    assert!(
        limited
            .infer_program(&source)
            .unwrap_err()
            .message
            .contains("max_type_work")
    );
}
