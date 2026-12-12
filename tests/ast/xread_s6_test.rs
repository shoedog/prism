//! Candidate tests run unchanged on the pinned pre-S6 source by the RED overlay.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;
use serde_json::json;

fn additions() -> BTreeMap<String, (String, String)> {
    let mut rows = manifest("s6/additions.json");
    rows.extend(manifest("s6/unmarked.json"));
    rows.extend(
        manifest("s6w/additions.json")
            .into_iter()
            .filter(|(id, _)| id.starts_with("cpp/builtin@") || id.starts_with("cpp/imports@")),
    );
    rows
}

fn check(rows: &BTreeMap<String, (String, String)>, group: &str) {
    // builtin.cpp and imports.cpp occur in both tests. Check every actual gain
    // against the same allowlist even during the controls-only observation.
    let mut allowed = additions();
    allowed.extend(rows.clone());
    let mut fixtures = BTreeMap::new();
    for (id, (token, state)) in rows {
        let (fixture, start) = id.split_once('@').unwrap();
        fixtures.entry(fixture).or_insert_with(Vec::new).push((
            id,
            start.parse::<usize>().unwrap(),
            token,
            state.as_str(),
        ));
    }
    let mut failures = Vec::new();
    let mut seen = [BTreeSet::new(), BTreeSet::new()];
    for (fixture, cases) in fixtures {
        let (lang, stem) = fixture.split_once('/').unwrap();
        let language = match lang {
            "c" => Language::C,
            "cpp" => Language::Cpp,
            "java" => Language::Java,
            _ => unreachable!(),
        };
        let local = dir()
            .join("../../xread_tools/s6")
            .join(stem)
            .with_extension(lang);
        let path = if local.exists() {
            local
        } else {
            dir().join(fixture).with_extension(lang)
        };
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, language).unwrap();
        let census = CMacroCensus::of_file(&p);
        let owners: Vec<_> = std::iter::once(p.tree.root_node())
            .chain(p.all_functions())
            .collect();
        let frame: Vec<_> = owners
            .iter()
            .map(|n| format!("{}..{}", n.start_byte(), n.end_byte()))
            .collect();
        println!("S6FRAME {}", json!({"fixture":fixture, "owners":frame}));
        for (idx, route) in [Route::Query, Route::Manual].into_iter().enumerate() {
            for &owner in &owners {
                let (lo, hi) = p.node_line_range(&owner);
                let lines = (lo..=hi).collect();
                let result = p.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
                // Standalone production dispatch is Query. The lib overlay also
                // exercises collect(false) and collect(true) for both routes.
                let projected: Vec<_> = result.iter().map(|r| &r.span).collect();
                let live = (route == Route::Query).then(|| {
                    let spans = p.assignment_lvalue_spans_on_lines(&owner, &lines);
                    assert!(
                        spans.iter().eq(projected.iter().copied()),
                        "{fixture} {owner:?}"
                    );
                    spans.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>()
                });
                let projected: Vec<_> = projected.iter().map(|s| format!("{s:?}")).collect();
                let mut retained = Vec::new();
                let mut added = Vec::new();
                let mut records = Vec::new();
                for record in &result.emitted {
                    if record.rule_id != "builtin-recovery" {
                        retained.push(format!("{record:?}"));
                        continue;
                    }
                    let span = &record.span;
                    let id = format!("{fixture}@{}", span.start_byte);
                    let b = &record.baseline_id;
                    if !allowed.get(&id).is_some_and(|(name, state)| {
                        state == "gain"
                            && span.path.is_simple()
                            && span.path.base == *name
                            && span.end_byte == span.start_byte + name.len()
                            && b.owner == (owner.start_byte(), owner.end_byte())
                            && b.owner.0 <= b.capture.0
                            && b.capture.0 <= span.start_byte
                            && span.end_byte <= b.capture.1
                            && b.capture.1 <= b.owner.1
                    }) {
                        failures.push(format!("unexpected {id} {route:?} {record:?}"));
                    }
                    added.push(id);
                    records.push(format!("{record:?}"));
                }
                let all_removed: Vec<_> = result.removed.iter().map(|r| format!("{r:?}")).collect();
                println!(
                    "S6FULL {}",
                    json!({"group":group, "fixture":fixture, "route":format!("{route:?}"),
                    "owner":format!("{}..{}",owner.start_byte(),owner.end_byte()),
                    "retained":retained, "removed":all_removed, "gains":added, "records":records,
                    "live":live, "projected":projected})
                );
                for &(id, start, token, state) in &cases {
                    let end = start + token.len();
                    assert_eq!(&source[start..end], token);
                    if owner.start_byte() > start || owner.end_byte() < end {
                        continue;
                    }
                    seen[idx].insert(id.clone());
                    let leaf = owner.descendant_for_byte_range(start, end).unwrap();
                    let item = std::iter::successors(Some(leaf), |n| n.parent()).find(|n| {
                        n.parent().is_some_and(|p| {
                            matches!(p.kind(), "expression_statement" | "comma_expression")
                                || (p.kind() == "for_statement"
                                    && p.child_by_field_name("initializer") == Some(*n))
                        })
                    });
                    let selection: Vec<_> = result
                        .iter()
                        .filter(|r| r.span.start_byte < end && start < r.span.end_byte)
                        .collect();
                    let removed: Vec<_> = result
                        .removed
                        .iter()
                        .filter(|r| r.span.start_byte < end && start < r.span.end_byte)
                        .collect();
                    let exact = selection
                        .iter()
                        .filter(|r| {
                            r.span.start_byte == start
                                && r.span.end_byte == end
                                && r.span.path.is_simple()
                                && r.span.path.base == *token
                        })
                        .count();
                    let gains: Vec<_> = selection
                        .iter()
                        .filter(|r| r.rule_id == "builtin-recovery")
                        .collect();
                    let valid = gains.len() == 1
                        && gains.iter().all(|r| {
                            let b = &r.baseline_id;
                            r.span.start_byte == start
                                && r.span.end_byte == end
                                && r.span.line == leaf.start_position().row + 1
                                && r.span.path.base == *token
                                && r.span.path.is_simple()
                                && r.rule_version == 1
                                && r.disposition == "binding-write"
                                && r.macro_calls.is_empty()
                                && b.emitter == "cpp.builtin-declarator"
                                && b.discovery == 0
                                && b.emission == 0
                                && b.owner == (owner.start_byte(), owner.end_byte())
                                && r.dispatch == prism::ast::DefSiteDispatch::Cpp
                                && item.is_some_and(|u| b.capture == (u.start_byte(), u.end_byte()))
                        });
                    let ok = match state {
                        "gain" => exact == 1 && valid,
                        "present" => exact > 0 && gains.is_empty(),
                        "absent" => exact == 0 && gains.is_empty(),
                        "unchanged" => gains.is_empty(),
                        _ => panic!("unknown state {state}"),
                    } && removed.iter().all(|r| r.rule_id != "builtin-recovery");
                    let previous: Vec<_> = selection
                        .iter()
                        .filter(|r| r.rule_id != "builtin-recovery")
                        .map(|r| format!("{r:?}"))
                        .collect();
                    println!(
                        "S6ROW {}",
                        json!({"id":id, "route":format!("{route:?}"),
                        "owner":format!("{}..{}",owner.start_byte(),owner.end_byte()), "exact":exact,
                        "cover":selection.iter().any(|r|r.span.path.base == *token && r.span.start_byte <= start && end <= r.span.end_byte), "gains":gains.len(), "valid":valid, "previous":previous, "removed":format!("{removed:?}"),
                        "ok":ok})
                    );
                    if !ok {
                        failures.push(format!(
                            "{id} {route:?} {}..{}",
                            owner.start_byte(),
                            owner.end_byte()
                        ));
                    }
                }
            }
        }
    }
    for actual in &seen {
        assert_eq!(actual, &rows.keys().cloned().collect());
    }
    assert!(
        failures.is_empty(),
        "S6 failed rows:\n{}",
        failures.join("\n")
    );
}

fn manifest(file: &str) -> BTreeMap<String, (String, String)> {
    serde_json::from_value(staging::lock(file)).unwrap()
}

#[test]
fn xread_s6_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let rows: BTreeMap<_, _> = positions()
        .into_iter()
        .filter(|r| allocation["allocations"][s(&r["id"])] == "S6")
        .map(|r| {
            (
                s(&r["id"]).to_owned(),
                (s(&r["text"]).to_owned(), "gain".to_owned()),
            )
        })
        .collect();
    assert_eq!(rows.len(), 1);
    check(&rows, "gains");
}

#[test]
fn xread_s6_additions() {
    check(&additions(), "gains");
}

#[test]
fn xread_s6_controls() {
    let mut rows = manifest("s6/controls.json");
    let moved = manifest("s6w/additions.json");
    rows.retain(|id, _| !moved.contains_key(id));
    check(&rows, "controls");
}
