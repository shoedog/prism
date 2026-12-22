//! `binding_at` and Go's comment-induced semicolons (review of PR #1094, issue #1088).
//!
//! A general comment holding a newline acts like a newline (spec, "Comments" and
//! "Semicolons"): after an identifier, a literal or a closing bracket Go inserts a
//! semicolon there, so a declaration can end inside what Tree-sitter, which skips the
//! comment, parses as one declaration. Tree-sitter then ends no list element at the
//! comment, the file is not boundary-agreed, and every query in it is `Unknown(LineBreak)`,
//! whatever the declaration binds. Every row was compiled with go 1.26.2; the offsets and
//! the `Go` column are go/types' answer (`Info.Uses`) for the identifier `q` at that byte
//! of the same source.

use super::qualifier_scope::{binding_at, GoBindingKind, GoUnknownReason};
use crate::ast::ParsedFile;
use crate::languages::Language;
use GoBindingKind as K;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("app/x.go", source, Language::Go).unwrap()
}

const HEADER: &str = "package p\n\nimport q \"unsafe\"\n\ntype T int\n\nfunc (T) Sizeof(int) uintptr { return 0 }\n\n";

/// What go/types says the use denotes.
#[derive(Debug)]
enum Go {
    Import,
    Local,
}

/// (label, function source appended to `HEADER`, rows of (byte, Go's answer, prism's
/// expected answer)).
type Row = (&'static str, &'static str, &'static [(usize, Go, K)]);

const COMMENT_UNKNOWN: K = K::Unknown(GoUnknownReason::LineBreak);
const PARSE_UNKNOWN: K = K::Unknown(GoUnknownReason::ParseError);

const ROWS: &[Row] = &[
    // The reviewer's row: Go ends the `:=` at the comment, so the closure reads the local.
    // Every query of the file is unknown, the one before the declaration too.
    (
        "short var, newline in a comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tq := T(0) /*\n\t*/ (func() { _ = q.Sizeof(0) })()\n}\n",
        &[(101, Go::Import, COMMENT_UNKNOWN), (145, Go::Local, COMMENT_UNKNOWN)],
    ),
    (
        "var spec, newline in a comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tvar q T = 0 /*\n\t*/ (func() { _ = q.Sizeof(0) })()\n\t_ = q\n}\n",
        &[
            (101, Go::Import, COMMENT_UNKNOWN),
            (147, Go::Local, COMMENT_UNKNOWN),
            (169, Go::Local, COMMENT_UNKNOWN),
        ],
    ),
    (
        "const spec, newline in a comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tconst q T = 0 /*\n\t*/ (func() { _ = q.Sizeof(0) })()\n}\n",
        &[(101, Go::Import, COMMENT_UNKNOWN), (149, Go::Local, COMMENT_UNKNOWN)],
    ),
    // The declaration holding the comment need not bind `q`: the file is not agreed.
    (
        "newline comment in a declaration of another name",
        "func F() {\n\tr := T(0) /*\n\t*/ (func() { _ = q.Sizeof(0) })()\n\t_ = r\n}\n",
        &[(128, Go::Import, COMMENT_UNKNOWN)],
    ),
    // The same comment in an `if` init statement: Go ends the init statement there, and
    // Tree-sitter, finding no `;` before the condition, reports a parse error in the
    // function, so every answer in it is already `Unknown`.
    (
        "if init statement, newline in a comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tif q := T(0) /*\n\t*/ (q.Sizeof(0) > 0) {\n\t}\n}\n",
        &[(101, Go::Import, PARSE_UNKNOWN), (135, Go::Local, PARSE_UNKNOWN)],
    ),
    // Controls: an explicit `;`, an ordinary newline and a line comment end the
    // declaration in both parsers.
    (
        "control: explicit semicolon",
        "func F() {\n\t_ = q.Sizeof(0)\n\tq := T(0); (func() { _ = q.Sizeof(0) })()\n}\n",
        &[(101, Go::Import, K::ImportAlias(0)), (139, Go::Local, K::ShortVar)],
    ),
    (
        "control: ordinary newline",
        "func F() {\n\t_ = q.Sizeof(0)\n\tq := T(0)\n\t(func() { _ = q.Sizeof(0) })()\n}\n",
        &[(101, Go::Import, K::ImportAlias(0)), (139, Go::Local, K::ShortVar)],
    ),
    (
        "control: line comment",
        "func F() {\n\t_ = q.Sizeof(0)\n\tq := T(0) // c\n\t(func() { _ = q.Sizeof(0) })()\n}\n",
        &[(101, Go::Import, K::ImportAlias(0)), (144, Go::Local, K::ShortVar)],
    ),
    // Control: a comment without a newline acts like a space; the declaration goes on.
    (
        "control: comment without a newline",
        "func F() {\n\t_ = q.Sizeof(0)\n\tq := T(0) /* c */ + T((func() uintptr { return q.Sizeof(0) })())\n\t_ = q\n}\n",
        &[
            (101, Go::Import, K::ImportAlias(0)),
            (161, Go::Import, K::ImportAlias(0)),
            (184, Go::Local, K::ShortVar),
        ],
    ),
    // Control: after `(` Go inserts no semicolon and the initializer reads the import.
    (
        "control: newline comment after an opening parenthesis",
        "func G(a, b int) T { return 0 }\n\nfunc F() {\n\tq := G( /*\n\t*/ 1, int(q.Sizeof(0)))\n\t_ = q\n}\n",
        &[(152, Go::Import, K::ImportAlias(0)), (171, Go::Local, K::ShortVar)],
    ),
];

#[test]
fn a_newline_comment_inside_a_declaration_of_the_name_is_unknown() {
    let mut failures = Vec::new();
    for (label, function, uses) in ROWS {
        let source = format!("{HEADER}{function}");
        let file = parse(&source);
        for (byte, go, expected) in *uses {
            let after = source[*byte + 1..].chars().next();
            assert!(
                source[*byte..].starts_with('q')
                    && !after.is_some_and(|c| c.is_alphanumeric() || c == '_'),
                "{label}: byte {byte} is not a use of q"
            );
            let got = binding_at(&file, "q", *byte).kind;
            if got != *expected {
                failures.push(format!(
                    "{label} @{byte} (Go: {go:?}): {got:?}, expected {expected:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
