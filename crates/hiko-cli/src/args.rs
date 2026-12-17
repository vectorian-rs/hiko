use std::process;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ScriptOptions {
    pub(super) config_path: Option<String>,
    pub(super) policy_name: Option<String>,
    pub(super) script_path: Option<String>,
    pub(super) strict: bool,
    /// Worker threads for the threaded runtime.
    pub(super) workers: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FmtOptions {
    pub(super) check: bool,
    pub(super) recurse: bool,
    pub(super) paths: Vec<String>,
}

/// Parses `<flag> <value>` or `<flag>=<value>` starting at `args[index]`.
///
/// Returns `None` when `args[index]` is not `flag`. Otherwise returns the value
/// and the number of arguments consumed. A missing or empty value prints
/// `usage` and exits.
pub(super) fn parse_flag_value<'a>(
    args: &'a [String],
    flag: &str,
    index: usize,
    usage: &str,
) -> Option<(&'a str, usize)> {
    let arg = &args[index];
    let (value, consumed) = if arg == flag {
        (args.get(index + 1).map(String::as_str), 2)
    } else {
        let value = arg
            .strip_prefix(flag)
            .and_then(|rest| rest.strip_prefix('='))?;
        (Some(value), 1)
    };
    match value {
        Some(value) if !value.is_empty() => Some((value, consumed)),
        _ => {
            eprintln!("{usage}");
            process::exit(1);
        }
    }
}

pub(super) fn parse_script_args(
    args: &[String],
    usage: &str,
    require_script: bool,
) -> ScriptOptions {
    let mut config_path = None;
    let mut policy_name = None;
    let mut script_path = None;
    let mut strict = false;
    let mut workers = 1;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if let Some((value, consumed)) = parse_flag_value(args, "--config", i, usage) {
            config_path = Some(value.to_string());
            i += consumed;
        } else if let Some((value, consumed)) = parse_flag_value(args, "--policy", i, usage) {
            policy_name = Some(value.to_string());
            i += consumed;
        } else if let Some((value, consumed)) = parse_flag_value(args, "--workers", i, usage) {
            workers = match value.parse::<usize>() {
                Ok(n) if n > 0 => n,
                _ => {
                    eprintln!("--workers expects a positive integer, got '{value}'");
                    eprintln!("{usage}");
                    process::exit(1);
                }
            };
            i += consumed;
        } else if arg == "--strict" {
            strict = true;
            i += 1;
        } else if arg.starts_with('-') {
            eprintln!("Unknown option: {arg}");
            eprintln!("{usage}");
            process::exit(1);
        } else {
            if script_path.is_some() {
                eprintln!("Unexpected extra argument: {arg}");
                eprintln!("{usage}");
                process::exit(1);
            }
            script_path = Some(arg.clone());
            i += 1;
        }
    }

    if require_script && script_path.is_none() {
        eprintln!("{usage}");
        process::exit(1);
    }

    ScriptOptions {
        config_path,
        policy_name,
        script_path,
        strict,
        workers,
    }
}

pub(super) fn parse_run_args(args: &[String]) -> ScriptOptions {
    parse_script_args(
        args,
        "Usage: hiko run [--config <hiko.toml>] [--policy <name>] [--strict] [--workers <n>] [file.hml]",
        false,
    )
}

pub(super) fn parse_check_args(args: &[String]) -> ScriptOptions {
    parse_script_args(
        args,
        "Usage: hiko check [--config <hiko.toml>] [--policy <name>] [--strict] <file.hml>",
        true,
    )
}

pub(super) fn parse_fmt_args(args: &[String]) -> FmtOptions {
    let usage = "Usage: hiko fmt [--check] [--recurse] <file.hml|dir>...";
    let mut check = false;
    let mut recurse = false;
    let mut paths = Vec::new();

    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--recurse" => recurse = true,
            _ if arg.starts_with('-') => {
                eprintln!("Unknown option: {arg}");
                eprintln!("{usage}");
                process::exit(1);
            }
            _ => paths.push(arg.clone()),
        }
    }

    if paths.is_empty() {
        eprintln!("{usage}");
        process::exit(1);
    }

    FmtOptions {
        check,
        recurse,
        paths,
    }
}

