//! The module-binding lookups against the search of the whole tree, and how often that search runs.

use super::*;
use crate::algorithms::taint::js_ts::sinks::js_ts_sink_outcome;
use crate::algorithms::taint::sink_match::SinkMatchOutcome;
use prism::ast::tree_helpers::collect_calls;
use prism::languages::Language;

#[path = "binding_programs.rs"]
mod programs;

/// `js_ts_imported_member_binding_visible_at_call` as it was before the list of candidates.
fn old_imported_member_binding_visible_at_call(
    parsed: &ParsedFile,
    call: &Node<'_>,
    local_name: &str,
    module_name: &str,
    imported_member: &str,
) -> bool {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        if child.kind() == "import_statement"
            && js_ts_import_statement_binds_member(
                parsed,
                &child,
                local_name,
                module_name,
                imported_member,
            )
        {
            return true;
        }
    }

    let mut declarations = Vec::new();
    collect_js_ts_assignment_like_nodes(root, parsed, &mut declarations);
    declarations.iter().any(|decl| {
        decl.kind() == "variable_declarator"
            && js_ts_require_declarator_binds_member(
                parsed,
                decl,
                local_name,
                module_name,
                imported_member,
            )
            && js_ts_import_declarator_visible_at_call(parsed, call, decl)
    })
}

/// `js_ts_module_binding_visible_at_call` as it was before the list of candidates.
fn old_module_binding_visible_at_call(
    parsed: &ParsedFile,
    call: &Node<'_>,
    local_name: &str,
    module_name: &str,
) -> bool {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        if child.kind() == "import_statement"
            && js_ts_import_statement_binds_module(parsed, &child, local_name, module_name)
        {
            return true;
        }
    }

    let mut declarations = Vec::new();
    collect_js_ts_assignment_like_nodes(root, parsed, &mut declarations);
    declarations.iter().any(|decl| {
        decl.kind() == "variable_declarator"
            && js_ts_require_declarator_binds_module(parsed, decl, local_name, module_name)
            && js_ts_assignment_visible_before_context(parsed, call, decl)
    })
}

/// Every module of the sink tables, and one that is in none.
const MODULES: [&str; 13] = [
    "axios",
    "got",
    "superagent",
    "http",
    "node:http",
    "https",
    "node:https",
    "undici",
    "node-fetch",
    "cross-fetch",
    "isomorphic-fetch",
    "js-yaml",
    "lodash",
];
const MEMBERS: [&str; 5] = ["get", "post", "request", "fetch", "load"];
const SCHEMA_MEMBER: &str = "JSON_SCHEMA";

fn identifier_texts<'a>(parsed: &'a ParsedFile, node: Node<'_>, out: &mut BTreeSet<&'a str>) {
    if node.kind().contains("identifier") {
        out.insert(&parsed.source[node.byte_range()]);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        identifier_texts(parsed, child, out);
    }
}

/// Asks both lookups and the old ones every question about the file, and returns how many answers
/// were "yes".
fn compare(parsed: &ParsedFile, label: &str) -> usize {
    let mut calls = Vec::new();
    collect_calls(parsed, parsed.tree.root_node(), &mut calls);
    assert!(!calls.is_empty(), "{label}: no call");
    let mut names = BTreeSet::from(["absent"]);
    identifier_texts(parsed, parsed.tree.root_node(), &mut names);

    let mut yes = 0;
    for call in &calls {
        for name in &names {
            for module in MODULES {
                let question = format!("{label}: {name} from {module} at {}", call.start_byte());
                let old = old_module_binding_visible_at_call(parsed, call, name, module);
                let new = js_ts_module_binding_visible_at_call(parsed, call, name, module);
                assert_eq!(new, old, "{question}");
                yes += usize::from(old);
                for member in MEMBERS.into_iter().chain([SCHEMA_MEMBER]) {
                    let old = old_imported_member_binding_visible_at_call(
                        parsed, call, name, module, member,
                    );
                    let new = js_ts_imported_member_binding_visible_at_call(
                        parsed, call, name, module, member,
                    );
                    assert_eq!(new, old, "{question}, member {member}");
                    yes += usize::from(old);
                }
            }
        }
    }
    yes
}

