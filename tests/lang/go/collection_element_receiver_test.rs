//! A method called on an element of a slice, array or map whose element type is written (#1180).
//!
//! Each call is found by its source span and its whole answer is compared: every target with its
//! grade, and the drop reason. The slice turns these red on its base: `range_value`, `index`,
//! `local_from_index`, `map_comma_ok`, `map_with_interface_key_gives_the_value`,
//! `qualified_element`, `in_a_closure`, `parenthesized`, both `local_type_*` tests,
//! `element_type_is_read_where_it_is_written`, `alias_and_defined_interface_elements` and
//! `interface_declared_in_another_file_rises_from_name_only`. Every other test answers the same
//! before and after.
//!
//! `use.go` holds `Decoy`, whose `Run` is the only one of its file: a call that the rule does not
//! type answers it by the name, so a target typed by mistake cannot hide.

use super::test_support::build_go;
use prism::call_graph::CallGraph;
use prism::resolution::{ReceiverRecoveryConfig, ResolutionConfidence};
use std::collections::{BTreeMap, BTreeSet};

/// `T` implements `M`; `T.Run` is line 6.
const TYPES: &str =
    "package p\n\ntype M interface{ Run(); Mine() }\ntype T struct{}\n\nfunc (T) Run()  {}\nfunc (T) Mine() {}\n";
/// The head of `use.go`; `Decoy.Run` is line 5.
const HEAD: &str = "package p\n\ntype Decoy struct{}\n\nfunc (Decoy) Run() {}\n\n";

const T_RUN: &str = "types.go:6 exact";
const DECOY: &str = "use.go:5 nameonly";

struct Program {
    source: String,
    graph: CallGraph,
}

/// The targets of the call spelled `call`, the first one after `after`.
fn answer_of(graph: &CallGraph, source: &str, after: &str, call: &str) -> Vec<String> {
    let from = source.find(after).unwrap_or_else(|| panic!("no {after}"));
    let start = from
        + source[from..]
            .find(call)
            .unwrap_or_else(|| panic!("no {call}"));
    let end = start + call.len();
    let answers: BTreeSet<Vec<String>> = graph
        .calls
        .values()
        .flatten()
        .filter(|site| {
            site.caller.file == "use.go" && (site.start_byte, site.end_byte) == (start, end)
        })
        .map(|site| {
            let outcome = graph.resolve_call_site_full(site);
            let mut answer: Vec<_> = outcome
                .resolved
                .iter()
                .map(|r| {
                    let grade = match r.confidence {
                        ResolutionConfidence::Exact => "exact",
                        ResolutionConfidence::NameOnly => "nameonly",
                    };
                    format!("{}:{} {grade}", r.target.file, r.target.start_line)
                })
                .collect();
            answer.sort();
            answer.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
            answer
        })
        .collect();
    assert_eq!(
        answers.len(),
        1,
        "{call} after {after}: one answer {answers:?}"
    );
    answers.into_iter().next().unwrap()
}

impl Program {
    fn ask(&self, after: &str, call: &str) -> Vec<String> {
        answer_of(&self.graph, &self.source, after, call)
    }
}

/// `use.go` as written, beside `types.go` and `extra`.
fn program_of(source: String, extra: &[(&str, &str)]) -> Program {
    let mut sources = vec![("types.go", TYPES), ("use.go", source.as_str())];
    sources.extend_from_slice(extra);
    let graph = build_go(&sources);
    Program { source, graph }
}

fn program(body: &str) -> Program {
    program_of(format!("{HEAD}{body}"), &[])
}

fn all_exact(program: &Program, function: &str, call: &str) -> bool {
    let answer = program.ask(&format!("func {function}("), call);
    !answer.is_empty() && answer.iter().all(|target| target.ends_with(" exact"))
}

/// Every `(function, call)` of one program has the answer `expected`.
fn all(program: &Program, expected: &[&str], calls: &[(&str, &str)]) {
    for (function, call) in calls {
        let marker = format!("func {function}(");
        assert_eq!(program.ask(&marker, call), expected, "{call} in {function}");
    }
}

#[test]
fn range_value() {
    let p = program(
        "func f(ms []M) {\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func g(ms [2]M) {\n\tfor i, m := range ms {\n\t\t_ = i\n\t\tm.Run()\n\t}\n}\n\
         func h(ms map[string]M) {\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func v() {\n\tvar ms []M\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n",
    );
    let calls = ["f", "g", "h", "v"].map(|f| (f, "m.Run()"));
    all(&p, &[T_RUN], &calls);
}

