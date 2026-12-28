//! Which calls on instances of generic types are not read, and why (#1257). What is read stands in
//! `generic_type_test.rs`, whose programs these are.

use super::call_answers::{program, reviewed_answer};
use super::element_receiver_test::{answers, write, KEPT, OTHER, OTHER_RUN, T_RUN};
use super::generic_type_test::{BOX_RUN, WITH_G};
use super::promoted_result_test::{all, vetted, Is};

/// No target: the receiver has a type that no reader takes.
const GONE: Is = Is::Dropped("ExternalReceiver");
const NO_SELECTOR: Is = Is::Dropped("ConcreteReceiverNoSelector");

/// `T` is the type parameter of the methods of `Box`, and a type of package `q`.
#[test]
fn control_a_type_that_the_type_arguments_give_is_not_read() {
    answers(
        WITH_G,
        &[""],
        &[
            (
                "func A(b *q.Box[*Other]) { b.Val.Run() }",
                "b.Val.Run()",
                GONE,
            ),
            (
                "func C(b *q.Box[*Other]) { b.Vals[0].Run() }",
                "b.Vals[0].Run()",
                KEPT,
            ),
            (
                "func G(r q.Rows[*Other]) { r[0].Run() }",
                "r[0].Run()",
                KEPT,
            ),
            (
                "func H(r q.Rows[*Other]) {\n\tfor _, o := range r {\n\t\to.Run()\n\t}\n}",
                "o.Run()",
                KEPT,
            ),
            // The element is the instance, and its field the argument.
            (
                "func I(bs []q.Box[*Other]) { bs[0].Val.Run() }",
                "bs[0].Val.Run()",
                KEPT,
            ),
        ],
    );
}

/// Known limit: only a written type is followed to an instance, not a value that gives one, and
/// what comes behind an instance has to be an instance too.
#[test]
fn values_that_give_an_instance_are_left_open() {
    let hold = "package a\n\nimport \"example/q\"\n\ntype holder struct{ box q.Box[int] }\n\n\
        func held() *holder { return nil }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/hold.go", hold)];
    answers(
        &shared,
        &[""],
        &[
            (
                "func A() {\n\tb := q.NewBox[int]()\n\tb.Run()\n}",
                "b.Run()",
                KEPT,
            ),
            (
                "func B() {\n\tb := q.BoxOf[int](1)\n\tb.Run()\n}",
                "b.Run()",
                KEPT,
            ),
            (
                "func C() {\n\tb := &q.Box[int]{}\n\tb.Run()\n}",
                "b.Run()",
                KEPT,
            ),
            (
                "func D() { (&q.Box[int]{}).Run() }",
                "(&q.Box[int]{}).Run()",
                KEPT,
            ),
            (
                "func E() {\n\tb := new(q.Box[int])\n\tb.Run()\n}",
                "b.Run()",
                KEPT,
            ),
            (
                "func F(r []int) { q.Rows[int](r).Go() }",
                "q.Rows[int](r).Go()",
                KEPT,
            ),
            (
                "func G() {\n\tbs := []q.Box[int]{{}}\n\tbs[0].Run()\n}",
                "bs[0].Run()",
                KEPT,
            ),
            (
                "func H() {\n\tbs := make(map[int]*q.Box[int])\n\tbs[0].Run()\n}",
                "bs[0].Run()",
                KEPT,
            ),
            (
                "func I() {\n\th := &holder{}\n\th.box.Run()\n}",
                "h.box.Run()",
                GONE,
            ),
            ("func J() { held().box.Run() }", "held().box.Run()", KEPT),
            (
                "func K(b *q.Box[int]) { b.Same().Run() }",
                "b.Same().Run()",
                KEPT,
            ),
            ("func L() { q.Made.Run() }", "q.Made.Run()", KEPT),
            ("func M() { q.Plain.Run() }", "q.Plain.Run()", KEPT),
            (
                "var mine q.Box[int]\n\nfunc N() { mine.Run() }",
                "mine.Run()",
                GONE,
            ),
            (
                "func O() {\n\tb := q.Plain\n\tb.Next.Run()\n}",
                "b.Next.Run()",
                KEPT,
            ),
            ("func P(b *q.Box[int]) { b.Log.Run() }", "b.Log.Run()", GONE),
            (
                "func Q(b *q.Box[int]) { b.Ts[0].Run() }",
                "b.Ts[0].Run()",
                KEPT,
            ),
            ("func R(l q.Logs[int]) { l[0].Run() }", "l[0].Run()", KEPT),
        ],
    );
}

