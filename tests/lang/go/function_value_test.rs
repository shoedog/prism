//! A call on the result of a function value (#1257): `s.open().Run()` after `type S struct{ open func() *T }`,
//! `r.Run()` after `r, err := dial(x)` with a parameter, a local or a package variable `dial`. Programs,
//! names and the way to ask are those of `element_receiver_test.rs`: every program compiles with
//! `go vet ./...`, and `a.Other` has every method that is called.

use super::call_answers::{program, reviewed_answer, LINUX, OTHER as NOT_LINUX};
use super::element_receiver_test::{answers, write, KEPT, OTHER, OTHER_RUN, Q, SHARED, T_RUN};
use super::promoted_result_test::{all, vetted, Is};

const F: &str = "package q\n\ntype Opener func(string) (*T, error)\n\ntype Plain = func() *T\n\ntype Again Opener\n\n\
    type Srv struct {\n\tOpen  func() *T\n\tOpen2 func(a, b int) (t, u *T, err error)\n\tNamed Opener\n\tMake  func() Doer\n\t\
    All   func() []*T\n\tDeep  func() func() *T\n\tVal   func() T\n\tHost  *Host\n\tPriv  func() *hid\n}\n\n\
    type Host struct{ Open func() *T }\n\ntype Mid struct{ Srv }\n\n\
    func (*Srv) Get() *T { return nil }\n\nfunc (*Srv) Opener() func() *T { return nil }\n\n\
    func Find() Opener { return nil }\n\nvar Dial = func() *T { return nil }\n\nvar Hook Opener\n\n\
    var srv = &Srv{}\n\nvar Get = srv.Get\n\nvar Table = map[string]Opener{}\n";
const WITH_F: &[(&str, &str)] = &[SHARED[0], SHARED[1], ("q/f.go", F)];
const DOERS: Is = Is::Iface(&["Impl q/q.go"]);

#[test]
fn a_field_gives_the_result_that_its_function_type_writes() {
    answers(
        WITH_F,
        &[""],
        &[
            (
                "type s1 struct{ open func() *q.T }\n\nfunc (s *s1) A() { s.open().Run() }",
                "s.open().Run()",
                T_RUN,
            ),
            (
                "func B(s *q.Srv) {\n\tr := s.Open()\n\tr.Run()\n}",
                "r.Run()",
                T_RUN,
            ),
            (
                "func C(s *q.Srv) {\n\t_, u, err := s.Open2(1, 2)\n\tu.Run()\n\t_ = err\n}",
                "u.Run()",
                T_RUN,
            ),
            (
                "func D(s q.Srv) {\n\tr, err := s.Named(\"\")\n\tr.Run()\n\t_ = err\n}",
                "r.Run()",
                T_RUN,
            ),
            (
                "func E(s *q.Srv) { s.Host.Open().Run() }",
                "s.Host.Open().Run()",
                T_RUN,
            ),
            (
                "func F(m *q.Mid) { m.Open().Run() }",
                "m.Open().Run()",
                T_RUN,
            ),
            ("func G(s *q.Srv) { s.Make().Do() }", "s.Make().Do()", DOERS),
            (
                "func H(s *q.Srv) {\n\tfor _, t := range s.All() {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                T_RUN,
            ),
            (
                "func I(s *q.Srv) { s.Deep()().Run() }",
                "s.Deep()().Run()",
                T_RUN,
            ),
            (
                "func J(s *q.Srv) {\n\tv := s.Val()\n\tv.Run()\n}",
                "v.Run()",
                T_RUN,
            ),
            (
                "func K(s *q.Srv) { s.Open().Sub.Go() }",
                "s.Open().Sub.Go()",
                Is::Direct("Core q/q.go"),
            ),
            (
                "func L(s *q.Srv) {\n\topen := s.Open\n\topen().Run()\n}",
                "open().Run()",
                T_RUN,
            ),
            (
                "func M(s *q.Srv) { (s.Open)().Run() }",
                "(s.Open)().Run()",
                T_RUN,
            ),
            (
                "func R(s *q.Srv) { (s.Get)().Run() }",
                "(s.Get)().Run()",
                T_RUN,
            ),
            ("type emb struct{ q.Opener }\n\nfunc S(s *emb) {\n\tr, _ := s.Opener(\"\")\n\tr.Run()\n}", "r.Run()", T_RUN),
            // A type that only package `q` can name.
            (
                "func O(s *q.Srv) { s.Priv().Run() }",
                "s.Priv().Run()",
                Is::Direct("hid q/q.go"),
            ),
            (
                "type p1 struct{ a, b func() *q.T }\n\nfunc P(p p1) { p.b().Run() }",
                "p.b().Run()",
                T_RUN,
            ),
            // Which function the field holds does not matter.
            (
                "func N(s *q.Srv) {\n\ts.Open = func() *q.T { return nil }\n\ts.Open().Run()\n}",
                "s.Open().Run()",
                T_RUN,
            ),
        ],
    );
}

