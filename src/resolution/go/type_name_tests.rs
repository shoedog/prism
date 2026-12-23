//! The package of a qualified type name `q.T` and of the call on the right of `x := q.F()`
//! (#1088, slice 1d). One function of `app/app.go` per row; the expectation is go's answer.
//!
//! RED rows fail on main; a row named `control_` passes there too and must stay.

use super::route_review_tests::diff;
use super::route_tests::edges;
use super::tests::{load_graph, write_files, write_oversize_go_file};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::call_graph::CallGraph;
use crate::resolution::ResolutionConfidence;
use std::path::Path;

const ROOT: &str = "package m

type Ctx struct{}

func (c Ctx) Logger() {}

func Must() Ctx { return Ctx{} }

func Try() (Ctx, error) { return Ctx{}, nil }

type Reader struct{}

func (r *Reader) Close() error { return nil }

type Writer struct{}

func Pipe() (*Reader, *Writer) { return nil, nil }

type A struct{}

func (a *A) M() {}

func NewA() *A { return nil }

func GetA() *A { return nil }

type B struct{}

func (b *B) M() {}

func GetB() *B { return nil }

func Wrap(int) *B { return nil }

func TwoB() (*B, error) { return nil, nil }
";

/// A repository whose root package `m` is imported as `example.test/m/v2`, with decoys that
/// spell the same names.
fn base(app: &str) -> Vec<(String, String)> {
    let decoy =
        "\n\ntype Ctx struct{}\n\nfunc (c Ctx) Logger() {}\n\nfunc Must() Ctx { return Ctx{} }\n";
    [
        ("go.mod", "module example.test/m/v2\n\ngo 1.22\n".to_string()),
        ("m.go", ROOT.to_string()),
        ("decoy/m/m.go", format!("package m{decoy}")),
        ("other/named.go", format!("package m{decoy}")),
        ("x/client/a.go", format!("package alpha{decoy}")),
        ("y/client/b.go", format!("package beta{decoy}")),
        ("lib/v3/lib.go", format!("package lib{decoy}")),
        ("_fixtures/support/s.go", format!("package support{decoy}")),
        (
            "spelled/reader.go",
            "package spelled\n\ntype reader struct{}\n\nfunc (r reader) Close() error { return nil }\n".to_string(),
        ),
        ("app/app.go", app.to_string()),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_string(), text))
    .collect()
}

fn graph_of(files: &[(String, String)]) -> (tempfile::TempDir, CallGraph) {
    let temp = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (&**p, &**t)).collect();
    write_files(temp.path(), &files);
    let graph = load_graph(temp.path());
    (temp, graph)
}

fn app_graph(imports: &str, body: &str) -> CallGraph {
    graph_of(&base(&format!(
        "package app\n\nimport (\n{imports}\n)\n\n{body}\n"
    )))
    .1
}

/// The edges of the calls of `method` in the function `row`, in source order, each as
/// `file:line grade` or `none`.
fn row(cg: &CallGraph, row: &str, method: &str) -> Vec<String> {
    let mut sites: Vec<_> = cg
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.name == row && s.callee_name == method)
        .collect();
    sites.sort_by_key(|s| s.start_byte);
    assert!(!sites.is_empty(), "no call of {method} in {row}");
    sites
        .iter()
        .map(|site| {
            let resolved = cg.resolve_call_site_full(site).resolved;
            let mut edges: Vec<String> = resolved
                .iter()
                .map(|r| {
                    let grade = match r.confidence {
                        ResolutionConfidence::Exact => "exact",
                        ResolutionConfidence::NameOnly => "nameonly",
                    };
                    format!("{}:{} {grade}", r.target.file, r.target.start_line)
                })
                .collect();
            edges.sort();
            if edges.is_empty() {
                "none".to_string()
            } else {
                edges.join(" ")
            }
        })
        .collect()
}

const LOGGER: &str = "m.go:5 exact";
const A_M: &str = "m.go:21 exact";
const B_M: &str = "m.go:29 exact";

// ---- The type key: the directory the file's import names. ----

