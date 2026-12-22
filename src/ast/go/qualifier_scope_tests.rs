//! `binding_at` on the go-calls m1b rows (`m1b-import-rows.md`, issue #1088): the
//! "binding" column of rows LX01-LX14 (U03), AL, DN, SY, FS03, U06, and the
//! extra cases (type-switch default, select receive, closure result, same-block
//! `:=` reuse, initializer self-reference, receiver sharing an import's spelling).

use super::qualifier_scope::{binding_at, GoBinding, GoBindingKind, GoTopKind, GoUnknownReason};
use crate::ast::ParsedFile;
use crate::languages::Language;
use GoBindingKind as K;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("app/x.go", source, Language::Go).unwrap()
}

/// Byte of the `nth` (0-based) whole-word occurrence of `word` on 1-based `line`.
fn byte_of(source: &str, line: usize, word: &str, nth: usize) -> usize {
    let start: usize = source
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let text = source[start..].split('\n').next().unwrap();
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let hits: Vec<usize> = text
        .match_indices(word)
        .map(|(at, _)| at)
        .filter(|&at| {
            !text[..at].chars().next_back().is_some_and(is_ident)
                && !text[at + word.len()..].chars().next().is_some_and(is_ident)
        })
        .collect();
    let at = *hits
        .get(nth)
        .unwrap_or_else(|| panic!("no occurrence {nth} of {word:?} on line {line}: {text:?}"));
    start + at
}

fn kind_at(file: &ParsedFile, line: usize, word: &str, nth: usize) -> GoBindingKind {
    let byte = byte_of(&file.source, line, word, nth);
    binding_at(file, word, byte).kind
}

fn decl_text(file: &ParsedFile, binding: &GoBinding) -> (usize, String) {
    let span = binding.decl.clone().expect("a declaration span");
    let line = file.source[..span.start].matches('\n').count() + 1;
    (line, file.source[span].to_string())
}

/// `app/lex_rows.go` of the m1b fixture, byte for byte.
const LEX_ROWS: &str = r#"package app

import "example.com/m1/v2/shadow"

type localF struct{}

func (localF) F() string { return "app-local" }

func LX01() string {
	a := shadow.F()
	{
		shadow := shadow.New()
		a += shadow.F()
	}
	return a + shadow.F()
}

func LX02(shadow *shadow.T) string { return shadow.F() }

func LX03() (shadow *shadow.T, s string) {
	s = shadow.F()
	return
}

func LX04() string {
	f := func(shadow *shadow.T) string { return shadow.F() }
	return f(nil) + shadow.F()
}

func LX05(xs []*shadow.T) string {
	s := ""
	for _, shadow := range xs {
		s += shadow.F()
	}
	return s + shadow.F()
}

func LX06[shadow interface{ F() string }](v shadow) string { return shadow.F(v) }

func LX07(v any) string {
	switch shadow := v.(type) {
	case *shadow.T:
		return shadow.F()
	}
	return shadow.F()
}

func LX08(ch chan *shadow.T) string {
	select {
	case shadow := <-ch:
		return shadow.F()
	}
}

func LX09() string {
	var shadow = shadow.New()
	return shadow.F()
}

func LX10() string {
	if shadow := shadow.New(); shadow == nil {
		return "nil"
	} else {
		return shadow.F()
	}
}

func LX13() string {
	s := ""
	for shadow := shadow.New(); shadow != nil; shadow = nil {
		s += shadow.F()
	}
	return s + shadow.F()
}

func LX14() string {
	switch shadow := shadow.New(); {
	case shadow != nil:
		return shadow.F()
	}
	return shadow.F()
}

type recvT struct{}

func (recvT) F() string { return "recv" }

func (shadow recvT) LX11() string { return shadow.F() }

func LX12(v localF) string {
	type shadow = localF
	return shadow.F(v)
}
"#;

