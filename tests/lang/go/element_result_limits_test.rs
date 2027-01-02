//! Which results of Go calls are not read, and why (#1257): type parameters, built-in functions,
//! functions of one build, packages that a review loaded only in part. What is read stands in
//! `element_result_test.rs`; the programs are those of `element_receiver_test.rs`.

use super::call_answers::{answer, reviewed_answer, Program};
use super::element_receiver_test::{answers, write, KEPT, OTHER, OTHER_RUN, Q, SHARED, T_RUN};
use super::promoted_result_test::{all, vetted, Is};
use super::test_support::load_graph;

#[test]
fn a_result_that_the_type_arguments_give_is_not_read() {
    let gen = "package a\n\nimport \"example/q\"\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\n\
               type R interface{ Run() }\n\nfunc all[T R](x T) []T { return []T{x} }\n\n\
               func same[T any](x T) []*q.T { return nil }\n\n\
               type Box[T R] struct{ xs []T }\n\nfunc (b *Box[T]) All() []T { return b.xs }\n\n\
               func (b *Box[T]) Ts() []*q.T { return nil }\n\n\
               func box() *Box[*Other] { return nil }\n\ntype OB = Box[*Other]\n\n\
               func ob() *OB { return nil }\n\nfunc sets() []*q.Set[int] { return nil }\n\n\
               func plain() []*T { return nil }\n";
    answers(
        &[SHARED[0], SHARED[1], ("a/gen.go", gen)],
        &[""],
        &[
            (
                "func A(o *Other) { all(o)[0].Run() }",
                "all(o)[0].Run()",
                KEPT,
            ),
            (
                "func B(o *Other) {\n\txs := all[*Other](o)\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            // These results do not depend on the type arguments.
            ("func C() { same(1)[0].Run() }", "same(1)[0].Run()", T_RUN),
            (
                "func D(b *Box[*Other]) { b.All()[0].Run() }",
                "b.All()[0].Run()",
                KEPT,
            ),
            (
                "func E() { box().All()[0].Run() }",
                "box().All()[0].Run()",
                KEPT,
            ),
            ("func F() { ob().xs[0].Run() }", "ob().xs[0].Run()", KEPT),
            (
                "func G() { ob().Ts()[0].Run() }",
                "ob().Ts()[0].Run()",
                T_RUN,
            ),
            (
                "func H() { sets()[0].Run() }",
                "sets()[0].Run()",
                Is::Direct("Set[K] q/q.go"),
            ),
            (
                "func I[T R](x T) {\n\txs := all(x)\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            // `T` of the declaration is the type of the package, whatever `T` is at the call.
            (
                "func J[T R](x T) { plain()[0].Run() }",
                "plain()[0].Run()",
                Is::Direct("T a/gen.go"),
            ),
            (
                "func K() { plain()[0].Run() }",
                "plain()[0].Run()",
                Is::Direct("T a/gen.go"),
            ),
        ],
    );
}

/// The built-in functions have no declaration, so their results are not read. A function of the
/// package with such a name is one like any other.
#[test]
fn a_function_with_the_name_of_a_builtin_is_read_by_its_declaration() {
    let own = "package a\n\nfunc append(...int) []*Other { return nil }\n\nfunc new(int) *Other { return nil }\n\n\
               func min(...int) *Other { return nil }\n\nfunc max(...int) (*Other, error) { return nil, nil }\n\n\
               func make(int) []*Other { return nil }\n\nfunc copy() []*Other { return nil }\n";
    let calls = "import \"example/q\"\n\nfunc A() { append(1)[0].Run() }\n\nfunc B() { b := new(1); b.Run() }\n\n\
                 func C() { min(1).Run() }\n\nfunc D() { d, _ := max(1); d.Run() }\n\n\
                 func E() { e := make(1); e[0].Run() }\n\nfunc F() { copy()[0].Run() }\n\n\
                 func G(ts []*q.T) { ts[0].Run() }\n";
    let use_go = format!("package a\n\n{calls}");
    let built = vetted(
        &[
            ("q/q.go", Q),
            ("a/other.go", OTHER),
            ("a/own.go", own),
            ("a/use.go", &use_go),
        ],
        &[""],
    );
    all(
        &built,
        &[
            ("a/use.go", "append(1)[0].Run()", OTHER_RUN),
            ("a/use.go", "b.Run()", OTHER_RUN),
            ("a/use.go", "min(1).Run()", OTHER_RUN),
            ("a/use.go", "d.Run()", OTHER_RUN),
            ("a/use.go", "e[0].Run()", OTHER_RUN),
            ("a/use.go", "copy()[0].Run()", OTHER_RUN),
            ("a/use.go", "ts[0].Run()", T_RUN),
        ],
    );
    // The package `a_test` beside it has the built-in ones, and so has a file of `a` beside a
    // package `a_test` that declares them. Neither is read.
    let builtin = "import \"example/q\"\n\nfunc A(ts []*q.T) { append(ts, nil)[0].Run() }\n\n\
                   func B() { b := new(q.T); b.Run() }\n\nfunc C(ts []*q.T) { ts[min(0, 1)].Run() }\n";
    for (use_file, clause, own_file, own_clause) in [
        ("a/use_test.go", "a_test", "a/own.go", "a"),
        ("a/use.go", "a", "a/own_test.go", "a_test"),
    ] {
        let use_go = format!("package {clause}\n\n{builtin}");
        let own_go = format!(
            "package {own_clause}\n\ntype Mine struct{{}}\n\nfunc (*Mine) Run() {{}}\n\n\
             func append(...int) []*Mine {{ return nil }}\n\nfunc new(int) *Mine {{ return nil }}\n"
        );
        let files = [
            ("q/q.go", Q),
            ("a/other.go", OTHER),
            (own_file, &own_go),
            (use_file, &use_go),
        ];
        let built = vetted(&files, &[""]);
        let appended = built.ask(use_file, "append(ts, nil)[0].Run()").0;
        assert!(
            !appended
                .iter()
                .any(|t| t.contains("Mine") && t.ends_with("exact")),
            "{appended:?}"
        );
        let made = built.ask(use_file, "b.Run()").0;
        assert!(
            !made
                .iter()
                .any(|t| t.contains("Mine") && t.ends_with("exact")),
            "{made:?}"
        );
        built.direct(use_file, "ts[min(0, 1)].Run()", "T q/q.go");
    }
}

/// `go run a/tool.go` compiles that file alone, with its own `rows`, but the reader sees two
/// functions from both files and takes neither.
#[test]
fn a_file_that_is_run_alone_beside_the_function_of_the_package() {
    let rows = "package a\n\nfunc rows() []*Other { return nil }\n\nfunc A() { rows()[0].Run() }\n";
    let tool = "//go:build ignore\n\npackage a\n\nimport \"example/q\"\n\n\
                func rows() []*q.T { return nil }\n\nfunc B() { rows()[0].Run() }\n";
    let built = vetted(
        &[
            ("q/q.go", Q),
            ("a/other.go", OTHER),
            ("a/rows.go", rows),
            ("a/tool.go", tool),
        ],
        &[""],
    );
    for file in ["a/rows.go", "a/tool.go"] {
        built.dropped(file, "rows()[0].Run()", "MultiOwnerCollision");
    }
}

/// Under the tag `flip` the function gives another type, or its type is another one.
#[test]
fn a_result_of_one_build_is_refused() {
    let flip = "//go:build flip\n\npackage a\n\nimport \"example/q\"\n\nfunc rows() []*q.T { return nil }\n\n\
                type E = q.T\n\nfunc (*H1) Rows() []*q.T { return nil }\n";
    let flop = "//go:build !flip\n\npackage a\n\nfunc rows() []*Other { return nil }\n\n\
                type E = Other\n\nfunc (*H1) Rows() []*Other { return nil }\n";
    let both = "package a\n\ntype H1 struct{}\n\nfunc es() []*E { return nil }\n\n\
                func os() []*Other { return nil }\n";
    let shared = [
        SHARED[0],
        SHARED[1],
        ("a/flip.go", flip),
        ("a/flop.go", flop),
        ("a/both.go", both),
    ];
    answers(
        &shared,
        &["", "flip"],
        &[
            ("func A() { rows()[0].Run() }", "rows()[0].Run()", KEPT),
            (
                "func B(h *H1) { h.Rows()[0].Run() }",
                "h.Rows()[0].Run()",
                KEPT,
            ),
            ("func C() { es()[0].Run() }", "es()[0].Run()", KEPT),
            ("func D() { os()[0].Run() }", "os()[0].Run()", OTHER_RUN),
        ],
    );
}

/// A review must have read every file of the package of the function, of the type that it gives,
/// and of the struct whose field is copied to a local before an element is taken.
#[test]
fn a_review_of_a_part_of_a_package_leaves_the_result_possible() {
    let use_go = "package a\n\nimport \"example/f\"\n\nfunc A() { f.Rows()[0].Run() }\n\n\
                  func B() { b := f.Hold().L; b[0].Run() }\n\nfunc C() { f.Hold().T.Run() }\n";
    let files = [
        ("q/q.go", Q),
        ("q/more.go", "package q\n"),
        (
            "h/h.go",
            "package h\n\nimport \"example/q\"\n\ntype H struct{ L q.List; T *q.T }\n",
        ),
        ("h/more.go", "package h\n"),
        (
            "f/f.go",
            "package f\n\nimport (\"example/h\"; \"example/q\")\n\nfunc Rows() []*q.T { return nil }\n\n\
             func Hold() *h.H { return nil }\n",
        ),
        ("f/more.go", "package f\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let optional = ["f/more.go", "h/more.go", "q/more.go"];
    let of = |without: &str, call| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "q/q.go", "h/h.go", "f/f.go"];
        reviewed.extend(optional.iter().filter(|file| **file != without));
        let call = ("a/use.go", use_go, call);
        reviewed_answer(root.path(), &reviewed, &optional, call).0
    };
    for (call, needed) in [
        ("f.Rows()[0].Run()", &["f/more.go", "q/more.go"][..]),
        ("b[0].Run()", &optional),
        ("f.Hold().T.Run()", &["f/more.go", "h/more.go"]),
    ] {
        assert_eq!(of("", call), ["T q/q.go exact"], "{call}");
        for without in needed {
            assert_eq!(
                of(without, call),
                ["drop MultiOwnerCollision"],
                "{call} without {without}"
            );
        }
    }
}

/// `u` is a package whose name is `q` too, and only `q.Load` of the file's own import is meant. A
/// function of `export_test.go`, which `a_test` can call, is not read: known limit.
#[test]
fn the_function_is_the_one_of_the_imported_package() {
    let u =
        "package q\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\nfunc Load() []*T { return nil }\n";
    let q_load = "package q\n\nfunc Load() []*T { return nil }\n";
    let use_u = "package a\n\nimport \"example/u\"\n\nfunc A() { q.Load()[0].Run() }\n";
    let use_q = "package a\n\nimport \"example/q\"\n\nfunc B() { q.Load()[0].Run() }\n";
    let export = "package a\n\nimport \"example/q\"\n\nfunc Rows() []*q.T { return nil }\n";
    let test = "package a_test\n\nimport \"example/a\"\n\nfunc C() { a.Rows()[0].Run() }\n";
    let built = vetted(
        &[
            ("q/q.go", Q),
            ("q/load.go", q_load),
            ("u/u.go", u),
            ("a/other.go", OTHER),
            ("a/use_u.go", use_u),
            ("a/use_q.go", use_q),
            ("a/export_test.go", export),
            ("a/use_test.go", test),
        ],
        &[""],
    );
    built.direct("a/use_u.go", "q.Load()[0].Run()", "T u/u.go");
    built.direct("a/use_q.go", "q.Load()[0].Run()", "T q/q.go");
    built.dropped("a/use_test.go", "a.Rows()[0].Run()", "MultiOwnerCollision");
}

/// Two embedded interfaces give the method: Go allows it when they agree. A method of a struct
/// that stands in one build only is refused.
#[test]
fn a_method_needs_one_declaration() {
    let types = "package a\n\nimport \"example/q\"\n\ntype L1 interface{ All() []*q.T }\n\n\
                 type L2 interface{ All() []*q.T }\n\ntype Both interface {\n\tL1\n\tL2\n}\n\n\
                 type Base struct{}\n\nfunc (Base) All() []*q.T { return nil }\n\n\
                 type Top struct{ Base }\n";
    let tagged = "//go:build flip\n\npackage a\n\nfunc (Top) All() []*Other { return nil }\n";
    let shared = [
        SHARED[0],
        SHARED[1],
        ("a/types.go", types),
        ("a/flip.go", tagged),
    ];
    answers(
        &shared,
        &["", "flip"],
        &[
            (
                "func A(l L1) { l.All()[0].Run() }",
                "l.All()[0].Run()",
                T_RUN,
            ),
            (
                "func B(b Both) { b.All()[0].Run() }",
                "b.All()[0].Run()",
                KEPT,
            ),
            (
                "func C(t Top) { t.All()[0].Run() }",
                "t.All()[0].Run()",
                KEPT,
            ),
            (
                "func D(b Base) { b.All()[0].Run() }",
                "b.All()[0].Run()",
                T_RUN,
            ),
        ],
    );
}

/// Without `x/more.go` it looks as if `Top` had the `All` and `One` of its embed.
#[test]
fn a_promoted_method_needs_every_file_of_the_receivers_package() {
    let use_go = "package a\n\nimport \"example/x\"\n\nfunc A(t x.Top) { t.All()[0].Run() }\n\n\
                  func B(t x.Top) { t.One().Run() }\n";
    let y = "package y\n\nimport \"example/q\"\n\ntype Base struct{}\n\n\
             func (Base) All() []*q.T { return nil }\n\nfunc (Base) One() *q.T { return nil }\n";
    let x = "package x\n\nimport \"example/y\"\n\ntype Top struct{ y.Base }\n\n\
             type Other struct{}\n\nfunc (*Other) Run() {}\n";
    let more = "package x\n\nfunc (Top) All() []*Other { return nil }\n\n\
                func (Top) One() *Other { return nil }\n";
    let files = [
        ("q/q.go", Q),
        ("y/y.go", y),
        ("x/x.go", x),
        ("x/more.go", more),
        ("a/use.go", use_go),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let of = |reviewed: &[&str], call| {
        let call = ("a/use.go", use_go, call);
        reviewed_answer(root.path(), reviewed, &["x/more.go"], call).0
    };
    for call in ["t.All()[0].Run()", "t.One().Run()"] {
        let part = ["a/use.go", "q/q.go", "y/y.go", "x/x.go"];
        assert_eq!(of(&part, call), ["drop MultiOwnerCollision"], "{call}");
        let whole = ["a/use.go", "q/q.go", "y/y.go", "x/x.go", "x/more.go"];
        assert_eq!(of(&whole, call), ["Other x/x.go exact"], "{call}");
    }
}

#[track_caller]
fn no_certain_boundary_targets(built: &Program, calls: &[&str]) {
    let mut certain = Vec::new();
    for call in calls {
        let (targets, _) = built.ask("main.go", call);
        certain.extend(
            targets
                .into_iter()
                .filter(|target| target.ends_with(" exact"))
                .map(|target| format!("{call}: {target}")),
        );
    }
    assert!(certain.is_empty(), "{}", certain.join("\n"));
}

#[test]
fn result_boundary_disagreement_cannot_erase_callee_shadowing() {
    let source = r#"package main

type Wrong struct{}
func (Wrong) Run(string) {}
type Right struct{}
func (Right) Run(string) {}

func load() []Wrong { return nil }
func rightLoad() []Right { return nil }

func use(load func() []Right) {
    text := "value"
    load()[0].Run(text)
}
func main() {
    use(rightLoad)
    rightLoad()[0].Run("declared")
}

type Holder struct {
    Callback func() /*
    */ Right
}
"#;
    let call = "load()[0].Run(text)";
    let control = source.replace("/*\n    */", ";");
    let built = vetted(&[("main.go", &control)], &[""]);
    built.direct(
        "main.go",
        "rightLoad()[0].Run(\"declared\")",
        "Right main.go",
    );
    built.direct("main.go", call, "Right main.go");
    no_certain_boundary_targets(&vetted(&[("main.go", source)], &[""]), &[call]);
}

#[test]
fn result_boundary_disagreement_in_a_sibling_hides_struct_embeds() {
    let declarations = r#"package main

type Right struct{}
func (Right) Run(string) {}
type Wrong struct{}
func (Wrong) Run(string) {}

func (Right) Rows() []Right { return nil }
type Deep struct{}
func (Deep) Rows() []Wrong { return nil }
type Middle struct{ Deep }

type H struct {
    Callback func() /*
    */ Right
    Middle
}
type Outer struct{ Right Wrong }
type S struct {
    Callback func() /*
    */ Right
    Outer
}
func host() H { return H{} }
func holder() S { return S{} }
"#;
    let caller = r#"package main

func main() {
    host().Rows()[0].Run("method")
    holder().Right.Run("field")
}
"#;
    let calls = [
        "host().Rows()[0].Run(\"method\")",
        "holder().Right.Run(\"field\")",
    ];
    let control = declarations.replace("/*\n    */", ";");
    let built = vetted(&[("main.go", caller), ("decl.go", &control)], &[""]);
    for call in calls {
        built.direct("main.go", call, "Right decl.go");
    }
    let built = vetted(&[("main.go", caller), ("decl.go", declarations)], &[""]);
    no_certain_boundary_targets(&built, &calls);
}

#[test]
fn result_boundary_disagreement_in_a_sibling_hides_interface_embeds() {
    let declarations = r#"package main

type Requirement interface{ Extra() }
type Runner interface {
    Marker() /*
    */ Requirement
    Send(string)
}
type Right struct{}
func (Right) Marker() {}
func (Right) Extra() {}
func (Right) Send(string) {}
type Wrong struct{}
func (Wrong) Marker() Requirement { return nil }
func (Wrong) Send(string) {}
func load() Runner { return Right{} }
"#;
    let caller = "package main\n\nfunc main() { load().Send(\"value\") }\n";
    let call = "load().Send(\"value\")";
    let control = declarations.replace("/*\n    */", ";");
    let built = vetted(&[("main.go", caller), ("iface.go", &control)], &[""]);
    built.certain("main.go", call, &["Right iface.go"]);
    let built = vetted(&[("main.go", caller), ("iface.go", declarations)], &[""]);
    no_certain_boundary_targets(&built, &[call]);
}

fn replacement_call_targets(in_workspace: bool) -> Vec<String> {
    let root = tempfile::tempdir().unwrap();
    let caller = "package main\nimport \"example.test/dep\"\n\
                  func main() { _ = real.Keep; dep.Load()[0].Run() }\n";
    let go_mod = "module example.test/app\n\ngo 1.23\n\nrequire example.test/dep v0.0.0\n";
    let replace = "replace example.test/dep => ./fork\n";
    let mut manifest = go_mod.to_owned();
    if in_workspace {
        std::fs::write(
            root.path().join("go.work"),
            format!("go 1.23\n\nuse .\n\n{replace}"),
        )
        .unwrap();
    } else {
        manifest.push_str(replace);
    }
    write(root.path(), &manifest, &[
        ("main.go", caller),
        ("decl.go", "package main\ntype Right struct{}\nfunc (Right) Run() {}\n\
                     type Client struct{}\nfunc (Client) Load() []Right { return nil }\nvar dep Client\n"),
        ("fork/go.mod", "module example.test/fork\n\ngo 1.23\n"),
        ("fork/fork.go", "package real\nconst Keep = 0\ntype Wrong struct{}\n\
                          func (Wrong) Run() {}\nfunc Load() []Wrong { return nil }\n"),
    ]);
    let graph = load_graph(root.path());
    answer(&graph, caller, "main.go", "dep.Load()[0].Run()").0
}

#[test]
fn result_qualifier_requires_proof_with_module_replace() {
    assert_eq!(
        replacement_call_targets(false),
        ["drop MultiOwnerCollision"]
    );
}

#[test]
fn result_qualifier_requires_proof_with_workspace_replace() {
    assert_eq!(replacement_call_targets(true), ["drop MultiOwnerCollision"]);
}

/// `import "example.test/url"` binds the name of the package, `urlutil`, and not `url`.
#[test]
fn a_replaced_package_is_not_named_by_its_path() {
    let main = |fork: &str| {
        format!(
            "package main\n\nimport (\n\t\"net/url\"\n\n\t{fork}\"example.test/url\"\n)\n\n\
             type URLs []*url.URL\ntype Query struct{{}}\n\n\
             func load() []*url.URL {{ _ = urlutil.Host; return nil }}\n\
             func loadOne() *url.URL {{ return nil }}\n\
             func loadNamed() URLs {{ return nil }}\n\
             func (Query) Load() []*url.URL {{ return nil }}\n\
             func loadFork() []*urlutil.URL {{ return nil }}\n\n\
             func run(q Query) {{\n\tload()[0].String()\n\tloadOne().String()\n\
             \tloadNamed()[0].String()\n\tq.Load()[0].String()\n\
             \tu := loadOne()\n\tu.String()\n\tloadFork()[0].String()\n}}\n"
        )
    };
    let calls = [
        "load()[0].String()",
        "loadOne().String()",
        "loadNamed()[0].String()",
        "q.Load()[0].String()",
        "u.String()",
    ];
    for fork in ["", "urlutil "] {
        let root = tempfile::tempdir().unwrap();
        let caller = main(fork);
        let manifest = "module example.test/app\n\ngo 1.23\n\n\
                        require example.test/url v0.0.0\nreplace example.test/url => ./fork\n";
        write(
            root.path(),
            manifest,
            &[
                ("main.go", &caller),
                ("fork/go.mod", "module example.test/fork\n\ngo 1.23\n"),
                (
                    "fork/fork.go",
                    "package urlutil\n\nconst Host = 1\n\ntype URL struct{}\n\n\
                     func (*URL) String() string { return \"\" }\n",
                ),
            ],
        );
        let graph = load_graph(root.path());
        let certain: Vec<_> = calls
            .iter()
            .filter(|call| {
                let targets = answer(&graph, &caller, "main.go", call).0;
                targets.iter().any(|target| target.ends_with(" exact"))
            })
            .collect();
        assert!(certain.is_empty(), "import {fork}: {certain:?}");
        if !fork.is_empty() {
            let targets = answer(&graph, &caller, "main.go", "loadFork()[0].String()").0;
            assert_eq!(targets, ["URL fork/fork.go exact"]);
        }
    }
}

/// The same for a call whose result goes through a local.
#[test]
fn a_local_result_of_a_replaced_package_is_not_read_by_its_path() {
    let root = tempfile::tempdir().unwrap();
    let caller = "package main\n\nimport \"example.test/dep\"\n\n\
                  func main() {\n\t_ = real.Keep\n\tv := dep.Load()\n\tv.Run()\n}\n";
    let manifest = "module example.test/app\n\ngo 1.23\n\n\
                    require example.test/dep v0.0.0\nreplace example.test/dep => ./fork\n";
    write(root.path(), manifest, &[
        ("main.go", caller),
        ("decl.go", "package main\n\ntype Right struct{}\n\nfunc (Right) Run() {}\n\n\
                     type Client struct{}\n\nfunc (Client) Load() Right { return Right{} }\n\nvar dep Client\n"),
        ("fork/go.mod", "module example.test/fork\n\ngo 1.23\n"),
        ("fork/fork.go", "package real\n\nconst Keep = 0\n\ntype Wrong struct{}\n\n\
                          func (Wrong) Run() {}\n\nfunc Load() Wrong { return Wrong{} }\n"),
    ]);
    let graph = load_graph(root.path());
    assert_eq!(
        answer(&graph, caller, "main.go", "v.Run()").0,
        ["drop ExternalReceiver"]
    );
}

/// `dep` is the alias of another import than the one whose path ends in `dep`.
#[test]
fn an_alias_belongs_to_its_own_import() {
    let manifest = "module example.test/app\n\ngo 1.23\n\n\
                    require (\n\texample.test/dep v0.0.0\n\texample.test/first v0.0.0\n)\n\n\
                    replace (\n\texample.test/dep => ./wrong\n\texample.test/first => ./right\n)\n";
    let package = |clause: &str| {
        format!(
            "package {clause}\n\nconst Keep = 0\n\ntype T struct{{}}\n\nfunc (T) Run() {{}}\n\n\
             func Load() T {{ return T{{}} }}\n"
        )
    };
    let (right, wrong) = (package("one"), package("other"));
    let run = |imports: &str| {
        let root = tempfile::tempdir().unwrap();
        let caller = format!(
            "package main\n\nimport (\n{imports})\n\nfunc get() dep.T {{ _ = other.Keep; return dep.T{{}} }}\n\n\
             func main() {{\n\tget().Run()\n\tv := dep.Load()\n\tv.Run()\n}}\n"
        );
        write(
            root.path(),
            manifest,
            &[
                ("main.go", &caller),
                ("right/go.mod", "module example.test/right\n\ngo 1.23\n"),
                ("right/right.go", &right),
                ("wrong/go.mod", "module example.test/wrong\n\ngo 1.23\n"),
                ("wrong/wrong.go", &wrong),
            ],
        );
        let graph = load_graph(root.path());
        ["get().Run()", "v.Run()"].map(|call| answer(&graph, &caller, "main.go", call).0)
    };
    let certain = |targets: &[String]| targets.iter().any(|t| t.ends_with(" exact"));
    for imports in [
        "\tdep \"example.test/first\"\n\t\"example.test/dep\"\n",
        "\tdep `example.test/first`\n\t\"example.test/dep\"\n",
        "\t\"example.test/dep\"\n\tdep `example.test/first`\n",
    ] {
        let found = run(imports);
        assert!(!found.iter().any(|t| certain(t)), "{imports}: {found:?}");
    }
    // The alias is neither the name of its package nor the end of its path.
    let found = run("\t\"example.test/dep\"\n\tdep \"example.test/first\"\n");
    for targets in found {
        assert_eq!(targets, ["T right/right.go exact"]);
    }
}

fn unread_dot_import_caller(tail: &str) -> Program {
    let caller = format!(
        "package main\nimport . \"example/inner\"\n\
                          type Right struct{{}}\nfunc (Right) Run() {{}}\n\
                          func right() []Right {{ return nil }}\n\
                          func use(Load func() []Right) {{ Load()[0].Run() }}\n\
                          func main() {{ use(right); _ = Load() }}\n{tail}"
    );
    let provider = "package inner\ntype Wrong struct{}\nfunc (Wrong) Run() {}\n\
                    func Load() []Wrong { return nil }\n";
    vetted(&[("main.go", &caller), ("inner/inner.go", provider)], &[""])
}

#[test]
fn result_bare_name_requires_binding_in_a_parse_error_file() {
    unread_dot_import_caller("var (unused = 1)\n").possible(
        "main.go",
        "Load()[0].Run()",
        &["Right main.go"],
    );
}

#[test]
fn result_bare_name_requires_binding_in_a_boundary_disagreement_file() {
    unread_dot_import_caller("type Holder struct {\n    Callback func() /*\n    */ Right\n}\n")
        .possible("main.go", "Load()[0].Run()", &["Right main.go"]);
}

#[test]
fn result_function_requires_an_identifier_node() {
    let caller = "package main\ntype Right struct{}\nfunc (Right) Run() {}\n\
                  type Wrong struct{}\nfunc (Wrong) Run() {}\n\
                  func nil() []Wrong { return []Wrong{} }\n\
                  func true() []Wrong { return []Wrong{} }\n\
                  func false() []Wrong { return []Wrong{} }\n\
                  func iota() []Wrong { return []Wrong{} }\n\
                  func invoke(nil, true, false, iota func() []Right) {\n\
                      nil()[0].Run()\ntrue()[0].Run()\nfalse()[0].Run()\niota()[0].Run()\n}\n\
                  func main() {}\n";
    let built = vetted(&[("main.go", caller)], &[""]);
    let targets = ["nil", "true", "false", "iota"]
        .map(|name| built.ask("main.go", &format!("{name}()[0].Run()")).0);
    assert_eq!(targets, [["drop MultiOwnerCollision"]; 4]);
}

#[test]
fn result_import_ignores_boundary_disagreement_in_documentation() {
    let built = vetted(
        &[
            (
                "main.go",
                "package main\nimport \"example/inner\"\nfunc main() { inner.Load().Run() }\n",
            ),
            (
                "inner/inner.go",
                "package inner\ntype T struct{}\nfunc (T) Run() {}\nfunc Load() T { return T{} }\n",
            ),
            (
                "inner/doc.go",
                "package documentation\ntype Right struct{}\n\
                          type Holder struct {\n    Callback func() /*\n    */ Right\n}\n",
            ),
        ],
        &[""],
    );
    assert_eq!(
        built.ask("main.go", "inner.Load()").0,
        ["? inner/inner.go exact"]
    );
    built.direct("main.go", "inner.Load().Run()", "T inner/inner.go");
}
