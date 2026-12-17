use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::{
    DynError, escape_html,
    package::{ModuleInfo, PackageInfo},
};

const DOCGEN_CSS_PATH: &str = "_assets/docgen.css";
pub(super) const DOCGEN_CSS: &str = r#":root {
  color-scheme: light;
  --bg: #f8f4ec;
  --panel: #fffdf9;
  --text: #201b15;
  --muted: #6c6356;
  --line: #ddd2bf;
  --accent: #7a331b;
  --accent-soft: #f6e4d7;
  --code-bg: #fff9f1;
  --code-line: #eadbc8;
  --tok-keyword: #8f2d15;
  --tok-comment: #8f806f;
  --tok-string: #26665a;
  --tok-string-special: #4a5ec9;
  --tok-string-escape: #4a5ec9;
  --tok-punctuation-special: #7a331b;
  --tok-number: #8e5b00;
  --tok-number-float: #8e5b00;
  --tok-constant-builtin-boolean: #4b3fb5;
  --tok-type-definition: #7d3a96;
  --tok-type: #1e5a99;
  --tok-constructor: #8b4d13;
  --tok-function-special: #9f2246;
  --tok-function: #9f2246;
  --tok-module: #1f5f9e;
  --tok-namespace: #6a2f88;
  --tok-variable: #201b15;
  --tok-variable-member: #8f2d15;
}

body {
  margin: 0;
  font-family: "Iowan Old Style", "Palatino Linotype", "Book Antiqua", Georgia, serif;
  background: linear-gradient(180deg, #fffaf2 0%, var(--bg) 100%);
  color: var(--text);
}

main {
  max-width: 980px;
  margin: 0 auto;
  padding: 48px 20px 64px;
}

h1, h2 {
  font-weight: 600;
  margin-bottom: 0.45rem;
}

p, li, td {
  line-height: 1.55;
}

.eyebrow {
  color: var(--accent);
  font-size: 0.92rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  margin-bottom: 8px;
}

.panel {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 16px;
  padding: 20px 22px;
  box-shadow: 0 10px 30px rgba(41, 28, 16, 0.06);
  margin-top: 20px;
}

.meta {
  color: var(--muted);
  font-size: 0.95rem;
}

table {
  width: 100%;
  border-collapse: collapse;
}

th, td {
  padding: 12px 10px;
  border-top: 1px solid var(--line);
  text-align: left;
  vertical-align: top;
}

thead th {
  border-top: 0;
  color: var(--muted);
  font-size: 0.93rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
}

pre, code {
  font-family: "SFMono-Regular", "Menlo", "Consolas", monospace;
}

code {
  background: var(--accent-soft);
  border-radius: 6px;
  padding: 0.12rem 0.35rem;
  font-size: 0.95em;
  word-break: break-all;
}

pre.code-block {
  margin: 0;
  background: var(--code-bg);
  border: 1px solid var(--code-line);
  border-radius: 12px;
  padding: 14px 16px;
  overflow-x: auto;
  line-height: 1.45;
}

pre.code-block code {
  background: transparent;
  border-radius: 0;
  padding: 0;
  word-break: normal;
}

.siglist {
  list-style: none;
  margin: 0;
  padding: 0;
}

.siglist li {
  border-top: 1px solid var(--line);
  padding: 12px 0;
}

.siglist li:first-child {
  border-top: 0;
  padding-top: 0;
}

a {
  color: var(--accent);
  text-decoration: none;
}

a:hover {
  text-decoration: underline;
}

.tok-keyword { color: var(--tok-keyword); font-weight: 700; }
.tok-comment { color: var(--tok-comment); font-style: italic; }
.tok-string { color: var(--tok-string); }
.tok-string-special { color: var(--tok-string-special); }
.tok-string-escape { color: var(--tok-string-escape); }
.tok-punctuation-special { color: var(--tok-punctuation-special); }
.tok-number { color: var(--tok-number); }
.tok-number-float { color: var(--tok-number-float); }
.tok-constant-builtin-boolean { color: var(--tok-constant-builtin-boolean); font-weight: 700; }
.tok-type-definition { color: var(--tok-type-definition); }
.tok-type { color: var(--tok-type); }
.tok-constructor { color: var(--tok-constructor); }
.tok-function-special { color: var(--tok-function-special); font-weight: 700; }
.tok-function { color: var(--tok-function); }
.tok-module { color: var(--tok-module); font-weight: 700; }
.tok-namespace { color: var(--tok-namespace); }
.tok-variable { color: var(--tok-variable); }
.tok-variable-member { color: var(--tok-variable-member); }
"#;

pub(super) fn write_shared_assets(libraries_root: &Path) -> Result<(), DynError> {
    let assets_dir = libraries_root.join("_assets");
    fs::create_dir_all(&assets_dir)?;
    fs::write(assets_dir.join("docgen.css"), DOCGEN_CSS)?;
    Ok(())
}

pub(super) fn write_root_index(
    libraries_root: &Path,
    packages: &[PackageInfo],
) -> Result<(), DynError> {
    let mut rows = String::new();
    for package in packages {
        let manifest_link = format!("./{}/package.toml", package.dir_name);
        let package_link = format!("./{}/index.html", package.dir_name);
        let modules_link = format!("./{}/modules/index.html", package.dir_name);
        write!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td><a href=\"{}\">{}</a></td><td><a href=\"{}\">package.toml</a></td><td><a href=\"{}\">modules/</a></td></tr>",
            escape_html(&package.manifest.name),
            escape_html(&package.manifest.version),
            package_link,
            escape_html(&package.dir_name),
            manifest_link,
            modules_link
        )?;
    }

    let html = page_shell(
        "Hiko Library Store",
        "./_assets/docgen.css",
        "<div class=\"eyebrow\">Hiko libraries</div><h1>Published packages</h1><p>Static package roots served over HTTP. The loader fetches raw <code>.hml</code> module files; this HTML layer is for humans browsing the store.</p>",
        &format!(
            "<section class=\"panel\"><h2>Packages</h2><table><thead><tr><th>Package</th><th>Version</th><th>Directory</th><th>Manifest</th><th>Modules</th></tr></thead><tbody>{}</tbody></table></section>",
            rows
        ),
    );

    fs::write(libraries_root.join("index.html"), html)?;
    Ok(())
}