/// (row, line, occurrence of `shadow` on the line, expected binding)
fn lex_rows() -> Vec<(&'static str, usize, usize, GoBindingKind)> {
    let import = K::ImportDefault(vec![0]);
    vec![
        ("LX01 before the block", 10, 0, import.clone()),
        (
            "LX01 right side of shadow := shadow.New()",
            12,
            1,
            import.clone(),
        ),
        ("LX01 inside the block", 13, 0, K::ShortVar),
        ("LX01 after the block", 15, 0, import.clone()),
        ("LX02 parameter type", 18, 1, import.clone()),
        ("LX02 body", 18, 2, K::Parameter),
        ("LX03 result type", 20, 1, import.clone()),
        ("LX03 body", 21, 0, K::NamedResult),
        ("LX04 closure parameter type", 26, 1, import.clone()),
        ("LX04 closure body", 26, 2, K::ClosureParameter),
        ("LX04 outside the closure", 27, 0, import.clone()),
        ("LX05 parameter type", 30, 0, import.clone()),
        ("LX05 range body", 33, 0, K::Range),
        ("LX05 after the loop", 35, 0, import.clone()),
        ("LX06 parameter type", 38, 1, K::TypeParameter),
        ("LX06 body", 38, 2, K::TypeParameter),
        ("LX07 case type", 42, 0, import.clone()),
        ("LX07 clause body", 43, 0, K::TypeSwitch),
        ("LX07 after the switch", 45, 0, import.clone()),
        ("LX08 parameter type", 48, 0, import.clone()),
        ("LX08 select receive body", 51, 0, K::SelectReceive),
        ("LX09 right side of var", 56, 1, import.clone()),
        ("LX09 after the var", 57, 0, K::Var),
        ("LX10 right side of the init", 61, 1, import.clone()),
        ("LX10 condition", 61, 2, K::InitStatement),
        ("LX10 else branch", 64, 0, K::InitStatement),
        ("LX13 right side of the for init", 70, 1, import.clone()),
        ("LX13 condition", 70, 2, K::InitStatement),
        ("LX13 update", 70, 3, K::InitStatement),
        ("LX13 loop body", 71, 0, K::InitStatement),
        ("LX13 after the loop", 73, 0, import.clone()),
        ("LX14 right side of the switch init", 77, 1, import.clone()),
        ("LX14 case expression", 78, 0, K::InitStatement),
        ("LX14 case body", 79, 0, K::InitStatement),
        ("LX14 after the switch", 81, 0, import.clone()),
        ("LX11 method receiver", 88, 1, K::Receiver),
        ("LX12 local type", 92, 0, K::LocalType),
    ]
}

