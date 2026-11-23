//! S1a behavioral contracts. Run this same test-only overlay on 878bda79 first.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;

fn observe(
    source: &str,
    path: &str,
    lines: BTreeSet<usize>,
    route: Route,
) -> Vec<prism::ast::PathSpan> {
    let p = ParsedFile::parse(path, source, Language::C).unwrap();
    p.observe_assignment_lvalue_spans(
        &p.tree.root_node(),
        &lines,
        route,
        &CMacroCensus::of_file(&p),
    )
    .into_iter()
    .map(|c| c.span)
    .collect()
}

fn full(source: &str) -> Vec<prism::ast::PathSpan> {
    observe(
        source,
        "a.c",
        (1..=source.lines().count() + 1).collect(),
        Route::Query,
    )
}

fn exact(spans: &[prism::ast::PathSpan], start: usize, text: &str) -> bool {
    spans.iter().any(|s| {
        s.start_byte == start && s.end_byte == start + text.len() && s.path.to_string() == text
    })
}

#[test]
fn xread_s1a_all_assigned_rows_and_s1m_still_red() {
    let allocation = staging::lock("slice_allocation.json");
    let baseline = staging::lock("positions_baseline.json");
    let policy = Policy::load();
    let mut checked = BTreeSet::new();
    let mut deferred = BTreeSet::new();
    let mut failures = Vec::new();
    for (fixture, group) in by_fixture(&positions()) {
        if !group.iter().any(|r| {
            matches!(
                allocation["allocations"][s(&r["id"])].as_str(),
                Some("S1a" | "S1m")
            )
        }) {
            continue;
        }
        let path = dir().join(&fixture).with_extension("c");
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::C).unwrap();
        let census = CMacroCensus::of_file(&p);
        for route in [Route::Query, Route::Manual] {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let spans: Spans = p
                    .observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census)
                    .into_iter()
                    .map(|c| (c.span.start_byte, c.span.end_byte, c.span.path.to_string()))
                    .collect();
                for r in &group {
                    let slice = allocation["allocations"][s(&r["id"])]
                        .as_str()
                        .unwrap_or("");
                    if !matches!(slice, "S1a" | "S1m") {
                        continue;
                    }
                    if owner.start_byte() > r["start"].as_u64().unwrap() as usize
                        || owner.end_byte() < r["end"].as_u64().unwrap() as usize
                    {
                        continue;
                    }
                    if slice == "S1a" {
                        checked.insert(s(&r["id"]).to_string());
                    } else {
                        deferred.insert(s(&r["id"]).to_string());
                    }
                    let mut row = (*r).clone();
                    row["bindings"] = baseline["rows"][s(&r["id"])]["bindings"].clone();
                    let fixed = holds(&spans, &row, expected_after(&policy, r).unwrap());
                    // Decision 18: both macro removals remain RED until S1m. This
                    // assertion must fail if either is silently fixed or dropped.
                    if fixed != (slice == "S1a") {
                        failures.push(format!(
                            "{} {route:?} {}..{}",
                            r["id"],
                            owner.start_byte(),
                            owner.end_byte()
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(checked.len(), 76);
    assert_eq!(
        deferred,
        BTreeSet::from([
            "c/s04_forms@746-750".to_string(),
            "c/t07_forms@1164".to_string(),
        ])
    );
    assert!(
        failures.is_empty(),
        "all failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn xread_s1a_values_and_independent_writes() {
    let src = "int f(int o) {\n int n = (o = 2) + o;\n int a = ({ int z = o; z = 4; z; });\n return n+a;\n}";
    let spans = full(src);
    for (needle, name) in [
        ("n =", "n"),
        ("o = 2", "o"),
        ("a =", "a"),
        ("z = o", "z"),
        ("z = 4", "z"),
    ] {
        assert!(
            exact(&spans, src.find(needle).unwrap(), name),
            "{needle}: {spans:?}"
        );
    }
    for needle in ["+ o", "= o;", "z; }"] {
        let start = src.find(needle).unwrap() + usize::from(needle != "z; }") * 2;
        assert!(
            !spans.iter().any(|s| s.start_byte == start),
            "{needle}: {spans:?}"
        );
    }
}

#[test]
fn xread_s1a_wrapper_geometry_and_array_name_pin() {
    let src = "int f(int o) {\n int a[2] = {o, 0};\n int (*pa)[o] = 0;\n int *p = 0;\n int (*(*fp)(int o))(int q) = 0;\n return a[0];\n}";
    let spans = full(src);
    assert!(spans
        .iter()
        .any(|s| s.path.to_string() == "a[]" && s.start_byte == src.find("a[2]").unwrap()));
    assert!(!spans.iter().any(|s| s.path.to_string() == "a"));
    for (text, path, len) in [("*pa", "pa", 3), ("*p =", "p", 2)] {
        assert!(
            spans.iter().any(|s| s.path.to_string() == path
                && s.start_byte == src.find(text).unwrap()
                && s.end_byte == src.find(text).unwrap() + len),
            "{spans:?}"
        );
    }
    for text in ["int o)", "int q)"] {
        let start = src.rfind(text).unwrap() + 4;
        assert!(!spans.iter().any(|s| s.start_byte == start), "{spans:?}");
    }
    let start = src.find("[o]").unwrap() + 1;
    assert!(!spans.iter().any(|s| s.start_byte == start));
}

#[test]
fn xread_s1a_attributed_names_and_shadowed_reads() {
    let src =
        "int f(int o) {\n int n [[maybe_unused]] = o;\n { int o = n; int k = o; }\n return n;\n}";
    let spans = full(src);
    assert!(exact(&spans, src.find("n [[").unwrap(), "n"));
    assert!(exact(&spans, src.find("o = n").unwrap(), "o"));
    for needle in ["= o;", "= n;"] {
        for (start, _) in src.match_indices(needle) {
            assert!(!exact(&spans, start + 2, &needle[2..3]));
        }
    }
}

#[test]
fn xread_s1a_root_partial_lines_and_parser_lanes() {
    let src = "int o;\nint n =\n o;\nint f() {\n int k =\n o;\n return k;\n}\n";
    for route in [Route::Query, Route::Manual] {
        let whole = observe(src, "a.h", (1..=9).collect(), route);
        assert!(!whole
            .iter()
            .any(|s| s.start_byte == src.find("\n o;").unwrap() + 2));
        assert!(exact(&whole, src.find("int o;").unwrap() + 4, "o"));
        for (line, needle) in [(2, "n ="), (5, "k =")] {
            let partial = observe(src, "a.h", BTreeSet::from([line]), route);
            assert!(exact(&partial, src.find(needle).unwrap(), &needle[..1]));
        }
        for line in [3, 6] {
            assert!(observe(src, "a.h", BTreeSet::from([line]), route).is_empty());
        }
    }
    let cpp = ParsedFile::parse("a.h", src, Language::Cpp).unwrap();
    assert!(!cpp
        .assignment_lvalue_spans_on_lines(&cpp.tree.root_node(), &(1..=9).collect())
        .iter()
        .any(|s| s.start_byte == src.find("\n o;").unwrap() + 2));
}

#[test]
fn xread_s1a_clean_sibling_of_damaged_header_construct() {
    let src =
        "int f(int o) {\n int clean = o;\n T &bad = o;\n int broken = o + ;\n return clean;\n}";
    let spans = observe(src, "a.h", (1..=7).collect(), Route::Query);
    assert!(exact(&spans, src.find("clean =").unwrap(), "clean"));
    assert!(!exact(&spans, src.find("clean = o").unwrap() + 8, "o"));
    assert!(
        spans
            .iter()
            .any(|s| s.start_byte >= src.find("T &bad").unwrap()
                && s.start_byte < src.find("return").unwrap()),
        "damaged sibling stays: {spans:?}"
    );
}

#[test]
fn xread_s1a_padded_comment_and_string_values() {
    let src = "int f(int o) {\n char *p = \"   abc  \";\n int n = /* decoy */ o;\n return n;\n}";
    let spans = full(src);
    assert!(spans.iter().any(|s| s.path.to_string() == "p"));
    assert!(exact(&spans, src.find("n =").unwrap(), "n"));
    assert!(!spans
        .iter()
        .any(|s| s.start_byte >= src.find("\"   abc").unwrap()
            && s.start_byte < src.find(";\n int").unwrap()));
    assert!(!spans
        .iter()
        .any(|s| s.start_byte >= src.find("/* decoy").unwrap()
            && s.start_byte < src.find(";\n return").unwrap()));
}
