//! Owner-scoped module interfaces, not ambient caller bindings (#258 rev2).
#![cfg(feature = "loader-embedded")]

use hiko_compile::op::Op;
use hiko_compile::{
    chunk::CompiledProgram,
    compiler::{
        CompileError, Compiler, EmbeddedModule, EmbeddedProject, EmbeddedProjectModule,
        EmbeddedSources, ExtensionProvenance, ExtensionRequires, ExtensionSurface,
        ModuleLoaderOptions,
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
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    Compiler::compile_embedded(
        program,
        ModuleLoaderOptions {
            extensions,
            embedded: Some(embedded_sources(modules)),
            ..Default::default()
        },
    )
    .map(|(program, _)| program)
    .map_err(|error| format!("{error:?}"))
}

fn embedded_sources(
    modules: &[(&'static str, &'static str, &'static [&'static str])],
) -> &'static EmbeddedSources {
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
    Box::leak(Box::new(EmbeddedSources {
        modules: Box::leak(modules.into_boxed_slice()),
    }))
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
    let boxed = "structure Box = struct datatype T = Box of Int fun get (Box n) = n end";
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
        "import Acme.Private\nfun identity (x : Secret) = x",
        &[(
            "Acme.Private",
            "local datatype Secret = Secret of Int in val visible = 42 end",
            &[],
        )],
    )
    .expect_err("private local type escaped the source interface");
    assert!(error.contains("unknown type: Secret"), "{error}");
}

#[test]
fn selective_types_keep_identity_and_do_not_emit_storage() {
    let modules = [(
        "Acme.Log",
        "structure Log = struct
           datatype Logger = Logger of Int
           type Pair(a) = a * a
           fun value (Logger n) = n
         end",
        &[][..],
    )];
    let qualified = compile(
        "import Acme.Log (Logger)
         val x : Log.Pair(Log.Logger) = (Logger 1, Log.Logger 2)
         val n = case x of (a, b) => Log.value a + Log.value b",
        &modules,
    )
    .unwrap();
    let selected = compile(
        "import Acme.Log (type Logger, Logger, type Pair)
         val x : Pair(Logger) = (Logger 1, Log.Logger 2)
         val n = case x of (a, b) => Log.value a + Log.value b",
        &modules,
    )
    .unwrap();
    assert_eq!(selected.main.code, qualified.main.code);
    assert_eq!(selected.globals.len(), qualified.globals.len());
    for (source, message) in [
        (
            "import Acme.Log (Logger)\nval x : Logger = Logger 1",
            "unknown type: Logger",
        ),
        (
            "import Acme.Log (type Logger)\nval x : Logger = Logger 1",
            "unknown constructor",
        ),
        (
            "import Acme.Log (type Pair, type Pair)",
            "duplicate exposed type 'Pair'",
        ),
        (
            "import Acme.Log (Logger, Logger)",
            "duplicate exposed import name 'Logger'",
        ),
        (
            "import Acme.Log (type Missing)",
            "does not export type 'Missing'",
        ),
        ("import Acme.Log (Pair)", "does not export 'Pair'"),
    ] {
        let error = compile(source, &modules).expect_err(source);
        assert!(error.contains(message), "{source}: {error}");
    }
    for (source, token) in [
        ("import Acme.Log (type Missing)", "Missing"),
        ("import Acme.Log (Logger, Logger)", "Logger"),
    ] {
        let error = compile(source, &modules).unwrap_err();
        let start = source.rfind(token).unwrap();
        assert!(
            error.contains(&format!("start: {start}, end: {}", start + token.len())),
            "{error}"
        );
    }
}

