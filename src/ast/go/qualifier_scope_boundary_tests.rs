//! `binding_at` and the boundary certificate (review rounds of PR #1094, issue #1088).
//!
//! Go inserts a semicolon at a line break (a newline, a general comment holding one, or
//! the end of a line comment) after an identifier, a literal, `)`, `]`, `}`, `break`,
//! `continue`, `fallthrough`, `return`, `++` or `--` (spec, "Semicolons"). Tree-sitter
//! skips comments, and in a grouped `const`/`var` declaration a comment holding a newline
//! lets it read on: `b /*` + newline + `*/ q = T(0)` is one spec with `q` as its type, and
//! `b func() /*` + newline + `*/ q = T(0)` one spec with `q` as the function's result type,
//! where Go declares `q`. A file is boundary-agreed when Tree-sitter ends a list element
//! (a statement, spec, declaration, field or interface element) at every such break;
//! `binding_at` answers `Unknown` for every query of a file that is not. Every source was
//! compiled with go 1.26.2; the offsets and the `Go` column are go/types' answer
//! (`Info.Uses`) for the identifier `q` at that byte.

use super::qualifier_scope::{binding_at, GoBindingKind, GoTopKind, GoUnknownReason};
use crate::ast::ParsedFile;
use crate::languages::Language;
use GoBindingKind as K;

const IMPORT: &str = "package p\n\nimport q \"unsafe\"\n\ntype T int\n\nfunc (T) Sizeof(int) any { return nil }\n\nvar _ = q.Sizeof(0)\n\n";
const PLAIN: &str = "package p\n\ntype T int\n\nfunc (T) Sizeof(int) any { return nil }\n\n";

/// What go/types says the use denotes.
#[derive(Debug)]
enum Go {
    Import,
    Local,
    Package,
}

const SPLIT: K = K::Unknown(GoUnknownReason::LineBreak);
const ALIAS: K = K::ImportAlias(0);

/// (label, file header, the rest of the file, rows of (byte, Go's answer, prism's answer)).
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(usize, Go, K)],
);

const ROWS: &[Row] = &[
    // The reviewer's rows: Go ends a spec at the comment and declares `q` in the next one.
    (
        "block const, newline comment after a bare name",
        IMPORT,
        "func F() {\n\t_ = q.Sizeof(0)\n\tconst (\n\t\ta T = 1\n\t\tb /*\n\t\t*/ q = T(0)\n\t\tc = q\n\t)\n\t_ = q.Sizeof(0)\n\t_ = c\n}\n",
        &[
            (91, Go::Import, SPLIT),
            (120, Go::Import, SPLIT),
            (178, Go::Local, SPLIT),
            (188, Go::Local, SPLIT),
        ],
    ),
    (
        "block var, newline comment after a function type",
        IMPORT,
        "func F() {\n\t_ = q.Sizeof(0)\n\tvar (\n\t\tb func() /*\n\t\t*/ q = T(0)\n\t)\n\t_ = b\n\t_ = q.Sizeof(0)\n}\n",
        &[
            (91, Go::Import, SPLIT),
            (120, Go::Import, SPLIT),
            (182, Go::Local, SPLIT),
        ],
    ),
    (
        "block var, newline comment after a wrapped function type",
        IMPORT,
        "func F() {\n\tvar (\n\t\tb [1]func() /*\n\t\t*/ q = T(0)\n\t)\n\t_ = b\n\t_ = q.Sizeof(0)\n}\n",
        &[(91, Go::Import, SPLIT), (168, Go::Local, SPLIT)],
    ),
    (
        "package const, newline comment after a bare name",
        PLAIN,
        "const (\n\ta T = 1\n\tb /*\n\t*/ q = T(0)\n\tc = q\n)\n\nfunc F() { _ = q.Sizeof(0); _ = c }\n",
        &[(105, Go::Package, SPLIT), (125, Go::Package, SPLIT)],
    ),
    (
        "package var, newline comment after a function type",
        PLAIN,
        "var (\n\tb func() /*\n\t*/ q = T(0)\n)\n\nfunc F() { _ = b; _ = q.Sizeof(0) }\n",
        &[(121, Go::Package, SPLIT)],
    ),
    (
        "package var, newline comment after a wrapped function type",
        PLAIN,
        "var (\n\tb [1]func() /*\n\t*/ q = T(0)\n)\n\nfunc F() { _ = b; _ = q.Sizeof(0) }\n",
        &[(124, Go::Package, SPLIT)],
    ),
    // Controls: a plain newline, a line comment or an explicit semicolon separates the specs
    // in both parsers.
    (
        "control: block const, plain newline",
        IMPORT,
        "func F() {\n\t_ = q.Sizeof(0)\n\tconst (\n\t\ta T = 1\n\t\tb\n\t\tq = T(0)\n\t)\n\t_ = q.Sizeof(0)\n}\n",
        &[
            (91, Go::Import, ALIAS),
            (120, Go::Import, ALIAS),
            (174, Go::Local, K::Const),
        ],
    ),
    (
        "control: block const, line comment",
        IMPORT,
        "func F() {\n\t_ = q.Sizeof(0)\n\tconst (\n\t\ta T = 1\n\t\tb // c\n\t\tq = T(0)\n\t)\n\t_ = q.Sizeof(0)\n}\n",
        &[
            (91, Go::Import, ALIAS),
            (120, Go::Import, ALIAS),
            (179, Go::Local, K::Const),
        ],
    ),
    (
        "control: block var, explicit semicolon",
        IMPORT,
        "func F() {\n\t_ = q.Sizeof(0)\n\tvar (\n\t\tb func() /* c */; q = T(0)\n\t)\n\t_ = b\n\t_ = q.Sizeof(0)\n}\n",
        &[
            (91, Go::Import, ALIAS),
            (120, Go::Import, ALIAS),
            (183, Go::Local, K::Var),
        ],
    ),
    (
        "control: package const, plain newline",
        PLAIN,
        "const (\n\ta T = 1\n\tb\n\tq = T(0)\n)\n\nfunc F() { _ = q.Sizeof(0) }\n",
        &[(112, Go::Package, K::PackageLevel(GoTopKind::Const))],
    ),
    (
        "control: package var, line comment",
        PLAIN,
        "var (\n\tb func() // c\n\tq = T(0)\n)\n\nfunc F() { _ = b; _ = q.Sizeof(0) }\n",
        &[(120, Go::Package, K::PackageLevel(GoTopKind::Var))],
    ),
];