#[test]
fn index() {
    let p = program(
        "func f(ms []M) { ms[0].Run() }\n\
         func g(ms [2]M) { ms[1].Run() }\n\
         func h(byName map[string]M) { byName[\"x.y\"].Run() }\n\
         func i(ms []M, n int) { ms[n+1].Run() }\n\
         func v() {\n\tvar ms []M\n\tms[0].Run()\n}\n\
         func w() {\n\tvar ms []M = []M{T{}}\n\tms[0].Run()\n}\n\
         func x() {\n\tvar (\n\t\ta, b map[int]M\n\t)\n\ta[0].Run()\n\tb[1].Run()\n}\n",
    );
    all(
        &p,
        &[T_RUN],
        &[
            ("f", "ms[0].Run()"),
            ("g", "ms[1].Run()"),
            ("h", "byName[\"x.y\"].Run()"),
            ("i", "ms[n+1].Run()"),
            ("v", "ms[0].Run()"),
            ("w", "ms[0].Run()"),
            ("x", "a[0].Run()"),
            ("x", "b[1].Run()"),
        ],
    );
}

#[test]
fn local_from_index() {
    let p = program(
        "func f(ms []M) {\n\tm := ms[0]\n\tm.Run()\n}\n\
         func g(byName map[string]M) {\n\tm := byName[\"x\"]\n\tm.Run()\n}\n\
         func h(ms []M) {\n\tif m := ms[0]; m != nil {\n\t\tm.Run()\n\t}\n}\n\
         func i(ms []M) {\n\tswitch m := ms[0]; {\n\tdefault:\n\t\tm.Run()\n\t}\n}\n\
         func j(ms []M) {\n\tm := ms[0]\n\tm, n := ms[1], 1\n\t_ = n\n\tm.Run()\n}\n",
    );
    let calls = ["f", "g", "h", "i", "j"].map(|f| (f, "m.Run()"));
    all(&p, &[T_RUN], &calls);
}

#[test]
fn map_comma_ok() {
    let p = program(
        "func f(byName map[string]M) {\n\tif m, ok := byName[\"x\"]; ok {\n\t\tm.Run()\n\t}\n}\n\
         func g(byName map[string]M) {\n\tm, ok := byName[\"x\"]\n\tif ok {\n\t\tm.Run()\n\t}\n}\n\
         func h(byName map[string]M) {\n\tm, _ := byName[\"x\"]\n\tm.Run()\n}\n\
         func v() {\n\tvar byName map[string]M\n\tm, _ := (byName[\"x\"])\n\tm.Run()\n}\n",
    );
    let calls = ["f", "g", "h", "v"].map(|f| (f, "m.Run()"));
    all(&p, &[T_RUN], &calls);
}

#[test]
fn map_with_interface_key_gives_the_value() {
    let p = program_of(
        format!(
            "{HEAD}func f(byKey map[K]M, k K) {{ byKey[k].Run() }}\n\
             func g(byKey map[K]M) {{\n\tfor _, m := range byKey {{\n\t\tm.Run()\n\t}}\n}}\n\
             func h(byKey map[[2]K]M, k [2]K) {{ byKey[k].Run() }}\n"
        ),
        &[(
            "keys.go",
            "package p\n\ntype K interface{ Run(); Key() }\ntype U struct{}\n\nfunc (U) Run() {}\nfunc (U) Key() {}\n",
        )],
    );
    all(
        &p,
        &[T_RUN],
        &[
            ("f", "byKey[k].Run()"),
            ("g", "m.Run()"),
            ("h", "byKey[k].Run()"),
        ],
    );
}

/// The element type is written `api.M`, where `api` is the import; the body of `f` gives the
/// name another meaning at the call.
#[test]
fn qualified_element() {
    let p = program_of(
        "package p\n\nimport \"example/api\"\n\ntype Decoy struct{}\n\nfunc (Decoy) Run() {}\n\n\
         func f(ms []api.M) {\n\tapi := 1\n\t_ = api\n\tms[0].Run()\n}\n\
         func g(ms []api.M) {\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n"
            .to_string(),
        &[(
            "api/api.go",
            "package api\n\ntype M interface{ Run(); Mine() }\n",
        )],
    );
    all(&p, &[T_RUN], &[("f", "ms[0].Run()"), ("g", "m.Run()")]);
}

#[test]
fn in_a_closure() {
    let p = program(
        "func f(ms []M) {\n\tfunc() {\n\t\tms[0].Run()\n\t}()\n\tfunc() {\n\t\tfor _, m := range ms {\n\t\t\tm.Run()\n\t\t}\n\t}()\n}\n\
         func g() {\n\th := func(ms []M) {\n\t\tms[0].Run()\n\t}\n\th(nil)\n}\n\
         func i(ms []M) {\n\tm := ms[0]\n\tfunc() {\n\t\tm.Run()\n\t}()\n}\n\
         func j() {\n\tvar ms []M\n\tdefer func() {\n\t\tm := ms[0]\n\t\tm.Run()\n\t}()\n}\n",
    );
    all(
        &p,
        &[T_RUN],
        &[
            ("f", "ms[0].Run()"),
            ("f", "m.Run()"),
            ("g", "ms[0].Run()"),
            ("i", "m.Run()"),
            ("j", "m.Run()"),
        ],
    );
}

