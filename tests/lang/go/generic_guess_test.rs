//! A generic function whose result an older reader could not read (#1257): it took the type `Bag` of
//! `b := NewBag(1)` from the name of the function. A result that is proved takes the place of
//! this guess, also of a certain one; without a proof the guess stays, right or wrong.

use super::call_answers::reviewed_answer;
use super::element_receiver_test::{answers, write};
use super::generic_type_test::WITH_G;
use super::promoted_result_test::{all, vetted, Is};
use super::test_support::load_graph;

/// Every type has `Hit`, and `Bag` and `Cart` promote a second one.
const OWN: &str = "package a\n\ntype Base struct{}\n\nfunc (Base) Hit() {}\n\n\
    type Bag[T any] struct{ Base }\n\nfunc (Bag[T]) Hit() {}\n\n\
    type Real[T any] struct{ v T }\n\nfunc (Real[T]) Hit() {}\n\n\
    type Cart[T any] struct{ Base }\n\nfunc (Cart[T]) Hit() {}\n\n\
    type Plain struct{}\n\nfunc (Plain) Hit() {}\n\ntype Box struct{}\n\nfunc (Box) Hit() {}\n\n\
    type Crate struct{}\n\nfunc (Crate) Hit() {}\n\ntype Hitter interface{ Hit() }\n\n";
const REAL: Is = Is::Direct("Real[T] a/own.go");
const PLAIN: Is = Is::Direct("Plain a/own.go");
const BOX: Is = Is::Direct("Box a/own.go");

#[test]
fn a_proved_result_takes_the_place_of_the_guess() {
    let new = "func NewBag[T any](t T) Real[T] { return Real[T]{} }\n\n\
        func NewCart[T any](t T) Plain { return Plain{} }\n\n\
        func NewBox[T any](t T) Real[T] { return Real[T]{} }\n\n\
        func NewCrate[T any]() (Plain, error) { return Plain{}, nil }\n\n\
        func NewReal[T any](t T) Real[T] { return Real[T]{} }\n\n\
        func NewPlain[T any](t T) Plain { return Plain{} }\n\n\
        type Real2 struct{}\n\nfunc (Real2) Hit() {}\n\n\
        func NewReal2[T any]() *Real[T] { return nil }\n\n\
        type Box2 struct{}\n\nfunc (Box2) Hit() {}\n\n\
        func NewBox2[T any]() *Real[T] { return nil }\n\n\
        type Under struct{ Plain }\n\nfunc MakeTwo[T any](t T) (Real[T], Plain) { panic(0) }\n\n\
        type Box3 struct{}\n\nfunc (Box3) Hit() {}\n\n\
        func NewBox3[T any](t T) Under { return Under{} }\n\n\
        var one, two = MakeTwo[int](1)\n\nvar asserted = any(Real[int]{}).(Real[int])\n";
    let own = format!("{OWN}{new}");
    answers(
        &[("a/own.go", own.as_str())],
        &[""],
        &[
            (
                "func A() {\n\tb := NewBag(1)\n\tb.Hit()\n}",
                "b.Hit()",
                REAL,
            ),
            (
                "func B() {\n\tc := NewCart(1)\n\tc.Hit()\n}",
                "c.Hit()",
                PLAIN,
            ),
            // The grammar takes `F[A]()` for a call of an element.
            (
                "func I() {\n\td := NewBox[int](1)\n\td.Hit()\n}",
                "d.Hit()",
                REAL,
            ),
            (
                "func J() {\n\tr := NewReal2[int]()\n\tr.Hit()\n}",
                "r.Hit()",
                REAL,
            ),
            (
                "func K() {\n\td, _ := NewCrate[int]()\n\td.Hit()\n}",
                "d.Hit()",
                PLAIN,
            ),
            (
                "func L() {\n\td := NewBox2[int]()\n\td.Hit()\n}",
                "d.Hit()",
                REAL,
            ),
            (
                "func M() {\n\tvar d = NewBox2[[]int]()\n\td.Hit()\n}",
                "d.Hit()",
                REAL,
            ),
            // The guess `Box` is certain, and wrong.
            (
                "func C() {\n\td := NewBox(1)\n\td.Hit()\n}",
                "d.Hit()",
                REAL,
            ),
            (
                "func D() {\n\tvar d = NewBox(1)\n\td.Hit()\n}",
                "d.Hit()",
                REAL,
            ),
            (
                "func E() {\n\tr := NewReal(1)\n\tr.Hit()\n}",
                "r.Hit()",
                REAL,
            ),
            (
                "func F() {\n\tp := NewPlain(1)\n\tp.Hit()\n}",
                "p.Hit()",
                PLAIN,
            ),
            // The proved type promotes the method.
            (
                "func N() {\n\td := NewBox3(1)\n\td.Hit()\n}",
                "d.Hit()",
                PLAIN,
            ),
            // Two results of a call that the grammar takes for a conversion.
            (
                "func O() {\n\ta, _ := MakeTwo[int](1)\n\ta.Hit()\n}",
                "a.Hit()",
                REAL,
            ),
            (
                "func P() {\n\tvar _, b = MakeTwo[int](1)\n\tb.Hit()\n}",
                "b.Hit()",
                PLAIN,
            ),
            ("func Q() { one.Hit() }", "one.Hit()", REAL),
            ("func R() { two.Hit() }", "two.Hit()", PLAIN),
            ("func S() { asserted.Hit() }", "asserted.Hit()", REAL),
            ("func G() {\n\td := Box{}\n\td.Hit()\n}", "d.Hit()", BOX),
            // The value of `d` is not the call that gave the outer one.
            (
                "func H() {\n\td := NewBox(1)\n\t{\n\t\td := Box{}\n\t\td.Hit()\n\t}\n\t_ = d\n}",
                "d.Hit()",
                BOX,
            ),
        ],
    );
}