#[test]
fn selective_types_use_source_exports_not_transitive_names() {
    let modules = [
        (
            "Acme.Types",
            "structure Types = struct datatype Ticket = Ticket of Int end",
            &[][..],
        ),
        (
            "Acme.Left",
            "import Acme.Types (type Ticket)\nval left : Ticket = Types.Ticket 1",
            &[][..],
        ),
        (
            "Acme.Right",
            "import Acme.Types (type Ticket)\nval right : Ticket = Types.Ticket 2",
            &[][..],
        ),
        (
            "Acme.Private",
            "local datatype Hidden = Hide in val visible = 1 end",
            &[][..],
        ),
        (
            "Acme.Other",
            "structure Other = struct datatype Ticket = Ticket of Int end",
            &[][..],
        ),
        ("Acme.Direct", "type Ticket = Int", &[][..]),
    ];
    compile(
        "import Acme.Left\nimport Acme.Right\nimport Acme.Types (type Ticket)
         val x : Ticket = left\nval y : Ticket = right",
        &modules,
    )
    .unwrap();
    for (source, message) in [
        (
            "import Acme.Left (type Ticket)",
            "does not export type 'Ticket'",
        ),
        (
            "import Acme.Left\nimport Acme.Right\nval x : Ticket = left",
            "unknown type: Ticket",
        ),
        (
            "import Acme.Private (type Hidden)",
            "does not export type 'Hidden'",
        ),
        (
            "import Acme.Types (type Ticket)\nimport Acme.Other (type Ticket)",
            "conflicts with an existing type",
        ),
        (
            "import Acme.Direct\nimport Acme.Types (type Ticket)",
            "conflicts with an existing type",
        ),
        (
            "import Acme.Types (type Ticket)\nimport Acme.Other\nval x : Ticket = Other.Ticket 1",
            "type mismatch",
        ),
    ] {
        let error = compile(source, &modules).expect_err(source);
        assert!(error.contains(message), "{source}: {error}");
    }
}

#[test]
fn selective_types_preserve_opaque_ascription() {
    let modules = [(
        "Acme.Box",
        "signature BOX = sig type Ticket val make : Int -> Ticket end
         structure Box :> BOX = struct type Ticket = Int fun make n = n end",
        &[][..],
    )];
    compile(
        "import Acme.Box (type Ticket)\nval ticket : Ticket = Box.make 1",
        &modules,
    )
    .unwrap();
    let error = compile(
        "import Acme.Box (type Ticket)\nval ticket : Ticket = 1",
        &modules,
    )
    .unwrap_err();
    assert!(error.contains("type mismatch"), "{error}");
}

#[test]
fn imported_validated_ids_are_distinct_and_hide_constructors() {
    const USER: &str = include_str!("../../../src/Domain/UserId.hml");
    const ORDER: &str = include_str!("../../../src/Domain/OrderId.hml");
    let modules = [("Proj.Domain.UserId", USER), ("Proj.Domain.OrderId", ORDER)].map(
        |(import_name, source)| EmbeddedProjectModule {
            import_name,
            source,
            blake3: leak(hiko_common::blake3_hex(source.as_bytes())),
        },
    );
    let project = EmbeddedProject {
        modules: Box::leak(Box::new(modules)),
    };
    let options = ModuleLoaderOptions {
        embedded: Some(embedded_sources(&[RESULT])),
        ..Default::default()
    };
    let check = |expression: &str| {
        let source = format!(
            "import Proj.Domain.UserId (type UserId)
import Proj.Domain.OrderId (type OrderId)
import Std.Result (Ok)
fun user (id : UserId) = UserId.value id
fun order (id : OrderId) = OrderId.value id
val _ = case (UserId.create 42, OrderId.create 42) of
    (Ok u, Ok o) => {expression}
  | _ => 0"
        );
        let program = Parser::new(Lexer::new(&source, 0).tokenize().unwrap())
            .parse_program()
            .unwrap();
        let result = Compiler::compile_embedded_script(program, options.clone(), &project);
        (source, result)
    };
    check("user u").1.unwrap();
    check("order o").1.unwrap();
    // Unknown names would also fail: guard against stale constructor spellings.
    assert!(USER.contains("datatype UserId = CheckedUserId of Int"));
    assert!(ORDER.contains("datatype OrderId = CheckedOrderId of Int"));
    let reject = |expression: &str, site: &str, message: &str| {
        let (source, result) = check(expression);
        let error = result.expect_err(expression);
        let CompileError::Type(error) = error else {
            panic!("{error:?}")
        };
        assert_eq!(error.message, message, "{expression}");
        let start = source.rfind(site).unwrap() as u32;
        assert_eq!(
            error.span,
            hiko_syntax::span::Span::new(0, start, start + site.len() as u32)
        );
    };
    for (expression, expected, found) in [
        ("user o", "UserId.UserId", "OrderId.OrderId"),
        ("order u", "OrderId.OrderId", "UserId.UserId"),
        ("user 42", "UserId.UserId", "Int"),
        ("order 42", "OrderId.OrderId", "Int"),
    ] {
        reject(
            expression,
            expression,
            &format!("type mismatch: expected {expected}, found {found}"),
        );
    }
    for (consumer, constructor) in [
        ("user", "UserId.CheckedUserId"),
        ("order", "OrderId.CheckedOrderId"),
    ] {
        reject(
            &format!("{consumer} ({constructor} 42)"),
            constructor,
            &format!("unknown constructor: {constructor}"),
        );
    }
}

