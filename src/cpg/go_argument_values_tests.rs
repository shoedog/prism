//! Each proof and each refusal of a converted Go argument (#1223), alone.
//!
//! A row is one argument of `to(..)`. A refused row also runs with the bare `v` in its place,
//! so that a refusal cannot be vacuous.

use super::{CodePropertyGraph, CpgEdge, CpgNode, VarAccess};
use crate::navigation::NavigationIndex;
use crate::repo_loader::load_repo;
use petgraph::visit::EdgeRef;
use std::path::Path;

/// One edge out of `run`: the read's path, the callee, the parameter, the label.
pub(super) type Bound = (String, String, String, String);

pub(super) fn bound_in(cpg: &CodePropertyGraph) -> Vec<Bound> {
    let mut found: Vec<Bound> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| {
            let CpgEdge::DataFlow(label) = edge.weight() else {
                return None;
            };
            let CpgNode::Variable {
                path,
                access: VarAccess::Use,
                function: from,
                ..
            } = &cpg.graph[edge.source()]
            else {
                return None;
            };
            let CpgNode::Variable {
                path: formal,
                access: VarAccess::Def,
                function: to,
                ..
            } = &cpg.graph[edge.target()]
            else {
                return None;
            };
            (from == "run" && to != "run").then(|| {
                let label = label.doubt_spelling().unwrap_or("exact");
                (
                    path.to_string(),
                    to.clone(),
                    formal.to_string(),
                    label.to_string(),
                )
            })
        })
        .collect();
    found.sort();
    found
}

/// The edges out of `run` of a full load of `files`, `links` being symbolic links to `a.go`.
fn bound(files: &[(&str, &str)], links: &[&str]) -> Vec<Bound> {
    let dir = tempfile::tempdir().unwrap();
    for (path, source) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    for link in links {
        symlink(Path::new("a.go"), &dir.path().join(link));
    }
    let repo = load_repo(dir.path()).unwrap();
    bound_in(NavigationIndex::build(&repo).cpg())
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}
#[cfg(not(unix))]
fn symlink(_target: &Path, _link: &Path) {
    unreachable!("the row is not built on this system")
}

struct Row {
    label: &'static str,
    /// Written between the package clause and the functions.
    imports: &'static str,
    decls: &'static str,
    params: &'static str,
    body: &'static str,
    argument: &'static str,
    others: &'static [(&'static str, &'static str)],
    links: &'static [&'static str],
}

const ROW: Row = Row {
    label: "",
    imports: "",
    decls: "",
    params: "v int",
    body: "",
    argument: "",
    others: &[],
    links: &[],
};

fn run(row: &Row, argument: &str) -> Vec<Bound> {
    let Row {
        imports,
        decls,
        params,
        body,
        others,
        links,
        ..
    } = row;
    let source = format!(
        "package a\n\n{imports}\nfunc to(p any) {{\n\tprintln(p)\n}}\n\n{decls}\n\nfunc run({params}) {{\n\t{body}\n\tto({argument})\n}}\n"
    );
    let mut files = vec![("a.go", source.as_str())];
    files.extend_from_slice(others);
    bound(&files, links)
}

const GO_MOD: (&str, &str) = ("go.mod", "module example.com/a\n\ngo 1.22\n");
const KINDS: (&str, &str) = (
    "kinds/k.go",
    "package kinds\n\ntype ID uint64\n\ntype List []string\n\ntype Block [4]byte\n\ntype Deep Block\n",
);
const IMPORT: &str = "import \"example.com/a/kinds\"\n";

fn proved(label: &'static str, argument: &'static str) -> Row {
    Row {
        label,
        argument,
        ..ROW
    }
}

fn typed(label: &'static str, decls: &'static str, argument: &'static str) -> Row {
    Row {
        label,
        decls,
        argument,
        ..ROW
    }
}

/// The edges of `v` into `to`. A build also binds the package name of `q.f(x)` to the
/// parameter, with or without this change; that edge is not the value's.
fn of_value(edges: Vec<Bound>) -> Vec<Bound> {
    edges
        .into_iter()
        .filter(|edge| edge.0 == "v" && edge.1 == "to")
        .collect()
}

