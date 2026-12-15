use prism::{ast::ParsedFile, languages::Language};

#[path = "../../src/ast/def_sites/java_spelling.rs"]
mod java_spelling;
#[path = "../xread_tools/s3a/profile_declarations.rs"]
mod profile_declarations;

#[test]
fn xread_s3a_profile_emits_owner_relative_grammar_facts() {
    let src = r"class T { int a=1, outer=new T(){ void f(){int b=1, inner=2;} }, bad=;
        void g(){ int x=1, _=2, clean=3;
        // \u000a /*
        int y=1, phantom=2;
        // */
        } }";
    let p = ParsedFile::parse("T.java", src, Language::Java).unwrap();
    let (facts, _) = profile_declarations::inventory(&p, java_spelling::spelling_limit(&p));
    let named = |name: &str| facts.iter().find(|d| d["name"][2] == name).unwrap();
    assert_eq!(named("_")["name_kind"], "underscore_pattern");
    assert_eq!(named("clean")["name_kind"], "identifier");
    assert_eq!(named("clean")["spelling_eligible"], true);
    assert!(named("clean")["damage"].is_null());
    assert_eq!(named("phantom")["spelling_eligible"], false);
    let damage = &named("inner")["damage"];
    let start = src.find("int a=").unwrap();
    let end = src.find("bad=;").unwrap() + "bad=;".len();
    assert_eq!(damage, &serde_json::json!([start, end]));
    let method = p
        .all_functions()
        .into_iter()
        .find(|n| p.node_text(n).starts_with("void f"))
        .unwrap();
    assert!(start < method.start_byte() && method.end_byte() < end);
    let census = prism::call_graph::c::macro_census::CMacroCensus::of_file(&p);
    for (owner, expected) in [(p.tree.root_node(), false), (method, true)] {
        let (lo, hi) = p.node_line_range(&owner);
        for route in [
            prism::ast::AssignmentSpanRoute::Query,
            prism::ast::AssignmentSpanRoute::Manual,
        ] {
            let observed =
                p.observe_assignment_lvalue_spans(&owner, &(lo..=hi).collect(), route, &census);
            let name = src.find("inner").unwrap();
            assert_eq!(
                observed
                    .iter()
                    .filter(|c| c.baseline_id.emitter == "java.declared-name"
                        && (c.span.start_byte, c.span.end_byte) == (name, name + 5))
                    .count(),
                usize::from(expected)
            );
        }
    }
}

#[test]
fn xread_s3b_profile_records_every_write_target() {
    let raw = "class T { void f(int[] a, int[] b) {
        int u = a[((int[])a)[0]++];
        int v = a[(((int[])b)[1] = 0)];
        int w = a[(a[2] += 1)];
        int x = a[b[3]++];
    } }";
    let file = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!file.tree.root_node().has_error());
    let (_, mut writes) =
        profile_declarations::inventory(&file, java_spelling::spelling_limit(&file));
    writes.sort_by_key(|w| w[0].as_u64().unwrap());
    let expected = [
        ("((int[])a)[0]", None),
        ("((int[])b)[1]", None),
        ("a[2]", Some("a[]")),
        ("b[3]", Some("b[]")),
    ]
    .map(|(target, path)| {
        let start = raw.find(target).unwrap();
        serde_json::json!([start, start + target.len(), path])
    });
    assert_eq!(writes.as_slice(), expected.as_slice());
}