#[test]
fn imported_transparent_id_aliases_remain_interchangeable() {
    compile(
        "import Acme.Ids (type UserId, type OrderId)
fun user (id : UserId) = id
val order : OrderId = 42
val _ = user order",
        &[("Acme.Ids", "type UserId = Int type OrderId = Int", &[])],
    )
    .unwrap();
}

#[test]
fn selective_types_prefer_direct_exports_and_report_ambiguity() {
    let nested = "structure A = struct type Tag = Int end
                  structure B = struct type Tag = String end";
    let direct = "datatype Tag = Direct
                  structure A = struct type Tag = Int end";
    compile(
        "import Acme.Direct (type Tag)\nval x : Tag = Direct",
        &[("Acme.Direct", direct, &[])],
    )
    .unwrap();
    let error = compile(
        "import Acme.Nested (type Tag)",
        &[("Acme.Nested", nested, &[])],
    )
    .unwrap_err();
    assert!(error.contains("ambiguous type export 'Tag'"), "{error}");
}

#[test]
fn private_local_effects_are_not_module_exports() {
    let error = compile(
        "import Acme.Private\nval stolen = perform Hidden ()",
        &[(
            "Acme.Private",
            "local effect Hidden of Unit in val visible = 42 end",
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
                "structure Same = struct datatype T = First end",
                &[],
            ),
            (
                "Other.Second",
                "structure Same = struct datatype T = Second end",
                &[],
            ),
        ],
    )
    .expect_err("public type collision was silently rebound");
    assert!(
        error.contains("imported type 'Same.T' conflicts"),
        "{error}"
    );
}

#[test]
fn canonical_option_requires_the_exact_validated_representation_without_raw_privilege() {
    for source in [
        "structure Option = struct datatype Option(a) = Some of a | None end",
        "structure Option = struct datatype Option(a) = None | Some of Int end",
        "structure Option = struct datatype Option = None | Some of Int end",
        "structure Option = struct type Option(a) = List(a) end",
    ] {
        let error = compile("import Std.Option", &[("Std.Option", source, &[])])
            .expect_err("invalid canonical Option layout accepted");
        assert!(error.contains("Std.Option"), "{error}");
    }
    // The exact layout keeps its protected identity: a lookalike declared by
    // the importer is a different type.
    const OPTION: &str =
        "structure Option = struct datatype Option(a) = None | Some of a val none = None end";
    compile(
        "import Std.Option\nval x : Option.Option(Int) = Option.none",
        &[("Std.Option", OPTION, &[])],
    )
    .unwrap();
    let error = compile(
        "import Std.Option\ndatatype Option(a) = None | Some of a\nval x : Option(Int) = Option.none",
        &[("Std.Option", OPTION, &[])],
    )
    .expect_err("lookalike option accepted as the protected one");
    assert!(error.contains("type mismatch"), "{error}");
    let source = "structure Option = struct datatype Option(a) = None | Some of a val stolen = panic \"bypass\" end";
    assert!(compile("import Std.Option", &[("Std.Option", source, &[])]).is_err());
}