#[test]
fn parenthesized() {
    let p = program(
        "func f(ms []M) { (ms[0]).Run() }\n\
         func g(ms []M) { (ms)[0].Run() }\n\
         func h(ms []M) {\n\tm := (ms[0])\n\t(m).Run()\n}\n\
         func i(ms []M) {\n\tfor _, m := range (ms) {\n\t\t((m)).Run()\n\t}\n}\n",
    );
    all(
        &p,
        &[T_RUN],
        &[
            ("f", "(ms[0]).Run()"),
            ("g", "(ms)[0].Run()"),
            ("h", "(m).Run()"),
            ("i", "((m)).Run()"),
        ],
    );
}

/// The collection is written before the local type that takes the element's name.
#[test]
fn local_type_declared_after_the_collection() {
    let p = program(
        "func f() {\n\tvar ms []M\n\ttype M interface{ Run() }\n\tvar _ M\n\tms[0].Run()\n\
         \tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n",
    );
    all(&p, &[T_RUN], &[("f", "ms[0].Run()"), ("f", "m.Run()")]);
}

/// Where the collection is read a local type has the element's name; the parameter that wrote
/// the element type does not see it.
#[test]
fn local_type_in_scope_at_the_collection() {
    let p = program(
        "func f(ms []M) {\n\ttype M struct{}\n\tvar _ M\n\tms[0].Run()\n\
         \tfor _, m := range ms {\n\t\tm.Run()\n\t}\n\tn := ms[1]\n\tn.Run()\n}\n",
    );
    all(
        &p,
        &[T_RUN],
        &[("f", "ms[0].Run()"), ("f", "m.Run()"), ("f", "n.Run()")],
    );
}

/// A type declared in a `default` clause ends with the clause, as one in a `case` does.
#[test]
fn local_type_in_a_default_clause_ends_with_it() {
    for (function, open) in [
        ("f", "switch n {"),
        ("g", "switch any(n).(type) {"),
        ("h", "select {"),
    ] {
        let body = format!(
            "func {function}(n int) {{\n\t{open}\n\tdefault:\n\t\ttype M struct{{}}\n\t\tvar in []M\n\
             \t\tin[0].Run()\n\t}}\n\tvar ms []M\n\tms[0].Run()\n}}\n"
        );
        let p = program(&body);
        all(&p, &[T_RUN], &[(function, "ms[0].Run()")]);
        assert!(!all_exact(&p, function, "in[0].Run()"), "{open}");
    }
}

/// The program prints `A B`: `xs` holds the package's `N`, `ys` the local one.
#[test]
fn element_type_is_read_where_it_is_written() {
    let source = "package p\n\n\
        type N interface {\n\tRun() string\n\tNarrow()\n}\n\
        type A struct{}\n\nfunc (A) Run() string { return \"A\" }\nfunc (A) Narrow()     {}\n\n\
        type B struct{}\n\nfunc (B) Run() string { return \"B\" }\n\n\
        func scope(xs []N) {\n\ttype N interface{ Run() string }\n\tvar ys []N = []N{B{}}\n\
        \tprintln(xs[0].Run(), ys[0].Run())\n}\n\n\
        func use() { scope([]N{A{}}) }\n";
    let p = program_of(source.to_string(), &[]);
    assert_eq!(p.ask("func scope(", "xs[0].Run()"), ["use.go:9 exact"]);
    // The local `N` is no declaration of the index: the answer stays what it was.
    assert_eq!(
        p.ask("func scope(", "ys[0].Run()"),
        ["drop MultiOwnerCollision"]
    );
}

#[test]
fn alias_and_defined_interface_elements() {
    let p = program(
        "type I = M\ntype D M\n\nfunc f(ms []I) { ms[0].Run() }\nfunc g(ms []D) { ms[0].Run() }\n",
    );
    all(&p, &[T_RUN], &[("f", "ms[0].Run()"), ("g", "ms[0].Run()")]);
}

#[test]
fn interface_declared_in_another_file_rises_from_name_only() {
    let graph_of = |body: &str| {
        let source = format!("package p\n\n{body}");
        let graph = build_go(&[("types.go", TYPES), ("use.go", &source)]);
        Program { source, graph }
    };
    let p = graph_of("func f(ms []M) { ms[0].Run() }\n");
    assert_eq!(p.ask("func f(", "ms[0].Run()"), [T_RUN]);
}

// The same before and after.

#[test]
fn range_key() {
    let p = program(
        "func f(byKey map[M]int) {\n\tfor m := range byKey {\n\t\tm.Run()\n\t}\n}\n\
         func g(byKey map[M]M) {\n\tfor m, _ := range byKey {\n\t\tm.Run()\n\t}\n}\n",
    );
    all(&p, &[DECOY], &[("f", "m.Run()"), ("g", "m.Run()")]);
}

