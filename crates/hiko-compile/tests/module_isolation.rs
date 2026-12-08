//! Owner-scoped module interfaces, not ambient caller bindings (#258 rev2).
#![cfg(feature = "loader-embedded")]

use hiko_compile::op::Op;
use hiko_compile::{
    chunk::CompiledProgram,
    compiler::{
        Compiler, EmbeddedModule, EmbeddedSources, ExtensionProvenance, ExtensionRequires,
        ExtensionSurface, ModuleLoaderOptions,
    },
};
use hiko_syntax::{lexer::Lexer, parser::Parser};

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn compile(
    source: &str,
    modules: &[(&'static str, &'static str, &'static [&'static str])],
) -> Result<CompiledProgram, String> {
    compile_with_surface(source, modules, ExtensionSurface::default())
}

fn compile_with_surface(
    source: &str,
    modules: &[(&'static str, &'static str, &'static [&'static str])],
    extensions: ExtensionSurface,
) -> Result<CompiledProgram, String> {
    let modules = modules
        .iter()
        .map(|&(name, source, dependencies)| EmbeddedModule {
            import_name: name,
            version: "0.1.0",
            base_url: leak(format!(
                "https://example.com/{}-v0.1.0",
                name.split('.').next().unwrap()
            )),
            dependencies,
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
            extensions,
            embedded: Some(Box::leak(Box::new(EmbeddedSources {
                modules: Box::leak(modules.into_boxed_slice()),
            }))),
            ..Default::default()
        },
    )
    .map(|(program, _)| program)
    .map_err(|error| format!("{error:?}"))
}

#[test]
fn imported_records_share_labels_but_not_projection_sites() {
    let modules = [
        (
            "Acme.Narrow",
            "structure Narrow = struct val r = {z = 17} val value = r.z end",
            &[][..],
        ),
        (
            "Acme.Wide",
            "structure Wide = struct val r = {z = 23, a = 1} val value = r.z end",
            &[][..],
        ),
    ];
    let program = compile(
        "import Acme.Narrow\nimport Acme.Wide\nval a = Wide.r.a\nval r = Wide.r\nval z = r.z\nval x = Narrow.value + Wide.value",
        &modules,
    ).unwrap();
    // In the imported sources, r.z selects slot 0 in Narrow, and slot 1
    // in Wide even though Wide lists and interns z before a.
    for ((_, source, _), op) in modules.iter().zip([Op::GetField0, Op::GetField1]) {
        let start = source.find("r.z").unwrap() as u32;
        assert!(
            program
                .main
                .spans
                .iter()
                .any(|&(offset, span)| span.start == start
                    && span.end == start + 3
                    && program.main.code[offset] == op as u8),
            "missing {op:?} for {source}"
        );
    }
}

#[test]
fn exposure_lists_cannot_select_another_modules_same_spelled_structure() {
    let modules = [
        (
            "Acme.Util",
            "structure Json = struct fun parse s = s end",
            &[][..],
        ),
        (
            "Other.Json",
            "structure Json = struct fun render x = x end",
            &[][..],
        ),
    ];
    let error = compile(
        "import Acme.Util\nimport Other.Json (parse)\nval r = parse \"x\"",
        &modules,
    )
    .expect_err("exposure selected Json.parse from Acme.Util instead of Other.Json's interface");
    assert!(
        error.contains("import 'Other.Json' does not export 'parse'"),
        "{error}"
    );
}

#[test]
fn ambiguous_structure_member_exposures_reject_instead_of_picking_hash_order() {
    let modules = [(
        "Acme.Util",
        "structure First = struct val value = 42 end\nstructure Second = struct val value = 99 end",
        &[][..],
    )];
    let error = compile("import Acme.Util (value)", &modules).unwrap_err();
    assert!(error.contains("ambiguous export 'value'"), "{error}");
    compile(
        "import Acme.Util\nval result = First.value + Second.value",
        &modules,
    )
    .unwrap();
}