#[test]
fn a_parameter_a_local_and_a_package_variable_give_theirs() {
    answers(
        WITH_F,
        &[""],
        &[
            ("func A(next func() *q.T) { next().Run() }", "next().Run()", T_RUN),
            ("func B(open q.Opener) {\n\tr, _ := open(\"\")\n\tr.Run()\n}", "r.Run()", T_RUN),
            ("func C() func(func() *q.T) {\n\treturn func(f func() *q.T) { f().Run() }\n}", "f().Run()", T_RUN),
            ("func D() (f func() *q.T) {\n\tf().Run()\n\treturn\n}", "f().Run()", T_RUN),
            ("func E() {\n\tvar f func() *q.T\n\tf = func() *q.T { return nil }\n\tf().Run()\n}", "f().Run()", T_RUN),
            ("func G() {\n\tmk := func(n int) (*q.T, error) { return nil, nil }\n\tr, err := mk(1)\n\tr.Run()\n\t_ = err\n}", "r.Run()", T_RUN),
            ("func H() { func() *q.T { return nil }().Run() }", "func() *q.T { return nil }().Run()", T_RUN),
            ("func I(s *q.Srv) {\n\tget := s.Get\n\tget().Run()\n}", "get().Run()", T_RUN),
            ("func J() { q.Dial().Run() }", "q.Dial().Run()", T_RUN),
            ("func K() {\n\tr, _ := q.Hook(\"\")\n\tr.Run()\n}", "r.Run()", T_RUN),
            ("func L() {\n\tr := q.Get()\n\tr.Run()\n}", "r.Run()", T_RUN),
            ("var dialM = func() *Other { return nil }\n\nfunc M() { dialM().Run() }", "dialM().Run()", OTHER_RUN),
            ("func N(p q.Plain) { p().Run() }", "p().Run()", T_RUN),
            ("func O(p q.Again) {\n\tr, _ := p(\"\")\n\tr.Run()\n}", "r.Run()", T_RUN),
            ("func P(fs ...func() *q.T) {\n\tfor _, f := range fs {\n\t\tf().Run()\n\t}\n}", "f().Run()", T_RUN),
            ("func Q() {\n\tif f, ok := q.Table[\"\"]; ok {\n\t\tr, _ := f(\"\")\n\t\tr.Run()\n\t}\n}", "r.Run()", T_RUN),
            ("func R() {\n\tr, _ := q.Find()(\"\")\n\tr.Run()\n}", "r.Run()", T_RUN),
            ("func S(s *q.Srv) { s.Opener()().Run() }", "s.Opener()().Run()", T_RUN),
            ("func U(f, g func() *q.T) { g().Run() }", "g().Run()", T_RUN),
            ("type getter interface{ Get() *q.T }\n\nfunc V(g getter) {\n\tget := g.Get\n\tget().Run()\n}", "get().Run()", T_RUN),
            ("type maker func() maker\n\nfunc (maker) Run() {}\n\nfunc W(m maker) { m()()().Run() }", "m()()().Run()", Is::Direct("maker a/case20.go")),
            ("func T1(f func( /* ) *Other */ ) *q.T) { f().Run() }", "f().Run()", T_RUN),
        ],
    );
}