#[test]
fn a_type_of_a_package_under_a_version_path_is_that_package() {
    let cg = app_graph(
        "\t\"example.test/m/v2\"",
        "type S struct{ ctx m.Ctx }

func Param(c m.Ctx) { c.Logger() }

func Pointer(c *m.Ctx) { c.Logger() }

func Var() {
	var c m.Ctx
	c.Logger()
}

func Field(s S) { s.ctx.Logger() }

func Literal() {
	c := m.Ctx{}
	c.Logger()
}",
    );
    for name in ["Param", "Pointer", "Var", "Field", "Literal"] {
        assert_eq!(row(&cg, name, "Logger"), [LOGGER], "{name}");
    }
}

#[test]
fn a_result_of_a_package_under_a_version_path_has_the_declared_type() {
    let cg = app_graph(
        "\t\"example.test/m/v2\"",
        "func One() {
	c := m.Must()
	c.Logger()
}

func WithError() {
	c, _ := m.Try()
	c.Logger()
}",
    );
    for name in ["One", "WithError"] {
        assert_eq!(row(&cg, name, "Logger"), [LOGGER], "{name}");
    }
}

#[test]
fn the_clause_binds_the_name_and_not_the_last_segment() {
    let cg = app_graph(
        "\tv2 \"example.test/m/v2\"\n\t\"example.test/m/v2/other\"\n\t\"example.test/m/v2/x/client\"\n\t\"example.test/m/v2/y/client\"\n\t\"example.test/m/v2/lib/v3\"",
        "func Alias(c v2.Ctx) { c.Logger() }

func Clause(c m.Ctx) { c.Logger() }

func TailOne(c alpha.Ctx) { c.Logger() }

func TailTwo(c beta.Ctx) { c.Logger() }

func Version(c lib.Ctx) { c.Logger() }",
    );
    assert_eq!(row(&cg, "Alias", "Logger"), [LOGGER]);
    assert_eq!(row(&cg, "Clause", "Logger"), ["other/named.go:5 exact"]);
    assert_eq!(row(&cg, "TailOne", "Logger"), ["x/client/a.go:5 exact"]);
    assert_eq!(row(&cg, "TailTwo", "Logger"), ["y/client/b.go:5 exact"]);
    assert_eq!(row(&cg, "Version", "Logger"), ["lib/v3/lib.go:5 exact"]);
}

#[test]
fn control_a_path_with_an_underscore_directory_keeps_mains_answer() {
    let cg = app_graph(
        "\t\"example.test/m/v2/_fixtures/support\"",
        "func Param(c support.Ctx) { c.Logger() }",
    );
    assert_eq!(
        row(&cg, "Param", "Logger"),
        ["_fixtures/support/s.go:5 exact"]
    );
}

#[test]
fn control_an_external_package_with_the_spelling_of_a_directory_has_no_edge() {
    let cg = app_graph(
        "\t\"other.test/x/client\"\n\t\"other.test/decoy/m\"",
        "func Tail(c client.Ctx) { c.Logger() }

func Clause(c m.Ctx) { c.Logger() }",
    );
    for name in ["Tail", "Clause"] {
        assert_eq!(row(&cg, name, "Logger"), ["none"], "{name}");
    }
}

#[test]
fn control_two_directories_of_one_import_path_give_no_exact_type() {
    let mut files = base(
        "package app\n\nimport \"example.test/m/v2/other\"\n\nfunc Param(c m.Ctx) { c.Logger() }\n\nfunc Result() {\n\tc := m.Must()\n\tc.Logger()\n}\n",
    );
    files.push((
        "copy/go.mod".to_string(),
        "module example.test/m/v2\n\ngo 1.22\n".to_string(),
    ));
    let copy = files
        .iter()
        .find(|f| f.0 == "other/named.go")
        .unwrap()
        .1
        .clone();
    files.push(("copy/other/named.go".to_string(), copy));
    let (_temp, cg) = graph_of(&files);
    for name in ["Param", "Result"] {
        let edges = row(&cg, name, "Logger").join(" ");
        assert!(!edges.contains("exact"), "{name}: {edges}");
    }
}

