//! Same test overlay on both arms. Keep the full contribution stream so the
//! controller can match each removal to its actual pre-S7 discovery identity.
use super::*;
use prism::ast::{AssignmentSpanRoute as Route, DefSiteDispatch};
use prism::call_graph::c::macro_census::CMacroCensus;
use serde_json::json;

include!("../xread_tools/s7/raw_sites.rs");

type Rows = BTreeMap<String, (String, String)>;

fn load(fixture: &str) -> (ParsedFile, CMacroCensus) {
    let (ext, stem) = fixture.split_once('/').unwrap();
    let name = format!("{stem}.{ext}");
    let folder = dir().join("../../xread_tools/s7");
    let path = if fixture == "cpp/s02_scope" {
        dir().join(fixture).with_extension(ext)
    } else {
        folder.join(&name)
    };
    let text = std::fs::read_to_string(path).unwrap();
    let lang = if ext == "cpp" {
        Language::Cpp
    } else {
        Language::C
    };
    let file = ParsedFile::parse(&name, &text, lang).unwrap();
    let headers: &[&str] = if stem == "keyword" {
        &["keyword.h", "s7_types.h"]
    } else if text.contains("#include \"fieldref.h\"") {
        &["fieldref.h"]
    } else if stem == "typedef" {
        &["ty.h"]
    } else {
        &[]
    };
    if !headers.is_empty() {
        let mut files = BTreeMap::from([(name.clone(), file)]);
        for &h in headers {
            files.insert(
                h.to_owned(),
                ParsedFile::parse(
                    h,
                    &std::fs::read_to_string(folder.join(h)).unwrap(),
                    Language::Cpp,
                )
                .unwrap(),
            );
        }
        let census = CMacroCensus::from_files(&files);
        (files.remove(&name).unwrap(), census)
    } else {
        let census = CMacroCensus::of_file(&file);
        (file, census)
    }
}