/// The row reaches `p` with the targets and the label of the bare argument.
#[track_caller]
fn check_proved(rows: &[Row]) {
    let mut wrong = Vec::new();
    for row in rows {
        let plain = run(row, "v");
        assert_eq!(
            plain.len(),
            1,
            "{}: the bare argument: {plain:?}",
            row.label
        );
        let got = of_value(run(row, row.argument));
        if got != plain {
            wrong.push(format!("{}: {} gives {got:?}", row.label, row.argument));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The row has no edge, although the bare argument has one.
#[track_caller]
fn check_refused(rows: &[Row]) {
    let mut wrong = Vec::new();
    for row in rows {
        let plain = run(row, "v");
        assert_eq!(
            plain.len(),
            1,
            "{}: the bare argument: {plain:?}",
            row.label
        );
        let got = of_value(run(row, row.argument));
        if !got.is_empty() {
            wrong.push(format!("{}: {} gives {got:?}", row.label, row.argument));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_predeclared_type_name_keeps_the_value() {
    check_proved(&[
        proved("a number", "uint64(v)"),
        proved("byte", "byte(v)"),
        proved("rune", "rune(v)"),
        proved("an interface", "any(v)"),
        proved("error", "error(v)"),
        proved("string", "string(v)"),
        proved("nested", "uint64(int((v)))"),
        proved("parentheses around the name", "((int))(v)"),
        proved("parentheses around all", "(uint64(v))"),
        typed(
            "a method of that name is none of the package",
            "type M struct{}\nfunc (M) int() {}",
            "int(v)",
        ),
        Row {
            others: &[(
                "a_test.go",
                "package a_test\n\nfunc uint64(x int) int { return x }\n",
            )],
            ..proved("the external test package is another one", "uint64(v)")
        },
        Row {
            others: &[("f.go", "//go:build linux\n\npackage a\n\nfunc other() {}\n")],
            ..proved("a constrained file without the name", "uint64(v)")
        },
    ]);
}

#[test]
fn a_predeclared_name_that_the_package_declares_is_refused() {
    check_refused(&[
        Row {
            body: "int := func(x int) int { return x }",
            ..proved("a local function, in parentheses", "(int)(v)")
        },
        Row {
            body: "int := func(x int) int { return x }",
            ..proved("a local function", "int(v)")
        },
        Row {
            params: "v int, string func(int) int",
            ..proved("a parameter", "string(v)")
        },
        typed("a function", "func int(x any) any { return x }", "int(v)"),
        typed(
            "a variable",
            "var int = func(x any) any { return x }",
            "int(v)",
        ),
        typed("a constant", "const int = 1", "int(v)"),
        typed("a type that is an array", "type int [4]byte", "int(v)"),
        Row {
            imports: "import int \"strings\"\n",
            ..proved("an import of this file", "int(v)")
        },
        Row {
            others: &[("b.go", "package a\n\nfunc uint64(x int) int { return x }\n")],
            ..proved("a function of another file", "uint64(v)")
        },
        Row {
            others: &[(
                "f.go",
                "//go:build linux\n\npackage a\n\nfunc uint64(x int) int { return x }\n",
            )],
            ..proved("a function under a constraint", "uint64(v)")
        },
        Row {
            others: &[("f.go", "//go:build linux\n\npackage a\n\nvar uint64 = 1\n")],
            ..proved("a variable under a constraint", "uint64(v)")
        },
        Row {
            others: &[("a_test.go", "package a\n\ntype uint64 = [2]byte\n")],
            ..proved("a type of a test file", "uint64(v)")
        },
        Row {
            others: &[("b.go", "package a\n\nfunc broken( {\n")],
            ..proved("a file with a parse error", "uint64(v)")
        },
        Row {
            others: &[(
                "b.go",
                "package a\n\nfunc other() {}\n\nfunc broken() {\n\tx := \n}\n",
            )],
            ..proved("an error inside a function of a file", "uint64(v)")
        },
        #[cfg(unix)]
        Row {
            links: &["l_test.go"],
            ..proved("a test file that is not read", "uint64(v)")
        },
        #[cfg(unix)]
        Row {
            others: &[("b\\c.go", "package a\n\nfunc other() {}\n")],
            ..proved("a path that is not its own spelling", "uint64(v)")
        },
    ]);
}

#[test]
fn a_written_type_keeps_the_value() {
    check_proved(&[
        proved("slice", "[]byte(v)"),
        proved("slice of arrays", "[][4]byte(v)"),
        proved("map", "map[string]int(v)"),
        proved("channel", "chan int(v)"),
        proved("send channel", "chan<- int(v)"),
        proved("receive channel", "(<-chan int)(v)"),
        proved("function", "(func())(v)"),
        proved("function with a result", "func() int(v)"),
        proved("struct", "struct{}(v)"),
        proved("interface", "interface{}(v)"),
        proved("pointer to a predeclared type", "(*int)(v)"),
        proved("pointer to a pointer", "(**int)(v)"),
        proved("pointer to an array", "(*[4]byte)(v)"),
        proved("pointer to a slice", "(*[]byte)(v)"),
        proved("pointer to a map", "(*map[string]int)(v)"),
        proved("pointer to a channel", "(*chan int)(v)"),
        proved("pointer to a struct", "(*struct{})(v)"),
        proved("pointer to a function type", "(*func())(v)"),
        typed(
            "pointer to a named array",
            "type Block [4]byte",
            "(*Block)(v)",
        ),
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..proved("pointer to an imported array", "(*kinds.Block)(v)")
        },
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..proved("slice of an imported type", "[]kinds.ID(v)")
        },
    ]);
}

#[test]
fn what_is_no_type_for_certain_is_refused() {
    check_refused(&[
        proved("array", "[4]byte(v)"),
        proved("array of no element", "[0]byte(v)"),
        typed("a function", "func conv(x any) any { return x }", "conv(v)"),
        proved("a builtin", "len(v)"),
        proved("new", "new(v)"),
        proved("a name that nothing declares", "Missing(v)"),
        Row {
            body: "conv := func(x int) int { return x }",
            ..proved("a local function", "(conv)(v)")
        },
        // What the grammar reads as a pointer to a generic type is a call through `fs[i]`.
        Row {
            params: "v int, fs []*func(int) int, i int",
            ..proved("a call through an element, by a name", "(*fs[i])(v)")
        },
        Row {
            params: "v int, fs []*func(int) int",
            ..proved("a call through an element, by a number", "(*fs[0])(v)")
        },
        Row {
            params: "v int, p *func(int) int",
            ..proved("a call through a pointer", "(*p)(v)")
        },
        Row {
            params: "v int, fs []func(int) int, i int",
            ..proved("a call of an element", "fs[i](v)")
        },
        // Without parentheses the operator applies to what the conversion gives.
        proved("a dereference of a conversion", "*(*[]int)(v)"),
        proved("a dereference of a written type", "*[]int(v)"),
        proved("a dereference of a generic type", "*Set[int](v)"),
        proved("a receive from a conversion", "<-chan int(v)"),
        typed(
            "a generic function",
            "func id[E any](x E) E { return x }",
            "id[int](v)",
        ),
        typed(
            "a generic type",
            "type Set[E comparable] []E",
            "Set[int](v)",
        ),
        typed(
            "a pointer to a generic type",
            "type Set[E comparable] []E",
            "(*Set[int])(v)",
        ),
    ]);
}

#[test]
fn a_named_type_of_the_repository_keeps_the_value() {
    check_proved(&[
        typed("a number", "type ID uint64", "ID(v)"),
        typed("a struct", "type S struct{ n int }", "S(v)"),
        typed("an alias", "type A = int", "A(v)"),
        typed(
            "a slice through two names",
            "type X Y\ntype Y []int",
            "X(v)",
        ),
        typed("a pointer", "type P *[4]int", "P(v)"),
        typed(
            "a group of declarations",
            "type (\n\t// first\n\tA B\n\tB map[string]int\n)",
            "A(v)",
        ),
        typed(
            "a name that hides a predeclared one",
            "type int uint8",
            "int(v)",
        ),
        Row {
            others: &[("b.go", "package a\n\ntype ID uint64\n")],
            ..proved("of another file", "ID(v)")
        },
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..proved("imported", "kinds.ID(v)")
        },
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..typed(
                "declared from an imported one",
                "type ID kinds.List",
                "ID(v)",
            )
        },
    ]);
}

#[test]
fn a_type_that_may_not_keep_the_value_is_refused() {
    check_refused(&[
        typed("an array", "type B [4]byte", "B(v)"),
        typed("an alias of an array", "type B = [0]byte", "B(v)"),
        typed("two names to an array", "type B [0]byte\ntype E B", "E(v)"),
        typed("a cycle", "type C D\ntype D C", "C(v)"),
        typed(
            "a right side that nothing declares",
            "type M Missing",
            "M(v)",
        ),
        typed("a generic declaration", "type G[E any] []E", "G(v)"),
        typed(
            "from a generic type",
            "type G[E any] []E\ntype H G[int]",
            "H(v)",
        ),
        Row {
            imports: "import \"time\"\n",
            ..proved("of the standard library", "time.Duration(v)")
        },
        Row {
            imports: "import \"time\"\n",
            ..proved(
                "a pointer to one of the standard library",
                "(*time.Duration)(v)",
            )
        },
        Row {
            imports: "import \"time\"\n",
            ..typed(
                "declared from the standard library",
                "type D time.Duration",
                "D(v)",
            )
        },
        Row {
            imports: "import \"C\"\n",
            ..proved("of cgo", "C.int(v)")
        },
        Row {
            imports: "import . \"example.com/a/kinds\"\n",
            others: &[GO_MOD, KINDS],
            ..proved("of a dot import", "ID(v)")
        },
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..proved("an imported array", "kinds.Block(v)")
        },
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..typed(
                "declared from an imported array",
                "type B kinds.Deep",
                "B(v)",
            )
        },
        Row {
            imports: IMPORT,
            others: &[GO_MOD, KINDS],
            ..proved("a name the imported package lacks", "kinds.Missing(v)")
        },
        Row {
            body: "type L int",
            ..proved("declared in the function", "L(v)")
        },
        Row {
            body: "type L int",
            ..proved("a pointer to one declared in the function", "(*L)(v)")
        },
        Row {
            others: &[
                ("f.go", "//go:build linux\n\npackage a\n\ntype K int\n"),
                ("g.go", "//go:build !linux\n\npackage a\n\ntype K int\n"),
            ],
            ..proved("one declaration for each build", "K(v)")
        },
        Row {
            others: &[("f.go", "//go:build linux\n\npackage a\n\ntype K int\n")],
            ..typed("a right side of one build", "type M K", "M(v)")
        },
        Row {
            others: &[("a_test.go", "package a\n\ntype K int\n")],
            ..proved("of a test file, for another caller", "K(v)")
        },
        Row {
            others: &[
                ("_gen.go", "package a\n\ntype K int\n"),
                ("b.go", "package a\n\nfunc K(x int) int { return x }\n"),
            ],
            ..proved("of a file that Go does not read", "K(v)")
        },
    ]);
}