// ---- The call on the right side. ----

/// `m` is a local with a method `Must`: the call is not one of the package.
#[test]
fn control_a_shadowed_qualifier_on_the_right_side_gives_no_type() {
    let cg = app_graph(
        "\t\"example.test/m/v2\"",
        "type maker struct{}

type own struct{}

func (o own) Logger() {}

func (k maker) Must() own { return own{} }

func Shadowed(m maker) {
	c := m.Must()
	c.Logger()
}",
    );
    let edges = row(&cg, "Shadowed", "Logger").join(" ");
    assert!(!edges.contains("exact"), "{edges}");
}

/// Two results that are not a value and an error: no type is read, and the name of the local
/// is no witness for the type `spelled.reader`.
#[test]
fn control_a_result_list_without_a_readable_type_gives_no_edge_by_the_locals_name() {
    let cg = app_graph(
        "\t\"example.test/m/v2\"",
        "func Unread() {
	reader, w := m.Pipe()
	_ = w
	reader.Close()
}",
    );
    assert_eq!(row(&cg, "Unread", "Close"), ["none"]);
}

/// `big` holds a file over the size limit: its other files name it `tool`, but not all of it is
/// read. That is no doubt about `m`, which another import is known to bind.
#[test]
fn an_import_that_was_not_read_in_full_is_no_doubt_about_another() {
    let mut files = base(
        "package app

import (
	\"example.test/m/v2\"
	\"example.test/m/v2/big\"
)

func Other(c m.Ctx) { c.Logger() }

func Own(c tool.Ctx) { c.Logger() }
",
    );
    let tool = "package tool\n\ntype Ctx struct{}\n\nfunc (c Ctx) Logger() {}\n";
    files.push(("big/a.go".to_string(), tool.to_string()));
    let temp = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (&**p, &**t)).collect();
    write_files(temp.path(), &files);
    write_oversize_go_file(temp.path(), "big/zz_big.go");
    let cg = load_graph(temp.path());
    assert_eq!(row(&cg, "Other", "Logger"), [LOGGER]);
    assert_eq!(row(&cg, "Own", "Logger"), ["none"]);
}

// ---- A local declared more than once in one function: the nearest declaration. ----

const TWICE: &str = "func Blocks(b bool) {
	if b {
		x := Q.GetA()
		x.M()
	}
	x := Q.GetB()
	x.M()
}

func Cases(n int) {
	switch n {
	case 1:
		x := Q.GetA()
		x.M()
	default:
		x := Q.GetB()
		x.M()
	}
}

func Closures() {
	f := func() {
		x := Q.GetA()
		x.M()
	}
	g := func() {
		x := Q.GetB()
		x.M()
	}
	f()
	g()
}

func Three() {
	{
		x := Q.GetA()
		x.M()
	}
	{
		x := Q.GetB()
		x.M()
	}
	{
		x := Q.GetA()
		x.M()
	}
}";

#[test]
fn a_local_declared_in_two_blocks_has_the_type_of_its_own_block() {
    let cg = app_graph("\tv2 \"example.test/m/v2\"", &TWICE.replace('Q', "v2"));
    assert_eq!(row(&cg, "Blocks", "M"), [A_M, B_M]);
    assert_eq!(row(&cg, "Cases", "M"), [A_M, B_M]);
    assert_eq!(row(&cg, "Closures", "M"), [A_M, B_M]);
    assert_eq!(row(&cg, "Three", "M"), [A_M, B_M, A_M]);
}

#[test]
fn a_local_declared_in_two_blocks_under_a_version_path() {
    let cg = app_graph("\t\"example.test/m/v2\"", &TWICE.replace('Q', "m"));
    assert_eq!(row(&cg, "Blocks", "M"), [A_M, B_M]);
    assert_eq!(row(&cg, "Cases", "M"), [A_M, B_M]);
    assert_eq!(row(&cg, "Closures", "M"), [A_M, B_M]);
    assert_eq!(row(&cg, "Three", "M"), [A_M, B_M, A_M]);
}

