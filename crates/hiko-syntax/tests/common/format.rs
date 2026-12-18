use super::common::normalized_ast;
use hiko_syntax::format::format_source;

fn comments(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find("(*") {
        let end = rest[start..]
            .find("*)")
            .map_or(rest.len(), |e| start + e + 2);
        out.push(rest[start..end].trim().to_string());
        rest = &rest[end..];
    }
    out
}

pub fn round_trip(source: &str, before: &str) -> Result<String, String> {
    let once = format_source(source, 0).map_err(|e| format!("format: {e:?}"))?;
    let after = normalized_ast(&once).map_err(|e| format!("formatted compiler: {e}"))?;
    if after != before {
        let at = before
            .lines()
            .zip(after.lines())
            .take_while(|(a, b)| a == b)
            .count();
        return Err(format!(
            "formatted AST line {}: expected {:?}, got {:?}",
            at + 1,
            before.lines().nth(at),
            after.lines().nth(at)
        ));
    }
    if comments(&once) != comments(source) {
        return Err("formatted comments changed".into());
    }
    let twice = format_source(&once, 0).map_err(|e| format!("second format: {e:?}"))?;
    if twice != once {
        return Err("second format: not idempotent".into());
    }
    Ok(once)
}
