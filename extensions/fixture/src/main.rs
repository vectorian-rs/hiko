const PROVIDER: hiko_cli::Provider = hiko_cli::provider!(
    "fixture",
    "extensions/fixture",
    fixture::FIXTURE,
    fixture::validate_config,
    env!("FIXTURE_SOURCE")
);
static BAD_SIGNATURE: hiko_vm::extension::Extension = hiko_vm::extension::Extension {
    builtins: &[hiko_vm::extension::ExtensionBuiltin {
        signature: hiko_builtin_meta::BuiltinTypeSignature {
            vars: &[],
            ty: "int ->",
        },
        ..fixture::FIXTURE.builtins[0]
    }],
    ..fixture::FIXTURE
};

static INVALID_SIGNATURE: &[hiko_cli::Provider] = &[hiko_cli::Provider {
    extension: &BAD_SIGNATURE,
    ..PROVIDER
}];

fn main() {
    let providers: &'static [_] = match std::env::var("FIXTURE_REGISTRATION").as_deref() {
        Ok("duplicate") => &[PROVIDER, PROVIDER],
        Ok("signature") => INVALID_SIGNATURE,
        Ok("invalid") => &[hiko_cli::Provider {
            export: "invalid!()",
            ..PROVIDER
        }],
        _ => &[PROVIDER],
    };
    let host = if std::env::var_os("FIXTURE_DENY").is_some() {
        hiko_cli::NativeHost::default()
    } else {
        hiko_cli::NativeHost::Trusted {
            max_live_calls: 1,
            max_calls: 1,
        }
    };
    hiko_cli::run(providers, None, host);
}