/// The nearest declaration of the name counts, and the type is read where the function type stands.
#[test]
fn control_nearer_names() {
    answers(
        WITH_F,
        &[""],
        &[
            ("func loadA() *q.T { return nil }\n\nfunc A(loadA func() *Other) { loadA().Run() }", "loadA().Run()", OTHER_RUN),
            ("func B(f func() *q.T) {\n\t{\n\t\tf := func() *Other { return nil }\n\t\tf().Run()\n\t}\n\tf()\n}", "f().Run()", OTHER_RUN),
            ("func C(f func() *q.T) {\n\tif f := (func() *Other)(nil); f != nil {\n\t\tf()\n\t}\n\tf().Run()\n}", "f().Run()", T_RUN),
            // The name of the value says nothing about its result.
            ("func NewOther() *Other { return nil }\n\nfunc D(NewOther func() *q.T) {\n\tr := NewOther()\n\tr.Run()\n}", "r.Run()", T_RUN),
            ("type hE struct{ NewOther func() *q.T }\n\nfunc E(h *hE) {\n\tr := h.NewOther()\n\tr.Run()\n}", "r.Run()", T_RUN),
            // A type of the function, or a type parameter.
            ("type TF struct{}\n\nfunc (TF) Run() {}\n\nfunc F() {\n\ttype TF struct{ Other }\n\tf := func() *TF { return nil }\n\tf().Run()\n}", "f().Run()", Is::Possible(&["TF a/case5.go"])),
            ("type TG struct{}\n\nfunc (TG) Run() {}\n\nfunc G[TG interface{ Run() }](f func() TG) { f().Run() }", "f().Run()", Is::Possible(&["TG a/case6.go"])),
            ("type TH struct{}\n\nfunc (TH) Run() {}\n\ntype box[TH interface{ Run() }] struct{ get func() TH }\n\nfunc H(b *box[*q.T]) { b.get().Run() }", "b.get().Run()", Is::Possible(&["TH a/case7.go"])),
            ("type TI struct{}\n\nfunc (TI) Run() {}\n\ntype geti[TI any] func() TI\n\nfunc I(g geti[*q.T]) { g().Run() }", "g().Run()", Is::Possible(&["TI a/case8.go"])),
            ("type TJ struct{}\n\nfunc (TJ) Run() {}\n\ntype boxj[TJ interface{ Run() }] struct{ get []func() func() []TJ }\n\nfunc J(b *boxj[*q.T]) { b.get[0]()()[0].Run() }", "b.get[0]()()[0].Run()", Is::Possible(&["TJ a/case9.go"])),
            ("type TK struct{}\n\nfunc (TK) Run() {}\n\ntype boxk[TK interface{ Run() }] struct{ v TK }\n\nfunc (b *boxk[TK]) one() TK { return b.v }\n\nfunc K(b *boxk[*q.T]) {\n\tf := b.one\n\tf().Run()\n}", "f().Run()", Is::Possible(&["TK a/case10.go"])),
            ("type TL struct{}\n\nfunc (TL) Run() {}\n\ntype boxl[TL interface{ Run() }] struct{ v TL }\n\nfunc (b *boxl[TL]) each(f func() TL) { f().Run() }", "f().Run()", Is::Possible(&["TL a/case11.go"])),
            ("type TQ struct{}\n\nfunc (TQ) Run() {}\n\nfunc Q[TQ interface{ Run() }]() {\n\tf := func() (t TQ) { return }\n\tf().Run()\n}", "f().Run()", Is::Possible(&["TQ a/case12.go"])),
            // A function type of the function.
            ("type fM func() *Other\n\nfunc M() {\n\ttype fM func() *q.T\n\tvar f fM\n\tf().Run()\n}", "f().Run()", KEPT),
            ("type TR struct{}\n\nfunc (TR) Run() {}\n\ntype boxr[E interface{ Run() }] struct{ v E }\n\nfunc (b *boxr[TR]) get() TR { return b.v }\n\nfunc (b *boxr[TR]) each(f func() TR) { f().Run() }", "f().Run()", Is::Possible(&["TR a/case14.go"])),
            ("type TS struct{}\n\nfunc (TS) Run() {}\n\ntype boxs[E interface{ Run() }] struct{ v E }\n\nfunc (b *boxs[TS]) get() TS { return b.v }\n\nfunc S(b *boxs[*q.T]) {\n\tf := b.get\n\tf().Run()\n}", "f().Run()", Is::Possible(&["TS a/case15.go"])),
            // A generic type gives a plain result.
            ("type boxn[X any] struct {\n\tv   X\n\tget func(X) *q.T\n}\n\nfunc N(b *boxn[int]) { b.get(1).Run() }", "b.get(1).Run()", T_RUN),
        ],
    );
}

