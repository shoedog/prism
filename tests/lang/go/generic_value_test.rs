//! A call on an instance of a generic type of the repository (#1257), when a value gives it: the
//! result of a function or method, a literal, `new`, a conversion, a package variable; and a plain
//! type behind an instance.
//!
//! Programs and the way to ask are those of `generic_type_test.rs`. What is not read stands in
//! `generic_value_limits_test.rs`, what an import may do in `generic_type_modules_test.rs`, and
//! what happens to an older guess in `generic_guess_test.rs`.

use super::element_receiver_test::{answers, T_RUN};
use super::generic_type_test::{BOX_RUN, ROWS_GO, WITH_G};
use super::promoted_result_test::Is;

const SAME: Is = Is::Direct("Box[X] q/g.go");

/// `q.BoxOf[int](1)` is a call, and the grammar takes it for a conversion.
#[test]
fn a_function_gives_an_instance() {
    let own = "package a\n\ntype mine[E any] struct{ v E }\n\nfunc (*mine[E]) Run() {}\n\n\
        func made[E any](v E) *mine[E] { return nil }\n\nfunc plain() *mine[int] { return nil }\n\n\
        func two[A, B any](a A, b B) (n int, m *mine[B]) { return }\n\n\
        type K struct{}\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/own.go", own)];
    let mine = Is::Direct("mine[E] a/own.go");
    answers(
        &shared,
        &[""],
        &[
            ("func A() {\n\tb := q.NewBox[int]()\n\tb.Run()\n}", "b.Run()", BOX_RUN),
            ("func B() { q.NewBox[[]int]().Run() }", "q.NewBox[[]int]().Run()", BOX_RUN),
            ("func C() {\n\tb := q.BoxOf(1)\n\tb.Run()\n}", "b.Run()", BOX_RUN),
            ("func D() {\n\tb := q.BoxOf[int](1)\n\tb.Run()\n}", "b.Run()", BOX_RUN),
            ("func E() { q.BoxOf[q.T](q.T{}).Run() }", "q.BoxOf[q.T](q.T{}).Run()", BOX_RUN),
            ("func F() {\n\tb, _ := q.TwoOf(1, 2)\n\tb.Run()\n}", "b.Run()", BOX_RUN),
            ("func G() {\n\t_, r := q.TwoOf[int, string](1, \"\")\n\tr.Go()\n}", "r.Go()", ROWS_GO),
            ("func H() {\n\tvar b = q.BoxOf[K](K{})\n\tb.Run()\n}", "b.Run()", BOX_RUN),
            ("func I() {\n\tm := made(1)\n\tm.Run()\n}", "m.Run()", mine),
            ("func J() {\n\tm := made[int](1)\n\tm.Run()\n}", "m.Run()", mine),
            ("func L() { plain().Run() }", "plain().Run()", mine),
            ("func M() {\n\t_, m := two(1, 2)\n\tm.Run()\n}", "m.Run()", mine),
            ("func N[T any](v T) { made[T](v).Run() }", "made[T](v).Run()", mine),
            // A type of the function is a type argument like any other.
            ("func O() {\n\ttype k int\n\tm := made[k](1)\n\tm.Run()\n}", "m.Run()", mine),
            ("func P() {\n\tbs := []*q.Box[int]{q.BoxOf(1)}\n\tfor _, b := range bs {\n\t\tb.Next.Run()\n\t}\n}", "b.Next.Run()", BOX_RUN),
        ],
    );
}

#[test]
fn a_literal_new_make_or_a_conversion_gives_an_instance() {
    let hold = "package a\n\nimport \"example/q\"\n\ntype holder struct{ box q.Box[int] }\n\n\
        func held() *holder { return nil }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/hold.go", hold)];
    answers(
        &shared,
        &[""],
        &[
            (
                "func A() {\n\tb := q.Box[int]{}\n\tb.Run()\n}",
                "b.Run()",
                BOX_RUN,
            ),
            (
                "func B() {\n\tb := &q.Box[int]{}\n\tb.Run()\n}",
                "b.Run()",
                BOX_RUN,
            ),
            (
                "func C() { (&q.Box[int]{}).Run() }",
                "(&q.Box[int]{}).Run()",
                BOX_RUN,
            ),
            (
                "func D() {\n\tb := q.Ints{}\n\tb.Run()\n}",
                "b.Run()",
                BOX_RUN,
            ),
            (
                "func E() {\n\tb := new(q.Box[int])\n\tb.Run()\n}",
                "b.Run()",
                BOX_RUN,
            ),
            (
                "func F() { new(q.Ints).Run() }",
                "new(q.Ints).Run()",
                BOX_RUN,
            ),
            (
                "func G(r []int) { q.Rows[int](r).Go() }",
                "q.Rows[int](r).Go()",
                ROWS_GO,
            ),
            (
                "func H() {\n\tr := make(q.Rows[int], 1)\n\tr.Go()\n}",
                "r.Go()",
                ROWS_GO,
            ),
            (
                "func I() {\n\tbs := []q.Box[int]{{}}\n\tbs[0].Run()\n}",
                "bs[0].Run()",
                BOX_RUN,
            ),
            (
                "func J() {\n\tbs := make(map[int]*q.Box[int])\n\tbs[0].Run()\n}",
                "bs[0].Run()",
                BOX_RUN,
            ),
            (
                "func K() {\n\th := &holder{}\n\th.box.Run()\n}",
                "h.box.Run()",
                BOX_RUN,
            ),
            ("func L() { held().box.Run() }", "held().box.Run()", BOX_RUN),
            (
                "func M[T any]() {\n\tb := &q.Box[T]{}\n\tb.Run()\n}",
                "b.Run()",
                BOX_RUN,
            ),
            (
                "func N(b *q.Box[int]) {\n\tc := b\n\td := c.Next\n\td.Run()\n}",
                "d.Run()",
                BOX_RUN,
            ),
        ],
    );
}

