//! The declaration a receiver name denotes at the call, over every form that declares a name
//! in Go and every block that ends its scope (#1088, slice 1d). `tests/fixtures/go_receiver_scope`
//! compiles, and its markers are go's own answers (go/types).

use super::route_tests::edges;
use super::tests::{load_graph, write_files};
use std::path::Path;

/// The marker's method by its receiver type.
fn target(name: &str) -> &'static str {
    match name {
        "A" => "kit.go:7 exact",
        "B" => "kit.go:11 exact",
        "K" => "kit.go:15 exact",
        "own" => "app/scope.go:16 exact",
        _ => panic!("unknown marker {name}"),
    }
}

/// The marked calls whose edges are not the wanted ones.
fn misses(root: &Path) -> (usize, Vec<String>) {
    let cg = load_graph(root);
    let text = std::fs::read_to_string(root.join("app/scope.go")).unwrap();
    let mut sites: Vec<_> = cg.calls.values().flatten().collect();
    sites.retain(|s| s.callee_name == "M" && s.caller.file == "app/scope.go");
    let (mut marked, mut out) = (0, Vec::new());
    for (line, source) in (1..).zip(text.lines()) {
        let Some((code, marker)) = source.rsplit_once(" // ") else {
            continue;
        };
        let Some((verb @ ("want" | "go" | "open"), name)) = marker.split_once(' ') else {
            continue;
        };
        marked += 1;
        let mut found: Vec<String> = Vec::new();
        for site in sites.iter().filter(|s| s.line == line) {
            found.extend(cg.resolve_call_site_full(site).resolved.iter().map(|r| {
                let grade = format!("{:?}", r.confidence).to_lowercase();
                format!("{}:{} {grade}", r.target.file, r.target.start_line)
            }));
        }
        let exact: Vec<&String> = found.iter().filter(|e| e.ends_with(" exact")).collect();
        let right = match verb {
            "want" => found == [target(name)],
            "open" => exact.is_empty(),
            // Every implementer of `I`.
            _ if name == "I" => {
                let all = ["own", "A", "B", "K"].map(target);
                exact.is_empty() || exact.iter().map(|edge| edge.as_str()).eq(all)
            }
            _ => exact.iter().all(|edge| *edge == target(name)),
        };
        if !right {
            out.push(format!("{line}: {} // {marker}: {found:?}", code.trim()));
        }
    }
    (marked, out)
}

#[test]
fn a_receiver_has_the_type_of_the_declaration_its_name_denotes_at_the_call() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_receiver_scope");
    let (marked, misses) = misses(&root);
    assert_eq!(marked, 106);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

// ---- A type-switch clause that lists an interface. ----