#[test]
fn caller_import_cannot_authorize_a_library_reference_without_its_own_import() {
    let modules = [
        (
            "Other.Hidden",
            "structure Hidden = struct val value = 42 end",
            &[][..],
        ),
        (
            "Acme.Entry",
            "structure Entry = struct val value = Hidden.value end",
            &[][..],
        ),
    ];
    for caller in ["", "import Other.Hidden\n"] {
        let result = compile(
            &format!("{caller}import Acme.Entry\nval result = Entry.value"),
            &modules,
        );
        let error = result.expect_err("ambient caller import leaked into Acme.Entry");
        assert!(error.contains("Hidden.value"), "{error}");
        assert!(
            error.starts_with("Type("),
            "inference must reject before codegen: {error}"
        );
    }
}

#[test]
fn explicit_import_requires_dependency_and_declared_import_is_a_positive_control() {
    let source = "import Other.Hidden\nstructure Entry = struct val value = Hidden.value end";
    let hidden = (
        "Other.Hidden",
        "structure Hidden = struct val value = 42 end",
        &[][..],
    );
    let error = compile("import Acme.Entry", &[hidden, ("Acme.Entry", source, &[])])
        .err()
        .unwrap();
    assert!(error.contains("declare Other as its dependency"), "{error}");
    compile(
        "import Acme.Entry\nval result = Entry.value",
        &[hidden, ("Acme.Entry", source, &["Other"])],
    )
    .unwrap();
}

#[test]
fn transitive_module_bindings_are_not_public_exports_of_the_importing_source() {
    let modules = [
        (
            "Acme.Shared",
            "structure Shared = struct val value = 42 end",
            &[][..],
        ),
        (
            "Acme.Entry",
            "import Proj.Shared\nstructure Entry = struct val value = Shared.value end",
            &[][..],
        ),
    ];
    compile("import Acme.Entry\nval result = Entry.value", &modules).unwrap();
    let error = compile("import Acme.Entry\nval stolen = Shared.value", &modules)
        .expect_err("transitive import escaped its owner scope");
    assert!(error.contains("Shared.value"), "{error}");
}

#[test]
fn different_owners_may_use_identical_private_nominal_names() {
    let boxed = "structure Box = struct datatype t = Box of int fun get (Box n) = n end";
    let modules = [
        ("Acme.Box", boxed, &[][..]),
        ("Other.Box", boxed, &[][..]),
        (
            "Acme.Left",
            "import Proj.Box\nstructure Left = struct val value = Box.get (Box.Box 42) end",
            &[][..],
        ),
        (
            "Other.Right",
            "import Proj.Box\nstructure Right = struct val value = Box.get (Box.Box 99) end",
            &[][..],
        ),
    ];
    compile(
        "import Acme.Left\nimport Other.Right\nval result = Left.value + Right.value",
        &modules,
    )
    .expect("private owner-qualified Box types must coexist");
}

#[test]
fn different_public_exports_cannot_silently_rebind_the_same_import_name() {
    let result = compile(
        "import Acme.First\nimport Other.Second\nval result = Same.value",
        &[
            (
                "Acme.First",
                "structure Same = struct val value = 42 end",
                &[],
            ),
            (
                "Other.Second",
                "structure Same = struct val value = 99 end",
                &[],
            ),
        ],
    );
    let error = result.expect_err("different public import identities silently shadowed");
    assert!(error.contains("conflict"), "{error}");
}

#[test]
fn private_local_types_are_not_module_exports() {
    let error = compile(
        "import Acme.Private\nfun identity (x : secret) = x",
        &[(
            "Acme.Private",
            "local datatype secret = Secret of int in val visible = 42 end",
            &[],
        )],
    )
    .expect_err("private local type escaped the source interface");
    assert!(error.contains("unknown type: secret"), "{error}");
}

#[test]
fn private_local_effects_are_not_module_exports() {
    let error = compile(
        "import Acme.Private\nval stolen = perform Hidden ()",
        &[(
            "Acme.Private",
            "local effect Hidden of unit in val visible = 42 end",
            &[],
        )],
    )
    .expect_err("private local effect escaped the source interface");
    assert!(error.contains("undeclared effect: Hidden"), "{error}");
}

#[test]
fn different_public_type_identities_conflict_even_when_constructors_do_not() {
    let error = compile(
        "import Acme.First\nimport Other.Second",
        &[
            (
                "Acme.First",
                "structure Same = struct datatype t = First end",
                &[],
            ),
            (
                "Other.Second",
                "structure Same = struct datatype t = Second end",
                &[],
            ),
        ],
    )
    .expect_err("public type collision was silently rebound");
    assert!(
        error.contains("imported type 'Same.t' conflicts"),
        "{error}"
    );
}

