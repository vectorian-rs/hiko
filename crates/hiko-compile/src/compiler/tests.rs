use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn parse_program(source: &str) -> Program {
    let tokens = Lexer::new(source, 0).tokenize().expect("lex");
    Parser::new(tokens).parse_program().expect("parse")
}

/// Inventory what clients actually import, including unannotated helpers.
/// The provider-dependent SRE adapter is checked in the AWS policy suite.
#[cfg(all(feature = "builtin-all", feature = "loader-all"))]
#[test]
fn resolved_library_domains() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let entry = root.join("inventory.hml");
    let options = ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        cache_dir: Some(std::env::temp_dir().join(format!("hiko-resolved-{}", std::process::id()))),
        ..Default::default()
    };
    let modules = Compiler::locked_module_sources(&entry, options.clone()).unwrap();
    let source = modules
        .iter()
        .filter(|m| m.import_name != "Sre.CloudWatchAlarms")
        .map(|m| format!("import {}\n", m.import_name))
        .collect::<String>();
    let (mut compiler, decls) =
        Compiler::prepare_entry(parse_program(&source), root, Some(entry), options);
    compiler.compile_entry(&decls).unwrap();
    let mut inventory = std::collections::BTreeSet::new();
    for (key, module) in &compiler.imported_programs {
        if matches!(key.source, ImportSourceKey::Synthetic(_)) {
            continue;
        }
        for name in module.interface.value_names() {
            let scheme = compiler
                .infer_ctx
                .lookup_type(name)
                .unwrap_or_else(|| panic!("missing {name}"));
            let ty = scheme.ty.to_string();
            if ty
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| matches!(word, "Int" | "Natural" | "Positive"))
            {
                // Inference IDs depend on unrelated declarations. Rename by
                // first occurrence, retaining repeated-variable constraints.
                let mut normalized = String::new();
                let mut vars = HashMap::new();
                for token in ty.split_inclusive(|c: char| !c.is_alphanumeric()) {
                    let word = token.trim_end_matches(|c: char| !c.is_alphanumeric());
                    if scheme
                        .vars
                        .iter()
                        .any(|id| hiko_types::ty::Type::Var(*id).to_string() == word)
                    {
                        let next = vars.len();
                        normalized.push_str(&format!(
                            "t{}{}",
                            vars.entry(word).or_insert(next),
                            &token[word.len()..]
                        ));
                    } else {
                        normalized.push_str(token);
                    }
                }
                inventory.insert(format!("{name}: {normalized}"));
            }
        }
    }
    let actual = inventory.into_iter().collect::<Vec<_>>().join("\n");
    assert_eq!(actual, include_str!("resolved_domains.txt").trim());
}

fn import_budget_source(prefix: &str) -> String {
    let mut source = format!("type {prefix}dup(a) = a * a\ntype {prefix}a0 = Int\n");
    for i in 1..=8 {
        source.push_str(&format!(
            "type {prefix}a{i} = {prefix}dup({prefix}a{})\n",
            i - 1
        ));
    }
    source
}

fn assert_cumulative_import_budget(
    root: &Path,
    entry: &Path,
    source: &str,
    options: ModuleLoaderOptions,
) {
    let run = |limit| {
        let program = parse_program(source);
        let mut compiler = Compiler::new(
            root.to_path_buf(),
            Some(entry.to_path_buf()),
            options.clone(),
            program.interner,
        );
        compiler.infer_ctx.set_max_type_work(limit);
        let initial = compiler.infer_ctx.type_work();
        let mut after = Vec::new();
        for decl in &program.decls {
            if let Err(error) = compiler.infer_decl_pass(decl) {
                return (initial, after, compiler.infer_ctx.type_work(), Some(error));
            }
            after.push(compiler.infer_ctx.type_work());
        }
        (initial, after, compiler.infer_ctx.type_work(), None)
    };
    let (initial, after, exact, error) = run(u64::MAX);
    assert!(error.is_none(), "{error:?}");
    assert!(
        after.windows(2).all(|pair| pair[1] > pair[0]),
        "imports and caller share monotonically increasing work: {after:?}"
    );
    assert!(after[0] > initial);
    assert!(run(exact).3.is_none());
    let (_, completed, used, error) = run(exact - 1);
    assert_eq!(
        completed.len(),
        after.len() - 1,
        "must reach last import, not reset or fail early"
    );
    assert!(used < exact);
    let Some(CompileError::Type(error)) = error else {
        panic!("expected typed budget error: {error:?}");
    };
    assert!(error.message.contains("type alias expansion"), "{error:?}");
    assert!(error.span.start > 0 && error.span.end > error.span.start);
    assert!(!error.message.contains("unknown type"));
    assert!(!error.message.contains("non-exhaustive"));
}

