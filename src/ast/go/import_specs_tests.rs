//! Rows U01, U02, U05, U07, SY01, SY03, SY04 of the go-calls m1b fixture
//! (`m1b-import-rows.md`, issue #1088): the spec list keeps every spec.

use super::import_specs::{GoImportLiteral, GoImportName, GoImportPathState, GoImportSpec};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeMap;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("app/x.go", source, Language::Go).unwrap()
}

fn summary(specs: &[GoImportSpec]) -> Vec<(GoImportName, Option<&str>, GoImportLiteral)> {
    specs
        .iter()
        .map(|spec| (spec.name.clone(), spec.path.as_deref(), spec.literal))
        .collect()
}

const DEFAULT_ROWS: &str = r#"package app

import (
	"example.com/m1/v2/api/v2"
	"example.com/m1/v2/misnamed"
	"example.com/m1/v2/x/client"
	"example.com/m1/v2/y/client"
)

func DN01() string { return v2.Ping() }
"#;

#[test]
fn u01_four_default_specs_kept_where_the_legacy_map_keeps_three() {
    let file = parse(DEFAULT_ROWS);
    let specs = file.go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![
            (
                GoImportName::Default,
                Some("example.com/m1/v2/api/v2"),
                GoImportLiteral::Plain
            ),
            (
                GoImportName::Default,
                Some("example.com/m1/v2/misnamed"),
                GoImportLiteral::Plain
            ),
            (
                GoImportName::Default,
                Some("example.com/m1/v2/x/client"),
                GoImportLiteral::Plain
            ),
            (
                GoImportName::Default,
                Some("example.com/m1/v2/y/client"),
                GoImportLiteral::Plain
            ),
        ]
    );
    // Byte spans point at the spec and at the literal, delimiters included.
    for spec in &specs {
        let literal = &DEFAULT_ROWS[spec.path_span.clone()];
        assert_eq!(literal, format!("\"{}\"", spec.path.as_deref().unwrap()));
        assert_eq!(&DEFAULT_ROWS[spec.span.clone()], literal);
    }
    // The legacy projection is unchanged: one entry per last segment.
    let mut legacy = BTreeMap::new();
    file.collect_go_imports(file.tree.root_node(), &mut legacy);
    assert_eq!(legacy.len(), 3);
    assert_eq!(legacy["client"], "example.com/m1/v2/y/client");
}

const DOT_ROWS: &str = r#"package app

import (
	. "example.com/m1/v2/dotpkg"
	_ "example.com/m1/v2/dup/client"
	"example.com/m1/v2/lib"
	"example.com/m1/v2/other/client"
)

func DB04() string { return client.NewClient() }
"#;

#[test]
fn u02_dot_blank_default_default_and_only_defaults_bind_a_qualifier() {
    let specs = parse(DOT_ROWS).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![
            (
                GoImportName::Dot,
                Some("example.com/m1/v2/dotpkg"),
                GoImportLiteral::Plain
            ),
            (
                GoImportName::Blank,
                Some("example.com/m1/v2/dup/client"),
                GoImportLiteral::Plain
            ),
            (
                GoImportName::Default,
                Some("example.com/m1/v2/lib"),
                GoImportLiteral::Plain
            ),
            (
                GoImportName::Default,
                Some("example.com/m1/v2/other/client"),
                GoImportLiteral::Plain
            ),
        ]
    );
    let binds: Vec<bool> = specs.iter().map(GoImportSpec::may_bind_qualifier).collect();
    assert_eq!(binds, vec![false, false, true, true]);
    let dot = &specs[0];
    assert_eq!(
        &DOT_ROWS[dot.span.clone()],
        ". \"example.com/m1/v2/dotpkg\""
    );
}

#[test]
fn sy01_single_aliased_spec_without_parentheses() {
    let source = "package app\n\nimport sy \"example.com/m1/v2/syn\"\n\nfunc SY01() string { return sy.F() }\n";
    let specs = parse(source).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![(
            GoImportName::Alias("sy".to_string()),
            Some("example.com/m1/v2/syn"),
            GoImportLiteral::Plain
        )]
    );
    assert_eq!(
        &source[specs[0].span.clone()],
        "sy \"example.com/m1/v2/syn\""
    );
}

