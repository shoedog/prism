//! Which values are no instance of a generic type, or not read as one, and why (#1257). What is read
//! stands in `generic_value_test.rs`, whose programs these are.

use super::call_answers::{answer, program, reviewed_answer};
use super::element_receiver_test::{answers, write, KEPT, OTHER, OTHER_RUN};
use super::generic_type_test::WITH_G;
use super::promoted_result_test::{all, vetted, Is};
use super::test_support::load_graph;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use std::sync::Arc;

const GONE: Is = Is::Dropped("ExternalReceiver");

/// `T` is the type parameter of these functions and methods, and a type of package `q` with `Run`.
#[test]
fn control_a_result_that_the_type_arguments_give_is_not_read() {
    answers(
        WITH_G,
        &[""],
        &[
            (
                "func A(o *Other) { q.Keep(o).Run() }",
                "q.Keep(o).Run()",
                KEPT,
            ),
            (
                "func B(o *Other) { q.Keep[*Other](o).Run() }",
                "q.Keep[*Other](o).Run()",
                KEPT,
            ),
            (
                "func C(b *q.Box[*Other]) { b.Get().Run() }",
                "b.Get().Run()",
                KEPT,
            ),
            (
                "func D(b *q.Box[*Other]) { b.All()[0].Run() }",
                "b.All()[0].Run()",
                KEPT,
            ),
            (
                "func E(b *q.Box[Other]) { b.Ptr().Run() }",
                "b.Ptr().Run()",
                KEPT,
            ),
            (
                "func F(b *q.Box[*Other]) {\n\to := b.Same().Get()\n\to.Run()\n}",
                "o.Run()",
                GONE,
            ),
            (
                "func G() {\n\to := (&q.Box[*Other]{}).Val\n\to.Run()\n}",
                "o.Run()",
                KEPT,
            ),
        ],
    );
}

/// `set` and `made` are a generic type and a generic function of the package. A nearer name of a
/// value makes `set[k](1)` a call of an element, in both ways to parse the brackets.
#[test]
fn control_a_nearer_value_is_no_instance() {
    let own = "package a\n\ntype set[E any] struct{ v E }\n\nfunc (*set[E]) Run() {}\n\n\
        type rows[E any] []E\n\nfunc (rows[E]) Run() {}\n\n\
        func made[E any](v E) *set[E] { return nil }\n\n\
        func none[E any]() *set[E] { return nil }\n\ntype fn = func(int) *Other\n\n\
        type fn0 = func() *Other\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(rows []fn, k int) { rows[k](1).Run() }", "rows[k](1).Run()", KEPT),
            ("func B(made []fn, k int) { made[k](1).Run() }", "made[k](1).Run()", KEPT),
            ("func C(made []fn, k int) {\n\to := made[k](1)\n\to.Run()\n}", "o.Run()", KEPT),
            ("func D(none []fn0, k int) { none[k]().Run() }", "none[k]().Run()", OTHER_RUN),
            ("func E(none []fn0) { none[0]().Run() }", "none[0]().Run()", OTHER_RUN),
            ("func F(made func(int) *Other) { made(1).Run() }", "made(1).Run()", OTHER_RUN),
            ("func G() {\n\tmade := []fn{nil}\n\tk := 0\n\tmade[k](1).Run()\n}", "made[k](1).Run()", KEPT),
            // A package variable is no function.
            ("var fns []fn\n\nfunc H(k int) { fns[k](1).Run() }", "fns[k](1).Run()", KEPT),
            // `q` is a value here.
            ("func I(_ *q.T, q struct{ BoxOf []fn }, k int) { q.BoxOf[k](1).Run() }", "q.BoxOf[k](1).Run()", KEPT),
            // A conversion of a value of a type parameter, and a literal of a local type.
            (
                "func J[set interface{ *Other }](o *Other) {\n\ts := set(o)\n\t(*Other)(s).Run()\n}",
                "(*Other)(s).Run()",
                OTHER_RUN,
            ),
            (
                "func K() {\n\ttype set struct{ Other }\n\ts := &set{}\n\ts.Run()\n}",
                "s.Run()",
                GONE,
            ),
        ],
    );
}

