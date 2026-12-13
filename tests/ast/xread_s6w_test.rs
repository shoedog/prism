//! Compare complete S6 observations, allowing only W01–W15. Collect all
//! unexpected positions before failing so a RED run enumerates the whole set.
use super::*;
use prism::ast::{AssignmentSpanRoute as Route, DefSiteDispatch};
use prism::call_graph::c::macro_census::CMacroCensus;
use serde_json::json;

type Rows = BTreeMap<String, (String, String)>;

fn manifest(name: &str) -> Rows {
    serde_json::from_value(staging::lock(name)).unwrap()
}

fn check(group: &str) {
    let rows = manifest(&format!("s6w/{group}.json"));
    let additions = manifest("s6w/additions.json");
    let mut carried = manifest("s6/additions.json");
    carried.extend(manifest("s6/unmarked.json"));
    let frames = staging::lock("s6w/witness-owners.json");
    let mut failures = Vec::new();
    let mut seen = BTreeSet::new();
    let fixtures: BTreeSet<_> = rows
        .keys()
        .map(|id| id.split_once('@').unwrap().0)
        .collect();
    for fixture in fixtures {
        let stem = fixture.strip_prefix("cpp/").unwrap();
        let lane = if matches!(stem, "builtin" | "imports") {
            "s6"
        } else {
            "s6w"
        };
        let path = dir().join(format!("../../xread_tools/{lane}/{stem}.cpp"));
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Cpp).unwrap();
        let census = CMacroCensus::of_file(&p);
        let owners: Vec<_> = std::iter::once(p.tree.root_node())
            .chain(p.all_functions())
            .collect();
        let names: Vec<_> = owners
            .iter()
            .map(|n| format!("{}..{}", n.start_byte(), n.end_byte()))
            .collect();
        println!(
            "S6WFRAME {}",
            json!({"fixture":fixture,"owners":names,"group":group})
        );
        if frames[fixture]["owners"] != json!(names) {
            failures.push(format!("owner inventory {fixture}"));
        }
        for route in [Route::Manual, Route::Query] {
            for (&owner, key) in owners.iter().zip(&names) {
                let (lo, hi) = p.node_line_range(&owner);
                let lines = (lo..=hi).collect();
                let result = p.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
                let projected: Vec<_> = result.iter().map(|r| format!("{:?}", r.span)).collect();
                let live = (route == Route::Query).then(|| {
                    p.assignment_lvalue_spans_on_lines(&owner, &lines)
                        .iter()
                        .map(|s| format!("{s:?}"))
                        .collect::<Vec<_>>()
                });
                if live.as_ref().is_some_and(|spans| *spans != projected) {
                    failures.push(format!("live mismatch {fixture} {route:?} {key}"));
                }
                let mut retained = Vec::new();
                let mut gains = Vec::new();
                let mut records = Vec::new();
                for r in &result.emitted {
                    let id = format!("{fixture}@{}", r.span.start_byte);
                    if r.rule_id == "builtin-recovery" && additions.contains_key(&id) {
                        gains.push(id);
                        records.push(format!("{r:?}"));
                    } else {
                        if r.rule_id == "builtin-recovery" && !carried.contains_key(&id) {
                            failures.push(format!("unexpected {fixture} {route:?} {key} {r:?}"));
                        }
                        retained.push(format!("{r:?}"));
                    }
                }
                let removed: Vec<_> = result.removed.iter().map(|r| format!("{r:?}")).collect();
                println!(
                    "S6WFULL {}",
                    json!({"group":group,"fixture":fixture,"route":format!("{route:?}"),
                    "owner":key,"gains":gains,"records":records,"retained":retained,
                    "removed":removed,"live":live,"projected":projected})
                );
                for (id, (token, state)) in rows.iter().chain(carried.iter()) {
                    let (file, offset) = id.split_once('@').unwrap();
                    let start: usize = offset.parse().unwrap();
                    let end = start + token.len();
                    if file != fixture || start < owner.start_byte() || end > owner.end_byte() {
                        continue;
                    }
                    assert_eq!(&source[start..end], token);
                    if rows.contains_key(id) {
                        seen.insert(id.clone());
                    }
                    let leaf = owner.descendant_for_byte_range(start, end).unwrap();
                    let item = std::iter::successors(Some(leaf), |n| n.parent()).find(|n| {
                        n.parent().is_some_and(|parent| {
                            matches!(parent.kind(), "expression_statement" | "comma_expression")
                                || (parent.kind() == "for_statement"
                                    && parent.child_by_field_name("initializer") == Some(*n))
                        })
                    });
                    let covering: Vec<_> = result
                        .iter()
                        .filter(|r| {
                            r.span.start_byte <= start
                                && end <= r.span.end_byte
                                && r.span.path.base == *token
                        })
                        .collect();
                    let valid = covering.len() == 1
                        && covering.iter().all(|r| {
                            let b = &r.baseline_id;
                            r.span.start_byte == start
                                && r.span.end_byte == end
                                && r.span.path.is_simple()
                                && r.span.line == leaf.start_position().row + 1
                                && r.dispatch == DefSiteDispatch::Cpp
                                && r.rule_id == "builtin-recovery"
                                && r.rule_version == 1
                                && r.disposition == "binding-write"
                                && r.macro_calls.is_empty()
                                && b.emitter == "cpp.builtin-declarator"
                                && b.discovery == 0
                                && b.emission == 0
                                && b.owner == (owner.start_byte(), owner.end_byte())
                                && item.is_some_and(|n| b.capture == (n.start_byte(), n.end_byte()))
                        });
                    let ok = match state.as_str() {
                        "gain" => valid,
                        "absent" => covering.is_empty(),
                        _ => panic!("unexpected state {state}"),
                    } && result
                        .removed
                        .iter()
                        .all(|r| r.rule_id != "builtin-recovery");
                    println!(
                        "S6WROW {}",
                        json!({"group":group,"id":id,"route":format!("{route:?}"),"owner":key,
                        "count":covering.len(),"valid":valid,"ok":ok})
                    );
                    if !ok {
                        failures.push(format!("{id} {route:?} {key} {covering:?}"));
                    }
                }
            }
        }
    }
    assert_eq!(seen, rows.keys().cloned().collect());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn xread_s6w_additions() {
    check("additions");
}

#[test]
fn xread_s6w_controls() {
    check("controls");
}