#[test]
fn a_test_file_sees_the_types_of_its_test_files() {
    let callee = "package a\n\nfunc to(p any) {\n\tprintln(p)\n}\n";
    let types = "package a\n\ntype K int\n";
    let caller =
        |argument: &str| format!("package a\n\nfunc run(v int) {{\n\tto({argument})\n}}\n");
    let edges = |argument: &str| {
        let caller = caller(argument);
        bound(
            &[
                ("a.go", callee),
                ("k_test.go", types),
                ("run_test.go", &caller),
            ],
            &[],
        )
    };
    let plain = edges("v");
    assert_eq!(plain.len(), 1, "{plain:?}");
    assert_eq!(edges("K(v)"), plain);
}

#[test]
fn only_a_variable_or_a_field_path_is_a_value() {
    let decls = "type O struct{ n int }";
    check_refused(&[
        proved("arithmetic", "uint64(v + 1)"),
        proved("a literal", "uint64(1)"),
        proved("a call result", "uint64(len(v))"),
        Row {
            params: "v []int",
            ..proved("an element", "uint64(v[0])")
        },
        Row {
            params: "v *int",
            ..proved("a dereference", "uint64(*v)")
        },
        proved("an address", "[]any(&v)"),
        Row {
            imports: "import \"math\"\n",
            ..proved("a name of a package", "uint64(math.MaxInt)")
        },
        Row {
            imports: "import \"math\"\n",
            ..proved("a field of a name of a package", "uint64(math.Pi.x)")
        },
        proved("two arguments", "uint64(v, v)"),
        proved("a spread", "uint64(v...)"),
    ]);
    let field = |argument: &str| {
        run(
            &Row {
                decls,
                params: "o O",
                ..ROW
            },
            argument,
        )
    };
    let plain = field("o.n");
    let paths: Vec<_> = plain.iter().map(|edge| edge.0.as_str()).collect();
    assert_eq!(paths, ["o", "o.n"], "{plain:?}");
    assert_eq!(field("uint64((o).n)"), field("(o).n"));
    assert_eq!(field("uint64(o.n)"), plain);
}

