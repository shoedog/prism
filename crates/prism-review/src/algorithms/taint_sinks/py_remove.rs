//! `remove(..)` in Python: a file removal only when something says so (#1158).
//!
//! The standard library removes a file with `os.remove`. Nearly every other `x.remove(v)` of the
//! pinned repositories takes an item out of a collection, a relation or an archive; a few are
//! classes that remove a file inside (`mailbox`, mypy's metadata store). So this name needs a
//! reason, where its neighbours fire on an unknown receiver. Each of these is one:
//!
//! - the receiver is `os`, or `os` stands in a value that its spelling is given in the file;
//! - the receiver's own name says file system (`self._fs`, `tf.io.gfile`, `sftp_client`);
//! - the file imports a file-system library, or something whose name says file system;
//! - a bare `remove` is imported from one of these, or given a function that removes files;
//! - the call has a keyword that no collection takes (`path.remove(rec=1)`).
//!
//! `python.rs` asks here last, after its own guards (loggers, proved collections, a `def` of the
//! file), so this module can silence a finding but never add one.

use super::callee::{args, peel, walk, Callee, Src};
use super::python::{last_segment, Facts};
use tree_sitter::Node;

/// Last word of a name that stands for a file system (`self._fs`, `tf.io.gfile`, `smbclient`).
const WORDS: &[&str] = &["fs", "vfs", "hdfs", "s3fs", "gcsfs", "ftp", "smb", "gfile"];
/// Ends of longer names (`SFTPClient`, `AbstractFileSystem`, `file_storage`, `filestorage`).
const ENDS: &[&str] = &["sftp", "filesystem", "file_system", "storage"];
/// Top packages of libraries with a `remove` that removes a file. From knowledge of the
/// libraries: in the pinned repositories only `mailbox` occurs in a file that calls `remove`.
/// Not here: tensorflow (`gfile` says it by name) and libraries whose method is `delete`.
const LIBRARIES: &[&str] = &[
    "adlfs",
    "aioftp",
    "asyncssh",
    "fabric",
    "fs",
    "fsspec",
    "ftputil",
    "gcsfs",
    "mailbox",
    "paramiko",
    "py",
    "pyftpdlib",
    "pysftp",
    "s3fs",
    "smbclient",
    "smbprotocol",
    "supabase",
    "webdav4",
];
/// Functions that remove files, besides `remove` itself.
const REMOVERS: &[&str] = &["unlink", "rmdir", "removedirs", "rmtree"];
/// Keywords of a `remove` that removes a file: `LocalPath.remove(rec, ignore_errors)` of `py` and
/// pytest, `os.remove(path, dir_fd)`.
const KEYWORDS: &[&str] = &["rec", "ignore_errors", "dir_fd"];

/// The last segment of a dotted name says file system: an import, a receiver. A plural (`storages`) and a word that only
/// ends in the letters `fs` (`prefs`) do not.
pub(super) fn names_file_system(name: &str) -> bool {
    let name = last_segment(name).to_ascii_lowercase();
    let name = name
        .strip_suffix("client")
        .unwrap_or(&name)
        .trim_end_matches('_');
    let word = name.rsplit('_').next().unwrap_or(name);
    WORDS.contains(&word) || ENDS.iter().any(|e| name.ends_with(e))
}

/// `module` is a file-system library (or inside one), or its last segment is called one.
pub(super) fn is_file_system_module(module: &str) -> bool {
    LIBRARIES.contains(&module.split('.').next().unwrap_or(module)) || names_file_system(module)
}

/// `node` is `os` under any import name, `aiofiles.os` included, or a field called `os`.
fn is_os(p: Src<'_>, facts: &Facts, node: Node<'_>) -> bool {
    let node = peel(node);
    match node.kind() {
        "identifier" => {
            let name = p.node_text(&node);
            name == "os"
                || last_segment(facts.module_of(name)) == "os"
                || facts.names.get(name).is_some_and(|(_, orig)| orig == "os")
        }
        "attribute" => node
            .child_by_field_name("attribute")
            .is_some_and(|a| p.node_text(&a) == "os"),
        _ => false,
    }
}

/// `node`'s own name says file system: a name or field, or a call named after one
/// (`ssh.open_sftp()`), also through a `from_..` method (`sb.storage.from_("b")`).
fn is_called_file_system(p: Src<'_>, facts: &Facts, node: Node<'_>) -> bool {
    match node.kind() {
        "identifier" => {
            let name = p.node_text(&node);
            names_file_system(name)
                || names_file_system(facts.module_of(name))
                || facts
                    .names
                    .get(name)
                    .is_some_and(|(_, orig)| names_file_system(orig))
        }
        "attribute" => node
            .child_by_field_name("attribute")
            .is_some_and(|a| names_file_system(p.node_text(&a))),
        "parenthesized_expression" | "await" => node
            .named_child(0)
            .is_some_and(|v| is_called_file_system(p, facts, v)),
        "call" => node.child_by_field_name("function").is_some_and(|f| {
            let maker = f
                .child_by_field_name("attribute")
                .is_some_and(|a| p.node_text(&a).starts_with("from_"));
            let named = if maker {
                f.child_by_field_name("object").unwrap_or(f)
            } else {
                f
            };
            is_called_file_system(p, facts, named)
        }),
        _ => false,
    }
}