#[test]
fn canonical_option_requires_the_exact_validated_representation_without_raw_privilege() {
    for source in [
        "structure Option = struct datatype 'a option = Some of 'a | None end",
        "structure Option = struct datatype 'a option = None | Some of int end",
        "structure Option = struct datatype option = None | Some of int end",
        "structure Option = struct type 'a option = 'a list end",
    ] {
        let error = compile("import Std.Option", &[("Std.Option", source, &[])])
            .expect_err("invalid canonical Option layout accepted");
        assert!(error.contains("Std.Option"), "{error}");
    }
    // The exact layout keeps its protected identity: a lookalike declared by
    // the importer is a different type.
    const OPTION: &str =
        "structure Option = struct datatype 'a option = None | Some of 'a val none = None end";
    compile(
        "import Std.Option\nval x : int Option.option = Option.none",
        &[("Std.Option", OPTION, &[])],
    )
    .unwrap();
    let error = compile(
        "import Std.Option\ndatatype 'a option = None | Some of 'a\nval x : int option = Option.none",
        &[("Std.Option", OPTION, &[])],
    )
    .expect_err("lookalike option accepted as the protected one");
    assert!(error.contains("type mismatch"), "{error}");
    let source = "structure Option = struct datatype 'a option = None | Some of 'a val stolen = panic \"bypass\" end";
    assert!(compile("import Std.Option", &[("Std.Option", source, &[])]).is_err());
}

#[test]
fn native_error_layouts_reject_drift_and_lookalikes() {
    const EXACT: &str = "structure Filesystem = struct datatype error = NotFound | PermissionDenied | InvalidUtf8 of int val missing = NotFound end";
    compile("import Std.Filesystem", &[("Std.Filesystem", EXACT, &[])]).unwrap();
    // Each drift from the Rust layout is a compile error in the Std module.
    for source in [
        "structure Filesystem = struct datatype error = PermissionDenied | NotFound | InvalidUtf8 of int end",
        "structure Filesystem = struct datatype error = NotFound | PermissionDenied | InvalidUtf8 of string end",
        "structure Filesystem = struct datatype error = NotFound | PermissionDenied | InvalidUtf8 end",
        "structure Filesystem = struct datatype error = NotFound | PermissionDenied end",
        "structure Filesystem = struct datatype error = NotFound | Denied | InvalidUtf8 of int end",
        "structure Filesystem = struct datatype 'a error = NotFound | PermissionDenied | InvalidUtf8 of int end",
        "structure Filesystem = struct val missing = 0 end",
    ] {
        let error = compile("import Std.Filesystem", &[("Std.Filesystem", source, &[])])
            .expect_err("drifted native layout accepted");
        assert!(error.contains("Std.Filesystem"), "{error}");
    }
    for source in [
        "structure Result = struct datatype ('a, 'e) result = Err of 'e | Ok of 'a end",
        "structure Result = struct datatype ('a, 'e) result = Ok of 'e | Err of 'a end",
        "structure Result = struct datatype 'a result = Ok of 'a | Err of string end",
    ] {
        let error = compile("import Std.Result", &[("Std.Result", source, &[])])
            .expect_err("drifted Result layout accepted");
        assert!(error.contains("Std.Result"), "{error}");
    }
    // A same-spelled datatype elsewhere keeps its own identity: it is not
    // checked, and it cannot stand in for the native one.
    compile(
        "import Acme.Filesystem",
        &[(
            "Acme.Filesystem",
            "structure Filesystem = struct datatype error = Whatever end",
            &[],
        )],
    )
    .unwrap();
    let error = compile(
        "import Std.Filesystem\ndatatype error = NotFound | PermissionDenied | InvalidUtf8 of int\nval e : error = Filesystem.missing",
        &[("Std.Filesystem", EXACT, &[])],
    )
    .expect_err("lookalike datatype accepted as the native error");
    assert!(error.contains("type mismatch"), "{error}");
}