#[test]
fn a_build_without_the_inventory_proves_no_predeclared_name() {
    let source = "package a\n\ntype ID []int\n\nfunc to(p any) {\n\tprintln(p)\n}\n\nfunc run(v int) {\n\tto(uint64(v))\n\tto(ID(v))\n}\n";
    let parsed = crate::ast::ParsedFile::parse("a.go", source, crate::languages::Language::Go);
    let files = std::collections::BTreeMap::from([("a.go".to_string(), parsed.unwrap())]);
    let cpg = CodePropertyGraph::build(&files);
    let second = source.rfind("v))").unwrap();
    let reads: Vec<usize> = cpg
        .graph
        .edge_references()
        .filter(|edge| {
            matches!(&cpg.graph[edge.target()],
                CpgNode::Variable { function, access: VarAccess::Def, .. } if function == "to")
        })
        .filter_map(|edge| match &cpg.graph[edge.source()] {
            CpgNode::Variable { start_byte, .. } => Some(*start_byte),
            _ => None,
        })
        .collect();
    assert_eq!(reads, [second]);
}

/// `run` calls a method: the arguments are bound only when the receiver is a value.
fn method_call(imports: &str, decls: &str, body: &str, call: &str) -> Vec<Bound> {
    let source = format!(
        "package a\n\n{imports}\ntype T struct{{ next *T }}\n\nfunc (t T) take(a, b any) {{\n\tprintln(a, b)\n}}\n\nfunc (t T) three(a, b, c any) {{\n\tprintln(a, b, c)\n}}\n\n{decls}\n\nfunc run(v int, t T, p *T, l []T, x any) {{\n\t{body}\n\t{call}\n}}\n"
    );
    bound(
        &[
            GO_MOD,
            ("a.go", &source),
            (
                "kinds/k.go",
                "package kinds\n\ntype T struct{}\n\nfunc (t T) Take(a, b any) {\n\tprintln(a, b)\n}\n\nvar V T\n\nfunc Make(a, b any) {\n\tprintln(a, b)\n}\n",
            ),
        ],
        &[],
    )
}