/// The variable keeps its declared type `S`, which more types implement than `M`.
#[test]
fn range_assignment_into_existing_variable() {
    let p = program(
        "type S interface{ Run() }\n\n\
         func f(ms []M) {\n\tvar v S\n\tfor _, v = range ms {\n\t\tv.Run()\n\t}\n}\n",
    );
    all(&p, &[T_RUN, "use.go:5 exact"], &[("f", "v.Run()")]);
}

#[test]
fn channels_iterators_integers_and_strings() {
    // Ranging over an iterator function needs go 1.23.
    let p = program_of(
        format!(
            "{HEAD}{}",
            "func f(ch chan M) {\n\tfor m := range ch {\n\t\tm.Run()\n\t}\n}\n\
         func g(ch chan M) {\n\tm := <-ch\n\tm.Run()\n}\n\
         func h(seq func(yield func(M) bool)) {\n\tfor m := range seq {\n\t\tm.Run()\n\t}\n}\n\
         func i(seq func(yield func(int, M) bool)) {\n\tfor _, m := range seq {\n\t\tm.Run()\n\t}\n}\n\
         type Num int\n\nfunc (Num) Mine() {}\nfunc j() {\n\tfor m := range Num(3) {\n\t\tm.Mine()\n\t}\n}\n\
         func k(s string) {\n\tfor _, r := range s {\n\t\tm := Num(r)\n\t\tm.Mine()\n\t}\n}\n"
        ),
        &[("go.mod", "module example\n\ngo 1.23\n")],
    );
    let calls = ["f", "g", "h", "i"].map(|f| (f, "m.Run()"));
    all(&p, &[DECOY], &calls);
    assert_eq!(p.ask("func j(", "m.Mine()"), ["use.go:28 nameonly"]);
    // The character is converted: the conversion writes the type.
    assert_eq!(p.ask("func k(", "m.Mine()"), ["use.go:28 exact"]);
}

#[test]
fn var_with_an_index_value() {
    let p = program("func f(ms []M) {\n\tvar v = ms[0]\n\tv.Run()\n}\n");
    all(&p, &[DECOY], &[("f", "v.Run()")]);
}

#[test]
fn mixed_lists_on_the_right() {
    let p = program(
        "func f(ms []M) {\n\tn, m := 1, ms[0]\n\t_ = n\n\tm.Run()\n}\n\
         func g(ms []M) {\n\tm, n := ms[0], ms[1]\n\t_ = n\n\tm.Run()\n}\n",
    );
    all(&p, &[DECOY], &[("f", "m.Run()"), ("g", "m.Run()")]);
}

/// The older `m` has its own type, which the element is only assignable to.
#[test]
fn redeclared_in_same_scope() {
    let p = program(
        "type S interface{ Run() }\n\n\
         func f(byName map[string]M) {\n\tvar m S\n\tm, ok := byName[\"x\"]\n\t_ = ok\n\tm.Run()\n}\n\
         func g(m S, byName map[string]M) {\n\tm, ok := byName[\"x\"]\n\t_ = ok\n\tm.Run()\n}\n",
    );
    all(
        &p,
        &[T_RUN, "use.go:5 exact"],
        &[("f", "m.Run()"), ("g", "m.Run()")],
    );
}

#[test]
fn ordinary_assignment() {
    let p = program(
        "type S interface{ Run() }\n\nfunc first() S { return nil }\n\n\
         func f(ms []M) {\n\tv := first()\n\tv = ms[0]\n\tv.Run()\n}\n",
    );
    all(&p, &[T_RUN, "use.go:5 exact"], &[("f", "v.Run()")]);
}

#[test]
fn inner_shadow() {
    let p = program(
        "func f(ms []M) {\n\tfor _, m := range ms {\n\t\t{\n\t\t\tm := make(chan int)\n\t\t\t_ = m\n\t\t}\n\
         \t\t_ = m\n\t}\n}\n\
         type U struct{}\n\nfunc (U) Run() {}\n\n\
         func g(ms []M) {\n\tfor _, m := range ms {\n\t\t{\n\t\t\tm := U{}\n\t\t\tm.Run()\n\t\t}\n\t\t_ = m\n\t}\n}\n\
         func h(ms []M) {\n\tif len(ms) > 0 {\n\t\tms := []U{}\n\t\tms[0].Run()\n\t}\n}\n",
    );
    assert_eq!(p.ask("func g(", "m.Run()"), ["use.go:18 exact"]);
    assert_eq!(p.ask("func h(", "ms[0].Run()"), ["use.go:18 exact"]);
}