#[test]
fn http_native_layout_checks_resolved_record_fields_and_nested_owners() {
    const EXACT: &str = "structure Client = struct
        datatype TransportCause = Connect | Tls | Protocol | OtherTransport
        datatype Error = InvalidRequest | Transport of TransportCause | InvalidUtf8 of Int
            | InvalidHeader | JsonDecode of {line: Int, column: Int} | MessagePackDecode
            | HeaderInvalidUtf8 of {value_index: Int, byte_offset: Int}
        val refused = Transport Connect end";
    let load = |source| compile("import Http.Client", &[("Http.Client", source, &[])]);
    load(EXACT).unwrap();
    // Record source order is immaterial. Field names, types and the resolved
    // (not just structurally identical) TransportCause are not.
    load(leak(
        EXACT.replace("line: Int, column: Int", "column: Int, line: Int"),
    ))
    .unwrap();
    for (before, after) in [
        ("Connect | Tls", "Tls | Connect"),
        ("Transport of TransportCause", "Transport of Int"),
        ("line: Int", "row: Int"),
        ("byte_offset: Int", "byte_offset: String"),
        ("value_index: Int, ", ""),
        ("datatype Error", "datatype Error(a)"),
    ] {
        let error = load(leak(EXACT.replace(before, after))).unwrap_err();
        assert!(error.contains("Http.Client"), "{error}");
    }
    let error = compile(
        "import Http.Client
datatype TransportCause = Connect | Tls | Protocol | OtherTransport
val _ = Client.Transport Connect",
        &[("Http.Client", EXACT, &[])],
    )
    .unwrap_err();
    assert!(error.contains("type mismatch"), "{error}");
}

#[test]
fn native_error_layouts_reject_drift_and_lookalikes() {
    const EXACT: &str = "structure Filesystem = struct datatype IoKind = NotFound | PermissionDenied | AlreadyExists | InvalidInput | TimedOut | Interrupted | Other datatype Error = Io of IoKind | InvalidUtf8 of Int | InvalidPathEncoding | InvalidPattern val missing = Io NotFound end";
    compile("import Std.Filesystem", &[("Std.Filesystem", EXACT, &[])]).unwrap();
    for (before, after) in [
        ("NotFound | PermissionDenied", "PermissionDenied | NotFound"),
        ("Io of IoKind", "Io of Int"),
        ("InvalidUtf8 of Int", "InvalidUtf8 of String"),
        ("InvalidUtf8 of Int", "InvalidUtf8"),
        (" | InvalidPattern", ""),
        ("InvalidPathEncoding", "OtherEncoding"),
        ("datatype Error =", "datatype Error(a) ="),
    ] {
        let source = leak(EXACT.replace(before, after));
        let error = compile("import Std.Filesystem", &[("Std.Filesystem", source, &[])])
            .expect_err("drifted native layout accepted");
        assert!(error.contains("Std.Filesystem"), "{error}");
    }
    for source in [
        "structure Result = struct datatype Result(a, e) = Err of e | Ok of a end",
        "structure Result = struct datatype Result(a, e) = Ok of e | Err of a end",
        "structure Result = struct datatype Result(a) = Ok of a | Err of String end",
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
            "structure Filesystem = struct datatype Error = Whatever end",
            &[],
        )],
    )
    .unwrap();
    let error = compile(
        "import Std.Filesystem\ndatatype Error = NotFound | PermissionDenied | InvalidUtf8 of Int\nval e : Error = Filesystem.missing",
        &[("Std.Filesystem", EXACT, &[])],
    )
    .expect_err("lookalike datatype accepted as the native error");
    assert!(error.contains("type mismatch"), "{error}");
}