fn check(group: &str) {
    let rows: Rows = serde_json::from_value(staging::lock(&format!("s7/{group}.json"))).unwrap();
    let frames = staging::lock("s7/witness-owners.json");
    let removals: Rows = serde_json::from_value(staging::lock("s7/removals.json")).unwrap();
    let mut failures = Vec::new();
    let mut seen = BTreeSet::new();
    for fixture in rows
        .keys()
        .map(|id| id.split_once('@').unwrap().0)
        .collect::<BTreeSet<_>>()
    {
        let (p, census) = load(fixture);
        let owners: Vec<_> = std::iter::once(p.tree.root_node())
            .chain(p.all_functions())
            .collect();
        let names: Vec<_> = owners
            .iter()
            .map(|o| format!("{}..{}", o.start_byte(), o.end_byte()))
            .collect();
        println!(
            "S7FRAME {}",
            json!({"group":group,"fixture":fixture,"owners":names})
        );
        if frames[fixture]["owners"] != json!(names) {
            failures.push(format!("owner inventory {fixture}"));
        }
        for route in [Route::Query, Route::Manual] {
            for (&owner, key) in owners.iter().zip(&names) {
                let (lo, hi) = p.node_line_range(&owner);
                let lines = (lo..=hi).collect();
                let got = p.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
                let projected: Vec<_> = got.iter().map(|r| format!("{:?}", r.span)).collect();
                // The public live API only takes a file-local census. The lib
                // adapter also compares Manual and the cross-file N27 census.
                let live = (route == Route::Query
                    && !matches!(
                        fixture,
                        "cpp/keyword" | "cpp/headerhead" | "cpp/headerfield"
                    ))
                .then(|| {
                    p.assignment_lvalue_spans_on_lines(&owner, &lines)
                        .iter()
                        .map(|s| format!("{s:?}"))
                        .collect::<Vec<_>>()
                });
                if live.as_ref().is_some_and(|s| *s != projected) {
                    failures.push(format!("live mismatch {fixture} {route:?} {key}"));
                }
                let mut retained = Vec::new();
                let mut prior = Vec::new();
                let mut changed = Vec::new();
                let mut invalid = false;
                for (removed, records) in [(false, &got.emitted), (true, &got.removed)] {
                    for record in records {
                        let span = &record.span;
                        let id = format!("{fixture}@{}", span.start_byte);
                        if removed && record.rule_id != "builtin-conditional" {
                            prior.push(format!("{record:?}"));
                        } else if let Some((token, _)) = removals.get(&id) {
                            let b = &record.baseline_id;
                            let line = p.source[..span.start_byte]
                                .bytes()
                                .filter(|&b| b == b'\n')
                                .count()
                                + 1;
                            let leaf = owner
                                .descendant_for_byte_range(span.start_byte, span.end_byte)
                                .unwrap();
                            let valid = span.path.is_simple()
                                && span.path.base == *token
                                && span.end_byte == span.start_byte + token.len()
                                && span.line == line
                                && record.dispatch == DefSiteDispatch::Cpp
                                && record.rule_version == 1
                                && b.owner == (owner.start_byte(), owner.end_byte())
                                && (id != "cpp/s02_scope@206"
                                    || route != Route::Query
                                    || b.discovery == if owner.start_byte() == 0 { 5 } else { 3 })
                                && b.emitter
                                    == if route == Route::Query {
                                        "query.assign"
                                    } else {
                                        "manual.node"
                                    }
                                && std::iter::successors(Some(leaf), |n| n.parent()).any(|n| {
                                    n.kind() == "assignment_expression"
                                        && (n.start_byte(), n.end_byte()) == b.capture
                                        && n.child_by_field_name("left")
                                            .is_some_and(|l| l.end_byte() >= span.end_byte)
                                })
                                && if removed {
                                    record.disposition == "read-or-nonvariable"
                                } else {
                                    record.rule_id == "legacy"
                                };
                            invalid |= !valid;
                            changed.push(json!([
                                id,
                                removed,
                                valid,
                                format!(
                                    "{:?}",
                                    (
                                        span,
                                        b,
                                        record.dispatch,
                                        record.rule_version,
                                        &record.macro_calls
                                    )
                                )
                            ]));
                        } else {
                            invalid |= removed || record.rule_id == "builtin-conditional";
                            retained.push(format!("{record:?}"));
                        }
                    }
                }
                if invalid {
                    failures.push(format!("bad ledger {fixture} {route:?} {key}"));
                }
                println!(
                    "S7FULL {}",
                    json!({"group":group,"fixture":fixture,"owner":key,"route":format!("{route:?}"),"retained":retained,"prior":prior,"changed":changed,"live":live,"projected":projected})
                );
                for (id, (token, state)) in &rows {
                    let (file, start) = id.split_once('@').unwrap();
                    let start: usize = start.parse().unwrap();
                    let end = start + token.len();
                    if file != fixture || start < owner.start_byte() || end > owner.end_byte() {
                        continue;
                    }
                    assert_eq!(&p.source[start..end], token);
                    seen.insert(id.clone());
                    let count = got
                        .iter()
                        .filter(|r| {
                            r.span.start_byte == start
                                && r.span.end_byte == end
                                && r.span.path.to_string() == *token
                        })
                        .count();
                    let moved = changed
                        .iter()
                        .filter(|m| m[0] == *id && m[1] == true && m[2] == true)
                        .count();
                    let ok = match state.as_str() {
                        "removed" => {
                            moved == 1
                                && !got
                                    .iter()
                                    .any(|r| r.span.start_byte <= start && end <= r.span.end_byte)
                        }
                        "present" => {
                            moved == 0
                                && match id.as_str() {
                                    "cpp/c15@39" => count == 2,
                                    "cpp/c16@32" | "cpp/rhs@309" => count == 1,
                                    _ => count > 0,
                                }
                        }
                        _ => panic!("unknown state {state}"),
                    };
                    println!(
                        "S7ROW {}",
                        json!({"group":group,"id":id,"route":format!("{route:?}"),"owner":key,"count":count,"moved":moved,"ok":ok})
                    );
                    if !ok {
                        failures.push(format!("{id} {route:?} {key} {count}/{moved}"));
                    }
                }
            }
        }
    }
    assert_eq!(seen, rows.keys().cloned().collect());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn xread_s7_positives() {
    check("removals");
}
#[test]
fn xread_s7_controls() {
    check("controls");
    // Each protected condition has two independent discoveries. The paired
    // FULL records bind both IDs to the base. Select each capture alone too.
    for (key, at, outer, inner) in [
        ("cpp/outer", 71, (3, 29, 105), (5, 70, 83)),
        ("cpp/outer", 174, (10, 124, 206), (12, 173, 186)),
        ("cpp/bodies", 85, (2, 23, 125), (4, 84, 99)),
        ("cpp/bodies", 282, (11, 230, 326), (13, 281, 296)),
    ] {
        let (file, census) = load(key);
        let mut checked = 0;
        for owner in std::iter::once(file.tree.root_node())
            .chain(file.all_functions())
            .filter(|owner| owner.byte_range().contains(&at))
        {
            for route in [Route::Manual, Route::Query] {
                let ids = |lines| {
                    let obs = file.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
                    assert!(!obs.removed.iter().any(|r| r.span.start_byte == at));
                    obs.iter()
                        .filter(|r| r.span.start_byte == at)
                        .map(|r| r.baseline_id.clone())
                        .collect::<Vec<_>>()
                };
                let (lo, hi) = file.node_line_range(&owner);
                let all = ids((lo..=hi).collect());
                assert_eq!(all.len(), 2);
                for (line, start, end) in [outer, inner] {
                    let single = ids(BTreeSet::from([line]));
                    assert_eq!(single.len(), 1);
                    assert_eq!(single[0].capture, (start, end));
                    assert!(all.contains(&single[0]));
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 4);
    }
}

#[test]
fn xread_s7_refusal_trace() {
    if std::env::var_os("S7_TRACE_CHILD").is_some() {
        for key in staging::lock("s7/witness-owners.json")
            .as_object()
            .unwrap()
            .keys()
        {
            let (file, census) = load(key);
            for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
                let (lo, hi) = file.node_line_range(&owner);
                for lines in [BTreeSet::new(), (lo..=hi).collect()] {
                    eprintln!(
                        "S7REQUEST {key} {}..{} {}",
                        owner.start_byte(),
                        owner.end_byte(),
                        !lines.is_empty()
                    );
                    let got =
                        file.observe_assignment_lvalue_spans(&owner, &lines, Route::Query, &census);
                    if lines.is_empty() {
                        assert!(got.is_empty())
                    }
                    println!("S7OBS {key} {got:?}");
                }
            }
        }
        return;
    }
    let run = |enabled: &str| {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["xread_s7_refusal_trace", "--nocapture", "--test-threads=1"])
            .env("S7_TRACE_CHILD", "1")
            .env("PRISM_XREAD_PHASE_TRACE", enabled)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let obs: Vec<_> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .filter_map(|s| s.split_once("S7OBS ").map(|(_, o)| o.to_owned()))
            .collect();
        assert_eq!(obs.len(), 2 * 613);
        let mut active = String::new();
        let mut events = Vec::new();
        let mut requests = BTreeSet::new();
        for line in String::from_utf8(out.stderr).unwrap().lines() {
            if let Some(request) = line.strip_prefix("S7REQUEST ") {
                active = request.to_owned();
                assert!(requests.insert(active.clone()));
            } else if line.starts_with("#1081") {
                let (channel, data) = line.split_once(' ').unwrap();
                events.push((
                    channel.to_owned(),
                    active.clone(),
                    serde_json::from_str::<Value>(data).unwrap(),
                ));
            }
        }
        assert_eq!(requests.len(), obs.len());
        (obs, events)
    };
    let (before, off) = run("0");
    let (after, mut on) = run("1");
    assert!(off.is_empty());
    assert_eq!(before, after);
    let frames = staging::lock("s7/witness-owners.json");
    let refusals = staging::lock("s7/traces.json");
    let exposures = staging::lock("s7/exposures.json");
    let mut expected = Vec::new();
    for (channel, rows) in [("#1081", &refusals), ("#1081-exposure", &exposures)] {
        for row in rows.as_array().unwrap() {
            let (stem, ext) = s(&row["path"]).rsplit_once('.').unwrap();
            let key = format!("{ext}/{stem}");
            let start = row["start"].as_u64().unwrap();
            for owner in frames[&key]["owners"].as_array().unwrap() {
                let (lo, hi) = s(owner).split_once("..").unwrap();
                if (lo.parse::<u64>().unwrap()..hi.parse().unwrap()).contains(&start) {
                    expected.push((
                        channel.to_owned(),
                        format!("{key} {} true", s(owner)),
                        row.clone(),
                    ));
                }
            }
        }
    }
    // Pin the entire multiset including request identity. Empty requests
    // cannot borrow a diagnostic from another request for the same owner.
    for events in [&mut on, &mut expected] {
        events.sort_by_key(|(channel, request, row)| {
            (
                channel.clone(),
                request.clone(),
                row["start"].as_u64().unwrap(),
            )
        });
    }
    assert_eq!(on.iter().filter(|e| e.0 == "#1081").count(), 386);
    assert_eq!(on.len(), 386 + 2);
    assert_eq!(on, expected);
    println!(
        "S7TRACES {}",
        json!({"refusals":refusals,"exposures":exposures})
    );
}

#[test]
fn xread_s7_grammar() {
    let mut sites = Vec::new();
    for key in staging::lock("s7/witness-owners.json")
        .as_object()
        .unwrap()
        .keys()
    {
        let (file, _) = load(key);
        if file.language == Language::Cpp {
            sites.extend(
                raw_sites(&file)
                    .into_iter()
                    .map(|(lo, hi)| json!([key, lo, hi])),
            );
        }
    }
    let pinned = staging::lock("s7/sites.json");
    let expected: Vec<_> = pinned
        .as_array()
        .unwrap()
        .iter()
        .map(|row| json!([row[0], row[1], row[2]]))
        .collect();
    assert_eq!(sites, expected);

    for (stem, kind) in [
        ("defaults", "optional_parameter_declaration"),
        ("member", "optional_parameter_declaration"),
        ("outofline", "parameter_list"),
        ("qmember", "parameter_list"),
        ("fptr", "pointer_declarator"),
        ("declsuffix", "parameter_list"),
        ("typed", "template_argument_list"),
        ("aliasok", "array_declarator"),
        ("boundok", "array_declarator"),
        ("templatealias", "type_definition"),
        ("alignment", "alignas_qualifier"),
        ("ext", "extension_expression"),
        ("offsetok", "offsetof_expression"),
        ("offsetcall", "offsetof_expression"),
        ("macrochain", "argument_list"),
        ("declchain", "argument_list"),
        ("m1", "parameter_list"),
        ("m2", "parameter_list"),
        ("m3", "parameter_list"),
        ("free", "parameter_list"),
        ("ctorparam", "optional_parameter_declaration"),
        ("headerhead", "parameter_list"),
        ("multi", "argument_list"),
        ("paste", "argument_list"),
        ("proxy", "argument_list"),
    ] {
        let (file, _) = load(&format!("cpp/{stem}"));
        let at = file.source.find("c ?").unwrap();
        let leaf = file
            .tree
            .root_node()
            .descendant_for_byte_range(at, at + 1)
            .unwrap();
        assert!(
            std::iter::successors(leaf.parent(), |n| n.parent()).any(|n| n.kind() == kind),
            "{stem}"
        );
    }
    let (file, census) = load("cpp/opened");
    assert!(census.get("OPEN").unwrap().paren_open);
    let root = file.tree.root_node();
    let block = root.descendant_for_byte_range(148, 149).unwrap();
    let item = std::iter::successors(Some(block), |n| n.parent())
        .find(|n| n.parent() == Some(root))
        .unwrap();
    assert!(item.start_byte() > file.source.rfind("OPEN").unwrap());
    for (stem, count) in [
        ("fieldref", 2),
        ("fieldthird", 3),
        ("fieldbrace", 2),
        ("headerfield", 2),
    ] {
        let (file, _) = load(&format!("cpp/{stem}"));
        let at = file.source.find("c ?").unwrap();
        let leaf = file
            .tree
            .root_node()
            .descendant_for_byte_range(at, at + 1)
            .unwrap();
        let field = std::iter::successors(leaf.parent(), |n| n.parent())
            .find(|n| n.kind() == "field_declaration")
            .unwrap();
        let parts: Vec<_> = field
            .children_by_field_name("default_value", &mut field.walk())
            .collect();
        assert_eq!(parts.len(), count);
        assert!(parts.last().unwrap().byte_range().contains(&at));
    }
    for (stem, inside) in [("ref1", true), ("refgnu", false), ("methodref", true)] {
        let (file, _) = load(&format!("cpp/{stem}"));
        let at = file.source.find("c ?").unwrap();
        let leaf = file
            .tree
            .root_node()
            .descendant_for_byte_range(at, at + 1)
            .unwrap();
        let recovered = std::iter::successors(leaf.parent(), |n| n.parent())
            .find(|n| {
                n.kind() == "function_definition"
                    && n.parent().unwrap().kind() == "compound_statement"
            })
            .unwrap();
        assert_eq!(
            recovered
                .child_by_field_name("declarator")
                .unwrap()
                .has_error(),
            inside
        );
        assert!(recovered.has_error());
    }
    let (file, _) = load("cpp/aliases");
    for at in [71, 88] {
        assert_eq!(
            file.tree
                .root_node()
                .descendant_for_byte_range(at, at + 6)
                .unwrap()
                .kind(),
            "primitive_type"
        );
    }
    // All seven argument_list parents in tree-sitter-cpp 0.23.4. The GNU
    // attribute nests a normal annotate call inside its own argument list.
    for (stem, parents) in [
        ("ctor", &["field_initializer"][..]),
        ("direct", &["init_declarator"]),
        ("newtype", &["new_expression"]),
        ("attr", &["attribute"]),
        ("gnukey", &["call_expression", "attribute_specifier"]),
        ("mod", &["ms_based_modifier"]),
    ] {
        for suffix in ["", "_keep"] {
            let (file, _) = load(&format!("cpp/{stem}{suffix}"));
            let root = file.tree.root_node();
            assert!(!root.has_error());
            let at = file.source.find("c ?").unwrap();
            let leaf = root.descendant_for_byte_range(at, at + 1).unwrap();
            let actual: Vec<_> = std::iter::successors(Some(leaf), |n| n.parent())
                .filter(|n| n.kind() == "argument_list")
                .map(|n| n.parent().unwrap().kind())
                .collect();
            assert_eq!(actual, parents, "{stem}{suffix}");
        }
    }
    let (ops, _) = load("cpp/ops");
    let definition = ops.all_functions()[0];
    let outer = definition.child_by_field_name("declarator").unwrap();
    let group = outer.child_by_field_name("declarator").unwrap();
    assert_eq!(group.kind(), "parenthesized_declarator");
    let pointer = group.named_child(0).unwrap();
    assert_eq!(pointer.kind(), "pointer_declarator");
    let inner = pointer.child_by_field_name("declarator").unwrap();
    for (d, params) in [(outer, "(int p)"), (inner, "(Tag p)")] {
        assert_eq!(d.kind(), "function_declarator");
        assert_eq!(
            ops.node_text(&d.child_by_field_name("parameters").unwrap()),
            params
        );
    }
    for (key, marker, kind) in [
        ("cpp/s02_scope", "(o ?", "assignment_expression"),
        ("c/c11", "(o ?", "assignment_expression"),
        ("cpp/c10", "(o ?:", "assignment_expression"),
        ("cpp/d25", "(K&)", "cast_expression"),
        ("cpp/c13a", "(int&)", "cast_expression"),
        ("cpp/d43", "o ?", "conditional_expression"),
        ("cpp/c18", "K (x)", "expression_statement"),
    ] {
        let (p, _) = load(key);
        let start = p.source.find(marker).unwrap();
        let n = p
            .tree
            .root_node()
            .descendant_for_byte_range(start, start + 1)
            .unwrap();
        let n = std::iter::successors(Some(n), |n| n.parent())
            .find(|n| n.kind() == kind)
            .unwrap();
        if key == "cpp/c18" {
            assert_eq!(n.named_child(0).unwrap().kind(), "call_expression");
            continue;
        }
        if key == "cpp/d43" {
            assert_eq!(
                n.child_by_field_name("alternative").unwrap().kind(),
                "assignment_expression"
            );
            continue;
        }
        let a = if kind == "cast_expression" {
            assert_eq!(
                n.child_by_field_name("type").unwrap().kind(),
                "type_descriptor"
            );
            n.child_by_field_name("value").unwrap()
        } else {
            n
        };
        assert_eq!(a.kind(), "assignment_expression");
        assert_eq!(
            p.node_text(&a.child_by_field_name("operator").unwrap()),
            "="
        );
        assert!(a.child_by_field_name("right").is_some());
        let lhs = a.child_by_field_name("left").unwrap();
        assert_eq!(lhs.kind(), "parenthesized_expression");
        let t = lhs.named_child(0).unwrap();
        assert_eq!(t.kind(), "conditional_expression");
        for f in ["condition", "consequence", "alternative"] {
            assert_eq!(
                t.child_by_field_name(f).map(|n| n.kind()),
                if key == "cpp/c10" && f == "consequence" {
                    None
                } else {
                    Some("identifier")
                }
            );
        }
    }
}
