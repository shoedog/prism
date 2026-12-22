//! Review round 2 of #1106 (#1087): class-private name mangling, module paths the repository
//! cannot place, and the reflective namespace write that stays out of model.

use super::bare_import_tests::{drops, exact, keeps_main, sources};
use crate::call_graph::CallGraph;
use crate::resolution::{DropReason, ResolutionKind};

// --- Sol 1: a private name inside a class is mangled by the compiler. ---

fn mangled() -> std::collections::BTreeMap<String, crate::ast::ParsedFile> {
    sources(&[
        (
            "donor.py",
            "def __relay():\n    return 1\n\n\ndef _Runner__relay():\n    return 2\n\n\n\
             def __probe__():\n    return 3\n",
        ),
        (
            "app/alias.py",
            "from donor import __relay as _Runner__relay\n\n\nclass Runner:\n\
             \x20   def run(self):\n        return __relay()  # row:mangled-call\n",
        ),
        (
            "app/outside.py",
            "from donor import __relay as _Runner__relay\nfrom outside import relay as __relay\n\n\n\
             class Runner:\n    def run(self):\n        return __relay()  # row:mangled-external\n",
        ),
        (
            "app/reverse.py",
            "class Runner:\n    def run(self):\n        from donor import _Runner__relay as __relay\n\
             \x20       return _Runner__relay()  # row:mangled-binding\n",
        ),
        (
            "app/nested.py",
            "class Outer:\n    class Runner:\n        def run(self):\n\
             \x20           from donor import _Runner__relay as __relay\n\
             \x20           return _Runner__relay()  # row:nested-class\n",
        ),
        (
            "app/plain.py",
            "def run():\n    return __relay() + __probe__()  # row:outside-class\n\n\n\
             class Runner:\n    def run(self):\n        return __probe__()  # row:dunder\n",
        ),
    ])
}

#[test]
fn sol1_a_private_call_inside_a_class_keeps_main_whatever_the_file_binds() {
    let files = mangled();
    let graph = CallGraph::build(&files);
    let relay = exact(
        &files,
        "donor.py",
        "def __relay",
        ResolutionKind::FreeSingle,
    );
    assert_eq!(
        keeps_main(&graph, &files, "app/alias.py", "__relay()"),
        relay
    );
    assert_eq!(
        keeps_main(&graph, &files, "app/outside.py", "__relay()"),
        relay
    );
}

#[test]
fn sol1_a_private_binding_inside_a_class_counts_under_its_mangled_spelling() {
    let files = mangled();
    let graph = CallGraph::build(&files);
    assert_eq!(
        keeps_main(&graph, &files, "app/reverse.py", "_Runner__relay()"),
        exact(
            &files,
            "donor.py",
            "def _Runner__relay",
            ResolutionKind::FreeSingle
        )
    );
    // A nested class: the innermost class's spelling is among those recorded.
    assert!(keeps_main(&graph, &files, "app/nested.py", "_Runner__relay()").is_ok());
}

#[test]
fn a_private_call_outside_a_class_and_a_dunder_call_inside_one_still_drop() {
    let files = mangled();
    let graph = CallGraph::build(&files);
    let unbound = DropReason::UnknownName;
    drops(&graph, &files, "app/plain.py", "__relay() +", unbound);
    drops(
        &graph,
        &files,
        "app/plain.py",
        "__probe__()  # row:o",
        unbound,
    );
    drops(
        &graph,
        &files,
        "app/plain.py",
        "__probe__()  # row:d",
        unbound,
    );
}

// --- Condition (ii) is gone: every import of the spelling keeps main. ---

#[test]
fn imports_the_repository_cannot_place_keep_main() {
    let files = sources(&[
        // Sonnet A: the repository root is the package `myrepo`.
        ("__init__.py", ""),
        ("core.py", "def fa():\n    return 1\n"),
        (
            "app/use_a.py",
            "from myrepo.core import fa\n\n\ndef run():\n    return fa()  # row:root-package\n",
        ),
        // Sonnet B: an Ansible collection imports its own modules under a long prefix.
        ("plugins/module_utils/x.py", "def fb():\n    return 1\n"),
        (
            "plugins/modules/m.py",
            "from ansible_collections.ns.coll.plugins.module_utils.x import fb\n\n\n\
             def run():\n    return fb()  # row:collection\n",
        ),
        // Sonnet C: `package_dir` installs `src/core` as `mypkg`.
        ("src/core/impl.py", "def fc():\n    return 1\n"),
        (
            "app/use_c.py",
            "from mypkg.impl import fc\n\n\ndef run():\n    return fc()  # row:package-dir\n",
        ),
        // Sol 3: an explicit initializer import.
        ("pkg/__init__.py", "from .impl import relay\n"),
        ("pkg/impl.py", "def relay():\n    return 1\n"),
        (
            "app/init.py",
            "from pkg.__init__ import relay\n\n\ndef run():\n    return relay()  # row:init\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    for (file, anchor) in [
        ("app/use_a.py", "fa()"),
        ("plugins/modules/m.py", "fb()"),
        ("app/use_c.py", "fc()"),
        ("app/init.py", "relay()"),
    ] {
        assert!(
            keeps_main(&graph, &files, file, anchor).is_ok(),
            "{file}: {anchor}"
        );
    }
}

// --- Sol 2: reflective namespace writes are out of model (static-binding contract). ---

#[test]
fn known_limit_a_reflective_namespace_write_the_census_cannot_spell_drops() {
    let files = sources(&[
        ("donor.py", "def relay():\n    return 1\n"),
        (
            "app.py",
            "import donor\n(globals)()['relay'] = donor.relay\n\n\n\
             def run():\n    return relay()  # row:known-limit\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    // CPython binds `relay` to `donor.relay` at run time; the rule drops it, as documented.
    drops(&graph, &files, "app.py", "relay()", DropReason::UnknownName);
}

#[test]
fn a_class_named_only_by_underscores_mangles_nothing() {
    let files = sources(&[
        ("donor.py", "def ___relay():\n    return 1\n"),
        (
            "app.py",
            "class _:\n    from donor import x as __relay\n\n\n\
             def run():\n    return ___relay()  # row:underscore-class\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    // CPython strips the class name's leading underscores; nothing is left to mangle with.
    drops(
        &graph,
        &files,
        "app.py",
        "___relay()",
        DropReason::UnknownName,
    );
}

#[test]
fn a_vars_call_with_an_argument_reads_another_namespace_and_stays_eligible() {
    let files = sources(&[
        ("donor.py", "def relay():\n    return 1\n"),
        (
            "app.py",
            "def run(obj):\n    return vars(obj), relay()  # row:vars-arg\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    drops(&graph, &files, "app.py", "relay()", DropReason::UnknownName);
}
