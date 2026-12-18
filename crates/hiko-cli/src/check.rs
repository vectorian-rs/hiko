use crate::{
    Host,
    args::ScriptOptions,
    compile::compile_or_exit,
    policy::{load_surface_config, resolve_runtime_surface},
    strict::enforce_strict_or_exit,
};

pub(super) fn check_file(host: &Host, options: &ScriptOptions) {
    let surface = resolve_runtime_surface(options);
    eprintln!("info: {}", surface.describe());
    let path = options
        .script_path
        .as_deref()
        .expect("check requires a script");
    let config = load_surface_config(&surface);
    let compiled = compile_or_exit(path, host.inspect(config.as_ref()));
    if options.strict {
        enforce_strict_or_exit(&compiled, config.as_ref(), &surface);
    }

    println!("OK");
}
