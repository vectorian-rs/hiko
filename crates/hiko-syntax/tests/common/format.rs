use super::common::normalized_ast;
use hiko_syntax::{format::format_source, lexer::Lexer};

// Only gaps between tokens (including EOF) contain comments. In particular,
// delimiters inside strings and templates belong to the token, not the gap.
fn comments(source: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut end = 0;
    for token in Lexer::new(source, 0).tokenize().expect("already parsed") {
        let mut gap = source[end..token.span.start as usize].trim_start();
        end = token.span.end as usize;
        while !gap.is_empty() {
            // Split adjacent comments but preserve nested ones verbatim.
            let mut depth = 1;
            let mut i = 2;
            while depth > 0 {
                match &gap.as_bytes()[i..] {
                    [b'(', b'*', ..] => {
                        depth += 1;
                        i += 2;
                    }
                    [b'*', b')', ..] => {
                        depth -= 1;
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            out.push(&gap[..i]);
            gap = gap[i..].trim_start();
        }
    }
    out
}

#[test]
fn comments_ignore_literals_and_keep_nested_text() {
    let source = r#"(* a (* b *) c *)(* d *) val s = "(*" val t = $"*)" (* end *)"#;
    assert_eq!(
        comments(source),
        ["(* a (* b *) c *)", "(* d *)", "(* end *)"]
    );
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