/// The field of the struct hides the method of the embed, and the other way round.
#[test]
fn control_a_field_and_a_method_of_one_name() {
    let o = "package o\n\nimport \"example/q\"\n\ntype Low struct{}\n\nfunc (*Low) Open() *q.T { return nil }\n\n\
        type Mid struct{ *Low }\n\ntype Fld struct{ Open func() *q.T }\n";
    let files = [SHARED[0], SHARED[1], ("o/o.go", o)];
    let import = |body: &str| format!("import (\n\t\"example/o\"\n)\n\n{body}");
    let case = [
        // Own field against the method of an embed.
        import("type sA struct {\n\to.Low\n\tOpen func() *Other\n}\n\nfunc A(s *sA) { s.Open().Run() }"),
        // Field of an embed against a method two levels down.
        import("type eB struct {\n\to.Mid\n\tOpen func() *Other\n}\n\ntype sB struct{ eB }\n\nfunc B(s *sB) { s.Open().Run() }"),
        // Own method against the field of an embed.
        import("type sC struct{ o.Fld }\n\nfunc (*sC) Open() *Other { return nil }\n\nfunc C(s *sC) { s.Open().Run() }"),
        // Method of an embed against a field two levels down.
        import("type eD struct{ o.Fld }\n\nfunc (*eD) Open() *Other { return nil }\n\ntype sD struct{ eD }\n\nfunc D(s *sD) { s.Open().Run() }"),
        import("type sF struct {\n\to.Low\n\tOpen func() *Other\n}\n\ntype aF = sF\n\nfunc F(s *aF) { s.Open().Run() }"),
        import("type sE struct {\n\to.Low\n\tOpen func() *Other\n}\n\nfunc E(s *sE) {\n\tr := s.Open()\n\tr.Run()\n}"),
    ];
    answers(
        &files,
        &[""],
        &[
            (&case[0], "s.Open().Run()", OTHER_RUN),
            (&case[1], "s.Open().Run()", OTHER_RUN),
            (&case[2], "s.Open().Run()", OTHER_RUN),
            (&case[3], "s.Open().Run()", OTHER_RUN),
            // Known limit: the reader follows no field behind an alias of a struct.
            (&case[4], "s.Open().Run()", KEPT),
            (&case[5], "r.Run()", OTHER_RUN),
        ],
    );
}