#[test]
fn u03_lx_rows_binding_column() {
    let file = parse(LEX_ROWS);
    let mut wrong = Vec::new();
    for (row, line, nth, expected) in lex_rows() {
        let got = kind_at(&file, line, "shadow", nth);
        if got != expected {
            wrong.push(format!(
                "{row} (line {line}): expected {expected:?}, got {got:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn lx_rows_declaration_spans_name_the_declaring_identifier() {
    let file = parse(LEX_ROWS);
    let at = |line, nth| binding_at(&file, "shadow", byte_of(LEX_ROWS, line, "shadow", nth));
    assert_eq!(decl_text(&file, &at(13, 0)), (12, "shadow".to_string()));
    assert_eq!(decl_text(&file, &at(43, 0)), (41, "shadow".to_string()));
    assert_eq!(decl_text(&file, &at(64, 0)), (61, "shadow".to_string()));
    assert_eq!(decl_text(&file, &at(92, 0)), (91, "shadow".to_string()));
    // The default spec answer carries no span; is_local tells the two apart.
    assert_eq!(at(10, 0).decl, None);
    assert!(!at(10, 0).is_local());
    assert!(at(13, 0).is_local());
}

/// `app/alias_rows.go` of the m1b fixture.
const ALIAS_ROWS: &str = r#"package app

import (
	v2 "example.com/m1/v2"
	"example.com/m1/v2/aliasdecoy"
	nm "example.com/m1/v2/misnamed"
)

func AL01() string { return nm.F() }

func AL02() string { return v2.GetModule("x") }

func AL04(c m1.Ctx) string { return c.Logger() }

func AL05() string { return m1.GetModule("y") }

func AL08(c v2.Ctx) string { return c.Logger() }
"#;

#[test]
fn al_rows_alias_and_default_bindings() {
    let file = parse(ALIAS_ROWS);
    assert_eq!(kind_at(&file, 9, "nm", 0), K::ImportAlias(2), "AL01");
    assert_eq!(kind_at(&file, 11, "v2", 0), K::ImportAlias(0), "AL02");
    // `m1` is no alias: only the default spec can bind it (its clause decides, PR 1b).
    assert_eq!(
        kind_at(&file, 13, "m1", 0),
        K::ImportDefault(vec![1]),
        "AL04"
    );
    assert_eq!(
        kind_at(&file, 15, "m1", 0),
        K::ImportDefault(vec![1]),
        "AL05"
    );
    assert_eq!(kind_at(&file, 17, "v2", 0), K::ImportAlias(0), "AL08");
    let al02 = binding_at(&file, "v2", byte_of(ALIAS_ROWS, 11, "v2", 0));
    assert_eq!(
        decl_text(&file, &al02),
        (4, "v2 \"example.com/m1/v2\"".to_string())
    );
}

#[test]
fn al03_alias_equal_to_the_tail() {
    let source = "package app\n\nimport misnamed \"example.com/m1/v2/misnamed\"\n\nfunc AL03() string { return misnamed.F() }\n";
    let file = parse(source);
    assert_eq!(kind_at(&file, 5, "misnamed", 0), K::ImportAlias(0));
}

/// `app/this_rows.go` of the m1b fixture.
const THIS_ROWS: &str = r#"package app

import (
	self "example.com/m1/v2/dup/client"
	this "example.com/m1/v2/lib"
)

type holder struct{}

func (h *holder) New() *holder      { return h }
func (h *holder) NewClient() string { return "decoy" }

func (h *holder) AL06() *this.T { return this.New() }

func (h *holder) AL07() string { return self.NewClient() }
"#;

#[test]
fn al06_al07_this_and_self_aliases_inside_methods() {
    let file = parse(THIS_ROWS);
    assert_eq!(
        kind_at(&file, 13, "this", 0),
        K::ImportAlias(1),
        "AL06 result type"
    );
    assert_eq!(
        kind_at(&file, 13, "this", 1),
        K::ImportAlias(1),
        "AL06 call"
    );
    assert_eq!(kind_at(&file, 15, "self", 0), K::ImportAlias(0), "AL07");
}

#[test]
fn receiver_sharing_an_alias_spelling_binds_the_receiver() {
    let source = r#"package app

import this "example.com/m1/v2/lib"

type holder struct{}

func (this *holder) New() *holder { return this }

func (this *holder) Get() *holder { return this.New() }

func Free() *this.T { return this.New() }
"#;
    let file = parse(source);
    assert_eq!(kind_at(&file, 9, "this", 1), K::Receiver);
    assert_eq!(kind_at(&file, 11, "this", 0), K::ImportAlias(0));
    assert_eq!(kind_at(&file, 11, "this", 1), K::ImportAlias(0));
}

#[test]
fn dn_rows_default_names_are_candidates_of_every_default_spec() {
    let source = r#"package app

import (
	"example.com/m1/v2/api/v2"
	"example.com/m1/v2/misnamed"
	"example.com/m1/v2/x/client"
	"example.com/m1/v2/y/client"
)

func DN01() string { return v2.Ping() }

func DN02() string { return realname.F() }

func DN03() string { return alpha.Get() + beta.Get() }

func DN04(a alpha.A) string { return a.Name() }
"#;
    let file = parse(source);
    let all = K::ImportDefault(vec![0, 1, 2, 3]);
    assert_eq!(kind_at(&file, 10, "v2", 0), all, "DN01");
    assert_eq!(kind_at(&file, 12, "realname", 0), all, "DN02");
    assert_eq!(kind_at(&file, 14, "alpha", 0), all, "DN03 alpha");
    assert_eq!(kind_at(&file, 14, "beta", 0), all, "DN03 beta");
    assert_eq!(kind_at(&file, 16, "alpha", 0), all, "DN04");
}

#[test]
fn db_rows_dot_and_blank_specs_bind_no_qualifier() {
    let source = r#"package app

import (
	. "example.com/m1/v2/dotpkg"
	_ "example.com/m1/v2/dup/client"
	"example.com/m1/v2/lib"
	"example.com/m1/v2/other/client"
)

func DB02() *lib.T { return lib.New() }

func DB04() string { return client.NewClient() }
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 10, "lib", 1),
        K::ImportDefault(vec![2, 3]),
        "DB02"
    );
    assert_eq!(
        kind_at(&file, 12, "client", 0),
        K::ImportDefault(vec![2, 3]),
        "DB04"
    );
}

#[test]
fn sy_rows_literal_forms() {
    let raw = parse(
        "package app\n\nimport `example.com/m1/v2/syn`\n\nfunc SY03() string { return syn.F() }\n",
    );
    assert_eq!(
        kind_at(&raw, 5, "syn", 0),
        K::ImportDefault(vec![0]),
        "SY03"
    );
    let escaped =
        parse("package app\n\nimport \"example.com/m1/v2/s\\u0079n\"\n\nfunc SY04() string { return syn.F() }\n");
    // The escaped default spec may be the one whose clause is `syn`: not known.
    assert_eq!(
        kind_at(&escaped, 5, "syn", 0),
        K::Unknown(GoUnknownReason::UnreadableImport),
        "SY04"
    );
    let single = parse("package app\n\nimport sy \"example.com/m1/v2/syn\"\n\nfunc SY01() string { return sy.F() }\n");
    assert_eq!(kind_at(&single, 5, "sy", 0), K::ImportAlias(0), "SY01");
}

#[test]
fn fs_rows_file_local_bindings() {
    let scope_a = parse("package app\n\nimport \"example.com/m1/v2/dup/client\"\n\nfunc FS01() string { return client.NewClient() }\n");
    assert_eq!(
        kind_at(&scope_a, 5, "client", 0),
        K::ImportDefault(vec![0]),
        "FS01"
    );
    let scope_c = parse(
        "package app\n\ntype localClient struct{}\n\nfunc (*localClient) NewClient() string { return \"local\" }\n\nfunc FS03() string {\n\tclient := &localClient{}\n\treturn client.NewClient()\n}\n",
    );
    assert_eq!(kind_at(&scope_c, 9, "client", 0), K::ShortVar, "FS03");
    let none = parse("package app\n\nfunc F() string { return client.NewClient() }\n");
    assert_eq!(
        kind_at(&none, 3, "client", 0),
        K::Unresolved,
        "no spec at all"
    );
}

#[test]
fn type_switch_default_clause_and_select_receive_forms() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

func A(v any) string {
	switch shadow := v.(type) {
	case int:
		return "int"
	default:
		_ = shadow
	}
	return shadow.F()
}

func B(ch chan *shadow.T, done chan bool) string {
	select {
	case shadow, ok := <-ch:
		_ = ok
		return shadow.F()
	case <-done:
		return shadow.F()
	default:
		return shadow.F()
	}
}

func C(ch chan *shadow.T) string {
	var x *shadow.T
	select {
	case x = <-ch:
		return x.F() + shadow.F()
	}
}
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 10, "shadow", 0),
        K::TypeSwitch,
        "type-switch default clause"
    );
    assert_eq!(kind_at(&file, 12, "shadow", 0), K::ImportDefault(vec![0]));
    assert_eq!(
        kind_at(&file, 19, "shadow", 0),
        K::SelectReceive,
        "two-name receive"
    );
    assert_eq!(
        kind_at(&file, 21, "shadow", 0),
        K::ImportDefault(vec![0]),
        "other clause"
    );
    assert_eq!(
        kind_at(&file, 23, "shadow", 0),
        K::ImportDefault(vec![0]),
        "default clause"
    );
    // `case x = <-ch:` assigns, declares nothing.
    assert_eq!(kind_at(&file, 31, "shadow", 0), K::ImportDefault(vec![0]));
    assert_eq!(kind_at(&file, 31, "x", 0), K::Var);
}