fn formals(edges: &[Bound]) -> Vec<(&str, &str)> {
    edges
        .iter()
        .map(|edge| (edge.0.as_str(), edge.2.as_str()))
        .collect()
}

#[test]
fn a_method_of_a_value_takes_its_converted_argument_at_the_written_slot() {
    let imports = "import \"example.com/a/kinds\"\n";
    let decls = "var global T\n\nconst zero Z = 0\n\ntype Z int\n\nfunc (z Z) take(a, b any) {}\n\nfunc mk() T { return T{} }";
    for receiver in [
        "t",
        "(t)",
        "p",
        "(*p)",
        "(&t)",
        "p.next",
        "t.next.next",
        "l[0]",
        "mk()",
        "T{}",
        "T(t)",
        "x.(T)",
        "global",
        "zero",
        "kinds.V",
    ] {
        let method = if receiver.starts_with("kinds") {
            "Take"
        } else {
            "take"
        };
        let plain = method_call(imports, decls, "", &format!("{receiver}.{method}(0, v)"));
        let got = method_call(
            imports,
            decls,
            "",
            &format!("{receiver}.{method}(0, int(v))"),
        );
        assert_eq!(got, plain, "{receiver}");
        // Main resolves no target for some of these receivers; where it does, the slot is the
        // written one.
        if matches!(
            receiver,
            "t" | "p" | "p.next" | "t.next.next" | "x.(T)" | "global"
        ) {
            assert_eq!(formals(&got), [("v", "b")], "{receiver}");
        }
    }
    let function = method_call(imports, "", "", "kinds.Make(0, int(v))");
    assert_eq!(formals(&function), [("v", "b")]);
}

