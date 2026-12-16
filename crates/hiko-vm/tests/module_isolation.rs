//! Executable owner/source identity checks on both stack and register builds.
use hiko_compile::{
    chunk::CompiledProgram,
    compiler::{Compiler, EmbeddedModule, EmbeddedSources, ModuleLoaderOptions},
};
use hiko_syntax::{lexer::Lexer, parser::Parser};
use hiko_vm::{value::Value, vm::VM};

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn compile(
    source: &str,
    modules: &[(&'static str, &'static str)],
) -> Result<CompiledProgram, String> {
    let modules = modules
        .iter()
        .map(|&(name, source)| EmbeddedModule {
            import_name: name,
            version: "0.1.0",
            base_url: leak(format!(
                "https://example.com/{}-v0.1.0",
                name.split('.').next().unwrap()
            )),
            dependencies: if name.starts_with("Acme.")
                && modules.iter().any(|(m, _)| *m == "Std.Stdio")
            {
                &["Std"]
            } else {
                &[]
            },
            blake3: leak(hiko_common::blake3_hex(source.as_bytes())),
            source,
        })
        .collect::<Vec<_>>();
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    Compiler::compile_embedded(
        program,
        ModuleLoaderOptions {
            embedded: Some(Box::leak(Box::new(EmbeddedSources {
                modules: Box::leak(modules.into_boxed_slice()),
            }))),
            ..Default::default()
        },
    )
    .map(|(program, _)| program)
    .map_err(|error| format!("{error:?}"))
}

fn run(source: &str, modules: &[(&'static str, &'static str)]) -> VM {
    let mut vm = VM::new(compile(source, modules).unwrap());
    vm.set_fuel(1_000_000_000);
    vm.enable_output_capture();
    vm.run().expect("isolated modules execute");
    vm
}

#[test]
fn renamed_structure_exposures_preserve_values_constructors_and_cached_identity() {
    let modules = [
        (
            "Acme.C",
            "structure Real = struct datatype T = Wrap of Int val value = 40 fun get (Wrap n) = n fun pair (a : Int, b : Int) = a + b end",
        ),
        (
            "Acme.Left",
            "import Proj.C (Wrap, value)\nstructure Left = struct val value = Wrap (value + 2) end",
        ),
        (
            "Acme.Right",
            "import Proj.C (Wrap, get, pair)\nstructure Right = struct fun read (Wrap n) = get (Wrap n) fun sum (a : Int, b : Int) = pair (a, b) end",
        ),
    ];
    let vm = run(
        "import Acme.C (Wrap, value, get)\nval result = get (Wrap (value + 2))",
        &modules,
    );
    assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
    for imports in [
        "import Acme.Left\nimport Acme.Right",
        "import Acme.Right\nimport Acme.Left",
    ] {
        let vm = run(
            &format!("{imports}\nval result = Right.read Left.value\nval sum = Right.sum (40, 2)"),
            &modules,
        );
        assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
        assert!(matches!(vm.get_global("sum"), Some(Value::Int(42))));
    }
}

#[test]
fn template_holes_resolve_imported_names_and_members() {
    let modules = [(
        "Acme.Names",
        r#"structure Names = struct val host = "example.com" fun url path = $"https://{host}/{path}" end"#,
    )];
    let vm = run(
        r#"import Acme.Names (host, url)
val same = $"https://{host}/a" = url "a""#,
        &modules,
    );
    assert!(matches!(vm.get_global("same"), Some(Value::Bool(true))));
}

#[test]
fn private_effect_names_are_not_exported_to_embedders() {
    let modules = [
        (
            "Acme.Left",
            "local effect Ask of Unit in fun left () = handle perform Ask () with return x => x | Ask _ k => resume k 42 end",
        ),
        (
            "Other.Right",
            "local effect Ask of Unit in fun right () = handle perform Ask () with return x => x | Ask _ k => resume k 99 end",
        ),
    ];
    for imports in [
        "import Acme.Left\nimport Other.Right",
        "import Other.Right\nimport Acme.Left",
    ] {
        let vm = run(
            &format!("{imports}\nval left = left ()\nval right = right ()"),
            &modules,
        );
        assert!(matches!(vm.get_global("left"), Some(Value::Int(42))));
        assert!(matches!(vm.get_global("right"), Some(Value::Int(99))));
        assert_eq!(vm.effect_tag_by_name("Ask"), None);
        assert_eq!(
            vm.effect_metadata().len(),
            2,
            "translation still needs both private tags"
        );
        let vm = run(
            &format!(
                "{imports}\neffect Ask of Unit\nval result = handle perform Ask () with return x => x | Ask _ k => resume k 7"
            ),
            &modules,
        );
        assert!(matches!(vm.get_global("result"), Some(Value::Int(7))));
        assert_eq!(vm.effect_tag_by_name("Ask"), Some(2));
        assert_eq!(
            vm.effect_metadata()
                .iter()
                .filter(|meta| meta.name == "Ask")
                .count(),
            1
        );
    }
    let vm = run(
        "effect Ask of Unit\nlocal effect Ask of String in val ignored = () end\nlocal effect Hidden of Unit in val value = 42 end",
        &[],
    );
    assert_eq!(vm.effect_tag_by_name("Ask"), Some(0));
    assert_eq!(vm.effect_tag_by_name("Hidden"), None);
}

