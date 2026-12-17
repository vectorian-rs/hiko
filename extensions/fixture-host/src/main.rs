use hiko_cli::Provider;

const DIR: &str = "extensions/fixture";
const HASH: &str = env!("FIXTURE_SOURCE");
const PROVIDER: Provider = Provider::new(&fixture_signal::FIXTURE_EXPORT, DIR, HASH);
const ABSOLUTE: Provider =
    Provider::new(&fixture_signal::FIXTURE_EXPORT, env!("FIXTURE_DIR"), HASH);
const INVALID: Provider = Provider::new(&fixture_signal::FIXTURE_EXPORT, "../fixture", HASH);
const DUPLICATE_FEATURE: Provider = Provider::new(&fixture_signal::DUPLICATE_FEATURE, DIR, HASH);
const BAD: Provider = Provider::new(&fixture_signal::BAD_EXPORT, DIR, HASH);

// Both exports name the same extension. Recombining them must not be valid.
static MIXED: fixture_signal::Export = fixture_signal::Export {
    path: fixture_signal::BAD_EXPORT.path,
    ..fixture_signal::FIXTURE_EXPORT
};

const MIXED_PROVIDER: Provider = Provider::new(&MIXED, DIR, HASH);

fn main() {
    let providers: &'static [_] = match std::env::var("FIXTURE_REGISTRATION").as_deref() {
        Ok("absolute") => &[ABSOLUTE],
        Ok("duplicate") => &[PROVIDER, PROVIDER],
        Ok("signature") => &[BAD],
        Ok("feature") => &[DUPLICATE_FEATURE],
        Ok("mixed") => &[MIXED_PROVIDER],
        Ok("invalid") => &[INVALID],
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
