//! Public source interfaces, not runtime behavior or proof of opacity. Value
//! schemes expand transparent aliases; type rows pin kind and arity, not RHS.
//! For example, Issue.Action expands to Github.Issue:ActionRep in a scheme,
//! but ActionRep is not an export. Review fixture edits against declarations
//! and typed clients, never by accepting a fresh dump.
use super::*;
use hiko_builtin_meta::BuiltinTypeSignature;
use hiko_types::ty::{Scheme, Type};
use std::collections::{BTreeMap, BTreeSet};

// Mirror the registrations in extensions/hiko-ext-{aws,github}/src/lib.rs
// and wire signatures in crates/hiko-vm/src/extension/provider.rs. Only the
// real wrapper sources are loaded; neither the VM nor the providers are linked.
fn providers() -> ExtensionSurface {
    let mut surface = ExtensionSurface::default();
    let mut register = |requires: ExtensionRequires,
                        types: &[&'static str],
                        builtins: &[(&'static str, &'static str)]| {
        surface.provenance.push(ExtensionProvenance {
            extension: requires.extension,
            types: types.to_vec(),
            builtins: builtins.iter().map(|(name, _)| *name).collect(),
        });
        surface.types.extend_from_slice(types);
        surface.modules.extend_from_slice(requires.modules);
        surface.requires.push(requires);
        for &(name, ty) in builtins {
            surface
                .builtins
                .push((name, BuiltinTypeSignature { vars: &[], ty }));
        }
    };
    register(
        ExtensionRequires {
            extension: "aws",
            modules: &[
                (
                    "Aws.Config",
                    include_str!("../../../../../extensions/hiko-ext-aws/src/Config.hml"),
                ),
                (
                    "Aws.S3",
                    include_str!("../../../../../extensions/hiko-ext-aws/src/S3.hml"),
                ),
                (
                    "Aws.SQS",
                    include_str!("../../../../../extensions/hiko-ext-aws/src/SQS.hml"),
                ),
                (
                    "Aws.CloudWatch",
                    include_str!("../../../../../extensions/hiko-ext-aws/src/CloudWatch.hml"),
                ),
            ],
            imports: &["Std.Result", "Std.Option"],
        },
        &[
            "aws_config",
            "aws_s3_client",
            "aws_sqs_client",
            "aws_cloudwatch_client",
        ],
        &[
            ("aws_config_sso_profile", "string -> aws_config"),
            ("aws_s3_client", "aws_config -> aws_s3_client"),
            (
                "aws_s3_list_buckets",
                "aws_s3_client -> ((string * string Option.option * string Option.option) list, int * string Option.option) Result.result",
            ),
            ("aws_sqs_client", "aws_config -> aws_sqs_client"),
            (
                "aws_sqs_list_queues",
                "aws_sqs_client -> (string list, int * string Option.option) Result.result",
            ),
            (
                "aws_cloudwatch_client",
                "aws_config -> aws_cloudwatch_client",
            ),
            (
                "aws_cloudwatch_describe_alarms",
                "aws_cloudwatch_client -> ((string * string * string * string Option.option * string Option.option) list, int * string Option.option) Result.result",
            ),
        ],
    );
    register(
        ExtensionRequires {
            extension: "github",
            modules: &[(
                "Github.Issue",
                include_str!("../../../../../extensions/hiko-ext-github/src/Issue.hml"),
            )],
            imports: &["Std.Result", "Std.List", "Std.Option"],
        },
        &[],
        &[
            (
                "github_issue_create",
                "string * string * string -> (string, int * int * int) Result.result",
            ),
            (
                "github_issue_view",
                "string * int -> (string, int * int * int) Result.result",
            ),
            (
                "github_issue_update",
                "string * int * (int * string) list -> (string, int * int * int) Result.result",
            ),
            (
                "github_issue_list",
                "string -> (string, int * int * int) Result.result",
            ),
        ],
    );
    surface
}

fn signature(mut scheme: Scheme, owners: &HashMap<u64, String>) -> String {
    // Rename by first occurrence, including nested and repeated variables.
    fn visit(ty: &mut Type, vars: &mut HashMap<u32, u32>, owners: &HashMap<u64, String>) {
        match ty {
            Type::Var(id) => {
                let next = vars.len() as u32;
                *id = *vars.entry(*id).or_insert(next);
            }
            Type::Con(name) | Type::App(name, _) => {
                if let Some(key) = name.strip_prefix("$source") {
                    let (id, path) = key.split_once(':').unwrap();
                    *name = format!("{}:{path}", owners[&id.parse::<u64>().unwrap()]);
                }
                if let Type::App(_, args) = ty {
                    for arg in args {
                        visit(arg, vars, owners);
                    }
                }
            }
            Type::Tuple(items) => {
                for item in items {
                    visit(item, vars, owners);
                }
            }
            Type::Record(fields) => {
                for (_, field) in fields {
                    visit(field, vars, owners);
                }
            }
            Type::Arrow(a, b) => {
                visit(a, vars, owners);
                visit(b, vars, owners);
            }
            Type::Range(_) => {}
        }
    }
    let mut vars = HashMap::new();
    visit(&mut scheme.ty, &mut vars, owners);
    assert!(
        vars.keys().all(|id| scheme.vars.contains(id)),
        "free variable: {scheme:?}"
    );
    scheme.ty.to_string()
}

#[test]
fn public_library_inventory() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let entry = root.join("inventory.hml");
    let cache = unique_temp_dir("inventory");
    let options = ModuleLoaderOptions {
        local_package_root: Some(root.join("libraries")),
        cache_dir: Some(cache.clone()),
        extensions: providers(),
        ..Default::default()
    };
    let mut modules = BTreeMap::new();
    for module in Compiler::locked_module_sources(&entry, options.clone()).unwrap() {
        let name = module.import_name;
        assert_eq!(module.owner.name(), name.split_once('.').unwrap().0);
        assert!(modules.insert(name, module.owner).is_none());
    }
    assert_eq!(modules.len(), 39);
    for &(name, _) in &options.extensions.modules {
        let package = name.split_once('.').unwrap().0;
        let owner = PackageOwner::extension(&package.to_ascii_lowercase(), package);
        assert!(modules.insert(name.to_owned(), owner).is_none());
    }
    let mut expected = BTreeMap::new();
    let mut names = BTreeSet::new();
    for row in include_str!("public_library_inventory.txt").lines() {
        let (key, signature) = row
            .split_once(": ")
            .expect("module namespace name: signature");
        names.insert(key.split_once(' ').unwrap().0);
        assert!(
            expected.insert(key, signature).is_none(),
            "duplicate fixture key: {key}"
        );
    }
    assert_eq!(
        modules.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        names
    );
    let source = modules
        .keys()
        .map(|m| format!("import {m}\n"))
        .collect::<String>();
    let (mut compiler, decls) =
        Compiler::prepare_entry(parse_program(&source), root, Some(entry), options);
    compiler.compile_entry(&decls).unwrap();
    std::fs::remove_dir_all(cache).unwrap();
    // Synthetic wrappers are public. Only the raw builtin bridges are not.
    let mut owners = HashMap::new();
    for (key, module) in &compiler.imported_programs {
        if module.builtin_module.is_some() {
            continue;
        }
        let name = &module.source_label;
        let owner = modules
            .remove(name)
            .unwrap_or_else(|| panic!("unexpected module {name}"));
        assert_eq!(key.owner.as_ref(), Some(&owner), "{name}");
        assert!(owners.insert(module.source_id, name.clone()).is_none());
    }
    assert!(modules.is_empty(), "missing imports: {modules:?}");
    let mut differences = Vec::new();
    let mut check = |key: String, actual: String| match expected.remove(key.as_str()) {
        None => differences.push(format!("unexpected export {key}: {actual}")),
        Some(want) if want != actual => {
            differences.push(format!("changed {key}: expected {want}, got {actual}"))
        }
        _ => {}
    };
    for module in compiler.imported_programs.values() {
        if module.builtin_module.is_some() {
            continue;
        }
        let owner = &module.source_label;
        for (name, arity, alias) in module.interface.exported_types() {
            let kind = if alias { "alias" } else { "named" };
            check(format!("{owner} type {name}"), format!("{kind}/{arity}"));
        }
        for name in module.interface.value_names() {
            let scheme = compiler
                .infer_ctx
                .lookup_type(name)
                .unwrap_or_else(|| panic!("missing {name}"));
            check(format!("{owner} value {name}"), signature(scheme, &owners));
        }
    }
    for (key, want) in expected {
        differences.push(format!("missing export {key}: {want}"));
    }
    differences.sort();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
