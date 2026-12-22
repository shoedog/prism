//! A Python bare-name call loses its cross-file candidates only when its file never binds the
//! spelling, or binds it only by `from M import` of a module that names no repository file
//! (#1087). Every other site keeps the ladder's outcome: `keeps_main` compares each such row
//! with the same graph resolved with the #1087 hook off. Rows b1..b7 follow the py-calls
//! fixture matrix.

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


def json_named_module(s):
    return loads(s)  # row:json-nested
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

pub(super) fn parsed(path: &str, source: &str) -> ParsedFile {
    ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap()
}

pub(super) fn sources(rows: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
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
        ("lib/util.py", "def len(x):\n    return 0\n"),
        (
            "app/lens.py",
            "def size(x):\n    return len(x)  # row:builtin-len\n",
        ),
        ("lib/dates.py", "def date():\n    return 0\n"),
        (
            "app/when.py",
            "from datetime import date\n\n\ndef today():\n    return date()  # row:datetime-date\n",
        ),
        ("other/speed.py", "def fast():\n    return 0\n"),
        (
            "app/native.py",
            "from ._native import fast\n\n\ndef run():\n    return fast()  # row:relative-nowhere\n",
        ),
    ])
}

pub(super) type Edge = (String, usize, ResolutionConfidence, ResolutionKind);
pub(super) type Outcome = Result<Vec<Edge>, Option<DropReason>>;

/// The full resolution of every site at `anchor` in `file`: its edges, or its drop reason.
pub(super) fn outcome(
    graph: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    anchor: &str,
) -> Outcome {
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

/// The site's outcome, asserted equal to the ladder's outcome with the #1087 hook off.
pub(super) fn keeps_main(
    graph: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    anchor: &str,
) -> Outcome {
    let main = super::bare_import::main_ladder(|| outcome(graph, files, file, anchor));
    let head = outcome(graph, files, file, anchor);
    assert_eq!(head, main, "{file}: {anchor} must keep main's outcome");
    head
}

/// The site drops for `reason` where main bound at least one target.
pub(super) fn drops(
    graph: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    anchor: &str,
    reason: DropReason,
) {
    let main = super::bare_import::main_ladder(|| outcome(graph, files, file, anchor));
    assert!(main.is_ok(), "{anchor}: main binds a target: {main:?}");
    assert_eq!(
        outcome(graph, files, file, anchor),
        Err(Some(reason)),
        "{anchor}"
    );
}

pub(super) fn line_of(files: &BTreeMap<String, ParsedFile>, file: &str, def: &str) -> usize {
    files[file]
        .source
        .lines()
        .position(|l| l.starts_with(def))
        .unwrap_or_else(|| panic!("{def}"))
        + 1
}

pub(super) fn exact(
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    def: &str,
    kind: ResolutionKind,
) -> Outcome {
    Ok(vec![(
        file.to_string(),
        line_of(files, file, def),
        ResolutionConfidence::Exact,
        kind,
    )])
}

// --- Condition (i): the file never binds the spelling. ---

#[test]
fn b1_an_unbound_builtin_spelling_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/bare.py",
        "isinstance(x, int)",
        DropReason::UnknownName,
    );
}

#[test]
fn a_builtin_len_never_binds_a_repository_def_len() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/lens.py",
        "len(x)",
        DropReason::UnknownName,
    );
}

// --- Condition (ii): every binding is a `from` import of a module no repository file names. ---

#[test]
fn b2_a_module_level_import_from_outside_the_repository_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/bare.py",
        "unquote(p)",
        DropReason::ImportExternal,
    );
}

#[test]
fn a_datetime_date_import_never_binds_a_repository_def_date() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/when.py",
        "date()",
        DropReason::ImportExternal,
    );
}

#[test]
fn b5_a_function_local_aliased_external_import_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/bare.py",
        "group(x)",
        DropReason::ImportExternal,
    );
}

#[test]
fn a_function_local_external_import_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/bare.py",
        "getcwd()",
        DropReason::ImportExternal,
    );
}

#[test]
fn a_relative_import_of_a_module_no_file_names_drops() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/native.py",
        "fast()",
        DropReason::ImportExternal,
    );
}

// --- Controls: sites that keep main's outcome. ---