/// The name of a type parameter, a type of a function or a variable hides the type of the package.
#[test]
fn a_nearer_name_is_not_the_generic_type() {
    let own = "package a\n\nimport \"example/q\"\n\ntype R interface{ Run() }\n\n\
        type set[E any] struct{ v E }\n\nfunc (*set[E]) Run() {}\n\ntype K struct{}\n\n\
        func (K) Run() {}\n\ntype alias = q.Box[int]\n\n\
        type odd[alias R] struct {\n\tv  alias\n\tvs []alias\n}\n\ntype odds[alias R] []alias\n\n\
        type hides[set R] struct{ v set }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    let mine = Is::Direct("set[E] a/own.go");
    answers(
        &shared,
        &[""],
        &[
            ("func A[set R](s set) { s.Run() }", "s.Run()", GONE),
            ("func B[K R](s *set[K], k K) { k.Run() }", "k.Run()", GONE),
            ("func C[K R](s *set[K], k K) { s.Run() }", "s.Run()", mine),
            ("func E() {\n\ttype alias = *Other\n\tvar o alias\n\to.Run()\n}", "o.Run()", GONE),
            ("func F[alias R](o alias) { o.Run() }", "o.Run()", GONE),
            // The type parameters of a receiver, and those of the struct that writes the field.
            (
                "func (*odd[alias]) M(o alias) { o.Run() }",
                "o.Run()",
                GONE,
            ),
            ("func O(o odd[*Other]) { o.v.Run() }", "o.v.Run()", GONE),
            (
                "func P(o odd[*Other]) { o.vs[0].Run() }",
                "o.vs[0].Run()",
                KEPT,
            ),
            (
                "func Q(o odds[*Other]) { o[0].Run() }",
                "o[0].Run()",
                KEPT,
            ),
            ("func S(o hides[*Other]) { o.v.Run() }", "o.v.Run()", GONE),
            // A map of functions, not a conversion to an instance of `set`.
            ("func G(set map[int]func(int) *Other, k int) { set[k](1).Run() }", "set[k](1).Run()", KEPT),
            ("func H(set map[int]func(int) *Other, k int) {\n\to := set[k](1)\n\to.Run()\n}", "o.Run()", KEPT),
            ("var fns map[int]func(int) *Other\n\nfunc I(k int) { fns[k](1).Run() }", "fns[k](1).Run()", KEPT),
            // Neither `new` nor `set` is the one of the package here: this calls a function.
            (
                "func J(o *Other) {\n\tset := []int{0}\n\tnew := func(int) *Other { return o }\n\tnew(set[0]).Run()\n}",
                "new(set[0]).Run()",
                KEPT,
            ),
        ],
    );
}

/// The interface of an instance has implementers only for its arguments, and a type defined by an
/// instance has none of its methods.
#[test]
fn interfaces_and_defined_types_keep_their_answers() {
    let own = "package a\n\nimport \"example/q\"\n\ntype def q.Box[int]\n\nfunc (*def) Go() {}\n\n\
        type emb struct{ *q.Box[int] }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(r q.Repo[int]) { r.Run() }", "r.Run()", GONE),
            (
                "func B(rs []q.Repo[int]) { rs[0].Run() }",
                "rs[0].Run()",
                KEPT,
            ),
            ("func C(d *def) { d.Next.Run() }", "d.Next.Run()", GONE),
            ("func D(e *emb) { e.Box.Run() }", "e.Box.Run()", BOX_RUN),
            ("func E(d *def) { d.Go() }", "d.Go()", GONE),
        ],
    );
}

