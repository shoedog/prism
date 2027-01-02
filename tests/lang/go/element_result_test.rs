//! Values that start at the result of a call, or go through one (#1257): `rows := load();
//! rows[0].Run()`, `items, err := list(); items[i].Run()`, `h.Conf().db.Run()`,
//! `s.ts[0].Next().Run()`.
//!
//! The result has the type that the one declaration of the function writes, read in its file.
//! Programs, names and the way to ask are those of `element_receiver_test.rs`: every program
//! compiles with `go vet ./...`, and `a.Other` has every method that is called.

use super::element_receiver_test::{KEPT, OTHER_RUN, SHARED, T_RUN};
use super::promoted_result_test::{all, vetted, Is};

const DOERS: Is = Is::Iface(&["Impl q/q.go"]);
const CORE_GO: Is = Is::Direct("Core q/q.go");

/// Functions and methods of a package `p`, whose file has the package `q` under another name.
const P: &str = "package p\n\nimport r \"example/q\"\n\n\
    func One() *r.T { return nil }\n\nfunc Load() []*r.T { return nil }\n\n\
    func List() ([]*r.T, error) { return nil, nil }\n\n\
    func Two() (a, b []*r.T, m map[string][]r.T) { return }\n\n\
    func Named() r.List { return nil }\n\nfunc Doers() []r.Doer { return nil }\n\n\
    func Doer() (r.Doer, error) { return nil, nil }\n\nfunc Of(int) *H { return nil }\n\n\
    type H struct {\n\tT  *r.T\n\tTs []*r.T\n\tL  r.List\n\tHs map[string]*H\n\tF  func() []*r.T\n}\n\n\
    func (h *H) All() []*r.T { return h.Ts }\n\nfunc (h H) Pair() (*H, bool) { return nil, false }\n\n\
    func (h *H) Next() *H { return h }\n\nfunc (h *H) Err() error { return nil }\n\n\
    type Up struct{ *H }\n\ntype Src interface{ All() []*r.T }\n\n\
    type Hs []*H\n\nfunc (l Hs) First() *H { return l[0] }\n";

const WITH_P: &[(&str, &str)] = &[
    SHARED[0],
    SHARED[1],
    SHARED[2],
    ("p/p.go", P),
    (
        "a/p.go",
        "package a\n\nimport \"example/p\"\n\nfunc load() []*Other { return nil }\n\n\
         func one() *S { return nil }\n\nfunc up() *p.Up { return nil }\n",
    ),
];

/// The cases, each with the packages `p` and `q` as far as its text names them.
#[track_caller]
fn with_p(cases: &[(&str, &str, Is)]) {
    let mut files = WITH_P.to_vec();
    let written: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(at, (body, ..))| {
            let import = |name: &str| {
                if body.contains(&format!("{name}.")) {
                    format!("import \"example/{name}\"\n\n")
                } else {
                    String::new()
                }
            };
            (
                format!("a/case{at}.go"),
                format!("package a\n\n{}{}{body}\n", import("p"), import("q")),
            )
        })
        .collect();
    files.extend(written.iter().map(|(p, s)| (p.as_str(), s.as_str())));
    let asked: Vec<_> = written
        .iter()
        .zip(cases)
        .map(|((path, _), (_, call, is))| (path.as_str(), *call, *is))
        .collect();
    all(&vetted(&files, &[""]), &asked);
}

