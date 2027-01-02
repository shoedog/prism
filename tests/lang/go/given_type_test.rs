//! A receiver whose value writes its type, `T(x)`, `(*T)(x)`, `new(T)`, `make(L)` or a literal, and one
//! behind three or more written fields (#1257). Programs, names and the way to ask are those of `element_receiver_test.rs`:
//! every program compiles with `go vet ./...`, and `a.Other` has every method that is called.

use super::call_answers::reviewed_answer;
use super::element_receiver_test::{answers, write, KEPT, OTHER, OTHER_RUN, Q, SHARED, T_RUN};
use super::promoted_result_test::{all, vetted, Is};

const F: &str = "package q\n\ntype Num int\n\nfunc (Num) Run() {}\n\nfunc (n Num) Next() Num { return n }\n\n\
    type Fn func(int) int\n\nfunc (Fn) Run() {}\n\ntype Alias = T\n\ntype Face = Doer\n\ntype W struct{ T }\n\n\
    type A1 struct{ B *B1 }\n\ntype B1 struct {\n\tC C1\n\tL []C1\n}\n\ntype C1 struct {\n\tT *T\n\tD Doer\n\tH hold\n}\n\n\
    type hold struct{ E *Deep }\n\ntype Mid struct{ B1 }\n";
const WITH_F: &[(&str, &str)] = &[SHARED[0], SHARED[1], ("q/f.go", F)];
const NUM_RUN: Is = Is::Direct("Num q/f.go");
const DOERS: Is = Is::Iface(&["Impl q/q.go"]);

#[test]
fn a_conversion_gives_the_type_that_it_writes() {
    answers(
        WITH_F,
        &[""],
        &[
            ("func A(v int) {\n\tu := q.Num(v)\n\tu.Run()\n}", "u.Run()", NUM_RUN),
            ("func B(v int) { q.Num(v).Run() }", "q.Num(v).Run()", NUM_RUN),
            ("func C(w *q.W) { (*q.T)(&w.T).Run() }", "(*q.T)(&w.T).Run()", T_RUN),
            ("func D(v int) { (q.Num)(v).Run() }", "(q.Num)(v).Run()", NUM_RUN),
            ("func E(f func(int) int) { q.Fn(f).Run() }", "q.Fn(f).Run()", Is::Direct("Fn q/f.go")),
            ("func F(v int) { q.Num(v).Next().Run() }", "q.Num(v).Next().Run()", NUM_RUN),
            ("func G(v *q.T) {\n\tvar d = (*q.Alias)(v)\n\td.Run()\n}", "d.Run()", T_RUN),
            (
                "type num int\n\nfunc (num) Run() {}\n\nfunc H(v int) {\n\tn, m := num(v), 1\n\tn.Run()\n\t_ = m\n}",
                "n.Run()",
                Is::Direct("num a/case7.go"),
            ),
            // The method is promoted.
            ("func I(v q.W) {\n\tw := q.W(v)\n\tw.Run()\n}", "w.Run()", T_RUN),
            // A variable of an interface type has the implementers, as a `var` of it has.
            ("func J(v any) {\n\td := q.Doer(q.Impl{})\n\td.Do()\n}", "d.Do()", DOERS),
            // The conversion itself holds one known type, which the interface does not say.
            ("func L() { q.Doer(q.Impl{}).Do() }", "q.Doer(q.Impl{}).Do()", KEPT),
            ("func M() { q.Face(q.Impl{}).Do() }", "q.Face(q.Impl{}).Do()", KEPT),
            ("func N() { (q.Doer(q.Impl{})).Do() }", "(q.Doer(q.Impl{})).Do()", KEPT),
            ("func K(v []*q.T) { q.List(v)[0].Run() }", "q.List(v)[0].Run()", T_RUN),
        ],
    );
}