#[test]
fn an_explicit_declared_dependency_executes_42() {
    let modules = [
        (
            "Other.Hidden",
            "structure Hidden = struct val value = 42 end",
            &[][..],
        ),
        (
            "Acme.Entry",
            "import Other.Hidden\nstructure Entry = struct val value = Hidden.value end",
            &["Other"][..],
        ),
    ]
    .map(|(name, source, dependencies)| EmbeddedModule {
        import_name: name,
        version: "0.1.0",
        base_url: leak(format!(
            "https://example.com/{}-v0.1.0",
            name.split('.').next().unwrap()
        )),
        dependencies,
        blake3: leak(hiko_common::blake3_hex(source.as_bytes())),
        source,
    });
    let source = "import Acme.Entry\nval result = Entry.value";
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let (program, _) = Compiler::compile_embedded(
        program,
        ModuleLoaderOptions {
            embedded: Some(Box::leak(Box::new(EmbeddedSources {
                modules: Box::leak(Box::new(modules)),
            }))),
            ..Default::default()
        },
    )
    .unwrap();
    let mut vm = VM::new(program);
    vm.set_fuel(1_000_000_000);
    vm.run().unwrap();
    assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
}

#[test]
fn private_colliding_constructors_and_flat_functions_keep_their_owners() {
    let modules = [
        (
            "Acme.Box",
            "structure Box = struct datatype T = Empty | Box of Int val offset = 40 fun get (Box n) = n | get Empty = 0 fun pair (a : Int, b : Int) = a + b + offset end",
        ),
        (
            "Other.Box",
            "structure Box = struct datatype T = Box of Int | Empty val offset = 9 fun get (Box n) = n | get Empty = 0 fun pair (a : Int, b : Int) = a * b + offset end",
        ),
        (
            "Acme.Left",
            "import Proj.Box\nstructure Left = struct fun value () = Box.get (Box.Box (Box.pair (1, 1))) end",
        ),
        (
            "Other.Right",
            "import Proj.Box\nstructure Right = struct fun value () = Box.get (Box.Box (Box.pair (9, 10))) end",
        ),
    ];
    for imports in [
        "import Acme.Left\nimport Other.Right",
        "import Other.Right\nimport Acme.Left",
    ] {
        let vm = run(
            &format!("{imports}\nval left = Left.value ()\nval right = Right.value ()"),
            &modules,
        );
        assert!(matches!(vm.get_global("left"), Some(Value::Int(42))));
        assert!(matches!(vm.get_global("right"), Some(Value::Int(99))));
    }
}

#[test]
fn a_diamond_shares_nominals_but_a_private_shadow_cannot_recycle_dependency_storage() {
    let modules = [
        (
            "Acme.Shared",
            "structure Shared = struct datatype T = Box of Int val value = Box 42 fun get (Box n) = n end",
        ),
        (
            "Acme.Left",
            "import Proj.Shared\nstructure Left = struct val value = Shared.value end\nstructure Shared = struct fun get (n : Int) = n + 99 end",
        ),
        (
            "Acme.Right",
            "import Proj.Shared\nimport Acme.Shared\nstructure Right = struct fun get (x : Shared.T) = Shared.get x end",
        ),
    ];
    let vm = run(
        "import Acme.Left\nimport Acme.Right\nimport Acme.Left\nval result = Right.get Left.value\nval shadow = Shared.get 0",
        &modules,
    );
    assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
    assert!(matches!(vm.get_global("shadow"), Some(Value::Int(99))));
}

#[test]
fn unrelated_nominals_reject_mixing_even_with_identical_public_spelling() {
    let modules = [
        (
            "Acme.Box",
            "structure Box = struct datatype T = Box of Int fun get (Box n) = n end",
        ),
        (
            "Other.Box",
            "structure Box = struct datatype T = Box of Int fun get (Box n) = n end",
        ),
        (
            "Acme.Left",
            "import Proj.Box\nstructure Left = struct val value = Box.Box 42 end",
        ),
        (
            "Other.Right",
            "import Proj.Box\nstructure Right = struct fun get (x : Box.T) = Box.get x end",
        ),
    ];
    let error = compile(
        "import Acme.Left\nimport Other.Right\nval forged = Right.get Left.value",
        &modules,
    )
    .unwrap_err();
    assert!(error.contains("type mismatch"), "{error}");
    assert!(
        error.contains("Acme.Box") && error.contains("Other.Box"),
        "ambiguous nominal origins: {error}"
    );
    assert!(!error.contains("expected Box.t, found Box.t"), "{error}");
    assert!(
        !error.contains("$source"),
        "hidden identities leaked into the diagnostic: {error}"
    );
}

