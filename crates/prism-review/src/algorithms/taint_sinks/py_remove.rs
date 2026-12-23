//! `remove(..)` in Python: a file removal only when a file system does it (#1158).
//!
//! The standard library removes a file with `os.remove`; every other `x.remove(v)` of the
//! pinned repositories is a collection. So this name is judged the other way round from its
//! neighbours: an unknown receiver says nothing. A file system is `os` under any import name,
//! or a receiver whose own name, or a value or type it is given in the file, is called one.

use super::callee::{args, walk, Callee, Src};
use super::py_scope::{resolve, PyBind};
use super::python::{is_collection, last_segment, Facts};
use super::SinkHit;
use tree_sitter::Node;

/// Last word of a name that stands for a file system (`self._fs`, `tf.io.gfile`, `smbclient`).
const WORDS: &[&str] = &["fs", "vfs", "hdfs", "s3fs", "gcsfs", "ftp", "smb", "gfile"];
/// Ends of longer names (`SFTPClient`, `AbstractFileSystem`, `file_storage`).
const ENDS: &[&str] = &["sftp", "filesystem", "file_system", "storage"];

/// The last segment of a dotted name is `os` or names a file system. Whole words only:
/// `prefs`, `supported_os` and the plural `storages` are lists.
fn names_file_system(name: &str) -> bool {
    let name = last_segment(name).to_ascii_lowercase();
    if name == "os" {
        return true;
    }
    let name = name
        .strip_suffix("client")
        .unwrap_or(&name)
        .trim_end_matches('_');
    let word = name.rsplit('_').next().unwrap_or(name);
    WORDS.contains(&word) || ENDS.iter().any(|e| name.ends_with(e))
}

/// A name, or the module or member it is imported from, is called a file system.
fn name_is_file_system(facts: &Facts, name: &str) -> bool {
    names_file_system(name)
        || names_file_system(facts.module_of(name))
        || facts
            .names
            .get(name)
            .is_some_and(|(_, orig)| names_file_system(orig))
}

/// `value` is a file system by its spelling: a name or field, or a call named after one
/// (`ssh.open_sftp()`), also through a `from_..` constructor (`SFTPClient.from_transport(t)`).
/// What a file system returns (`fs.listdir(d)`) is not one.
fn is_file_system(p: Src<'_>, facts: &Facts, value: Node<'_>) -> bool {
    match value.kind() {
        "identifier" => name_is_file_system(facts, p.node_text(&value)),
        "attribute" => value
            .child_by_field_name("attribute")
            .is_some_and(|a| names_file_system(p.node_text(&a))),
        "parenthesized_expression" | "await" => value
            .named_child(0)
            .is_some_and(|v| is_file_system(p, facts, v)),
        "call" => value.child_by_field_name("function").is_some_and(|f| {
            let maker = f
                .child_by_field_name("attribute")
                .is_some_and(|a| p.node_text(&a).starts_with("from_"));
            let named = if maker {
                f.child_by_field_name("object").unwrap_or(f)
            } else {
                f
            };
            is_file_system(p, facts, named)
        }),
        _ => false,
    }
}

/// A type annotation mentions a file system (`paramiko.SFTPClient`, `Optional["FileSystem"]`).
fn type_is_file_system(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(names_file_system)
}

/// Some binding of the spelling `receiver` in the file gives it a file system. File-wide and
/// by spelling, one of several values is enough: a doubt keeps the report.
fn is_given_file_system(p: Src<'_>, facts: &Facts, receiver: Node<'_>) -> bool {
    let name = p.node_text(&receiver);
    let is = |n: Option<Node<'_>>| n.is_some_and(|n| p.node_text(&n) == name);
    let fs = |n: Option<Node<'_>>| n.is_some_and(|n| is_file_system(p, facts, n));
    let typed = |n: Node<'_>| {
        n.child_by_field_name("type")
            .is_some_and(|t| type_is_file_system(p.node_text(&t)))
    };
    let mut root = receiver;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    let mut found = false;
    walk(root, &mut |n| {
        found |= match n.kind() {
            "assignment" => {
                let (left, right) = (
                    n.child_by_field_name("left"),
                    n.child_by_field_name("right"),
                );
                if is(left) {
                    typed(n) || fs(right)
                } else {
                    // `target, y = os, 1`: the value at the same place.
                    let (Some(l), Some(r)) = (left, right) else {
                        return;
                    };
                    matches!(l.kind(), "pattern_list" | "tuple_pattern")
                        && matches!(r.kind(), "expression_list" | "tuple")
                        && l.named_child_count() == r.named_child_count()
                        && (0..l.named_child_count())
                            .any(|i| is(l.named_child(i)) && fs(r.named_child(i)))
                }
            }
            "named_expression" => {
                is(n.child_by_field_name("name")) && fs(n.child_by_field_name("value"))
            }
            "as_pattern" => {
                let target = n
                    .child_by_field_name("alias")
                    .and_then(|t| t.named_child(0));
                is(target) && fs(n.named_child(0))
            }
            "typed_parameter" => is(n.named_child(0)) && typed(n),
            "typed_default_parameter" => is(n.child_by_field_name("name")) && typed(n),
            _ => false,
        };
    });
    found
}

/// A bare `remove(..)` that is the one of `os`: imported from it, or `remove = os.remove`.
fn bare_is_file_removal(p: Src<'_>, facts: &Facts, c: &Callee<'_>, module: Option<&str>) -> bool {
    if let Some(module) = module {
        return names_file_system(module);
    }
    let Some(callee) = c.call.child_by_field_name("function") else {
        return false;
    };
    match resolve(p, callee, p.node_text(&callee)) {
        PyBind::Unresolved => facts.wildcards.iter().any(|m| names_file_system(m)),
        PyBind::Assigned(v) => v
            .child_by_field_name("object")
            .is_some_and(|o| is_file_system(p, facts, o)),
        _ => false,
    }
}

/// `module` is the one a bare callee is imported from.
pub(super) fn classify(
    p: Src<'_>,
    facts: &Facts,
    c: &Callee<'_>,
    module: Option<&str>,
) -> Option<SinkHit> {
    let removes = match c.receiver {
        None => bare_is_file_removal(p, facts, c, module),
        Some(r) => {
            !is_collection(p, r)
                && (is_file_system(p, facts, r) || is_given_file_system(p, facts, r))
        }
    };
    (removes && !args(c.call).is_empty()).then(|| SinkHit::new("py-file-remove", "CWE-22"))
}