#[test]
fn the_builtin_new_gives_the_type_that_it_writes() {
    answers(
        WITH_F,
        &[""],
        &[
            (
                "func A() {\n\tx := new(q.T)\n\tx.Run()\n}",
                "x.Run()",
                T_RUN,
            ),
            ("func B() { new(q.T).Run() }", "new(q.T).Run()", T_RUN),
            (
                "func B2() { new( /* zero */ q.T).Run() }",
                "new( /* zero */ q.T).Run()",
                T_RUN,
            ),
            // Known limit: the type in parentheses.
            ("func B3() { new((q.T)).Run() }", "new((q.T)).Run()", KEPT),
            (
                "func C() { new(q.T).Sub.Go() }",
                "new(q.T).Sub.Go()",
                Is::Direct("Core q/q.go"),
            ),
            (
                "func D() {\n\tx := new(q.T)\n\tx.Sub.Go()\n}",
                "x.Sub.Go()",
                Is::Direct("Core q/q.go"),
            ),
            (
                "func E() {\n\tx := new(*q.T)\n\t(*x).Run()\n}",
                "(*x).Run()",
                T_RUN,
            ),
            (
                "func F() {\n\tvar x = new(Other)\n\tx.Run()\n}",
                "x.Run()",
                OTHER_RUN,
            ),
            (
                "func G() {\n\tx := new(q.Doer)\n\t(*x).Do()\n}",
                "(*x).Do()",
                DOERS,
            ),
            (
                "func H() {\n\tx := new(q.List)\n\t(*x)[0].Run()\n}",
                "(*x)[0].Run()",
                T_RUN,
            ),
        ],
    );
}

/// `make` of a named type, and a literal with something after it. The older readers know the type of a
/// literal only from a declaration of one name.
#[test]
fn make_and_a_literal_give_the_type_that_they_write() {
    answers(
        WITH_F,
        &[""],
        &[
            (
                "func A() {\n\tl := make(q.List, 3)\n\tl.Len()\n}",
                "l.Len()",
                Is::Direct("List q/q.go"),
            ),
            // Known limit: a call on `make` itself.
            (
                "func B() { make(q.List, 3).Len() }",
                "make(q.List, 3).Len()",
                KEPT,
            ),
            ("func C() { (&q.T{}).Run() }", "(&q.T{}).Run()", T_RUN),
            (
                "func D() { q.T{}.Sub.Go() }",
                "q.T{}.Sub.Go()",
                Is::Direct("Core q/q.go"),
            ),
            (
                "func E() {\n\tn, x := 1, &q.T{}\n\tx.Sub.Go()\n\t_ = n\n}",
                "x.Sub.Go()",
                Is::Direct("Core q/q.go"),
            ),
            (
                "func F() { q.List{{}}[0].Run() }",
                "q.List{{}}[0].Run()",
                T_RUN,
            ),
        ],
    );
}

#[test]
fn three_and_more_written_fields_are_followed() {
    answers(
        WITH_F,
        &[""],
        &[
            ("func A(a *q.A1) { a.B.C.T.Run() }", "a.B.C.T.Run()", T_RUN),
            ("type b struct{ a *q.A1 }\n\nfunc (b *b) B() { b.a.B.C.T.Run() }", "b.a.B.C.T.Run()", T_RUN),
            ("func C(a *q.A1) {\n\tt := a.B.C.T\n\tt.Run()\n}", "t.Run()", T_RUN),
            ("func D(a *q.A1) { a.B.C.D.Do() }", "a.B.C.D.Do()", DOERS),
            ("func E() {\n\ta := q.A1{}\n\ta.B.C.T.Sub.Go()\n}", "a.B.C.T.Sub.Go()", Is::Direct("Core q/q.go")),
            // A field of the path comes from an embed.
            ("type m struct{ m q.Mid }\n\nfunc (m *m) F() { m.m.C.T.Run() }", "m.m.C.T.Run()", T_RUN),
            (
                "type c struct{ a *q.A1 }\n\nfunc (c *c) G() {\n\tdefer func() { c.a.B.C.T.Run() }()\n}",
                "c.a.B.C.T.Run()",
                T_RUN,
            ),
        ],
    );
}

