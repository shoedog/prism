//! Implementers that have methods of the interface by embedding, or whose type is declared once
//! per platform (#1155). `tests/fixtures/go_embedded_implementers` compiles for linux and for
//! windows. Its packages declare one interface each, all alike, so an implementer in one is an
//! implementer for all. A method marked `// target` is one that go/types reaches from their
//! calls in one of the two builds; `// target of dep` marks those of `dep.Sealed`.

use super::tests::load_graph;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Method lines by the called name: `file:line`.
type Targets = BTreeMap<String, BTreeSet<String>>;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_embedded_implementers")
}

/// The marked methods in the directories that `kept` names, for `I` or for `dep.Sealed`.
fn marked(kept: &dyn Fn(&str) -> bool, sealed: bool) -> Targets {
    let mut out = Targets::new();
    for dir in std::fs::read_dir(root()).unwrap().map(|e| e.unwrap()) {
        let case = dir.file_name().into_string().unwrap();
        if !dir.path().is_dir() || !kept(&case) {
            continue;
        }
        for file in std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap()) {
            let name = file.file_name().into_string().unwrap();
            let text = std::fs::read_to_string(file.path()).unwrap();
            for (line, source) in (1..).zip(text.lines()) {
                let Some((code, marker)) = source.split_once(" // target") else {
                    continue;
                };
                if (marker == " of dep") == sealed {
                    let method = if code.contains(") Do()") {
                        "Do"
                    } else {
                        "Name"
                    };
                    let edge = format!("{case}/{name}:{line}");
                    out.entry(method.to_string()).or_default().insert(edge);
                }
            }
        }
    }
    out
}

/// Every interface call against the marks: a target it misses, and one it should not have.
fn assert_cases(kept: impl Fn(&str) -> bool, marks: usize) {
    let (plain, sealed) = (marked(&kept, false), marked(&kept, true));
    let count: usize = plain
        .values()
        .chain(sealed.values())
        .map(BTreeSet::len)
        .sum();
    assert_eq!(count, marks);
    let graph = load_graph(&root());
    let (mut calls, mut wrong) = (0, BTreeSet::new());
    for site in graph.calls.values().flatten() {
        if site.caller.name != "Use" {
            continue;
        }
        calls += 1;
        let of_dep = site.caller.file == "dep/dep.go";
        let want = if of_dep { &sealed } else { &plain };
        let want = want.get(&site.callee_name).cloned().unwrap_or_default();
        let mut got = BTreeSet::new();
        for hit in graph.resolve_call_site_full(site).resolved {
            assert_eq!(format!("{:?}", hit.confidence), "Exact");
            if kept(hit.target.file.split('/').next().unwrap()) {
                got.insert(format!("{}:{}", hit.target.file, hit.target.start_line));
            }
        }
        let interface = if of_dep { "Sealed" } else { "I" };
        for edge in want.difference(&got) {
            wrong.insert(format!("missing {interface} {edge}"));
        }
        for edge in got.difference(&want) {
            wrong.insert(format!("extra {interface} {edge}"));
        }
    }
    assert_eq!(calls, 45);
    let wrong: Vec<String> = wrong.into_iter().collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_type_implements_with_the_methods_it_embeds() {
    assert_cases(
        |case| !case.starts_with("no_") && !case.contains("platform") && case != "unread",
        20,
    );
}

/// An ambiguous or hidden method is not promoted, and an unexported name of one package is not
/// the same name in another. A type of a test file implements only for a test.
#[test]
fn an_embed_that_does_not_supply_the_method_makes_no_implementer() {
    assert_cases(
        |case| case.starts_with("no_") && case != "no_platform_mix",
        16,
    );
}

#[test]
fn a_shallower_method_is_proved_beside_an_unread_embed() {
    assert_cases(|case| case == "unread", 4);
}

#[test]
#[ignore = "slice 2: per platform"]
fn a_type_declared_per_platform_implements_where_one_build_has_every_method() {
    assert_cases(|case| case.starts_with("platform"), 5);
}

/// linux has `Do` and windows has `Name`: no build has both.
#[test]
#[ignore = "slice 2: per platform"]
fn two_platforms_together_make_no_implementer() {
    assert_cases(|case| case == "no_platform_mix", 2);
}
