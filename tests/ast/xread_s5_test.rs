//! Candidate tests run unchanged on the pinned pre-S5 source by the RED overlay.
use super::*;
use prism::ast::AssignmentSpanRoute as Route;
use prism::call_graph::c::macro_census::CMacroCensus;
use serde_json::json;

fn check(rows: &BTreeMap<String, (String, String)>) {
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
            .join("../../xread_tools/s5")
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
        for (idx, route) in [Route::Query, Route::Manual].into_iter().enumerate() {
            for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
                let (lo, hi) = p.node_line_range(&owner);
                let result =
                    p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
                for &(id, start, token, state) in &cases {
                    let end = start + token.len();
                    assert_eq!(&source[start..end], token);
                    if owner.start_byte() > start || owner.end_byte() < end {
                        continue;
                    }
                    seen[idx].insert(id.clone());
                    let leaf = owner.descendant_for_byte_range(start, end).unwrap();
                    let update = std::iter::successors(Some(leaf), |n| n.parent())
                        .find(|n| n.kind() == "update_expression");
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
                        .filter(|r| r.rule_id == "plain-update")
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
                                && b.emitter == format!("{lang}.update-operand")
                                && b.discovery == 0
                                && b.emission == 0
                                && b.owner == (owner.start_byte(), owner.end_byte())
                                && update
                                    .is_some_and(|u| b.capture == (u.start_byte(), u.end_byte()))
                        });
                    let ok = match state {
                        "gain" => exact == 1 && valid,
                        "present" => exact > 0 && gains.is_empty(),
                        "absent" => exact == 0 && gains.is_empty(),
                        "unchanged" => gains.is_empty(),
                        // G-6 determines the tree. The cross-arm gate checks the
                        // resulting gain, or exact baseline preservation on recovery.
                        "grammar" => true,
                        _ => panic!("unknown state {state}"),
                    } && removed.iter().all(|r| r.rule_id != "plain-update");
                    let previous: Vec<_> = selection
                        .iter()
                        .filter(|r| r.rule_id != "plain-update")
                        .map(|r| format!("{r:?}"))
                        .collect();
                    println!(
                        "S5ROW {}",
                        json!({"id":id, "route":format!("{route:?}"),
                        "owner":format!("{}..{}",owner.start_byte(),owner.end_byte()), "exact":exact,
                        "gains":gains.len(), "valid":valid, "previous":previous, "removed":format!("{removed:?}"),
                        "paren":update.is_some_and(|u| !u.has_error() && u.parent().is_some_and(|p| !p.has_error())
                            && leaf.parent().is_some_and(|n| n.kind()=="parenthesized_expression" && n.parent()==Some(u))),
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
        "S5 failed rows:\n{}",
        failures.join("\n")
    );
}

fn manifest(file: &str) -> BTreeMap<String, (String, String)> {
    serde_json::from_value(staging::lock(file)).unwrap()
}

#[test]
fn xread_s5_all_assigned_rows() {
    let allocation = staging::lock("slice_allocation.json");
    let rows: BTreeMap<_, _> = positions()
        .into_iter()
        .filter(|r| allocation["allocations"][s(&r["id"])] == "S5")
        .map(|r| {
            (
                s(&r["id"]).to_owned(),
                (s(&r["text"]).to_owned(), "gain".to_owned()),
            )
        })
        .collect();
    assert_eq!(rows.len(), 5);
    check(&rows);
}

#[test]
fn xread_s5_additions() {
    check(&manifest("s5/additions.json"));
}

#[test]
fn xread_s5_controls() {
    check(&manifest("s5/controls.json"));
}

#[test]
fn xread_s5_parenthesized_witnesses() {
    check(&manifest("s5/grammar.json"));
}