/// The first declaration's right side is read by the constructor name (`NewA`), the second
/// one's is not: the type of the second is the declared result.
#[test]
fn a_constructor_in_an_earlier_block_does_not_type_the_later_local() {
    let cg = app_graph(
        "\tv2 \"example.test/m/v2\"",
        "func Mixed(b bool) {
	if b {
		x := v2.NewA()
		x.M()
	}
	x := v2.GetB()
	x.M()
}",
    );
    assert_eq!(row(&cg, "Mixed", "M"), [A_M, B_M]);
}

/// The declared name is visible after its statement: the `x` on the right side is the
/// package variable (`own.M`). On main that call had the new local's method, Exact.
#[test]
fn the_right_side_of_a_declaration_does_not_see_it() {
    let cg = app_graph(
        "\tv2 \"example.test/m/v2\"",
        "type own struct{}

func (o own) M() int { return 1 }

var x own

func Right() {
	x := v2.Wrap(x.M())
	x.M()
}",
    );
    assert_eq!(row(&cg, "Right", "M"), ["app/app.go:9 nameonly", B_M]);
}

/// A `:=` that reuses the local assigns it. The call's result is the local's type only where a
/// composite literal declared it; an interface variable keeps its interface.
#[test]
fn a_call_assigned_to_a_local_types_it_only_after_a_composite_literal() {
    let cg = app_graph(
        "\tv2 \"example.test/m/v2\"",
        "type own interface{ M() }

func Reused() {
	x := &v2.B{}
	x, err := v2.TwoB()
	_ = err
	x.M()
}

func Interface(v any) {
	x := v.(own)
	x, err := v2.TwoB()
	_ = err
	x.M()
}",
    );
    assert_eq!(row(&cg, "Reused", "M"), [B_M]);
    // `A.M` implements `own` too: one target alone would be the call's result.
    assert_ne!(row(&cg, "Interface", "M"), [B_M]);
}

// ---- The cached graph of a review. ----

/// The caller is retained by a partial cache hit while the imported package changes its
/// clause, and with it whether `kit` names it.
#[test]
fn a_partial_review_hit_types_the_retained_caller_as_a_cold_build() {
    const FILES: [&str; 2] = ["app/app.go", "lib/x.go"];
    let package = |clause: &str, gap: &str| {
        format!("package {clause}\n\n{gap}type T struct{{}}\n\nfunc (t T) F() {{}}\n")
    };
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", "module example.test/m\n\ngo 1.22\n"),
            ("lib/x.go", &package("kit", "")),
            (
                "app/app.go",
                "package app\n\nimport \"example.test/m/lib\"\n\nfunc A(k kit.T) {\n\tk.F()\n}\n",
            ),
        ],
    );
    let cache = tempfile::tempdir().unwrap();
    let review = |scoped: bool, cache: Option<&Path>| {
        let mut opts = ReviewOptions::new(temp.path());
        opts.scoped_cpg = scoped;
        opts.cache_dir = cache.map(Path::to_path_buf);
        let inputs = load_review_inputs(&opts, &diff(&FILES)).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        edges(&built.ctx.cpg.call_graph, FILES[0], "k.F")
    };
    let warm = || review(false, Some(cache.path()));
    assert_eq!(warm(), ["lib/x.go:5 exact"]);
    assert_eq!(warm(), ["lib/x.go:5 exact"], "hit");
    for (clause, gap, expected) in [
        ("tool", "", &[][..]),
        ("kit", "var V int\n\n", &["lib/x.go:7 exact"][..]),
    ] {
        write_files(temp.path(), &[("lib/x.go", &package(clause, gap))]);
        for scoped in [false, true] {
            assert_eq!(
                review(scoped, None),
                expected,
                "cold {clause} scoped={scoped}"
            );
        }
        assert_eq!(warm(), expected, "partial hit {clause}");
        assert_eq!(warm(), expected, "hit {clause}");
    }
}