#[test]
fn type_parameter() {
    let p = program(
        "func f[E M](ms []E) { ms[0].Run() }\n\
         func g[M interface{ Run() }](ms []M) {\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func h[S ~[]M](ms S) { ms[0].Run() }\n\
         type Box[M interface{ Run() }] struct{}\n\n\
         func (Box[M]) i(ms []M) { ms[0].Run() }\n",
    );
    assert_eq!(p.ask("func f[", "ms[0].Run()"), [DECOY]);
    assert_eq!(p.ask("func g[", "m.Run()"), [DECOY]);
    assert_eq!(p.ask("func h[", "ms[0].Run()"), [DECOY]);
    assert_eq!(p.ask(") i(ms", "ms[0].Run()"), [DECOY]);
}

#[test]
fn generic_instantiation_is_no_index() {
    let p = program(
        "type G[E any] struct{}\n\nfunc (G[E]) Run() {}\nfunc f() { G[int].Run(G[int]{}) }\n",
    );
    let collision = ["drop MultiOwnerCollision"];
    assert_eq!(p.ask("func f(", "G[int].Run(G[int]{})"), collision);
}

#[test]
fn named_collection() {
    let p = program(
        "type Ms []M\ntype Alias = []M\ntype ByName map[string]M\n\n\
         func f(ms Ms) {\n\tms[0].Run()\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func g(ms Alias) { ms[0].Run() }\n\
         func h(byName ByName) {\n\tm, _ := byName[\"x\"]\n\tm.Run()\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("f", "ms[0].Run()"),
            ("f", "m.Run()"),
            ("g", "ms[0].Run()"),
            ("h", "m.Run()"),
        ],
    );
}

#[test]
fn pointer_to_array_and_slice_expression() {
    let p = program(
        "func f(ms *[2]M) {\n\tms[0].Run()\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func g(ms []M) {\n\trest := ms[1:]\n\trest[0].Run()\n}\n\
         func h(ms []M) {\n\tfor _, m := range ms[1:] {\n\t\tm.Run()\n\t}\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("f", "ms[0].Run()"),
            ("f", "m.Run()"),
            ("g", "rest[0].Run()"),
            ("h", "m.Run()"),
        ],
    );
}

#[test]
fn variadic() {
    let p = program(
        "func f(ms ...M) {\n\tms[0].Run()\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func g(n int, ms ...M) {\n\tm := ms[n]\n\tm.Run()\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[("f", "ms[0].Run()"), ("f", "m.Run()"), ("g", "m.Run()")],
    );
}

#[test]
fn collection_of_collections() {
    let p = program(
        "func f(ms [][]M) {\n\tms[0][0].Run()\n\tfor _, g := range ms {\n\t\tg[0].Run()\n\t}\n\
         \tfor _, g := range ms {\n\t\tfor _, m := range g {\n\t\t\tm.Run()\n\t\t}\n\t}\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("f", "ms[0][0].Run()"),
            ("f", "g[0].Run()"),
            ("f", "m.Run()"),
        ],
    );
}

#[test]
fn collection_from_a_call_or_an_initializer() {
    let p = program(
        "func all() []M { return nil }\n\n\
         func f() {\n\tms := all()\n\tms[0].Run()\n\tfor _, m := range all() {\n\t\tm.Run()\n\t}\n}\n\
         func g() {\n\tms := []M{T{}}\n\tms[0].Run()\n}\n\
         func h() {\n\tvar ms = []M{T{}}\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func i() {\n\tvar ms = all()\n\tm := ms[0]\n\tm.Run()\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("f", "ms[0].Run()"),
            ("f", "m.Run()"),
            ("g", "ms[0].Run()"),
            ("h", "m.Run()"),
            ("i", "m.Run()"),
        ],
    );
}

#[test]
fn named_results_and_package_variables() {
    let p = program(
        "var every []M\n\n\
         func f() (ms []M) {\n\tms = []M{T{}}\n\tms[0].Run()\n\treturn\n}\n\
         func g() {\n\th := func() (ms []M) {\n\t\tms[0].Run()\n\t\treturn\n\t}\n\th()\n}\n\
         func i() {\n\tevery[0].Run()\n\tfor _, m := range every {\n\t\tm.Run()\n\t}\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("f", "ms[0].Run()"),
            ("g", "ms[0].Run()"),
            ("i", "every[0].Run()"),
            ("i", "m.Run()"),
        ],
    );
}