pub(super) fn parse_inspect_work_args(args: &[String]) -> String {
    let usage = "Usage: hiko inspect-work <file.hml>";
    if args.len() != 1 || args[0].starts_with('-') {
        eprintln!("{usage}");
        process::exit(1);
    }
    args[0].clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_run_args_file_only() {
        let args = vec!["script.hml".to_string()];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: None,
                policy_name: None,
                script_path: Some("script.hml".to_string()),
                strict: false,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_run_args_config_and_file() {
        let args = vec![
            "--config".to_string(),
            "hiko.toml".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: Some("hiko.toml".to_string()),
                policy_name: None,
                script_path: Some("script.hml".to_string()),
                strict: false,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_run_args_inline_config() {
        let args = vec!["--config=hiko.toml".to_string(), "script.hml".to_string()];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: Some("hiko.toml".to_string()),
                policy_name: None,
                script_path: Some("script.hml".to_string()),
                strict: false,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_run_args_with_strict() {
        let args = vec![
            "--strict".to_string(),
            "--config=hiko.toml".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: Some("hiko.toml".to_string()),
                policy_name: None,
                script_path: Some("script.hml".to_string()),
                strict: true,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_check_args_with_config_and_strict() {
        let args = vec![
            "--config".to_string(),
            "hiko.toml".to_string(),
            "--strict".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_check_args(&args),
            ScriptOptions {
                config_path: Some("hiko.toml".to_string()),
                policy_name: None,
                script_path: Some("script.hml".to_string()),
                strict: true,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_fmt_args_file_list() {
        let args = vec![
            "examples/basics/hello.hml".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_fmt_args(&args),
            FmtOptions {
                check: false,
                recurse: false,
                paths: vec![
                    "examples/basics/hello.hml".to_string(),
                    "script.hml".to_string()
                ],
            }
        );
    }

    #[test]
    fn parse_fmt_args_with_check() {
        let args = vec![
            "--check".to_string(),
            "examples/basics/hello.hml".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_fmt_args(&args),
            FmtOptions {
                check: true,
                recurse: false,
                paths: vec![
                    "examples/basics/hello.hml".to_string(),
                    "script.hml".to_string()
                ],
            }
        );
    }

    #[test]
    fn parse_fmt_args_with_recurse() {
        let args = vec!["--recurse".to_string(), "examples".to_string()];
        assert_eq!(
            parse_fmt_args(&args),
            FmtOptions {
                check: false,
                recurse: true,
                paths: vec!["examples".to_string()],
            }
        );
    }

    #[test]
    fn parse_run_args_with_config_and_policy() {
        let args = vec![
            "--config".to_string(),
            "hiko.toml".to_string(),
            "--policy".to_string(),
            "docs-writer".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: Some("hiko.toml".to_string()),
                policy_name: Some("docs-writer".to_string()),
                script_path: Some("script.hml".to_string()),
                strict: false,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_run_args_inline_policy() {
        let args = vec!["--policy=docs-writer".to_string(), "script.hml".to_string()];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: None,
                policy_name: Some("docs-writer".to_string()),
                script_path: Some("script.hml".to_string()),
                strict: false,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_flag_value_ignores_other_flags() {
        let args = vec!["--configuration".to_string(), "x".to_string()];
        assert_eq!(super::parse_flag_value(&args, "--config", 0, "usage"), None);
    }

    #[test]
    fn parse_run_args_with_policy() {
        let args = vec![
            "--policy".to_string(),
            "docs-writer".to_string(),
            "script.hml".to_string(),
        ];
        assert_eq!(
            parse_run_args(&args),
            ScriptOptions {
                config_path: None,
                policy_name: Some("docs-writer".to_string()),
                script_path: Some("script.hml".to_string()),
                strict: false,
                workers: 1,
            }
        );
    }

    #[test]
    fn parse_inspect_work_args_file_only() {
        let args = vec!["examples/limits/work_budget_demo.hml".to_string()];
        assert_eq!(
            parse_inspect_work_args(&args),
            "examples/limits/work_budget_demo.hml".to_string()
        );
    }
}