#[test]
fn extension_bridges_require_explicit_member_ownership_and_do_not_flow_to_libraries() {
    const ALPHA: &[(&str, &str)] = &[(
        "Alpha.Api",
        "structure Api = struct type token = AlphaHandle fun value () = alpha_native () end",
    )];
    let surface = || ExtensionSurface {
        types: vec!["AlphaHandle", "BetaHandle"],
        builtins: vec![
            (
                "alpha_native",
                hiko_builtin_meta::BuiltinTypeSignature {
                    vars: &[],
                    ty: "unit -> int",
                },
            ),
            (
                "beta_native",
                hiko_builtin_meta::BuiltinTypeSignature {
                    vars: &[],
                    ty: "unit -> int",
                },
            ),
        ],
        modules: ALPHA.to_vec(),
        requires: vec![ExtensionRequires {
            extension: "alpha",
            modules: ALPHA,
            imports: &[],
        }],
        provenance: vec![ExtensionProvenance {
            extension: "alpha",
            types: vec!["AlphaHandle"],
            builtins: vec!["alpha_native"],
        }],
    };
    // Entry retains its configured host basis, and the proven owner gets only
    // its own native members. No raw basis is exported by Alpha.Api.
    compile_with_surface(
        "import Alpha.Api\nval own = Api.value ()\nval host = beta_native ()",
        &[],
        surface(),
    )
    .unwrap();
    let mut missing = surface();
    missing.provenance.clear();
    assert!(compile_with_surface("import Alpha.Api", &[], missing).is_err());
    let mut ambiguous = surface();
    ambiguous.provenance.push(ExtensionProvenance {
        extension: "beta",
        types: vec![],
        builtins: vec!["alpha_native"],
    });
    let error = compile_with_surface("import Alpha.Api", &[], ambiguous).unwrap_err();
    assert!(
        error.contains("ambiguous extension-owned builtin"),
        "{error}"
    );
    for body in [
        "val stolen = alpha_native ()",
        "val stolen = beta_native ()",
        "type stolen = AlphaHandle",
    ] {
        let error = compile_with_surface(
            "import Alpha.Api\nimport Acme.Entry",
            &[("Acme.Entry", body, &[])],
            surface(),
        )
        .expect_err("ordinary source inherited entry/extension native basis");
        assert!(
            error.contains("alpha_native")
                || error.contains("beta_native")
                || error.contains("AlphaHandle"),
            "{error}"
        );
    }
    const BAD: &[(&str, &str)] = &[(
        "Alpha.Api",
        "structure Api = struct val stolen = beta_native () end",
    )];
    let mut peer = surface();
    peer.modules = BAD.to_vec();
    peer.requires[0].modules = BAD;
    assert!(compile_with_surface("import Alpha.Api", &[], peer).is_err());
}

#[test]
#[cfg(feature = "builtin-json-reader")]
fn a_foreign_option_spelling_cannot_impersonate_the_native_return_type() {
    // Reversed constructors make the currently accepted nominal collision a
    // representation mismatch too: native None is tag0, this source's Some is0.
    let result = compile(
        r#"
import Other.Option
import __Builtin.JsonReader
val r = BuiltinJsonReader.of_string "{}"
val _ = BuiltinJsonReader.begin_object r
val native = BuiltinJsonReader.next_field r
val forged : string Option.option = native
"#,
        &[(
            "Other.Option",
            "structure Option = struct datatype 'a option = Some of 'a | None end",
            &[],
        )],
    );
    assert!(
        result.is_err(),
        "native Option identity was taken from unrelated caller spelling"
    );
}

#[test]
#[cfg(feature = "builtin-json-reader")]
fn canonical_std_option_and_private_reader_import_orders_remain_valid() {
    let modules = [(
        "Std.Option",
        "structure Option = struct datatype 'a option = None | Some of 'a end",
        &[][..],
    )];
    for imports in [
        "import Std.Option\nimport __Builtin.JsonReader",
        "import __Builtin.JsonReader\nimport Std.Option",
    ] {
        compile(
            &format!(
                r#"{imports}
val r = BuiltinJsonReader.of_string "{{}}"
val _ = BuiltinJsonReader.begin_object r
val field : string Option.option = BuiltinJsonReader.next_field r
val _ = BuiltinJsonReader.finish r
"#
            ),
            &modules,
        )
        .unwrap();
    }
}
