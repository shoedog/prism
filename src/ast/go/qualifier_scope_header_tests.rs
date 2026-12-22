//! `binding_at` and Go's inserted semicolons in statement headers (review of PR #1094,
//! issue #1088).
//!
//! Go inserts a semicolon at a line break (a newline, a general comment holding one, or
//! the end of a line comment) that follows an identifier, a literal, `)`, `]`, `}`,
//! `break`, `continue`, `fallthrough`, `return`, `++` or `--` (spec, "Semicolons"). In a
//! switch, type-switch, `if` or `for` header Tree-sitter can read past such a break: in
//! `switch q := T(0)` + newline + `(q.Sizeof(0)).(type)` it takes the parenthesized guard
//! as a call on `T(0)` and `q` as the type-switch alias, while Go ends the init statement
//! at the break. Tree-sitter then ends no list element at the break, so the file is not
//! boundary-agreed and every query in it is `Unknown(LineBreak)`. The expression-switch,
//! `if` and `for` rows parse with an error in Tree-sitter, so they exercise the parse-error
//! refusal, not the certificate. Every row was compiled with go 1.26.2; the offsets and
//! the `Go` column are go/types' answer (`Info.Uses`) for the identifier `q` at that byte
//! of the same source.

use super::qualifier_scope::{binding_at, GoBindingKind, GoUnknownReason};
use crate::ast::ParsedFile;
use crate::languages::Language;
use GoBindingKind as K;

const HEADER: &str = "package p\n\nimport q \"unsafe\"\n\ntype T int\n\nfunc (T) Sizeof(int) any { return nil }\n\nfunc G(a any, b int) any { return a }\n\nvar _ = q.Sizeof(0)\n\n";

/// What go/types says the use denotes.
#[derive(Debug)]
enum Go {
    Import,
    Local,
}

