//! Elements of a collection with a name of its own, and elements that are interfaces (#1257).
//!
//! `type L []*T` has the elements of the type that its declaration writes. An element whose type is
//! an interface has the implementers of `var d Doer; d.Do()`. Programs, names and the way to ask
//! are those of `element_receiver_test.rs`: every program compiles with `go vet ./...`, and
//! `a.Other` has every method that is called.

use super::call_answers::reviewed_answer;
use super::element_receiver_test::{answers, write, KEPT, OTHER, OTHER_RUN, Q, SHARED, T_RUN};
use super::promoted_result_test::{all, vetted, Is};

const DOERS: Is = Is::Iface(&["Impl q/q.go"]);

#[test]
fn a_named_collection_has_the_elements_that_its_declaration_writes() {
    answers(
        SHARED,
        &[""],
        &[
            ("func A(l q.List) { l[0].Run() }", "l[0].Run()", T_RUN),
            (
                "func B(l q.List) {\n\tfor _, t := range l[1:] {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                T_RUN,
            ),
            // An alias, a name for a named type, and an alias of that.
            (
                "type A1 = []*q.T\n\nfunc C(l A1) { l[0].Run() }",
                "l[0].Run()",
                T_RUN,
            ),
            (
                "type N1 q.List\n\ntype N2 = N1\n\nfunc D(l N2) { l[0].Run() }",
                "l[0].Run()",
                T_RUN,
            ),
            // The name is an element, a field, an embed.
            (
                "func E(ls map[string]q.List) { ls[\"a\"][0].Run() }",
                "ls[\"a\"][0].Run()",
                T_RUN,
            ),
            (
                "type F1 struct{ l q.List }\n\nfunc F(f *F1) {\n\tl := f.l\n\tl[0].Run()\n}",
                "l[0].Run()",
                T_RUN,
            ),
            (
                "type G1 struct{ q.List }\n\nfunc G(g G1) { g.List[0].Run() }",
                "g.List[0].Run()",
                T_RUN,
            ),
            // A named map of named slices, and an array.
            (
                "type H1 map[string]q.List\n\nfunc H(h H1) {\n\tif l, ok := h[\"a\"]; ok {\n\t\tl[0].Run()\n\t}\n}",
                "l[0].Run()",
                T_RUN,
            ),
            (
                "type I1 [2]Other\n\nfunc I(i I1) { i[1].Run() }",
                "i[1].Run()",
                OTHER_RUN,
            ),
            (
                "func J() {\n\tl := q.List{}\n\tl[0].Run()\n}",
                "l[0].Run()",
                T_RUN,
            ),
            (
                "func K() {\n\tl := make(q.List, 1)\n\tl[0].Run()\n}",
                "l[0].Run()",
                T_RUN,
            ),
            // The elements are read in the file of the declaration: `q` is another name here.
            (
                "type Deep struct{ Other }\n\nfunc L(l q.List) { l[0].Sub.Go() }",
                "l[0].Sub.Go()",
                Is::Direct("Core q/q.go"),
            ),
        ],
    );
}

#[test]
fn a_method_of_a_named_collection_reads_its_own_elements() {
    answers(
        SHARED,
        &[""],
        &[
            (
                "type A1 []*q.T\n\nfunc (l A1) A() {\n\tfor _, t := range l {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                T_RUN,
            ),
            (
                "type B1 []*q.T\n\nfunc (l *B1) B() { (*l)[0].Run() }",
                "(*l)[0].Run()",
                T_RUN,
            ),
            (
                "type C1 []*q.T\n\nfunc (l *C1) C() {\n\tfor _, t := range *l {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                T_RUN,
            ),
            (
                "type D1 q.List\n\nfunc (l D1) D() { l[0].Run() }",
                "l[0].Run()",
                T_RUN,
            ),
            (
                "type E1 []q.Doer\n\nfunc (l E1) E() {\n\tfor _, d := range l {\n\t\td.Do()\n\t}\n}",
                "d.Do()",
                DOERS,
            ),
            // The receiver's name is another value before the call.
            (
                "type F1 []*q.T\n\nfunc (l F1) F(os []*Other) {\n\t{\n\t\tl := os\n\t\tl[0].Run()\n\t}\n}",
                "l[0].Run()",
                OTHER_RUN,
            ),
            // The named type itself is the receiver: no element, another rule.
            (
                "type G1 []*q.T\n\nfunc (l G1) Run() {}\n\nfunc (l G1) G() { l.Run() }",
                "l.Run()",
                Is::Direct("G1 a/case6.go"),
            ),
        ],
    );
}