#[test]
fn a_module_named_like_the_standard_library_matches_a_nested_file_and_keeps_main() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    // `pkg/sub/json.py` is a file `json` can name, so the site keeps main.
    assert!(keeps_main(&graph, &files, "app/bare.py", "loads(s)").is_ok());
}

#[test]
fn an_aliased_reexported_import_keeps_main() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/bare.py", "rx(x)"),
        Err(Some(DropReason::UnknownName))
    );
}

#[test]
fn control_b3_a_package_reexport_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/bare.py", "reexported(x)"),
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
        keeps_main(&graph, &files, "app/bare.py", "helper(x)"),
        exact(
            &files,
            "pkg/impl.py",
            "def helper",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_b6_a_file_with_a_star_import_keeps_main() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/more.py", "helper(x)"),
        exact(
            &files,
            "pkg/impl.py",
            "def helper",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_b7_a_try_except_fallback_import_keeps_its_edge() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/more.py", "fallback(x)  # row:b7"),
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
        keeps_main(&graph, &files, "pkg2/user.py", "dotfn()"),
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
        keeps_main(&graph, &files, "app/srcuse.py", "srcfn()"),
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
        keeps_main(&graph, &files, "app/hopuse.py", "hopfn()"),
        exact(
            &files,
            "hop/core.py",
            "def hopfn",
            ResolutionKind::FreeSingle
        )
    );
    assert_eq!(
        keeps_main(&graph, &files, "app/hopuse.py", "starfn()"),
        exact(
            &files,
            "hop/starred.py",
            "def starfn",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn control_a_standard_library_name_in_the_callers_own_directory_keeps_main() {
    let files = matrix();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "tools/run.py", "tooljson()"),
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
        keeps_main(&graph, &files, "web/a.js", "isinstance(1)"),
        Ok(vec![(
            "web/b.js".to_string(),
            1,
            ResolutionConfidence::NameOnly,
            ResolutionKind::FreeMulti
        )])
    );
}

// --- Files the census cannot read completely make no claim. ---

fn opaque() -> BTreeMap<String, ParsedFile> {
    sources(&[
        ("other/speed.py", "def fast():\n    return 0\n"),
        ("other/j.py", "def loads(s):\n    return s\n"),
        (
            "app/modalias.py",
            "import json as loads\n\n\ndef run(s):\n    return loads(s)  # row:module-alias\n",
        ),
        (
            "app/dyn.py",
            "globals()['fast'] = print\n\n\ndef run():\n    return fast()  # row:globals\n",
        ),
        (
            "app/selfmod.py",
            "import sys\nsetattr(sys.modules[__name__], 'fast', print)\n\n\n\
             def run():\n    return fast()  # row:sys-modules\n",
        ),
        (
            "app/uni.py",
            "caf\u{e9} = 1\n\n\ndef run():\n    return fast()  # row:non-ascii\n",
        ),
        (
            "app/broken.py",
            "def run():\n    return fast()  # row:parse-error\n\n\nclass :\n    pass\n",
        ),
    ])
}

#[test]
fn a_module_import_bound_to_the_spelling_keeps_main() {
    let files = opaque();
    let graph = CallGraph::build(&files);
    assert!(keeps_main(&graph, &files, "app/modalias.py", "loads(s)").is_ok());
}

#[test]
fn a_dynamic_namespace_write_keeps_main() {
    let files = opaque();
    let graph = CallGraph::build(&files);
    assert!(keeps_main(&graph, &files, "app/dyn.py", "fast()").is_ok());
    assert!(keeps_main(&graph, &files, "app/selfmod.py", "fast()").is_ok());
}

#[test]
fn a_non_ascii_identifier_or_a_parse_error_keeps_main() {
    let files = opaque();
    let graph = CallGraph::build(&files);
    assert!(keeps_main(&graph, &files, "app/uni.py", "fast()").is_ok());
    assert!(keeps_main(&graph, &files, "app/broken.py", "fast()").is_ok());
}

// --- Edge cases of the module match. ---

const SCOPES: &str = "\
from os.path import join
from a.b import segfn


def importer(x):
    from pkg.impl import helper
    return x


def other(x):
    return helper(x)  # row:sibling


class Holder:
    from pkg.impl import group

    def method(self, x):
        return group(x)  # row:class-body


def joined(a, b):
    return join(a, b)  # row:stdlib-dotted


def segment(x):
    return segfn(x)  # row:segment


def deep(x):
    from chain import far
    return far(x)  # row:depth
";

fn negatives() -> BTreeMap<String, ParsedFile> {
    sources(&[
        ("pkg/__init__.py", ""),
        ("pkg/impl.py", IMPL),
        ("lib/os/path.py", "def join(a, b):\n    return a\n"),
        ("za/b.py", "def segfn(x):\n    return x\n"),
        ("chain/__init__.py", "from .h1 import far\n"),
        ("chain/h1.py", "from .h2 import far\n"),
        ("chain/h2.py", "from .h3 import far\n"),
        ("chain/h3.py", "from .h4 import far\n"),
        ("chain/h4.py", "from .h5 import far\n"),
        ("chain/h5.py", "def far(x):\n    return x\n"),
        ("app/scopes.py", SCOPES),
        (
            "app/renamed.py",
            "from pkg.impl import helper as group\n\n\ndef group(x):\n    return x\n\n\n\
             def use(x):\n    return group(x)  # row:renamed-local\n",
        ),
        ("web/helpers.js", "function hf(x) {\n  return x;\n}\n"),
        (
            "app/tojs.py",
            "from helpers import hf\n\n\ndef use(x):\n    return hf(x)  # row:js-module\n",
        ),
    ])
}

#[test]
fn an_import_in_another_function_keeps_main() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/scopes.py", "helper(x)  # row:sibling"),
        exact(
            &files,
            "pkg/impl.py",
            "def helper",
            ResolutionKind::FreeSingle
        )
    );
}

