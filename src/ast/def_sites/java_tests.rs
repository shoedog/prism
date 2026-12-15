use super::*;

fn assert_conservation(result: &AssignmentSpanObservation, legacy: &[AssignmentSpanContribution]) {
    let mut original = result
        .iter()
        .filter(|c| c.rule_id == "legacy")
        .cloned()
        .collect::<Vec<_>>();
    for removed in &result.removed {
        assert_eq!(
            (removed.rule_id, removed.disposition),
            ("java-value", "read-or-nonvariable")
        );
        let mut c = removed.clone();
        c.rule_id = "legacy";
        c.disposition = "legacy-retained";
        original.push(c);
    }
    let mut expected = legacy.to_vec();
    original.sort_by_key(|c| c.baseline_id.clone());
    expected.sort_by_key(|c| c.baseline_id.clone());
    assert_eq!(original, expected);
}

fn observations(source: &str, lines: &BTreeSet<usize>, expected: &[&str]) {
    let p = ParsedFile::parse("T.java", source, Language::Java).unwrap();
    let census = CMacroCensus::of_file(&p);
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let request = Request {
            file: &p,
            owner: p.tree.root_node(),
            lines,
            route,
            census: &census,
        };
        let (_, legacy) = legacy::collect(&request, DefSiteDispatch::Java, true);
        let (spans, result) = collect(request, true);

        assert_conservation(&result, &legacy);
        let gains: Vec<_> = result
            .iter()
            .filter(|c| c.rule_id == "declaration")
            .collect();
        for c in &gains {
            let s = &c.span;
            assert_eq!(spans.iter().filter(|other| *other == s).count(), 1);
            assert_eq!(s.path.to_string(), source[s.start_byte..s.end_byte]);
        }
        assert_eq!(
            gains
                .iter()
                .map(|c| c.span.path.base.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            spans.len(),
            legacy.len() + gains.len() - result.removed.len()
        );
    }
}

#[test]
fn xread_s3a_comments_arrays_and_selected_lines() {
    let src = "class T { void f() {\n int known = 1, /*before*/\n later /*dims*/ [] = /*value*/ {1};\n int noInit;\n } }";
    observations(src, &(1..=5).collect(), &["later"]);
    observations(src, &[3].into_iter().collect(), &["later"]);
    observations(src, &BTreeSet::new(), &[]);
}

#[test]
fn xread_s3a_refuses_damaged_declaration() {
    observations(
        "class T { void f() { int a = 1, b = ; } }",
        &[1].into_iter().collect(),
        &[],
    );
}

#[test]
fn xread_s3a_later_call_has_no_return_destination() {
    let source = "class T { void f() { int a = g(), b = h(); } }";
    let p = ParsedFile::parse("T.java", source, Language::Java).unwrap();
    let call = source.find("h()").unwrap();
    assert!(p.assignment_for_exact_call(call, call + 3).is_none());
}

#[test]
fn xread_s3b_reconciles_all_legacy_records_in_each_owner_and_route() {
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dfg_xread/java");
    let s5_gains: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../tests/xread_tools/s5/java-fixture-gains.json"
    ))
    .unwrap();
    let mut files = BTreeSet::new();
    for entry in fixtures.read_dir().unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|x| x.to_str()) != Some("java") {
            continue;
        }
        let fixture = format!("java/{}", path.file_stem().unwrap().to_str().unwrap());
        files.insert(fixture.clone());
        let source = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &source, Language::Java).unwrap();
        let census = CMacroCensus::of_file(&p);
        for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
            let owner_id = if owner == p.tree.root_node() {
                "root".to_owned()
            } else {
                format!(
                    "{}:{}:{}",
                    owner.kind(),
                    owner.start_byte(),
                    owner.end_byte()
                )
            };
            let expected_updates: Vec<_> = s5_gains[&fixture]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|gain| gain[0] == owner_id.as_str())
                .map(|gain| gain[1].clone())
                .collect();
            let (a, b) = p.node_line_range(&owner);
            let lines = (a..=b).collect();
            for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
                let request = Request {
                    file: &p,
                    owner,
                    lines: &lines,
                    route,
                    census: &census,
                };
                let (_, old) = legacy::collect(&request, DefSiteDispatch::Java, true);
                let (spans, new) = collect(request, true);
                assert_conservation(&new, &old);
                let mut updates = Vec::new();
                for gain in new.iter().filter(|c| c.rule_id != "legacy") {
                    let s = &gain.span;
                    assert_eq!(spans.iter().filter(|other| *other == s).count(), 1);
                    let name = owner
                        .descendant_for_byte_range(s.start_byte, s.end_byte)
                        .unwrap();
                    let parent = name.parent().unwrap();
                    assert_eq!(name.kind(), "identifier");
                    if gain.rule_id == "plain-update" {
                        assert_eq!(gain.baseline_id.emitter, "java.update-operand");
                        assert_eq!(parent.kind(), "update_expression");
                        assert_eq!(
                            gain.baseline_id.capture,
                            (parent.start_byte(), parent.end_byte())
                        );
                        updates.push(serde_json::json!([
                            s.start_byte,
                            s.end_byte,
                            s.path.to_string(),
                            s.line,
                            p.node_text(&name)
                        ]));
                    } else {
                        assert_eq!(gain.rule_id, "declaration");
                        assert_eq!(parent.kind(), "variable_declarator");
                        assert_eq!(parent.child_by_field_name("name"), Some(name));
                        assert!(parent.child_by_field_name("value").is_some());
                    }
                }
                assert_eq!(updates, expected_updates, "{fixture} {owner_id} {route:?}");
            }
        }
    }
    let baseline: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../tests/xread_tools/positions_baseline.json"
    ))
    .unwrap();
    let locked_java = baseline["files"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|case| case.starts_with("java/"))
        .cloned()
        .collect::<BTreeSet<_>>();
    assert_eq!(files, locked_java);
}