#[test]
fn a_method_expression_takes_no_converted_argument() {
    let imports = "import \"example.com/a/kinds\"\n";
    for (decls, body, call) in [
        ("", "", "T.take(t, int(v), 0)"),
        ("", "", "(T).take(t, int(v), 0)"),
        ("", "", "(*T).take(p, int(v), 0)"),
        ("type A = T", "", "A.take(t, int(v), 0)"),
        ("", "type L = T", "L.take(t, int(v), 0)"),
        ("", "", "kinds.T.Take(kinds.V, int(v), 0)"),
        ("", "", "(*kinds.T).Take(&kinds.V, int(v), 0)"),
    ] {
        let got = method_call(imports, decls, body, call);
        let bare = call.replace("int(v)", "v");
        let plain = method_call(imports, decls, body, &bare);
        // What main binds for the receiver written first stays; nothing comes from `int(v)`.
        let expected: Vec<_> = plain.iter().filter(|edge| edge.0 != "v").cloned().collect();
        assert_eq!(got, expected, "{call}: bare gives {plain:?}");
    }
    // The bare first `v` binds as on main; the converted one gives no edge and no second read.
    let got = method_call(imports, "", "", "T.three(t, v, int(v), 0)");
    assert_eq!(formals(&got), [("t", "a"), ("v", "b")]);
}

/// `T.m[P](t, x)`: Go parses the callee as an index expression, and the receiver is still written
/// first. The grammar does not read a generic method, so the method here is not one.
#[test]
fn an_instantiated_method_expression_takes_no_converted_argument() {
    let decls = "type S struct{}\n\nfunc (s S) other(a, b, c any) {\n\tprintln(a, b, c)\n}";
    let got = method_call("", decls, "", "S.other[int](S{}, v, int(v), 0)");
    assert_eq!(formals(&got), [("v", "b")]);
}

/// In a file with a parse error no name is read: a method or an import takes no converted
/// argument there, a plain function still takes a written type.
#[test]
fn a_file_with_a_parse_error_proves_no_receiver() {
    let broken = "func broken() {\n\tx := \n}";
    let imports = "import \"example.com/a/kinds\"\n";
    for call in ["t.take(0, []int(v))", "kinds.Make(0, []int(v))"] {
        assert_eq!(method_call(imports, broken, "", call), [], "{call}");
    }
    let plain = "package a\n\nfunc to(p any) {\n\tprintln(p)\n}\n\nfunc run(v int) {\n\tto([]int(v))\n}\n\nfunc broken() {\n\tx := \n}\n";
    assert_eq!(formals(&bound(&[("a.go", plain)], &[])), [("v", "p")]);
}