#[test]
fn closure_parameters_and_results() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

func A() string {
	g := func() (shadow *shadow.T) {
		shadow = shadow.New()
		return
	}
	h := func(a int, shadow ...*shadow.T) string { return shadow[0].F() }
	return g().F() + h(0) + shadow.F()
}
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 6, "shadow", 1),
        K::ImportDefault(vec![0]),
        "result type"
    );
    assert_eq!(kind_at(&file, 7, "shadow", 0), K::ClosureResult);
    assert_eq!(kind_at(&file, 7, "shadow", 1), K::ClosureResult);
    assert_eq!(
        kind_at(&file, 10, "shadow", 2),
        K::ClosureParameter,
        "variadic"
    );
    assert_eq!(kind_at(&file, 11, "shadow", 0), K::ImportDefault(vec![0]));
}

#[test]
fn same_block_short_var_reuse_keeps_the_first_declaration() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

func A(shadow *shadow.T) string {
	n, shadow := 1, shadow
	_ = n
	return shadow.F()
}

func B() string {
	shadow := shadow.New()
	m, shadow := 2, shadow
	_ = m
	return shadow.F()
}

func C(shadow *shadow.T) string {
	{
		k, shadow := 3, shadow
		_ = k
		return shadow.F()
	}
}
"#;
    let file = parse(source);
    let a = binding_at(&file, "shadow", byte_of(source, 8, "shadow", 0));
    assert_eq!(
        a.kind,
        K::Parameter,
        "reuse of a parameter in the body block"
    );
    assert_eq!(decl_text(&file, &a).0, 5);
    let b = binding_at(&file, "shadow", byte_of(source, 15, "shadow", 0));
    assert_eq!(b.kind, K::ShortVar);
    assert_eq!(
        decl_text(&file, &b).0,
        12,
        "the first := declares, the second reuses"
    );
    // The right side of the reusing := still sees the first declaration.
    assert_eq!(kind_at(&file, 13, "shadow", 1), K::ShortVar);
    let c = binding_at(&file, "shadow", byte_of(source, 22, "shadow", 0));
    assert_eq!(c.kind, K::ShortVar, "a nested block declares anew");
    assert_eq!(decl_text(&file, &c).0, 20);
    assert_eq!(
        kind_at(&file, 20, "shadow", 1),
        K::Parameter,
        "its right side reads the parameter"
    );
}