/// `new` of the caller's function is any function. Go 1.26 also takes a value, whose type `new`
/// then gives, so neither the name before the brackets nor one between them may be a value.
#[test]
fn new_of_a_value_is_no_instance() {
    let own =
        "package a\n\ntype set[E any] struct{ v E }\n\nfunc (*set[E]) Run() {}\n\ntype K int\n\nconst N = 0\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            (
                "func A(o *Other) {\n\tset := []int{0}\n\tnew := func(int) *Other { return o }\n\tnew(set[0]).Run()\n}",
                "new(set[0]).Run()",
                OTHER_RUN,
            ),
            (
                "func B(o *Other, set map[int]int, K int) {\n\tnew := func(int) *Other { return o }\n\tnew(set[K]).Run()\n}",
                "new(set[K]).Run()",
                OTHER_RUN,
            ),
        ],
    );
    for (line, certain) in [
        (
            "func C(set map[int]Other, K int) { new(set[K]).Run() }",
            false,
        ),
        ("func D(set []Other) { new(set[0]).Run() }", false),
        ("func I(set []Other) { new(set[N]).Run() }", false),
        ("func E(K int) { new(set[K]).Run() }", false),
        ("func F(K int) { new(sets[K]).Run() }", false),
        ("func G() { new(set[K]).Run() }", true),
        ("func H() { new(set[*K]).Run() }", true),
    ] {
        let one = format!("package a\n\nvar sets map[int]Other\n\n{line}\n");
        let call = &line[line.find("new(").unwrap()..line.len() - 2];
        let files = [("a/other.go", OTHER), ("a/own.go", own), ("a/use.go", &one)];
        let got = program(&files).ask("a/use.go", call).0;
        assert_eq!(got == ["set[E] a/own.go exact"], certain, "{line} {got:?}");
    }
}

/// A function `new` of the package, in any of its builds, is not the built-in one.
#[test]
fn new_of_the_package_is_not_the_builtin() {
    let own = "package a\n\ntype set[E any] struct{ v E }\n\nfunc (*set[E]) Run() {}\n";
    let new = "package a\n\nfunc new(int) *Other { return nil }\n";
    let tagged = format!("//go:build special\n\n{new}");
    let use_go = "package a\n\nfunc A() { new(set[int]).Run() }\n";
    let another = tagged.replace("special", "other");
    let none = "package a\n";
    for (new, more, certain) in [
        (new, none, false),
        (tagged.as_str(), none, false),
        (tagged.as_str(), another.as_str(), false),
        (none, none, true),
    ] {
        let files = [
            ("a/other.go", OTHER),
            ("a/own.go", own),
            ("a/new.go", new),
            ("a/more.go", more),
            ("a/use.go", use_go),
        ];
        let got = program(&files).ask("a/use.go", "new(set[int]).Run()").0;
        assert_eq!(got == ["set[E] a/own.go exact"], certain, "{new} {got:?}");
    }
}

/// The call, the method that is handed on and the taint walk say the same: a hidden `new` leads
/// nowhere, the built-in one into `Mark` of `G`.
#[test]
fn a_hidden_new_leads_to_no_method_of_the_generic_type() {
    let source = |hide: &str, given: &str| {
        format!(
            "package a\n\ntype Local struct{{}}\n\nfunc (*Local) Mark(s string) {{}}\n\n\
             func use(...any) {{}}\n\nfunc f() {{\n\tx := \"tainted\"\n{hide}\
             \tnew({given}).Mark(x)\n\tuse(new({given}).Mark)\n}}\n"
        )
    };
    let g = "package a\n\ntype G[E any] struct{ v E }\n\nfunc (*G[E]) Mark(s string) {\n\tprintln(s)\n}\n";
    let hidden = "\tG := []int{0}\n\tint := 0\n\tnew := func(i any) *Local { return nil }\n";
    for (hide, given, reaches) in [
        ("", "G[int]", true),
        (hidden, "G[int]", false),
        (hidden, "G[0]", false),
    ] {
        let source = source(hide, given);
        let root = tempfile::tempdir().unwrap();
        write(
            root.path(),
            "module example\n\ngo 1.22\n",
            &[("a/a.go", &source), ("a/g.go", g)],
        );
        let graph = load_graph(root.path());
        let targets = answer(&graph, &source, "a/a.go", &format!("new({given}).Mark(x)")).0;
        assert_eq!(targets == ["G[E] a/g.go exact"], reaches, "{targets:?}");
        let mut rows = graph.go_registrations.iter();
        let handed = rows.any(|row| row.target.file == "a/g.go" && row.enclosing.name == "f");
        assert_eq!(handed, reaches, "handed on");
        let repo = Arc::new(prism::repo_loader::load_repo(root.path()).unwrap());
        let index = Arc::new(NavigationIndex::build(&repo));
        let session = NavigationSession { repo, index };
        let seed = SeedSpec::Loc {
            file: "a/a.go".to_string(),
            line: source[..source.find("x := ").unwrap()].lines().count(),
        };
        let walk = taint_reaches(&session, &[seed], None).unwrap();
        let mut items = walk.items.iter();
        let reached = items.any(|item| item.location.file == "a/g.go");
        assert_eq!(reached, reaches, "walk");
    }
}