/// `gen[E]` has the methods of `face` too, and prism knows only plain types as implementers. So an
/// interface behind a generic step has no certain answer; the last row has no such step.
#[test]
fn control_an_interface_behind_a_generic_step_is_left_open() {
    let own = "package a\n\ntype face interface{ Face() }\n\ntype plain struct{}\n\n\
        func (plain) Face() {}\n\ntype gen[E any] struct{ f face }\n\nfunc (gen[E]) Face() {}\n\n\
        type faces[E any] []face\n\ntype two[E any] struct{ fs []face }\n\n\
        type emb struct{ gen[int] }\n\nvar held gen[int]\n\n\
        func last() face { return gen[int]{} }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(g gen[int]) { g.f.Face() }", "g.f.Face()", GONE),
            (
                "func B(fs faces[int]) { fs[0].Face() }",
                "fs[0].Face()",
                KEPT,
            ),
            (
                "func C(t two[int]) { t.fs[0].Face() }",
                "t.fs[0].Face()",
                KEPT,
            ),
            ("func D(e emb) { e.f.Face() }", "e.f.Face()", GONE),
            (
                "func E(es []emb) { es[0].f.Face() }",
                "es[0].f.Face()",
                KEPT,
            ),
            ("func F() { held.f.Face() }", "held.f.Face()", GONE),
            (
                "func H() { last().Face() }",
                "last().Face()",
                Is::Iface(&["plain a/own.go"]),
            ),
        ],
    );
}

/// Go 1.24, which the check with `go vet` does not ask for.
#[test]
fn control_a_generic_alias_is_not_followed() {
    let use_go = "package a\n\nimport \"example/q\"\n\ntype G[E any] = q.Box[E]\n\n\
        type H[E any] = E\n\nfunc A(g G[int]) { g.Run() }\n\nfunc B(h H[*Other]) { h.Run() }\n";
    let mut files = WITH_G.to_vec();
    files.push(("a/use.go", use_go));
    all(
        &program(&files),
        &[("a/use.go", "g.Run()", GONE), ("a/use.go", "h.Run()", GONE)],
    );
}

/// A type, a method or an alias of one build only is no certain answer in another.
#[test]
fn every_build_of_the_caller_has_the_declarations() {
    let linux = "//go:build linux\n\npackage v\n\n";
    let rest = "//go:build !linux\n\npackage v\n\n";
    let two = |body: &str| (format!("{linux}{body}"), format!("{rest}{body}"));
    let mut ty = two("type One[E any] struct{}\n\nfunc (One[E]) Run() {}\n\ntype Al = Any[int]\n");
    ty.1 = ty.1.replace("Al = Any", "Al = One");
    let method = two("func (Any[E]) Go() {}\n");
    let any = "package v\n\ntype Any[E any] struct{}\n\nfunc (Any[X]) Run() {}\n";
    let in_test = "package v\n\nfunc (Any[Y]) Do(int) {}\n\nfunc use(a Any[int]) { a.Do(1) }\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A(o v.One[int]) { o.Run() }\n\n\
        func B(a v.Any[int]) { a.Go() }\n\nfunc C(al v.Al) { al.Run() }\n\n\
        func D(a v.Any[int]) { a.Run() }\n";
    let mut files = WITH_G.to_vec();
    files.extend([
        ("v/any.go", any),
        ("v/a_linux.go", ty.0.as_str()),
        ("v/a_rest.go", ty.1.as_str()),
        ("v/m_linux.go", method.0.as_str()),
        ("v/m_rest.go", method.1.as_str()),
        ("v/v_test.go", in_test),
        ("a/use.go", use_go),
    ]);
    let built = vetted(&files, &[""]);
    all(
        &built,
        &[
            ("a/use.go", "o.Run()", GONE),
            ("a/use.go", "a.Go()", GONE),
            ("a/use.go", "al.Run()", GONE),
            ("a/use.go", "a.Run()", Is::Direct("Any[X] v/any.go")),
            ("v/v_test.go", "a.Do(1)", Is::Direct("Any[Y] v/v_test.go")),
        ],
    );
}