#[test]
fn an_interface_method_gives_an_edge_for_each_implementer() {
    let program = |argument: &str| {
        format!(
            "package a\n\ntype I interface{{ take(p []byte) }}\n\ntype A struct{{}}\n\nfunc (A) take(p []byte) {{\n\tprintln(p)\n}}\n\ntype B struct{{}}\n\nfunc (B) take(q []byte) {{\n\tprintln(q)\n}}\n\nfunc run(i I, v string) {{\n\ti.take({argument})\n}}\n"
        )
    };
    let plain = bound(&[("a.go", &program("v"))], &[]);
    assert_eq!(formals(&plain), [("v", "p"), ("v", "q")]);
    assert_eq!(bound(&[("a.go", &program("[]byte(v)"))], &[]), plain);
}

#[test]
fn a_fixed_parameter_read_again_on_the_line_has_one_edge() {
    let program = |argument: &str| {
        format!(
            "package a\n\nfunc to(a int, p uint64) {{\n\tprintln(a, p)\n}}\n\nfunc run(v int) {{\n\tto(v, {argument})\n}}\n"
        )
    };
    let got = bound(&[("a.go", &program("uint64(v)"))], &[]);
    assert_eq!(formals(&got), [("v", "a"), ("v", "p")]);
    assert_eq!(got, bound(&[("a.go", &program("v"))], &[]));
}

/// Main draws no edge from a variable with the name of the called method, and a conversion
/// around it adds none.
#[test]
fn a_variable_with_the_name_of_the_called_method_gets_no_edge() {
    let program = |argument: &str| {
        format!(
            "package a\n\ntype S struct{{}}\n\nfunc (S) limit(p int) {{\n\tprintln(p)\n}}\n\nfunc run(s S, limit int) {{\n\ts.limit({argument})\n}}\n"
        )
    };
    let plain = bound(&[("a.go", &program("limit"))], &[]);
    let converted = bound(&[("a.go", &program("int(limit)"))], &[]);
    let of_limit = |edges: Vec<Bound>| {
        edges
            .into_iter()
            .filter(|edge| edge.0 == "limit")
            .collect::<Vec<_>>()
    };
    assert_eq!(of_limit(plain), []);
    assert_eq!(of_limit(converted), []);
}

/// The package name of `kinds.ID(v)` is read as an argument on main; the second read of `v` on
/// the line still binds.
#[test]
fn a_second_read_below_an_imported_type_has_its_edge() {
    let source = "package a\n\nimport \"example.com/a/kinds\"\n\nfunc to(a, p any) {\n\tprintln(a, p)\n}\n\nfunc run(v uint64) {\n\tto(v, kinds.ID(v))\n}\n";
    let edges = bound(&[GO_MOD, KINDS, ("a.go", source)], &[]);
    let of_v: Vec<_> = formals(&edges)
        .into_iter()
        .filter(|edge| edge.0 == "v")
        .collect();
    assert_eq!(of_v, [("v", "a"), ("v", "p")]);
}

/// A parameter that is read only through its fields takes a converted argument exactly where it
/// takes the bare one: a whole value, not one that came out of a field.
#[test]
fn a_field_only_parameter_admits_a_converted_argument_as_the_bare_one() {
    let program = |from: &str, argument: &str| {
        format!(
            "package a\n\ntype P struct {{\n\tName string\n\tInner *P\n}}\n\nfunc get(p P) {{\n\tprintln(p.Name)\n}}\n\nfunc run(src P) {{\n\td := {from}\n\tget({argument})\n}}\n"
        )
    };
    let of_d = |from: &str, argument: &str| {
        let edges = bound(&[("a.go", &program(from, argument))], &[]);
        edges
            .into_iter()
            .filter(|edge| edge.0 == "d")
            .collect::<Vec<_>>()
    };
    let whole = of_d("src", "d");
    assert_eq!(formals(&whole), [("d", "p")]);
    assert_eq!(of_d("src", "P(d)"), whole);
    assert_eq!(of_d("*src.Inner", "d"), []);
    assert_eq!(of_d("*src.Inner", "P(d)"), []);
}