/// The first two are read by `collection_receiver.rs`.
#[test]
fn an_interface_element_has_the_implementers_of_the_interface() {
    answers(
        SHARED,
        &[""],
        &[
            ("func A(ds []q.Doer) { ds[0].Do() }", "ds[0].Do()", DOERS),
            (
                "func B(ds []q.Doer) {\n\tfor _, d := range ds {\n\t\td.Do()\n\t}\n}",
                "d.Do()",
                DOERS,
            ),
            (
                "func C(ds [][]q.Doer) { ds[0][0].Do() }",
                "ds[0][0].Do()",
                DOERS,
            ),
            ("func D(ds ...q.Doer) { ds[0].Do() }", "ds[0].Do()", DOERS),
            (
                "func E() {\n\tds := []q.Doer{}\n\tds[0].Do()\n}",
                "ds[0].Do()",
                DOERS,
            ),
            (
                "type W struct{ d q.Doer }\n\nfunc F(ws []W) { ws[0].d.Do() }",
                "ws[0].d.Do()",
                DOERS,
            ),
            (
                "type AD = q.Doer\n\nfunc G(ds [][]AD) { ds[0][0].Do() }",
                "ds[0][0].Do()",
                DOERS,
            ),
            (
                "type H1 []q.Doer\n\nfunc H(ds H1) { ds[0].Do() }",
                "ds[0].Do()",
                DOERS,
            ),
            // A struct that only has the method by an embedded interface: known limit.
            (
                "type WE struct{ q.Doer }\n\nfunc I(ws []WE) { ws[0].Do() }",
                "ws[0].Do()",
                KEPT,
            ),
            (
                "func J(xs []interface{ Run() }) { xs[0].Run() }",
                "xs[0].Run()",
                KEPT,
            ),
            // No type of the program implements it.
            (
                "type No interface {\n\tDo()\n\tnever()\n}\n\nfunc K(ns ...No) { ns[0].Do() }",
                "ns[0].Do()",
                KEPT,
            ),
        ],
    );
}

/// The element of a generic type is what the call's type arguments say, and a local type is
/// not the one of the package.
#[test]
fn generic_and_local_collection_types_are_refused() {
    let own = "package a\n\nimport \"example/q\"\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\n\
               type R interface{ Run() }\n\ntype NL[T R] []T\n\ntype L []*q.T\n";
    let shared = [SHARED[0], SHARED[1], ("a/own.go", own)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(l NL[*Other]) { l[0].Run() }", "l[0].Run()", KEPT),
            ("func (l NL[T]) B() { l[0].Run() }", "l[0].Run()", KEPT),
            (
                "type C1 = NL[*Other]\n\nfunc C(l C1) { l[0].Run() }",
                "l[0].Run()",
                KEPT,
            ),
            (
                "func D() {\n\ttype L []*Other\n\tl := L{}\n\tl[0].Run()\n}",
                "l[0].Run()",
                KEPT,
            ),
            (
                "func E() {\n\ttype L []*Other\n\tl := make(L, 1)\n\tl[0].Run()\n}",
                "l[0].Run()",
                KEPT,
            ),
            (
                "func F() {\n\ttype L []*Other\n\tfor _, l := range []L{} {\n\t\tl[0].Run()\n\t}\n}",
                "l[0].Run()",
                KEPT,
            ),
            (
                "func G[L []*Other](l L) { l[0].Run() }",
                "l[0].Run()",
                KEPT,
            ),
            ("func H(l L) { l[0].Run() }", "l[0].Run()", T_RUN),
        ],
    );
}

/// Not a collection, or a value that no declaration of a collection types.
#[test]
fn control_other_named_types_keep_their_answers() {
    answers(
        SHARED,
        &[""],
        &[
            (
                "type A1 chan *q.T\n\nfunc A(c A1) {\n\tfor t := range c {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            (
                "type B1 func(func(int, *q.T) bool)\n\nfunc B(l []B1) {\n\tl[0](func(_ int, t *q.T) bool {\n\t\tt.Run()\n\t\treturn true\n\t})\n}",
                "t.Run()",
                T_RUN,
            ),
            // The key of a map, not its element.
            (
                "type C1 map[*q.T]*Other\n\nfunc C(m C1) {\n\tfor t := range m {\n\t\tt.Run()\n\t}\n}",
                "t.Run()",
                KEPT,
            ),
            // Known limits: a pointer to a named array, a conversion, a call.
            (
                "type D1 *[]*q.T\n\nfunc D(l D1) { (*l)[0].Run() }",
                "(*l)[0].Run()",
                KEPT,
            ),
            (
                "func E(ts []*q.T) { q.List(ts)[0].Run() }",
                "q.List(ts)[0].Run()",
                KEPT,
            ),
            (
                "func mk() q.List { return nil }\n\nfunc F() { mk()[0].Run() }",
                "mk()[0].Run()",
                KEPT,
            ),
        ],
    );
}