#[test]
fn sy03_raw_literal_is_read() {
    let source =
        "package app\n\nimport `example.com/m1/v2/syn`\n\nfunc SY03() string { return syn.F() }\n";
    let specs = parse(source).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![(
            GoImportName::Default,
            Some("example.com/m1/v2/syn"),
            GoImportLiteral::Raw
        )]
    );
    assert!(specs[0].may_bind_qualifier());
}

#[test]
fn sy04_escaped_literal_is_kept_unreadable_and_binds_nothing() {
    let source =
        "package app\n\nimport \"example.com/m1/v2/s\\u0079n\"\n\nfunc SY04() string { return syn.F() }\n";
    let specs = parse(source).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![(GoImportName::Default, None, GoImportLiteral::Escaped)]
    );
    assert!(!specs[0].may_bind_qualifier());
    assert_eq!(specs[0].path_state, GoImportPathState::Escaped);
    // The callback reader's projection keeps the text as written.
    assert_eq!(specs[0].legacy_path_text, "example.com/m1/v2/s\\u0079n");
}

#[test]
fn u07_one_unreadable_spec_beside_two_readable_ones() {
    let source = "package app\n\nimport (\n\ta \"example.com/a\"\n\t\"example.com/\\x62\"\n\t`example.com/c`\n)\n";
    let specs = parse(source).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![
            (
                GoImportName::Alias("a".to_string()),
                Some("example.com/a"),
                GoImportLiteral::Plain
            ),
            (GoImportName::Default, None, GoImportLiteral::Escaped),
            (
                GoImportName::Default,
                Some("example.com/c"),
                GoImportLiteral::Raw
            ),
        ]
    );
    let binds: Vec<bool> = specs.iter().map(GoImportSpec::may_bind_qualifier).collect();
    assert_eq!(binds, vec![true, false, true]);
}

#[test]
fn u05_pseudo_c_spec_is_flagged() {
    let source = "package app\n\n// #include <stdio.h>\nimport \"C\"\nimport \"fmt\"\n";
    let specs = parse(source).go_import_specs();
    let flags: Vec<bool> = specs.iter().map(GoImportSpec::is_pseudo_c).collect();
    assert_eq!(flags, vec![true, false]);
}

#[test]
fn several_import_declarations_keep_source_order() {
    let source = "package app\n\nimport \"b/one\"\n\nimport (\n\tz \"a/two\"\n)\n";
    let specs = parse(source).go_import_specs();
    let names: Vec<&str> = specs.iter().filter_map(|s| s.path.as_deref()).collect();
    assert_eq!(names, vec!["b/one", "a/two"]);
    assert_eq!(specs[1].name_text.as_deref(), Some("z"));
    assert_eq!(specs[0].name_text, None);
}

#[test]
fn non_go_file_has_no_specs() {
    let file = ParsedFile::parse("x.py", "import os\n", Language::Python).unwrap();
    assert!(file.go_import_specs().is_empty());
}

/// Go discards carriage returns from a raw literal's value (spec, "String literals"): the
/// path is `fmt`, while the spans and the callback reader's text keep the bytes as written.
#[test]
fn raw_literal_carriage_returns_are_not_part_of_the_path() {
    let source = "package app\n\nimport `fm\rt`\nimport z `x/\r\rzero\r`\n";
    let specs = parse(source).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![
            (GoImportName::Default, Some("fmt"), GoImportLiteral::Raw),
            (
                GoImportName::Alias("z".to_string()),
                Some("x/zero"),
                GoImportLiteral::Raw
            ),
        ]
    );
    assert_eq!(specs[0].path_state, GoImportPathState::Read);
    assert_eq!(specs[0].legacy_path_text, "fm\rt");
    assert_eq!(&source[specs[0].path_span.clone()], "`fm\rt`");
    assert_eq!(specs[1].legacy_path_text, "x/\r\rzero\r");
}

