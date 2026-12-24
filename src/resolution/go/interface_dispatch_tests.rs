//! The targets of a call on a Go interface value: every type whose methods satisfy the
//! interface, however a value of it is made (#1155). Go converts a value to an interface
//! implicitly, at any assignment, argument or return, so a list of the constructions seen in
//! the source says nothing about a type that is not on it.

use super::route_tests::edges;
use super::tests::{load_graph, write_files};
use crate::call_graph::CallGraph;
use crate::languages::Language;
use crate::type_provider::DispatchProvider;
use crate::type_providers::{go::GoTypeProvider, java::JavaTypeProvider};
use std::collections::{BTreeMap, BTreeSet};

const GO_MOD: &str = "module example.test/d\n\ngo 1.22\n";

/// `I`, a caller, and `Seen`, which is made by `Seen{}` with a value receiver.
const BASE: &str = "package app

type I interface{ M() }

func Run(i I) { i.M() }

type Seen struct{}

func (Seen) M() {}

func One() { Run(Seen{}) }
";

const SEEN: &str = "app/app.go:9 exact";

/// The edges of `Run`'s call beside a second file of the package.
fn beside(path: &str, source: &str) -> Vec<String> {
    let temp = tempfile::tempdir().unwrap();
    let files = [("go.mod", GO_MOD), ("app/app.go", BASE), (path, source)];
    write_files(temp.path(), &files);
    edges(&load_graph(temp.path()), "app/app.go", "i.M")
}

fn with(other: &str) -> Vec<String> {
    beside("app/other.go", other)
}

/// Each source compiles, and its value reaches `Run`: go runs line 3's method.
#[test]
fn an_implementer_is_a_target_however_its_value_is_made() {
    let rows = [
        (
            "`T{}` with a `*T` method",
            "package app
type T struct{}
func (*T) M() {}
var t = T{}
func Two() { Run(&t) }
",
        ),
        (
            "a conversion",
            "package app
type T int
func (T) M() {}
func Two() { Run(T(1)) }
",
        ),
        (
            "a function type's conversion",
            "package app
type T func()
func (T) M() {}
func Two() { Run(T(func() {})) }
",
        ),
        (
            "an alias",
            "package app
type T struct{}
func (T) M() {}
type U = T
func Two() { Run(U{}) }
",
        ),
        (
            "a nil pointer",
            "package app
type T struct{}
func (*T) M() {}
func Two() { Run((*T)(nil)) }
",
        ),
        (
            "an embedded field",
            "package app
type T struct{}
func (T) M() {}
type Outer struct{ T }
func Two() { Run(Outer{}.T) }
",
        ),
        (
            "a lower-case name",
            "package app
type t struct{}
func (t) M() {}
func Two() { Run(t{}) }
",
        ),
        (
            "a field's zero value",
            "package app
type T struct{}
func (T) M() {}
var s struct{ f T }
func Two() { Run(s.f) }
",
        ),
        (
            "an element of a slice literal",
            "package app
type T struct{}
func (T) M() {}
func Two() { for _, v := range []T{{}} { Run(v) } }
",
        ),
        (
            "a constant of the type",
            "package app
type T int
func (T) M() {}
const c T = 1
func Two() { Run(c) }
",
        ),
        (
            "a local variable whose type is inferred",
            "package app
type T struct{}
func (*T) M() {}
func get() (v T) { return }
func Two() { v := get(); Run(&v) }
",
        ),
    ];
    let misses: Vec<_> = rows
        .into_iter()
        .map(|(form, source)| (form, with(source)))
        .filter(|(_, edges)| *edges != [SEEN, "app/other.go:3 exact"])
        .collect();
    assert!(misses.is_empty(), "{misses:#?}");
}

/// No value of `T` is seen: it stays a target, since a caller outside the repository can make
/// one. This was so only when no implementer at all was seen.
#[test]
fn a_type_no_code_makes_stays_a_target() {
    let source = "package app
type T struct{}
func (T) M() {}
";
    assert_eq!(with(source), [SEEN, "app/other.go:3 exact"]);
}

/// Controls: satisfaction still decides, and so does the build. Go rejects each as an `I`, or
/// never compiles it into the package `Run` is in.
#[test]
fn a_type_that_does_not_satisfy_is_no_target() {
    let rows = [
        (
            "another signature",
            "package app\ntype T struct{}\nfunc (T) M(int) {}\nvar _ = T{}\n",
        ),
        (
            "another name",
            "package app\ntype T struct{}\nfunc (T) N() {}\nvar _ = T{}\n",
        ),
        (
            "an interface",
            "package app\ntype T interface{ M() }\nvar _ T\n",
        ),
    ];
    for (why, source) in rows {
        assert_eq!(with(source), [SEEN], "{why}");
    }
    let in_a_test = "package app\ntype T struct{}\nfunc (T) M() {}\nfunc Two() { Run(T{}) }\n";
    assert_eq!(beside("app/t_test.go", in_a_test), [SEEN]);
}

/// The dispatch table and the provider answer as the call does, whatever set of made types the
/// provider is given; a Java call on an interface still keeps to the types that are made.
#[test]
fn only_go_dispatch_ignores_the_types_that_are_made() {
    let go = "package app
type I interface{ M() }
type A struct{}
func (A) M() {}
type B struct{}
func (*B) M() {}
func Use(i I) { i.M() }
var _ = A{}
";
    let java = "interface I { void m(); }
class A implements I { public void m() {} }
class B implements I { public void m() {} }
class Use { void f() { new A(); } }
";
    let parse = |path: &str, source: &str, language| {
        let parsed = crate::ast::ParsedFile::parse(path, source, language).unwrap();
        BTreeMap::from([(path.to_string(), parsed)])
    };
    let lines = |targets: &[crate::call_graph::FunctionId]| -> Vec<usize> {
        targets.iter().map(|target| target.start_line).collect()
    };
    let made = BTreeSet::from(["A".to_string()]);

    let go_files = parse("app/app.go", go, Language::Go);
    let table = CallGraph::build(&go_files).interface_impls;
    let key = ("I".to_string(), "M".to_string());
    assert_eq!(lines(&table[&key]), [4, 6]);
    let provider = GoTypeProvider::from_parsed_files(&go_files);
    assert_eq!(lines(&provider.resolve_dispatch("I", "M", &made)), [4, 6]);

    let java_files = parse("A.java", java, Language::Java);
    let seen = crate::live_types::collect_live_types(&java_files, &BTreeSet::new());
    assert_eq!(seen, made);
    let provider = JavaTypeProvider::from_parsed_files(&java_files);
    assert_eq!(lines(&provider.resolve_dispatch("I", "m", &seen)), [2]);
}