/// The operand is a `node`, and `Info` is none: it can never reach the clause, though it
/// implements the clause's interface. Such a clause gives no type; one that lists a concrete
/// type does.
#[test]
fn a_clause_that_lists_an_interface_gives_no_type() {
    let edges_of = |clause: &str| {
        let app = format!(
            "package app

import \"example.test/r/kit\"

type node interface {{
	Path() string
	kit.Ider
}}

type Page struct{{}}

func (p *Page) Path() string {{ return \"\" }}
func (p *Page) ID() string   {{ return \"\" }}

type Info struct{{}}

func (i *Info) ID() string {{ return \"\" }}

var _, _ = &Page{{}}, &Info{{}}

type Own interface{{ ID() string }}
type Alias = Own
type Defined Own
type Far = kit.Ider

func Walk(n node) {{
	switch nn := n.(type) {{
	case {clause}:
		nn.ID()
	}}
}}
"
        );
        let kit = "package kit\n\ntype Ider interface{ ID() string }\n";
        let go_mod = "module example.test/r\n\ngo 1.22\n";
        let files = [
            ("go.mod", go_mod),
            ("kit/kit.go", kit),
            ("app/app.go", &app),
        ];
        found(&files, "nn.ID")
    };
    let interfaces = [
        "Own",
        "Alias",
        "Defined",
        "Far",
        "kit.Ider",
        "interface{ ID() string }",
    ];
    let typed: Vec<_> = interfaces
        .into_iter()
        .map(|clause| (clause, edges_of(clause)))
        .filter(|(_, edges)| !edges.is_empty())
        .collect();
    assert!(typed.is_empty(), "{typed:#?}");
    assert_eq!(edges_of("*Page"), ["app/app.go:13 exact"]);
}

// ---- What a file that was not read in full proves. ----

const KIT: &str = "package kit

type A struct{}

func (a A) M() {}

type W struct{}

func (w W) M() {}

func Must() A { return A{} }
";

const BROKEN: &str = "\nfunc broken( {\n";

fn found(files: &[(&str, &str)], call: &str) -> Vec<String> {
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), files);
    edges(&load_graph(temp.path()), "app/app.go", call)
}

/// `kit` is a parameter, but no scope of a file with a syntax error is read: the qualifier is
/// not proved to be the import, and the call on the right side gives no type.
#[test]
fn a_file_with_a_syntax_error_proves_no_import() {
    for (module, path, dir) in PATHS {
        let app = format!(
            "package app

import \"{path}\"

type maker struct{{}}

func (m maker) Must() kit.W {{ return kit.W{{}} }}

func Shadowed(kit maker) {{
	c := kit.Must()
	c.M()
}}
{BROKEN}"
        );
        let go_mod = format!("module {module}\n\ngo 1.22\n");
        let kit = format!("{dir}kit.go");
        let files = [("go.mod", &*go_mod), (&*kit, KIT), ("app/app.go", &*app)];
        let edges = found(&files, "c.M");
        assert!(
            !edges.iter().any(|e| e.ends_with(" exact")),
            "{path}: {edges:?}"
        );
    }
}

/// Module line, import path and directory of `kit`: the last segment of the path is the package
/// name, or a version.
const PATHS: [(&str, &str, &str); 2] = [
    ("example.test/r", "example.test/r/kit", "kit/"),
    ("example.test/kit/v2", "example.test/kit/v2", ""),
];

/// A type name has no nearer `kit` (Go rejects it), so a syntax error elsewhere in the caller's
/// file or in a file of the imported package does not hide the package.
#[test]
fn a_syntax_error_elsewhere_does_not_hide_the_package_of_a_type() {
    let sibling = format!("package kit\n{BROKEN}");
    for (module, path, dir) in PATHS {
        let app = format!("package app\n\nimport \"{path}\"\n\nfunc P(a kit.A) {{ a.M() }}\n");
        let go_mod = format!("module {module}\n\ngo 1.22\n");
        let kit = format!("{dir}kit.go");
        let other = format!("{dir}other.go");
        let expected = [format!("{kit}:5 exact")];
        let broken_app = format!("{app}{BROKEN}");
        let caller = [
            ("go.mod", &*go_mod),
            (&*kit, KIT),
            ("app/app.go", &*broken_app),
        ];
        assert_eq!(found(&caller, "a.M"), expected, "caller of {path}");
        let member = [
            ("go.mod", &*go_mod),
            (&*kit, KIT),
            (&*other, &*sibling),
            ("app/app.go", &*app),
        ];
        assert_eq!(found(&member, "a.M"), expected, "member of {path}");
    }
}

/// The package clause binds `kit` to the import of `box`. The other import and
/// the local's spelling supply no targets for the recovered result.
#[test]
fn several_results_follow_the_import_binding_over_the_directory_spelling() {
    let app = "package app

import (
	\"example.test/r/box\"
	tool \"example.test/r/kit\"
)

var _ tool.Reader

func ReadPipe() {
	reader, w := kit.Pipe()
	_ = w
	reader.Close()
}
";
    let edges = found(
        &[
            ("go.mod", "module example.test/r\n\ngo 1.22\n"),
            ("box/box.go", "package kit\n\ntype R struct{}\n\nfunc (r R) Close() {}\n\nfunc Pipe() (R, int) { return R{}, 0 }\n"),
            ("kit/kit.go", "package kit\n\ntype Reader struct{}\n\nfunc (r Reader) Close() {}\n\nfunc Pipe() (Reader, int) { return Reader{}, 0 }\n"),
            ("spelled/reader.go", "package spelled\n\ntype reader struct{}\n\nfunc (r reader) Close() {}\n"),
            ("app/app.go", app),
        ],
        "reader.Close",
    );
    assert_eq!(edges, ["box/box.go:5 exact"]);
}

#[test]
fn several_results_legacy_conflict_blocks_the_second_slot() {
    let edges = found(
        &[
            ("go.mod", "module example.test/r\n\ngo 1.22\n"),
            ("app/app.go", "package app\n\ntype A struct{}\ntype B struct{}\ntype error struct{}\nfunc (error) Mark() {}\nfunc Use() { _, tail := Choose(); tail.Mark() }\n"),
            ("app/choose_linux.go", "package app\nfunc Choose() (A, error) { return A{}, error{} }\n"),
            ("app/choose_windows.go", "package app\nfunc Choose() (B, error) { return B{}, error{} }\n"),
        ],
        "tail.Mark",
    );
    assert!(
        edges.iter().all(|edge| !edge.ends_with(" exact")),
        "{edges:?}"
    );
}

#[test]
fn several_results_dot_import_reads_the_legacy_slot_in_the_callers_build() {
    let edges = found(
        &[
            ("go.mod", "module example.test/r\n\ngo 1.22\n"),
            ("app/app.go", "//go:build linux\n\npackage app\nimport . \"example.test/r/factory\"\nfunc Use() { value, _ := Choose(); value.Pick() }\n"),
            ("factory/type.go", "package factory\n\ntype T struct{}\nfunc (T) Pick() {}\n"),
            ("factory/choose_linux.go", "package factory\nfunc Choose() (T, error) { return T{}, nil }\n"),
            ("factory/choose_windows.go", "package factory\nfunc Choose() (int, error) { return 0, nil }\n"),
        ],
        "value.Pick",
    );
    assert_eq!(edges, ["factory/type.go:4 exact"]);
}

/// go/types gives `c` type `box` at `c := b.next()`. The assignment leaves that type in place.
#[test]
fn an_assigned_local_keeps_its_initial_method_result_type() {
    let app = "package app

type box struct{}

func (b box) next() box { return b }

func (b box) Only() {}

func P(b box) {
	c := b.next()
	c = c.next()
	c.Only()
}
";
    let go_mod = ("go.mod", "module example.test/r\n\ngo 1.22\n");
    let edges = found(&[go_mod, ("app/app.go", app)], "c.Only");
    assert_eq!(edges, ["app/app.go:7 exact"]);
}

/// `replace` leads the path to a directory whose own module line is another: the module graph
/// knows it, the import index does not.
#[test]
fn a_replaced_module_is_the_directory_go_reads() {
    let lib = "package lib\n\ntype T struct{}\n\nfunc (t T) M() {}\n";
    let app = "package app\n\nimport \"example.test/lib\"\n\nfunc P(t lib.T) { t.M() }\n";
    let mut files = vec![
        (
            "go.mod",
            "module example.test/r\n\ngo 1.22\n\nrequire example.test/lib v1.0.0\n\nreplace example.test/lib => ./fork\n",
        ),
        ("fork/go.mod", "module example.test/libfork\n\ngo 1.22\n"),
        ("fork/lib.go", lib),
        ("app/app.go", app),
    ];
    assert_eq!(
        found(&files, "t.M"),
        ["fork/lib.go:5 exact"],
        "the fork alone"
    );
    files.push(("orig/go.mod", "module example.test/lib\n\ngo 1.22\n"));
    files.push(("orig/lib.go", lib));
    assert_eq!(
        found(&files, "t.M"),
        ["fork/lib.go:5 exact"],
        "beside the original"
    );
}

// ---- The name of a local is no name of a type (#1157). ----

const GO_MOD: (&str, &str) = ("go.mod", "module example.test/r\n\ngo 1.22\n");
const TREE: (&str, &str) = (
    "tree/tree.go",
    "package tree

type node struct{}

func (n *node) Pos() int { return 1 }
",
);

/// `node` has no type prism reads, and the repository has a type `node` with that method.
#[test]
fn a_local_is_not_the_type_of_its_name() {
    let range = "for _, node := range items {\n\t\tnode.Pos()\n\t}";
    let switch = "switch node := items[0].(type) {\n\tcase *Item, *Box[int]:\n\t\tnode.Pos()\n\t}";
    let generic = "node := &Box[int]{}\n\tnode.Pos()";
    for (body, kept) in [(range, "Item"), (switch, "Item"), (generic, "Box")] {
        let app = format!(
            "package app

type Item struct{{}}

func (i *Item) Pos() int {{ return 2 }}

type Box[T any] struct{{}}

func (b *Box[T]) Size() int {{ return 3 }}

func Walk(items []any) {{
	{body}
}}
"
        );
        let edges = found(&[GO_MOD, TREE, ("app/app.go", &app)], "node.Pos");
        assert!(
            !edges.iter().any(|e| e.ends_with(" exact")),
            "{kept} {body}: {edges:?}"
        );
    }
}

/// Two types have the method, so its name decides nothing. The type of the local's name is a
/// guess where the call can name it.
#[test]
fn a_type_of_the_locals_name_is_a_guess_only_where_the_call_can_name_it() {
    let caller = |import: &str, own: &str| {
        format!(
            "package app
{import}
type Item struct{{}}

func (i *Item) Pos() int {{ return 2 }}
{own}
func Walk(items []any) {{
	for _, node := range items {{
		node.Pos()
	}}
}}
"
        )
    };
    let imported = caller(
        "\nimport \"example.test/r/tree\"\n\nvar _ = tree.Root\n",
        "",
    );
    let own = caller(
        "",
        "\ntype node struct{}\n\nfunc (n *node) Pos() int { return 3 }\n",
    );
    let hidden = caller("", "");
    for (app, expected) in [
        (&imported, vec!["tree/tree.go:5 nameonly"]),
        (&own, vec!["app/app.go:9 nameonly"]),
        (&hidden, vec!["app/app.go:5 nameonly"]),
    ] {
        let edges = found(&[GO_MOD, TREE, ("app/app.go", app)], "node.Pos");
        assert_eq!(edges, expected, "{app}");
    }
}

/// Without a type of the local's name the lookup by the method's name is still there, and it is
/// there with one. The elements of a generic collection have no type; those of a named one do.
#[test]
fn an_untyped_local_keeps_the_lookup_by_the_methods_name() {
    for (name, collection, grade) in [
        ("it", "of[item]", "nameonly"),
        ("item", "of[item]", "nameonly"),
        ("it", "list", "exact"),
        ("item", "list", "exact"),
        ("it", "[]item", "exact"),
        ("item", "[]item", "exact"),
    ] {
        let app = format!(
            "package app

type item struct{{}}

func (i item) Only() {{}}

func Walk(items {collection}) {{
	for _, {name} := range items {{
		{name}.Only()
	}}
}}

type list []item

type of[E any] []E
"
        );
        let edges = found(&[GO_MOD, ("app/app.go", &app)], &format!("{name}.Only"));
        let expected = format!("app/app.go:5 {grade}");
        assert_eq!(edges, [expected], "{name} in {collection}");
    }
}

/// `T.M(v)` is a method expression: `T` is the type itself.
#[test]
fn control_a_method_expression_keeps_its_type() {
    let app = "package app

type T struct{}

func (t T) M() {}

type U struct{}

func (u U) M() {}

func Use(t T) { T.M(t) }
";
    let edges = found(&[GO_MOD, ("app/app.go", app)], "T.M");
    assert_eq!(edges, ["app/app.go:5 exact"]);
}

/// A variable of a function type spells `T` in its name and returns another type.
#[test]
fn the_name_of_a_variable_spells_no_constructor() {
    let app = |decl: &str| {
        format!(
            "package app

type T struct{{ in *T }}

func (t *T) M() {{}}

type B struct{{ in *B }}

func (b *B) M() {{}}

{decl}

func Use() {{
	y, _ := 0, 1
	_ = y
	z := NewT()
	z.M()
	z.in.M()
}}
"
        )
    };
    let variable = app("var NewT = func() *B { return nil }");
    let edges = found(&[GO_MOD, ("app/app.go", &variable)], "z.M");
    assert_eq!(edges, ["app/app.go:9 exact"]);
    let edges = found(&[GO_MOD, ("app/app.go", &variable)], "z.in.M");
    assert_eq!(edges, ["app/app.go:9 exact"]);
    // The result list is not read; the function's name says which type.
    let function = app("func NewT() (t *T) { return nil }");
    let edges = found(&[GO_MOD, ("app/app.go", &function)], "z.M");
    assert_eq!(edges, ["app/app.go:5 exact"]);
}

// ---- A name in two signatures is one type only in one package. ----

const FS: &str = "package fs

type File interface{ Stat() }

type FS interface{ Open(name string) (File, error) }

type Own struct{}

func (o Own) Open(name string) (File, error) { return nil, nil }

func (o Own) Name() string { return \"\" }

type Named interface{ Name() string }

func Read(f FS, n Named) {
	f.Open(\"\")
	n.Name()
}

var _ = Own{}
";

const KINDS_KIT: &str = "package kit

type Info struct{}

func (i *Info) Close() error { return nil }

type Closer interface{ Close() error }

type Wide struct{ Info }
";

const SIZE_LINUX: &str = "package kit

func (i *Info) Size() int { return 1 }
";

const SIZE_OTHER: &str = "//go:build !linux

package kit

func (i *Info) Size() int { return 2 }
";

const DOT: &str = "package dot

import \"example.test/r/kit\"

type Dot struct{ kit.Info }
";

const PLAT_LINUX: &str = "package app

import \"example.test/r/kit\"

type Plat struct{ kit.Info }
";

const PLAT_OTHER: &str = "//go:build !linux

package app

import \"example.test/r/kit\"

type Plat struct{ kit.Info }
";

/// The edges of `nn.<call>()` in a clause that lists `clause`. `kit.Info` alone declares the
/// methods.
fn clause_edges(clause: &str, call: &str) -> Vec<String> {
    let app = format!(
        "package app

import (
	\"os\"

	. \"example.test/r/dot\"
	\"example.test/r/kit\"
)

type Page struct{{ kit.Info }}
type Box[T any] struct{{ kit.Info }}
type Closer interface{{ Close() error }}
type Alias = Closer
type Defined Closer
type Both interface{{ Closer; error }}
type File = os.File
type Same = kit.Info

var _ Dot

func Walk[P Closer](n any) {{
	type Near struct{{ kit.Info }}
	switch nn := n.(type) {{
	case {clause}:
		nn.{call}()
	}}
}}
"
    );
    let files = [
        GO_MOD,
        ("kit/kit.go", KINDS_KIT),
        ("kit/size_linux.go", SIZE_LINUX),
        ("kit/size_other.go", SIZE_OTHER),
        ("dot/dot.go", DOT),
        ("app/plat_linux.go", PLAT_LINUX),
        ("app/plat_other.go", PLAT_OTHER),
        ("app/app.go", &app),
    ];
    found(&files, &format!("nn.{call}"))
}

/// One clause per kind of type that is no struct or defined type of the repository by its own name,
/// and of types that have the method by promotion. Each keeps the whole answer of a name without a
/// type: the one method of the name, as a guess.
#[test]
fn a_clause_of_any_other_type_leaves_the_name_without_one() {
    let kinds = [
        ("an interface", "Closer"),
        ("an alias of an interface", "Alias"),
        ("a type defined by an interface", "Defined"),
        ("an interface with `error` in it", "Both"),
        ("an interface of another package", "kit.Closer"),
        ("a written interface", "interface{ Close() error }"),
        ("a type from outside", "*os.File"),
        ("an alias of a type from outside", "*File"),
        ("a generic type", "*Box[int]"),
        ("a type in parentheses", "(*kit.Info)"),
        ("a pointer to a type in parentheses", "*(kit.Info)"),
        ("a dot-imported type", "*Dot"),
        ("a type of the function", "*Near"),
        ("a type parameter", "P"),
        ("a type per platform", "*Plat"),
        ("an alias of a type of the repository", "*Same"),
        ("a type with a promoted method", "*kit.Wide"),
        ("one with a method promoted from another package", "*Page"),
    ];
    let guess = ["kit/kit.go:5 nameonly"];
    let misses: Vec<_> = kinds
        .into_iter()
        .map(|(kind, clause)| (kind, clause_edges(clause, "Close")))
        .filter(|(_, edges)| *edges != guess)
        .collect();
    assert!(misses.is_empty(), "{misses:#?}");
    assert_eq!(clause_edges("*kit.Info", "Close"), ["kit/kit.go:5 exact"]);
}

/// The edges of `call` in a clause that lists `clause`, beside `decls` and other files.
fn switch_edges(
    import: &str,
    decls: &str,
    clause: &str,
    call: &str,
    others: &[(&str, &str)],
) -> Vec<String> {
    let app = format!(
        "package app

import \"{import}\"

{decls}

func Walk(n any) {{
	switch x := n.(type) {{
	case {clause}:
		{call}()
	}}
}}
"
    );
    let files = [&[GO_MOD, ("app/app.go", &app)], others].concat();
    found(&files, call)
}

/// `File` is `os.File`. The repository has a directory `os` with a `File` of its own.
#[test]
fn a_clause_of_an_alias_of_an_outside_type_takes_no_namesake() {
    let local = "package os\n\ntype File struct{}\n\nfunc (f *File) Close() error { return nil }\n";
    let decls = "type File = os.File\ntype Twice = File";
    for clause in ["*File", "*Twice"] {
        assert_eq!(
            switch_edges(
                "os",
                decls,
                clause,
                "x.Close",
                &[("local/os/file.go", local)]
            ),
            ["local/os/file.go:5 nameonly"]
        );
    }
}

/// `W` has `M` from `dep.Base`, one step away. `Base.M` of its own package is two steps away.
#[test]
fn a_clause_of_a_type_that_embeds_one_of_another_package_keeps_both_guesses() {
    let dep = "package dep\n\ntype Base struct{}\n\nfunc (Base) M() {}\n";
    let base =
        "package app\n\ntype Base struct{}\n\nfunc (Base) M() {}\n\ntype Mid struct{ Base }\n";
    let decls = "type W struct {
	dep.Base
	Mid
}";
    assert_eq!(
        switch_edges(
            "example.test/r/dep",
            decls,
            "W",
            "x.M",
            &[("dep/dep.go", dep), ("app/base.go", base)]
        ),
        ["app/base.go:5 nameonly", "dep/dep.go:5 nameonly"]
    );
}

/// A call through a field of the name keeps its guesses where prism does not follow a step: `M`
/// is promoted, the field is promoted (hugo's `content_map_page_assembler.go`), `Size` is
/// declared once per build, the field's type is generic. A written field whose type declares the
/// method is followed (#1257).
#[test]
fn a_chain_that_starts_at_a_switch_name_keeps_its_guess() {
    let kit = "package kit

type Base struct{}

func (Base) M() {}

type Info struct{}

type Gen[E any] struct{}

func (Gen[E]) Gn() {}
";
    let decls = "type Wrap struct{ kit.Base }

type T struct {
	F    Wrap
	path kit.Base
	info kit.Info
	g    kit.Gen[int]
}

type U struct{ G T }

type P struct{ *T }";
    let others = [
        ("kit/kit.go", kit),
        (
            "kit/size_linux.go",
            "package kit\n\nfunc (Info) Size() {}\n",
        ),
        (
            "kit/size_other.go",
            "//go:build !linux\n\npackage kit\n\nfunc (Info) Size() {}\n",
        ),
    ];
    let m = ["kit/kit.go:5 nameonly"];
    let sizes = [
        "kit/size_linux.go:3 nameonly",
        "kit/size_other.go:5 nameonly",
    ];
    let rows: [(&str, &str, &[&str]); 6] = [
        ("*T", "x.F.M", &m),
        ("*U", "x.G.F.M", &m),
        ("*P", "x.path.M", &m),
        ("*T", "x.path.M", &["kit/kit.go:5 exact"]),
        ("*T", "x.info.Size", &sizes),
        ("*T", "x.g.Gn", &["kit/kit.go:11 nameonly"]),
    ];
    let misses: Vec<_> = rows
        .into_iter()
        .map(|(clause, call, want)| {
            let got = switch_edges("example.test/r/kit", decls, clause, call, &others);
            (clause, call, want, got)
        })
        .filter(|(_, _, want, got)| got != want)
        .collect();
    assert!(misses.is_empty(), "{misses:#?}");
}

/// The type is declared once and its method once per build: which one runs is not known, and both
/// stay, as guesses (`net/interface_bsd.go`).
#[test]
fn a_clause_of_a_type_with_a_method_per_build_keeps_every_one() {
    let guesses = [
        "kit/size_linux.go:3 nameonly",
        "kit/size_other.go:5 nameonly",
    ];
    assert_eq!(clause_edges("*kit.Info", "Size"), guesses);
}

/// `error` has no declaration in the repository, and `Info` implements it.
#[test]
fn a_clause_that_lists_error_gives_no_type() {
    let app = |clause: &str| {
        format!(
            "package app

type Info struct{{}}

func (i *Info) Error() string {{ return \"\" }}

type Fault = error

func Walk(n any) {{
	switch nn := n.(type) {{
	case {clause}:
		_ = nn.Error()
	}}
}}
"
        )
    };
    let edges_of = |clause: &str| found(&[GO_MOD, ("app/app.go", &app(clause))], "nn.Error");
    assert_eq!(edges_of("error"), ["app/app.go:5 nameonly"]);
    assert_eq!(edges_of("Fault"), ["app/app.go:5 nameonly"]);
    assert_eq!(edges_of("*Info"), ["app/app.go:5 exact"]);
}

/// No scope of a file with a syntax error is read, so a `:=` of the same block that assigns the
/// receiver again may restore the edge of a concrete type's own method, and nothing else: `W`
/// has `M` from `A`, and `I` is an interface.
#[test]
fn a_receiver_assigned_again_beside_a_syntax_error_keeps_its_own_method_only() {
    let edges_of = |ty: &str| {
        let app = format!(
            "package app

type A struct{{}}

func (a *A) M() {{}}

type W struct{{ A }}

type I interface{{ M() }}

func reset(x {ty}) ({ty}, error) {{ return x, nil }}

func Run() {{
	x, _ := reset(nil)
	x, err := reset(x)
	x.M()
	_ = err
}}
{BROKEN}"
        );
        found(&[GO_MOD, ("app/app.go", &app)], "x.M")
    };
    assert_eq!(edges_of("*A"), ["app/app.go:5 exact"]);
    assert_eq!(edges_of("*W"), ["app/app.go:5 nameonly"]);
    assert_eq!(edges_of("I"), ["app/app.go:5 nameonly"]);
}

/// `web.Dir.Open` returns `web.File`: it is no `fs.FS`. A generator of another package clause in
/// the directory leaves the names of a signature without their import path.
#[test]
fn a_method_whose_result_is_another_type_of_the_name_is_no_implementer() {
    let web = "package web

type File interface{ Stat() }

type Dir struct{}

func (d Dir) Open(name string) (File, error) { return nil, nil }

func (d Dir) Name() string { return \"\" }

var _ = Dir{}
";
    let generator = "//go:build ignore\n\npackage main\n\nfunc main() {}\n";
    let mut files = vec![
        GO_MOD,
        ("fs/fs.go", FS),
        ("web/web.go", web),
        ("fs/gen.go", generator),
        ("web/gen.go", generator),
    ];
    let implementers = |files: &[(&str, &str)], call: &str| {
        let temp = tempfile::tempdir().unwrap();
        write_files(temp.path(), files);
        edges(&load_graph(temp.path()), "fs/fs.go", call)
    };
    assert_eq!(implementers(&files, "f.Open"), ["fs/fs.go:9 exact"]);
    // No name of the signature is declared twice.
    let named = ["fs/fs.go:11 exact", "web/web.go:9 exact"];
    assert_eq!(implementers(&files, "n.Name"), named);
    files.truncate(3);
    assert_eq!(implementers(&files, "f.Open"), ["fs/fs.go:9 exact"]);
}
