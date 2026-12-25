//! Types embedded in struct literals whose method set is not in the package index.

use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::GoOwnerIdentity;
use crate::type_providers::go::type_alias::{GoAliasResolver, SignatureImportMemo};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn embeds(
    files: &BTreeMap<String, ParsedFile>,
    imports: &SignatureImportMemo<'_>,
    aliases: &GoAliasResolver,
) -> BTreeSet<GoOwnerIdentity> {
    let mut out = BTreeSet::new();
    for (file, parsed) in files {
        if parsed.language != Language::Go {
            continue;
        }
        let root = parsed.tree.root_node();
        let mut cursor = root.walk();
        loop {
            let node = cursor.node();
            if node.kind() == "field_declaration" && node.child_by_field_name("name").is_none() {
                if let Some(ty) = node.child_by_field_name("type") {
                    let raw = parsed.node_text(&ty);
                    let base = raw.split_once('[').map_or(raw, |(base, _)| base);
                    let indexed_struct = node
                        .parent()
                        .and_then(|list| list.parent())
                        .and_then(|structure| structure.parent())
                        .is_some_and(|spec| {
                            matches!(spec.kind(), "type_spec" | "type_alias")
                                && spec.child_by_field_name("type_parameters").is_none()
                                && spec
                                    .parent()
                                    .and_then(|decl| decl.parent())
                                    .is_some_and(|scope| scope.kind() == "source_file")
                                && base == raw
                        });
                    if !indexed_struct {
                        if let Ok((_, owner)) =
                            aliases.resolve_embedded_owner(base, file, imports.get(file))
                        {
                            out.insert(owner);
                        }
                    }
                }
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break;
                }
            }
            if cursor.node() == root {
                break;
            }
        }
    }
    out
}
