mod exports;
mod highlight;
mod narrative;
mod package;
mod pages;

use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};

use tree_sitter::{Parser, Tree};
use tree_sitter_hiko::LANGUAGE;

type DynError = Box<dyn Error>;

const DEFAULT_LIBRARIES_DIR: &str = "libraries";

fn main() -> Result<(), DynError> {
    let libraries_root = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_LIBRARIES_DIR));

    generate_docs(&libraries_root)
}

fn generate_docs(libraries_root: &Path) -> Result<(), DynError> {
    let mut packages = package::collect_packages(libraries_root)?;
    packages.sort_by(|a, b| {
        a.manifest
            .name
            .cmp(&b.manifest.name)
            .then_with(|| a.manifest.version.cmp(&b.manifest.version))
    });

    pages::write_shared_assets(libraries_root)?;
    pages::write_root_index(libraries_root, &packages)?;

    for package in &packages {
        pages::write_package_index(libraries_root, package)?;
        pages::write_modules_index(libraries_root, package)?;

        for module in &package.modules {
            narrative::rewrite_narrative_doc_page(module)?;
            pages::write_module_source_page(libraries_root, package, module)?;
        }
    }

    Ok(())
}

fn invalid_input(message: impl Into<String>) -> std::io::Error {
    std::io::Error::other(message.into())
}

fn parse_source(source: &str, action: &str) -> Result<Tree, DynError> {
    let mut parser = Parser::new();
    parser.set_language(&LANGUAGE.into())?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| invalid_input("tree-sitter-hiko returned no parse tree"))?;

    if tree.root_node().has_error() {
        return Err(invalid_input(format!(
            "tree-sitter-hiko reported syntax errors while {action}"
        ))
        .into());
    }

    Ok(tree)
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::{LANGUAGE, escape_html, narrative::NARRATIVE_DOC_CSS_PATCH, pages::DOCGEN_CSS};
    use tree_sitter::Query;
    use tree_sitter_hiko::HIGHLIGHTS_QUERY;

    #[test]
    fn every_highlight_capture_has_a_css_rule() {
        let query = Query::new(&LANGUAGE.into(), HIGHLIGHTS_QUERY).unwrap();
        for name in query.capture_names() {
            let rule = format!(".tok-{} {{", name.replace('.', "-"));
            assert!(DOCGEN_CSS.contains(&rule), "DOCGEN_CSS lacks {rule}");
            assert!(
                NARRATIVE_DOC_CSS_PATCH.contains(&rule),
                "NARRATIVE_DOC_CSS_PATCH lacks {rule}"
            );
        }
    }

    #[test]
    fn escape_html_handles_markup() {
        assert_eq!(escape_html("<&>"), "&lt;&amp;&gt;");
    }
}
