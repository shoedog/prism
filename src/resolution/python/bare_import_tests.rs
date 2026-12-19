//! A Python bare-name call reaches another file only through a `from M import N` binding
//! (#1087). Rows b1..b7 follow the py-calls fixture matrix; the other rows pin one tightening each.

use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::languages::Language;
use crate::resolution::{DropReason, ResolutionConfidence, ResolutionKind};
use std::collections::BTreeMap;

const IMPL: &str = "\
def reexported(x):
    return x


def helper(x, flag=False):
    return x


def group(x):
    return x
";

const SHADOW: &str = "\
def isinstance(x, t):
    return False


def unquote(v):
    return v


def getcwd():
    return '/'
";

const DEEP: &str = "\
def dig(x):
    return x


def join(a, b):
    return a


def fallback(x):
    return x
";

const BARE: &str = "\
from urllib.parse import unquote
from pkg import reexported
from pkg import reexported as rx
from json import loads


def builtin_name(x):
    return isinstance(x, int)  # row:b1


def external_import(p):
    return unquote(p)  # row:b2


def reexport_chain(x):
    return reexported(x)  # row:b3


def local_import(x):
    from pkg.impl import helper
    return helper(x)  # row:b4


def local_external_import(x):
    from itertools import groupby as group
    return group(x)  # row:b5


def local_external_plain():
    from os import getcwd
    return getcwd()  # row:local-external


def aliased(x):
    return rx(x)  # row:alias


def stdlib_collision(s):
    return loads(s)  # row:stdlib
";

const MORE: &str = "\
from pkg.impl import *

try:
    from _does_not_exist_ import fallback
except ImportError:
    from pkg.sub.deep import fallback


def star_inrepo(x):
    return helper(x)  # row:b6


def tryexcept_fallback(x):
    return fallback(x)  # row:b7
";

fn parsed(path: &str, source: &str) -> ParsedFile {
    ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap()
}

fn sources(rows: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    rows.iter()
        .map(|(path, src)| (path.to_string(), parsed(path, src)))
        .collect()
}

fn matrix() -> BTreeMap<String, ParsedFile> {
    sources(&[
        ("pkg/__init__.py", "from .impl import reexported\n"),
        ("pkg/impl.py", IMPL),
        ("pkg/shadow.py", SHADOW),
        ("pkg/sub/__init__.py", ""),
        ("pkg/sub/deep.py", DEEP),
        ("pkg/sub/json.py", "def loads(s):\n    return 'bait'\n"),
        ("app/__init__.py", ""),
        ("app/bare.py", BARE),
        ("app/more.py", MORE),
        ("pkg2/__init__.py", "def dotfn():\n    return 1\n"),
        (
            "pkg2/user.py",
            "from . import dotfn\n\n\ndef use():\n    return dotfn()  # row:dot\n",
        ),
        ("src/mypkg/__init__.py", ""),
        ("src/mypkg/mod.py", "def srcfn():\n    return 1\n"),
        (
            "app/srcuse.py",
            "from mypkg.mod import srcfn\n\n\ndef use():\n    return srcfn()  # row:src\n",
        ),
        (
            "hop/__init__.py",
            "from .mid import hopfn\nfrom .starred import *\n",
        ),
        ("hop/mid.py", "from .core import hopfn\n"),
        ("hop/core.py", "def hopfn():\n    return 1\n"),
        ("hop/starred.py", "def starfn():\n    return 1\n"),
        (
            "app/hopuse.py",
            "from hop import hopfn, starfn\n\n\ndef use():\n    return hopfn() + starfn()  # row:hop\n",
        ),
        ("tools/json.py", "def tooljson():\n    return 1\n"),
        (
            "tools/run.py",
            "from json import tooljson\n\n\ndef use():\n    return tooljson()  # row:stdlib-callerdir\n",
        ),
    ])
}

type Edge = (String, usize, ResolutionConfidence, ResolutionKind);

/// The full resolution of every site at `anchor` in `file`: its edges, or its drop reason.
fn outcome(
    graph: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    anchor: &str,
) -> Result<Vec<Edge>, Option<DropReason>> {
    let start = files[file]
        .source
        .find(anchor)
        .unwrap_or_else(|| panic!("{anchor}"));
    let sites: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == file && s.start_byte == start)
        .collect();
    assert!(!sites.is_empty(), "no site at {anchor}");
    let results: Vec<_> = sites
        .iter()
        .map(|site| {
            let out = graph.resolve_call_site_full(site);
            if out.resolved.is_empty() {
                Err(out.drop)
            } else {
                Ok(out
                    .resolved
                    .iter()
                    .map(|c| {
                        (
                            c.target.file.clone(),
                            c.target.start_line,
                            c.confidence,
                            c.kind,
                        )
                    })
                    .collect())
            }
        })
        .collect();
    assert!(
        results.windows(2).all(|w| w[0] == w[1]),
        "owners disagree at {anchor}"
    );
    results.into_iter().next().unwrap()
}