/// Four names may stand between the value and the written collection, and not five.
#[test]
fn four_names_are_followed_and_not_five() {
    let chain = "package a\n\nimport \"example/q\"\n\ntype L1 []*q.T\n\ntype L2 L1\n\n\
                 type L3 L2\n\ntype L4 L3\n\ntype L5 L4\n";
    let shared = [SHARED[0], SHARED[1], ("a/chain.go", chain)];
    answers(
        &shared,
        &[""],
        &[
            ("func A(l L4) { l[0].Run() }", "l[0].Run()", T_RUN),
            ("func B(l L5) { l[0].Run() }", "l[0].Run()", KEPT),
        ],
    );
}

/// Under the tag `flip` the collection, or the type of its elements, is another one.
#[test]
fn a_collection_of_one_build_is_refused() {
    let flip =
        "//go:build flip\n\npackage a\n\nimport \"example/q\"\n\ntype L []*q.T\n\ntype E = q.T\n\n\
                type D interface{ Do() }\n";
    let flop = "//go:build !flip\n\npackage a\n\ntype L []*Other\n\ntype E = Other\n\n\
                type D interface{ Do(int) }\n";
    let shared = [
        SHARED[0],
        SHARED[1],
        ("a/flip.go", flip),
        ("a/flop.go", flop),
    ];
    answers(
        &shared,
        &["", "flip"],
        &[
            ("func A(l L) { l[0].Run() }", "l[0].Run()", KEPT),
            (
                "type B1 L\n\nfunc B(l B1) { l[0].Run() }",
                "l[0].Run()",
                KEPT,
            ),
            (
                "type C1 []*E\n\nfunc C(l C1) { l[0].Run() }",
                "l[0].Run()",
                KEPT,
            ),
            (
                "type G1 []*Other\n\nfunc G(l G1) { l[0].Run() }",
                "l[0].Run()",
                OTHER_RUN,
            ),
        ],
    );
}

/// Go never reads `_l.go`; the second declaration there leaves the call possible, which is safe.
#[test]
fn known_limit_dot_imports_and_ignored_files_leave_the_element_possible() {
    let dot = "package a\n\nimport . \"example/q\"\n\nfunc A(l List) { l[0].Run() }\n";
    let own = "package a\n\nimport \"example/q\"\n\ntype L []*q.T\n\nfunc B(l L) { l[0].Run() }\n";
    let ignored = "package a\n\ntype L []*Other\n";
    for (user, extra) in [(dot, "package a\n"), (own, ignored)] {
        let files = [
            ("q/q.go", Q),
            ("a/other.go", OTHER),
            ("a/use.go", user),
            ("a/_l.go", extra),
        ];
        let built = vetted(&files, &[""]);
        all(&built, &[("a/use.go", "l[0].Run()", KEPT)]);
    }
}

/// A review must have read every file of each package that a name on the way belongs to.
#[test]
fn a_review_of_a_part_of_a_package_on_the_way_leaves_the_element_possible() {
    let use_go = "package a\n\nimport \"example/m\"\n\nfunc A(l m.M) { l[0].Run() }\n";
    let files = [
        ("q/q.go", Q),
        (
            "m/m.go",
            "package m\n\nimport \"example/l\"\n\ntype M = l.L\n",
        ),
        ("m/more.go", "package m\n"),
        (
            "l/l.go",
            "package l\n\nimport \"example/q\"\n\ntype L []*q.T\n",
        ),
        ("l/more.go", "package l\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let of = |more: &[&str]| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "q/q.go", "m/m.go", "l/l.go"];
        reviewed.extend(more);
        let optional = ["m/more.go", "l/more.go"];
        let call = ("a/use.go", use_go, "l[0].Run()");
        reviewed_answer(root.path(), &reviewed, &optional, call).0
    };
    assert_eq!(of(&["m/more.go", "l/more.go"]), ["T q/q.go exact"]);
    assert_eq!(of(&["m/more.go"]), ["drop MultiOwnerCollision"]);
    assert_eq!(of(&["l/more.go"]), ["drop MultiOwnerCollision"]);
}