/// The methods of `gen` are missing among the implementers of `face`, whatever its name.
#[test]
fn control_an_interface_that_a_generic_step_gives_is_left_open() {
    for other in [
        "",
        "type name = face",
        "type name = second\n\ntype second = face",
    ] {
        an_interface_is_left_open(other);
    }
}

fn an_interface_is_left_open(other: &str) {
    let named = |text: &str| match other {
        "" => text.to_string(),
        _ => format!(
            "{}\n\n{other}\n",
            text.replace("f face", "f name")
                .replace(") face {", ") name {")
                .replace("[]face", "[]name")
        ),
    };
    let own = "package a\n\ntype face interface{ Face() }\n\ntype plain struct{}\n\n\
        func (plain) Face() {}\n\ntype gen[E any] struct{ f face }\n\nfunc (gen[E]) Face() {}\n\n\
        func (g gen[K]) face() face { return g }\n\nvar held gen[int]\n\n\
        func last[E any]() face { return gen[E]{} }\n\n\
        func all[E any]() []face { return nil }\n";
    let own = named(own);
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own.as_str())];
    answers(
        &shared,
        &[""],
        &[
            (
                "func A() { last[int]().Face() }",
                "last[int]().Face()",
                KEPT,
            ),
            (
                "func B(g gen[int]) { g.face().Face() }",
                "g.face().Face()",
                KEPT,
            ),
            (
                "func C() { all[int]()[0].Face() }",
                "all[int]()[0].Face()",
                KEPT,
            ),
            ("func D() { held.f.Face() }", "held.f.Face()", GONE),
            (
                "func E() {\n\tg := gen[int]{}\n\tg.f.Face()\n}",
                "g.f.Face()",
                GONE,
            ),
        ],
    );
}

/// Known limit: these ways to an instance are not read.
#[test]
fn control_other_values_keep_their_answers() {
    let own = "package a\n\nimport \"example/q\"\n\ntype emb struct{ *q.Box[int] }\n\n\
        func seq(func(*q.Box[int]) bool) {}\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            (
                "func A(v any) { v.(*q.Box[int]).Run() }",
                "v.(*q.Box[int]).Run()",
                GONE,
            ),
            (
                "func B(f func() *q.Box[int]) { f().Run() }",
                "f().Run()",
                Is::Direct("Box[E] q/g.go"),
            ),
            (
                "func C() {\n\tf := q.NewBox[int]\n\tf().Run()\n}",
                "f().Run()",
                KEPT,
            ),
            (
                "func D(c chan *q.Box[int]) { (<-c).Run() }",
                "(<-c).Run()",
                KEPT,
            ),
            (
                "func E(b *q.Box[int]) { (*q.Box[int])(b).Run() }",
                "(*q.Box[int])(b).Run()",
                KEPT,
            ),
            (
                "func F() { q.Keep(&q.Box[int]{}).Run() }",
                "q.Keep(&q.Box[int]{}).Run()",
                KEPT,
            ),
            (
                "func G(o *Other) {\n\tq.NewBox[int]()\n\to.Run()\n}",
                "o.Run()",
                OTHER_RUN,
            ),
        ],
    );
}