type Row = (&'static str, &'static str, &'static [(usize, Go, K)]);

const IMPORT: K = K::ImportAlias(0);
const SPLIT: K = K::Unknown(GoUnknownReason::LineBreak);
const PARSE: K = K::Unknown(GoUnknownReason::ParseError);

const ROWS: &[Row] = &[
    // The reviewer's row: the comment's newline ends `q := T(0)`, so the guard and the
    // clause read the init-statement local. Every query of the file is unknown, the one
    // before the switch too.
    (
        "type switch, newline in a comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tswitch q := T(0) /*\n\t*/ (q.Sizeof(0)).(type) {\n\tdefault:\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[(159, Go::Import, SPLIT), (197, Go::Local, SPLIT), (235, Go::Local, SPLIT)],
    ),
    (
        "type switch, plain newline",
        "func F() {\n\t_ = q.Sizeof(0)\n\tswitch q := T(0)\n\t(q.Sizeof(0)).(type) {\n\tdefault:\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[(159, Go::Import, SPLIT), (191, Go::Local, SPLIT), (229, Go::Local, SPLIT)],
    ),
    (
        "type switch, line comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tswitch q := T(0) // c\n\t(q.Sizeof(0)).(type) {\n\tdefault:\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[(159, Go::Import, SPLIT), (196, Go::Local, SPLIT), (234, Go::Local, SPLIT)],
    ),
    // Tree-sitter parses the next three with an error, so the parse-error refusal answers.
    (
        "expression switch, plain newline",
        "func F() {\n\tswitch q := T(0)\n\t(q.Sizeof(0)) {\n\tdefault:\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[(174, Go::Local, PARSE), (205, Go::Local, PARSE)],
    ),
    (
        "if, plain newline",
        "func F() {\n\tif q := T(0)\n\t(q.Sizeof(0)) != nil {\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[(170, Go::Local, PARSE), (198, Go::Local, PARSE)],
    ),
    (
        "for, plain newline",
        "func F() {\n\tfor q := T(0)\n\t(q.Sizeof(0)) != nil; q = q {\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[
            (171, Go::Local, PARSE),
            (192, Go::Local, PARSE),
            (196, Go::Local, PARSE),
            (206, Go::Local, PARSE),
        ],
    ),
    // In a block a newline ends the statement in both parsers.
    (
        "control: short var, plain newline",
        "func F() {\n\t_ = q.Sizeof(0)\n\tq := T(0)\n\t(func() { _ = q.Sizeof(0) })()\n}\n",
        &[(159, Go::Import, IMPORT), (197, Go::Local, K::ShortVar)],
    ),
    (
        "control: var spec, plain newline",
        "func F() {\n\tvar q T = 0\n\t(func() { _ = q.Sizeof(0) })()\n}\n",
        &[(182, Go::Local, K::Var)],
    ),
    (
        "control: const spec, plain newline",
        "func F() {\n\tconst q T = 0\n\t(func() { _ = q.Sizeof(0) })()\n}\n",
        &[(184, Go::Local, K::Const)],
    ),
    // Controls: an explicit `;` is read alike by both parsers.
    (
        "control: type switch, explicit semicolon",
        "func F() {\n\tswitch q := T(0); (q.Sizeof(0)).(type) {\n\tdefault:\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[(174, Go::Local, K::InitStatement), (212, Go::Local, K::InitStatement)],
    ),
    (
        "control: type switch, explicit semicolon and alias",
        "func F() {\n\tswitch q := T(0); q := q.Sizeof(0).(type) {\n\tdefault:\n\t\t_ = q\n\t}\n}\n",
        &[(178, Go::Local, K::InitStatement), (215, Go::Local, K::TypeSwitch)],
    ),
    // Controls: a guard broken after a token on which Go inserts nothing.
    (
        "control: alias guard broken after an opening parenthesis",
        "func F() {\n\tswitch q := G(\n\t\tq.Sizeof(0), 1).(type) {\n\tdefault:\n\t\t_ = q\n\t}\n}\n",
        &[(172, Go::Import, IMPORT), (213, Go::Local, K::TypeSwitch)],
    ),
    (
        "control: alias guard broken after a comma",
        "func F() {\n\tswitch q := G(q.Sizeof(0),\n\t\t1).(type) {\n\tdefault:\n\t\t_ = q\n\t}\n}\n",
        &[(169, Go::Import, IMPORT), (212, Go::Local, K::TypeSwitch)],
    ),
    (
        "control: alias guard broken after a binary operator",
        "func F() {\n\tswitch q := any(q.Sizeof(0) +\n\t\t1).(type) {\n\tdefault:\n\t\t_ = q\n\t}\n}\n",
        &[(171, Go::Import, IMPORT), (215, Go::Local, K::TypeSwitch)],
    ),
    // Controls: the line breaks lie in a nested function body or struct type, where Go's
    // semicolons end statements and fields of that body.
    (
        "control: type switch header, line breaks inside a function literal",
        "func F() {\n\tswitch q := (func() any {\n\t\t_ = q.Sizeof(0)\n\t\treturn nil\n\t})().(type) {\n\tdefault:\n\t\t_ = q\n\t}\n}\n",
        &[(187, Go::Import, IMPORT), (243, Go::Local, K::TypeSwitch)],
    ),
    (
        "control: if header, line breaks inside a function literal",
        "func F() {\n\tif q := (func() T {\n\t\t_ = q.Sizeof(0)\n\t\treturn 0\n\t})(); q.Sizeof(0) != nil {\n\t\t_ = q.Sizeof(0)\n\t}\n}\n",
        &[
            (181, Go::Import, IMPORT),
            (211, Go::Local, K::InitStatement),
            (238, Go::Local, K::InitStatement),
        ],
    ),
    (
        "control: short var, line breaks inside a function literal",
        "func F() {\n\tq := T(0) + (func() T {\n\t\t_ = q.Sizeof(0)\n\t\treturn 0\n\t})()\n\t_ = q.Sizeof(0)\n}\n",
        &[(185, Go::Import, IMPORT), (219, Go::Local, K::ShortVar)],
    ),
    (
        "control: var spec, line breaks inside a struct type",
        "func F() {\n\tvar q struct {\n\t\ta uintptr\n\t} = struct {\n\t\ta uintptr\n\t}{q.Sizeof(0)}\n\t_ = q.a\n}\n",
        &[(211, Go::Import, IMPORT), (229, Go::Local, K::Var)],
    ),
];

#[test]
fn a_header_split_by_an_inserted_semicolon_is_unknown() {
    let mut failures = Vec::new();
    for (label, function, uses) in ROWS {
        let source = format!("{HEADER}{function}");
        let file = ParsedFile::parse("app/x.go", &source, Language::Go).unwrap();
        for (byte, go, want) in *uses {
            let after = source[*byte + 1..].chars().next();
            assert!(
                source[*byte..].starts_with('q')
                    && !after.is_some_and(|c| c.is_alphanumeric() || c == '_'),
                "{label}: byte {byte} is not a use of q"
            );
            let got = binding_at(&file, "q", *byte).kind;
            if got != *want {
                failures.push(format!(
                    "{label} @{byte} (Go: {go:?}): {got:?}, expected {want:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