#[test]
fn extension_bridges_require_explicit_member_ownership_and_do_not_flow_to_libraries() {
    const ALPHA: &[(&str, &str)] = &[(
        "Alpha.Api",
        "structure Api = struct type Token = AlphaHandle fun value () = alpha_native () end",
    )];
    let surface = || ExtensionSurface {
        types: vec!["alpha_handle", "beta_handle"],
        builtins: vec![
            (
                "alpha_native",
                hiko_builtin_meta::BuiltinTypeSignature {
                    vars: &[],
                    ty: "unit -> alpha_handle",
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
            types: vec!["alpha_handle"],
            builtins: vec!["alpha_native"],
        }],
    };
    // Entry retains its configured host basis, and the proven owner gets only
    // its own native members. No raw basis is exported by Alpha.Api.
    compile_with_surface(
        "import Alpha.Api (type Token)\nval own : Token = Api.value ()\nval host = beta_native ()",
        &[],
        surface(),
    )
    .unwrap();
    let error =
        compile_with_surface("import Alpha.Api (type AlphaHandle)", &[], surface()).unwrap_err();
    assert!(
        error.contains("does not export type 'AlphaHandle'"),
        "{error}"
    );
    // The exported handle can cross source interfaces. Its diagnostic name
    // should survive even though the extension's raw basis does not.
    let error = compile_with_surface(
        "import Acme.Entry",
        &[(
            "Acme.Entry",
            "import Alpha.Api\nval bad : Int = Api.value ()",
            &["Alpha"],
        )],
        surface(),
    )
    .unwrap_err();
    assert!(
        error.contains("AlphaHandle") && !error.contains("alpha_handle"),
        "{error}"
    );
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
        "type Stolen = AlphaHandle",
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

#[cfg(feature = "builtin-json-reader")]
const READER: (&str, &str, &[&str]) = (
    "Std.JsonReader",
    include_str!("../../../libraries/Std-v0.1.0/modules/JsonReader.hml"),
    &[],
);
const RESULT: (&str, &str, &[&str]) = (
    "Std.Result",
    include_str!("../../../libraries/Std-v0.1.0/modules/Result.hml"),
    &[],
);
#[cfg(feature = "builtin-json-reader")]
const OPTION: (&str, &str, &[&str]) = (
    "Std.Option",
    include_str!("../../../libraries/Std-v0.1.0/modules/Option.hml"),
    &[],
);
#[test]
#[cfg(feature = "builtin-json-reader")]
fn a_foreign_option_spelling_cannot_impersonate_the_native_return_type() {
    // Reversed constructors make the currently accepted nominal collision a
    // representation mismatch too: native None is tag0, this source's Some is0.
    let result = compile(
        r#"
import Other.Option (type Option, None)
import Std.Result
import Std.JsonReader
val r = JsonReader.of_string "{}"
val _ = JsonReader.begin_object r
val native = JsonReader.next_field r
val forged : Option(String) = case native of Result.Ok field => field | Result.Err _ => None
"#,
        &[
            READER,
            OPTION,
            RESULT,
            (
                "Other.Option",
                "structure Option = struct datatype Option(a) = Some of a | None end",
                &[],
            ),
        ],
    );
    assert!(
        result.unwrap_err().contains("type mismatch"),
        "native Option identity must not match an unrelated caller's type"
    );
}

#[test]
#[cfg(feature = "builtin-json-reader")]
fn canonical_std_option_and_public_reader_import_orders_remain_valid() {
    let modules = [READER, OPTION, RESULT];
    for imports in [
        "import Std.Option (type Option, None)\nimport Std.JsonReader",
        "import Std.JsonReader\nimport Std.Option (type Option, None)",
    ] {
        compile(
            &format!(
                r#"{imports}
import Std.Result
val r = JsonReader.of_string "{{}}"
val _ = JsonReader.begin_object r
val field : Option(String) = case JsonReader.next_field r of Result.Ok v => v | Result.Err _ => None
val _ = JsonReader.finish r
"#
            ),
            &modules,
        )
        .unwrap();
    }
}