/// A gofmt-formatted file with line and block comments, multi-line calls, composite
/// literals, a raw string spanning lines, grouped declarations, a struct, an interface, a
/// label and a selector broken after its dot: Tree-sitter ends a list element at every
/// inserted semicolon, so the file is agreed and answers as before.
const GOFMT: &str = r#"package p

import (
	"fmt" // a line comment after a spec
	q "unsafe"
)

// T is documented.
type T int

/*
A block comment between declarations,
spanning lines.
*/
func (T) Sizeof(int) any { return nil }

type S struct {
	a int    // a field comment
	b string `json:"b"`
}

type I interface {
	M() int
	fmt.Stringer
}

var (
	x = q.Sizeof(0) // the import
	y = fmt.Sprintf(
		"%d",
		1,
	)
)

func F(s S) any {
	_ = q.Sizeof(0) /* the import, before a block comment
	that holds a newline */
	v := []int{
		1,
		2,
	}
	raw := `a
b // not a comment`
	_ = fmt.Sprint(
		v,
		raw, // trailing
	)
	if q := T(0); q > 0 {
		_ = q.Sizeof(0)
	}
	switch {
	case len(v) > 1:
		_ = q.Sizeof(0)
	default:
	}
loop:
	for i := range v {
		if i > 0 {
			break loop
		}
	}
	q := T(1) /* a comment ending the line */
	_ = q.
		Sizeof(0)
	return s.a
}
"#;

const GOFMT_ALIAS: K = K::ImportAlias(1);

/// The uses of `q` in `GOFMT` (LF offsets, then CRLF offsets).
const GOFMT_USES: &[(usize, usize, Go, K)] = &[
    (331, 358, Go::Import, GOFMT_ALIAS),
    (417, 452, Go::Import, GOFMT_ALIAS),
    (608, 655, Go::Local, K::InitStatement),
    (622, 670, Go::Local, K::InitStatement),
    (671, 723, Go::Import, GOFMT_ALIAS),
    (804, 866, Go::Local, K::ShortVar),
];

fn check(label: &str, source: &str, byte: usize, go: &Go, want: &K, failures: &mut Vec<String>) {
    let after = source[byte + 1..].chars().next();
    assert!(
        source[byte..].starts_with('q') && !after.is_some_and(|c| c.is_alphanumeric() || c == '_'),
        "{label}: byte {byte} is not a use of q"
    );
    let file = ParsedFile::parse("app/x.go", source, Language::Go).unwrap();
    let got = binding_at(&file, "q", byte).kind;
    if got != *want {
        failures.push(format!(
            "{label} @{byte} (Go: {go:?}): {got:?}, expected {want:?}"
        ));
    }
}

#[test]
fn a_file_tree_sitter_splits_unlike_go_is_unknown_everywhere() {
    let mut failures = Vec::new();
    for (label, header, rest, uses) in ROWS {
        let source = format!("{header}{rest}");
        for (byte, go, want) in *uses {
            check(label, &source, *byte, go, want, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_gofmt_formatted_file_answers_as_before() {
    let crlf = GOFMT.replace('\n', "\r\n");
    let mut failures = Vec::new();
    for (lf, cr, go, want) in GOFMT_USES {
        check("gofmt", GOFMT, *lf, go, want, &mut failures);
        check("gofmt, CRLF", &crlf, *cr, go, want, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
