use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hiko-build-vm-{name}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
/// Metadata tests need only a locked module; Stdio is optional on the generator.
fn script_project(dir: &Path) -> PathBuf {
    let source = if cfg!(feature = "builtin-stdio") {
        "import Std.Option (type Option)\nimport Std.Stdio\nval value : Option(Int) = Option.Some 1\nval _ = Stdio.println (if Option.is_some value then \"sealed: some\" else \"sealed: none\")\n"
    } else {
        "import Std.Option (type Option)\nval value : Option(Int) = Option.Some 1\n"
    };
    write(&dir.join("main.hml"), source).unwrap();
    dir.join("main.hml")
}

fn config() -> RunConfig {
    RunConfig::from_toml("[capabilities.stdio.println]\nenabled = true\n").unwrap()
}

/// The file under `sealed/modules/` that holds `import_name`, from the
/// generated `src/embedded.rs`.
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn module_file(out: &Path, import_name: &str) -> PathBuf {
    let embedded = read(out.join("src/embedded.rs"));
    let line = embedded
        .lines()
        .find(|l| l.contains(&format!("import_name: \"{import_name}\"")))
        .unwrap_or_else(|| panic!("{import_name} is not embedded"));
    let start = line.find("/sealed/modules/").unwrap() + 1;
    let end = line[start..].find('"').unwrap() + start;
    out.join(&line[start..end])
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn read(path: PathBuf) -> String {
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn parse_args_reads_flags_in_any_order() {
    let args: Vec<String> = ["--script", "a.hml", "run.toml", "--lock", "hiko.lock.toml"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let options = parse_args(&args).unwrap();
    assert_eq!(options.config_path, "run.toml");
    assert_eq!(options.script, Some(PathBuf::from("a.hml")));
    assert_eq!(options.lock, Some(PathBuf::from("hiko.lock.toml")));
    assert!(parse_args(&["--lock".to_string()]).is_err());
    assert!(parse_args(&["a".to_string(), "b".to_string()]).is_err());
}

/// Options that seal the modules of `lock`, read from the repository.
#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
fn sealing(lock: PathBuf, out_dir: PathBuf) -> BuildVmOptions {
    BuildVmOptions {
        config_path: "run.toml".into(),
        lock: Some(lock),
        script: None,
        hiko_path: Some(repo()),
        out_dir: Some(out_dir),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
    }
}

#[cfg(all(unix, feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn a_lock_linked_into_a_nested_project_seals_its_own_project() {
    let dir = temp_dir("lock-link");
    write(&dir.join("hiko.toml"), "").unwrap();
    write(
        &dir.join("nested/hiko.toml"),
        "[defaults]\nlockfile = \"other.lock\"\n",
    )
    .unwrap();
    write(&dir.join("nested/other.lock"), "schema_version = 1\n").unwrap();
    fs::copy(repo().join("hiko.lock.toml"), dir.join("nested/real.lock")).unwrap();
    std::os::unix::fs::symlink("nested/real.lock", dir.join("hiko.lock.toml")).unwrap();

    let options = sealing(dir.join("hiko.lock.toml"), dir.join("out"));
    let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        read(module_file(&out, "Std.Option")),
        read(repo().join("libraries/Std-v0.1.0/modules/Option.hml"))
    );
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn a_lock_reached_through_dot_dot_belongs_to_the_directory_it_is_in() {
    let dir = temp_dir("lock-parent");
    write(
        &dir.join("hiko.toml"),
        "[defaults]\nlockfile = \"sub/l.toml\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("sub/deep")).unwrap();
    fs::copy(repo().join("hiko.lock.toml"), dir.join("sub/l.toml")).unwrap();
    write(&dir.join("sub/deep/hiko.toml"), "").unwrap();
    write(&dir.join("sub/deep/hiko.lock.toml"), "schema_version = 1\n").unwrap();

    let options = sealing(dir.join("sub/deep/../l.toml"), dir.join("out"));
    let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
    assert!(module_file(&out, "Std.Option").is_file());
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn sealed_script_artifact_embeds_modules_files_and_hashes() {
    let dir = temp_dir("sealed");
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        lock: Some(repo().join("hiko.lock.toml")),
        script: Some(script_project(&dir)),
        hiko_path: Some(repo()),
        out_dir: Some(dir.join("hiko-vm-sealed")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
    };
    let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        read(out.join("LICENSE.pfds")),
        read(repo().join("crates/hiko-dict/LICENSE.pfds"))
    );
    let main = read(out.join("src/main.rs"));
    assert!(main.contains("mod embedded;"));
    assert!(main.contains("takes no arguments"));
    assert!(
        main.contains("Compiler::compile_embedded_script(program, options, &embedded::PROJECT)")
    );
    assert!(
        !main.contains("read_to_string"),
        "the program is not read from disk"
    );

    let embedded = read(out.join("src/embedded.rs"));
    let lock: toml::Table = read(repo().join("hiko.lock.toml")).parse().unwrap();
    let option_hash = lock["packages"]["Std"]["modules"]["Option"]
        .as_str()
        .unwrap();
    assert!(embedded.contains(&format!("| `Std.Option` | `{option_hash}` |")));
    assert!(embedded.contains("version: \"0.1.0\""));
    assert!(embedded.contains("base_url: \"http://127.0.0.1:8000/Std-v0.1.0\""));
    assert!(embedded.contains("dependencies: &[\"Aws\", \"Std\"]"));
    assert_eq!(
        read(module_file(&out, "Std.Option")),
        read(repo().join("libraries/Std-v0.1.0/modules/Option.hml"))
    );

    let build = read(out.join("build.rs"));
    let file = module_file(&out, "Std.Option");
    let file = file
        .strip_prefix(&out)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(
        build.contains(&format!(
            "(\"{file}\", \"{}\"",
            option_hash.strip_prefix("blake3:").unwrap()
        )),
        "{build}"
    );

    let cargo = read(out.join("Cargo.toml"));
    assert!(
        cargo.contains(
            "default-features = false, features = [\"builtin-all\", \"loader-embedded\"]"
        )
    );
    assert!(cargo.contains("path = "));
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn sealing_keeps_package_identity_and_dependencies() {
    use hiko_compile::package::{
        ModuleCatalog, ModuleSources, PackageDefinition, PackageOwner, PinnedSource,
    };
    let options = BuildVmOptions {
        lock: Some(repo().join("hiko.lock.toml")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("catalog-cache").join("not-created")),
        ..BuildVmOptions::default()
    };
    let sealed = collect_sealed(&options, &[], &Host::default()).unwrap();
    let owner = sealed
        .modules
        .iter()
        .find(|m| m.import_name == "Std.Option")
        .unwrap()
        .owner
        .clone();
    assert_eq!(owner.name(), "Std");
    assert_ne!(owner, PackageOwner::project(&repo()).unwrap());
    let modules: Vec<_> = sealed.modules.iter().filter(|m| m.owner == owner).collect();
    let hashes = modules
        .iter()
        .map(|m| {
            (
                m.import_name.strip_prefix("Std.").unwrap().to_string(),
                m.blake3.clone(),
            )
        })
        .collect();
    let sources = modules
        .iter()
        .map(|m| {
            (
                m.import_name.strip_prefix("Std.").unwrap().to_string(),
                m.source.clone(),
            )
        })
        .collect();
    let catalog = ModuleCatalog::new(vec![PackageDefinition {
        owner: owner.clone(),
        dependencies: Default::default(),
        sources: ModuleSources::Pinned {
            hashes,
            source: PinnedSource::Embedded(sources),
        },
    }])
    .unwrap();
    let module = catalog.resolve(Some(&owner), "Proj.Option").unwrap();
    assert_eq!(module.identity().owner(), &owner);
    assert_eq!(
        module.read_source().unwrap(),
        read(repo().join("libraries/Std-v0.1.0/modules/Option.hml"))
    );
    assert!(!options.cache_dir.unwrap().exists());
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn script_only_seals_reached_modules_and_refuses_stale_output() {
    let dir = temp_dir("project-only");
    let entry = dir.join("main.hml");
    let out = dir.join("out");
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        script: Some(entry.clone()),
        out_dir: Some(out.clone()),
        hiko_path: Some(repo()),
        ..BuildVmOptions::default()
    };
    write(&entry, "import Proj.Net.Client").unwrap();
    write(&dir.join("hiko.toml"), "[project]\nname = 'app'").unwrap();
    write(&dir.join("src/Unused.hml"), "unexpected secret").unwrap();
    let module = dir.join("src/Net/Client.hml");
    let generate = || generate(&options, &config(), &Host::default());
    for (bad, expected) in [
        ("val x =", "parse error"),
        ("val x = 1 + true", "type mismatch"),
        ("import __Builtin.String", "cannot import"),
        ("import Std.Option", "not embedded"),
    ] {
        write(&module, bad).unwrap();
        let error = generate().unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(!out.exists());
    }
    let source = "structure Client = struct val n = 1 end";
    write(&module, source).unwrap();
    generate().unwrap();
    assert_eq!(read(out.join("sealed/project/0.hml")), source);
    assert_eq!(fs::read_dir(out.join("sealed/project")).unwrap().count(), 1);
    let metadata = read(out.join("src/embedded.rs"));
    assert!(metadata.contains("Proj.Net.Client"));
    assert!(!metadata.contains(&*dir.to_string_lossy()));
    assert!(!metadata.contains("Unused"));
    write(&out.join("src/main.rs"), "preserve me").unwrap();
    assert!(generate().unwrap_err().contains("fresh output directory"));
    assert_eq!(read(out.join("src/main.rs")), "preserve me");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn sealed_script_must_compile_with_only_the_embedded_sources() {
    let dir = temp_dir("missing-module");
    // No --lock: Std.Option is not embedded, so build-vm refuses.
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        script: Some(script_project(&dir)),
        out_dir: Some(dir.join("out")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
        ..BuildVmOptions::default()
    };
    let err =
        generate(&options, &config(), &Host::default()).expect_err("Std.Option is not embedded");
    assert!(err.contains("not embedded in this artifact"), "{err}");
    assert!(!dir.join("out").exists(), "nothing is written on failure");
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
#[ignore = "builds the generated script-argument binary"]
fn generated_script_argument_binary_rejects_internal_imports() {
    let dir = temp_dir("script-arg");
    let options = sealing(repo().join("hiko.lock.toml"), dir.join("script-arg"));
    let out = generate(&options, &config(), &Host::default()).unwrap();
    assert!(
        std::process::Command::new(env!("CARGO"))
            .args(["build", "--quiet"])
            .current_dir(&out)
            .status()
            .unwrap()
            .success()
    );
    let script = dir.join("entry.hml");
    write(&script, "import __Builtin.String").unwrap();
    let run = std::process::Command::new(out.join("target/debug/script-arg"))
        .arg(script)
        .output()
        .unwrap();
    assert!(!run.status.success());
    let message = String::from_utf8_lossy(&run.stderr);
    assert!(
        message.contains("cannot import `__Builtin.String`"),
        "{message}"
    );
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn lock_only_artifact_reads_scripts_but_embeds_modules() {
    let dir = temp_dir("lock-only");
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        lock: Some(repo().join("hiko.lock.toml")),
        out_dir: Some(dir.join("out")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
        ..BuildVmOptions::default()
    };
    let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
    let main = read(out.join("src/main.rs"));
    assert!(main.contains("compile_file_with_options"));
    assert!(main.contains("embedded: Some(&embedded::SOURCES)"));
    assert!(
        !read(out.join("src/embedded.rs")).contains("files"),
        "sealed sources hold only modules"
    );
}

#[cfg(all(feature = "loader-integrity-blake3", feature = "loader-embedded"))]
#[test]
fn lock_must_be_the_projects_lockfile() {
    let dir = temp_dir("other-lock");
    let other = dir.join("release.lock.toml");
    fs::copy(repo().join("hiko.lock.toml"), &other).unwrap();
    fs::copy(repo().join("hiko.toml"), dir.join("hiko.toml")).unwrap();
    // The project's own lockfile, which hiko.toml names.
    fs::copy(repo().join("hiko.lock.toml"), dir.join("hiko.lock.toml")).unwrap();
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        lock: Some(other),
        out_dir: Some(dir.join("out")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
        ..BuildVmOptions::default()
    };
    let err =
        generate(&options, &config(), &Host::default()).expect_err("release.lock.toml is not used");
    assert!(
        err.contains("is not the lockfile its project uses"),
        "{err}"
    );
}

#[test]
fn unsealed_build_refuses_a_directory_with_a_sealed_one() {
    let dir = temp_dir("stale");
    let out = dir.join("out");
    write(&out.join("build.rs"), "fn main() {}").unwrap();
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        out_dir: Some(out),
        ..BuildVmOptions::default()
    };
    let err = generate(&options, &config(), &Host::default()).expect_err("stale build.rs");
    assert!(err.contains("holds a sealed build"), "{err}");
}

#[test]
fn package_names_are_valid_cargo_names() {
    assert_eq!(package_name(Path::new("hiko-vm-reader")), "hiko-vm-reader");
    assert_eq!(package_name(Path::new("vm.sealed")), "vm-sealed");
    assert_eq!(package_name(Path::new("my vm")), "my-vm");
    assert_eq!(package_name(Path::new("1st")), "hiko-vm-1st");
    assert!(!package_name(Path::new(".")).is_empty());
    assert_eq!(package_name(Path::new("build")), "hiko-vm-build");
    assert_eq!(package_name(Path::new("self")), "hiko-vm-self");
}

#[test]
fn unknown_extensions_are_refused() {
    let config = RunConfig::from_toml("[extensions.nope]\n").unwrap();
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        out_dir: Some(temp_dir("unknown-ext").join("out")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
        ..BuildVmOptions::default()
    };
    let err = generate(&options, &config, &Host::default()).expect_err("nope is not an extension");
    assert!(
        err.contains("extension 'nope' is not in this build"),
        "{err}"
    );
}

#[cfg(all(
    feature = "loader-integrity-blake3",
    feature = "loader-embedded",
    feature = "builtin-stdio",
    feature = "builtin-dict"
))]
/// Builds the generated crate with cargo (about a minute):
/// `cargo test -p hiko-cli build_vm -- --ignored`.
#[test]
#[ignore]
fn sealed_artifact_builds_runs_and_refuses_tampering() {
    use hiko_compile::compiler::{Compiler, ModuleLoaderOptions};
    use hiko_syntax::{lexer::Lexer, parser::Parser};
    let dir = temp_dir("e2e");
    let app = dir.join("app");
    let script = app.join("main.hml");
    write(&app.join("hiko.toml"), "[project]\nname = 'app'").unwrap();
    fs::copy(repo().join("hiko.lock.toml"), app.join("hiko.lock.toml")).unwrap();
    write(
        &app.join("src/Shared.hml"),
        r#"import Std.Stdio
structure Shared = struct datatype Ticket = Ticket of Int fun get (Ticket n) = n end
val _ = Stdio.println "shared""#,
    )
    .unwrap();
    write(
        &app.join("src/Net/Client.hml"),
        r#"import Proj.Shared
import Std.Stdio
structure Client = struct val ticket = Shared.Ticket 42 end
val _ = Stdio.println "client""#,
    )
    .unwrap();
    let source = r#"import Proj.Net.Client
import Proj.Shared (type Ticket, get)
import Std.Option (type Option)
import Std.Stdio
import Std.Dict
val ticket : Ticket = Client.ticket
val value : Option(Int) = Dict.get "ticket" (Dict.insert "ticket" (get ticket) (Dict.empty ()))
val _ = Stdio.println (if Option.is_some value then "sealed: some" else "sealed: none")"#;
    write(&script, source).unwrap();
    let program = Parser::new(Lexer::new(source, 0).tokenize().unwrap())
        .parse_program()
        .unwrap();
    let (direct, _) = Compiler::compile_file_with_options(
        program,
        &script,
        ModuleLoaderOptions {
            local_package_root: Some(repo().join("libraries")),
            ..Default::default()
        },
    )
    .unwrap();
    let mut vm = hiko_vm::vm::VM::new(direct);
    vm.set_fuel(1_000_000);
    vm.enable_output_capture();
    vm.run().unwrap();
    let expected = vm.get_output().concat();
    assert_eq!(expected, "shared\nclient\nsealed: some\n");
    let options = BuildVmOptions {
        config_path: "run.toml".into(),
        lock: Some(repo().join("hiko.lock.toml")),
        script: Some(script),
        hiko_path: Some(repo()),
        out_dir: Some(dir.join("hiko-vm-e2e")),
        local_package_root: Some(repo().join("libraries")),
        cache_dir: Some(temp_dir("cache")),
    };
    let out = generate(&options, &config(), &Host::default()).unwrap_or_else(|e| panic!("{e}"));
    fs::remove_dir_all(&app).unwrap();
    let cargo = || {
        std::process::Command::new(env!("CARGO"))
            .args(["build", "--offline", "--release", "--quiet"])
            .current_dir(&out)
            .output()
            .unwrap()
    };
    // Simulate a change between the build script's verification and rustc.
    let entry = out.join("sealed/main.hml");
    let original = read(entry.clone());
    let build = out.join("build.rs");
    let verifier = read(build.clone());
    let module = module_file(&out, "Std.Option");
    let source = read(module.clone());
    let shared = out.join("sealed/project/1.hml");
    let shared_source = read(shared.clone());
    assert!(shared_source.contains("structure Shared"));
    let race = format!(
        r#"{}
            std::fs::write("sealed/main.hml", "val _ = ()").unwrap();
            std::fs::write("sealed/project/1.hml", "val _ = ()").unwrap();
            std::fs::write({:?}, "val _ = ()").unwrap(); }}"#,
        verifier.trim_end().strip_suffix('}').unwrap(),
        module
    );
    fs::write(&build, race).unwrap();
    let built = cargo();
    assert!(built.status.success(), "{built:?}");
    assert_eq!(read(entry.clone()), "val _ = ()");
    assert_eq!(read(module.clone()), "val _ = ()");
    assert_eq!(read(shared.clone()), "val _ = ()");
    fs::write(&shared, &shared_source).unwrap();
    fs::write(module, source).unwrap();
    fs::write(entry, original).unwrap();
    fs::write(build, verifier).unwrap();
    let binary = out.join("target/release/hiko-vm-e2e");
    // An empty HOME: no module cache to fall back on.
    let home = dir.join("empty-home");
    fs::create_dir(&home).unwrap();
    let run = || {
        let output = std::process::Command::new(&binary)
            .current_dir(&dir)
            .env("HOME", &home)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    };
    run();
    for root in [&dir, &app, &home.join(".hiko/lib-cache")] {
        write(&root.join("hiko.toml"), "[project]\nname = 'poison'").unwrap();
        write(&root.join("src/Shared.hml"), "not valid Hiko!").unwrap();
    }
    run();
    let refused = std::process::Command::new(&binary)
        .arg("x.hml")
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));

    for file in [
        shared,
        out.join("sealed/main.hml"),
        module_file(&out, "Std.Option"),
    ] {
        let original = read(file.clone());
        fs::write(&file, format!("{original}(* tampered *)\n")).unwrap();
        let refused = cargo();
        let error = String::from_utf8_lossy(&refused.stderr);
        let path = file
            .strip_prefix(&out)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        assert!(
            !refused.status.success() && error.contains(&format!("{path} does not match")),
            "{refused:?}"
        );
        fs::write(file, original).unwrap();
    }

    // Even valid replacements on disk cannot fill a missing table entry.
    write(&dir.join("src/Shared.hml"), &shared_source).unwrap();
    let table = out.join("src/embedded.rs");
    let metadata = read(table.clone()).replace("Proj.Shared", "Proj.Absent");
    write(&table, &metadata).unwrap();
    let built = cargo();
    assert!(built.status.success(), "{built:?}");
    let missing = std::process::Command::new(&binary)
        .current_dir(&dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        !missing.status.success() && missing.stdout.is_empty(),
        "{missing:?}"
    );
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("missing embedded project module 'Proj.Shared'"),
        "{missing:?}"
    );
    fs::remove_dir_all(dir).unwrap();
}