#[test]
fn anonymous_and_concrete_elements() {
    let p = program(
        "type Num int\n\nfunc (Num) Mine() {}\n\n\
         func f(ms []interface{ Run() }) { ms[0].Run() }\n\
         func g(ms []*T) { ms[0].Run() }\n\
         func h(ms []T) {\n\tfor _, m := range ms {\n\t\tm.Run()\n\t}\n}\n\
         func i(ms map[string]Num) {\n\tm := ms[\"x\"]\n\tm.Mine()\n}\n\
         func j(ms []struct{ Decoy }) { ms[0].Run() }\n",
    );
    all(&p, &[DECOY], &[("f", "ms[0].Run()"), ("j", "ms[0].Run()")]);
    // A concrete element has its own reader (`element_receiver_test.rs`).
    all(&p, &[T_RUN], &[("g", "ms[0].Run()"), ("h", "m.Run()")]);
    assert_eq!(p.ask("func i(", "m.Mine()"), ["use.go:9 exact"]);
}

/// `R` names an interface from outside the repository, so what it asks for is unread.
#[test]
fn unproved_alias_element() {
    let p = program_of(
        "package p\n\nimport \"io\"\n\ntype R = io.Closer\n\ntype Decoy struct{}\n\n\
         func (Decoy) Close() error { return nil }\n\n\
         func f(rs []R) { rs[0].Close() }\n"
            .to_string(),
        &[],
    );
    assert_eq!(p.ask("func f(", "rs[0].Close()"), ["use.go:9 nameonly"]);
}

/// Without a certain implementer the call keeps its answer: `W` embeds an interface that is
/// not read, and no type of the repository implements `Z`.
#[test]
fn interface_without_a_certain_implementer() {
    let p = program_of(
        "package p\n\nimport \"io\"\n\ntype Decoy struct{}\n\nfunc (Decoy) Run() {}\n\n\
         type W interface {\n\tio.Closer\n\tRun()\n}\ntype Z interface {\n\tRun()\n\tMissing()\n}\n\n\
         func f(ws []W) { ws[0].Run() }\n\
         func g(zs []Z) {\n\tfor _, z := range zs {\n\t\tz.Run()\n\t}\n}\n"
            .to_string(),
        &[],
    );
    assert_eq!(p.ask("func f(", "ws[0].Run()"), ["use.go:7 nameonly"]);
    assert_eq!(p.ask("func g(", "z.Run()"), ["use.go:7 nameonly"]);
}

#[test]
fn further_field_or_call_after_the_element() {
    let p = program(
        "type Box struct{ m M }\ntype Getter interface{ Get() M }\n\n\
         func f(bs []Box) { bs[0].m.Run() }\n\
         func g(gs []Getter) { gs[0].Get().Run() }\n\
         func h(bs []Box) {\n\tfor _, b := range bs {\n\t\tb.m.Run()\n\t}\n}\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("f", "bs[0].m.Run()"),
            ("g", "gs[0].Get().Run()"),
            ("h", "b.m.Run()"),
        ],
    );
}

/// A part of the element's package is not read: another file may declare `M` again.
#[test]
fn partly_read_package() {
    let source = format!(
        "{HEAD}func f(ms []M) {{ ms[0].Run() }}\n\
         func g(ms []M) {{\n\tfor _, m := range ms {{\n\t\tm.Run()\n\t}}\n}}\n"
    );
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    for (path, content) in [
        ("types.go", TYPES),
        ("use.go", source.as_str()),
        ("z.go", "package p\n\nfunc unused() {}\n"),
    ] {
        std::fs::write(root.path().join(path), content).unwrap();
    }
    let repo = prism::repo_loader::load_repo(root.path()).unwrap();
    let mut files = repo.files.clone();
    files.remove("z.go").expect("loaded sibling");
    let graph = CallGraph::build_with_scope_graph_inputs(&files, repo.scope_graph_inputs.as_ref());
    let p = Program { source, graph };
    all(&p, &[DECOY], &[("f", "ms[0].Run()"), ("g", "m.Run()")]);
}

#[test]
fn var_local_switched_off() {
    let source = format!(
        "{HEAD}func f() {{\n\tvar ms []M\n\tms[0].Run()\n\tfor _, m := range ms {{\n\t\tm.Run()\n\t}}\n}}\n"
    );
    let files: BTreeMap<_, _> = [("types.go", TYPES), ("use.go", source.as_str())]
        .into_iter()
        .map(|(path, content)| {
            let parsed =
                prism::ast::ParsedFile::parse(path, content, prism::languages::Language::Go);
            (path.to_string(), parsed.unwrap())
        })
        .collect();
    let off = ReceiverRecoveryConfig {
        var_local: false,
        ..Default::default()
    };
    let graph = CallGraph::build_with_receiver_config(&files, &off);
    let p = Program { source, graph };
    all(&p, &[DECOY], &[("f", "ms[0].Run()"), ("f", "m.Run()")]);
}

// Collections in fields: red on the base of the slice.

/// `S` has a slice and a map of `M`; `Outer` holds one by value and one by pointer.
const STRUCTS: &str = "type S struct {\n\tms     []M\n\tbyName map[string]M\n}\ntype Outer struct {\n\tin S\n\tp  *S\n}\n\n";