#[test]
fn initializer_self_reference() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

func A() string {
	shadow, err := shadow.New(), error(nil)
	_ = err
	const lib = len(shadow.F())
	var c = lib
	_ = c
	type shadowT struct{ next *shadowT }
	type shadow2 = shadow.T
	return shadow.F()
}

func B() string {
	type shadow struct{ next *shadow }
	return ""
}

func C() int {
	const k, j = 1, k
	return j
}
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 6, "shadow", 1),
        K::ImportDefault(vec![0]),
        ":= right side"
    );
    assert_eq!(kind_at(&file, 8, "shadow", 0), K::ShortVar);
    assert_eq!(kind_at(&file, 9, "lib", 0), K::Const);
    assert_eq!(
        kind_at(&file, 11, "shadowT", 1),
        K::LocalType,
        "a type sees itself"
    );
    assert_eq!(kind_at(&file, 12, "shadow", 0), K::ShortVar);
    assert_eq!(
        kind_at(&file, 17, "shadow", 1),
        K::LocalType,
        "type scope starts at its name"
    );
    // `const k, j = 1, k`: the right side is before the end of the spec.
    assert_eq!(kind_at(&file, 22, "k", 1), K::ImportDefault(vec![0]));
    assert_eq!(kind_at(&file, 23, "j", 0), K::Const);
}

#[test]
fn u06_receiver_type_parameter_and_generic_types() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

type G[T any] struct{ v T }

func (r *G[shadow]) M(x shadow) shadow { return x }

type H[shadow any] struct{ f shadow }

type J struct{ f shadow.T }
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 7, "shadow", 1),
        K::TypeParameter,
        "parameter type"
    );
    assert_eq!(
        kind_at(&file, 7, "shadow", 2),
        K::TypeParameter,
        "result type"
    );
    assert_eq!(
        kind_at(&file, 9, "shadow", 1),
        K::TypeParameter,
        "generic type field"
    );
    assert_eq!(kind_at(&file, 11, "shadow", 0), K::ImportDefault(vec![0]));
}

#[test]
fn package_level_declarations_of_this_file() {
    let source = r#"package app

import "example.com/m1/v2/lib"

var shadow = lib.New()

const k = 1

type T struct{}

func helper() {}

func A() string { return shadow.F() + helper2(k) }

func helper2(int) string { helper(); return T{}.S() }

func (T) S() string { return "" }

func init() {}
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 13, "shadow", 0),
        K::PackageLevel(GoTopKind::Var)
    );
    assert_eq!(
        kind_at(&file, 13, "helper2", 0),
        K::PackageLevel(GoTopKind::Func)
    );
    assert_eq!(
        kind_at(&file, 13, "k", 0),
        K::PackageLevel(GoTopKind::Const)
    );
    assert_eq!(kind_at(&file, 15, "T", 0), K::PackageLevel(GoTopKind::Type));
    // A method name and `init` declare nothing in the package block.
    assert_eq!(kind_at(&file, 15, "S", 0), K::ImportDefault(vec![0]));
    assert_eq!(kind_at(&file, 5, "lib", 0), K::ImportDefault(vec![0]));
}

#[test]
fn labels_fields_and_blank_bind_nothing() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

type S struct{ shadow int }

