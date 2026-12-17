use std::fs;

use crate::{DynError, highlight::highlight_source, package::ModuleInfo};

const NARRATIVE_DOC_PATCH_MARKER: &str = "hiko-docgen narrative patch";
pub(super) const NARRATIVE_DOC_CSS_PATCH: &str = r#"
    /* hiko-docgen narrative patch */
    pre.code-block code { background: transparent; border-radius: 0; padding: 0; word-break: normal; }
    .tok-keyword { color: #8f2d15; font-weight: 700; }
    .tok-comment { color: #8f806f; font-style: italic; }
    .tok-string { color: #26665a; }
    .tok-string-special { color: #4a5ec9; }
    .tok-string-escape { color: #4a5ec9; }
    .tok-punctuation-special { color: #7a331b; }
    .tok-number { color: #8e5b00; }
    .tok-number-float { color: #8e5b00; }
    .tok-constant-builtin-boolean { color: #4b3fb5; font-weight: 700; }
    .tok-type-definition { color: #7d3a96; }
    .tok-type { color: #1e5a99; }
    .tok-constructor { color: #8b4d13; }
    .tok-function-special { color: #9f2246; font-weight: 700; }
    .tok-function { color: #9f2246; }
    .tok-module { color: #1f5f9e; font-weight: 700; }
    .tok-namespace { color: #6a2f88; }
    .tok-variable { color: #201b15; }
    .tok-variable-member { color: #8f2d15; }
"#;

pub(super) fn rewrite_narrative_doc_page(module: &ModuleInfo) -> Result<(), DynError> {
    if !module.docs_exists {
        return Ok(());
    }

    let html = fs::read_to_string(&module.docs_path)?;
    let html = ensure_narrative_doc_css_patch(&html);
    let html = highlight_html_code_blocks(&html)?;
    fs::write(&module.docs_path, html)?;
    Ok(())
}

fn ensure_narrative_doc_css_patch(html: &str) -> String {
    let patched = format!("{NARRATIVE_DOC_CSS_PATCH}\n  </style>");
    // An earlier patch runs from its marker line to `</style>`. Replace it so
    // new token rules reach pages that already have one.
    if let Some(marker) = html.find(NARRATIVE_DOC_PATCH_MARKER) {
        let start = html[..marker].rfind('\n').unwrap_or(marker);
        if let Some(end) = html[start..].find("</style>") {
            let end = start + end + "</style>".len();
            return format!("{}{patched}{}", &html[..start], &html[end..]);
        }
    }
    html.replacen("</style>", &patched, 1)
}

fn highlight_html_code_blocks(html: &str) -> Result<String, DynError> {
    let mut output = String::with_capacity(html.len() + html.len() / 4);
    let mut rest = html;

    while let Some(pre_start) = rest.find("<pre") {
        output.push_str(&rest[..pre_start]);
        rest = &rest[pre_start..];

        let Some(pre_tag_end) = rest.find('>') else {
            output.push_str(rest);
            return Ok(output);
        };
        let after_pre = &rest[pre_tag_end + 1..];

        let Some(code_open_start_rel) = after_pre.find("<code") else {
            output.push_str(rest);
            return Ok(output);
        };
        let before_code = &after_pre[..code_open_start_rel];
        if !before_code.trim().is_empty() {
            output.push_str(rest);
            return Ok(output);
        }

        let code_section = &after_pre[code_open_start_rel..];
        let Some(code_tag_end_rel) = code_section.find('>') else {
            output.push_str(rest);
            return Ok(output);
        };
        let code_body = &code_section[code_tag_end_rel + 1..];
        let Some(code_close_rel) = code_body.find("</code>") else {
            output.push_str(rest);
            return Ok(output);
        };
        let inner_html = &code_body[..code_close_rel];
        let after_code = &code_body[code_close_rel + "</code>".len()..];
        let Some(pre_close_rel) = after_code.find("</pre>") else {
            output.push_str(rest);
            return Ok(output);
        };
        let between_code_and_pre = &after_code[..pre_close_rel];
        if !between_code_and_pre.trim().is_empty() {
            output.push_str(rest);
            return Ok(output);
        }

        let raw_code = decode_html_entities(&strip_span_tags(inner_html));
        let highlighted = highlight_source(&raw_code)?;
        output.push_str("<pre class=\"code-block\"><code>");
        output.push_str(&highlighted);
        output.push_str("</code></pre>");
        rest = &after_code[pre_close_rel + "</pre>".len()..];
    }

    output.push_str(rest);
    Ok(output)
}

fn strip_span_tags(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut rest = html;

    loop {
        let open = rest.find("<span");
        let close = rest.find("</span>");

        match (open, close) {
            (Some(open_idx), Some(close_idx)) if close_idx < open_idx => {
                result.push_str(&rest[..close_idx]);
                rest = &rest[close_idx + "</span>".len()..];
            }
            (Some(open_idx), _) => {
                result.push_str(&rest[..open_idx]);
                let after_open = &rest[open_idx..];
                if let Some(tag_end) = after_open.find('>') {
                    rest = &after_open[tag_end + 1..];
                } else {
                    result.push_str(after_open);
                    break;
                }
            }
            (None, Some(close_idx)) => {
                result.push_str(&rest[..close_idx]);
                rest = &rest[close_idx + "</span>".len()..];
            }
            (None, None) => {
                result.push_str(rest);
                break;
            }
        }
    }

    result
}

fn decode_html_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::{
        NARRATIVE_DOC_PATCH_MARKER, decode_html_entities, ensure_narrative_doc_css_patch,
        highlight_html_code_blocks, strip_span_tags,
    };

    #[test]
    fn narrative_doc_patch_is_idempotent() {
        let html = "<style>body { color: black; }\n  </style>";
        let once = ensure_narrative_doc_css_patch(html);
        let twice = ensure_narrative_doc_css_patch(&once);
        assert_eq!(once, twice);
        assert!(once.contains(NARRATIVE_DOC_PATCH_MARKER));
    }

    #[test]
    fn narrative_doc_patch_replaces_an_older_copy() {
        let old = "<style>body {}\n  \n    /* hiko-docgen narrative patch */\n    .tok-old { color: red; }\n\n  </style>\n<p>x</p>";
        let html = ensure_narrative_doc_css_patch(old);
        assert!(!html.contains(".tok-old"), "{html}");
        assert_eq!(html.matches(NARRATIVE_DOC_PATCH_MARKER).count(), 1);
        assert!(html.contains(".tok-string-escape {"), "{html}");
        assert!(html.ends_with("  </style>\n<p>x</p>"), "{html}");
    }

    #[test]
    fn strip_span_tags_removes_existing_highlight_markup() {
        let html =
            "<span class=\"tok-keyword\">import</span> <span class=\"tok-namespace\">Std</span>";
        assert_eq!(strip_span_tags(html), "import Std");
    }

    #[test]
    fn decode_html_entities_restores_source_text() {
        assert_eq!(
            decode_html_entities("&lt;tag attr=&quot;x&quot;&gt;&amp;&#39;"),
            "<tag attr=\"x\">&'"
        );
    }

    #[test]
    fn highlight_html_code_blocks_rewrites_pre_sections() {
        let html = "<pre><code>import Std.Option\nval x = Option.Some 1</code></pre>";
        let output = highlight_html_code_blocks(html).unwrap();
        assert!(output.contains("pre class=\"code-block\""));
        assert!(output.contains("tok-keyword"));
        assert!(output.contains("tok-namespace"));
        assert!(output.contains("tok-module"));
        assert!(output.contains("tok-number"));
    }

    #[test]
    fn highlight_html_code_blocks_is_idempotent_for_already_highlighted_blocks() {
        let html = "<pre class=\"code-block\"><code><span class=\"tok-keyword\">import</span> <span class=\"tok-namespace\">Std</span>.<span class=\"tok-module\">Option</span></code></pre>";
        let output = highlight_html_code_blocks(html).unwrap();
        assert_eq!(output.matches("tok-keyword").count(), 1);
        assert_eq!(output.matches("tok-module").count(), 1);
    }

    #[test]
    fn highlight_html_code_blocks_rewrites_later_plain_blocks_after_highlighted_ones() {
        let html = "\
<pre class=\"code-block\"><code><span class=\"tok-keyword\">import</span> <span class=\"tok-namespace\">Std</span>.<span class=\"tok-module\">Json</span></code></pre>
<pre><code>import Std.Json

val input_json =
  \"{\\\"count\\\":3,\\\"ok\\\":true,\\\"tags\\\":[\\\"ml\\\",\\\"effects\\\"]}\"

val parsed = Json.parse input_json</code></pre>";
        let output = highlight_html_code_blocks(html).unwrap();
        assert_eq!(output.matches("pre class=\"code-block\"").count(), 2);
        assert!(output.contains("parse"));
        assert!(output.contains("tok-string"));
    }
}