/// A method hides the field of an embed also where the method itself is not certain: one declaration
/// per build, a result without a name, a package with one file unread, an interface beside it.
#[test]
fn control_an_uncertain_method_hides_the_field() {
    let o = "package o\n\nimport \"example/q\"\n\ntype Fld struct{ Open func() *q.T }\n\n\
        type Own struct{ Fld }\n\ntype Up struct{ Own }\n\n\
        type Nameless struct{ Fld }\n\nfunc (*Nameless) Open() struct{ *R } { return struct{ *R }{} }\n\n\
        type R struct{}\n\nfunc (*R) Run() {}\n\ntype Opener interface{ Open() struct{ *R } }\n\n\
        type Beside struct {\n\tOpener\n\tDeep\n}\n\ntype Deep struct{ Fld }\n\n\
        type Gen[E any] struct{ Fld }\n\nfunc (*Gen[E]) Open() *R { return nil }\n\n\
        type R2 struct{}\n\nfunc (*R2) Run() {}\n\ntype Per[E any] struct{ Fld }\n\n\
         type OverGen struct{ Gen[int] }\n\ntype InGen[E any] struct{ Own }\n\n\
        type ByAlias struct{ Fld }\n\ntype Alias = ByAlias\n\nfunc (Alias) Open() *R { return nil }\n\n\
        type ByPointer struct{ Fld }\n\ntype Pointer = *ByPointer\n\nfunc (Pointer) Open() *R { return nil }\n\n\
        type Writes struct{ Open func() *q.T }\n";
    let open = |tag: &str, of: &str| {
        format!(
            "{tag}package o\n\nfunc (*Own) Open() *{of} {{ return nil }}\n\n\
             func (*Per[E]) Open() *{of} {{ return nil }}\n"
        )
    };
    let (one, two) = (
        open("//go:build x\n\n", "R"),
        open("//go:build !x\n\n", "R2"),
    );
    let calls = [
        ("*o.Own", "s1"),
        ("*o.Up", "s2"),
        ("*o.Nameless", "s3"),
        ("*o.Beside", "s4"),
        ("*o.Gen[int]", "s5"),
        ("*o.OverGen", "s6"),
        ("*o.InGen[int]", "s7"),
        ("*o.Per[int]", "s8"),
        ("*o.ByAlias", "s9"),
        ("*o.ByPointer", "s10"),
        // The struct writes the field, so a method of another type does not matter.
        ("*o.Writes", "own"),
    ];
    let body: String = calls
        .iter()
        .map(|(ty, s)| format!("func f{s}({s} {ty}) {{ {s}.Open().Run() }}\n\nfunc g{s}({s} {ty}) {{\n\tv{s} := {s}.Open\n\tv{s}().Run()\n}}\n\n"))
        .collect();
    let use_go = format!("package a\n\nimport \"example/o\"\n\n{body}");
    let more = [
        ("o/o.go", o),
        ("o/x.go", &one),
        ("o/y.go", &two),
        ("a/use.go", &use_go),
    ];
    let files: Vec<_> = SHARED.iter().copied().chain(more).collect();
    let built = vetted(&files, &["", "x"]);
    let mut wrong = Vec::new();
    for (_, s) in calls {
        for call in [format!("{s}.Open().Run()"), format!("v{s}().Run()")] {
            let targets = built.ask("a/use.go", &call).0;
            if targets.iter().any(|t| t == "T q/q.go exact") != (s == "own") {
                wrong.push(call);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// What is not read: types outside the repository or without a name, and values that no type of the
/// program's text is written for.
#[test]
fn limits() {
    answers(
        WITH_F,
        &[""],
        &[
            (
                "func newA() *q.T { return nil }\n\nfunc A() {\n\tf := newA\n\tf().Run()\n}",
                "f().Run()",
                KEPT,
            ),
            (
                "func B(v any) {\n\tif f, ok := v.(func() *q.T); ok {\n\t\tf().Run()\n\t}\n}",
                "f().Run()",
                KEPT,
            ),
            ("func B2(v any) {\n\tswitch f := v.(type) {\n\tcase func() *q.T:\n\t\tf().Run()\n\t}\n}", "f().Run()", KEPT),
            (
                "func C(f func() struct{ *q.T }) { f().Run() }",
                "f().Run()",
                KEPT,
            ),
            ("func D(f func() (*q.T)) { f().Run() }", "f().Run()", T_RUN),
            ("func E(f (func() *q.T)) { f().Run() }", "f().Run()", KEPT),
            (
                "func G(c chan func() *q.T) { (<-c)().Run() }",
                "(<-c)().Run()",
                KEPT,
            ),
            (
                "func H() { (*q.Srv).Get(nil).Run() }",
                "(*q.Srv).Get(nil).Run()",
                KEPT,
            ),
            (
                "func I(f func(func() *Other) *q.T) { f(nil).Run() }",
                "f(nil).Run()",
                T_RUN,
            ),
        ],
    );
}

/// One more file, or another tag: what the types mean has to be the same in every build.
#[test]
fn control_a_type_per_build() {
    let run = |ty: &str| format!("func (*{ty}) Run() {{}}\n");
    let two = |path: &'static str, here: &str, there: &str| {
        let of = |tag: &str, body: &str| {
            format!("{tag}package b\n\nimport \"example/q\"\n\nvar _ q.T\n\n{body}")
        };
        [
            (format!("b/{path}_x.go"), of(LINUX, here)),
            (format!("b/{path}_y.go"), of(NOT_LINUX, there)),
        ]
    };
    let mut files: Vec<(String, String)> = WITH_F
        .iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect();
    // The result, the struct with the field, the named function type, the variable, an alias.
    files.extend(two(
        "res",
        &format!("type Res struct{{}}\n\n{}", run("Res")),
        &format!("type Res struct{{ N int }}\n\n{}", run("Res")),
    ));
    files.extend(two(
        "str",
        "type Str struct{ Open func() *q.T }\n",
        "type Str struct{ Open func() *Oth }\n",
    ));
    files.extend(two(
        "fun",
        "type Fun func() *q.T\n",
        "type Fun func() *Oth\n",
    ));
    files.extend(two(
        "var",
        "var Var = func() *q.T { return nil }\n",
        "var Var = func() *Oth { return nil }\n",
    ));
    files.extend(two("ali", "type Ali = q.T\n", "type Ali = Oth\n"));
    files.extend(two(
        "met",
        "func (*Has) Get() *q.T { return nil }\n",
        "func (*Has) Get() *Oth { return nil }\n",
    ));
    files.extend(two(
        "mix",
        "func Mix() *q.T { return nil }\n",
        "var Mix = func() *Oth { return nil }\n",
    ));
    files.push((
        "b/b.go".into(),
        format!(
            "package b\n\ntype Oth struct{{}}\n\n{}\ntype Has struct{{}}\n",
            run("Oth")
        ),
    ));
    let bodies = [
        ("func A(f func() *b.Res) { f().Run() }", "f().Run()"),
        ("func B(s *b.Str) { s.Open().Run() }", "s.Open().Run()"),
        ("func C(f b.Fun) { f().Run() }", "f().Run()"),
        ("func D() { b.Var().Run() }", "b.Var().Run()"),
        ("func G() { b.Mix().Run() }", "b.Mix().Run()"),
        ("func E(f func() *b.Ali) { f().Run() }", "f().Run()"),
        (
            "func F(h *b.Has) {\n\tget := h.Get\n\tget().Run()\n}",
            "get().Run()",
        ),
    ];
    for (n, (body, _)) in bodies.iter().enumerate() {
        files.push((
            format!("a/use{n}.go"),
            format!("package a\n\nimport \"example/b\"\n\n{body}\n"),
        ));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(p, s)| (p.as_str(), s.as_str()))
        .collect();
    let built = vetted(&files, &["", "linux"]);
    for (n, (_, call)) in bodies.iter().enumerate() {
        let (targets, _) = built.ask(&format!("a/use{n}.go"), call);
        assert!(
            !targets.iter().any(|t| t.ends_with(" exact")),
            "{call}: {targets:?}"
        );
    }
}

/// A generic type that implements the interface is not among the implementers, so nothing is certain.
#[test]
fn control_an_interface_with_a_generic_implementer() {
    let g =
        "package g\n\ntype Goer interface{ Do() }\n\ntype One struct{}\n\nfunc (One) Do() {}\n\n\
        type Gen[T any] struct{ v T }\n\nfunc (*Gen[T]) Do() {}\n\nvar _ Goer = &Gen[int]{}\n";
    let body = "package a\n\nimport \"example/g\"\n\nvar maker = func() g.Goer { return &g.Gen[int]{} }\n\n\
        var stored = maker()\n\nfunc A(f func() g.Goer) { f().Do(); maker().Do(); stored.Do() }\n";
    let built = vetted(
        &[SHARED[0], SHARED[1], ("g/g.go", g), ("a/use.go", body)],
        &[""],
    );
    for call in ["f().Do()", "maker().Do()", "stored.Do()"] {
        let (targets, _) = built.ask("a/use.go", call);
        let certain = targets.iter().any(|t| t.ends_with(" exact"));
        assert!(!certain, "{call}: {targets:?}");
    }
}

/// Go ends the field at the comment with a line break, so `T` is an embed and `Open` gives nothing. A dot
/// import of the file that writes the function type can supply the name.
#[test]
fn control_a_file_that_does_not_say_which_type_is_meant() {
    let misread = "package b\n\nimport \"example/q\"\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\n\
        type S struct {\n\tOpen func() /*\n\t*/ T\n}\n\ntype H struct{ Get func() *q.T }\n";
    let dot = "package d\n\nimport . \"example/q\"\n\ntype S struct{ Open func() *T }\n";
    let use_b = "package a\n\nimport \"example/b\"\n\nfunc A(h *b.H) { h.Get().Run() }\n";
    let use_d = "package a\n\nimport \"example/d\"\n\nfunc B(s *d.S) { s.Open().Run() }\n";
    let built = vetted(
        &[
            SHARED[0],
            SHARED[1],
            ("b/b.go", misread),
            ("d/d.go", dot),
            ("a/b.go", use_b),
            ("a/d.go", use_d),
        ],
        &[""],
    );
    all(
        &built,
        &[
            ("a/b.go", "h.Get().Run()", KEPT),
            ("a/d.go", "s.Open().Run()", KEPT),
        ],
    );
}

/// A review must have read every file of the package that holds the field, of the one that writes the
/// function type, and of the one that declares its result.
#[test]
fn a_review_of_a_part_of_a_package_leaves_the_call_open() {
    let v = "package v\n\nimport \"example/o\"\n\ntype S struct{ Open o.Opener }\n";
    let o = "package o\n\nimport \"example/q\"\n\ntype Opener func() *q.T\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A(s *v.S) { s.Open().Run() }\n";
    let files = [
        ("q/q.go", Q),
        ("q/more.go", "package q\n"),
        ("o/o.go", o),
        ("o/more.go", "package o\n"),
        ("v/v.go", v),
        ("v/more.go", "package v\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let optional = ["q/more.go", "o/more.go", "v/more.go"];
    let of = |without: &str| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "q/q.go", "o/o.go", "v/v.go"];
        reviewed.extend(optional.iter().filter(|file| **file != without));
        let call = ("a/use.go", use_go, "s.Open().Run()");
        reviewed_answer(root.path(), &reviewed, &optional, call).0
    };
    assert_eq!(of(""), ["T q/q.go exact"]);
    for without in optional {
        assert_eq!(of(without), ["drop MultiOwnerCollision"], "{without}");
    }
}

/// A method value of a method that stands in a file for some builds only.
#[test]
fn control_a_method_value_per_build() {
    let b = "package b\n\ntype B struct{}\n";
    let get = "//go:build x\n\npackage b\n\nimport \"example/q\"\n\nfunc (*B) Get() *q.T { return nil }\n";
    let use_go =
        "package a\n\nimport \"example/b\"\n\nfunc A(v *b.B) {\n\tget := v.Get\n\tget().Run()\n}\n";
    for (get, is) in [(get, KEPT), (&get[13..], T_RUN)] {
        let more = [("b/b.go", b), ("b/get.go", get), ("a/use.go", use_go)];
        let files: Vec<_> = SHARED.iter().copied().chain(more).collect();
        all(&vetted(&files, &["x"]), &[("a/use.go", "get().Run()", is)]);
    }
}

/// `range` over a function (Go 1.23) gives what the function passes on, not its result.
#[test]
fn control_a_range_over_a_function() {
    let use_go = "package a\n\nimport \"example/q\"\n\ntype seq func(func(*q.T) bool)\n\n\
        func A(f func(func(*q.T) bool)) {\n\tfor t := range f {\n\t\tt.Run()\n\t}\n}\n\n\
        func B(f seq) {\n\tfor u := range f {\n\t\tu.Run()\n\t}\n}\n";
    let built = program(&[SHARED[0], SHARED[1], ("a/use.go", use_go)]);
    for call in ["t.Run()", "u.Run()"] {
        assert_eq!(built.ask("a/use.go", call).0, ["drop MultiOwnerCollision"]);
    }
}
