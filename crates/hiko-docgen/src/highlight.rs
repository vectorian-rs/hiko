use std::fmt::Write as _;

use streaming_iterator::StreamingIterator;
use tree_sitter::{Query, QueryCursor};
use tree_sitter_hiko::HIGHLIGHTS_QUERY;

use crate::{DynError, escape_html, parse_source};

#[derive(Debug)]
struct HighlightSpan {
    start: usize,
    end: usize,
    order: usize,
    class_name: String,
}

pub(super) fn highlight_source(source: &str) -> Result<String, DynError> {
    let tree = parse_source(source, "parsing module source")?;
    let language = tree.language();
    let query = Query::new(&language, HIGHLIGHTS_QUERY)?;
    let capture_names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut spans = Vec::new();
    let mut order = 0usize;

    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
    while let Some(query_match) = matches.next() {
        for capture in query_match.captures {
            let range = capture.node.byte_range();
            if range.is_empty() {
                continue;
            }

            spans.push(HighlightSpan {
                start: range.start,
                end: range.end,
                order,
                class_name: capture_names[capture.index as usize].replace('.', "-"),
            });
            order += 1;
        }
    }

    spans.sort_by(|left, right| {
        left.start
            .cmp(&right.start)
            .then_with(|| right.end.cmp(&left.end))
            .then_with(|| right.order.cmp(&left.order))
    });

    let mut html = String::with_capacity(source.len() + spans.len() * 24);
    let mut cursor = 0usize;

    for span in spans {
        if span.start < cursor {
            continue;
        }

        html.push_str(&escape_html(&source[cursor..span.start]));
        write!(
            html,
            "<span class=\"tok-{}\">{}</span>",
            span.class_name,
            escape_html(&source[span.start..span.end])
        )?;
        cursor = span.end;
    }

    html.push_str(&escape_html(&source[cursor..]));
    Ok(html)
}

#[cfg(test)]
mod tests {
    use super::highlight_source;

    #[test]
    fn highlights_ranges_and_whole_literals() {
        let html = highlight_source(
            r#"type All = Int range Int.min .. Int.max
val range = case 1 of _n in Natural => _n | bad => bad
val xs = (0wxFF, 1.2E+4, #"a")"#,
        )
        .unwrap();
        for (class, text, count) in [
            ("type", "Int", 3),
            ("keyword", "range", 1),
            ("punctuation-special", "..", 1),
            ("number", "min", 1),
            ("number", "max", 1),
            ("variable", "range", 1),
            ("variable", "_n", 2),
            ("variable", "bad", 2),
            ("number", "0wxFF", 1),
            ("number-float", "1.2E+4", 1),
            ("string-special", "#&quot;a&quot;", 1),
        ] {
            let span = format!(r#"<span class="tok-{class}">{text}</span>"#);
            assert_eq!(html.matches(&span).count(), count, "{span} in {html}");
        }
    }

    #[test]
    fn highlight_source_emits_token_classes() {
        let html = highlight_source("structure Option = struct val x = 1 end").unwrap();
        assert!(html.contains("tok-keyword"));
        assert!(html.contains("tok-module"));
        assert!(html.contains("tok-number"));
    }

    #[test]
    fn highlight_source_marks_qualified_values_and_record_fields() {
        let html = highlight_source("val x = (List.map, {name = 1}, r.name)").unwrap();
        assert!(
            html.contains(r#"<span class="tok-variable-member">map</span>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="tok-variable">r</span>"#),
            "{html}"
        );
        assert_eq!(
            html.matches(r#"tok-variable-member">name<"#).count(),
            2,
            "{html}"
        );
    }
}