/// A right guess keeps the record that it has: only another target is replaced.
#[test]
fn a_right_guess_keeps_its_record() {
    let own = format!("{OWN}func NewPlain[T any](t T) Plain {{ return Plain{{}} }}\n");
    let use_go = "package a\n\nfunc F() {\n\tp := NewPlain(1)\n\tp.Hit()\n}\n";
    let built = vetted(&[("a/own.go", own.as_str()), ("a/use.go", use_go)], &[""]);
    let records = built.records("a/use.go", "", "p.Hit()");
    assert!(
        records.len() == 1 && records[0].contains("ConstructorLocal Exact"),
        "{records:?}"
    );
}

/// Known limit: a result that is an interface, or the type argument, takes no place.
#[test]
fn control_a_result_that_is_not_read_leaves_the_guess() {
    let new = "func NewBox[T any](t T) Hitter { return nil }\n\n\
        func NewCrate[T Hitter](t T) T { return t }\n";
    let own = format!("{OWN}{new}");
    answers(
        &[("a/own.go", own.as_str())],
        &[""],
        &[
            ("func A() {\n\tb := NewBox(1)\n\tb.Hit()\n}", "b.Hit()", BOX),
            (
                "func B() {\n\tc := NewCrate(Plain{})\n\tc.Hit()\n}",
                "c.Hit()",
                Is::Direct("Crate a/own.go"),
            ),
        ],
    );
}

/// The result is another one in each build.
#[test]
fn control_a_result_that_a_build_changes_leaves_the_guess() {
    let of = |tag: &str, result: &str| {
        format!(
            "//go:build {tag}\n\npackage a\n\n\
             func NewBox[T any](t T) (out {result}) {{ return }}\n"
        )
    };
    let (linux, rest) = (of("linux", "Real[T]"), of("!linux", "Plain"));
    let same = of("!linux", "Real[T]");
    let use_go = "package a\n\nfunc A() {\n\tb := NewBox(1)\n\tb.Hit()\n}\n";
    for rest in [rest, same] {
        let files = [
            ("a/own.go", OWN),
            ("a/new_linux.go", linux.as_str()),
            ("a/new_rest.go", rest.as_str()),
            ("a/use.go", use_go),
        ];
        all(&vetted(&files, &[""]), &[("a/use.go", "b.Hit()", BOX)]);
    }
}

/// A file of the package that the review did not load can declare `NewBox` for another build.
#[test]
fn a_part_of_the_package_leaves_the_guess() {
    let own = format!("{OWN}func NewBox[T any](t T) Real[T] {{ return Real[T]{{}} }}\n");
    let use_go = "package a\n\nfunc A() {\n\tb := NewBox(1)\n\tb.Hit()\n}\n";
    let files = [
        ("a/own.go", own.as_str()),
        ("a/use.go", use_go),
        ("a/more.go", "package a\n"),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let ask = |reviewed: &[&str]| {
        let call = ("a/use.go", use_go, "b.Hit()");
        reviewed_answer(root.path(), reviewed, &["a/more.go"], call).0
    };
    let whole = ask(&["a/own.go", "a/use.go", "a/more.go"]);
    assert_eq!(whole, ["Real[T] a/own.go exact"]);
    assert_eq!(ask(&["a/own.go", "a/use.go"]), ["Box a/own.go exact"]);
}

/// The result is a type of another module, and Go may take another copy of that.
#[test]
fn an_import_that_is_not_proved_leaves_the_guess() {
    let host = "package host\n\nimport \"example.test/dep\"\n\ntype Box struct{}\n\n\
        func (Box) Hit() {}\n\nfunc NewBox[T any](t T) dep.Real[T] { return dep.Real[T]{} }\n\n\
        func A() {\n\tb := NewBox(1)\n\tb.Hit()\n}\n";
    let dep = "package dep\n\ntype Real[T any] struct{ v T }\n\nfunc (Real[T]) Hit() {}\n";
    let app = "module example.test/app\n\ngo 1.22\n";
    let ask = |host: &str, files: &[(&str, &str)]| {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), app, files);
        let graph = load_graph(root.path());
        super::call_answers::answer(&graph, host, "host.go", "b.Hit()").0
    };
    let dev = "module example.test/dep\n\ngo 1.22\n";
    let open = ask(
        host,
        &[("host.go", host), ("dev/go.mod", dev), ("dev/dep.go", dep)],
    );
    assert_eq!(open, ["Box host.go exact"]);
    let host = host.replace("example.test/dep", "example.test/app/dep");
    let closed = ask(&host, &[("host.go", &host), ("dep/dep.go", dep)]);
    assert_eq!(closed, ["Real[T] dep/dep.go exact"]);
}

/// The guess belongs to the plain reader too: a literal, a method or another package is no guess.
#[test]
fn control_only_the_name_of_a_function_is_a_guess() {
    answers(
        WITH_G,
        &[""],
        &[(
            "type Box struct{}\n\nfunc (Box) Run() {}\n\nfunc A() {\n\tb := &Box{}\n\tb.Run()\n\t_ = q.NewBox[int]\n}",
            "b.Run()",
            Is::Direct("Box a/case0.go"),
        )],
    );
}
