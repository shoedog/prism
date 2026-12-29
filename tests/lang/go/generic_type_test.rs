//! A call on an instance of a generic type of the repository (#1257), reached from a written type:
//! `s.Run()` with a parameter or `var` of the type `q.Box[int]`, a field or an element of it, or
//! inside a method of `*Box[E]`.
//!
//! The method is the one that the generic type declares, whatever the type arguments are. Programs
//! and the way to ask are those of `element_receiver_test.rs`: every program compiles with
//! `go vet ./...`, and `a.Other` has every method that is called. What is not read stands in
//! `generic_type_limits_test.rs`, and what an import may do in `generic_type_modules_test.rs`.

use super::element_receiver_test::{answers, OTHER, SHARED};
use super::promoted_result_test::Is;

/// Generic types of package `q`. Every method writes its own name for the type parameter, and one
/// of these names, `T`, is a type of the package too.
pub(super) const G: &str = "package q\n\n\
    type Box[E any] struct {\n\tVal  E\n\tLog  *T\n\tNext *Box[E]\n\tBy   map[string]*Box[E]\n\t\
    Vals []E\n\tTs   []*T\n}\n\n\
    func (*Box[E]) Run() {}\n\nfunc (b *Box[X]) Same() *Box[X] { return b }\n\n\
    func (b *Box[T]) Get() T { return b.Val }\n\nfunc (b *Box[T]) All() []T { return b.Vals }\n\n\
    func (b *Box[T]) Ptr() *T { return &b.Val }\n\n\
    func (b Box[_]) Two() (*T, error) { return b.Log, nil }\n\n\
    func NewBox[E any]() *Box[E] { return nil }\n\nfunc BoxOf[E any](v E) *Box[E] { return nil }\n\n\
    func TwoOf[A, B any](a A, b B) (*Box[A], *Rows[B]) { return nil, nil }\n\n\
    func Keep[T any](v T) T { return v }\n\nfunc Logged[T any](v T) *Core { return nil }\n\n\
    type Rows[E any] []E\n\nfunc (Rows[E]) Go() {}\n\n\
    type Boxes[E any] struct{ v E }\n\nfunc (*Boxes[E]) Run() {}\n\ntype Logs[E any] []*T\n\n\
    type Ints = Box[int]\n\ntype PInts = *Box[int]\n\ntype Ints2 = Ints\n\n\
    type Repo[E any] interface{ Run() }\n\ntype Mem struct{}\n\nfunc (Mem) Run() {}\n\n\
    var Made = NewBox[string]()\n\nvar Lit = &Box[string]{}\n\nvar Plain Box[int]\n\n\
    var Conv = Box[int](Plain)\n\nvar Chain = Lit.Same().Next\n\n\
    type Hold struct {\n\tBox  *Box[int]\n\tInts Ints\n\tM    map[string]Box[int]\n}\n";
pub(super) const WITH_G: &[(&str, &str)] =
    &[SHARED[0], SHARED[1], ("q/g.go", G), ("b/other.go", OTHER)];

pub(super) const BOX_RUN: Is = Is::Direct("Box[E] q/g.go");
pub(super) const ROWS_GO: Is = Is::Direct("Rows[E] q/g.go");

#[test]
fn a_written_instance_is_its_generic_type() {
    answers(
        WITH_G,
        &[""],
        &[
            ("func A(b *q.Box[int]) { b.Run() }", "b.Run()", BOX_RUN),
            ("func B(b q.Box[[]string]) { b.Run() }", "b.Run()", BOX_RUN),
            ("func C() {\n\tvar b, c q.Box[*Other]\n\tc.Run()\n\t_ = b\n}", "c.Run()", BOX_RUN),
            ("func D() (b *q.Box[int], err error) {\n\tb.Run()\n\treturn\n}", "b.Run()", BOX_RUN),
            ("func E(f func(*q.Box[int])) {\n\tE(func(b *q.Box[int]) { b.Run() })\n}", "b.Run()", BOX_RUN),
            ("func F(r q.Rows[int]) { r.Go() }", "r.Go()", ROWS_GO),
            ("func G(bs []*q.Box[int]) { bs[0].Run() }", "bs[0].Run()", BOX_RUN),
            ("func H(bs map[string]q.Box[int]) {\n\tb := bs[\"\"]\n\tb.Run()\n}", "b.Run()", BOX_RUN),
            ("func I(bs ...*q.Box[int]) {\n\tfor _, b := range bs {\n\t\tb.Run()\n\t}\n}", "b.Run()", BOX_RUN),
            ("func J(b *q.Ints) { b.Run() }", "b.Run()", BOX_RUN),
            ("func K(b q.PInts) { b.Run() }", "b.Run()", BOX_RUN),
            ("func L(b *q.Ints2) { b.Run() }", "b.Run()", BOX_RUN),
            ("type own = q.Ints2\n\nfunc M(b own) { b.Run() }", "b.Run()", BOX_RUN),
            (
                "type set[E any] struct{ v E }\n\nfunc (*set[E]) Run() {}\n\nfunc N(set *set[int]) { set.Run() }",
                "set.Run()",
                Is::Direct("set[E] a/case13.go"),
            ),
            ("func O[T any](b *q.Box[T]) { b.Run() }", "b.Run()", BOX_RUN),
        ],
    );
}

#[test]
fn a_path_goes_through_an_instance() {
    answers(
        WITH_G,
        &[""],
        &[
            ("func A(h *q.Hold) { h.Box.Run() }", "h.Box.Run()", BOX_RUN),
            (
                "func B(h *q.Hold) { h.Ints.Run() }",
                "h.Ints.Run()",
                BOX_RUN,
            ),
            (
                "func C(h *q.Hold) { h.M[\"\"].Next.Run() }",
                "h.M[\"\"].Next.Run()",
                BOX_RUN,
            ),
            (
                "func D(b *q.Box[int]) { b.Next.Run() }",
                "b.Next.Run()",
                BOX_RUN,
            ),
            (
                "func E(b *q.Box[int]) { b.By[\"\"].Run() }",
                "b.By[\"\"].Run()",
                BOX_RUN,
            ),
            (
                "type W struct{ q.Hold }\n\nfunc L(w *W) { w.Box.Run() }",
                "w.Box.Run()",
                BOX_RUN,
            ),
        ],
    );
}

/// `func (l *list[K])`: the type of the receiver is the generic one, and its other methods are
/// found by the name of the type, not by `list[K]`.
#[test]
fn a_method_of_a_generic_type_reads_its_own_receiver() {
    let own = "package a\n\nimport \"example/q\"\n\n\
        type list[E any] struct {\n\tnext *list[E]\n\tbox  *q.Box[E]\n\tt    *q.T\n\tvs   []E\n}\n\n\
        func (*list[E]) Run() {}\n\nfunc (l *list[K]) step() *list[K] { return l.next }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/list.go", own)];
    let list = Is::Direct("list[E] a/list.go");
    answers(
        &shared,
        &[""],
        &[
            ("func (l *list[K]) A() { l.Run() }", "l.Run()", list),
            ("func (l *list[K]) B() {\n\tfunc() { l.Run() }()\n}", "l.Run()", list),
            ("func (l *list[K]) C() { l.next.Run() }", "l.next.Run()", list),
            ("func (l *list[K]) F() { l.box.Run() }", "l.box.Run()", BOX_RUN),
            ("func (l *list[K]) H() {\n\tfor m := l; m != nil; m = m.next {\n\t\tm.Run()\n\t}\n}", "m.Run()", list),
        ],
    );
}