fn languages(ts_only: bool) -> &'static [(Language, &'static str)] {
    const ALL: [(Language, &str); 3] = [
        (Language::JavaScript, "js"),
        (Language::TypeScript, "ts"),
        (Language::Tsx, "tsx"),
    ];
    if ts_only {
        &ALL[1..]
    } else {
        &ALL
    }
}

fn parse(source: &str, language: Language, extension: &str) -> ParsedFile {
    ParsedFile::parse(&format!("app.{extension}"), source, language).unwrap()
}

#[test]
fn both_lookups_answer_as_the_search_of_the_whole_tree() {
    for &(name, source, sink) in programs::PROGRAMS {
        for &(language, extension) in languages(programs::TS_ONLY.contains(&name)) {
            let label = format!("{name} ({extension})");
            let yes = compare(&parse(source, language, extension), &label);
            if sink {
                assert!(yes > 0, "{label}: every answer is no");
            }
        }
    }
}

/// Lines with a sink, asked as the taint walk asks without a path: every line of the file.
fn sink_lines(parsed: &ParsedFile) -> Vec<usize> {
    (1..=parsed.source.lines().count())
        .filter(|&line| {
            matches!(
                js_ts_sink_outcome(parsed, line, None),
                SinkMatchOutcome::Match(_)
            )
        })
        .collect()
}

fn old_searches_during<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = OLD_SEARCHES.with(|searches| searches.get());
    let result = run();
    (
        result,
        OLD_SEARCHES.with(|searches| searches.get()) - before,
    )
}

/// A test file: one `describe` call that holds forty `expect` lines, with `middle` between them.
fn test_file(head: &str, middle: &str) -> String {
    let expects = |from: usize| {
        (from..from + 20)
            .map(|n| format!("  expect(f({n})).toBe({n});\n"))
            .collect::<String>()
    };
    format!(
        "{head}describe(\"s\", () => {{\n{}{middle}{}}});\n",
        expects(0),
        expects(20)
    )
}

const REQUIRE_GET: &str = "const { get: g } = require(\"axios\");\n";
/// The line of `g(u)` in `test_file(REQUIRE_GET, "  g(u);\n")`.
const CALL_LINE: usize = 23;

#[test]
fn no_import_file_needs_no_full_search() {
    for &(language, extension) in languages(false) {
        let parsed = parse(&test_file("", ""), language, extension);
        let (lines, searches) = old_searches_during(|| sink_lines(&parsed));
        assert_eq!(lines, Vec::<usize>::new(), "{extension}");
        assert_eq!(searches, 0, "{extension}");
    }
}

#[test]
fn file_with_imports_needs_no_full_search() {
    for &(language, extension) in languages(false) {
        let parsed = parse(&test_file(REQUIRE_GET, "  g(u);\n"), language, extension);
        let (lines, searches) = old_searches_during(|| sink_lines(&parsed));
        // Line 2 is the `describe` call, which contains the call of `g`.
        assert!(lines.contains(&CALL_LINE), "{extension}: {lines:?}");
        assert_eq!(searches, 0, "{extension}");
    }
}

#[test]
fn unusable_list_uses_the_old_search() {
    let parsed = parse(
        &test_file(REQUIRE_GET, "  g(u);\n"),
        Language::JavaScript,
        "js",
    );
    let expected = sink_lines(&parsed);
    assert!(expected.contains(&CALL_LINE), "{expected:?}");

    LIST_UNUSABLE.with(|unusable| unusable.set(true));
    let (lines, searches) = old_searches_during(|| sink_lines(&parsed));
    let yes = compare(&parsed, "unusable list");
    LIST_UNUSABLE.with(|unusable| unusable.set(false));

    assert_eq!(lines, expected);
    assert!(yes > 0);
    assert!(searches > 0);
}