/// A nearer name of a value, of a type of the function or of a type parameter is not the type.
#[test]
fn control_a_nearer_name_is_not_the_type() {
    let own = "package a\n\ntype Num int\n\nfunc (Num) Run() {}\n\ntype T struct{}\n\nfunc (*T) Run() {}\n";
    let shared = [WITH_F[0], WITH_F[1], WITH_F[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(Num func(int) *Other) { Num(1).Run() }", "Num(1).Run()", OTHER_RUN),
            ("func B(o *Other) {\n\tNum := func(int) *Other { return o }\n\tn := Num(1)\n\tn.Run()\n}", "n.Run()", OTHER_RUN),
            ("func C(_ q.T, q struct{ Num func(int) *Other }) { q.Num(1).Run() }", "q.Num(1).Run()", KEPT),
            ("func D() {\n\ttype T struct{ Other }\n\tx := new(T)\n\tx.Run()\n}", "x.Run()", KEPT),
            ("func E() {\n\ttype Num struct{ Other }\n\tx := Num(struct{ Other }{})\n\tx.Run()\n}", "x.Run()", KEPT),
            (
                "func F[T interface {\n\t*Other\n\tRun()\n}](o *Other) { T(o).Run() }",
                "T(o).Run()",
                KEPT,
            ),
            ("func G(new func(int) *Other, T int) { new(T).Run() }", "new(T).Run()", OTHER_RUN),
            ("func H(o *Other) {\n\tnew := func(int) *Other { return o }\n\tx := new(1)\n\tx.Run()\n}", "x.Run()", OTHER_RUN),
            ("func O() {\n\ttype T struct{ Other }\n\t(&T{}).Run()\n}", "(&T{}).Run()", KEPT),
            ("func Q1(make func(int) *Other, T int) { make(T).Run() }", "make(T).Run()", OTHER_RUN),
            // The callee is a value behind a pointer, and a function that a call gives.
            ("var P *func(int) *Other\n\nfunc I() { (*P)(1).Run() }", "(*P)(1).Run()", KEPT),
            ("func J(f func() func(int) *Other) { f()(1).Run() }", "f()(1).Run()", OTHER_RUN),
            ("func K(T *func(int) *Other) { (*T)(1).Run() }", "(*T)(1).Run()", KEPT),
            // A function of the package is one by its declaration.
            ("func made(int) *Other { return nil }\n\nfunc L() { (made)(1).Run() }", "(made)(1).Run()", KEPT),
            // A field of the path that no struct writes by a name.
            ("type n struct{ a struct{ b struct{ c *Other } } }\n\nfunc (n n) M() { n.a.b.c.Run() }", "n.a.b.c.Run()", KEPT),
        ],
    );
}

/// Go 1.26 takes a value in `new`: the type of that value counts, not a type of the same name.
#[test]
fn control_new_of_a_value_is_not_read() {
    let own = "package a\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\nvar v Other\n";
    for (line, want) in [
        (
            "func A(T Other) { new(T).Run() }",
            "drop MultiOwnerCollision",
        ),
        ("func A() { new(v).Run() }", "drop MultiOwnerCollision"),
        ("func A() { new(T).Run() }", "T a/own.go exact"),
    ] {
        let one = format!("package a\n\n{line}\n");
        let call = &line[line.find("new(").unwrap()..line.len() - 2];
        let files = [
            ("a/other.go", OTHER),
            ("a/own.go", own),
            ("a/use.go", one.as_str()),
        ];
        let got = super::call_answers::program(&files).ask("a/use.go", call).0;
        assert_eq!(got, [want], "{line}");
    }
}