/// The function, or the method that gives the result, is another one in another build.
#[test]
fn every_build_of_the_caller_has_the_same_result() {
    let linux = "//go:build linux\n\npackage v\n\n";
    let rest = "//go:build !linux\n\npackage v\n\n";
    let any = "package v\n\ntype Any[E any] struct{}\n\nfunc (Any[X]) Run() {}\n\n\
        type One[E any] struct{}\n\nfunc (One[E]) Run() {}\n\nfunc All[E any]() Any[E] { return Any[E]{} }\n";
    let first = "func Get[E any]() Any[E] { return Any[E]{} }\n\n\
        func (Any[E]) Next() Any[E] { return Any[E]{} }\n\nvar Var = All[int]()\n";
    let second = "func Get[E any]() One[E] { return One[E]{} }\n\n\
        func (Any[E]) Next() One[E] { return One[E]{} }\n\nvar Var = Get[int]()\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.Get[int]().Run() }\n\n\
        func B(a v.Any[int]) { a.Next().Run() }\n\nfunc C() { v.Var.Run() }\n\n\
        func D() { v.All[int]().Run() }\n";
    let (first, second) = (format!("{linux}{first}"), format!("{rest}{second}"));
    let mut files = WITH_G.to_vec();
    files.extend([
        ("v/any.go", any),
        ("v/a_linux.go", first.as_str()),
        ("v/a_rest.go", second.as_str()),
        ("a/use.go", use_go),
    ]);
    all(
        &vetted(&files, &[""]),
        &[
            ("a/use.go", "v.Get[int]().Run()", KEPT),
            ("a/use.go", "a.Next().Run()", KEPT),
            ("a/use.go", "v.Var.Run()", KEPT),
            (
                "a/use.go",
                "v.All[int]().Run()",
                Is::Direct("Any[X] v/any.go"),
            ),
        ],
    );
}

/// The type, or the caller's package, has the declaration under a tag only. The other builds of the
/// caller take the promoted method, so neither it nor its result is certain there.
#[test]
fn a_method_or_a_result_of_one_build_is_not_certain_in_the_others() {
    let v = "package v\n\ntype Base struct{}\n\nfunc (Base) Run() {}\n\n\
        func (Base) Next() Base { return Base{} }\n\ntype Set[E any] struct{ Base }\n\n\
        type Real[E any] struct{}\n\nfunc (Real[E]) Run() {}\n\n\
        func Of[E any](e E) Set[E] { return Set[E]{} }\n\nvar Var = Of(1)\n";
    let own = "//go:build feature\n\npackage v\n\nfunc (Set[T]) Run() {}\n\n\
        func (Set[T]) Next() Real[T] { return Real[T]{} }\n";
    let calls = [
        "v.Of(1).Run()",
        "v.Of[int](1).Next().Run()",
        "v.Var.Run()",
        "new(v.Set[int]).Run()",
        "(&v.Set[int]{}).Next().Run()",
    ];
    let body: String = (calls.iter().enumerate())
        .map(|(at, call)| format!("\nfunc f{at}() {{ {call} }}\n"))
        .collect();
    for (tag, own_targets) in [("", false), ("//go:build feature\n\n", true)] {
        let use_go = format!("{tag}package a\n\nimport \"example/v\"\n{body}");
        let files = [("v/v.go", v), ("v/own.go", own), ("a/use.go", &use_go)];
        let built = vetted(&files, &["", "feature"]);
        for call in calls {
            let targets = built.ask("a/use.go", call).0;
            let wanted = match call.contains("Next") {
                true => "Real[E] v/v.go exact",
                false => "Set[T] v/own.go exact",
            };
            assert_eq!(targets == [wanted], own_targets, "{call} {targets:?}");
            assert!(own_targets || targets.iter().all(|t| !t.ends_with(" exact")));
        }
    }
}

/// A review must have read every file of the package that declares the function.
#[test]
fn a_review_of_a_part_of_a_package_leaves_the_result_open() {
    let v = "package v\n\nimport \"example/w\"\n\nfunc Get[E any]() *w.Box[E] { return nil }\n";
    let w = "package w\n\ntype Box[E any] struct{ v E }\n\nfunc (*Box[E]) Run() {}\n\n\
        func (b *Box[E]) Same() *Box[E] { return b }\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.Get[int]().Run() }\n\n\
        func B() { v.Get[int]().Same().Run() }\n";
    let files = [
        ("v/v.go", v),
        ("v/more.go", "package v\n"),
        ("w/w.go", w),
        ("w/more.go", "package w\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let optional = ["v/more.go", "w/more.go"];
    for call in ["v.Get[int]().Run()", "v.Get[int]().Same().Run()"] {
        for without in ["", optional[0], optional[1]] {
            let mut reviewed = vec!["a/use.go", "a/other.go", "v/v.go", "w/w.go"];
            reviewed.extend(optional.iter().filter(|file| **file != without));
            let call = ("a/use.go", use_go, call);
            let got = reviewed_answer(root.path(), &reviewed, &optional, call).0;
            let certain = got == ["Box[E] w/w.go exact"];
            assert_eq!(certain, without.is_empty(), "{without}: {got:?}");
        }
    }
}