pub(super) fn write_package_index(
    libraries_root: &Path,
    package: &PackageInfo,
) -> Result<(), DynError> {
    let stylesheet = rel_link(&package.dir, &libraries_root.join(DOCGEN_CSS_PATH))?;
    let package_page_title = format!("{} {}", package.manifest.name, package.manifest.version);
    let mut rows = String::new();

    for module in &package.modules {
        let import_name = format!("{}.{}", package.manifest.name, module.name);
        let docs_cell = if module.docs_exists {
            format!(
                "<a href=\"./modules/{name}.html\">{name}.html</a>",
                name = escape_html(&module.name)
            )
        } else {
            "—".to_string()
        };

        write!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td><a href=\"./modules/{name}.source.html\">source.html</a></td><td><a href=\"./modules/{name}.hml\">{name}.hml</a></td><td><code title=\"{}\">{}</code></td></tr>",
            escape_html(&import_name),
            docs_cell,
            escape_html(&module.hash),
            escape_html(&trim_hash(&module.hash)),
            name = escape_html(&module.name)
        )?;
    }

    let header = format!(
        "<div class=\"eyebrow\"><a href=\"../index.html\">Library store</a></div><h1>{}</h1><p>Published package root for <code>{}</code>. The manifest is the authoritative list of importable modules and their BLAKE3 hashes.</p>",
        escape_html(&package_page_title),
        escape_html(&package.dir_name)
    );
    let body = format!(
        "<section class=\"panel\"><h2>Package manifest</h2><p class=\"meta\">Raw manifest: <a href=\"./package.toml\">package.toml</a></p><p><code>name = \"{}\"</code><br><code>version = \"{}\"</code></p></section>\
         <section class=\"panel\"><h2>Modules</h2><table><thead><tr><th>Import</th><th>Docs</th><th>Highlighted source</th><th>Raw file</th><th>BLAKE3</th></tr></thead><tbody>{}</tbody></table></section>",
        escape_html(&package.manifest.name),
        escape_html(&package.manifest.version),
        rows
    );

    fs::write(
        package.dir.join("index.html"),
        page_shell(&package_page_title, &stylesheet, &header, &body),
    )?;
    Ok(())
}

pub(super) fn write_modules_index(
    libraries_root: &Path,
    package: &PackageInfo,
) -> Result<(), DynError> {
    let stylesheet = rel_link(&package.modules_dir, &libraries_root.join(DOCGEN_CSS_PATH))?;
    let mut rows = String::new();

    for module in &package.modules {
        let import_name = format!("{}.{}", package.manifest.name, module.name);
        let docs_cell = if module.docs_exists {
            format!(
                "<a href=\"./{name}.html\">{name}.html</a>",
                name = escape_html(&module.name)
            )
        } else {
            "—".to_string()
        };

        write!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td><a href=\"./{name}.source.html\">{name}.source.html</a></td><td><a href=\"./{name}.hml\">{name}.hml</a></td><td><code title=\"{}\">{}</code></td></tr>",
            escape_html(&import_name),
            docs_cell,
            escape_html(&module.hash),
            escape_html(&trim_hash(&module.hash)),
            name = escape_html(&module.name)
        )?;
    }

    let header = format!(
        "<div class=\"eyebrow\"><a href=\"../index.html\">{} {}</a></div><h1>modules/</h1><p>Raw module files served for named imports plus syntax-highlighted source pages generated from the Tree-sitter grammar.</p>",
        escape_html(&package.manifest.name),
        escape_html(&package.manifest.version)
    );
    let body = format!(
        "<section class=\"panel\"><h2>Module files</h2><table><thead><tr><th>Import</th><th>Docs</th><th>Highlighted source</th><th>Raw file</th><th>BLAKE3</th></tr></thead><tbody>{}</tbody></table></section>",
        rows
    );

    fs::write(
        package.modules_dir.join("index.html"),
        page_shell(
            &format!(
                "{} {} modules/",
                package.manifest.name, package.manifest.version
            ),
            &stylesheet,
            &header,
            &body,
        ),
    )?;
    Ok(())
}