#[test]
fn receiver_field_and_two_fields() {
    let p = program(&format!(
        "{STRUCTS}{}",
        "func (s *S) a() { s.ms[0].Run() }\n\
         func (s S) b() {\n\tfor _, m := range s.ms {\n\t\tm.Run()\n\t}\n}\n\
         func (s *S) c() {\n\tfunc() {\n\t\ts.ms[0].Run()\n\t}()\n}\n\
         func d(s *S) {\n\tm := s.byName[\"x\"]\n\tm.Run()\n}\n\
         func e() {\n\tvar s S\n\tif m, ok := s.byName[\"x\"]; ok {\n\t\tm.Run()\n\t}\n}\n\
         func (o *Outer) f() { o.in.ms[0].Run() }\n\
         func g(o *Outer) {\n\tfor _, m := range o.p.ms {\n\t\tm.Run()\n\t}\n}\n\
         func h() {\n\tvar o Outer\n\tm := o.in.ms[0]\n\tm.Run()\n}\n"
    ));
    for (marker, call) in [
        (") a(", "s.ms[0].Run()"),
        (") b(", "m.Run()"),
        (") c(", "s.ms[0].Run()"),
        ("func d(", "m.Run()"),
        ("func e(", "m.Run()"),
        (") f(", "o.in.ms[0].Run()"),
        ("func g(", "m.Run()"),
        ("func h(", "m.Run()"),
    ] {
        assert_eq!(p.ask(marker, call), [T_RUN], "{call} after {marker}");
    }
}

/// The struct is declared in a file where `api` is one package, the call is in a file where it
/// is another one.
#[test]
fn field_element_is_read_where_the_struct_is_declared() {
    let p = program_of(
        "package p\n\nimport \"example/other/api\"\n\ntype Decoy struct{}\n\nfunc (Decoy) Run() {}\n\n\
         var _ api.M\n\n\
         func f(s S) { s.ms[0].Run() }\n\
         func g(s S) {\n\tfor _, m := range s.ms {\n\t\tm.Run()\n\t}\n}\n"
            .to_string(),
        &[
            (
                "s.go",
                "package p\n\nimport \"example/api\"\n\ntype S struct{ ms []api.M }\n",
            ),
            (
                "api/api.go",
                "package api\n\ntype M interface{ Run(); Mine() }\n",
            ),
            (
                "other/api/api.go",
                "package api\n\ntype M interface{ Run(); Other() }\ntype U struct{}\n\n\
                 func (U) Run()   {}\nfunc (U) Other() {}\n",
            ),
        ],
    );
    all(&p, &[T_RUN], &[("f", "s.ms[0].Run()"), ("g", "m.Run()")]);
}

#[test]
fn field_of_a_struct_of_another_package() {
    let p = program_of(
        "package p\n\nimport \"example/store\"\n\ntype Decoy struct{}\n\nfunc (Decoy) Run() {}\n\n\
         func f(s *store.S) { s.Ms[0].Run() }\n"
            .to_string(),
        &[(
            "store/store.go",
            "package store\n\ntype M interface{ Run(); Stored() }\ntype U struct{}\n\n\
             func (U) Run()    {}\nfunc (U) Stored() {}\n\ntype S struct{ Ms []M }\n",
        )],
    );
    assert_eq!(
        p.ask("func f(", "s.Ms[0].Run()"),
        ["store/store.go:6 exact"]
    );
}

// Collections in fields: the same before and after.

#[test]
fn promoted_field_and_three_fields() {
    let p = program(
        "type Inner struct{ ms []M }\ntype S struct{ Inner }\n\
         type A struct{ b B }\ntype B struct{ c Inner }\n\n\
         func f(s S) { s.ms[0].Run() }\n\
         func g(a A) { a.b.c.ms[0].Run() }\n",
    );
    all(
        &p,
        &[DECOY],
        &[("f", "s.ms[0].Run()"), ("g", "a.b.c.ms[0].Run()")],
    );
}

/// The `M` of the generic struct is its type parameter, not the interface `M`.
#[test]
fn generic_owner_of_a_field() {
    let p = program(
        "type G[M interface{ Run() }] struct{ ms []M }\ntype H struct{ g G[Decoy] }\n\
         type I = G[Decoy]\n\n\
         func (x *G[M]) a() { x.ms[0].Run() }\n\
         func b(x G[Decoy]) { x.ms[0].Run() }\n\
         func c(h H) { h.g.ms[0].Run() }\n\
         func d(x I) { x.ms[0].Run() }\n\
         func e() {\n\tvar x G[Decoy]\n\tfor _, m := range x.ms {\n\t\tm.Run()\n\t}\n}\n\
         func f(h H) {\n\tm := h.g.ms[0]\n\tm.Run()\n}\n",
    );
    for (marker, call) in [
        (") a(", "x.ms[0].Run()"),
        ("func b(", "x.ms[0].Run()"),
        ("func c(", "h.g.ms[0].Run()"),
        ("func d(", "x.ms[0].Run()"),
        ("func e(", "m.Run()"),
        ("func f(", "m.Run()"),
    ] {
        assert_eq!(p.ask(marker, call), [DECOY], "{call} after {marker}");
    }
}

