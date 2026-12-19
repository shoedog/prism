//! `binding_at` review fold of PR #1094 (issue #1088): binders spelled like a
//! predeclared name (`nil`, `true`, `false`, `iota`, which Tree-sitter gives their own
//! node kinds), files whose file block cannot be read (a parse error anywhere, or a
//! source-file structure Go rejects and Tree-sitter accepts), and default specs whose
//! path cannot be read.

use super::qualifier_scope::{binding_at, GoBindingKind, GoUnknownReason};
use crate::ast::ParsedFile;
use crate::languages::Language;
use GoBindingKind as K;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("app/x.go", source, Language::Go).unwrap()
}

/// Byte of the `nth` (0-based) whole-word occurrence of `word` on the line holding `marker`.
fn byte_at_marker(source: &str, marker: &str, word: &str, nth: usize) -> usize {
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        if line.contains(marker) {
            let is_ident = |c: char| c.is_alphanumeric() || c == '_';
            let hits: Vec<usize> = line
                .match_indices(word)
                .map(|(at, _)| at)
                .filter(|&at| {
                    !line[..at].chars().next_back().is_some_and(is_ident)
                        && !line[at + word.len()..].chars().next().is_some_and(is_ident)
                })
                .collect();
            let at = *hits
                .get(nth)
                .unwrap_or_else(|| panic!("no occurrence {nth} of {word:?} in {line:?}"));
            return start + at;
        }
        start += line.len();
    }
    panic!("no line holds {marker:?}");
}

/// Every binder form whose left side is an expression list, with a right-side read of the
/// import as a control. `NAME` is replaced by the spelling under test.
const BINDER_FORMS: &str = r#"package app

import NAME "fmt"

type S struct{ T string }

func (S) Println() {}

var _ = NAME.Sprint

func Block() {
	NAME := S{T: NAME.Sprint()} // rhs:block
	NAME.Println() // use:block
}

func IfInit() {
	if NAME := (S{T: NAME.Sprint()}); 1 > 0 { // rhs:if
		NAME.Println() // use:if
	} else {
		NAME.Println() // use:else
	}
}

func ForInit() {
	for NAME := (S{T: NAME.Sprint()}); ; { // rhs:for
		NAME.Println() // use:for
	}
}

func SwitchInit() {
	switch NAME := (S{T: NAME.Sprint()}); { // rhs:switch
	default:
		NAME.Println() // use:switch
	}
}

func TypeSwitchInit(v any) {
	switch NAME := (S{T: NAME.Sprint()}); v.(type) { // rhs:tsinit
	default:
		NAME.Println() // use:tsinit
	}
}

func Range() {
	for _, NAME := range []S{{T: NAME.Sprint()}} { // rhs:range
		NAME.Println() // use:range
	}
}

func Guard() {
	switch NAME := any(S{T: NAME.Sprint()}).(type) { // rhs:guard
	case S:
		NAME.Println() // use:guard
	}
}

func Select(chans map[string]chan S) {
	select {
	case NAME := <-chans[NAME.Sprint()]: // rhs:select
		NAME.Println() // use:select
	}
}
"#;

