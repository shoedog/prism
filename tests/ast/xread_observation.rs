//! Test-only observation adapter; no classification or contribution normalization.
use prism::{ast::ParsedFile, languages::Language};
use serde_json::{json, Value};

pub fn observe(path: &std::path::Path) -> Value {
    let source = std::fs::read_to_string(path).unwrap();
    let language = match path.extension().unwrap().to_str().unwrap() {
        "c" => Language::C,
        "cpp" => Language::Cpp,
        "java" => Language::Java,
        other => panic!("unsupported language {other}"),
    };
    let parsed = ParsedFile::parse(path.to_str().unwrap(), &source, language).unwrap();
    let census = prism::call_graph::c::macro_census::CMacroCensus::of_file(&parsed);
    let root = parsed.tree.root_node();
    let mut observations = serde_json::Map::new();
    for (id, node) in std::iter::once(("root".to_string(), root)).chain(
        super::frozen_owners(&parsed).into_iter().map(|n| {
            (
                format!("{}:{}:{}", n.kind(), n.start_byte(), n.end_byte()),
                n,
            )
        }),
    ) {
        let (start, end) = parsed.node_line_range(&node);
        let lines: std::collections::BTreeSet<_> = if id == "root" {
            (1..=source.lines().count() + 1).collect()
        } else {
            // Same inclusive owner selection as the production DFG pass.
            (start..=end).collect()
        };
        let mut spans: Vec<_> = parsed
            .observe_assignment_lvalue_spans(
                &node,
                &lines,
                prism::ast::AssignmentSpanRoute::Query,
                &census,
            )
            .into_iter()
            .map(|c| c.span)
            .map(|s| {
                json!([
                    s.start_byte,
                    s.end_byte,
                    s.path.to_string(),
                    s.line,
                    &source[s.start_byte..s.end_byte]
                ])
            })
            .collect();
        spans.sort_by_key(Value::to_string);
        observations.insert(
            id,
            json!({"range":[node.start_byte(),node.end_byte()], "spans":spans}),
        );
    }
    let mut regions = Vec::new();
    let mut nodes = vec![root];
    while let Some(n) = nodes.pop() {
        nodes.extend(n.named_children(&mut n.walk()));
        let target = match n.kind() {
            "assignment_expression" => n.child_by_field_name("left"),
            "update_expression" => n
                .child_by_field_name("argument")
                .or_else(|| n.child_by_field_name("operand")),
            "sizeof_expression" | "typeid_expression" => Some(n),
            _ => None,
        };
        if let Some(t) = target {
            regions.push(json!([t.start_byte(), t.end_byte()]));
        }
    }
    regions.sort_by_key(Value::to_string);
    json!({"observations":observations,"regions":regions})
}

pub fn selected(span: &Value, row: &Value, selector: &Value) -> bool {
    let (a, b) = (row["start"].as_u64().unwrap(), row["end"].as_u64().unwrap());
    let (s, e) = (span[0].as_u64().unwrap(), span[1].as_u64().unwrap());
    // Preserve a span's carriers without capturing legitimate new names inside it.
    if row["kind"] == "span" {
        return s <= a && b <= e;
    }
    (s <= a && b <= e)
        || (selector["expanded"] == true
            && selector["region"][0].as_u64().unwrap() <= s
            && s < selector["region"][1].as_u64().unwrap())
        || (selector["overlap"] == true && s < b && a < e)
}

pub fn pin_matches(actual: &Value, baseline: &Value, row: &Value, selector: &Value) -> bool {
    let (Some(a), Some(b)) = (actual.as_object(), baseline.as_object()) else {
        return false;
    };
    if a.keys().ne(b.keys())
        || selector["indices"].as_object().unwrap().keys().ne(b.keys())
        || b.iter().any(|(k, v)| a[k]["range"] != v["range"])
    {
        return false;
    }
    for (owner, indices) in selector["indices"].as_object().unwrap() {
        let mut want: Vec<_> = indices
            .as_array()
            .unwrap()
            .iter()
            .map(|i| &b[owner]["spans"][i.as_u64().unwrap() as usize])
            .filter(|span| row["kind"] != "span" || selected(span, row, selector))
            .map(Value::to_string)
            .collect();
        let mut got: Vec<_> = a[owner]["spans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| selected(s, row, selector))
            .map(Value::to_string)
            .collect();
        want.sort();
        got.sort();
        if want != got {
            return false;
        }
    }
    true
}

#[allow(dead_code)]
fn main() {
    let path = std::env::args().nth(1).unwrap();
    println!("{}", observe(path.as_ref()));
}