#[test]
fn a_function_of_an_aliased_import_takes_its_converted_argument() {
    let imports = "import k \"example.com/a/kinds\"\n";
    let plain = method_call(imports, "", "", "k.Make(0, v)");
    assert_eq!(formals(&plain), [("v", "b")]);
    // `kinds` declares no `ID`; the package name itself binds as on main.
    let unknown = method_call(imports, "", "", "k.Make(0, k.ID(v))");
    assert_eq!(formals(&unknown), [("k", "b")]);
    assert_eq!(method_call(imports, "", "", "k.Make(0, int(v))"), plain);
}

#[test]
fn an_ignored_file_cannot_hide_or_duplicate_a_conversion_type() {
    check_proved(&[
        Row {
            others: &[("_other.go", "package a\n\ntype K [0]byte\n")],
            ..typed("one real K", "type K int", "K(v)")
        },
        Row {
            others: &[("_other.go", "package a\n\ntype int [0]byte\n")],
            ..proved("predeclared int", "int(v)")
        },
    ]);
}

#[test]
fn only_fields_rooted_in_proved_variables_are_converted() {
    for row in [
        Row {
            params: "v *int",
            ..proved("a bare dereference", "int(*v)")
        },
        Row {
            params: "v []int",
            ..proved("a bare element", "int(v[0])")
        },
        Row {
            params: "v any",
            ..proved("a bare assertion", "int(v.(int))")
        },
        typed(
            "a field of a call",
            "func mk() struct{ N int } { return struct{ N int }{} }",
            "int(mk().N)",
        ),
        typed(
            "a method expression",
            "type T int\nfunc (T) method() {}",
            "(func(T))(T.method)",
        ),
        typed(
            "a pointer method expression",
            "type T int\nfunc (*T) method() {}",
            "(func(*T))((*T).method)",
        ),
        Row {
            imports: IMPORT,
            others: &[
                GO_MOD,
                ("kinds/k.go", "package kinds\n\nvar V struct { N int }\n"),
            ],
            ..proved("a qualified variable", "(struct{ N int })(kinds.V)")
        },
        Row {
            imports: IMPORT,
            others: &[
                GO_MOD,
                ("kinds/k.go", "package kinds\n\nvar V struct { N int }\n"),
            ],
            ..proved("a field of a qualified variable", "int(kinds.V.N)")
        },
    ] {
        let got = run(&row, row.argument);
        assert!(got.is_empty(), "{}: {got:?}", row.label);
    }
}

#[test]
fn a_receiver_declared_in_a_sibling_needs_complete_package_facts() {
    const SIBLING: &str =
        "package a\n\ntype T int\n\nfunc (T) M(a, b any) { println(a, b) }\n\nvar X T\n";
    let program =
        |value: &str| format!("package a\n\nfunc run(x int, v string) {{\n\tX.M(x, {value})\n}}\n");
    let plain = program("v");
    let converted = program("[]byte(v)");
    let complete = bound(&[("a.go", &plain), ("b.go", SIBLING)], &[]);
    assert_eq!(formals(&complete), [("v", "b"), ("x", "a")]);
    assert_eq!(
        bound(&[("a.go", &converted), ("b.go", SIBLING)], &[]),
        complete
    );

    let partial = |source: &str| {
        let files = [("a.go", source), ("b.go", SIBLING)]
            .into_iter()
            .map(|(path, source)| {
                (
                    path.to_string(),
                    crate::ast::ParsedFile::parse(path, source, crate::languages::Language::Go)
                        .unwrap(),
                )
            })
            .collect();
        bound_in(&CodePropertyGraph::build(&files))
    };
    let damage = |source: &str| {
        bound(
            &[
                ("a.go", source),
                ("b.go", SIBLING),
                ("c.go", "package a\n\nfunc broken() { x := }\n"),
            ],
            &[],
        )
    };
    let mut differences = Vec::new();
    for (case, plain, converted) in [
        ("partial inventory", partial(&plain), partial(&converted)),
        ("sibling parse error", damage(&plain), damage(&converted)),
    ] {
        let remaining: Vec<_> = plain.iter().filter(|edge| edge.0 != "v").cloned().collect();
        if plain != complete || converted != remaining {
            differences.push(format!("{case}: plain {plain:?}, converted {converted:?}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
