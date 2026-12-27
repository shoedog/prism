//! A call on a value that comes out of a written slice, array or map (#1257).
//!
//! `s.ts[i].Run()`, `t.Run()` after `for _, t := range s.ts` and the like are certain when the
//! element has a concrete type that means one declaration in every build. Each call is compared
//! whole: every target with its grade, the drop reason, and the implementers of the manifest.
//! `a.Other` has every method that is called here, so the name alone never gives the answer.
//!
//! Every program compiles with `go vet ./...`, under each tag set it names. Set `PRISM_GO_VET=1`
//! to check that while the tests run.

use super::call_answers::{answer, reviewed_answer};
use super::promoted_result_test::{all, vetted, Is};
use super::test_support::load_graph;
use prism::call_graph::CallGraph;
use std::path::Path;

const Q: &str = "package q\n\n\
    type T struct {\n\tSub  *Deep\n\tKids []*T\n\tBy   map[string]*Deep\n}\n\nfunc (*T) Run() {}\n\n\
    type Deep struct{ Core }\n\ntype Core struct{}\n\nfunc (*Core) Go() {}\n\n\
    type List []*T\n\nfunc (List) Len() int { return 0 }\n\n\
    type Doer interface{ Do() }\n\ntype Impl struct{}\n\nfunc (Impl) Do() {}\n\n\
    type Set[K any] struct{ v K }\n\nfunc (*Set[K]) Run() {}\n\n\
    type hid struct{}\n\nfunc (*hid) Run() {}\n\ntype Pub struct{ hs []*hid }\n\n\
    var Pkg []*T\n";
const OTHER: &str = "package a\n\ntype Other struct{}\n\nfunc (*Other) Run() {}\n\n\
    func (*Other) Go() {}\n\nfunc (*Other) Do(int) {}\n\nfunc (*Other) Len(int) int { return 0 }\n";
const S: &str = "package a\n\nimport \"example/q\"\n\ntype S struct {\n\tts []*q.T\n\t\
    m  map[string]*q.T\n\tn  [][]*q.T\n\tmm map[string][]q.T\n\ta  [4]q.T\n\tos []*Other\n}\n\n\
    type M struct{ ts []*Other }\n\nfunc (m *M) ID() *M { return m }\n\n\
    func (m *M) All() []*Other { return m.ts }\n";

const T_RUN: Is = Is::Direct("T q/q.go");
const CORE_GO: Is = Is::Direct("Core q/q.go");
const OTHER_RUN: Is = Is::Direct("Other a/other.go");
/// The answer by the name alone, which more than one type of the program has.
const KEPT: Is = Is::Dropped("MultiOwnerCollision");

/// A declaration of package `a` in a file of its own, one call there, and its answer.
type Case<'a> = (&'a str, &'a str, Is<'a>);

fn sources(cases: &[Case]) -> Vec<(String, String)> {
    let file = |(at, (body, ..)): (usize, &Case)| {
        let import = if body.contains("q.") {
            "import \"example/q\"\n\n"
        } else {
            ""
        };
        (
            format!("a/case{at}.go"),
            format!("package a\n\n{import}{body}\n"),
        )
    };
    cases.iter().enumerate().map(file).collect()
}

/// Every case beside `shared`, checked under each of `tags`.
#[track_caller]
fn answers(shared: &[(&str, &str)], tags: &[&str], cases: &[Case]) {
    let written = sources(cases);
    let mut files = shared.to_vec();
    files.extend(written.iter().map(|(p, s)| (p.as_str(), s.as_str())));
    let built = vetted(&files, tags);
    let asked: Vec<_> = written
        .iter()
        .zip(cases)
        .map(|((path, _), (_, call, is))| (path.as_str(), *call, *is))
        .collect();
    all(&built, &asked);
}

const SHARED: &[(&str, &str)] = &[("q/q.go", Q), ("a/other.go", OTHER), ("a/s.go", S)];