/// A recognised spec is kept even when its path is unusable: `import q ""` and a raw
/// literal holding only a double quote (both parse with gofmt; Go rejects the paths).
#[test]
fn specs_with_unusable_paths_are_kept() {
    let source = "package app\n\nimport q \"\"\nimport `\"`\nimport \"x/ok\"\n";
    let specs = parse(source).go_import_specs();
    assert_eq!(
        summary(&specs),
        vec![
            (
                GoImportName::Alias("q".to_string()),
                None,
                GoImportLiteral::Plain
            ),
            (GoImportName::Default, None, GoImportLiteral::Raw),
            (GoImportName::Default, Some("x/ok"), GoImportLiteral::Plain),
        ]
    );
    assert_eq!(&source[specs[0].path_span.clone()], "\"\"");
    assert_eq!(&source[specs[1].span.clone()], "`\"`");
    // The callback reader's text is the delimiter-trimmed literal, empty for both.
    assert_eq!(specs[0].legacy_path_text, "");
    assert_eq!(specs[1].legacy_path_text, "");
    assert!(!specs[0].may_bind_qualifier());
    assert!(!specs[1].may_bind_qualifier());
    let states: Vec<GoImportPathState> = specs.iter().map(|spec| spec.path_state).collect();
    assert_eq!(
        states,
        vec![
            GoImportPathState::Invalid,
            GoImportPathState::Invalid,
            GoImportPathState::Read
        ]
    );
}

/// The callback reader's pairs are what it read before the shared list: the name text,
/// the delimiter-trimmed literal as written (escapes and carriage returns kept), and no
/// pair for a spec whose trimmed text is empty.
#[test]
fn legacy_pairs_keep_the_callback_readers_view() {
    let source = "package app\n\nimport (\n\t. \"x/dot\"\n\t_ \"x/blank\"\n\tq \"\"\n\t`\"`\n\ta `x/\rraw`\n\t\"x/s\\u0079n\"\n\t\"x/plain\"\n)\n";
    let file = parse(source);
    assert_eq!(file.go_import_specs().len(), 7);
    let pairs = file.go_import_legacy_pairs();
    let expected: Vec<(Option<String>, String)> = vec![
        (Some(".".to_string()), "x/dot".to_string()),
        (Some("_".to_string()), "x/blank".to_string()),
        (Some("a".to_string()), "x/\rraw".to_string()),
        (None, "x/s\\u0079n".to_string()),
        (None, "x/plain".to_string()),
    ];
    assert_eq!(pairs, expected);
}

/// An import literal left unterminated at the end of the file (go 1.26.2: "string literal
/// not terminated", "raw string literal not terminated") is `Invalid` whatever its form;
/// the callback reader's text is still the delimiter-trimmed source text.
#[test]
fn unterminated_literals_at_end_of_file_are_invalid() {
    let rows = [
        ("package app\n\nimport q \"unsafe", "unsafe"),
        ("package app\n\nimport q `unsafe", "unsafe"),
        ("package app\n\nimport q \"uns\\x61fe", "uns\\x61fe"),
    ];
    for (source, legacy) in rows {
        let specs = parse(source).go_import_specs();
        assert_eq!(specs.len(), 1, "{source:?}");
        assert_eq!(
            specs[0].path_state,
            GoImportPathState::Invalid,
            "{source:?}"
        );
        assert_eq!(specs[0].path, None, "{source:?}");
        assert!(!specs[0].may_bind_qualifier(), "{source:?}");
        assert_eq!(specs[0].legacy_path_text, legacy, "{source:?}");
    }
}

/// `import init ".."` is rejected by Go ("cannot import package as init - init must be a
/// func"): the spec is kept but binds no qualifier.
#[test]
fn an_init_alias_binds_no_qualifier() {
    let specs =
        parse("package app\n\nimport init \"unsafe\"\nimport q \"unsafe\"\n").go_import_specs();
    assert_eq!(specs[0].name, GoImportName::Alias("init".to_string()));
    let binds: Vec<bool> = specs.iter().map(GoImportSpec::may_bind_qualifier).collect();
    assert_eq!(binds, vec![false, true]);
}