#[test]
fn record_imports_share_and_keep_the_callers_type_work_budget() {
    let root = unique_temp_dir("record-import-budget");
    write_file(&root.join("hiko.toml"), "[project]\nname = 'budget'\n");
    write_file(
        &root.join("src/Model.hml"),
        "structure Model = struct val r = {z = 1, a = true} end",
    );
    let entry = root.join("main.hml");
    let source =
        "import Proj.Model\nval out = case Model.r of {a = true, z = n} => n | {z = n, a = _} => n";
    let run = |limit| {
        let program = parse_program(source);
        let mut compiler = Compiler::new(
            root.clone(),
            Some(entry.clone()),
            ModuleLoaderOptions::default(),
            program.interner,
        );
        compiler.infer_ctx.set_max_type_work(limit);
        compiler
            .infer_decl_pass(&program.decls[0])
            .expect("import fits");
        let imported = compiler.infer_ctx.type_work();
        let result = compiler.infer_decl_pass(&program.decls[1]);
        (imported, compiler, result)
    };
    let (imported, compiler, result) = run(u64::MAX);
    result.unwrap();
    let exact = compiler.infer_ctx.type_work();
    assert!(imported < exact - 1);
    run(exact).2.unwrap();
    let (_, mut refused, result) = run(exact - 1);
    assert!(format!("{:?}", result.unwrap_err()).contains("work limit"));
    let used = refused.infer_ctx.type_work();
    refused.infer_ctx.set_max_type_work(u64::MAX);
    let retry = parse_program(source);
    assert!(
        format!(
            "{:?}",
            refused.infer_decl_pass(&retry.decls[1]).unwrap_err()
        )
        .contains("work limit")
    );
    assert_eq!(refused.infer_ctx.type_work(), used);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn project_modules_share_the_callers_type_work_budget() {
    let root = unique_temp_dir("cumulative-proj-budget");
    write_file(&root.join("hiko.toml"), "[project]\nname = 'budget'\n");
    let entry = root.join("main.hml");
    write_file(&root.join("src/One.hml"), &import_budget_source("One"));
    write_file(&root.join("src/Two.hml"), &import_budget_source("Two"));
    // Every caller declaration references imported aliases, so each one
    // costs expansion work and the budget error lands in the caller.
    let mut source = String::from("import Proj.One\nimport Proj.Two\n");
    source.push_str("type Callerb0 = Twodup(Twoa8)\n");
    for i in 1..=4 {
        source.push_str(&format!("type Callerb{i} = Twodup(Callerb{})\n", i - 1));
    }
    write_file(&entry, &source);
    assert_cumulative_import_budget(&root, &entry, &source, ModuleLoaderOptions::default());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_shares_the_callers_type_work_budget() {
    let module = import_budget_source("Module");
    let (root, entry) = write_local_package_project(&module, &blake3_hex(module.as_bytes()));
    let mut source = String::from("import Test.Answer\n");
    source.push_str("type Callerb0 = Moduledup(Modulea8)\n");
    for i in 1..=4 {
        source.push_str(&format!("type Callerb{i} = Moduledup(Callerb{})\n", i - 1));
    }
    let options = ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        cache_dir: Some(root.join("unused-cache")),
        ..Default::default()
    };
    assert_cumulative_import_budget(&root, &entry, &source, options);
    assert!(
        !root.join("unused-cache").exists(),
        "hermetic local package must not fetch"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn lexical_global_bindings_allow_70000_unread_rebindings() {
    let source = "val x = 1\n".repeat(70_000);
    let (program, _) = Compiler::compile(parse_program(&source)).expect("compile 70k rebindings");
    assert_eq!(
        program.globals.len(),
        1,
        "unread bindings reuse their storage"
    );
}

/// Isolate binding resolution from lexing, inference, code emission, and
/// source-name generation. Run explicitly; timing is not a CI gate.
#[test]
#[ignore = "manual binding-resolution growth measurement"]
fn lexical_global_bindings_growth() {
    for size in [4_000, 8_000, 16_000] {
        let names: Vec<_> = (0..size).map(|i| format!("v{i}")).collect();
        let mut samples = Vec::new();
        for _ in 0..11 {
            let mut compiler = Compiler::new(
                PathBuf::new(),
                None,
                ModuleLoaderOptions::default(),
                StringInterner::default(),
            );
            let start = std::time::Instant::now();
            for _ in 0..2 {
                for name in &names {
                    compiler.declare_global(name);
                    std::hint::black_box(compiler.global_slot(name).unwrap());
                }
            }
            samples.push(start.elapsed().as_nanos());
            assert_eq!(compiler.global_names.len(), size);
        }
        samples.sort_unstable();
        eprintln!(
            "binding_resolution names={size} median_ns={}",
            samples[samples.len() / 2]
        );
    }
}

#[test]
#[cfg(feature = "loader-embedded")]
fn imported_numeric_types_are_scoped_to_their_source() {
    let sources = [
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
    let operator_offset = sources[0].1.find("x + x").unwrap();
    assert!(
        sources
            .iter()
            .all(|(_, source)| source.find("x + x") == Some(operator_offset))
    );
    let modules = Box::leak(Box::new(sources.map(|(name, source)| EmbeddedModule {
        import_name: name,
        version: "0.1.0",
        base_url: "https://example.com/Acme-v0.1.0",
        dependencies: &[],
        blake3: leak(blake3_hex(source.as_bytes())),
        source,
    })));
    let embedded = Box::leak(Box::new(EmbeddedSources { modules }));
    for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
        let source = order.map(|i| format!("import {}\n", sources[i].0)).concat();
        let (program, _) = Compiler::compile_embedded(
            parse_program(&source),
            ModuleLoaderOptions {
                embedded: Some(embedded),
                ..Default::default()
            },
        )
        .unwrap();
        let ops: Vec<_> = program
            .functions
            .iter()
            .flat_map(|f| f.chunk.ops())
            .collect();
        for expected in [Op::AddInt, Op::AddFloat, Op::AddWord] {
            assert_eq!(
                ops.iter().filter(|&&op| op == expected).count(),
                1,
                "{order:?}: {ops:?}"
            );
        }
    }
}

#[test]
#[cfg(feature = "loader-embedded")]
fn failed_import_parse_retains_the_shared_interner() {
    let mut interner = StringInterner::new();
    let marker = interner.intern("callerMarker");
    let options = embedded("structure Greet = struct val importedMarker =", None);
    let mut compiler = Compiler::new(PathBuf::new(), None, options, interner);
    let import = compiler.resolve_named_import("Pkg.Greet").unwrap();
    let error = compiler.infer_import_source(import).unwrap_err();
    assert!(format!("{error:?}").contains("parse error"));
    assert_eq!(compiler.interner.resolve(marker), "callerMarker");
    assert_eq!(compiler.infer_ctx.interner.resolve(marker), "callerMarker");
    let imported = compiler.interner.intern("importedMarker");
    assert_eq!(
        compiler.infer_ctx.interner.resolve(imported),
        "importedMarker"
    );
    assert!(compiler.loading_imports.is_empty());
}

#[test]
#[cfg(feature = "loader-embedded")]
fn failed_source_phases_restore_visibility_without_publishing_partial_interfaces() {
    for (source, codegen_error) in [
        (
            "structure Greet = struct val private_marker = 42 val bad = missing end",
            false,
        ),
        (
            "structure Greet = struct fun bad (x : Int) = let val [a, b] = [x, x] in a end end",
            true,
        ),
    ] {
        let mut compiler = Compiler::new(
            PathBuf::new(),
            None,
            embedded(source, None),
            StringInterner::new(),
        );
        compiler
            .infer_ctx
            .bind_extension_builtin(
                "host_marker",
                hiko_builtin_meta::BuiltinTypeSignature {
                    vars: &[],
                    ty: "unit -> int",
                },
            )
            .unwrap();
        compiler.declare_global("caller_marker");
        let marker = compiler.global_slot("caller_marker").unwrap();
        compiler
            .constructor_tags
            .insert("CallerConstructor".into(), 7);
        compiler.effect_tags.insert("CallerEffect".into(), 9);
        compiler.global_protos.insert("caller_function".into(), 11);
        let owner = compiler.source_owner.clone();
        let import = compiler.resolve_named_import("Pkg.Greet").unwrap();
        let key = import.key();
        let inferred = compiler.infer_import_source(import);
        if codegen_error {
            inferred.unwrap();
            let error = compiler.compile_import_source(key.clone()).unwrap_err();
            assert!(format!("{error:?}").contains("unsupported pattern"));
            assert!(compiler.imported_programs[&key].codegen_interface.is_none());
            assert!(!compiler.global_bindings.contains_key("Greet.bad"));
        } else {
            assert!(inferred.is_err());
            assert!(!compiler.imported_programs.contains_key(&key));
        }
        assert!(compiler.infer_ctx.has_value("host_marker"));
        assert!(!compiler.infer_ctx.has_value("Greet.private_marker"));
        assert_eq!(compiler.global_slot("caller_marker").unwrap(), marker);
        assert_eq!(compiler.constructor_tags.get("CallerConstructor"), Some(&7));
        assert_eq!(compiler.effect_tags.get("CallerEffect"), Some(&9));
        assert_eq!(compiler.global_protos.get("caller_function"), Some(&11));
        assert_eq!(compiler.source_owner, owner);
        assert!(compiler.codegen_source_id.is_none());
        assert!(compiler.compiling_builtin.is_none());
        assert!(compiler.importing_extension.is_none());
        assert!(compiler.loading_imports.is_empty());
        assert_eq!(compiler.func_stack.len(), 1);
        assert_eq!(compiler.ctx().scope_depth, 0);
    }
}

#[cfg(feature = "loader-embedded")]
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

#[cfg(feature = "loader-embedded")]
/// Embedded sources with one module `Pkg.Greet`, its hash computed
/// unless `hash` is given.
fn embedded(module_source: &str, hash: Option<&str>) -> ModuleLoaderOptions {
    let blake3 = match hash {
        Some(hash) => leak(hash.to_string()),
        None => leak(format!("blake3:{}", blake3_hex(module_source.as_bytes()))),
    };
    let modules = Box::leak(Box::new([EmbeddedModule {
        import_name: "Pkg.Greet",
        version: "0.1.0",
        base_url: "https://example.com/Pkg-v0.1.0",
        dependencies: &[],
        blake3,
        source: leak(module_source.to_string()),
    }]));
    ModuleLoaderOptions {
        embedded: Some(Box::leak(Box::new(EmbeddedSources { modules }))),
        ..ModuleLoaderOptions::default()
    }
}

#[cfg(feature = "loader-embedded")]
#[test]
fn source_interfaces_have_bounded_untimed_linear_fixture_growth() {
    let mut previous = None;
    for n in [8, 16, 32] {
        let mut modules = Vec::new();
        let mut bundle = String::new();
        for i in 0..n {
            let name = leak(format!("Acme.M{i:04}"));
            let source = leak(format!("structure M{i:04} = struct val value = {i} end"));
            modules.push(EmbeddedModule {
                import_name: name,
                version: "0.1.0",
                base_url: "https://example.com/Acme-v0.1.0",
                dependencies: &[],
                blake3: leak(blake3_hex(source.as_bytes())),
                source,
            });
            // Cache hits must install the same interface, not re-infer it.
            bundle.push_str(&format!("import {name}\nimport {name}\n"));
        }
        bundle.push_str("structure Bundle = struct val answer = M0000.value end");
        let bundle = leak(bundle);
        modules.push(EmbeddedModule {
            import_name: "Acme.Bundle",
            version: "0.1.0",
            base_url: "https://example.com/Acme-v0.1.0",
            dependencies: &[],
            blake3: leak(blake3_hex(bundle.as_bytes())),
            source: bundle,
        });
        let mut compiler = Compiler::new(
            PathBuf::new(),
            None,
            ModuleLoaderOptions {
                embedded: Some(Box::leak(Box::new(EmbeddedSources {
                    modules: Box::leak(modules.into_boxed_slice()),
                }))),
                ..Default::default()
            },
            StringInterner::new(),
        );
        compiler.validate_package_metadata().unwrap();
        let import = compiler.resolve_named_import("Acme.Bundle").unwrap();
        let key = import.key();
        compiler.infer_import_source(import).unwrap();
        let inferred_work = compiler.infer_ctx.type_work();
        compiler.compile_import_source(key).unwrap();
        let work = compiler.infer_ctx.type_work();
        assert!(work > inferred_work);
        assert_eq!(compiler.imported_programs.len(), n + 1);
        assert_eq!(
            compiler
                .imported_programs
                .values()
                .filter(|cached| cached.codegen_interface.is_some())
                .count(),
            n + 1
        );
        assert_eq!(compiler.global_names.len(), n + 1);
        assert!(compiler.codegen_source_id.is_none());
        if let Some(before) = previous {
            assert!(work > before && work < before * 3);
        }
        eprintln!(
            "untimed_interface_growth n={n} type_work={inferred_work} total_interface_work={work} globals={}",
            compiler.global_names.len()
        );
        previous = Some(work);
    }
}

#[cfg(feature = "loader-embedded")]
const GREET: &str = "structure Greet = struct val hello = 42 end";

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_named_import_resolves_without_a_lockfile() {
    let program = parse_program("import Pkg.Greet\nval x = Greet.hello");
    Compiler::compile_embedded(program, embedded(GREET, None)).unwrap_or_else(|e| panic!("{e:?}"));
}

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_module_with_a_wrong_hash_is_refused() {
    let program = parse_program("import Pkg.Greet\nval x = Greet.hello");
    let wrong = format!("blake3:{}", "0".repeat(64));
    let err = Compiler::compile_embedded(program, embedded(GREET, Some(&wrong)))
        .expect_err("a tampered module must not compile");
    assert!(
        format!("{err:?}").contains("failed BLAKE3 verification"),
        "{err:?}"
    );
}

#[cfg(feature = "loader-embedded")]
#[test]
fn named_import_not_embedded_is_refused() {
    let program = parse_program("import Pkg.Other\nval x = 1");
    let err = Compiler::compile_embedded(program, embedded(GREET, None))
        .expect_err("only embedded modules resolve");
    assert!(
        format!("{err:?}").contains("not embedded in this artifact"),
        "{err:?}"
    );
}

#[cfg(feature = "loader-embedded")]
#[test]
fn project_inventory_captures_the_diamond_not_the_lock_or_unused_files() {
    let root = unique_temp_dir("inventory");
    let entry = root.join("main.hml");
    let script = "import Proj.Net.Client
import Proj.Shared
val n = Client.n + Shared.n";
    write_file(&entry, script);
    write_file(
        &root.join("hiko.toml"),
        "[project]
name = 'p'",
    );
    write_file(&root.join("hiko.lock.toml"), "not a lock");
    let shared = "import Pkg.Greet
structure Shared = struct val n = Greet.hello end";
    write_file(&root.join("src/Shared.hml"), shared);
    write_file(
        &root.join("src/Net/Client.hml"),
        "import Proj.Shared
structure Client = struct val n = Shared.n end",
    );
    write_file(&root.join("src/Unused.hml"), "!!!");
    let records =
        Compiler::project_inventory(parse_program(script), &entry, embedded(GREET, None)).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(
        records
            .iter()
            .map(|m| m.import_name.as_str())
            .collect::<Vec<_>>(),
        ["Proj.Net.Client", "Proj.Shared"]
    );
    assert_eq!(records[1].source, shared);
    assert_eq!(records[1].blake3, blake3_hex(shared.as_bytes()));
}

#[cfg(feature = "loader-embedded")]
#[test]
fn project_inventory_counts_distinct_sources_not_edges_or_digests() {
    let root = unique_temp_dir("inventory-counts");
    write_file(&root.join("hiko.toml"), "[project]\nname = 'app'");
    let entry = root.join("main.hml");
    let source = "val _ = 1";
    for count in [1, 2, 4] {
        let mut script = String::new();
        for i in 0..count {
            write_file(&root.join(format!("src/Item{i}.hml")), source);
            script.push_str(&format!("import Proj.Item{i}\nimport Proj.Item{i}\n"));
        }
        write_file(&entry, &script);
        let records =
            Compiler::project_inventory(parse_program(&script), &entry, embedded(GREET, None))
                .unwrap();
        assert_eq!(records.len(), count);
        assert_eq!(
            records.iter().map(|m| m.source.len()).sum::<usize>(),
            count * source.len()
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "loader-embedded")]
#[test]
fn project_inventory_preserves_entry_and_path_checks() {
    let root = unique_temp_dir("inventory-cycle");
    let entry = root.join("src/Main.hml");
    let check = |script: &str, expected: &str| {
        write_file(&entry, script);
        let err = Compiler::project_inventory(parse_program(script), &entry, embedded(GREET, None))
            .unwrap_err();
        assert!(format!("{err:?}").contains(expected), "{err:?}");
    };
    check("import Proj.Main", "requires an owning package");
    write_file(
        &root.join("hiko.toml"),
        "[project]
name = 'p'",
    );
    check("import Proj.Main", "circular import");
    check("import Proj.MAIN", "exact spelling");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&entry, root.join("src/Linked.hml")).unwrap();
        check("import Proj.Linked", "symlink");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_project_checks_names_pins_and_missing_sources_before_use() {
    let good = project_record("Proj.Shared", GREET);
    for (records, expected) in [
        (vec![good, good], "duplicate embedded"),
        (
            vec![EmbeddedProjectModule {
                import_name: "Pkg.Shared",
                ..good
            }],
            "invalid embedded",
        ),
        (
            vec![EmbeddedProjectModule {
                import_name: "Proj...Shared",
                ..good
            }],
            "invalid embedded",
        ),
        (
            vec![EmbeddedProjectModule { source: "", ..good }],
            "failed BLAKE3",
        ),
        (vec![], "missing embedded project module"),
        (
            vec![project_record("Proj.Shared", "import __Builtin.String")],
            "cannot import",
        ),
    ] {
        let err = replay("import Proj.Shared", records, GREET).unwrap_err();
        assert!(format!("{err:?}").contains(expected), "{err:?}");
    }
}

#[cfg(feature = "loader-embedded")]
fn project_record(import_name: &'static str, source: &'static str) -> EmbeddedProjectModule {
    EmbeddedProjectModule {
        import_name,
        source,
        blake3: leak(blake3_hex(source.as_bytes())),
    }
}

#[cfg(feature = "loader-embedded")]
fn replay(
    script: &str,
    records: Vec<EmbeddedProjectModule>,
    locked: &str,
) -> Result<(), CompileError> {
    Compiler::compile_embedded_script(
        parse_program(script),
        embedded(locked, None),
        &EmbeddedProject {
            modules: Box::leak(records.into_boxed_slice()),
        },
    )
    .map(|_| ())
}

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_project_shares_types_only_within_its_own_namespace() {
    let shared = project_record(
        "Proj.Shared",
        "structure Shared = struct datatype Ticket = Ticket of Int end",
    );
    let client = project_record(
        "Proj.Net.Client",
        "import Proj.Shared
structure Client = struct val ticket = Shared.Ticket 42 end",
    );
    replay(
        "import Proj.Net.Client
import Proj.Shared (type Ticket)
val t : Ticket = Client.ticket",
        vec![shared, client],
        GREET,
    )
    .unwrap();
    // Proj inside a locked source must refer to Pkg, never the script.
    let err = replay("import Pkg.Greet", vec![shared], "import Proj.Shared").unwrap_err();
    assert!(format!("{err:?}").contains("Pkg.Shared"), "{err:?}");
    let same = "structure Greet = struct datatype T = Mk of Int val t = Mk 1 end";
    let err = replay(
        "import Proj.Greet (type T)
import Pkg.Greet
val t : T = Greet.t",
        vec![project_record("Proj.Greet", same)],
        same,
    )
    .unwrap_err();
    assert!(matches!(err, CompileError::Type(_)), "{err:?}");
}

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_program_cannot_reach_project_modules() {
    let program = parse_program("import Proj.Helper\nval y = 1");
    let err = Compiler::compile_embedded(program, embedded(GREET, None))
        .expect_err("a sealed artifact has no project modules");
    assert!(
        format!("{err:?}").contains("does not embed project modules"),
        "{err:?}"
    );
}

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_module_cannot_use_local_files() {
    let module = "use \"./x.hml\"\nstructure Greet = struct val hello = 1 end";
    let program = parse_program("import Pkg.Greet\nval x = Greet.hello");
    let err = Compiler::compile_embedded(program, embedded(module, None))
        .expect_err("a locked module may not use files");
    assert!(
        format!("{err:?}").contains("not allowed in a remote module"),
        "{err:?}"
    );
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn locked_module_sources_reads_every_locked_module_verified() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let options = ModuleLoaderOptions {
        cache_dir: Some(unique_temp_dir("locked-sources")),
        local_package_root: Some(repo.join("libraries")),
        ..Default::default()
    };
    let sources = Compiler::locked_module_sources(&repo.join("hiko.toml"), options)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let option = sources
        .iter()
        .find(|m| m.import_name == "Std.Option")
        .expect("Std.Option is locked");
    let on_disk =
        std::fs::read_to_string(repo.join("libraries/Std-v0.1.0/modules/Option.hml")).unwrap();
    assert_eq!(option.source, on_disk);
    assert_eq!(
        normalize_blake3(&option.blake3),
        blake3_hex(on_disk.as_bytes())
    );
    let names: Vec<_> = sources.iter().map(|m| m.import_name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn an_imported_project_module_decides_its_own_operators() {
    // `dbl`'s `+` is decided by nothing in M.hml, so the module is
    // rejected wherever it is imported; the importer's call site must not
    // decide it, or the cached module's type would depend on where it
    // was first used.
    let dir = unique_temp_dir("proj-module-operators");
    write_file(&dir.join("hiko.toml"), "[project]\nname = 'ops'\n");
    write_file(
        &dir.join("src/M.hml"),
        "structure M = struct fun dbl x = x + x end\n",
    );
    write_file(&dir.join("main.hml"), "import Proj.M\nval y = M.dbl 21\n");
    let err = compile_path(&dir.join("main.hml")).expect_err("M.hml leaves + undecided");
    assert!(
        format!("{err:?}").contains("cannot tell whether"),
        "{err:?}"
    );
    write_file(
        &dir.join("src/M.hml"),
        "structure M = struct fun dbl (x : Int) = x + x end\n",
    );
    compile_path(&dir.join("main.hml")).unwrap_or_else(|e| panic!("{e:?}"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn toml_error_text_gives_the_position_and_no_source_line() {
    let source = "a = 1\né = 2\nexport TOKEN=value\n";
    let error = toml::from_str::<toml::Table>(source).unwrap_err();
    assert_eq!(
        toml_error_text(&error, source),
        "line 2, column 1: invalid key"
    );
    let source = "a = 1\nexport TOKEN=value\n";
    let error = toml::from_str::<toml::Table>(source).unwrap_err();
    assert_eq!(
        toml_error_text(&error, source),
        "line 2, column 8: expected `.`, `=`"
    );
}

#[test]
fn a_lockfile_that_leaves_the_manifest_directory_is_rejected() {
    let dir = unique_temp_dir("lockfile-bound");
    let project = dir.join("project");
    write_file(&project.join("hiko.toml"), "");
    let manifest = project.join("hiko.toml");
    let outside = dir.join("outside.toml");
    write_file(&outside, "");
    let inputs = [
        "../x",
        "new/../../planted",
        "new/../inside.toml",
        outside.to_str().unwrap(),
    ];
    for lockfile in inputs {
        assert_eq!(
            bounded_lockfile_path(&manifest, Some(lockfile)).unwrap_err(),
            format!(
                "project manifest '{}' sets lockfile to '{lockfile}', which is outside its directory; use a path inside it",
                manifest.display()
            )
        );
    }
}

#[test]
fn a_lockfile_inside_the_manifest_directory_passes_the_bound() {
    let dir = unique_temp_dir("lockfile-inside");
    write_file(&dir.join("hiko.toml"), "");
    std::fs::create_dir(dir.join("sub")).unwrap();
    let manifest = dir.join("hiko.toml");
    let absolute = dir.join("new.toml");
    let inputs = [
        (None, dir.join("hiko.lock.toml")),
        (Some("new/deeper/x.toml"), dir.join("new/deeper/x.toml")),
        (Some("sub/../x.toml"), dir.join("sub/../x.toml")),
        (Some(absolute.to_str().unwrap()), absolute.clone()),
    ];
    for (lockfile, expected) in inputs {
        assert_eq!(
            bounded_lockfile_path(&manifest, lockfile).unwrap(),
            expected
        );
    }
}

#[cfg(unix)]
#[test]
fn a_final_symlink_is_bounded_by_where_it_leads() {
    use std::os::unix::fs::symlink;

    let dir = unique_temp_dir("lockfile-symlink");
    let project = dir.join("project");
    write_file(&project.join("hiko.toml"), "");
    write_file(&project.join("real.toml"), "");
    write_file(&dir.join("outside.toml"), "");
    let manifest = project.join("hiko.toml");
    symlink("../outside.toml", project.join("hiko.lock.toml")).unwrap();
    symlink("../missing.toml", project.join("dangling.toml")).unwrap();
    symlink("real.toml", project.join("inside.toml")).unwrap();

    assert!(bounded_lockfile_path(&manifest, None).is_err());
    let dangling = bounded_lockfile_path(&manifest, Some("dangling.toml")).unwrap_err();
    assert!(dangling.contains("cannot be resolved"), "got: {dangling}");
    assert!(dangling.contains("fix or remove it"), "got: {dangling}");
    assert!(!dangling.contains("outside"), "got: {dangling}");
    assert!(bounded_lockfile_path(&manifest, Some("inside.toml")).is_ok());
}

fn unique_temp_dir(label: &str) -> PathBuf {
    // The clock alone collides across parallel tests; the counter alone
    // repeats across runs that reuse a pid.
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hiko-compile-{label}-{}-{nanos}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("mkdir parents");
    }
    std::fs::write(path, contents).expect("write file");
}

#[cfg(feature = "loader-integrity-blake3")]
fn write_project_manifest(project_dir: &Path) {
    write_file(
        &project_dir.join("hiko.toml"),
        "[defaults]\nlockfile = \"hiko.lock.toml\"\n",
    );
}

#[cfg(feature = "loader-integrity-blake3")]
fn write_project_manifest_with_dependency(
    project_dir: &Path,
    package: &str,
    version: &str,
    registry_url: &str,
) {
    write_file(
        &project_dir.join("hiko.toml"),
        &format!(
            "[defaults]\nlockfile = \"hiko.lock.toml\"\n\n[registries.local]\nurl = \"{registry_url}\"\n\n[dependencies]\n{package} = {{ version = \"{version}\", registry = \"local\" }}\n"
        ),
    );
}

/// Per-test module cache next to the entry file, so tests never touch
/// the user's `~/.hiko/lib-cache`.
fn test_cache_dir(entry_path: &Path) -> PathBuf {
    entry_path
        .parent()
        .expect("entry file has a parent directory")
        .join(".test-lib-cache")
}

#[cfg(feature = "loader-integrity-blake3")]
fn cached_module_path(entry_path: &Path, url: &str, hash: &str) -> PathBuf {
    module_cache_path(&test_cache_dir(entry_path), url, hash)
}

fn compile_path(
    path: &Path,
) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
    let source = std::fs::read_to_string(path).expect("read source");
    let options = ModuleLoaderOptions {
        cache_dir: Some(test_cache_dir(path)),
        local_package_root: None,
        ..Default::default()
    };
    Compiler::compile_file_with_options(parse_program(&source), path, options)
}

#[test]
fn compile_fuses_local_and_field_reads() {
    let program = parse_program("val (a, b) = (1, 2)\n");
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let ops = compiled.main.ops();
    assert!(ops.contains(&Op::GetLocalField0), "{ops:?}");
    assert!(ops.contains(&Op::GetLocalField1), "{ops:?}");
    assert!(!ops.contains(&Op::GetField0), "{ops:?}");
}

#[test]
fn compile_emits_make_cons_for_cons_expression() {
    let program = parse_program("val xs = 1 :: []\n");
    let (compiled, _) = Compiler::compile(program).expect("compile");
    assert!(compiled.main.ops().contains(&Op::MakeCons));
}

/// First instruction of the function named `name`.
fn first_op_of(compiled: &CompiledProgram, name: &str) -> Op {
    let proto = compiled
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no function named {name}"));
    Op::try_from(proto.chunk.code[0]).expect("valid opcode")
}

#[test]
fn local_fun_closure_kind_depends_on_recursion() {
    let (compiled, _) = Compiler::compile(parse_program(
            "fun rec_one n = let fun go 0 = 0 | go k = go (k - 1) in go n end\n\
             fun rec_two n = let fun ev 0 = true | ev k = od (k - 1)\n\
                                 and od 0 = false | od k = ev (k - 1) in ev n end\n\
             fun plain n = let fun inc k = k + n in inc 1 end\n\
             fun later n = let fun a k = k + 1\n\
                               fun b k = a (a k) in b n end\n\
             fun nested n = let fun go k = if k = 0 then 0 else (fn () => go (k - 1)) () in go n end\n",
        ))
        .expect("compile");
    // `go` only calls itself, with `TailCallSelf`, so it does not need
    // to capture itself.
    assert_eq!(first_op_of(&compiled, "rec_one"), Op::MakeClosure);
    let go = compiled
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("go") && f.chunk.ops().contains(&Op::TailCallSelf));
    assert!(go.is_some(), "rec_one's go calls itself with TailCallSelf");
    // Mutual recursion, and a self-reference from a nested `fn`, still
    // capture the group.
    assert_eq!(first_op_of(&compiled, "rec_two"), Op::MakeRecClosures);
    assert_eq!(first_op_of(&compiled, "nested"), Op::MakeRecClosures);
    // No member refers to its own group: plain closures, as before.
    assert_eq!(first_op_of(&compiled, "plain"), Op::MakeClosure);
    assert_eq!(first_op_of(&compiled, "later"), Op::MakeClosure);
}

#[test]
fn exported_functions_capture_private_values() {
    let (compiled, _) = Compiler::compile(parse_program(
        "local val y = 9 in fun h () = y end val result = h ()",
    ))
    .expect("valid exported closure");
    let h = compiled
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("h"))
        .unwrap();
    assert_eq!(h.n_captures, 1);
    assert!(!compiled.main.ops().contains(&Op::CallDirect));
}

#[test]
fn exported_capture_analysis_respects_lexical_binders() {
    let (compiled, _) = Compiler::compile(parse_program(
        "local val y = 9 in
                 fun parameter (y : Int) = y + 1
                 fun tuple (y : Int, z : Int) = y + z
                 fun binding () = let val y = 12 in y end
                 fun pattern n = case n of y => y + 1
                 fun checked n = case n of y in Positive => y + 1 | _ => 0
                 fun recursive () = let fun y (n : Int) = if n = 0 then 0 else y (n - 1) in y 3 end
                 fun inner_local () = let local val y = 12 in val y = 13 end in y end
                 fun capture () = fn () => y
                 fun capture_before_shadow () = let val old = y val y = 12 in old + y end
             end",
    ))
    .unwrap();
    for name in [
        "parameter",
        "tuple",
        "binding",
        "pattern",
        "checked",
        "recursive",
        "inner_local",
    ] {
        let proto = compiled
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(proto.n_captures, 0, "{name}");
    }
    for name in ["capture", "capture_before_shadow"] {
        let proto = compiled
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(proto.n_captures, 1, "{name}");
    }
    assert!(
        compiled
            .functions
            .iter()
            .any(|f| f.name.as_deref() == Some("tuple") && f.arity == 2),
        "shadowed private tuple parameter still gets a flat entry"
    );
}

#[test]
fn exported_private_names_do_not_escape_type_inference() {
    for source in [
        "local val secret = 9 in fun read () = secret end val leaked = secret",
        "fun read () = let local val secret = 9 in val public = secret end in secret end",
    ] {
        let error = Compiler::compile(parse_program(source)).unwrap_err();
        assert!(format!("{error:?}").contains("secret"), "{error:?}");
    }
}

/// Long chains and deep nesting must end in a parse error or a compiled
/// program, never a stack overflow, on a thread with the 8 MiB stack a
/// main thread gets (`hiko check` runs there).
#[test]
fn deep_and_long_sources_do_not_overflow_the_stack() {
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(|| {
            let parse_error = |src: &str| {
                let tokens = Lexer::new(src, 0).tokenize().expect("lex");
                Parser::new(tokens).parse_program().unwrap_err().message
            };
            let n = 5_000;
            for src in [
                format!("val x = 1{}", " + 1".repeat(n)),
                format!("val x = {}[]", "1 :: ".repeat(n)),
                format!("fun f x = x\nval x = 1{}", " |> f".repeat(n)),
                format!("val x = \"a\"{}", " ^ \"a\"".repeat(n)),
                format!("val x = true{}", " andalso true".repeat(n)),
                format!("fun f x = f\nval x = f{}", " 1".repeat(n)),
                format!("fun f ({}[]) = 1", "x :: ".repeat(n)),
                format!("fun f [{}_] = 1", "_, ".repeat(n)),
                format!("val f : Int{} = 1", " -> Int".repeat(n)),
                format!("val xs : {}Int{} = []", "List(".repeat(n), ")".repeat(n)),
                format!("val x = r{}", ".field".repeat(n)),
                format!("val x = {}1{}", "{field = ".repeat(n), "}".repeat(n)),
            ] {
                assert_eq!(parse_error(&src), "nesting limit exceeded");
            }

            // List literals stay flat, so a long one is fine.
            let src = format!("val xs = [{}1]", "1, ".repeat(50_000));
            Compiler::compile(parse_program(&src)).expect("compile long list literal");

            // Just under the limit, every pass still fits the stack.
            let m = 250;
            for src in [
                format!("val x = 1{}", " + 1".repeat(m)),
                format!("val x = {}[]", "1 :: ".repeat(m)),
                format!("fun f x = x\nval x = 1{}", " |> f".repeat(m)),
                format!("val x = \"a\"{}", " ^ \"a\"".repeat(m)),
                format!("val x = true{}", " andalso true".repeat(m)),
                format!("val x = {}1{}", "(".repeat(m), ")".repeat(m)),
                format!("val x = {}1", "fn x => ".repeat(m)),
                format!("val x = {}1", "if true then 1 else ".repeat(m)),
                format!("val x = {}1", "case 1 of _ => ".repeat(m)),
                format!(
                    "val x = {}1{}",
                    "let val y = 1 in ".repeat(m),
                    " end".repeat(m)
                ),
                format!("val x = {}1{}", "[".repeat(m), "]".repeat(m)),
                format!("val x = {}1{}", "{field = ".repeat(m), "}".repeat(m)),
                format!("val xs : {}Int{} = []", "List(".repeat(m), ")".repeat(m)),
                format!("val f : (Int{}) -> Int = fn _ => 1", " -> Int".repeat(m)),
            ] {
                Compiler::compile(parse_program(&src))
                    .unwrap_or_else(|e| panic!("{src:.40}...: {e:?}"));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(feature = "builtin-stdio")]
#[test]
fn list_literal_compiles_like_the_cons_chain_it_stands_for() {
    let code = |src: &str| {
        let (compiled, _) =
            Compiler::compile_with_internal_builtins(parse_program(src), Default::default())
                .expect("compile");
        compiled.main.code.clone()
    };
    assert_eq!(
        code(
            "import __Builtin.Stdio\nval xs = [BuiltinStdio.print \"a\", BuiltinStdio.print \"b\", BuiltinStdio.print \"c\"]\n"
        ),
        code(
            "import __Builtin.Stdio\nval xs = BuiltinStdio.print \"a\" :: BuiltinStdio.print \"b\" :: BuiltinStdio.print \"c\" :: []\n"
        )
    );
}

#[test]
fn compile_direct_calls_only_unshadowed_global_functions() {
    let program = parse_program(
        "fun g x = x + 1\nval a = g 1\nfun h g = g 10\nval g = fn x => x * 2\nval b = g 2\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let h = compiled
        .functions
        .iter()
        .find(|proto| proto.name.as_deref() == Some("h"))
        .expect("function proto");
    // `a = g 1` calls the global function directly ...
    assert_eq!(
        compiled
            .main
            .ops()
            .iter()
            .filter(|&&op| op == Op::CallDirect)
            .count(),
        1,
        "expected exactly one CallDirect in main (for `g 1`, not `g 2`)"
    );
    // ... but the parameter `g` inside `h` shadows it.
    assert!(!h.chunk.ops().contains(&Op::CallDirect));
}

fn proto<'a>(compiled: &'a CompiledProgram, name: &str) -> &'a FunctionProto {
    compiled
        .functions
        .iter()
        .find(|proto| proto.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no function {name}"))
}

/// A top-level function's calls to itself, and between members of its
/// `fun ... and ...` group, are direct.
#[test]
fn compile_recursive_top_level_calls_directly() {
    let program = parse_program(
        "fun fact n = if n = 0 then 1 else n * fact (n - 1)\n\
             fun loop (n, acc) = if n = 0 then acc else loop (n - 1, acc + 1)\n\
             fun even n = if n = 0 then true else odd (n - 1)\n\
             and odd n = if n = 0 then false else even (n - 1)\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    assert!(
        proto(&compiled, "fact")
            .chunk
            .ops()
            .contains(&Op::CallDirect)
    );
    assert!(
        proto(&compiled, "loop")
            .chunk
            .ops()
            .contains(&Op::TailCallDirect)
    );
    for name in ["even", "odd"] {
        let ops = proto(&compiled, name).chunk.ops();
        assert!(ops.contains(&Op::TailCallDirect), "{name}");
        assert!(!ops.contains(&Op::GetGlobal), "{name}");
    }
}

/// A function that takes one tuple gets a flat entry with a parameter
/// per component; written-out tuple arguments call it without building
/// a tuple, and the ordinary entry takes the tuple apart.
#[test]
fn compile_tuple_parameter_functions_flat() {
    let program = parse_program(
        "fun ack (m, n) = if m = 0 then n + 1 else if n = 0 then ack (m - 1, 1) else ack (m - 1, ack (m, n - 1))\n\
             val r = ack (2, 3)\n\
             val p = (2, 3)\n\
             val s = ack p\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let protos: Vec<_> = compiled
        .functions
        .iter()
        .filter(|proto| proto.name.as_deref() == Some("ack"))
        .collect();
    let flat = protos.iter().find(|p| p.arity == 2).expect("flat entry");
    let wrapper = protos.iter().find(|p| p.arity == 1).expect("wrapper");
    let flat_ops = flat.chunk.ops();
    assert!(!flat_ops.contains(&Op::MakeTuple));
    assert!(flat_ops.contains(&Op::CallDirect) && flat_ops.contains(&Op::TailCallDirect));
    assert!(wrapper.chunk.ops().contains(&Op::TailCallDirect));
    // `ack (2, 3)` is flat and `ack p` goes through the wrapper, so the
    // only tuple main builds is `p`.
    let main = compiled.main.ops();
    let count = |op| main.iter().filter(|&&o| o == op).count();
    assert_eq!(count(Op::MakeTuple), 1);
    assert_eq!(count(Op::CallDirect), 2);
}

/// A curried function also gets a flat entry. Calls that supply every
/// argument use it without building closures; partial and
/// over-saturated calls keep the ordinary curried entry.
#[test]
fn compile_saturated_curried_calls_flat() {
    let program = parse_program(
        "fun add (a : Int) b c = a + b + c\n\
             fun pow b e = if e = 0 then 1 else b * pow b (e - 1)\n\
             fun k (a : Int) b = fn c => a + b + c\n\
             val r = add 1 2 3\n\
             val q = (add 1 2) 3\n\
             val p = add 1\n\
             val o = k 1 2 3\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let entries = |name: &str| -> Vec<&FunctionProto> {
        compiled
            .functions
            .iter()
            .filter(|proto| proto.name.as_deref() == Some(name))
            .collect()
    };
    let flat = |name: &str, arity| {
        *entries(name)
            .iter()
            .find(|p| usize::from(p.arity) == arity)
            .unwrap_or_else(|| panic!("no {arity}-argument entry of {name}"))
    };
    let add = flat("add", 3);
    assert!(!add.chunk.ops().contains(&Op::MakeClosure));
    // The recursive call inside the flat entry is flat too.
    let pow_ops = flat("pow", 2).chunk.ops();
    assert!(pow_ops.contains(&Op::CallDirect) && !pow_ops.contains(&Op::Call));
    flat("k", 2);
    let main = compiled.main.ops();
    let count = |op| main.iter().filter(|&&o| o == op).count();
    // add 1 2 3, (add 1 2) 3 and k 1 2 are flat; add 1 is a direct call
    // of the ordinary entry; applying k's result to 3 is a closure call.
    assert_eq!(count(Op::CallDirect), 4);
    assert_eq!(count(Op::Call), 1);
}

/// `val x = f` keeps `f`'s direct and flat entries; a later rebinding of
/// `f` does not change what `x` holds.
#[test]
fn compile_val_alias_keeps_direct_calls() {
    let program = parse_program(
        "fun add (a : Int) b = a + b\n\
             fun pair (a : Int, b) = a + b\n\
             val plus = add\n\
             val both = (pair)\n\
             val typed = (add : Int -> Int -> Int)\n\
             val (pinned : Int -> Int -> Int) = add\n\
             fun add (a : Int) b = a - b\n\
             val r = plus 1 2\n\
             val s = both (3, 4)\n\
             val t = typed 5 6\n\
             val u = pinned 7 8\n\
             val v = (pair) (9, 10)\n\
             val w = (plus : Int -> Int -> Int) 11 12\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let main = compiled.main.ops();
    let count = |op| main.iter().filter(|&&o| o == op).count();
    assert_eq!(count(Op::CallDirect), 6);
    assert_eq!(count(Op::Call), 0);
    assert_eq!(count(Op::MakeTuple), 0);
}

/// A structure's public names under `:>` keep the flat entries.
#[test]
fn compile_opaque_exports_keep_flat_entries() {
    let program = parse_program(
        "signature ADD = sig\n\
               val add : Int -> Int -> Int\n\
             end\n\
             structure Add :> ADD = struct\n\
               fun add (a : Int) b = a + b\n\
             end\n\
             val r = Add.add 1 2\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let main = compiled.main.ops();
    let count = |op| main.iter().filter(|&&o| o == op).count();
    assert_eq!(count(Op::CallDirect), 1);
    assert_eq!(count(Op::Call), 0);
}

/// A body that rebinds the name stops the direct calls: the inner `fact`
/// is a parameter.
#[test]
fn compile_recursive_call_respects_shadowing() {
    let program = parse_program("fun fact fact = fact 1\n");
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let ops = proto(&compiled, "fact").chunk.ops();
    assert!(!ops.contains(&Op::CallDirect) && !ops.contains(&Op::TailCallDirect));
}

#[test]
fn compile_deduplicates_constants_per_chunk() {
    let program = parse_program("val x = 1\nval y = x + x + 1\nval s = \"x\"\n");
    let (compiled, _) = Compiler::compile(program).expect("compile");
    // Int 1 and the string "x". Global names are in the global table,
    // not the constant pool.
    assert_eq!(compiled.main.constants.len(), 2);
    let globals: Vec<&str> = compiled.globals.iter().map(|g| &**g).collect();
    assert_eq!(globals, ["x", "y", "s"]);
}

#[test]
fn compile_bool_pattern_branches_without_generic_eq() {
    let program = parse_program("fun f b = case b of true => 1 | false => 0\n");
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let proto = compiled
        .functions
        .iter()
        .find(|proto| proto.name.as_deref() == Some("f"))
        .expect("function proto");
    assert!(!proto.chunk.ops().contains(&Op::Eq));
    assert!(proto.chunk.ops().contains(&Op::Not));
}

#[test]
fn range_literals_exclude_folded_arithmetic_in_entry_and_imports() {
    let prefix = "type Octet = Int range 0 .. 255 val x : Octet = ";
    for expr in ["2 + 1", "~ ~3", "~ (1 - 4)", "1 + 1 + 1"] {
        assert_eq!(
            compile_error(&format!("{prefix}{expr}")),
            "Int does not fit Octet (0 .. 255)"
        );
    }
    Compiler::compile(parse_program("type T = Int range ~3 .. ~1 val x : T = ~3")).unwrap();
    let dir = unique_temp_dir("proj-range-literals");
    write_file(&dir.join("hiko.toml"), "[project]\nname = 'ranges'\n");
    let entry = dir.join("main.hml");
    write_file(&entry, "import Proj.M val y = M.checked 255");
    let module = dir.join("src/M.hml");
    write_file(&module, &format!("structure M = struct {prefix}2 + 1 end"));
    let CompileError::Type(err) = compile_path(&entry).unwrap_err() else {
        panic!("expected a range error in the imported module");
    };
    assert_eq!(err.message, "Int does not fit M.Octet (0 .. 255)");
    let source = std::fs::read_to_string(&module).unwrap();
    assert_eq!(
        &source[err.span.start as usize..err.span.end as usize],
        "2 + 1"
    );
    write_file(
        &module,
        &format!(
            "structure M = struct {prefix}3
        fun checked n = case n of b in Octet => b | _ => x end"
        ),
    );
    compile_path(&entry).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_range_pattern_checks_both_bounds_on_one_scrutinee() {
    let (compiled, _) = Compiler::compile(parse_program(
        "type Window = Int range ~3 .. 5
         fun next (n : Int) = n + 1
         fun f n = case next n of y in Window => y + 1 | bad => bad",
    ))
    .expect("compile");
    let proto = compiled
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("f"))
        .expect("function proto");
    let ops = proto.chunk.ops();
    for op in [Op::CallDirect, Op::JumpIfNotGeInt, Op::JumpIfNotLeInt] {
        assert_eq!(ops.iter().filter(|&&o| o == op).count(), 1, "{ops:?}");
    }
    for bound in [-3, 5] {
        assert!(
            proto
                .chunk
                .constants
                .iter()
                .any(|c| matches!(c, Constant::Int(n) if *n == bound))
        );
    }
}

#[test]
fn compile_constructor_patterns_test_tags_with_one_jump() {
    let program = parse_program(
        "datatype T = A | B of Int\n\
             fun f x = case x of A => 0 | B n => n\n\
             fun len xs = case xs of [] => 0 | _ :: rest => 1 + len rest\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    for name in ["f", "len"] {
        let proto = compiled
            .functions
            .iter()
            .find(|proto| proto.name.as_deref() == Some(name))
            .expect("function proto");
        let ops = proto.chunk.ops();
        // The tag test reads the scrutinee's local directly.
        assert!(ops.contains(&Op::JumpIfLocalNotTag), "{name}: {ops:?}");
        assert!(!ops.contains(&Op::JumpIfNotTag), "{name}: {ops:?}");
        assert!(!ops.contains(&Op::Eq), "{name}");
    }
}

#[test]
fn compile_conditions_use_compare_and_branch() {
    let program = parse_program(
        "fun lt n = if n < 2 then 1 else 2\n\
             fun ge n = if n >= 2 then 1 else 2\n\
             fun eq n = if n = 0 then 1 else 2\n\
             fun ne n = if n <> 0 then 1 else 2\n\
             fun lit n = case n of 0 => 1 | _ => 2\n\
             fun flt (x : Float) = if x < 1.0 then 1 else 2\n",
    );
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let ops = |name: &str| {
        compiled
            .functions
            .iter()
            .find(|proto| proto.name.as_deref() == Some(name))
            .expect("function proto")
            .chunk
            .ops()
    };
    for (name, fused, unfused) in [
        ("lt", Op::JumpIfNotLtInt, Op::LtInt),
        ("ge", Op::JumpIfNotGeInt, Op::GeInt),
        ("eq", Op::JumpIfNotEq, Op::Eq),
        ("ne", Op::JumpIfEq, Op::Ne),
        ("lit", Op::JumpIfNotEq, Op::Eq),
    ] {
        let ops = ops(name);
        assert!(ops.contains(&fused), "{name}: {ops:?}");
        assert!(!ops.contains(&unfused), "{name}: {ops:?}");
        assert!(!ops.contains(&Op::JumpIfFalse), "{name}: {ops:?}");
    }
    // Float comparisons keep the compare and the jump.
    let ops = ops("flt");
    assert!(ops.contains(&Op::LtFloat), "{ops:?}");
    assert!(ops.contains(&Op::JumpIfFalse), "{ops:?}");
}

#[test]
fn compile_records_max_locals_after_scope_cleanup() {
    let program = parse_program("fun f x = let val y = x in y end\nval answer = f 1\n");
    let (compiled, _) = Compiler::compile(program).expect("compile");
    let proto = compiled
        .functions
        .iter()
        .find(|proto| proto.name.as_deref() == Some("f"))
        .expect("function proto");
    assert_eq!(proto.n_locals, 2);
}

#[cfg(feature = "builtin-path")]
#[test]
fn ownerless_builtin_access_is_per_compile_only() {
    let source = "import __Builtin.Path\nval joined = BuiltinPath.join (\"alpha\", \"beta\")";
    Compiler::compile_with_internal_builtins(parse_program(source), Default::default()).unwrap();
    assert!(compile_error(source).contains("cannot import"));
}

#[test]
fn cli_and_generated_main_never_opt_in_to_internal_imports() {
    fn scan(dir: &Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let source = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !source.contains("compile_with_internal_builtins"),
                    "{path:?}"
                );
            }
        }
    }
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../hiko-cli/src"));
    assert!(
        !include_str!("../../../hiko-vm/src/config.rs")
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap()
            .contains("compile_with_internal_builtins")
    );
}

#[test]
fn builtin_imports_suggest_public_modules_before_checking_features() {
    for (leaf, replacement) in [
        ("String", "`Std.String`"),
        ("SystemExit", "`Std.System`"),
        ("Numeric", "`Std.Int32`, `Std.Word32`, `Std.Float32`"),
        (
            "Hash",
            "`Hash.Blake3` and declare the `Hash` dependency in hiko.toml",
        ),
        (
            "Http",
            "`Http.Client` and declare the `Http` dependency in hiko.toml",
        ),
    ] {
        for suffix in ["", " (x)"] {
            let message = compile_error(&format!("import __Builtin.{leaf}{suffix}"));
            assert_eq!(
                message,
                format!(
                    "`entry module` cannot import `__Builtin.{leaf}`: only Std, or Hash and Http for their own module, may; import {replacement}"
                )
            );
        }
    }
}

#[test]
fn extensions_cannot_borrow_a_locked_name_or_the_entry_opt_in() {
    for source in [
        "import __Builtin.String",
        "import __Builtin.String (length)",
    ] {
        let options = ModuleLoaderOptions {
            extensions: ExtensionSurface {
                modules: vec![("Std.Fake", source)],
                ..Default::default()
            },
            ..Default::default()
        };
        let error =
            Compiler::compile_with_internal_builtins(parse_program("import Std.Fake"), options)
                .unwrap_err();
        assert!(
            matches!(error, CompileError::Codegen(ref m) if m.contains("`Std.Fake` cannot import")),
            "{error:?}"
        );
    }
}

#[cfg(feature = "loader-embedded")]
#[test]
fn embedded_owners_never_inherit_the_entry_opt_in() {
    for source in [
        "import __Builtin.String",
        "import __Builtin.String (length)",
    ] {
        let err = Compiler::compile_with_internal_builtins(
            parse_program("import Pkg.Greet"),
            embedded(source, None),
        )
        .unwrap_err();
        assert!(
            matches!(err, CompileError::Codegen(ref m) if m.contains("`Pkg.Greet` cannot import")),
            "{err:?}"
        );
        assert!(matches!(
            Compiler::compile_embedded(parse_program(source), embedded(GREET, None)),
            Err(CompileError::Type(_))
        ));
    }
}

fn raw_type_error(source: &str) -> String {
    match Compiler::compile_with_internal_builtins(parse_program(source), Default::default()) {
        Err(CompileError::Type(error)) => error.message,
        other => panic!("expected a type error, got {other:?}"),
    }
}

#[cfg(feature = "builtin-process")]
#[test]
fn compile_rejects_forged_process_results_before_or_without_import() {
    for (payload, child, use_value) in [
        ("Int", "\"text\"", "n + 1"),
        ("List(Int)", "7", "case n of [] => 0 | x :: _ => x"),
    ] {
        let source = format!(
            "structure BuiltinFiber = struct
                   datatype AwaitResult(a) = Forged of {payload} | Other of a
                 end
                 val result = case await_process_result (spawn (fn () => {child})) of
                     BuiltinFiber.Forged n => {use_value}
                   | BuiltinFiber.Other _ => 0\n"
        );
        for (before, after) in [("", ""), ("import __Builtin.Fiber\n", "")] {
            let msg = raw_type_error(&format!("{before}{source}{after}"));
            assert!(
                msg.contains("runtime-owned type 'BuiltinFiber.AwaitResult'"),
                "{msg}"
            );
        }
    }
    // Copying the embedded source into user code does not grant its authority.
    let source = internal_builtin_module("Fiber").unwrap().source;
    let msg = compile_error(source);
    assert!(
        msg.contains("runtime-owned type 'BuiltinFiber.Error'"),
        "{msg}"
    );
}

#[test]
fn compile_rejects_global_runtime_only_builtins() {
    let cases: &[(&str, &str, &str)] = &[
        #[cfg(feature = "builtin-convert")]
        ("numeric_int32_add", "__Builtin.Numeric", "Std.Int32.add"),
        #[cfg(feature = "builtin-date")]
        ("date_utc_tz", "__Builtin.Date", "Std.Date.utc"),
        #[cfg(feature = "builtin-process")]
        ("await_process_result", "__Builtin.Fiber", "Std.Fiber.join"),
        #[cfg(feature = "builtin-process")]
        ("fiber_await_all", "__Builtin.Fiber", "Std.Fiber.join_all"),
    ];
    for &(name, owner, replacement) in cases {
        for import in [String::new(), format!("import {owner}\n")] {
            let message = raw_type_error(&format!("{import}val stolen = {name}"));
            let (module, _) = replacement.rsplit_once('.').unwrap();
            assert!(message.contains(&format!("import {module}")), "{message}");
            assert!(
                message.contains(replacement.split_once('.').unwrap().1),
                "{message}"
            );
        }
    }
}

#[cfg(feature = "builtin-json")]
#[test]
fn compile_rejects_global_json_converters() {
    for (call, replacement) in [
        ("json_parse \"[]\"", "Json.parse"),
        ("json_to_string (fn (x : Int) => x)", "Json.to_string"),
    ] {
        for import in ["", "import __Builtin.Json\n"] {
            let message = raw_type_error(&format!("{import}val x = {call}"));
            assert!(message.contains("import Std.Json"), "{message}");
            assert!(message.contains(replacement), "{message}");
        }
    }
}

#[cfg(feature = "builtin-json")]
#[test]
fn compile_json_alias_members_are_monomorphic() {
    for source in [
        "val x : Int = BuiltinJson.parse \"[]\"",
        "val s = BuiltinJson.to_string (fn (x : Int) => x)",
    ] {
        let message = raw_type_error(&format!("import __Builtin.Json\n{source}"));
        assert!(message.contains("type mismatch"), "{message}");
    }
}

#[test]
fn compile_rejects_forged_builtin_json_types() {
    for declaration in ["datatype Json = Forged of Int", "type Json = Int"] {
        let message = compile_error(&format!("structure BuiltinJson = struct {declaration} end"));
        assert!(
            message.contains("runtime-owned type 'BuiltinJson.Json'"),
            "{message}"
        );
    }
    for ascription in [":", ":>"] {
        let source = format!(
            "signature S = sig type Json end
                structure BuiltinJson {ascription} S = struct type Json = Int end"
        );
        let message = compile_error(&source);
        assert!(
            message.contains("runtime-owned type 'BuiltinJson.Json'"),
            "{message}"
        );
    }
}

#[cfg(feature = "builtin-convert")]
#[test]
fn compile_does_not_trust_extension_source_named_builtin_numeric() {
    let options = ModuleLoaderOptions {
        extensions: ExtensionSurface {
            modules: vec![(
                "__Builtin.Numeric",
                internal_builtin_module("Numeric").unwrap().source,
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    let error = Compiler::compile_with_options(parse_program("import __Builtin.Numeric"), options)
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("reserved package name '__Builtin'"),
        "{error:?}"
    );
}

#[cfg(feature = "builtin-json")]
#[test]
fn compile_does_not_trust_extension_source_named_builtin_json() {
    for source in [
        internal_builtin_module("Json").unwrap().source,
        "structure BuiltinJson = struct val parse = json_parse end",
    ] {
        let options = ModuleLoaderOptions {
            extensions: ExtensionSurface {
                modules: vec![("__Builtin.Json", source)],
                ..Default::default()
            },
            ..Default::default()
        };
        let error = Compiler::compile_with_options(parse_program("import __Builtin.Json"), options)
            .unwrap_err();
        let message = format!("{error:?}");
        assert!(
            message.contains("reserved package name '__Builtin'"),
            "{message}"
        );
    }
    let options = ModuleLoaderOptions {
        extensions: ExtensionSurface {
            builtins: vec![(
                "json_parse",
                hiko_builtin_meta::BuiltinTypeSignature {
                    vars: &[],
                    ty: "string -> int",
                },
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    let error = Compiler::compile_with_options(parse_program("val x = 1"), options).unwrap_err();
    assert!(
        format!("{error:?}").contains("extension builtin 'json_parse' is already defined"),
        "{error:?}"
    );
}

#[cfg(feature = "builtin-process")]
#[test]
fn bulk_join_signature_preserves_pid_payloads_and_protected_result_type() {
    let source = "import __Builtin.Fiber\n\
            fun bulk (pids : List(Pid(a))) = BuiltinFiber.await_all pids\n\
            val ints : BuiltinFiber.AwaitResult(List(Int)) = bulk [BuiltinFiber.spawn (fn () => 1)]\n\
            val strings : BuiltinFiber.AwaitResult(List(String)) = bulk [BuiltinFiber.spawn (fn () => \"text\")]\n\
            val empty : BuiltinFiber.AwaitResult(List(Int)) = bulk []\n";
    Compiler::compile_with_internal_builtins(parse_program(source), Default::default()).unwrap();
    for source in [
        "import __Builtin.Fiber\nval bad = BuiltinFiber.await_all [BuiltinFiber.spawn (fn () => 1), BuiltinFiber.spawn (fn () => \"text\")]",
        "import __Builtin.Fiber\nval bad : BuiltinFiber.AwaitResult(List(String)) = BuiltinFiber.await_all [BuiltinFiber.spawn (fn () => 1)]",
    ] {
        assert!(
            matches!(
                Compiler::compile_with_internal_builtins(parse_program(source), Default::default()),
                Err(CompileError::Type(_))
            ),
            "mixed/coerced pid payload accepted: {source}"
        );
    }
}

#[cfg(feature = "builtin-process")]
#[test]
fn compile_does_not_trust_extension_source_named_builtin_process() {
    let options = ModuleLoaderOptions {
        extensions: ExtensionSurface {
            modules: vec![(
                "__Builtin.Fiber",
                "structure BuiltinFiber = struct
                    datatype AwaitResult(a) = Forged of Int | Other of a end",
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    let err = Compiler::compile_with_options(parse_program("import __Builtin.Fiber"), options)
        .unwrap_err();
    assert!(
        format!("{err:?}").contains("reserved package name '__Builtin'"),
        "{err:?}"
    );
}

#[test]
fn compile_exports_opaque_ascription_values() {
    let source = "signature BOX = sig
  type T
  val make : Int -> T
  val get : T -> Int
end

structure Box :> BOX = struct
  type T = Int
  fun make x = x
  fun get x = x
end

val result = Box.get (Box.make 41)
";
    let result = Compiler::compile(parse_program(source));
    assert!(
        result.is_ok(),
        "expected opaque module exports to typecheck, got {result:?}"
    );
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_reads_verified_cache_without_network() {
    let project_dir = unique_temp_dir("named-import-ok");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let module_source = "structure List = struct\n  val forty_two = 42\nend\n".to_string();
    let module_hash = blake3_hex(module_source.as_bytes());
    let base_url = "http://127.0.0.1:1";
    let cache_path = cached_module_path(
        &entry_path,
        &format!("{base_url}/modules/List.hml"),
        &module_hash,
    );

    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Std.modules]\nList = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Std.List\nval answer = List.forty_two\n",
    );

    write_file(&cache_path, &module_source);

    let first = compile_path(&entry_path);
    assert!(first.is_ok(), "first compile should read installed module");

    let second = compile_path(&entry_path);
    assert!(second.is_ok(), "second compile should reuse cached module");
    assert!(
        cache_path.is_file(),
        "expected installed module in the test cache"
    );

    let _ = std::fs::remove_file(&cache_path);
    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn manifest_lib_cache_holds_installed_modules() {
    let project_dir = unique_temp_dir("manifest-lib-cache");
    write_file(
        &project_dir.join("hiko.toml"),
        "[defaults]\nlockfile = \"hiko.lock.toml\"\nlib_cache = \"modules-cache\"\n",
    );
    let entry_path = project_dir.join("main.hml");
    let module_source = "structure List = struct\n  val forty_two = 42\nend\n".to_string();
    let module_hash = blake3_hex(module_source.as_bytes());
    let base_url = "http://127.0.0.1:1";
    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Std.modules]\nList = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Std.List\nval answer = List.forty_two\n",
    );
    let compile = || {
        let source = std::fs::read_to_string(&entry_path).expect("read source");
        // No embedder override: the manifest's lib_cache applies.
        Compiler::compile_file_with_options(
            parse_program(&source),
            &entry_path,
            ModuleLoaderOptions::default(),
        )
    };

    let cached = module_cache_path(
        &project_dir.join("modules-cache"),
        &format!("{base_url}/modules/List.hml"),
        &module_hash,
    );
    write_file(&cached, &module_source);
    let first = compile();
    assert!(
        first.is_ok(),
        "first compile should read installed cache: {first:?}"
    );
    assert!(
        cached.is_file(),
        "expected the module in the manifest's lib_cache"
    );

    // No registry is running; both compilations use installed sources.
    let second = compile();
    assert!(
        second.is_ok(),
        "second compile should reuse the cache: {second:?}"
    );

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn loader_cache_dir_overrides_manifest_lib_cache() {
    let project_dir = unique_temp_dir("lib-cache-override");
    write_file(
        &project_dir.join("hiko.toml"),
        "[defaults]\nlockfile = \"hiko.lock.toml\"\nlib_cache = \"modules-cache\"\n",
    );
    let entry_path = project_dir.join("main.hml");
    let module_source = "structure List = struct\n  val forty_two = 42\nend\n";
    let module_hash = blake3_hex(module_source.as_bytes());
    // Nothing listens here: the module must come from the cache.
    let base_url = "http://127.0.0.1:9/Std-v0.1.0";
    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Std.modules]\nList = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Std.List\nval answer = List.forty_two\n",
    );
    write_file(
        &cached_module_path(
            &entry_path,
            &format!("{base_url}/modules/List.hml"),
            &module_hash,
        ),
        module_source,
    );

    let result = compile_path(&entry_path);
    assert!(
        result.is_ok(),
        "the override cache has the module: {result:?}"
    );
    assert!(
        !project_dir.join("modules-cache").exists(),
        "the manifest's lib_cache must not be used"
    );

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn selective_named_import_exposes_values_and_constructors() {
    let project_dir = unique_temp_dir("selective-named-import");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let module_source = "structure Result = struct\n  datatype Result(a, e) = Ok of a | Err of e\n  fun map f r = case r of Ok x => Ok (f x) | Err e => Err e\nend\n".to_string();
    let module_hash = blake3_hex(module_source.as_bytes());
    let base_url = "http://127.0.0.1:1";
    let cache_path = cached_module_path(
        &entry_path,
        &format!("{base_url}/modules/Result.hml"),
        &module_hash,
    );

    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Std.modules]\nResult = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Std.Result (Ok, Err, map)\nval x : Result.Result(Int, String) = Ok 41\nval y = map (fn n => n + 1) x\nval z = case y of Ok n => n | Err _ => 0\n",
    );

    write_file(&cache_path, &module_source);
    let result = compile_path(&entry_path);
    assert!(
        result.is_ok(),
        "selective import should typecheck and compile, got {result:?}"
    );

    let _ = std::fs::remove_file(&cache_path);
    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn selective_named_import_rejects_collisions() {
    let project_dir = unique_temp_dir("selective-named-import-collision");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let module_source =
        "structure Result = struct\n  datatype Result(a, e) = Ok of a | Err of e\nend\n"
            .to_string();
    let module_hash = blake3_hex(module_source.as_bytes());
    let base_url = "http://127.0.0.1:1";
    let cache_path = cached_module_path(
        &entry_path,
        &format!("{base_url}/modules/Result.hml"),
        &module_hash,
    );

    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Std]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Std.modules]\nResult = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Std.Result (Ok)\nimport Std.Result (Ok)\nval x = Ok 1\n",
    );

    write_file(&cache_path, &module_source);
    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(
                message.contains("conflicts with an existing binding"),
                "got: {message}"
            );
        }
        other => panic!("expected exposed import collision, got {other:?}"),
    }

    let _ = std::fs::remove_file(&cache_path);
    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_uses_project_lockfile_above_entry_file() {
    let project_dir = unique_temp_dir("named-import-project-lockfile");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("examples/main.hml");

    write_file(
        &project_dir.join("hiko.lock.toml"),
        r#"schema_version = 1

[packages.Std]
dependencies = []
version = "0.1.0"
base_url = "http://127.0.0.1:8000/Std-v0.1.0"

[packages.Std.modules]
Prelude = "blake3:deadbeef"
"#,
    );
    write_file(&entry_path, "import Std.List\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("module 'List'"));
            assert!(message.contains("not found"));
        }
        other => panic!("expected project lockfile to be used, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_manifest_lockfile_version_mismatch() {
    let project_dir = unique_temp_dir("named-import-manifest-version-mismatch");
    write_project_manifest_with_dependency(&project_dir, "Test", "0.2.0", "http://127.0.0.1:8000");
    let entry_path = project_dir.join("main.hml");

    write_file(
        &project_dir.join("hiko.lock.toml"),
        r#"schema_version = 1

[packages.Test]
dependencies = []
version = "0.1.0"
base_url = "http://127.0.0.1:8000/Test-v0.1.0"

[packages.Test.modules]
Answer = "blake3:deadbeef"
"#,
    );
    write_file(&entry_path, "import Test.Answer\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("version mismatch"));
            assert!(message.contains("requires 0.2.0"));
            assert!(message.contains("resolves 0.1.0"));
        }
        other => panic!("expected manifest/lockfile mismatch, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_non_local_http_base_url() {
    let project_dir = unique_temp_dir("named-import-insecure-http");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let module_source = "val answer = 42\n";
    let module_hash = blake3_hex(module_source.as_bytes());

    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Test]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"http://example.com/Test-v0.1.0\"\n\n[packages.Test.modules]\nAnswer = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(&entry_path, "import Test.Answer\nval result = answer\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("insecure base_url"));
            assert!(message.contains("https://"));
        }
        other => panic!("expected insecure base_url failure, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn remote_base_url_allows_only_https_or_local_http() {
    let check = |base_url: &str| {
        validate_remote_base_url("Std", base_url, Path::new("hiko.lock.toml")).is_ok()
    };
    assert!(check("https://modules.example.com/Std-v0.1.0"));
    assert!(check("http://127.0.0.1:8000/Std-v0.1.0"));
    assert!(check("http://localhost/Std-v0.1.0"));
    assert!(check("http://[::1]:8000/Std-v0.1.0"));
    assert!(!check("http://modules.example.com/Std-v0.1.0"));
    assert!(!check("http://127.0.0.1@modules.example.com/Std-v0.1.0"));
    assert!(!check("http://localhost.example.com/Std-v0.1.0"));
    // Text after the authority must not be mistaken for the host.
    assert!(!check("http://modules.example.com?@127.0.0.1/Std-v0.1.0"));
    assert!(!check("http://modules.example.com#@localhost/Std-v0.1.0"));
    assert!(!check("http://modules.example.com\\@127.0.0.1/Std-v0.1.0"));
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_local_use_inside_remote_module() {
    let project_dir = unique_temp_dir("named-import-remote-use");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let module_source = "use \"../secret.hml\"\nval remote_answer = 42\n".to_string();
    let module_hash = blake3_hex(module_source.as_bytes());
    let base_url = "http://127.0.0.1:1";
    let cache_path = cached_module_path(
        &entry_path,
        &format!("{base_url}/modules/Answer.hml"),
        &module_hash,
    );

    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Test]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Test.modules]\nAnswer = \"blake3:{module_hash}\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Test.Answer\nval result = remote_answer\n",
    );
    write_file(&cache_path, &module_source);

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(
                message.contains("not allowed in a remote module"),
                "unexpected error: {message}"
            );
        }
        other => panic!("expected local use in remote module to fail, got {other:?}"),
    }
    let _ = std::fs::remove_file(&cache_path);
    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
fn write_pinned_module_project(name: &str, module_source: &str) -> (PathBuf, PathBuf, PathBuf) {
    let project_dir = unique_temp_dir(name);
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let base_url = "http://127.0.0.1:9/Test-v0.1.0";
    let module_hash = blake3_hex(module_source.as_bytes());
    let cache_path = cached_module_path(
        &entry_path,
        &format!("{base_url}/modules/Answer.hml"),
        &module_hash,
    );
    write_file(&cache_path, module_source);
    write_file(&project_dir.join("helper.hml"), "val helper = 41\n");
    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Test]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Test.modules]\nAnswer = \"blake3:{module_hash}\"\n"
        ),
    );
    (project_dir, entry_path, cache_path)
}

#[cfg(feature = "loader-integrity-blake3")]
fn answer_bundle(
    url: &str,
    source: &str,
    pin: &str,
) -> Arc<std::sync::LazyLock<crate::package::ModuleCatalog>> {
    use crate::package::{ModuleCatalog, ModuleSources, PackageDefinition, PinnedSource};
    Arc::new(
        ModuleCatalog::new(vec![PackageDefinition {
            owner: PackageOwner::locked("Test", "0.1.0", url),
            dependencies: Default::default(),
            sources: ModuleSources::Pinned {
                hashes: [("Answer".into(), pin.into())].into(),
                source: PinnedSource::Embedded([("Answer".into(), source.into())].into()),
            },
        }])
        .unwrap()
        .into(),
    )
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn bundled_sources_require_the_exact_owner_edges_and_pins_and_never_repair_corruption() {
    let source = "structure Answer = struct val n = 42 end";
    let pin = blake3_hex(source.as_bytes());
    let (dir, entry, cache) = write_pinned_module_project("bundle", source);
    let url = "http://127.0.0.1:9/Test-v0.1.0";
    let compile = |url: &str, bytes: &str, pin: &str| {
        let options = ModuleLoaderOptions {
            bundled: Some(answer_bundle(url, bytes, pin)),
            cache_dir: Some(test_cache_dir(&entry)),
            local_package_root: Some(dir.join("libraries")),
            ..Default::default()
        };
        Compiler::compile_file_with_options(
            parse_program("import Test.Answer\nimport Proj.Util\nval n = Answer.n + Util.n"),
            &entry,
            options,
        )
        .map_err(codegen_message)
    };
    write_file(
        &dir.join("src/Util.hml"),
        "structure Util = struct val n = 1 end",
    );
    // A different origin is unrelated: the valid cache wins. A matching
    // origin cannot hide corrupt embedded bytes behind that same valid cache.
    let other = "http://127.0.0.1:10/Test-v0.1.0";
    compile(other, "corrupt", &pin).unwrap();
    let error = compile(url, "corrupt", &pin).unwrap_err();
    assert!(error.contains("rebuild the distribution"), "{error}");
    assert!(
        error.contains("hash") || error.contains("BLAKE3"),
        "{error}"
    );
    assert!(
        compile(url, source, &"0".repeat(64))
            .unwrap_err()
            .contains("differ from bundled")
    );
    // Manifest validation and cache keys ignore trailing slashes. The same
    // populated cache must not mask a bundle mismatch under that spelling.
    let lock = dir.join("hiko.lock.toml");
    let original = std::fs::read_to_string(&lock).unwrap();
    write_file(&lock, &original.replace(url, &format!("{url}/")));
    assert!(
        compile(url, source, &"0".repeat(64))
            .unwrap_err()
            .contains("differ from bundled")
    );
    std::fs::remove_file(&cache).unwrap();
    assert!(
        compile(other, source, &pin)
            .unwrap_err()
            .contains("missing from module cache")
    );
    compile(url, source, &pin).unwrap();
    assert!(!cache.exists());
    for changed in [
        original.replace("dependencies = []", "dependencies = [\"Other\"]"),
        format!("{original}Unused = \"blake3:{pin}\"\n"),
    ] {
        write_file(&lock, &changed);
        assert!(
            compile(url, source, &pin)
                .unwrap_err()
                .contains("differ from bundled")
        );
    }
    write_file(&lock, &original);
    let local = dir.join("libraries/Test-v0.1.0/modules/Answer.hml");
    write_file(&local, source);
    compile(url, "corrupt", &pin).unwrap();
    write_file(&local, "corrupt");
    assert!(
        compile(url, source, &pin)
            .unwrap_err()
            .contains("local named import")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn bundle_metadata_requires_a_supported_lock() {
    let (dir, _, _) = write_pinned_module_project("bundle-lock", "val answer = 42");
    let lock = dir.join("hiko.lock.toml");
    assert!(
        locked_package(&lock, "Test")
            .unwrap()
            .modules
            .contains_key("Answer")
    );
    write_file(&lock, "schema_version = 2");
    let error = locked_package(&lock, "Test")
        .map_err(codegen_message)
        .unwrap_err();
    assert!(
        error.contains("unsupported module lockfile schema_version 2"),
        "{error}"
    );
    std::fs::remove_dir_all(dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn a_bundled_package_cannot_borrow_project_authority() {
    for (source, denial) in [
        ("import __Builtin.String", "cannot import"),
        ("import Other.Secret", "declare Other as its dependency"),
        ("use \"./helper.hml\"", "not allowed in a remote module"),
    ] {
        let (dir, entry, _) = write_pinned_module_project("bundle-owner", source);
        let options = ModuleLoaderOptions {
            bundled: Some(answer_bundle(
                "http://127.0.0.1:9/Test-v0.1.0",
                source,
                &blake3_hex(source.as_bytes()),
            )),
            cache_dir: Some(test_cache_dir(&entry)),
            ..Default::default()
        };
        let error = Compiler::compile_file_with_options(
            parse_program("import Test.Answer"),
            &entry,
            options,
        )
        .map_err(codegen_message)
        .unwrap_err();
        assert!(error.contains(denial), "{error}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Compiles `script` against a cached, pinned module `module_source`,
/// with a `helper.hml` in the project, `../helper.hml` from the cache.
#[cfg(feature = "loader-integrity-blake3")]
fn compile_with_pinned_module(
    name: &str,
    module_source: &str,
    script: &str,
) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
    let (project_dir, entry_path, _) = write_pinned_module_project(name, module_source);
    write_file(&entry_path, script);
    let result = compile_path(&entry_path);
    std::fs::remove_dir_all(&project_dir).ok();
    result
}

#[cfg(feature = "loader-integrity-blake3")]
fn assert_nested_use_refused(
    result: Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError>,
) {
    match result {
        Err(CompileError::Codegen(message)) => assert!(
            message.contains("local use '../helper.hml' is not allowed in a remote module"),
            "unexpected error: {message}"
        ),
        Err(other) => panic!("expected the nested use to be refused, got {other:?}"),
        Ok(_) => panic!("expected the nested use to be refused, but it compiled"),
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_use_in_let_refused_when_script_did_not_use_file() {
    assert_nested_use_refused(compile_with_pinned_module(
        "pinned-let-use-alone",
        "val n = let use \"../helper.hml\" in helper end\n",
        "import Test.Answer\nval m = n\n",
    ));
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_use_in_let_in_fun_refused() {
    for (name, script) in [
        ("pinned-fun-use-alone", "import Test.Answer\nval m = f ()\n"),
        (
            "pinned-fun-use-not-called",
            "import Test.Answer\nval m = 1\n",
        ),
    ] {
        assert_nested_use_refused(compile_with_pinned_module(
            name,
            "fun f () = let use \"../helper.hml\" in helper end\n",
            script,
        ));
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_use_in_local_or_structure_refused() {
    for module in [
        "local use \"../helper.hml\" in val n = helper end",
        "structure Answer = struct use \"../helper.hml\" val n = helper end",
    ] {
        assert_nested_use_refused(compile_with_pinned_module(
            "pinned-nested-use",
            module,
            "import Test.Answer",
        ));
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_use_refusal_precedes_parse_and_type_errors() {
    for module in [
        "val n = let use \"../helper.hml\" in helper end\nval broken =",
        "val broken = )\nuse \"../helper.hml\"",
        "val broken = unknown_name\nuse \"../helper.hml\"",
    ] {
        assert_nested_use_refused(compile_with_pinned_module(
            "pinned-use-error-precedence",
            module,
            "import Test.Answer",
        ));
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_transitive_use_refused() {
    let (project_dir, entry_path, _) =
        write_pinned_module_project("pinned-transitive-use", "import Test.Other\nval answer = n");
    let source = "val n = let use \"../helper.hml\" in helper end";
    let hash = blake3_hex(source.as_bytes());
    let lock_path = project_dir.join("hiko.lock.toml");
    let lock = std::fs::read_to_string(&lock_path).unwrap();
    write_file(&lock_path, &format!("{lock}Other = \"blake3:{hash}\"\n"));
    write_file(
        &cached_module_path(
            &entry_path,
            "http://127.0.0.1:9/Test-v0.1.0/modules/Other.hml",
            &hash,
        ),
        source,
    );
    write_file(&entry_path, "import Test.Answer");
    assert_nested_use_refused(compile_path(&entry_path));
    std::fs::remove_dir_all(project_dir).ok();
}

#[cfg(feature = "loader-embedded")]
#[test]
fn pinned_module_embedded_nested_use_precedes_parse_error() {
    let module = "val n = let use \"../helper.hml\" in helper end\nval broken =";
    let script = parse_program("import Pkg.Greet");
    let options = embedded(module, None);
    let err = Compiler::compile_embedded(script, options).unwrap_err();
    assert!(
        format!("{err:?}").contains("local use '../helper.hml' is not allowed in a remote module"),
        "{err:?}"
    );
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_without_use_compiles_and_type_errors_stand() {
    assert!(
            compile_with_pinned_module(
                "pinned-plain",
                "(* use \"../helper.hml\" *)\nval text = \"use \\\"../helper.hml\\\"\"\nval n = let val x = 1 in x end\n",
                "import Test.Answer\nval m = n\n",
            )
            .is_ok()
        );
    let result = compile_with_pinned_module(
        "pinned-unbound",
        "val n = unknown_name\n",
        "import Test.Answer\nval m = n\n",
    );
    assert!(
        matches!(&result, Err(e) if format!("{e:?}").contains("unbound variable")),
        "an unrelated error stands"
    );
    let result = compile_with_pinned_module("pinned-parse-error", "val n =", "import Test.Answer");
    assert!(
        matches!(&result, Err(e) if format!("{e:?}").contains("parse error")),
        "an unrelated parse error stands"
    );
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_bad_blake3() {
    let project_dir = unique_temp_dir("named-import-bad-hash");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let module_source = "val remote_answer = 42\n".to_string();
    let base_url = "http://127.0.0.1:1";
    let cache_path = cached_module_path(
        &entry_path,
        &format!("{base_url}/modules/Answer.hml"),
        "deadbeef",
    );

    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Test]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n\n[packages.Test.modules]\nAnswer = \"blake3:deadbeef\"\n"
        ),
    );
    write_file(
        &entry_path,
        "import Test.Answer\nval result = remote_answer\n",
    );
    write_file(&cache_path, &module_source);

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("failed BLAKE3 verification"));
        }
        other => panic!("expected BLAKE3 verification failure, got {other:?}"),
    }
    let _ = std::fs::remove_file(&cache_path);
    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
fn write_local_package_project(module_source: &str, locked_hash: &str) -> (PathBuf, PathBuf) {
    let project_dir = unique_temp_dir("named-import-local-root");
    write_project_manifest(&project_dir);
    write_file(
        &project_dir.join("libraries/Test-v0.1.0/modules/Answer.hml"),
        module_source,
    );
    // Nothing listens on the discard port; a fetch attempt would fail.
    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n\n[packages.Test]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"http://127.0.0.1:9/Test-v0.1.0\"\n\n[packages.Test.modules]\nAnswer = \"blake3:{locked_hash}\"\n"
        ),
    );
    let entry_path = project_dir.join("main.hml");
    write_file(
        &entry_path,
        "import Test.Answer\nval result = Answer.value\n",
    );
    (project_dir, entry_path)
}

#[cfg(feature = "loader-integrity-blake3")]
fn compile_with_local_root(
    project_dir: &Path,
    entry_path: &Path,
) -> Result<(CompiledProgram, Vec<hiko_types::infer::Warning>), CompileError> {
    let source = std::fs::read_to_string(entry_path).expect("read source");
    let options = local_root_options(project_dir);
    Compiler::compile_file_with_options(parse_program(&source), entry_path, options)
}

#[cfg(feature = "loader-integrity-blake3")]
fn local_root_options(project_dir: &Path) -> ModuleLoaderOptions {
    ModuleLoaderOptions {
        cache_dir: Some(project_dir.join(".test-lib-cache")),
        local_package_root: Some(project_dir.join("libraries")),
        ..Default::default()
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_from_local_package_root_cannot_use_files() {
    let source = "val n = let use \"../helper.hml\" in helper end";
    let (project_dir, entry_path) =
        write_local_package_project(source, &blake3_hex(source.as_bytes()));
    write_file(&entry_path, "import Test.Answer");
    assert_nested_use_refused(compile_with_local_root(&project_dir, &entry_path));
    std::fs::remove_dir_all(project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn cached_imports_retain_owner_across_inference_and_codegen() {
    let source = "structure Answer = struct val value = 42 end";
    let (root, entry) = write_local_package_project(source, &blake3_hex(source.as_bytes()));
    let entry = std::fs::canonicalize(entry).unwrap();
    let program = parse_program("import Test.Answer\nval result = Answer.value");
    let options = ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        cache_dir: Some(root.join("unused-cache")),
        ..Default::default()
    };
    let expected = PackageOwner::locked("Test", "0.1.0", "http://127.0.0.1:9/Test-v0.1.0");
    let sources = Compiler::locked_module_sources(&entry, options.clone()).unwrap();
    assert_eq!(
        sources[0].owner, expected,
        "sealing retains locked provenance"
    );
    let mut compiler = Compiler::new(root.clone(), Some(entry), options, program.interner);
    let project = compiler.source_owner.clone();
    assert_eq!(project.as_ref().unwrap().name(), "Proj");
    for decl in &program.decls {
        compiler.infer_decl_pass(decl).unwrap();
        assert_eq!(compiler.source_owner, project);
    }
    let key = compiler.imported_programs.keys().next().unwrap().clone();
    assert_eq!(key.owner.as_ref(), Some(&expected));
    for decl in &program.decls {
        compiler.compile_decl(decl).unwrap();
        assert_eq!(compiler.source_owner, project);
    }
    let emitted = compiler.chunk().code.clone();
    compiler.compile_import_source(key).unwrap();
    assert_eq!(
        compiler.chunk().code,
        emitted,
        "repeated import emits no duplicate effects"
    );
    assert!(!root.join("unused-cache").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn failed_import_restores_the_callers_owner() {
    let source = "val bad = undefined";
    let (root, entry) = write_local_package_project(source, &blake3_hex(source.as_bytes()));
    let program = parse_program("import Test.Answer");
    let mut compiler = Compiler::new(
        root.clone(),
        Some(entry),
        ModuleLoaderOptions {
            local_package_root: Some(root.join("libraries")),
            ..Default::default()
        },
        program.interner,
    );
    let project = compiler.source_owner.clone();
    assert!(compiler.infer_decl_pass(&program.decls[0]).is_err());
    assert_eq!(compiler.source_owner, project);
    assert!(compiler.loading_imports.is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_entry_cycle_keeps_its_owner_and_canonical_file_identity() {
    let root = unique_temp_dir("owned-entry-cycle");
    write_file(
        &root.join("hiko.toml"),
        "[project]\nname = 'display-name'\n",
    );
    let entry = root.join("src/Main.hml");
    write_file(&entry, "import Proj.Util");
    write_file(&root.join("src/Util.hml"), "import Proj.Main");
    let result = Compiler::compile_file(parse_program("import Proj.Util"), &entry);
    assert!(
        matches!(result, Err(CompileError::Codegen(ref message)) if message.contains("circular import detected") && message.contains("Proj.Main")),
        "{result:?}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_reads_verified_module_from_local_package_root() {
    let module_source = "structure Answer = struct\n  val value = 42\nend\n";
    let (project_dir, entry_path) =
        write_local_package_project(module_source, &blake3_hex(module_source.as_bytes()));

    let result = compile_with_local_root(&project_dir, &entry_path);
    assert!(
        result.is_ok(),
        "expected local module to load, got {result:?}"
    );
    assert!(
        !project_dir.join(".test-lib-cache").exists(),
        "local package modules must not be copied into the cache"
    );

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
fn local_path_fixture(nested: bool) -> (PathBuf, PathBuf, PathBuf) {
    let source = "structure Answer = struct val value = 42 end";
    let hash = blake3_hex(source.as_bytes());
    let (root, entry) = write_local_package_project(source, &hash);
    let module = if nested { "Net.Answer" } else { "Answer" };
    if nested {
        let modules = root.join("libraries/Test-v0.1.0/modules");
        std::fs::create_dir(modules.join("Net")).unwrap();
        std::fs::rename(modules.join("Answer.hml"), modules.join("Net/Answer.hml")).unwrap();
        write_file(&entry, "import Test.Net.Answer\nval result = Answer.value");
        let lock = root.join("hiko.lock.toml");
        let text = std::fs::read_to_string(&lock).unwrap();
        write_file(&lock, &text.replace("Answer =", "\"Net.Answer\" ="));
    }
    let url = format!(
        "http://127.0.0.1:9/Test-v0.1.0/modules/{}.hml",
        module.replace('.', "/")
    );
    let cache = module_cache_path(&root.join(".test-lib-cache"), &url, &hash);
    write_file(&cache, source);
    (root, entry, cache)
}

#[cfg(feature = "loader-integrity-blake3")]
fn local_component_path(root: &Path, component: &str) -> PathBuf {
    let package = root.join("libraries/Test-v0.1.0");
    match component {
        "package" => package,
        "modules" => package.join("modules"),
        "nested" => package.join("modules/Net"),
        _ => package.join("modules/Answer.hml"),
    }
}

#[cfg(feature = "loader-integrity-blake3")]
fn assert_local_path_refused(root: &Path, entry: &Path, reason: &str) {
    let error = format!("{:?}", compile_with_local_root(root, entry).unwrap_err());
    assert!(
        error.contains(reason) && error.contains("package Test"),
        "{error}"
    );
    let error = format!(
        "{:?}",
        Compiler::locked_module_sources(entry, local_root_options(root)).unwrap_err()
    );
    assert!(
        error.contains(reason) && error.contains("package Test"),
        "{error}"
    );
}

#[cfg(all(unix, feature = "loader-integrity-blake3"))]
#[test]
fn local_package_paths_reject_symlinks_before_cache_fallback() {
    use std::os::unix::fs::symlink;
    for component in [
        "package",
        "modules",
        "nested",
        "file",
        "dangling",
        "inside-file",
    ] {
        let nested = component == "nested";
        let (root, entry, cache) = local_path_fixture(nested);
        let path = local_component_path(&root, component);
        let destination = if component == "inside-file" {
            path.with_file_name("Real.hml")
        } else {
            root.join("outside")
        };
        if component == "dangling" {
            std::fs::remove_file(&path).unwrap();
        } else {
            std::fs::rename(&path, &destination).unwrap();
        }
        symlink(&destination, &path).unwrap();
        let before = std::fs::read(&cache).unwrap();
        assert_local_path_refused(&root, &entry, "symlink");
        assert_eq!(std::fs::read(&cache).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn local_package_paths_require_exact_spelling_before_cache_fallback() {
    for component in ["package", "modules", "nested", "file"] {
        let (root, entry, cache) = local_path_fixture(component == "nested");
        let path = local_component_path(&root, component);
        let wrong_case = match component {
            "modules" => "Modules",
            "nested" => "net",
            "file" => "answer.hml",
            _ => "test-v0.1.0",
        };
        std::fs::rename(&path, path.with_file_name(wrong_case)).unwrap();
        let before = std::fs::read(&cache).unwrap();
        assert_local_path_refused(&root, &entry, "exact spelling");
        assert_eq!(std::fs::read(&cache).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn local_package_paths_keep_plain_nested_reads_and_missing_override_cache_fallback() {
    for missing in ["none", "nested-none", "file", "package", "root"] {
        let (root, entry, cache) = local_path_fixture(missing == "nested-none");
        match missing {
            "file" => {
                std::fs::remove_file(root.join("libraries/Test-v0.1.0/modules/Answer.hml")).unwrap()
            }
            "package" => std::fs::remove_dir_all(root.join("libraries/Test-v0.1.0")).unwrap(),
            "root" => std::fs::remove_dir_all(root.join("libraries")).unwrap(),
            // A present local file must be read without the cache.
            _ => std::fs::remove_file(&cache).unwrap(),
        }
        let before = std::fs::read(&cache).ok();
        compile_with_local_root(&root, &entry).unwrap();
        let sources = Compiler::locked_module_sources(&entry, local_root_options(&root)).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(
            sources[0].source,
            "structure Answer = struct val value = 42 end"
        );
        assert_eq!(std::fs::read(&cache).ok(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn extension_first_import_cannot_shadow_a_locked_package() {
    let source = "structure Answer = struct val value = 42 end";
    let (root, entry) = write_local_package_project(source, &blake3_hex(source.as_bytes()));
    let options = ModuleLoaderOptions {
        extensions: ExtensionSurface {
            modules: vec![("Test.Answer", "structure Answer = struct val value = 0 end")],
            ..Default::default()
        },
        ..Default::default()
    };
    let result = Compiler::compile_file_with_options(
        parse_program("import Test.Answer\nval result = Answer.value"),
        &entry,
        options,
    );
    let error = format!("{:?}", result.unwrap_err());
    assert!(
        error.contains("collides between lockfile and extension"),
        "{error}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_local_package_module_with_bad_blake3() {
    let module_source = "structure Answer = struct\n  val value = 42\nend\n";
    let (project_dir, entry_path) = write_local_package_project(module_source, "deadbeef");

    match compile_with_local_root(&project_dir, &entry_path) {
        Err(CompileError::Codegen(message)) => {
            assert!(
                message.contains("failed BLAKE3 verification"),
                "got: {message}"
            );
        }
        other => panic!("expected BLAKE3 verification failure, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn pinned_module_does_not_reuse_unverified_inference_or_codegen() {
    let project_dir = unique_temp_dir("pinned-local-inference");
    let path = project_dir.join("module.hml");
    write_file(&path, "val unchecked = 13");
    let canonical = std::fs::canonicalize(&path).unwrap();
    let local = ResolvedImport::File {
        canonical: canonical.clone(),
        display_name: "module.hml".into(),
        owner: None,
    };
    let local_key = local.key();
    let mut compiler = Compiler::new(
        project_dir.clone(),
        None,
        ModuleLoaderOptions::default(),
        StringInterner::default(),
    );
    compiler.infer_import_source(local).unwrap();
    compiler.compile_import_source(local_key).unwrap();

    // A verified snapshot at the same canonical path must contribute its
    // own declarations, regardless of previously inferred/compiled bytes.
    let verified = ResolvedImport::Verified {
        path: Some(canonical),
        owner: PackageOwner::locked("Test", "0.1.0", "https://example.com/Test-v0.1.0"),
        display_name: "Test.Answer".into(),
        source: "val answer = 42".into(),
    };
    let verified_key = verified.key();
    compiler.infer_import_source(verified).unwrap();
    assert!(compiler.infer_ctx.has_value("answer"));
    compiler.compile_import_source(verified_key).unwrap();
    let answer_storage = &compiler.global_bindings["answer"];
    assert!(compiler.global_slots.contains_key(answer_storage));
    assert_ne!(answer_storage, &compiler.global_bindings["unchecked"]);
    std::fs::remove_dir_all(project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn verified_file_import_uses_verified_source_without_rereading_disk() {
    let project_dir = unique_temp_dir("verified-import-source");
    let cache_path = project_dir.join("module.hml");
    write_file(&cache_path, "val answer = 0\n");
    let import = ResolvedImport::Verified {
        owner: PackageOwner::locked("Test", "0.1.0", "https://example.com/Test-v0.1.0"),
        path: Some(cache_path.clone()),
        display_name: "Test.Module".into(),
        source: "val answer = 42\n".into(),
    };
    write_file(&cache_path, "val answer = 13\n");

    let (source, base_dir) = import.load_source().expect("load verified source");
    assert_eq!(source.as_ref(), "val answer = 42\n");
    assert_eq!(base_dir, project_dir);

    std::fs::remove_dir_all(base_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_revalidates_cached_file_without_repairing_it() {
    let project_dir = unique_temp_dir("named-import-revalidate");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");
    let source = "structure Cache = struct val value = 7 end\n";
    let hash = blake3_hex(source.as_bytes());
    let base_url = "http://127.0.0.1:1";
    let cached = cached_module_path(&entry_path, &format!("{base_url}/modules/Cache.hml"), &hash);
    write_file(
        &project_dir.join("hiko.lock.toml"),
        &format!(
            "schema_version = 1\n[packages.Test]\ndependencies = []\nversion = \"0.1.0\"\nbase_url = \"{base_url}\"\n[packages.Test.modules]\nCache = \"blake3:{hash}\"\n"
        ),
    );
    write_file(&entry_path, "import Test.Cache\nval answer = Cache.value\n");
    write_file(&cached, source);
    assert!(compile_path(&entry_path).is_ok());
    let poison = "structure Cache = struct val value = 0 end\n";
    write_file(&cached, poison);
    let error = compile_path(&entry_path).unwrap_err();
    let message = codegen_message(error);
    assert!(
        message.contains("BLAKE3") && message.contains("hiko install"),
        "{message}"
    );
    assert!(message.contains(cached.to_str().unwrap()), "{message}");
    assert_eq!(std::fs::read_to_string(&cached).unwrap(), poison);
    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_missing_package_in_lockfile() {
    let project_dir = unique_temp_dir("named-import-missing-package");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");

    write_file(
        &project_dir.join("hiko.lock.toml"),
        r#"schema_version = 1

[packages.Other]
dependencies = []
version = "0.1.0"
base_url = "http://127.0.0.1:8000/Other-v0.1.0"

[packages.Other.modules]
List = "blake3:deadbeef"
"#,
    );
    write_file(&entry_path, "import Std.List\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("package 'Std'"));
            assert!(message.contains("not found"));
        }
        other => panic!("expected missing package failure, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_missing_module_in_lockfile() {
    let project_dir = unique_temp_dir("named-import-missing-module");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");

    write_file(
        &project_dir.join("hiko.lock.toml"),
        r#"schema_version = 1

[packages.Std]
dependencies = []
version = "0.1.0"
base_url = "http://127.0.0.1:8000/Std-v0.1.0"

[packages.Std.modules]
Prelude = "blake3:deadbeef"
"#,
    );
    write_file(&entry_path, "import Std.List\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("module 'List'"));
            assert!(message.contains("package 'Std'"));
            assert!(message.contains("not found"));
        }
        other => panic!("expected missing module failure, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[test]
fn builtin_import_denials_distinguish_entry_and_nested_sources() {
    let project = unique_temp_dir("internal-builtin-import");
    let entry = project.join("main.hml");
    write_file(&project.join("hiko.toml"), "[project]\nname = 'p'\n");
    for source in [
        "import __Builtin.String",
        "import __Builtin.String (length)",
    ] {
        write_file(&entry, &format!("\n  {source}"));
        let CompileError::Type(error) = compile_path(&entry).unwrap_err() else {
            panic!("expected entry type error")
        };
        assert_eq!(error.span.start, 3);
        assert!(error.message.contains("`entry module` cannot import"));
        write_file(&entry, "import Proj.Helper");
        write_file(&project.join("src/Helper.hml"), source);
        let CompileError::Codegen(error) = compile_path(&entry).unwrap_err() else {
            panic!("nested errors must not carry an entry span")
        };
        assert!(error.contains("`Proj.Helper` cannot import"), "{error}");
    }
    std::fs::remove_dir_all(project).unwrap();
}

#[cfg(feature = "builtin-path")]
#[test]
fn malformed_lockfile_does_not_affect_project_module_compile() {
    let project_dir = unique_temp_dir("proj-ignores-bad-lockfile");
    let entry_path = project_dir.join("main.hml");

    write_file(&project_dir.join("hiko.toml"), "[project]\nname = 'p'\n");
    write_file(
        &project_dir.join("hiko.lock.toml"),
        "this = [ is not valid toml",
    );
    write_file(
        &project_dir.join("src/Helper.hml"),
        "structure Helper = struct val local_answer = 7 end\n",
    );
    write_file(
        &entry_path,
        "import Proj.Helper\nval answer = Helper.local_answer\n",
    );

    let result = compile_path(&entry_path);
    assert!(
        result.is_ok(),
        "expected malformed lockfile to not affect local-only compilation"
    );

    std::fs::remove_dir_all(&project_dir).ok();
}

#[test]
fn named_import_rejects_unknown_internal_builtin_module() {
    let project_dir = unique_temp_dir("unknown-internal-builtin");
    let entry_path = project_dir.join("main.hml");

    write_file(&entry_path, "import __Builtin.Nope\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("unknown internal builtin module"));
            assert!(message.contains("__Builtin.Nope"));
        }
        other => panic!("expected unknown internal builtin failure, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn locked_facades_keep_access_but_never_authorize_later_entry_imports() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let options = ModuleLoaderOptions {
        cache_dir: Some(unique_temp_dir("builtin-facades")),
        local_package_root: Some(repo.join("libraries")),
        ..Default::default()
    };
    let compile = |source: &str| {
        Compiler::compile_file_with_options(
            parse_program(source),
            &repo.join("hiko.toml"),
            options.clone(),
        )
    };
    for (facade, native) in [
        ("Std.String", "String"),
        ("Std.Int", "Int"),
        ("Hash.Blake3", "Hash"),
        ("Http.Client", "Http"),
        ("Std.Json", "Json"),
    ] {
        let public = format!("import {facade}");
        let module = internal_builtin_module(native).unwrap();
        let result = compile(&public);
        if !module.enabled {
            assert!(
                format!("{:?}", result.unwrap_err()).contains(module.feature_name),
                "{facade}"
            );
        } else {
            result.unwrap();
            let error = compile(&format!("{public}\nimport __Builtin.{native}")).unwrap_err();
            assert!(
                matches!(error, CompileError::Type(ref e) if e.message.contains("cannot import")),
                "{error:?}"
            );
        }
    }
}

#[cfg(feature = "loader-integrity-blake3")]
#[test]
fn named_import_rejects_reserved_package_name_in_lockfile() {
    let project_dir = unique_temp_dir("named-import-reserved-package");
    write_project_manifest(&project_dir);
    let entry_path = project_dir.join("main.hml");

    write_file(
        &project_dir.join("hiko.lock.toml"),
        r#"schema_version = 1

[packages.__Builtin]
dependencies = []
version = "0.1.0"
base_url = "http://127.0.0.1:8000/__Builtin-v0.1.0"

[packages.__Builtin.modules]
Filesystem = "blake3:deadbeef"
"#,
    );
    write_file(&entry_path, "import Std.List\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("reserved package name"));
            assert!(message.contains("__Builtin"));
        }
        other => panic!("expected reserved package validation failure, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[test]
fn proj_import_without_a_project_names_the_fix() {
    let dir = unique_temp_dir("proj-no-project");
    let entry_path = dir.join("main.hml");
    write_file(&entry_path, "import Proj.Helper\nval answer = 1\n");
    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => assert!(
            message.contains("requires an owning package; create hiko.toml"),
            "{message}"
        ),
        other => panic!("expected the missing project to be named, got {other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn proj_import_rejects_missing_module() {
    let project_dir = unique_temp_dir("proj-missing-module");
    let entry_path = project_dir.join("main.hml");

    write_file(&project_dir.join("hiko.toml"), "[project]\nname = 'p'\n");
    std::fs::create_dir_all(project_dir.join("src")).unwrap();
    write_file(&entry_path, "import Proj.NoSuchModule\nval answer = 1\n");

    let result = compile_path(&entry_path);
    match result {
        Err(CompileError::Codegen(message)) => {
            assert!(
                message.contains("missing from package Proj")
                    && message.contains("NoSuchModule.hml"),
                "expected the missing module and expected path, got: {message}"
            );
        }
        other => panic!("expected compile error for missing use path, got {other:?}"),
    }

    std::fs::remove_dir_all(&project_dir).ok();
}

#[test]
fn short_jump_beyond_i16_offset_compiles() {
    // A short forward jump whose absolute position exceeds i16::MAX must
    // still be encodable: only the relative offset has to fit in i16.
    let mut source = String::from("val b = true\n");
    for i in 0..6000 {
        source.push_str(&format!("val v{i} = {i}\n"));
    }
    source.push_str("val y = if b then 1 else 2\n");
    let (compiled, _) = Compiler::compile(parse_program(&source)).expect("compile");
    assert!(compiled.main.code.len() > i16::MAX as usize);
}

#[test]
fn tuple_with_more_than_255_elements_is_rejected() {
    let elems = (0..256).map(|i| i.to_string()).collect::<Vec<_>>();
    let source = format!("val t = ({})\n", elems.join(", "));
    match Compiler::compile(parse_program(&source)) {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("tuple"), "unexpected error: {message}");
        }
        other => panic!("expected codegen error for 256-element tuple, got {other:?}"),
    }
}

/// Flags of the clauses of the first `InstallHandler` in function `r`:
/// `HANDLER_CLAUSE_PROVIDER` for a provider clause, 0 for an abort.
fn handler_clause_flags(source: &str) -> Vec<u8> {
    use crate::decode::{HandlerClause, Operands, decode_chunk};
    let (program, _) = Compiler::compile(parse_program(source)).expect("compile");
    program
        .functions
        .iter()
        .filter(|f| f.name.as_deref() == Some("r"))
        .flat_map(|f| decode_chunk(&f.chunk).expect("decodes"))
        .find_map(|instr| match instr.operands {
            Operands::Handler(clauses) => Some(
                clauses
                    .iter()
                    .map(|clause| match clause {
                        HandlerClause::Provider { .. } => crate::op::HANDLER_CLAUSE_PROVIDER,
                        HandlerClause::Abort { .. } => 0,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .expect("function r with an InstallHandler")
}

#[test]
fn handler_clause_is_a_provider_when_every_path_resumes() {
    let effects = "effect A of Int\neffect B of Int\neffect C of Int\neffect D of Int\n";
    let flags = handler_clause_flags(&format!(
        "{effects}fun r u = handle perform A 1\n\
             with return x => x\n\
                | A n _ => n\n\
                | B n k => n\n\
                | C n k => resume k n\n\
                | D n k => if n > 0 then resume k n else (case n of 0 => resume k 1 | _ => resume k 2)"
    ));
    assert_eq!(
        flags,
        vec![0, 0, HANDLER_CLAUSE_PROVIDER, HANDLER_CLAUSE_PROVIDER]
    );
}

fn compile_error(source: &str) -> String {
    match Compiler::compile(parse_program(source)) {
        Err(CompileError::Type(TypeError { message, .. })) => message,
        other => panic!("expected a type error, got {other:?}"),
    }
}

#[test]
fn continuation_is_not_a_value() {
    let prefix = "effect A of Int\nval r = handle perform A 1 with return x => x\n";
    for clause in [
        // stored
        "| A n k => let val saved = k in resume k n end",
        // passed to a function
        "| A n k => let val _ = (fn f => 0) k in resume k n end",
        // captured by a closure
        "| A n k => (fn u => resume k u) n",
        // resumed twice
        "| A n k => resume k (resume k n)",
        // not in tail position
        "| A n k => 1 + resume k n",
        // only some paths resume
        "| A n k => if n > 0 then resume k n else 0",
        // inside a nested handle
        "| A n k => handle resume k n with return x => x",
    ] {
        let message = compile_error(&format!("{prefix}{clause}"));
        assert!(
            message.contains("continuation") || message.contains("resume k e"),
            "{clause}: unexpected error: {message}"
        );
    }
}

#[test]
fn handler_clause_with_shadowed_continuation_does_not_resume() {
    // The inner `k` is a new binding, so the clause never refers to the
    // continuation.
    let flags = handler_clause_flags(
        "effect A of Int\n\
             fun r u = handle perform A 1\n\
             with return x => x\n\
                | A n k => let val k = n + 1 in k end",
    );
    assert_eq!(flags, vec![0]);
}

#[test]
fn closure_with_more_than_255_captures_is_rejected() {
    let mut source = String::from("val f = let\n");
    for i in 0..256 {
        source.push_str(&format!("  val c{i} = {i}\n"));
    }
    // Group the captures into small tuples to keep the expression shallow.
    let groups = (0..16)
        .map(|g| {
            let names = (0..16)
                .map(|i| format!("c{}", g * 16 + i))
                .collect::<Vec<_>>()
                .join(", ");
            format!("({names})")
        })
        .collect::<Vec<_>>()
        .join(", ");
    source.push_str(&format!("in fn x => (x, {groups}) end\n"));
    match Compiler::compile(parse_program(&source)) {
        Err(CompileError::Codegen(message)) => {
            assert!(message.contains("capture"), "unexpected error: {message}");
        }
        other => panic!("expected codegen error for 256 captures, got {other:?}"),
    }
}