/// A type, a field's struct, a method or a function `new` that only one build has.
#[test]
fn control_one_build_gives_no_certain_type() {
    let tag = "//go:build x\n\n";
    let not = "//go:build !x\n\n";
    let method = |ty: &str| format!("package a\n\ntype N {ty}\n\nfunc (N) Run() {{}}\n");
    let use_go = "package a\n\nfunc A() { N(1).Run() }\n\nfunc B() { new(N).Run() }\n";
    let ask = |files: &[(&str, &str)], n: Is| {
        let mut all_files = vec![("a/other.go", OTHER), ("a/use.go", use_go)];
        all_files.extend(files);
        let built = vetted(&all_files, &["", "x"]);
        all(
            &built,
            &[
                ("a/use.go", "N(1).Run()", n),
                ("a/use.go", "new(N).Run()", n),
            ],
        );
    };
    let (one, two) = (
        format!("{tag}{}", method("int")),
        format!("{not}{}", method("uint")),
    );
    ask(&[("a/one.go", &one), ("a/two.go", &two)], KEPT);
    // An alias of another type in each build.
    let types =
        "package a\n\ntype N1 int\n\nfunc (N1) Run() {}\n\ntype N2 int\n\nfunc (N2) Run() {}\n";
    let (one, two) = (
        format!("{tag}package a\n\ntype N = N1\n"),
        format!("{not}package a\n\ntype N = N2\n"),
    );
    ask(
        &[
            ("a/types.go", types),
            ("a/one.go", &one),
            ("a/two.go", &two),
        ],
        KEPT,
    );
    // The method alone stands in two files.
    let (one, two) = (
        format!("{tag}package a\n\nfunc (N) Run() {{}}\n"),
        format!("{not}package a\n\nfunc (N) Run() {{}}\n"),
    );
    let ty = "package a\n\ntype N int\n";
    ask(
        &[("a/n.go", ty), ("a/one.go", &one), ("a/two.go", &two)],
        KEPT,
    );
}

/// `N` is a type in one build and a function in the other.
#[test]
fn control_a_function_of_the_other_build() {
    let use_go = "package a\n\nfunc A() { N(1).Run() }\n";
    let one = "//go:build x\n\npackage a\n\ntype N int\n\nfunc (N) Run() {}\n";
    let two = "//go:build !x\n\npackage a\n\nfunc N(int) *Other { return nil }\n";
    let files = [
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
        ("a/one.go", one),
        ("a/two.go", two),
    ];
    let built = vetted(&files, &["", "x"]);
    let got = built.ask("a/use.go", "N(1).Run()").0;
    assert!(got.iter().all(|t| !t.ends_with(" exact")), "{got:?}");
}

/// A `new` of the package in any build, and a struct on a path that each build declares.
#[test]
fn control_new_of_one_build_and_a_struct_of_one_build() {
    let use_go = "package a\n\nimport \"example/q\"\n\nfunc A() { new(N).Run() }\n\nfunc B(r r1) { r.a.b.t.Run() }\n\n\
                  type N int\n\nfunc (*N) Run() {}\n\ntype r1 struct{ a r2 }\n\ntype r2 struct{ b r3 }\n\nvar _ q.T\n";
    let one = "//go:build x\n\npackage a\n\nimport \"example/q\"\n\ntype r3 struct{ t *q.T }\n";
    let two = "//go:build !x\n\npackage a\n\ntype r3 struct{ t *Other }\n";
    let new = "//go:build x\n\npackage a\n\nfunc new(int) *Other { return nil }\n";
    let files = [
        ("q/q.go", Q),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
        ("a/one.go", one),
        ("a/two.go", two),
    ];
    let built = vetted(&files, &["", "x"]);
    all(
        &built,
        &[
            ("a/use.go", "new(N).Run()", Is::Direct("N a/use.go")),
            ("a/use.go", "r.a.b.t.Run()", Is::Possible(&["N a/use.go"])),
        ],
    );
    let mut files = files.to_vec();
    files.push(("a/new.go", new));
    let built = super::call_answers::program(&files);
    all(
        &built,
        &[("a/use.go", "new(N).Run()", Is::Possible(&["N a/use.go"]))],
    );
}