/// `found` holds for a name or a member that stands by itself anywhere in `value`: not for the
/// object of a member (`os` in `os.environ`), nor for the name of a keyword argument.
fn stands_in(value: Node<'_>, found: &dyn Fn(Node<'_>) -> bool) -> bool {
    let mut any = false;
    walk(value, &mut |n| {
        let (mut whole, mut parent) = (n, n.parent());
        while let Some(up) = parent.filter(|p| p.kind() == "parenthesized_expression") {
            (whole, parent) = (up, up.parent());
        }
        let part = parent.is_some_and(|parent| match parent.kind() {
            "attribute" => whole != value,
            "keyword_argument" => parent.child_by_field_name("name") == Some(n),
            _ => false,
        });
        any |= matches!(n.kind(), "identifier" | "attribute") && !part && found(n);
    });
    any
}

/// The value that a binding of `target` to `value` gives the spelling `name`: the one at the same
/// place when both sides are written out (`c, n = os, 1`), else the whole of it.
fn given<'t>(p: Src<'_>, target: Node<'t>, value: Node<'t>, name: &str) -> Option<Node<'t>> {
    if p.node_text(&target) == name {
        return Some(value);
    }
    if !matches!(
        target.kind(),
        "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern"
    ) {
        return None;
    }
    let children = |n: Node<'t>| n.named_children(&mut n.walk()).collect::<Vec<_>>();
    let (targets, values) = (children(target), children(value));
    let written_out = matches!(value.kind(), "expression_list" | "tuple" | "list")
        && targets.len() == values.len()
        && targets.iter().all(|t| t.kind() != "list_splat_pattern")
        && values.iter().all(|v| v.kind() != "list_splat");
    targets.iter().enumerate().find_map(|(i, t)| {
        let value = if written_out { values[i] } else { value };
        given(p, *t, value, name)
    })
}

/// Some binding of the spelling `name` in the file gives it a value for which `holds`. File-wide
/// and by spelling, one of several values is enough: a doubt keeps the report.
fn some_value(p: Src<'_>, from: Node<'_>, name: &str, holds: &dyn Fn(Node<'_>) -> bool) -> bool {
    let mut root = from;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    let mut found = false;
    walk(root, &mut |n| {
        let field = |f| n.child_by_field_name(f);
        let (target, value) = match n.kind() {
            "assignment" | "for_statement" | "for_in_clause" => (field("left"), field("right")),
            "named_expression" | "default_parameter" | "typed_default_parameter" => {
                (field("name"), field("value"))
            }
            "as_pattern" => (
                field("alias").and_then(|a| a.named_child(0)),
                n.named_child(0),
            ),
            _ => return,
        };
        if let (Some(target), Some(value)) = (target, value) {
            found |= given(p, target, value, name).is_some_and(holds);
        }
    });
    found
}

/// `receiver` may be a file system.
fn is_file_system(p: Src<'_>, facts: &Facts, receiver: Node<'_>) -> bool {
    facts.file_system
        || is_os(p, facts, receiver)
        || is_called_file_system(p, facts, receiver)
        || some_value(p, receiver, p.node_text(&peel(receiver)), &|v| {
            stands_in(v, &|n| is_os(p, facts, n))
        })
}

/// `node` is a function that removes files: `os.unlink`, `shutil.rmtree`, `fs.remove`.
fn is_remover(p: Src<'_>, facts: &Facts, node: Node<'_>) -> bool {
    if let (Some(object), Some(member)) = (
        node.child_by_field_name("object"),
        node.child_by_field_name("attribute"),
    ) {
        let member = p.node_text(&member);
        return REMOVERS.contains(&member)
            || (member == "remove" && is_file_system(p, facts, object));
    }
    let name = p.node_text(&node);
    match facts.names.get(name) {
        Some((module, orig)) => {
            REMOVERS.contains(&orig.as_str()) || (orig == "remove" && removes_files(module))
        }
        None => REMOVERS.contains(&name),
    }
}

/// A `remove` imported from `module` removes a file.
fn removes_files(module: &str) -> bool {
    last_segment(module) == "os" || is_file_system_module(module)
}

/// A bare `remove(..)`, imported from `module` or bound in the file, or both.
fn is_bare_remover(p: Src<'_>, facts: &Facts, c: &Callee<'_>, module: Option<&str>) -> bool {
    let imported = match module {
        Some(module) => removes_files(module),
        None => facts.wildcards.iter().any(|m| removes_files(m)),
    };
    imported
        || c.call.child_by_field_name("function").is_some_and(|f| {
            some_value(p, f, p.node_text(&peel(f)), &|v| {
                stands_in(v, &|n| is_remover(p, facts, n))
            })
        })
}

/// A keyword of the call says that it removes a file.
fn has_file_keyword(p: Src<'_>, call: Node<'_>) -> bool {
    args(call).iter().any(|a| {
        a.kind() == "keyword_argument"
            && a.child_by_field_name("name")
                .is_some_and(|k| KEYWORDS.contains(&p.node_text(&k)))
    })
}

/// The call `c` of a function named `remove` may remove a file. `module` is the one that a bare
/// callee is imported from.
pub(super) fn may_remove_a_file(
    p: Src<'_>,
    facts: &Facts,
    c: &Callee<'_>,
    module: Option<&str>,
) -> bool {
    has_file_keyword(p, c.call)
        || match c.receiver {
            Some(receiver) => is_file_system(p, facts, receiver),
            None => is_bare_remover(p, facts, c, module),
        }
}