/// Known limit, older than the reader of instances: two builds declare the method of the own
/// receiver, and only the one whose type parameter has the caller's name is found.
#[test]
fn control_an_own_method_of_two_builds_with_two_spellings() {
    let any = "package v\n\ntype Any[E any] struct{}\n\nfunc (a Any[E]) Both() { a.Go() }\n";
    let of = |tag: &str, name: &str| {
        format!("//go:build {tag}\n\npackage v\n\nfunc (Any[{name}]) Go() {{}}\n")
    };
    let (linux, same, renamed) = (of("linux", "E"), of("!linux", "E"), of("!linux", "F"));
    for (rest, exact) in [(same, false), (renamed, true)] {
        let files = [
            ("v/any.go", any),
            ("v/m_linux.go", linux.as_str()),
            ("v/m_rest.go", rest.as_str()),
        ];
        let targets = vetted(&files, &[""]).ask("v/any.go", "a.Go()").0;
        let found = targets.iter().any(|t| t.ends_with(" exact"));
        assert_eq!(found, exact, "{targets:?}");
    }
}

/// The type has its own `Run` in one build only; the others take the one of the embedded type. The
/// second spelling is the caller's own: the older lookup finds that one, whatever the build (#1257).
#[test]
fn an_own_method_of_one_build_hides_a_promoted_one_there_only() {
    let set = |tag: &str| {
        format!(
            "{tag}package v\n\ntype Set[E any] struct{{ Base }}\n\n\
             func (s Set[K]) Call() {{ s.Run() }}\n"
        )
    };
    let own =
        |name: &str| format!("//go:build feature\n\npackage v\n\nfunc (Set[{name}]) Run() {{}}\n");
    let base = "package v\n\ntype Base struct{}\n\nfunc (Base) Run() {}\n";
    let (every, feature) = (set(""), set("//go:build feature\n\n"));
    for (caller, name, exact) in [
        (&every, "T", false),
        (&feature, "T", true),
        (&every, "K", true),
    ] {
        let own = own(name);
        let mut files = vec![("v/set.go", caller.as_str()), ("v/run.go", own.as_str())];
        files.push(("v/base.go", base));
        let targets = vetted(&files, &["feature"]).ask("v/set.go", "s.Run()").0;
        let found = targets.iter().any(|t| t.ends_with("v/run.go exact"));
        assert_eq!(found, exact, "{name}: {targets:?}");
    }
}

/// A review must have read every file of the package of the alias. A file of every build declares
/// `Box` and its `Run`, so no other file of `w` can.
#[test]
fn a_review_of_a_part_of_a_package_leaves_the_call_open() {
    let v = "package v\n\nimport \"example/w\"\n\ntype Al = w.Box[int]\n\ntype Bs struct{ L []*w.Box[int] }\n";
    let w = "package w\n\ntype Box[E any] struct{ v E }\n\nfunc (*Box[E]) Run() {}\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A(al v.Al, bs v.Bs) {\n\t\
        bs.L[0].Run()\n\tal.Run()\n}\n";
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
    let of = |without: &str, call: &str| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "v/v.go", "w/w.go"];
        reviewed.extend(optional.iter().filter(|file| **file != without));
        let call = ("a/use.go", use_go, call);
        reviewed_answer(root.path(), &reviewed, &optional, call).0
    };
    let run = ["Box[E] w/w.go exact"];
    let (element, al) = ("bs.L[0].Run()", "al.Run()");
    assert_eq!(of("", element), run);
    assert_eq!(of("", al), run);
    for without in optional {
        assert_eq!(
            of(without, element),
            ["drop MultiOwnerCollision"],
            "{without}"
        );
    }
    assert_eq!(of("v/more.go", al), ["drop ExternalReceiver"]);
    assert_eq!(of("w/more.go", al), run);
}

