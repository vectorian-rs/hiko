use tree_sitter::Node;

use crate::{DynError, invalid_input, parse_source};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ExportItem {
    pub(super) kind: &'static str,
    pub(super) name: String,
    pub(super) detail: Option<String>,
}

pub(super) fn extract_exports(
    source: &str,
    module_name: &str,
) -> Result<Vec<ExportItem>, DynError> {
    let tree = parse_source(source, "extracting exports")?;
    let root = tree.root_node();
    let structures = root
        .named_children(&mut root.walk())
        .filter(|node| node.kind() == "structure_declaration")
        .collect::<Vec<_>>();

    let structure = structures
        .iter()
        .copied()
        .find(|node| field_text(*node, "name", source).as_deref() == Some(module_name))
        .or_else(|| {
            if structures.len() == 1 {
                structures.first().copied()
            } else {
                None
            }
        });

    let Some(structure) = structure else {
        if structures.is_empty() {
            return Ok(Vec::new());
        }
        let names = structures
            .iter()
            .filter_map(|node| field_text(*node, "name", source))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(invalid_input(format!(
            "expected structure named '{module_name}', found structures: {names}"
        ))
        .into());
    };

    let mut exports = Vec::new();
    for child in structure.named_children(&mut structure.walk()) {
        match child.kind() {
            "function_declaration" => {
                for binding in child.named_children(&mut child.walk()) {
                    if binding.kind() != "function_binding" {
                        continue;
                    }

                    if let Some(name) = field_text(binding, "name", source) {
                        exports.push(ExportItem {
                            kind: "fun",
                            name,
                            detail: None,
                        });
                    }
                }
            }
            "value_declaration" => {
                if let Some(pattern) = child.child_by_field_name("pattern")
                    && let Some(name) = export_name_from_pattern(pattern, source)
                {
                    exports.push(ExportItem {
                        kind: "val",
                        name,
                        detail: None,
                    });
                }
            }
            "datatype_declaration" => {
                let detail = child
                    .named_children(&mut child.walk())
                    .filter(|node| node.kind() == "constructor_declaration")
                    .filter_map(|node| field_text(node, "name", source))
                    .collect::<Vec<_>>()
                    .join(" | ");

                if let Some(name) = field_text(child, "name", source) {
                    exports.push(ExportItem {
                        kind: "datatype",
                        name,
                        detail: (!detail.is_empty()).then_some(detail),
                    });
                }
            }
            kind => {
                let export_kind = match kind {
                    "value_rec_declaration" => "val rec",
                    "type_alias_declaration" => "type",
                    "effect_declaration" => "effect",
                    _ => continue,
                };
                if let Some(name) = field_text(child, "name", source) {
                    exports.push(ExportItem {
                        kind: export_kind,
                        name,
                        detail: None,
                    });
                }
            }
        }
    }

    Ok(exports)
}

fn export_name_from_pattern(pattern: Node<'_>, source: &str) -> Option<String> {
    if matches!(pattern.kind(), "identifier" | "upper_identifier") {
        return Some(node_text(pattern, source));
    }

    for child in pattern.named_children(&mut pattern.walk()) {
        if let Some(name) = export_name_from_pattern(child, source) {
            return Some(name);
        }
    }

    None
}

fn field_text(node: Node<'_>, field_name: &str, source: &str) -> Option<String> {
    node.child_by_field_name(field_name)
        .map(|child| node_text(child, source))
}

fn node_text(node: Node<'_>, source: &str) -> String {
    source[node.byte_range()].to_owned()
}

#[cfg(test)]
mod tests {
    use super::extract_exports;

    #[test]
    fn extract_exports_finds_functions_and_datatypes() {
        let source = "\
structure Option = struct
  datatype Option(a) = None | Some of a
  fun is_some x = true
  val default = None
end
";
        let exports = extract_exports(source, "Option").unwrap();
        assert!(
            exports
                .iter()
                .any(|item| item.kind == "datatype" && item.name == "Option")
        );
        assert!(
            exports
                .iter()
                .any(|item| item.kind == "fun" && item.name == "is_some")
        );
        assert!(
            exports
                .iter()
                .any(|item| item.kind == "val" && item.name == "default")
        );
    }

    #[test]
    fn extract_exports_includes_constructor_reexports() {
        let source = "structure Json = struct
            type Json = BuiltinJson.Json
            val JNull = BuiltinJson.JNull
            val JInt = BuiltinJson.JInt
            end";
        let exports = extract_exports(source, "Json").unwrap();
        for name in ["JNull", "JInt"] {
            assert!(
                exports
                    .iter()
                    .any(|item| item.kind == "val" && item.name == name)
            );
        }
    }

    #[test]
    fn extract_exports_uses_structure_matching_module_name() {
        let source = "\
structure FiberInternal = struct
  fun helper x = x
end

structure Fiber = struct
  type T(a) = Pid(a)
  fun spawn f = f ()
end
";
        let exports = extract_exports(source, "Fiber").unwrap();
        assert!(
            exports
                .iter()
                .any(|item| item.kind == "type" && item.name == "T")
        );
        assert!(
            exports
                .iter()
                .any(|item| item.kind == "fun" && item.name == "spawn")
        );
        assert!(!exports.iter().any(|item| item.name == "helper"));
    }
}