#[test]
fn a_collection_can_be_the_result_of_a_function() {
    with_p(&[
        (
            "func A() {\n\trows := p.Load()\n\trows[0].Run()\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        (
            "func B(i int) {\n\titems, err := p.List()\n\tif err != nil {\n\t\treturn\n\t}\n\titems[i].Run()\n}",
            "items[i].Run()",
            T_RUN,
        ),
        (
            "func C() {\n\tfor _, t := range p.Load() {\n\t\tt.Run()\n\t}\n}",
            "t.Run()",
            T_RUN,
        ),
        ("func D() { p.Load()[0].Run() }", "p.Load()[0].Run()", T_RUN),
        (
            "func E() {\n\tvar rows = p.Load()[1:]\n\tt := rows[0]\n\tt.Run()\n}",
            "t.Run()",
            T_RUN,
        ),
        (
            "func F() {\n\tvar rows, err = p.List()\n\trows[0].Run()\n\t_ = err\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        (
            "func G() {\n\trows := load()\n\trows[0].Run()\n}",
            "rows[0].Run()",
            OTHER_RUN,
        ),
        // Each name has the result at its position, also of a group `a, b []T`.
        (
            "func H1() {\n\t_, b, _ := p.Two()\n\tb[0].Run()\n}",
            "b[0].Run()",
            T_RUN,
        ),
        (
            "func I() {\n\t_, _, m := p.Two()\n\tm[\"a\"][0].Run()\n}",
            "m[\"a\"][0].Run()",
            T_RUN,
        ),
        (
            "func J() {\n\tos, ts := load(), p.Load()\n\tts[0].Run()\n\t_ = os\n}",
            "ts[0].Run()",
            T_RUN,
        ),
        // A named collection, and elements that are interfaces.
        (
            "func K() {\n\tl := p.Named()\n\tl[0].Run()\n}",
            "l[0].Run()",
            T_RUN,
        ),
        (
            "func L() {\n\tfor _, d := range p.Doers() {\n\t\td.Do()\n\t}\n}",
            "d.Do()",
            DOERS,
        ),
    ]);
}

#[test]
fn a_collection_can_be_the_result_of_a_method() {
    with_p(&[
        (
            "func A(h *p.H) {\n\tts := h.All()\n\tts[0].Run()\n}",
            "ts[0].Run()",
            T_RUN,
        ),
        (
            "func B(h *p.H) {\n\tfor _, t := range h.Hs[\"a\"].All() {\n\t\tt.Run()\n\t}\n}",
            "t.Run()",
            T_RUN,
        ),
        (
            "func C(h p.H) {\n\tn, ok := h.Pair()\n\tif ok {\n\t\tn.Ts[0].Run()\n\t}\n}",
            "n.Ts[0].Run()",
            T_RUN,
        ),
        (
            "func D(m *M) { m.ID().All()[0].Run() }",
            "m.ID().All()[0].Run()",
            OTHER_RUN,
        ),
        // The method of an embed, of an interface, of a named collection.
        (
            "func E(u p.Up) { u.All()[0].Run() }",
            "u.All()[0].Run()",
            T_RUN,
        ),
        (
            "func F(s p.Src) {\n\tfor _, t := range s.All() {\n\t\tt.Run()\n\t}\n}",
            "t.Run()",
            T_RUN,
        ),
        (
            "func G(l p.Hs) { l.First().Ts[0].Run() }",
            "l.First().Ts[0].Run()",
            T_RUN,
        ),
        // From one call to the next.
        (
            "func H1() { p.Of(1).Next().Next().All()[0].Run() }",
            "p.Of(1).Next().Next().All()[0].Run()",
            T_RUN,
        ),
    ]);
}

#[test]
fn a_result_without_an_element_is_read_too() {
    with_p(&[
        ("func A() { p.One().Run() }", "p.One().Run()", T_RUN),
        ("func B() { p.Of(1).T.Run() }", "p.Of(1).T.Run()", T_RUN),
        (
            "func C() {\n\th := p.Of(1)\n\th.T.Run()\n}",
            "h.T.Run()",
            T_RUN,
        ),
        (
            "func D(h *p.H) {\n\tn, _ := h.Next().Pair()\n\tn.T.Sub.Go()\n}",
            "n.T.Sub.Go()",
            CORE_GO,
        ),
        (
            "func E(h *p.H) {\n\tt := h.Next().T\n\tt.Run()\n}",
            "t.Run()",
            T_RUN,
        ),
        // The one level of an embed.
        ("func F() { up().T.Run() }", "up().T.Run()", T_RUN),
    ]);
}