/// The type of `q.Made` is that of its value, read in the file that declares it.
#[test]
fn a_package_variable_is_an_instance() {
    answers(
        WITH_G,
        &[""],
        &[
            ("func A() { q.Made.Run() }", "q.Made.Run()", BOX_RUN),
            ("func B() { q.Lit.Run() }", "q.Lit.Run()", BOX_RUN),
            ("func C() { q.Plain.Run() }", "q.Plain.Run()", BOX_RUN),
            ("func D() { q.Conv.Run() }", "q.Conv.Run()", BOX_RUN),
            ("func E() { q.Chain.Run() }", "q.Chain.Run()", BOX_RUN),
            (
                "var mine q.Box[int]\n\nfunc F() { mine.Run() }",
                "mine.Run()",
                BOX_RUN,
            ),
            (
                "var of = q.BoxOf[int](1)\n\nfunc G() { of.Run() }",
                "of.Run()",
                BOX_RUN,
            ),
            (
                "var newed = new(q.Box[int])\n\nfunc H() { newed.Run() }",
                "newed.Run()",
                BOX_RUN,
            ),
            (
                "func I() {\n\tb := q.Plain\n\tb.Next.Run()\n}",
                "b.Next.Run()",
                BOX_RUN,
            ),
        ],
    );
}

/// The results of the methods of `Box`, and types that do not depend on its argument.
#[test]
fn a_path_goes_on_behind_an_instance() {
    answers(
        WITH_G,
        &[""],
        &[
            (
                "func A(b *q.Box[int]) { b.Same().Run() }",
                "b.Same().Run()",
                BOX_RUN,
            ),
            (
                "func B(b *q.Box[int]) { b.Same().Same() }",
                "b.Same().Same()",
                SAME,
            ),
            (
                "func C(b *q.Box[int]) { b.Log.Run() }",
                "b.Log.Run()",
                T_RUN,
            ),
            (
                "func D(b *q.Box[int]) { b.Ts[0].Run() }",
                "b.Ts[0].Run()",
                T_RUN,
            ),
            (
                "func E(b *q.Box[int]) {\n\tt, _ := b.Two()\n\tt.Run()\n}",
                "t.Run()",
                T_RUN,
            ),
            ("func F(l q.Logs[int]) { l[0].Run() }", "l[0].Run()", T_RUN),
            (
                "func G() { q.Logged(1).Go() }",
                "q.Logged(1).Go()",
                Is::Direct("Core q/q.go"),
            ),
            (
                "func H() { q.Logged[int](1).Go() }",
                "q.Logged[int](1).Go()",
                Is::Direct("Core q/q.go"),
            ),
        ],
    );
}

#[test]
fn a_method_of_a_generic_type_reads_on_from_its_own_receiver() {
    let own = "package a\n\nimport \"example/q\"\n\n\
        type list[E any] struct {\n\tnext *list[E]\n\tt    *q.T\n}\n\n\
        func (*list[E]) Run() {}\n\nfunc (l *list[K]) step() *list[K] { return l.next }\n";
    let shared = [WITH_G[0], WITH_G[1], WITH_G[2], ("a/list.go", own)];
    let list = Is::Direct("list[E] a/list.go");
    answers(
        &shared,
        &[""],
        &[
            ("func (l *list[K]) A() { l.step().Run() }", "l.step().Run()", list),
            ("func (l list[K]) B() { l.t.Run() }", "l.t.Run()", T_RUN),
            ("func (l *list[K]) C() {\n\tm := &list[K]{}\n\tm.Run()\n}", "m.Run()", list),
            ("func (l *list[K]) D() {\n\tfor m := l.step(); m != nil; m = m.next {\n\t\tm.Run()\n\t}\n}", "m.Run()", list),
        ],
    );
}