#[test]
fn xread_s3a_field_lambda_local_and_legal_dollar_name() {
    let src = "class T { int field = 1.5f, $second = 1; Runnable r = () -> { int inner = this.field; }; }";
    let p = ParsedFile::parse("T.java", src, Language::Java).unwrap();
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let request = Request {
            file: &p,
            owner: p.tree.root_node(),
            lines: &[1].into_iter().collect(),
            route,
            census: &CMacroCensus::of_file(&p),
        };
        let (old, _) = legacy::collect(&request, DefSiteDispatch::Java, false);
        let (new, _) = collect(request, false);
        for name in ["field", "$second", "r", "inner"] {
            let start = src.find(&format!(" {name} =")).unwrap() + 1;
            let exact = |s: &&PathSpan| {
                s.start_byte == start
                    && s.end_byte == start + name.len()
                    && s.path.to_string() == name
            };
            assert_eq!(
                new.iter().filter(exact).count(),
                old.iter().filter(exact).count().max(1),
                "{name} {route:?}"
            );
        }
    }
}

#[test]
fn xread_s3a_uncertain_source_spelling_cannot_approve_a_later_name() {
    // Java translates the escaped line break before recognizing either comment.
    let source = r"class T { void f() {
        int a = 1, before = 2;
        // \uu000a /*
        int b = 1, phantom = 2;
        // */
    } }";
    observations(source, &(1..=6).collect(), &["before"]);
}

#[test]
fn xread_s3a_ordinary_literal_and_comment_escapes_preserve_geometry() {
    let source = r#"class T {
        String s = "\u00e9";
        // a literal backslash pair \\u000a and an accented letter \u00e9
        int a = 1, after = 2;
    }"#;
    let p = ParsedFile::parse("T.java", source, Language::Java).unwrap();
    assert_eq!(java::spelling_limit(&p), source.len());
    for escaped in [r"\u0022", r"\u005c", r"\u000d", r"\u00xx"] {
        let raw = format!(r#"class T {{ String s = "{escaped}"; int a=1,b=2; }}"#);
        let parsed = ParsedFile::parse("T.java", &raw, Language::Java).unwrap();
        assert_eq!(java::spelling_limit(&parsed), raw.find(escaped).unwrap());
    }
    for (raw, expected) in [
        (r"class T { /* \u002f */ int a=1,b=2; }", false),
        (r"class T { /* \u00e9 */ int a=1,b=2; }", false),
        (r"class T { int \u0061=1,b=2; }", true),
        (r"class T { char c='\u0027'; int a=1,b=2; }", true),
    ] {
        let parsed = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
        assert_eq!(java::spelling_limit(&parsed) < raw.len(), expected, "{raw}");
    }
}

#[test]
fn xread_s3a_line_comment_cr_preserves_legacy_and_stops_gains() {
    // Each case checks the entire retained contribution multiset on both routes.
    for (terminator, gains) in [
        ("\r", vec!["early"]),
        ("\n", vec!["early", "last"]),
        ("\r\n", vec!["early", "last"]),
    ] {
        let raw = format!("class T {{ void f() {{\nint a=1, early=2;\n//{terminator} /*\nint b=1, phantom=2;\n// */\nint c=1, last=2;\n}} }}");
        observations(&raw, &(1..=9).collect(), &gains);
    }
}

#[test]
fn xread_s3a_inert_and_boundary_changing_comment_escapes() {
    for (comment, safe) in [
        (r"/* a \u002f b */", true),
        (r"/* a \u002a b */", true),
        (r"/*\u002f */", true),
        (r"// \u000a", true),
        // In these three cases translation only shortens the first block comment.
        // A second balanced comment covers the rest, so the Java tokens are the
        // same. These refusals cost recall and serve no safety role here.
        (r"/* a *\u002f /* b */", false),
        (r"/* a \u002a/ /* b */", false),
        (r"/* a \u002a\uu002F /* b */", false),
        (r"// \uu000a /*", false),
    ] {
        let raw = format!(
            "class T {{ void f() {{ int a=1, early=2;\n{comment}\nint b=1, later=2;\n// */\n}} }}"
        );
        let gains: &[&str] = if safe {
            &["early", "later"]
        } else {
            &["early"]
        };
        observations(&raw, &(1..=5).collect(), gains);
    }
}