#[test]
fn field_of_a_base_without_a_written_type() {
    let p = program(
        "type S struct{ ms []M }\n\nvar global S\n\nfunc build() S { return S{} }\n\n\
         func a() {\n\ts := &S{}\n\ts.ms[0].Run()\n}\n\
         func b() {\n\tvar s = S{}\n\ts.ms[0].Run()\n}\n\
         func c() {\n\ts := build()\n\ts.ms[0].Run()\n}\n\
         func d() { global.ms[0].Run() }\n\
         func e() (s S) {\n\ts.ms[0].Run()\n\treturn\n}\n",
    );
    let calls = ["a", "b", "c"].map(|f| (f, "s.ms[0].Run()"));
    all(&p, &[DECOY], &calls);
    all(
        &p,
        &[DECOY],
        &[("d", "global.ms[0].Run()"), ("e", "s.ms[0].Run()")],
    );
}

#[test]
fn field_with_another_written_type() {
    let p = program(
        "type Ms []M\ntype S struct {\n\tnamed Ms\n\tarr   *[2]M\n\tdeep  [][]M\n\tcs    []T\n\tps    []*T\n}\n\n\
         func a(s S) { s.named[0].Run() }\n\
         func b(s S) { s.arr[0].Run() }\n\
         func c(s S) { s.deep[0][0].Run() }\n\
         func d(s S) { s.cs[0].Run() }\n\
         func e(s S) { s.ps[0].Run() }\n",
    );
    all(
        &p,
        &[DECOY],
        &[
            ("a", "s.named[0].Run()"),
            ("b", "s.arr[0].Run()"),
            ("c", "s.deep[0][0].Run()"),
        ],
    );
    // A concrete element has its own reader (`element_receiver_test.rs`).
    all(
        &p,
        &[T_RUN],
        &[("d", "s.cs[0].Run()"), ("e", "s.ps[0].Run()")],
    );
}

/// A struct or an element interface that has another declaration for another build, or that
/// the caller's builds do not all see.
#[test]
fn field_declared_per_build() {
    let linux = |body: &str| format!("//go:build linux\n\npackage p\n\n{body}\n");
    let windows = |body: &str| format!("//go:build windows\n\npackage p\n\n{body}\n");
    let (s_linux, s_windows) = (
        linux("type Twice struct{ ms []M }"),
        windows("type Twice struct{ ms []T }"),
    );
    let (n_linux, n_windows) = (
        linux("type N interface{ Run(); Mine() }"),
        windows("type N interface{ Run() }"),
    );
    let once = linux("type Once struct{ ms []M }");
    let p = program_of(
        format!(
            "{HEAD}type S struct{{ ns []N }}\n\n\
             func a(s Twice) {{ s.ms[0].Run() }}\n\
             func b(s S) {{ s.ns[0].Run() }}\n\
             func c(s Once) {{ s.ms[0].Run() }}\n\
             func d(ns []N) {{ ns[0].Run() }}\n"
        ),
        &[
            ("s_linux.go", &s_linux),
            ("s_windows.go", &s_windows),
            ("n_linux.go", &n_linux),
            ("n_windows.go", &n_windows),
            ("once.go", &once),
        ],
    );
    all(
        &p,
        &[DECOY],
        &[
            ("a", "s.ms[0].Run()"),
            ("b", "s.ns[0].Run()"),
            ("c", "s.ms[0].Run()"),
            ("d", "ns[0].Run()"),
        ],
    );
}

/// A struct declared inside the function takes the name of the package struct: its field is
/// not the package struct's field.
#[test]
fn local_struct_hides_the_package_struct() {
    let p = program(
        "type N interface{ Run(); Other() }\ntype U struct{}\n\nfunc (U) Run()   {}\nfunc (U) Other() {}\n\n\
         type S struct{ ms []N }\n\n\
         func a() {\n\ttype S struct{ ms []M }\n\tvar s S\n\ts.ms[0].Run()\n}\n\
         func b() {\n\ttype S struct{ ms []M }\n\tfunc(s S) {\n\t\tfor _, m := range s.ms {\n\t\t\tm.Run()\n\t\t}\n\t}(S{})\n}\n",
    );
    let found = p.ask("func a(", "s.ms[0].Run()");
    assert!(
        !found.iter().any(|target| target.ends_with("exact")),
        "{found:?}"
    );
    let found = p.ask("func b(", "m.Run()");
    assert!(
        !found.iter().any(|target| target.ends_with("exact")),
        "{found:?}"
    );
}