pub(super) fn write_module_source_page(
    libraries_root: &Path,
    package: &PackageInfo,
    module: &ModuleInfo,
) -> Result<(), DynError> {
    let stylesheet = rel_link(&package.modules_dir, &libraries_root.join(DOCGEN_CSS_PATH))?;
    let import_name = format!("{}.{}", package.manifest.name, module.name);
    let docs_meta = if module.docs_exists {
        format!(
            "Narrative docs: <a href=\"./{name}.html\">{name}.html</a><br>",
            name = escape_html(&module.name)
        )
    } else {
        String::new()
    };

    let exports = if module.exports.is_empty() {
        "<p class=\"meta\">No exported declarations were detected.</p>".to_string()
    } else {
        let mut items = String::new();
        for export in &module.exports {
            let detail = export
                .detail
                .as_ref()
                .map(|detail| format!(" <span class=\"meta\">{}</span>", escape_html(detail)))
                .unwrap_or_default();
            write!(
                items,
                "<li><code>{}</code> <strong>{}</strong>{}</li>",
                export.kind,
                escape_html(&export.name),
                detail
            )?;
        }
        format!("<ul class=\"siglist\">{}</ul>", items)
    };

    let header = format!(
        "<div class=\"eyebrow\"><a href=\"./index.html\">{} modules</a></div><h1>{}</h1><p>Syntax-highlighted source generated from <code>tree-sitter-hiko</code>.</p>",
        escape_html(&package.manifest.name),
        escape_html(&import_name)
    );
    let body = format!(
        "<section class=\"panel\"><h2>Use</h2><pre class=\"code-block\"><code><span class=\"tok-keyword\">import</span> <span class=\"tok-namespace\">{}</span>.<span class=\"tok-module\">{}</span></code></pre><p class=\"meta\">{}Raw source: <a href=\"./{}.hml\">{}.hml</a><br>BLAKE3: <code title=\"{}\">{}</code></p></section>\
         <section class=\"panel\"><h2>Detected exports</h2>{}</section>\
         <section class=\"panel\"><h2>Source</h2><pre class=\"code-block\"><code>{}</code></pre></section>",
        escape_html(&package.manifest.name),
        escape_html(&module.name),
        docs_meta,
        escape_html(&module.name),
        escape_html(&module.name),
        escape_html(&module.hash),
        escape_html(&trim_hash(&module.hash)),
        exports,
        module.highlighted_html
    );

    fs::write(
        &module.source_page_path,
        page_shell(
            &format!("{} source", import_name),
            &stylesheet,
            &header,
            &body,
        ),
    )?;
    Ok(())
}

fn page_shell(title: &str, stylesheet_href: &str, header: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><link rel=\"stylesheet\" href=\"{}\"></head><body><main>{}{}</main></body></html>",
        escape_html(title),
        escape_html(stylesheet_href),
        header,
        body
    )
}

fn trim_hash(hash: &str) -> String {
    if hash.len() <= 23 {
        return hash.to_owned();
    }

    let prefix = &hash[..15];
    let suffix = &hash[hash.len() - 8..];
    format!("{prefix}...{suffix}")
}

fn rel_link(from_dir: &Path, to_file: &Path) -> Result<String, DynError> {
    let from = fs::canonicalize(from_dir)?;
    let to = fs::canonicalize(to_file)?;

    let from_parts = path_parts(&from);
    let to_parts = path_parts(&to);

    let common_prefix_len = from_parts
        .iter()
        .zip(&to_parts)
        .take_while(|(left, right)| left == right)
        .count();

    let mut result_parts = Vec::new();
    for _ in common_prefix_len..from_parts.len() {
        result_parts.push("..".to_owned());
    }
    for part in &to_parts[common_prefix_len..] {
        result_parts.push(part.clone());
    }

    if result_parts.is_empty() {
        Ok(".".to_owned())
    } else {
        Ok(result_parts.join("/"))
    }
}

fn path_parts(path: &Path) -> Vec<String> {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::trim_hash;

    #[test]
    fn trim_hash_shortens_for_display() {
        let hash = "blake3:321a2d3733c2d1b68f38373e53f963c3ea3b2a36b37a275a5a4be063357d2b46";
        assert_eq!(trim_hash(hash), "blake3:321a2d37...357d2b46");
    }
}
