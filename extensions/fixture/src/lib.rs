//! Test-only provider; the compiler and driver know nothing about it.
use hiko_builtin_meta::BuiltinTypeSignature;
pub use hiko_vm::extension::ProviderExport as Export;
use hiko_vm::extension::{Extension, ExtensionBuiltin, ExtensionFn};
use hiko_vm::value::Value;

hiko_vm::export_provider!(
    FIXTURE_EXPORT,
    FIXTURE,
    validate_config,
    ["default", "signal"]
);
hiko_vm::export_provider!(
    BAD_EXPORT,
    BAD_SIGNATURE,
    validate_config,
    ["default", "signal"]
);

hiko_vm::export_provider!(
    DUPLICATE_FEATURE,
    FIXTURE,
    validate_config,
    ["default", "signal", "signal"]
);

pub static FIXTURE: Extension = Extension {
    name: "fixture",
    types: &[],
    builtins: &[ExtensionBuiltin {
        name: "fixture_emit",
        signature: BuiltinTypeSignature {
            vars: &[],
            ty: "int -> int",
        },
        func: ExtensionFn::Sync(|args, _| {
            let Value::Int(42) = args[0] else {
                return Err("expected 42".into());
            };
            println!("fixture:42");
            Ok(args[0])
        }),
    }],
    modules: &[(
        "Fixture.Signal",
        if cfg!(debug_assertions) {
            "structure Signal = struct fun emit x = fixture_emit x end"
        } else {
            "structure Signal = struct fun emit n = fixture_emit n end"
        },
    )],
    requires: &[],
    configure: |table| {
        if std::env::var_os("FIXTURE_TRACE").is_some() {
            eprintln!("fixture:configure");
        }
        validate_config(table)?;
        Ok(std::sync::Arc::new(()))
    },
};

static BAD_SIGNATURE: Extension = Extension {
    builtins: &[ExtensionBuiltin {
        signature: BuiltinTypeSignature {
            vars: &[],
            ty: "int ->",
        },
        ..FIXTURE.builtins[0]
    }],
    ..FIXTURE
};

pub fn validate_config(table: &toml::Value) -> Result<(), String> {
    if !cfg!(feature = "signal") {
        return Err("provider built without signal".into());
    }
    if !table.as_table().is_some_and(|t| t.is_empty()) {
        return Err("expected empty table".into());
    }
    Ok(())
}