#[test]
fn a_class_body_import_keeps_main_in_its_methods() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    assert!(keeps_main(
        &graph,
        &files,
        "app/scopes.py",
        "group(x)  # row:class-body"
    )
    .is_ok());
}

#[test]
fn a_dotted_module_matching_a_nested_package_keeps_main() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    assert!(keeps_main(&graph, &files, "app/scopes.py", "join(a, b)").is_ok());
}

#[test]
fn a_dotted_module_matches_only_at_a_path_segment_boundary() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    drops(
        &graph,
        &files,
        "app/scopes.py",
        "segfn(x)",
        DropReason::ImportExternal,
    );
}

#[test]
fn a_reexport_chain_of_any_length_keeps_main() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/scopes.py", "far(x)"),
        exact(&files, "chain/h5.py", "def far", ResolutionKind::FreeSingle)
    );
}

#[test]
fn a_same_file_definition_takes_precedence_over_a_renamed_import() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/renamed.py", "group(x)  # row"),
        exact(
            &files,
            "app/renamed.py",
            "def group",
            ResolutionKind::LocalDef
        )
    );
}

#[test]
fn a_python_import_of_a_javascript_only_spelling_keeps_main() {
    let files = negatives();
    let graph = CallGraph::build(&files);
    assert!(matches!(
        keeps_main(&graph, &files, "app/tojs.py", "hf(x)"),
        Err(Some(_))
    ));
}

#[test]
fn binding_facts_survive_roundtrip_and_the_module_set_follows_removal_and_merge() {
    let files = sources(&[
        ("impl.py", "def f2():\n    return 1\n"),
        ("shim2.py", "from impl import f2\n"),
        (
            "app/sh.py",
            "from shim2 import f2\n\n\ndef use():\n    return f2()  # row:shim\n",
        ),
    ]);
    let full = CallGraph::build(&files);
    let bytes = bincode::serialize(&full).unwrap();
    let mut restored: CallGraph = bincode::deserialize(&bytes).unwrap();
    assert_eq!(restored.python_bare_imports, full.python_bare_imports);
    let kept = exact(&files, "impl.py", "def f2", ResolutionKind::FreeSingle);
    assert_eq!(keeps_main(&restored, &files, "app/sh.py", "f2()"), kept);
    // Without `shim2.py` no file can be the module `shim2`; merging it back restores the match.
    let changed = std::collections::BTreeSet::from(["shim2.py".to_string()]);
    restored.remove_files(&changed);
    assert_eq!(
        outcome(&restored, &files, "app/sh.py", "f2()"),
        Err(Some(DropReason::ImportExternal))
    );
    restored.merge(CallGraph::build_direct_subset(&files, &changed));
    assert_eq!(restored.python_bare_imports, full.python_bare_imports);
    assert_eq!(keeps_main(&restored, &files, "app/sh.py", "f2()"), kept);
}