func A() string {
shadow:
	for {
		break shadow
	}
	_ = S{shadow: 1}
	return shadow.F()
}
"#;
    let file = parse(source);
    assert_eq!(kind_at(&file, 13, "shadow", 0), K::ImportDefault(vec![0]));
    assert_eq!(
        binding_at(&file, "_", byte_of(source, 12, "_", 0)).kind,
        K::Unresolved
    );
}

#[test]
fn parse_errors_and_conflicts_are_unknown() {
    let broken = parse("package app\n\nimport \"example.com/m1/v2/shadow\"\n\nfunc A() string {\n\tx := (1 +\n\treturn shadow.F()\n}\n");
    let byte = byte_of(&broken.source, 7, "shadow", 0);
    assert_eq!(
        binding_at(&broken, "shadow", byte).kind,
        K::Unknown(GoUnknownReason::ParseError)
    );
    let twice =
        parse("package app\n\nimport (\n\ta \"x/one\"\n\ta \"x/two\"\n)\n\nfunc A() { a.F() }\n");
    assert_eq!(
        kind_at(&twice, 8, "a", 0),
        K::Unknown(GoUnknownReason::Conflict)
    );
    let beside = parse("package app\n\nimport a \"x/one\"\n\nvar a = 1\n\nfunc A() { a.F() }\n");
    assert_eq!(
        kind_at(&beside, 7, "a", 0),
        K::Unknown(GoUnknownReason::Conflict)
    );
}

#[test]
fn non_go_file_is_unresolved() {
    let file = ParsedFile::parse("x.py", "import os\nos.f()\n", Language::Python).unwrap();
    assert_eq!(binding_at(&file, "os", 10).kind, K::Unresolved);
}

#[test]
fn damaged_import_declaration_leaves_default_names_unknown() {
    let source = "package app\n\nimport (\n\tz \"x/zero\"\n\t\"x/one\" +\n)\n\nfunc A(q int) { b.F(); q.F(); z.F() }\n";
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 8, "b", 0),
        K::Unknown(GoUnknownReason::ImportParseError)
    );
    // Error recovery can hide a missed separator anywhere, so a local binding in a file with
    // a parse error is refused too, and an alias read beside the damage proves nothing.
    assert_eq!(
        kind_at(&file, 8, "q", 1),
        K::Unknown(GoUnknownReason::ImportParseError)
    );
    assert_eq!(
        kind_at(&file, 8, "z", 0),
        K::Unknown(GoUnknownReason::ImportParseError)
    );
}

#[test]
fn grouped_specs_labels_else_if_chains_and_later_declarations() {
    let source = r#"package app

import "example.com/m1/v2/shadow"

func A() string {
	var (
		a     = 1
		shadow = shadow.New()
	)
	const (
		b = iota
		c
	)
	_, _ = a, b + c
	return shadow.F()
}

func B() string {
L:
	shadow := shadow.New()
	goto L
	return shadow.F()
}

func C() string {
	if x := 1; x > 1 {
		return ""
	} else if shadow := shadow.New(); x > 0 {
		return shadow.F()
	} else {
		return shadow.F() + fmt(x)
	}
}

func D() string {
	s := shadow.F()
	shadow := 1
	_ = shadow
	return s
}
"#;
    let file = parse(source);
    assert_eq!(
        kind_at(&file, 8, "shadow", 1),
        K::ImportDefault(vec![0]),
        "grouped var right side"
    );
    assert_eq!(kind_at(&file, 15, "shadow", 0), K::Var, "grouped var");
    assert_eq!(
        kind_at(&file, 14, "c", 0),
        K::Const,
        "implicit const repetition"
    );
    assert_eq!(
        kind_at(&file, 20, "shadow", 1),
        K::ImportDefault(vec![0]),
        "labeled := right side"
    );
    assert_eq!(kind_at(&file, 22, "shadow", 0), K::ShortVar, "labeled :=");
    assert_eq!(
        kind_at(&file, 29, "shadow", 0),
        K::InitStatement,
        "else-if init"
    );
    assert_eq!(
        kind_at(&file, 31, "shadow", 0),
        K::InitStatement,
        "final else"
    );
    assert_eq!(
        kind_at(&file, 31, "x", 0),
        K::InitStatement,
        "outer init in the chain"
    );
    assert_eq!(
        kind_at(&file, 36, "shadow", 0),
        K::ImportDefault(vec![0]),
        "before a later :="
    );
}
