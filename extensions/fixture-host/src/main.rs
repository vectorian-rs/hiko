use hiko_cli::Provider;

const DIR: &str = "extensions/fixture";
const HASH: &str = env!("FIXTURE_SOURCE");
const PROVIDER: Provider = Provider::new(&fixture::FIXTURE_EXPORT, DIR, HASH);
const INVALID: Provider = Provider::new(&fixture::FIXTURE_EXPORT, "../fixture", HASH);
const BAD: Provider = Provider::new(&fixture::BAD_EXPORT, DIR, HASH);

// Both exports name the same extension. Recombining them must not be valid.
static MIXED: fixture::Export = fixture::Export {
    path: fixture::BAD_EXPORT.path,
    ..fixture::FIXTURE_EXPORT
};

const MIXED_PROVIDER: Provider = Provider::new(&MIXED, DIR, HASH);

fn main() {
    let providers: &'static [_] = match std::env::var("FIXTURE_REGISTRATION").as_deref() {
        Ok("duplicate") => &[PROVIDER, PROVIDER],
        Ok("signature") => &[BAD],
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