/// A review that did not load every file of the package that declares the type, or, for `new`, of
/// the caller's, leaves the call as it is.
#[test]
fn control_a_review_of_a_part_of_the_package() {
    let use_go = "package a\n\nimport \"example/q\"\n\nfunc A() { new(q.T).Run() }\n\nfunc B(w *q.T) { (*q.T)(w).Run() }\n\n\
                  func C() {\n\tl := make(q.List, 1)\n\tl.Len()\n}\n";
    let files = [
        ("q/q.go", Q),
        ("q/more.go", "package q\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
        ("a/more.go", "package a\n"),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let of = |more: &[&str], call: &str| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "q/q.go"];
        reviewed.extend(more);
        reviewed_answer(
            root.path(),
            &reviewed,
            &["a/more.go", "q/more.go"],
            ("a/use.go", use_go, call),
        )
        .0
    };
    let (new, given) = ("new(q.T).Run()", "(*q.T)(w).Run()");
    let (yes, no) = (["T q/q.go exact"], ["drop MultiOwnerCollision"]);
    assert_eq!(of(&["a/more.go", "q/more.go"], new), yes);
    assert_eq!(of(&["a/more.go", "q/more.go"], given), yes);
    assert_eq!(of(&["a/more.go"], new), no);
    assert_eq!(of(&["a/more.go"], given), no);
    assert_eq!(of(&["q/more.go"], new), no);
    assert_eq!(of(&["q/more.go"], given), yes);
    let list = ["List q/q.go exact"];
    assert_eq!(of(&["a/more.go", "q/more.go"], "l.Len()"), list);
    assert_eq!(of(&["a/more.go"], "l.Len()"), no);
}

/// The grammar misreads a part of the file, and with it the binding of the name: the parameter must
/// not become the type of the package or of the dot import.
#[test]
fn control_a_misread_file_does_not_lose_the_parameter() {
    let q = "package q\n\ntype M int\n\nfunc (M) Run() {}\n";
    let own = "package a\n\ntype N int\n\nfunc (N) Run() {}\n";
    for tail in [
        "",
        "var (unused = 1)\n",
        "type Holder struct {\n    Callback func() /*\n    */ Other\n}\n",
    ] {
        let use_go = format!(
            "package a\n\nimport . \"example/q\"\n\nfunc A(N func(int) *Other) {{ N(1).Run() }}\n\n\
             func B(M func(int) *Other) {{ M(1).Run() }}\n\nvar _ M\n\n{tail}"
        );
        let files = [
            ("q/q.go", q),
            ("a/other.go", OTHER),
            ("a/own.go", own),
            ("a/use.go", use_go.as_str()),
        ];
        let built = vetted(&files, &[""]);
        for call in ["N(1).Run()", "M(1).Run()"] {
            let got = built.ask("a/use.go", call).0;
            match tail {
                "" => assert_eq!(got, ["Other a/other.go exact"], "{call}"),
                _ => assert!(
                    got.iter().all(|t| !t.ends_with(" exact")),
                    "{tail}: {got:?}"
                ),
            }
        }
    }
}

/// The methods of generic types are not among the targets of a call on an interface (#1370). The
/// shorter path, the parameter, the package variable and the element of `make(L)` answer without them,
/// as before; an interface that only a third field or a written type shows gets no answer then.
#[test]
fn an_interface_that_a_generic_type_implements_gets_no_new_answer() {
    let rows = |new: Is<'static>| {
        [
            ("func A(d q.Doer) { d.Do() }", "d.Do()", DOERS),
            ("func B(b *q.B1) { b.C.D.Do() }", "b.C.D.Do()", DOERS),
            ("func C(a *q.A1) { a.B.C.D.Do() }", "a.B.C.D.Do()", new),
            (
                "func D() {\n\tp := new(q.Doer)\n\t(*p).Do()\n}",
                "(*p).Do()",
                new,
            ),
            (
                "func E() {\n\td := q.Doer(q.Impl{})\n\td.Do()\n}",
                "d.Do()",
                new,
            ),
            (
                "type M []q.Doer\n\ntype N []q.Doer\n\nfunc I() {\n\tm := M(make(N, 1))\n\tm[0].Do()\n}",
                "m[0].Do()",
                new,
            ),
            (
                "type L []q.Doer\n\nfunc H() {\n\tl := make(L, 1)\n\tl[0].Do()\n}",
                "l[0].Do()",
                DOERS,
            ),
            (
                "var kept = new(q.Doer)\n\nfunc G() { (*kept).Do() }",
                "(*kept).Do()",
                DOERS,
            ),
        ]
    };
    let shared = [SHARED[0], SHARED[1], ("q/f.go", F)];
    answers(&shared, &[""], &rows(DOERS));
    let generic = "package q\n\ntype Gen[K any] struct{}\n\nfunc (Gen[K]) Do() {}\n\nvar _ Doer = Gen[int]{}\n";
    // Go accepts the receiver type in parentheses too.
    for receiver in [
        "Gen[K]",
        "(Gen[K])",
        "((Gen[K]))",
        "*(Gen[K])",
        "(*(Gen[K]))",
    ] {
        let generic = generic.replace("func (Gen[K])", &format!("func ({receiver})"));
        let generic = match receiver.contains('*') {
            true => generic.replace("= Gen[int]{}", "= &Gen[int]{}"),
            false => generic,
        };
        let with = [shared[0], shared[1], shared[2], ("q/g.go", &*generic)];
        answers(&with, &[""], &rows(KEPT));
    }
    // A generic type whose method has another signature is no implementer.
    let other = "package q\n\ntype Gen[K any] struct{}\n\nfunc (Gen[K]) Do(n int) {}\n";
    let with = [shared[0], shared[1], shared[2], ("q/g.go", other)];
    answers(&with, &[""], &rows(DOERS));
}

