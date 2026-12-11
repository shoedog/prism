//! S0b must supply the same owner lines as the production DFG pass.
use super::*;

#[test]
fn xread_positions_s1p_all_frozen_owner_observations_match_production() {
    let baseline = staging::lock("positions_baseline.json");
    let java_gains = [
        staging::lock("s3a/java-fixture-gains.json"),
        staging::lock("s5/java-fixture-gains.json"),
    ];
    let java_removed = staging::lock("s3b/java-fixture-removals.json");
    let mut owners = 0;
    let mut roots = 0;
    let mut rejected_ancestor_control = false;
    for (fixture, frozen) in baseline["files"].as_object().unwrap() {
        let (lang, _) = fixture.split_once('/').unwrap();
        let language = match lang {
            "c" => Language::C,
            "cpp" => Language::Cpp,
            "java" => Language::Java,
            _ => unreachable!(),
        };
        let path = dir().join(fixture).with_extension(lang);
        let source = std::fs::read_to_string(&path).unwrap();
        let parsed = ParsedFile::parse(path.to_str().unwrap(), &source, language).unwrap();
        let snapshot = observation::observe(&path);
        if language == Language::Java {
            let mut expected = frozen["observations"].clone();
            for gain in java_gains
                .iter()
                .filter_map(|slice| slice[fixture].as_array())
                .flatten()
            {
                let spans = expected[s(&gain[0])]["spans"].as_array_mut().unwrap();
                spans.push(gain[1].clone());
                spans.sort_by_key(Value::to_string);
            }
            for removal in java_removed[fixture].as_array().into_iter().flatten() {
                let spans = expected[s(&removal[0])]["spans"].as_array_mut().unwrap();
                let index = spans.iter().position(|s| *s == removal[1]).unwrap();
                spans.remove(index);
            }
            assert_eq!(snapshot["observations"], expected, "{fixture}");
        }
        assert!(
            snapshot["observations"]
                .as_object()
                .unwrap()
                .keys()
                .eq(frozen["observations"].as_object().unwrap().keys()),
            "{fixture}: owner census"
        );
        assert_eq!(snapshot["regions"], frozen["regions"], "{fixture}");
        let mut seen = BTreeSet::new();
        for node in std::iter::once(parsed.tree.root_node()).chain(parsed.all_functions()) {
            let root = node == parsed.tree.root_node();
            let id = if root {
                roots += 1;
                "root".to_string()
            } else {
                owners += 1;
                format!("{}:{}:{}", node.kind(), node.start_byte(), node.end_byte())
            };
            assert!(seen.insert(id.clone()));
            // Mirror file.rs's production owner inputs independently of the adapter.
            let (start, end) = parsed.node_line_range(&node);
            let lines = if root {
                (1..=source.lines().count() + 1).collect()
            } else {
                (start..=end).collect()
            };
            let serialize = |spans: Vec<prism::ast::PathSpan>| {
                let mut result: Vec<_> = spans
                    .into_iter()
                    .map(|s| {
                        serde_json::json!([
                            s.start_byte,
                            s.end_byte,
                            s.path.to_string(),
                            s.line,
                            &source[s.start_byte..s.end_byte]
                        ])
                    })
                    .collect();
                result.sort_by_key(Value::to_string);
                result
            };
            let production = serialize(parsed.assignment_lvalue_spans_on_lines(&node, &lines));
            assert_eq!(
                snapshot["observations"][&id]["spans"],
                serde_json::json!(production),
                "{fixture}/{id}: S0b differs from production owner input"
            );
            if fixture == "java/w50_anonymous_class_method_body"
                && id == "method_declaration:135:262"
            {
                // Negative control: full-file lines retain the entire ancestor bundle,
                // including ten emissions whose own lines lie inside this owner.
                let whole_file = (1..=source.lines().count() + 1).collect();
                let wrong = serialize(parsed.assignment_lvalue_spans_on_lines(&node, &whole_file));
                assert_eq!(wrong.len(), 14);
                assert_eq!(
                    production,
                    serde_json::from_value::<Vec<Value>>(serde_json::json!([[
                        170, 171, "z", 6, "z"
                    ]]))
                    .unwrap()
                );
                assert_eq!(
                    wrong
                        .iter()
                        .filter(|s| (5..=8).contains(&s[3].as_u64().unwrap()))
                        .count(),
                    11
                );
                assert!(parsed
                    .assignment_lvalue_spans_on_lines(&node, &BTreeSet::new())
                    .is_empty());
                rejected_ancestor_control = true;
            }
        }
        assert!(seen.iter().map(String::as_str).eq(frozen["observations"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)));
    }
    assert_eq!((owners, roots), (408, 134));
    assert!(rejected_ancestor_control);
}
