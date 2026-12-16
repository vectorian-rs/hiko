const PROVIDER: hiko_cli::Provider =
    hiko_cli::provider!("fixture", "extensions/fixture", fixture::FIXTURE);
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
    hiko_cli::run(providers, None);
}