#[test]
fn predeclared_spellings_bind_as_locals_in_every_expression_list_binder() {
    let uses = [
        ("use:block", K::ShortVar),
        ("use:if", K::InitStatement),
        ("use:else", K::InitStatement),
        ("use:for", K::InitStatement),
        ("use:switch", K::InitStatement),
        ("use:tsinit", K::InitStatement),
        ("use:range", K::Range),
        ("use:guard", K::TypeSwitch),
        ("use:select", K::SelectReceive),
    ];
    let rhs = [
        "rhs:block",
        "rhs:if",
        "rhs:for",
        "rhs:switch",
        "rhs:tsinit",
        "rhs:range",
        "rhs:guard",
        "rhs:select",
    ];
    let mut failures = Vec::new();
    // `q` is the ordinary-identifier control.
    for spelling in ["q", "nil", "true", "false", "iota"] {
        let source = BINDER_FORMS.replace("NAME", spelling);
        let file = parse(&source);
        for (marker, expected) in &uses {
            let byte = byte_at_marker(&source, marker, spelling, 0);
            let got = binding_at(&file, spelling, byte).kind;
            if got != *expected {
                failures.push(format!(
                    "{spelling} {marker}: {got:?}, expected {expected:?}"
                ));
            }
        }
        // The left side declares; the right side still reads the import.
        for marker in rhs {
            let byte = byte_at_marker(&source, marker, spelling, 1);
            let got = binding_at(&file, spelling, byte).kind;
            if got != K::ImportAlias(0) {
                failures.push(format!(
                    "{spelling} {marker}: {got:?}, expected ImportAlias(0)"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Files Tree-sitter parses without an error that Go rejects, and files with a syntax
/// error outside the queried declaration: the file block is not read.
#[test]
fn invalid_source_files_give_no_import_answer() {
    let rows = [
        (
            "late import after a declaration",
            "package app\n\nfunc A() { z.F() } // q\n\nimport z \"x/zero\"\n",
        ),
        (
            "duplicate package clause",
            "package app\n\npackage app\n\nimport z \"x/zero\"\n\nfunc A() { z.F() } // q\n",
        ),
        (
            "missing package clause",
            "import z \"x/zero\"\n\nfunc A() { z.F() } // q\n",
        ),
        (
            "import before the package clause",
            "import z \"x/zero\"\n\npackage app\n\nfunc A() { z.F() } // q\n",
        ),
        (
            "top-level call statement",
            "package app\n\nimport z \"x/zero\"\n\nz.F()\n\nfunc A() { z.F() } // q\n",
        ),
        (
            "invalid escape in an aliased import",
            "package app\n\nimport z \"x/\\q\"\n\nfunc A() { z.F() } // q\n",
        ),
        (
            "syntax error in another function",
            "package app\n\nimport z \"x/zero\"\n\nfunc A() { z.F() } // q\n\nfunc B() { x := (1 + }\n",
        ),
        (
            "empty import path",
            "package app\n\nimport z \"\"\n\nfunc A() { z.F() } // q\n",
        ),
    ];
    let mut failures = Vec::new();
    for (label, source) in rows {
        let file = parse(source);
        let got = binding_at(&file, "z", byte_at_marker(source, "// q", "z", 0)).kind;
        if got != K::Unknown(GoUnknownReason::ImportParseError) {
            failures.push(format!("{label}: {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Control: the same alias in a valid file.
    let valid = "package app\n\nimport z \"x/zero\"\n\nfunc A() { z.F() } // q\n";
    assert_eq!(
        binding_at(&parse(valid), "z", byte_at_marker(valid, "// q", "z", 0)).kind,
        K::ImportAlias(0)
    );
}

/// Go's interpreted-literal escapes (spec, "Rune literals", "String literals"): exactly
/// two hex digits after `\x`, three octal digits at most 255, `\u`/`\U` a valid code
/// point, and no `\'` in a string. An escape whose value is not a valid import path also
/// makes the file invalid.
#[test]
fn import_literal_escapes_follow_go() {
    let invalid = [
        r"\q",
        r"\'",
        r"\8",
        r"\12",
        r"\400",
        r"\x6",
        r"\uD800",
        r"\U00110000",
        r"\x00",
        r"\x20",
        "\\u0022",
        r"\xff",
    ];
    let mut failures = Vec::new();
    for escape in invalid {
        let source =
            format!("package app\n\nimport z \"x/{escape}\"\n\nfunc A() {{ z.F() }} // q\n");
        let file = parse(&source);
        let got = binding_at(&file, "z", byte_at_marker(&source, "// q", "z", 0)).kind;
        if got != K::Unknown(GoUnknownReason::ImportParseError) {
            failures.push(format!("{escape}: {got:?}"));
        }
    }
    for escape in [
        r"\x62",
        r"\142",
        "\\u0062",
        r"\U00000062",
        r"\xc3\xa9",
        r"\x626",
    ] {
        let source =
            format!("package app\n\nimport z \"x/{escape}\"\n\nfunc A() {{ z.F() }} // q\n");
        let file = parse(&source);
        let got = binding_at(&file, "z", byte_at_marker(&source, "// q", "z", 0)).kind;
        if got != K::ImportAlias(0) {
            failures.push(format!("valid {escape}: {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A default spec whose path is not read may be the one that binds the name, so an
/// otherwise unresolved name (or a name whose other candidates all fail) is not known.
#[test]
fn an_unreadable_default_spec_leaves_default_names_unknown() {
    let source = "package app\n\nimport (\n\t\"x/s\\u0079n\"\n\t\"x/c\"\n\te \"x/\\x65\"\n)\n\nfunc A() { syn.F(); c.F(); e.F() } // q\n";
    let file = parse(source);
    let at = |word: &str| binding_at(&file, word, byte_at_marker(source, "// q", word, 0)).kind;
    let unreadable = K::Unknown(GoUnknownReason::UnreadableImport);
    assert_eq!(at("syn"), unreadable);
    assert_eq!(at("c"), unreadable);
    // An escaped explicit alias still binds its name.
    assert_eq!(at("e"), K::ImportAlias(2));
    // Only an escaped alias: default names keep their candidates.
    let alias_only =
        "package app\n\nimport (\n\t\"x/c\"\n\te \"x/\\x65\"\n)\n\nfunc A() { c.F() } // q\n";
    let file = parse(alias_only);
    assert_eq!(
        binding_at(&file, "c", byte_at_marker(alias_only, "// q", "c", 0)).kind,
        K::ImportDefault(vec![0])
    );
}

/// Paths Go accepts beside the escapes: a raw literal read without its carriage returns,
/// and non-ASCII letters. A non-ASCII symbol, which Go accepts, is refused here (the
/// documented conservative approximation of Unicode's graphic categories).
#[test]
fn accepted_and_conservatively_refused_paths() {
    let alias_at = |literal: &str| {
        let source = format!("package app\n\nimport z {literal}\n\nfunc A() {{ z.F() }} // q\n");
        let file = parse(&source);
        binding_at(&file, "z", byte_at_marker(&source, "// q", "z", 0)).kind
    };
    assert_eq!(alias_at("`x/\rzero`"), K::ImportAlias(0));
    assert_eq!(alias_at("\"x/caf\u{e9}\""), K::ImportAlias(0));
    assert_eq!(
        alias_at("\"x/\u{2192}\""),
        K::Unknown(GoUnknownReason::ImportParseError)
    );
    assert_eq!(
        alias_at("\"x/a b\""),
        K::Unknown(GoUnknownReason::ImportParseError)
    );
    assert_eq!(
        alias_at("`x\\y`"),
        K::Unknown(GoUnknownReason::ImportParseError)
    );
}

/// Go rejects `init` as a file-block name other than a function's (spec, "Package
/// initialization"; go 1.26.2: "cannot import package as init - init must be a func",
/// "cannot declare init - must be func", and a reference to `init` is undefined): an
/// explicit `init` alias, a default import whose provider clause would be `init`, and a
/// top-level `var`, `const` or `type` named `init` bind nothing. A local `init` is legal.
#[test]
fn init_is_never_a_file_block_binding() {
    let rows = [
        (
            "explicit alias",
            "package app\n\nimport init \"unsafe\"\n\nvar _ = init.Sizeof(0) // q\n",
        ),
        (
            "default spec",
            "package app\n\nimport \"x/init\"\n\nvar _ = init.X // q\n",
        ),
        (
            "top-level var",
            "package app\n\nvar init = 1\n\nvar _ = init // q\n",
        ),
        (
            "top-level const",
            "package app\n\nconst init = 1\n\nvar _ = init // q\n",
        ),
        (
            "top-level type",
            "package app\n\ntype init int\n\nvar _ init // q\n",
        ),
        (
            "func init",
            "package app\n\nfunc init() {}\n\nvar _ = init // q\n",
        ),
    ];
    let mut failures = Vec::new();
    for (label, source) in rows {
        let file = parse(source);
        let got = binding_at(&file, "init", byte_at_marker(source, "// q", "init", 0)).kind;
        if got != K::Unresolved {
            failures.push(format!("{label}: {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Control: a local `init` is legal Go (go 1.26.2 compiles it) and binds.
    let local = "package app\n\nfunc F() {\n\tinit := 1\n\t_ = init // q\n}\n";
    assert_eq!(
        binding_at(
            &parse(local),
            "init",
            byte_at_marker(local, "// q", "init", 0)
        )
        .kind,
        K::ShortVar
    );
}

/// KNOWN LIMIT, outside the contract: the Go facts assume source the Go compiler accepts.
/// Tree-sitter parses these files without an error, go 1.26.2 rejects them ("unknown
/// escape", "invalid BOM in the middle of the file"), and `binding_at` still answers the
/// import. This row
/// pins today's answer; it is not a claim that the answer is right for such a file.
#[test]
fn known_limit_go_rejected_source_without_tree_sitter_error_still_answers_the_import() {
    let rows = [
        (
            "unknown escape in a function body",
            "package app\n\nimport q \"unsafe\"\n\nfunc F() { _ = \"\\q\"; _ = q.Sizeof(0) } // q\n",
        ),
        (
            "byte order mark inside a string literal",
            "package app\n\nimport q \"unsafe\"\n\nfunc F() { _ = \"a\u{feff}b\"; _ = q.Sizeof(0) }\n",
        ),
    ];
    for (label, source) in rows {
        let file = parse(source);
        assert!(!file.tree.root_node().has_error(), "{label}: tree error");
        let byte = source.find("q.Sizeof").unwrap();
        assert_eq!(
            binding_at(&file, "q", byte).kind,
            K::ImportAlias(0),
            "{label}"
        );
    }
}