/// `Lock` is promoted into the generic type, and `Run` from an instance into a plain one. A
/// pointer method of the generic type hides the one that its embed gives.
#[test]
fn promoted_methods_keep_their_answers() {
    let own = "package a\n\nimport \"example/q\"\n\ntype mu struct{}\n\nfunc (*mu) Lock() {}\n\n\
        func (*mu) Hit() {}\n\ntype mu2 struct{}\n\nfunc (*mu2) Lock() {}\n\n\
        func (*mu2) Hit() {}\n\n\
        type held[E any] struct {\n\tmu\n\tv E\n}\n\nfunc (*held[E]) Hit() {}\n\n\
        type pool struct{ *q.Box[int] }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(h *held[int]) { h.Lock() }", "h.Lock()", GONE),
            ("func B(p *pool) { p.Run() }", "p.Run()", NO_SELECTOR),
            (
                "func C(h held[int]) { h.Hit() }",
                "h.Hit()",
                Is::Direct("held[E] a/own.go"),
            ),
        ],
    );
}

/// Two packages with a generic type of one name: the import decides.
#[test]
fn a_namesake_of_another_package_is_not_taken() {
    let v = "package v\n\ntype Box[E any] struct{ Next *Box[E] }\n\nfunc (*Box[E]) Run() {}\n\n\
        func (b *Box[K]) Own() { b.Run() }\n";
    let use_go = "package a\n\nimport (\n\t\"example/q\"\n\tw \"example/v\"\n)\n\n\
        func A(b *q.Box[int], c *w.Box[int]) {\n\tb.Run()\n\tc.Run()\n\tc.Next.Run()\n}\n";
    let mut files = WITH_G.to_vec();
    files.extend([("v/v.go", v), ("a/use.go", use_go)]);
    let other = Is::Direct("Box[E] v/v.go");
    all(
        &vetted(&files, &[""]),
        &[
            ("a/use.go", "b.Run()", BOX_RUN),
            ("a/use.go", "c.Run()", other),
            ("a/use.go", "c.Next.Run()", other),
            ("v/v.go", "b.Run()", other),
        ],
    );
}

/// The older readers' certain answers stay.
#[test]
fn control_a_plain_type_beside_a_generic_one() {
    answers(
        WITH_G,
        &[""],
        &[
            (
                "func A(o *Other, b *q.Box[int]) { o.Run() }",
                "o.Run()",
                OTHER_RUN,
            ),
            (
                "func B(m q.Mem) { m.Run() }",
                "m.Run()",
                Is::Direct("Mem q/g.go"),
            ),
            (
                "func C(ts []*q.T, b *q.Box[int]) { ts[0].Run() }",
                "ts[0].Run()",
                T_RUN,
            ),
        ],
    );
}

/// Known limit, older than the reader of instances: a function that no reader follows gives the type
/// whose name is in its own, `Bag` for `NewBag`. All three calls run a method of another type.
#[test]
fn control_a_type_guessed_from_the_name_of_a_generic_function() {
    let own = "package a\n\ntype Base struct{}\n\nfunc (Base) Hit() {}\n\n\
        type Bag[T any] struct{ Base }\n\nfunc (Bag[T]) Hit() {}\n\n\
        type Real[T any] struct{ v T }\n\nfunc (Real[T]) Hit() {}\n\n\
        type Cart[T any] struct{ Base }\n\nfunc (Cart[T]) Hit() {}\n\n\
        type Plain struct{}\n\nfunc (Plain) Hit() {}\n\ntype Box struct{}\n\nfunc (Box) Hit() {}\n\n\
        func NewBag[T any](t T) Real[T] { return Real[T]{} }\n\n\
        func NewCart[T any](t T) Plain { return Plain{} }\n\n\
        func NewBox[T any](t T) Real[T] { return Real[T]{} }\n";
    let base = Is::Direct("Base a/own.go");
    answers(
        &[("a/own.go", own)],
        &[""],
        &[
            (
                "func A() {\n\tb := NewBag(1)\n\tb.Hit()\n}",
                "b.Hit()",
                base,
            ),
            (
                "func B() {\n\tc := NewCart(1)\n\tc.Hit()\n}",
                "c.Hit()",
                base,
            ),
            (
                "func C() {\n\td := NewBox(1)\n\td.Hit()\n}",
                "d.Hit()",
                Is::Direct("Box a/own.go"),
            ),
        ],
    );
}