#[test]
fn equal_expression_spans_execute_int_float_and_word_operations_correctly() {
    let modules = [
        (
            "Acme.I",
            "structure I = struct fun twice (x : Int  ) = x + x end",
        ),
        (
            "Acme.F",
            "structure F = struct fun twice (x : Float) = x + x end",
        ),
        (
            "Acme.W",
            "structure W = struct fun twice (x : Word ) = x + x end",
        ),
    ];
    let offset = modules[0].1.find("x + x");
    assert!(
        modules
            .iter()
            .all(|(_, source)| source.find("x + x") == offset)
    );
    for imports in [
        "import Acme.I\nimport Acme.F\nimport Acme.W",
        "import Acme.W\nimport Acme.I\nimport Acme.F",
        "import Acme.F\nimport Acme.W\nimport Acme.I",
    ] {
        let vm = run(
            &format!("{imports}\nval i = I.twice 21\nval f = F.twice 21.5\nval w = W.twice 0w21"),
            &modules,
        );
        assert!(matches!(vm.get_global("i"), Some(Value::Int(42))));
        assert!(matches!(vm.get_global("f"), Some(Value::Float(n)) if *n == 43.0));
        assert!(matches!(vm.get_global("w"), Some(Value::Word(42))));
    }
}

#[test]
fn colliding_private_effects_keep_distinct_tags_and_complete_metadata() {
    let modules = [
        (
            "Acme.Left",
            "local effect Ask of Unit fun ask () = perform Ask () in fun left () = handle ask () with return x => x | Ask _ k => resume k 42 end",
        ),
        (
            "Other.Right",
            "local effect Ask of Unit fun ask () = perform Ask () in fun right () = handle ask () with return x => x | Ask _ k => resume k 99 end",
        ),
    ];
    let vm = run(
        "import Acme.Left\nimport Other.Right\nval left = left ()\nval right = right ()",
        &modules,
    );
    assert!(matches!(vm.get_global("left"), Some(Value::Int(42))));
    assert!(matches!(vm.get_global("right"), Some(Value::Int(99))));
    let tags = vm
        .effect_metadata()
        .iter()
        .map(|meta| meta.tag)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(tags.len(), 2);
    assert!(
        compile("import Acme.Left\nval stolen = perform Ask ()", &modules)
            .unwrap_err()
            .contains("undeclared effect: Ask")
    );
}

#[test]
fn a_later_private_effect_cannot_replace_a_public_effects_export_identity() {
    let modules = [(
        "Acme.Ask",
        "effect Ask of Unit fun ask () = perform Ask () local effect Ask of String in val ignored = () end",
    )];
    let vm = run(
        "import Acme.Ask\nval result = handle ask () with return x => x | Ask _ k => resume k 42",
        &modules,
    );
    assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
}

#[test]
#[cfg(feature = "builtin-stdio")]
fn diamond_initialization_runs_once_in_source_order_and_aliases_share_identity() {
    let modules = [
        (
            "Std.Stdio",
            include_str!("../../../libraries/Std-v0.1.0/modules/Stdio.hml"),
        ),
        (
            "Std.Option",
            include_str!("../../../libraries/Std-v0.1.0/modules/Option.hml"),
        ),
        (
            "Std.Result",
            include_str!("../../../libraries/Std-v0.1.0/modules/Result.hml"),
        ),
        (
            "Acme.C",
            "import Std.Stdio\nstructure C = struct datatype T = Box of Int val value = Box 42 fun get (Box n) = n end\nval _ = Stdio.println \"C\"",
        ),
        (
            "Acme.A",
            "import Proj.C\nimport Acme.C\nimport Std.Stdio\nstructure A = struct val value = C.value end\nval _ = Stdio.println \"A\"",
        ),
        (
            "Acme.B",
            "import Proj.C\nimport Std.Stdio\nstructure B = struct fun get (x : C.T) = C.get x end\nval _ = Stdio.println \"B\"",
        ),
    ];
    let vm = run(
        "import Acme.A\nimport Acme.B\nimport Acme.A\nval result = B.get A.value",
        &modules,
    );
    assert_eq!(vm.get_output(), &["C\n", "A\n", "B\n"]);
    assert!(matches!(vm.get_global("result"), Some(Value::Int(42))));
}