/// The generic type of the body need not be the implementer: a second one promotes the method, by
/// an embedded instance or by an embedded alias of one. Go allows a pointer and parentheses in the
/// alias, and comments between any two words.
#[test]
fn a_promoted_method_of_a_generic_type_withholds_the_new_answer() {
    const JOB: Is = Is::Iface(&["Ok q/w.go"]);
    let rows = |new: Is<'static>| {
        [
            ("func A(d q.Job) { d.Do() }", "d.Do()", JOB),
            ("func B(a q.J1) { a.B.C.D.Do() }", "a.B.C.D.Do()", new),
            (
                "func C() {\n\tp := new(q.Job)\n\t(*p).Do()\n}",
                "(*p).Do()",
                new,
            ),
        ]
    };
    let base = "package q\n\ntype Job interface {\n\tDo()\n\tReady()\n}\n\ntype Ok struct{}\n\n\
        func (Ok) Do() {}\n\nfunc (Ok) Ready() {}\n\ntype J1 struct{ B J2 }\n\n\
        type J2 struct{ C J3 }\n\ntype J3 struct{ D Job }\n\ntype Work[K any] struct{}\n\n";
    for (way, embed) in [
        ("", "Work[K]"),
        ("", "Work /* wrapped */ [K]"),
        ("type P = Work[int]\n\n", "P"),
        ("type P = *Work[int]\n\n", "P"),
        ("type P = (Work[int])\n\n", "P"),
        ("type P = *(Work[int])\n\n", "P"),
        ("type P = ( /* c */ *((Work /* [ */ [int])))\n\n", "P"),
        ("", "* /* c */ Work /* [ */ [K]"),
        ("type P = Work[int]\n\ntype R = P\n\n", "R"),
        ("type P = Work[int]\n\ntype R = *P\n\ntype U = (R)\n\n", "U"),
        (
            "type P Work[int]\n\nfunc (P) Do() {}\n\ntype R = *P\n\n",
            "R",
        ),
    ] {
        let text = format!(
            "{base}func (Work[K]) Do() {{}}\n\n{way}type Gen[K any] struct{{ {embed} }}\n\n\
             func (Gen[K]) Ready() {{}}\n\nvar _ Job = Gen[int]{{}}\n"
        );
        answers(
            &[SHARED[0], SHARED[1], ("q/w.go", &text)],
            &[""],
            &rows(KEPT),
        );
    }
    // The method of the generic type has another signature: nothing is missing.
    let text = format!("{base}func (Work[K]) Do(n int) {{}}\n");
    answers(
        &[SHARED[0], SHARED[1], ("q/w.go", &text)],
        &[""],
        &rows(JOB),
    );
}
