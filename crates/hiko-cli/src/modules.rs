use serde::Serialize;

use super::{Host, ManifestSource, parse_flag_value, resolve_policy_from_manifest};

pub const USAGE: &str = "hiko modules [--config <hiko.toml> [--policy <name>]] [--json]";

#[derive(Serialize)]
struct Module {
    name: &'static str,
    provider: &'static str,
}

pub fn list(host: &Host, args: &[String]) -> Result<(), String> {
    let (mut manifest, mut policy, mut json) = (None, None, false);
    let mut i = 0;
    while i < args.len() {
        if manifest.is_none()
            && let Some((path, n)) = parse_flag_value(args, "--config", i, USAGE)
        {
            manifest = Some(path);
            i += n;
        } else if policy.is_none()
            && let Some((name, n)) = parse_flag_value(args, "--policy", i, USAGE)
        {
            policy = Some(name);
            i += n;
        } else if !json && args[i] == "--json" {
            json = true;
            i += 1;
        } else {
            return Err(USAGE.into());
        }
    }
    let (scope, extensions) = if let Some(path) = manifest {
        // Parser and provider errors can quote policy values. Inventory must
        // not echo them, even on failure.
        let policy =
            resolve_policy_from_manifest(path.as_ref(), ManifestSource::ExplicitConfig, policy)
                .map_err(|_| "cannot resolve policy; check --config and --policy")?;
        let text = std::fs::read_to_string(policy.policy_path)
            .map_err(|_| "cannot read the selected policy; check the manifest path")?;
        let config = hiko_vm::config::RunConfig::from_toml(&text)
            .map_err(|_| "invalid policy; check the selected policy's TOML")?;
        let selected = host.configured(&config).map_err(
            |_| "unavailable extension or invalid extension table; check the build and policy",
        )?;
        ("enabled", selected.extensions())
    } else if policy.is_some() {
        return Err(format!("--policy needs --config; {USAGE}"));
    } else {
        ("compiled", host.linked.clone())
    };
    let mut modules: Vec<_> = extensions
        .into_iter()
        .flat_map(|ext| {
            ext.modules.iter().map(|&(name, _)| Module {
                name,
                provider: ext.name,
            })
        })
        .collect();
    modules.sort_unstable_by_key(|m| m.name);
    if json {
        println!("{}", serde_json::json!({"scope":scope,"modules":modules}));
    } else {
        for module in modules {
            println!("{}\t{}", module.name, module.provider);
        }
    }
    Ok(())
}
