//! Route obstructions that can affect a Python constructor proof without being parsed.

use crate::ast::ParsedFile;
use crate::languages::Language;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn is_import_file(name: &str) -> bool {
    [".py", ".pyc", ".so", ".pyd"]
        .iter()
        .any(|ext| name.ends_with(ext))
}

pub(super) fn add_cache_identity(
    hashes: &mut BTreeMap<String, String>,
    files: &BTreeMap<String, ParsedFile>,
    paths: Option<&BTreeSet<String>>,
) {
    const KEY: &str = "python-source-inventory";
    hashes.remove(KEY);
    if !files.values().any(|file| file.language == Language::Python) {
        return;
    }
    let Some(paths) = paths else {
        hashes.insert(KEY.into(), "listing-unavailable".into());
        return;
    };
    let imported = if paths
        .iter()
        .any(|path| root_obstruction(path).is_some() && !files.contains_key(path))
    {
        import_roots(files)
    } else {
        BTreeSet::new()
    };
    let mut unparsed = paths
        .iter()
        .filter(|path| !files.contains_key(*path))
        .filter(|path| {
            root_obstruction(path).is_none_or(|name| {
                imported.contains(name)
                    || !path.ends_with('/')
                        && files
                            .range(format!("{name}/")..)
                            .next()
                            .is_some_and(|(file, _)| {
                                file.starts_with(name)
                                    && file.as_bytes().get(name.len()) == Some(&b'/')
                            })
            })
        })
        .peekable();
    if unparsed.peek().is_some() {
        let mut digest = Sha256::new();
        for path in unparsed {
            digest.update(path.as_bytes());
            digest.update([0]);
        }
        hashes.insert(KEY.into(), format!("{:x}", digest.finalize()));
    }
}

// Nested paths also inform alternate module roots. Filter only root entries.
fn root_obstruction(path: &str) -> Option<&str> {
    let folder = path.strip_suffix('/');
    let path = folder.unwrap_or(path);
    if path.contains('/') {
        return None;
    }
    folder.or_else(|| path.split('.').next())
}

fn import_roots(files: &BTreeMap<String, ParsedFile>) -> BTreeSet<&str> {
    let mut roots = BTreeSet::new();
    for (path, file) in files {
        if file.language != Language::Python || !file.source.contains("import") {
            continue;
        }
        let mut pending = vec![file.tree.root_node()];
        while let Some(node) = pending.pop() {
            let mut cursor = node.walk();
            match node.kind() {
                "import_from_statement" => {
                    if let Some(name) = node.child_by_field_name("module_name") {
                        let name = file.node_text(&name);
                        if name.starts_with('.') {
                            if let Some((root, _)) = path.split_once('/') {
                                roots.insert(root);
                            }
                        } else if let Some(root) = name.split('.').next() {
                            roots.insert(root.trim());
                        }
                    }
                }
                "import_statement" => {
                    for name in node.children_by_field_name("name", &mut cursor) {
                        let name = name.child_by_field_name("name").unwrap_or(name);
                        if let Some(root) = file.node_text(&name).split('.').next() {
                            roots.insert(root.trim());
                        }
                    }
                }
                "future_import_statement" => {
                    roots.insert("__future__");
                }
                _ => pending.extend(node.named_children(&mut cursor)),
            }
        }
    }
    roots
}
