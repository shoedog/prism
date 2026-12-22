//! Review round 3 of #1106 (#1087): the rule applies only to a call spelled as a bare
//! identifier at its own source position, and the namespace belt is token-based.

use super::bare_import_tests::{drops, keeps_main, sources, Outcome};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin};
use crate::resolution::DropReason;
use std::collections::BTreeMap;

fn resolve(graph: &CallGraph, site: &CallSite) -> Outcome {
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
}

/// The record for `callee` at `anchor` in `file`, and its outcome asserted equal to main's.
fn keeps_main_record(graph: &CallGraph, site: &CallSite) -> Outcome {
    let main = super::bare_import::main_ladder(|| resolve(graph, site));
    let head = resolve(graph, site);
    assert_eq!(head, main, "{site:?} must keep main's outcome");
    head
}

fn record<'g>(
    graph: &'g CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    file: &str,
    anchor: &str,
    callee: &str,
) -> &'g CallSite {
    let start = files[file].source.find(anchor).expect(anchor);
    graph
        .calls
        .values()
        .flatten()
        .find(|s| s.caller.file == file && s.start_byte == start && s.callee_name == callee)
        .unwrap_or_else(|| panic!("no {callee} record at {anchor}"))
}

// --- Sol r3 finding 1: synthesized records keep main. ---

fn callback() -> BTreeMap<String, ParsedFile> {
    sources(&[
        (
            "donor.py",
            "def relay():\n    return 1\n\n\nclass Box:\n    pass\n\n\nbox = Box()\nbox.cb = relay\n",
        ),
        (
            "app.py",
            "from donor import box\n\n\ndef run():\n    return box.cb()  # row:attr-callback\n\n\n\
             def bare():\n    return relay()  # row:bare\n\n\n\
             def other():\n    return g()  # row:other-bare\n",
        ),
    ])
}

#[test]
fn sol_r3_1_an_attribute_callback_record_keeps_main() {
    let files = callback();
    let graph = CallGraph::build(&files);
    let site = record(&graph, &files, "app.py", "box.cb()", "relay");
    assert_eq!(site.origin, CallSiteOrigin::IndirectResolution);
    // CPython calls `donor.relay`; main binds it Exact, and the rule must leave it alone.
    assert!(keeps_main_record(&graph, site).is_ok());
}

#[test]
fn sol_r3_1_a_record_without_a_bare_source_witness_keeps_main() {
    let files = callback();
    let graph = CallGraph::build(&files);
    let bare = record(&graph, &files, "app.py", "relay()", "relay").clone();
    // The genuine bare source call still drops.
    drops(&graph, &files, "app.py", "relay()", DropReason::UnknownName);
    // The same record with a non-source origin keeps main.
    let mut synthesized = bare.clone();
    synthesized.origin = CallSiteOrigin::IndirectResolution;
    assert!(keeps_main_record(&graph, &synthesized).is_ok());
    // A source record whose span is a call through an attribute keeps main.
    let attr = record(&graph, &files, "app.py", "box.cb()", "cb");
    let mut moved = bare.clone();
    moved.start_byte = attr.start_byte;
    moved.end_byte = attr.end_byte;
    assert!(keeps_main_record(&graph, &moved).is_ok());
    // A source record on a bare call of another spelling keeps main.
    let other = record(&graph, &files, "app.py", "g()", "g");
    let mut respelled = bare;
    respelled.start_byte = other.start_byte;
    respelled.end_byte = other.end_byte;
    assert!(keeps_main_record(&graph, &respelled).is_ok());
}

// --- Sol r3 finding 2: any reflective token makes the file claim nothing. ---

const TOKENS: &[&str] = &[
    "globals",
    "locals",
    "vars",
    "exec",
    "execfile",
    "eval",
    "__import__",
    "__builtins__",
    "builtins",
    "__dict__",
];

fn belt() -> BTreeMap<String, ParsedFile> {
    let mut rows: Vec<(String, String)> =
        vec![("donor.py".into(), "def relay():\n    return 1\n".into())];
    let call = "\n\n\ndef run():\n    return relay()  # row\n";
    for token in TOKENS {
        rows.push((
            format!("tok/{token}.py"),
            format!("import donor\nx = donor.{token}{call}"),
        ));
    }
    for (name, prefix) in [
        (
            "vars-comment",
            "import donor\nvars(  # c\n)['relay'] = donor.relay\n",
        ),
        (
            "vars-continuation",
            "import donor\nvars(\\\n)['relay'] = donor.relay\n",
        ),
        ("vars-arg", "def peek(obj):\n    return vars(obj)\n"),
        (
            "sys-comment",
            "import sys, donor\nsetattr(sys  # c\n    .modules[__name__], 'relay', donor.relay)\n",
        ),
        (
            "sys-continuation",
            "import sys, donor\nsetattr(sys.\\\nmodules[__name__], 'relay', donor.relay)\n",
        ),
        (
            "sys-grouped",
            "import sys, donor\nsetattr((sys.modules)[(__name__)], 'relay', donor.relay)\n",
        ),
        (
            "globals-grouped",
            "import donor\n(globals)()['relay'] = donor.relay\n",
        ),
        ("sys-only", "import sys\nx = sys.path\n"),
        ("modules-only", "import donor\nx = donor.modules\n"),
    ] {
        rows.push((format!("form/{name}.py"), format!("{prefix}{call}")));
    }
    let rows: Vec<(&str, &str)> = rows.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    sources(&rows)
}

#[test]
fn sol_r3_2_every_reflective_token_keeps_main() {
    let files = belt();
    let graph = CallGraph::build(&files);
    for token in TOKENS {
        let file = format!("tok/{token}.py");
        assert!(
            !files[&file].tree.root_node().has_error(),
            "{token} must parse"
        );
        assert!(
            keeps_main(&graph, &files, &file, "relay()  # row").is_ok(),
            "{token}"
        );
    }
}

#[test]
fn sol_r3_2_formatting_and_grouping_never_hide_a_namespace_access() {
    let files = belt();
    let graph = CallGraph::build(&files);
    for name in [
        "vars-comment",
        "vars-continuation",
        "vars-arg",
        "sys-comment",
        "sys-continuation",
        "sys-grouped",
        "globals-grouped",
    ] {
        let file = format!("form/{name}.py");
        assert!(
            !files[&file].tree.root_node().has_error(),
            "{name} must parse"
        );
        assert!(
            keeps_main(&graph, &files, &file, "relay()  # row").is_ok(),
            "{name}"
        );
    }
    // `sys` or `modules` alone is no namespace access.
    for name in ["sys-only", "modules-only"] {
        let file = format!("form/{name}.py");
        drops(
            &graph,
            &files,
            &file,
            "relay()  # row",
            DropReason::UnknownName,
        );
    }
}

#[test]
fn known_limit_a_name_another_module_injects_into_builtins_drops() {
    let files = sources(&[
        (
            "donor.py",
            "import builtins\n\n\ndef relay():\n    return 1\n\n\nbuiltins.relay = relay\n",
        ),
        (
            "app.py",
            "import donor\n\n\ndef run():\n    return relay()  # row:known-limit\n",
        ),
    ]);
    let graph = CallGraph::build(&files);
    // CPython finds `relay` in builtins after `import donor`; the rule drops it, as documented.
    drops(&graph, &files, "app.py", "relay()", DropReason::UnknownName);
}