fn line_of(files: &BTreeMap<String, ParsedFile>, file: &str, def: &str) -> usize {
    files[file]
        .source
        .lines()
        .position(|l| l.starts_with(def))
        .unwrap_or_else(|| panic!("{def}"))
        + 1
}

fn exact(
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    def: &str,
    kind: ResolutionKind,
) -> Result<Vec<Edge>, Option<DropReason>> {
    Ok(vec![(
        file.to_string(),
        line_of(files, file, def),
        ResolutionConfidence::Exact,
        kind,
    )])
}

fn drop(reason: DropReason) -> Result<Vec<Edge>, Option<DropReason>> {
    Err(Some(reason))
}

// --- WRONG today: the site binds a repository function of the same spelling. ---

#[test]
fn b1_an_unbound_builtin_spelling_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "isinstance(x, int)"),
        drop(DropReason::UnknownName)
    );
}

#[test]
fn b2_a_module_level_import_from_outside_the_repository_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "unquote(p)"),
        drop(DropReason::ImportExternal)
    );
}

#[test]
fn b5_a_function_local_aliased_external_import_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "group(x)"),
        drop(DropReason::ImportExternal)
    );
}

#[test]
fn a_function_local_external_import_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "getcwd()"),
        drop(DropReason::ImportExternal)
    );
}

#[test]
fn a_standard_library_module_name_never_matches_a_nested_file_of_that_stem() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "loads(s)"),
        drop(DropReason::ImportExternal)
    );
}

// --- MISSING today: an aliased import whose module the import-member rung cannot place. ---

#[test]
fn an_aliased_reexported_import_binds_its_member() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "rx(x)"),
        exact(
            &files,
            "pkg/impl.py",
            "def reexported",
            ResolutionKind::FreeSingle
        )
    );
}

// --- Controls: true edges that must keep their records. ---

#[test]
fn control_b3_a_package_reexport_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "reexported(x)"),
        exact(
            &files,
            "pkg/impl.py",
            "def reexported",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_b4_a_function_local_repository_import_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/bare.py", "helper(x)"),
        exact(
            &files,
            "pkg/impl.py",
            "def helper",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_b6_a_file_with_a_star_import_keeps_the_route_and_is_counted() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/more.py", "helper(x)"),
        exact(
            &files,
            "pkg/impl.py",
            "def helper",
            ResolutionKind::FreeSingle
        )
    );
    let stats = crate::navigation::queries::call_stats(&graph);
    assert_eq!(stats["python_bare_star_import_kept"], 1, "{stats}");
}

#[test]
fn control_b7_a_try_except_fallback_import_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/more.py", "fallback(x)  # row:b7"),
        exact(
            &files,
            "pkg/sub/deep.py",
            "def fallback",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_from_dot_import_of_a_package_initializer_function_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "pkg2/user.py", "dotfn()"),
        exact(
            &files,
            "pkg2/__init__.py",
            "def dotfn",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_a_src_layout_dotted_import_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/srcuse.py", "srcfn()"),
        exact(
            &files,
            "src/mypkg/mod.py",
            "def srcfn",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_two_reexport_hops_and_a_star_reexport_keep_their_edges() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "app/hopuse.py", "hopfn()"),
        exact(
            &files,
            "hop/core.py",
            "def hopfn",
            ResolutionKind::FreeSingle
        )
    );
    assert_eq!(
        outcome(&graph, &files, "app/hopuse.py", "starfn()"),
        exact(
            &files,
            "hop/starred.py",
            "def starfn",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_a_standard_library_name_still_matches_the_callers_own_directory() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        outcome(&graph, &files, "tools/run.py", "tooljson()"),
        exact(
            &files,
            "tools/json.py",
            "def tooljson",
            ResolutionKind::ImportMember
        )
    );
}

#[test]
fn control_a_javascript_caller_of_the_same_spelling_is_unchanged() {
    let files = sources(&[
        ("pkg/shadow.py", SHADOW),
        ("web/a.js", "function run() {\n  return isinstance(1);\n}\n"),
        ("web/b.js", "function isinstance(x) {\n  return x;\n}\n"),
    ]);
    let graph = CallGraph::build(&files);
    // Base demotes the two-family pool and the family filter keeps the JavaScript target.
    assert_eq!(
        outcome(&graph, &files, "web/a.js", "isinstance(1)"),
        Ok(vec![(
            "web/b.js".to_string(),
            1,
            ResolutionConfidence::NameOnly,
            ResolutionKind::FreeMulti
        )])
    );
}