#[test]
fn a_method_can_follow_an_element() {
    with_p(&[
        (
            "func A(hs []*p.H) { hs[0].Next().T.Run() }",
            "hs[0].Next().T.Run()",
            T_RUN,
        ),
        (
            "func B(hs []*p.H) {\n\tfor _, h := range hs {\n\t\tt := h.Next().All()[0]\n\t\tt.Run()\n\t}\n}",
            "t.Run()",
            T_RUN,
        ),
        (
            "func C(h *p.H) {\n\tn, ok := h.Hs[\"a\"].Pair()\n\t_ = ok\n\tn.Next().Err()\n}",
            "n.Next().Err()",
            Is::Direct("H p/p.go"),
        ),
        (
            "type D1 struct{}\n\nfunc (D1) Get() *q.T { return nil }\n\nfunc D(ds map[int]D1) { ds[1].Get().Run() }",
            "ds[1].Get().Run()",
            T_RUN,
        ),
        // The method is the one of the element, not of the call's name alone.
        (
            "type E1 struct{}\n\nfunc (E1) Get() *Other { return nil }\n\nfunc E(es []E1) {\n\to := es[0].Get()\n\to.Run()\n}",
            "o.Run()",
            OTHER_RUN,
        ),
    ]);
}

/// The type of a local is that of its declaration, whatever is assigned later, and the
/// declaration is the one that the name has where it stands.
#[test]
fn each_local_has_the_result_of_its_own_declaration() {
    with_p(&[
        // Assigned after the declaration, in a closure too.
        (
            "func A(f *Other) {\n\trows := p.Load()\n\trows = nil\n\tfunc() { rows = append(rows, p.One()) }()\n\trows[0].Run()\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        (
            "func B() {\n\tvar rows []*Other\n\tfunc() { rows = load() }()\n\trows[0].Run()\n}",
            "rows[0].Run()",
            OTHER_RUN,
        ),
        // Shadowed before the call, and only after it.
        (
            "func C() {\n\trows := p.Load()\n\t{\n\t\trows := load()\n\t\trows[0].Run()\n\t}\n\t_ = rows\n}",
            "rows[0].Run()",
            OTHER_RUN,
        ),
        (
            "func D() {\n\trows := p.Load()\n\t{\n\t\trows := load()\n\t\t_ = rows\n\t}\n\trows[0].Run()\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        // `if`: the declaration of the statement, in its branches and not after it.
        (
            "func E(rows []*Other) {\n\tif rows, err := p.List(); err != nil {\n\t\treturn\n\t} else {\n\t\trows[0].Run()\n\t}\n\t_ = rows\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        (
            "func F(rows []*Other) {\n\tif rows, err := p.List(); err != nil {\n\t\t_ = rows\n\t}\n\trows[0].Run()\n}",
            "rows[0].Run()",
            OTHER_RUN,
        ),
        (
            "func G(x *Other) {\n\tif x, err := p.Doer(); err == nil {\n\t\tx.Do()\n\t}\n\t_ = x\n}",
            "x.Do()",
            DOERS,
        ),
        // `:=` declares only the names that are new in its block.
        (
            "func H1() {\n\trows, err := p.List()\n\tb, err := one(), err\n\trows[0].Run()\n\t_, _ = b, err\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        (
            "func I() (rows []*Other, err error) {\n\trows, x := load(), 1\n\trows[0].Run()\n\t_ = x\n\treturn\n}",
            "rows[0].Run()",
            OTHER_RUN,
        ),
        (
            "func J() (rows []*Other, err error) {\n\tif rows, err := p.List(); err == nil {\n\t\trows[0].Run()\n\t}\n\treturn\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        // A second declaration in a branch.
        (
            "func K(b bool) {\n\ts := one()\n\tif b {\n\t\ts, err := p.List()\n\t\ts[0].Run()\n\t\t_ = err\n\t}\n\t_ = s\n}",
            "s[0].Run()",
            T_RUN,
        ),
        (
            "func L(b bool) {\n\ts := one()\n\tif b {\n\t\ts, err := p.List()\n\t\t_, _ = s, err\n\t}\n\ts.os[0].Run()\n}",
            "s.os[0].Run()",
            OTHER_RUN,
        ),
        (
            "func N(n int) {\n\tswitch rows := p.Load(); n {\n\tcase 1:\n\t\trows := load()\n\t\trows[0].Run()\n\tdefault:\n\t\t_ = rows\n\t}\n}",
            "rows[0].Run()",
            OTHER_RUN,
        ),
        // The value of the name stands before the name is declared.
        (
            "func O(p1 *p.H) {\n\tp1.Ts = nil\n\tif p1, ok := p1.Pair(); ok {\n\t\tp1.T.Run()\n\t}\n}",
            "p1.T.Run()",
            T_RUN,
        ),
    ]);
}

/// `load`, `p` or `h` is a local name here, or the called thing is a value of a function type, which
/// writes its own result (`function_value_test.rs`).
#[test]
fn a_declared_function_gives_its_result_only_where_its_name_means_it() {
    with_p(&[
        (
            "func A(load func() []*q.T) {\n\trows := load()\n\trows[0].Run()\n}",
            "rows[0].Run()",
            T_RUN,
        ),
        (
            "func B() {\n\tload := p.Load\n\trows := load()\n\trows[0].Run()\n}",
            "rows[0].Run()",
            KEPT,
        ),
        (
            "var _ = p.One\n\ntype pk struct{}\n\nfunc (pk) Load() []*Other { return nil }\n\nfunc C(p pk) { p.Load()[0].Run() }",
            "p.Load()[0].Run()",
            OTHER_RUN,
        ),
        (
            "func D(h *p.H) { h.F()[0].Run() }",
            "h.F()[0].Run()",
            T_RUN,
        ),
        (
            "var loader = func() []*q.T { return nil }\n\nfunc E() { loader()[0].Run() }",
            "loader()[0].Run()",
            T_RUN,
        ),
        (
            "func F() { func() []*q.T { return nil }()[0].Run() }",
            "func() []*q.T { return nil }()[0].Run()",
            T_RUN,
        ),
        // A conversion.
        (
            "func G(ts []*q.T) { q.List(ts)[0].Run() }",
            "q.List(ts)[0].Run()",
            T_RUN,
        ),
        // A package variable has the type of its value.
        (
            "var hv = p.Of(1)\n\nfunc H1() { hv.All()[0].Run() }",
            "hv.All()[0].Run()",
            T_RUN,
        ),
        // The result is a channel, a function or a struct without a name.
        (
            "func ch() chan *q.T { return nil }\n\nfunc I() {\n\tt := <-ch()\n\tt.Run()\n}",
            "t.Run()",
            KEPT,
        ),
        (
            "func st() []struct{ t *q.T } { return nil }\n\nfunc J() { st()[0].t.Run() }",
            "st()[0].t.Run()",
            KEPT,
        ),
        // The control: the functions themselves.
        ("func K() { load()[0].Run() }", "load()[0].Run()", OTHER_RUN),
    ]);
}

/// Eight declarations and results are read for one receiver, and not nine.
#[test]
fn eight_origins_are_read_and_not_nine() {
    with_p(&[
        (
            "func A(h *p.H) { h.Next().Next().Next().Next().Next().Next().All()[0].Run() }",
            "h.Next().Next().Next().Next().Next().Next().All()[0].Run()",
            T_RUN,
        ),
        (
            "func B(h *p.H) { h.Next().Next().Next().Next().Next().Next().Next().All()[0].Run() }",
            "h.Next().Next().Next().Next().Next().Next().Next().All()[0].Run()",
            KEPT,
        ),
    ]);
}