#[test]
fn an_element_has_the_type_that_the_collection_writes() {
    answers(
        SHARED,
        &[""],
        &[
            ("func (s *S) A(i int) { s.ts[i].Run() }", "s.ts[i].Run()", T_RUN),
            ("func (s *S) B() {\n\tfor _, t := range s.ts {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            ("func (s *S) C(k string) {\n\tt := s.m[k]\n\tt.Run()\n}", "t.Run()", T_RUN),
            ("func (s *S) D(k string) {\n\tif t, ok := s.m[k]; ok {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            ("func (s *S) E(i, j int) { s.n[i][j].Run() }", "s.n[i][j].Run()", T_RUN),
            (
                "func (s *S) F(k string) {\n\tfor i := range s.mm[k] {\n\t\ts.mm[k][i].Run()\n\t}\n}",
                "s.mm[k][i].Run()",
                T_RUN,
            ),
            ("func (s *S) G() { s.a[1].Run() }", "s.a[1].Run()", T_RUN),
            (
                "func (s *S) H() {\n\tfor _, r := range s.n {\n\t\tfor _, t := range r {\n\t\t\tt.Run()\n\t\t}\n\t}\n}",
                "t.Run()",
                T_RUN,
            ),
            ("func (s *S) I() {\n\tfor _, t := range s.ts[1:] {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            ("func (s *S) J() { s.ts[1:][0].Run() }", "s.ts[1:][0].Run()", T_RUN),
            ("func (s *S) K(i int) {\n\tt := &s.a[i]\n\tt.Run()\n}", "t.Run()", T_RUN),
            ("func (s *S) L(i int) { (s.ts[i]).Run() }", "(s.ts[i]).Run()", T_RUN),
            ("func (s *S) N(i int) { s.ts[i].Sub.Go() }", "s.ts[i].Sub.Go()", CORE_GO),
            (
                "func (s *S) O(i int, k string) { s.ts[i].Kids[0].By[k].Go() }",
                "s.ts[i].Kids[0].By[k].Go()",
                CORE_GO,
            ),
            ("func (s *S) P(i int) {\n\td := s.ts[i].Sub\n\td.Go()\n}", "d.Go()", CORE_GO),
            ("func (s *S) Q() { s.os[0].Run() }", "s.os[0].Run()", OTHER_RUN),
        ],
    );
}

#[test]
fn a_path_starts_at_each_kind_of_written_type() {
    let map = "map[string][]*q.T";
    answers(
        SHARED,
        &[""],
        &[
            ("func A(ts []*q.T) { ts[0].Run() }", "ts[0].Run()", T_RUN),
            ("func B(ts ...*q.T) {\n\tfor _, t := range ts {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            ("func C(ts ...[]*q.T) { ts[0][0].Run() }", "ts[0][0].Run()", T_RUN),
            ("func D() (ts []*q.T, os []*Other) {\n\tts[0].Run()\n\treturn\n}", "ts[0].Run()", T_RUN),
            ("func E() (ts []*q.T, os []*Other) {\n\tos[0].Run()\n\treturn\n}", "os[0].Run()", OTHER_RUN),
            ("func F() {\n\tvar ts []*q.T\n\tts[0].Run()\n}", "ts[0].Run()", T_RUN),
            ("func G() {\n\tvar ts, us []*q.T\n\tus[0].Run()\n\t_ = ts\n}", "us[0].Run()", T_RUN),
            ("func H() {\n\tts := []*q.T{{}}\n\tts[0].Run()\n}", "ts[0].Run()", T_RUN),
            ("func I() {\n\tvar ts = [...]q.T{{}}\n\tts[0].Run()\n}", "ts[0].Run()", T_RUN),
            ("func J() {\n\tts := map[string]q.T{}\n\tfor _, t := range ts {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            ("func K() {\n\tts := make([]*q.T, 3)\n\tfor _, t := range ts {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            (
                &format!("func L(m {map}) {{\n\tfor _, ts := range m {{\n\t\tts[0].Run()\n\t}}\n}}"),
                "ts[0].Run()",
                T_RUN,
            ),
            ("func N(f func([]*q.T)) {\n\tf = func(ts []*q.T) { ts[0].Run() }\n\tf(nil)\n}", "ts[0].Run()", T_RUN),
            ("func O() {\n\ts := S{}\n\ts.ts[0].Run()\n}", "s.ts[0].Run()", T_RUN),
            ("func P(s S) {\n\tts := s.ts\n\tts[0].Run()\n}", "ts[0].Run()", T_RUN),
            ("const N1 = 4\n\nfunc Q1(a [N1]q.T) { a[0].Run() }", "a[0].Run()", T_RUN),
            (
                "const N2 = 4\n\nfunc R(a map[string][N2]q.T) {\n\tfor _, x := range a {\n\t\tx[0].Run()\n\t}\n}",
                "x[0].Run()",
                T_RUN,
            ),
            (
                "type St string\n\nfunc (St) Run() {}\n\nfunc T1(ss []St) {\n\tfor _, s := range ss {\n\t\ts.Run()\n\t}\n}",
                "s.Run()",
                Is::Direct("St a/case17.go"),
            ),
            // `&` and `*` before the value of a local are passed, whatever they point to.
            ("func V(ts [1]q.T) {\n\tp := &ts\n\tp[0].Run()\n}", "p[0].Run()", T_RUN),
            ("func W(ts [1]q.T) {\n\tp := &ts\n\tfor _, t := range p {\n\t\tt.Run()\n\t}\n}", "t.Run()", T_RUN),
            ("func X(ts []**q.T) {\n\tt := *ts[0]\n\tt.Run()\n}", "t.Run()", T_RUN),
            // The element is a named collection with a method of its own.
            ("func U(ls map[string]q.List) { ls[\"a\"].Len() }", "ls[\"a\"].Len()", Is::Direct("List q/q.go")),
        ],
    );
}

#[test]
fn each_name_is_the_one_that_is_bound_there() {
    answers(
        SHARED,
        &[""],
        &[
            ("func A(xs []*q.T) {\n\t{\n\t\txs := []*Other{}\n\t\txs[0].Run()\n\t}\n\t_ = xs\n}", "xs[0].Run()", OTHER_RUN),
            ("func B(xs []*q.T) {\n\t{\n\t\txs := []*Other{}\n\t\t_ = xs\n\t}\n\txs[0].Run()\n}", "xs[0].Run()", T_RUN),
            ("func C(x []*q.T) {\n\tfor _, x := range x {\n\t\tx.Run()\n\t}\n}", "x.Run()", T_RUN),
            (
                "func D(ts []*q.T, os []*Other) {\n\tt := ts[0]\n\tif t != nil {\n\t\tt := os[0]\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                OTHER_RUN,
            ),
            (
                "func E(ts []*q.T, os []*Other) {\n\tfor _, t := range ts {\n\t\t_ = t\n\t}\n\tfor _, t := range os {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                OTHER_RUN,
            ),
            ("func F(ts []*q.T) {\n\tf := func(ts []*Other) { ts[0].Run() }\n\tf(nil)\n\t_ = ts\n}", "ts[0].Run()", OTHER_RUN),
            ("func G(i []*q.T) {\n\tswitch i := i[0]; {\n\tcase i != nil:\n\t\ti.Run()\n\t}\n}", "i.Run()", T_RUN),
            ("func H(o *Other, m map[string]*q.T) {\n\tt, x := o, m[\"a\"]\n\tx.Run()\n\t_ = t\n}", "x.Run()", T_RUN),
            ("func I(m []*q.T, o []*Other) {\n\tvar a, b = m[0], o[0]\n\tb.Run()\n\t_ = a\n}", "b.Run()", OTHER_RUN),
            ("func J(p, r []*q.T, s []*Other) { r[0].Run() }", "r[0].Run()", T_RUN),
            ("func K(p, r []*q.T, s []*Other) { s[0].Run() }", "s[0].Run()", OTHER_RUN),
            // The name of the package is taken only after the call.
            ("func L(ts []*q.T) {\n\tts[0].Run()\n\tq := 3\n\t_ = q\n}", "ts[0].Run()", T_RUN),
            ("func N(ts []*q.T) {\n\tq := 3\n\tts[0].Run()\n\t_ = q\n}", "ts[0].Run()", T_RUN),
        ],
    );
}

/// `u` is a package whose name is `q` too, and `v.H` writes its elements with it.
#[test]
fn an_element_is_read_in_the_file_that_writes_the_collection() {
    let u = "package q\n\ntype T struct{}\n\nfunc (*T) Run() {}\n";
    let v = "package v\n\nimport \"example/u\"\n\ntype H struct{ Ts []*q.T }\n";
    let use_v = "package a\n\nimport (\n\t\"example/q\"\n\t\"example/v\"\n)\n\n\
                 func A(h v.H, ts []*q.T) { h.Ts[0].Run() }\n\n\
                 func B(h v.H, ts []*q.T) { ts[0].Run() }\n";
    let built = vetted(
        &[
            ("q/q.go", Q),
            ("a/other.go", OTHER),
            ("u/u.go", u),
            ("v/v.go", v),
            ("a/use.go", use_v),
        ],
        &[""],
    );
    built.direct("a/use.go", "h.Ts[0].Run()", "T u/u.go");
    built.direct("a/use.go", "ts[0].Run()", "T q/q.go");
}

#[test]
fn a_field_and_a_method_can_come_from_one_embed() {
    let types = "package a\n\nimport \"example/q\"\n\n\
        type Mid struct{ ts []*q.T }\n\ntype Two struct{ n int }\n\ntype Top struct {\n\tMid\n\tTwo\n}\n\n\
        type Hide struct {\n\tMid\n\tts []*Other\n}\n\n\
        type Low struct{ Mid }\n\ntype Near struct{ ts []*Other }\n\ntype Deep3 struct {\n\tLow\n\tNear\n}\n\n\
        type In struct{ hs []*Other }\n\ntype Priv struct {\n\t*q.Pub\n\tIn\n}\n\n\
        type X struct{ n int }\n\ntype El struct {\n\t*q.T\n\tX\n}\n\ntype Sub2 struct{ *q.T }\n";
    let shared = [SHARED[0], SHARED[1], ("a/types.go", types)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(t *Top) { t.ts[0].Run() }", "t.ts[0].Run()", T_RUN),
            (
                "func B(t *Hide) { t.ts[0].Run() }",
                "t.ts[0].Run()",
                OTHER_RUN,
            ),
            // `Low` has the field one level further down.
            (
                "func C(t *Deep3) { t.ts[0].Run() }",
                "t.ts[0].Run()",
                OTHER_RUN,
            ),
            // The private field of `q.Pub` is another name.
            (
                "func D(t *Priv) { t.hs[0].Run() }",
                "t.hs[0].Run()",
                OTHER_RUN,
            ),
            ("func E(xs []El) { xs[0].Run() }", "xs[0].Run()", T_RUN),
            (
                "func F(xs []Sub2) { xs[0].Sub.Go() }",
                "xs[0].Sub.Go()",
                CORE_GO,
            ),
            (
                "func G(xs []Sub2) { xs[0].Kids[0].Run() }",
                "xs[0].Kids[0].Run()",
                T_RUN,
            ),
        ],
    );
}

/// The declaration of the call's local and every one behind it count, the one that writes the
/// type included.
#[test]
fn four_declarations_are_read_and_not_five() {
    answers(
        SHARED,
        &[""],
        &[
            ("func A(m map[string]*M) {\n\ta := m[\"a\"]\n\tb := a.ts[0]\n\tc := b\n\tc.Run()\n}", "c.Run()", OTHER_RUN),
            ("func B(m map[string]*M) {\n\ta := m[\"a\"]\n\tb := a\n\tc := b.ts\n\tc[0].Run()\n}", "c[0].Run()", OTHER_RUN),
            (
                "func C(m map[string]*M) {\n\ta := m[\"a\"]\n\tb := a\n\tc := b\n\td := c\n\td.ts[0].Run()\n}",
                "d.ts[0].Run()",
                KEPT,
            ),
            (
                "func D(m map[string]*M) {\n\ta := m[\"a\"]\n\tb := a\n\tc := b.ts\n\tfor _, d := range c {\n\t\td.Run()\n\t}\n}",
                "d.Run()",
                KEPT,
            ),
            // A literal writes its type itself.
            (
                "func E() {\n\ta := []*q.T{{}}\n\tb := a\n\tc := b\n\td := c\n\td[0].Run()\n}",
                "d[0].Run()",
                T_RUN,
            ),
        ],
    );
}

/// An interface is not answered by this reader: a call that `collection_receiver.rs` reads has
/// its targets, and one that it does not read keeps the answer by the name.
#[test]
fn control_interface_elements_keep_their_answers() {
    let doers = Is::Iface(&["Impl q/q.go"]);
    answers(
        SHARED,
        &[""],
        &[
            ("func A(ds []q.Doer) { ds[0].Do() }", "ds[0].Do()", doers),
            (
                "func B(ds []q.Doer) {\n\tfor _, d := range ds {\n\t\td.Do()\n\t}\n}",
                "d.Do()",
                doers,
            ),
            (
                "func C(ds [][]q.Doer) { ds[0][0].Do() }",
                "ds[0][0].Do()",
                KEPT,
            ),
            ("func D(ds ...q.Doer) { ds[0].Do() }", "ds[0].Do()", KEPT),
            (
                "func E() {\n\tds := []q.Doer{}\n\tds[0].Do()\n}",
                "ds[0].Do()",
                KEPT,
            ),
            (
                "type W struct{ d q.Doer }\n\nfunc F(ws []W) { ws[0].d.Do() }",
                "ws[0].d.Do()",
                KEPT,
            ),
            (
                "type AD = q.Doer\n\nfunc G(ds [][]AD) { ds[0][0].Do() }",
                "ds[0][0].Do()",
                KEPT,
            ),
            // A struct that only has the method by an embedded interface.
            (
                "type WE struct{ q.Doer }\n\nfunc H(ws []WE) { ws[0].Do() }",
                "ws[0].Do()",
                KEPT,
            ),
            (
                "func I(xs []interface{ Run() }) { xs[0].Run() }",
                "xs[0].Run()",
                KEPT,
            ),
        ],
    );
}

/// Named collections, package variables, calls and paths without an element belong to other rules.
#[test]
fn control_other_starts_and_named_collections_keep_their_answers() {
    answers(
        SHARED,
        &[""],
        &[
            (
                "type L2 []*q.T\n\nfunc (l L2) A() {\n\tfor _, t := range l {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            ("func B(l q.List) { l[0].Run() }", "l[0].Run()", KEPT),
            (
                "type A1 = []*q.T\n\nfunc C(l A1) { l[0].Run() }",
                "l[0].Run()",
                KEPT,
            ),
            (
                "func D(ls map[string]q.List) { ls[\"a\"][0].Run() }",
                "ls[\"a\"][0].Run()",
                KEPT,
            ),
            (
                "type W2 struct{ q.List }\n\nfunc E(w W2) { w.List[0].Run() }",
                "w.List[0].Run()",
                KEPT,
            ),
            (
                "func F() {\n\tl := q.List{}\n\tl[0].Run()\n}",
                "l[0].Run()",
                KEPT,
            ),
            (
                "func G() {\n\tl := make(q.List, 1)\n\tl[0].Run()\n}",
                "l[0].Run()",
                KEPT,
            ),
            (
                "var pk []*q.T\n\nfunc H() { pk[0].Run() }",
                "pk[0].Run()",
                KEPT,
            ),
            ("func I() { q.Pkg[0].Run() }", "q.Pkg[0].Run()", KEPT),
            (
                "func J(m *M) { m.ID().ts[0].Run() }",
                "m.ID().ts[0].Run()",
                KEPT,
            ),
            (
                "func K(m *M) { m.All()[0].Run() }",
                "m.All()[0].Run()",
                KEPT,
            ),
            (
                "func L(xs []*q.T) {\n\tfor _, t := range append(xs, nil) {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            ("func N(p *[]*q.T) { (*p)[0].Run() }", "(*p)[0].Run()", KEPT),
            ("func O(p *[3]q.T) { p[0].Run() }", "p[0].Run()", KEPT),
            (
                "func P(xs []*q.T) { []*q.T(xs)[0].Run() }",
                "[]*q.T(xs)[0].Run()",
                KEPT,
            ),
            // Two values: the type of a literal is taken only from a declaration of one name.
            (
                "func R1() {\n\tn, s := 1, S{}\n\ts.ts[0].Run()\n\t_ = n\n}",
                "s.ts[0].Run()",
                KEPT,
            ),
            (
                "func T2(xs []*q.T) {\n\tps := new([3]q.T)\n\tps[0].Run()\n}",
                "ps[0].Run()",
                KEPT,
            ),
            // A copy of a promoted field has no element on its way.
            (
                "type E2 struct{ q.T }\n\nfunc Q1(e E2) {\n\td := e.Sub\n\td.Go()\n}",
                "d.Go()",
                KEPT,
            ),
        ],
    );
}

/// The value of a range is an element; its key, a channel's value, a character of a string and the
/// result of a function are none.
#[test]
fn only_an_element_is_read() {
    let key = "package a\n\ntype K1 string\n\nfunc (K1) Run() {}\n\n\
               type Ch chan *Other\n\nfunc (Ch) Run() {}\n";
    let shared = [SHARED[0], SHARED[1], ("a/key.go", key)];
    answers(
        &shared,
        &[""],
        &[
            (
                "func A(m map[K1]Other) {\n\tfor t := range m {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func B(m map[K1]Other) {\n\tfor t, o := range m {\n\t\tt.Run()\n\t\t_ = o\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func C(m map[K1]Other) {\n\tfor t, o := range m {\n\t\to.Run()\n\t\t_ = t\n\t}\n}",
                "o.Run()",
                OTHER_RUN,
            ),
            (
                "func D(c chan *q.T) {\n\tfor t := range c {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func E(c []chan *q.T) {\n\tt := <-c[0]\n\tt.Run()\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func F(c []chan *q.T) {\n\tt, ok := <-c[0]\n\t_ = ok\n\tt.Run()\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func E2(cs []Ch) {\n\tt := <-cs[0]\n\tt.Run()\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func G(s string) {\n\tfor _, r := range s {\n\t\tK1(r).Run()\n\t}\n}",
                "K1(r).Run()",
                KEPT,
            ),
            (
                "func H(fs []func() *Other) { fs[0]().Run() }",
                "fs[0]().Run()",
                KEPT,
            ),
            (
                "func I(fs map[string]func() *q.T) {\n\tt := fs[\"a\"]()\n\tt.Run()\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "func J(xs []struct{ t *q.T }) { xs[0].t.Run() }",
                "xs[0].t.Run()",
                KEPT,
            ),
            (
                "func K(xs []struct{ *q.T }) { xs[0].Run() }",
                "xs[0].Run()",
                KEPT,
            ),
            // A field of a function type is not a method, also where an embed has the method.
            (
                "type FF struct{ Run func() }\n\nfunc L(xs []FF) { xs[0].Run() }",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "type Cov struct {\n\t*q.T\n\tRun func()\n}\n\nfunc N(xs []Cov) { xs[0].Run() }",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "func O(xs []any) {\n\tt, ok := xs[0].(*q.T)\n\t_ = ok\n\tt.Run()\n}",
                "t.Run()",
                T_RUN,
            ),
        ],
    );
}

#[test]
fn type_parameters_and_local_types_are_refused() {
    let own = "package a\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\ntype R interface{ Run() }\n\n\
               type G[T any] struct{ xs []T }\n";
    let shared = [SHARED[0], SHARED[1], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A[T R](xs []T) { xs[0].Run() }", "xs[0].Run()", KEPT),
            (
                "func B[T R](xs []T) {\n\tfor _, x := range xs {\n\t\tx.Run()\n\t}\n}",
                "x.Run()",
                KEPT,
            ),
            (
                "func C[T R]() {\n\tvar xs []T\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "func D[T R]() {\n\txs := make([]T, 1)\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "func E(xs []q.Set[int]) { xs[0].Run() }",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "type GR[T R] struct{ xs []T }\n\nfunc (g *GR[T]) F() { g.xs[0].Run() }",
                "g.xs[0].Run()",
                KEPT,
            ),
            (
                "func G1(g G[*Other]) { g.xs[0].Run() }",
                "g.xs[0].Run()",
                KEPT,
            ),
            (
                "func H() {\n\ttype T struct{ Other }\n\tvar xs []*T\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "func I() {\n\ttype T struct{ Other }\n\txs := []*T{{}}\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "func J() {\n\ttype T struct{ Other }\n\txs := make([]*T, 1)\n\txs[0].Run()\n}",
                "xs[0].Run()",
                KEPT,
            ),
            // Here the element is the type of the package, but its name means another type at the
            // call: known limit.
            (
                "func K(xs []*T) {\n\ttype T struct{ Other }\n\txs[0].Run()\n\t_ = T{}\n}",
                "xs[0].Run()",
                KEPT,
            ),
            (
                "func L(xs []*T) { xs[0].Run() }",
                "xs[0].Run()",
                Is::Direct("T a/own.go"),
            ),
        ],
    );
    let named =
        "package a\n\nimport \"example/q\"\n\ntype L []*q.T\n\ntype S2 struct{ ts []*q.T }\n";
    answers(
        &[SHARED[0], SHARED[1], ("a/named.go", named)],
        &[""],
        &[
            ("func A() {\n\ttype L []*Other\n\tvar l L\n\tl[0].Run()\n}", "l[0].Run()", KEPT),
            (
                "func B() {\n\ttype S2 struct{ ts []*Other }\n\tvar s S2\n\ts.ts[0].Run()\n}",
                "s.ts[0].Run()",
                KEPT,
            ),
            (
                "func C() {\n\ttype S2 struct{ ts []*Other }\n\tfor _, s := range []S2{} {\n\t\ts.ts[0].Run()\n\t}\n}",
                "s.ts[0].Run()",
                KEPT,
            ),
        ],
    );
}

/// Each of the types is another one under the tag `flip`, or the method is.
#[test]
fn a_type_of_one_build_is_refused() {
    let flip = "//go:build flip\n\npackage a\n\nimport \"example/q\"\n\ntype E = *q.T\n\n\
                type X struct{ Other }\n\ntype B struct{ f []*q.T }\n\ntype C struct{}\n\nfunc (C) Run() {}\n";
    let flop = "//go:build !flip\n\npackage a\n\ntype E = *Other\n\ntype X struct{ Mine }\n\n\
                type B struct{ f []*Other }\n\ntype C struct{ Other }\n";
    let mine = "package a\n\ntype Mine struct{}\n\nfunc (*Mine) Run() {}\n";
    let shared = [
        SHARED[0],
        SHARED[1],
        ("a/flip.go", flip),
        ("a/flop.go", flop),
        ("a/mine.go", mine),
    ];
    answers(
        &shared,
        &["", "flip"],
        &[
            ("func A(xs []E) { xs[0].Run() }", "xs[0].Run()", KEPT),
            ("func B1(xs []*X) { xs[0].Run() }", "xs[0].Run()", KEPT),
            ("func D(b B) { b.f[0].Run() }", "b.f[0].Run()", KEPT),
            ("func F(xs []C) { xs[0].Run() }", "xs[0].Run()", KEPT),
            (
                "func G(xs []*Mine) { xs[0].Run() }",
                "xs[0].Run()",
                Is::Direct("Mine a/mine.go"),
            ),
        ],
    );
}

/// `make` is a function of the package here, and a name of a dot import there.
#[test]
fn control_make_and_dot_imports() {
    let make = "package a\n\nfunc make(n int) []*Other { return nil }\n\n\
                func A() {\n\txs := make(3)\n\txs[0].Run()\n}\n";
    let built = vetted(&[("a/other.go", OTHER), ("a/use.go", make)], &[""]);
    all(
        &built,
        &[(
            "a/use.go",
            "xs[0].Run()",
            Is::Possible(&["Other a/other.go"]),
        )],
    );
    let dot = "package a\n\nimport . \"example/q\"\n\nfunc A(xs []*T) { xs[0].Run() }\n";
    let built = vetted(
        &[("q/q.go", Q), ("a/other.go", OTHER), ("a/use.go", dot)],
        &[""],
    );
    all(&built, &[("a/use.go", "xs[0].Run()", KEPT)]);
}

/// Go never reads `_s.go`. Its second declaration of `S` still makes the field unread, which is
/// safe: the call keeps the possible target.
#[test]
fn known_limit_a_second_declaration_in_an_ignored_file_leaves_the_element_possible() {
    let used = "package a\n\nimport \"example/q\"\n\ntype S struct{ ts []*q.T }\n\n\
                func A(s S) { s.ts[0].Run() }\n";
    let ignored = "package a\n\ntype S struct{ ts []*Other }\n";
    let files = [
        ("q/q.go", Q),
        ("a/other.go", OTHER),
        ("a/use.go", used),
        ("a/_s.go", ignored),
    ];
    let built = vetted(&files, &[""]);
    all(&built, &[("a/use.go", "s.ts[0].Run()", KEPT)]);
}

/// A review that did not load every file of the package that writes the collection, or of the one
/// that declares the element, cannot know what else is declared there.
#[test]
fn known_limit_a_review_of_a_part_of_the_package_leaves_the_element_possible() {
    let use_go = "package a\n\nimport \"example/q\"\n\nfunc A(ts []*q.T) { ts[0].Run() }\n";
    let files = [
        ("q/q.go", Q),
        ("q/more.go", "package q\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
        ("a/more.go", "package a\n"),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let of = |more: &[&str]| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "q/q.go"];
        reviewed.extend(more);
        let optional = ["a/more.go", "q/more.go"];
        let call = ("a/use.go", use_go, "ts[0].Run()");
        reviewed_answer(root.path(), &reviewed, &optional, call).0
    };
    assert_eq!(of(&["a/more.go", "q/more.go"]), ["T q/q.go exact"]);
    assert_eq!(of(&["a/more.go"]), ["drop MultiOwnerCollision"]);
    assert_eq!(of(&["q/more.go"]), ["drop MultiOwnerCollision"]);
}

fn write(root: &Path, go_mod: &str, files: &[(&str, &str)]) {
    std::fs::write(root.join("go.mod"), go_mod).unwrap();
    for (path, source) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
}

/// The graph of a program with a `go.mod` of its own, after `go vet` when `PRISM_GO_VET` is set.
#[track_caller]
fn module(go_mod: &str, files: &[(&str, &str)]) -> CallGraph {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), go_mod, files);
    if std::env::var_os("PRISM_GO_VET").is_some() {
        let output = std::process::Command::new("go")
            .args(["vet", "./..."])
            .current_dir(root.path())
            .env("GOPROXY", "off")
            .env("GOSUMDB", "off")
            .env("GOTOOLCHAIN", "local")
            .env("GOWORK", "off")
            .output()
            .expect("run offline go vet");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "go vet: {said}");
    }
    load_graph(root.path())
}

/// Two values of a range over an iterator function are what it yields, not elements.
#[test]
fn control_a_range_over_a_function_keeps_its_answer() {
    let use_go = "package a\n\nimport \"example/q\"\n\n\
                  func A(all func(func(int, *q.T) bool)) {\n\tfor _, t := range all {\n\t\tt.Run()\n\t}\n}\n";
    let files = [("q/q.go", Q), ("a/other.go", OTHER), ("a/use.go", use_go)];
    let graph = module("module example\n\ngo 1.23\n", &files);
    let (targets, _) = answer(&graph, use_go, "a/use.go", "t.Run()");
    assert_eq!(targets, ["drop MultiOwnerCollision"]);
}

/// Known limit (#1088): Go builds this program with the vendored `q`, whose `T` has `Run` from
/// `Base`, and prism reads the directory that `replace` names. The field was wrong before
/// elements were read; the element agrees with it. Correct both together.
#[test]
fn known_limit_a_vendored_module_is_read_from_its_replacement() {
    let go_mod = "module example\n\ngo 1.24\n\nrequire example.com/q v0.0.0\n\n\
                  replace example.com/q => ./dep\n";
    let use_go = "package a\n\nimport \"example.com/q\"\n\ntype Other struct{}\n\nfunc (*Other) Run() {}\n\n\
                  type S struct{ f *q.T }\n\nfunc (s *S) A() { s.f.Run() }\n\n\
                  func B(ts []*q.T) { ts[0].Run() }\n";
    let files = [
        ("dep/go.mod", "module example.com/q\n\ngo 1.24\n"),
        ("dep/q.go", "package q\n\ntype T struct{}\n\nfunc (*T) Run() {}\n"),
        (
            "vendor/example.com/q/q.go",
            "package q\n\ntype T struct{ Base }\n\ntype Base struct{}\n\nfunc (*Base) Run() {}\n",
        ),
        (
            "vendor/modules.txt",
            "# example.com/q v0.0.0 => ./dep\n## explicit; go 1.24\nexample.com/q\n# example.com/q => ./dep\n",
        ),
        ("a/use.go", use_go),
    ];
    let graph = module(go_mod, &files);
    for call in ["s.f.Run()", "ts[0].Run()"] {
        let (targets, _) = answer(&graph, use_go, "a/use.go", call);
        assert_eq!(targets, ["T dep/q.go exact"], "{call}");
    }
}
