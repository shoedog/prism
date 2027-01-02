//! `nav callers` of a method that is handed on: `use(c.serve)`, `T{Run: h.inner.serve}`,
//! `(*T).serve`. The type of the receiver decides, as for the call `c.serve()` in its place.

use super::call_answers::{program, vetted, LINUX, OTHER};
use super::registration_test::{rows, session};
use prism::navigation::queries;

/// `Other` has methods of the same names, so a name alone decides nothing.
const LIB: &str = "package p\n\nimport \"example/q\"\n\ntype F func()\n\n\
    type Conn struct {\n\tBase\n\tinner  *Inner\n\tlist   []*Conn\n\ttable  map[string]Conn\n\tremote q.Svc\n\
    \thandler F\n\tface   Server\n\tnext   *Conn\n}\n\n\
    func (c *Conn) serve() {}\n\nfunc (c Conn) value() {}\n\nfunc (c *Conn) self() *Conn { return c }\n\n\
    type Inner struct{}\n\nfunc (*Inner) deep() {}\n\ntype Base struct{}\n\nfunc (Base) based() {}\n\n\
    type Other struct{}\n\nfunc (*Other) serve() {}\n\nfunc (*Other) value() {}\n\nfunc (*Other) deep() {}\n\n\
    func (*Other) based() {}\n\nfunc (*Other) Far() {}\n\nfunc (*Other) handler() {}\n\n\
    type Server interface{ answer() }\n\ntype A struct{}\n\nfunc (A) answer() {}\n\n\
    type B struct{}\n\nfunc (*B) answer() {}\n\n\
    type C struct {\n\tRun F\n\tAny any\n}\n\n\
    func newConn() *Conn { return nil }\n\nfunc newOther() *Other { return nil }\n\n\
    var global *Conn\n\nvar config C\n\nfunc handler() {}\n\nfunc use(...any) {}\n";
/// `q.Go` is the function, although a method has the name too.
const Q: &str = "package q\n\ntype Svc struct{}\n\nfunc (Svc) Far() {}\n\nvar Def *Svc\n\n\
    var Hook func()\n\nfunc Go() {}\n\nfunc (Svc) Go() {}\n";

/// The rows of the methods of `lib.go` and `q.go` that `source` hands on, in the form
/// `Conn.serve: f field Run`.
fn said(source: &str) -> Vec<String> {
    let import = if source.contains("q.") {
        "import \"example/q\"\n\n"
    } else {
        ""
    };
    let text = format!("package p\n\n{import}{source}");
    let p = vetted(&[("lib.go", LIB), ("q/q.go", Q), ("use.go", &text)], &[""]);
    described(&p.graph, source)
}

fn described(graph: &prism::call_graph::CallGraph, source: &str) -> Vec<String> {
    let mut rows: Vec<_> = graph
        .go_registrations
        .iter()
        .map(|row| {
            assert_eq!(row.field_key, None, "{source}");
            let owner = graph.method_owners.get(&row.target);
            let owner = owner.map(|owner| format!("{owner}.")).unwrap_or_default();
            let field = row.field.as_ref().map(|field| format!(" field {field}"));
            let field = field.unwrap_or_default();
            format!("{owner}{}: {}{field}", row.target.name, row.enclosing.name)
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn the_receiver_decides_the_method() {
    for (value, want) in [
        ("c.serve", "Conn.serve"),
        ("(c.serve)", "Conn.serve"),
        ("(c).serve", "Conn.serve"),
        ("(*c).serve", "Conn.serve"),
        ("(&v).serve", "Conn.serve"),
        ("v.serve", "Conn.serve"),
        ("v.value", "Conn.value"),
        ("c.next.serve", "Conn.serve"),
        ("c.next.next.serve", "Conn.serve"),
        ("c.inner.deep", "Inner.deep"),
        ("c.remote.Far", "Svc.Far"),
        ("c.based", "Base.based"),
        ("c.Base.based", "Base.based"),
        ("c.next.based", "Base.based"),
        ("c.list[0].serve", "Conn.serve"),
        ("c.table[\"a\"].value", "Conn.value"),
        ("c.self().serve", "Conn.serve"),
        ("global.serve", "Conn.serve"),
        ("(&Conn{}).serve", "Conn.serve"),
        ("(*Conn).serve", "Conn.serve"),
        ("(*Conn).value", "Conn.value"),
        ("Conn.value", "Conn.value"),
        ("q.Svc.Far", "Svc.Far"),
        ("(*q.Svc).Far", "Svc.Far"),
        ("Conn.based", "Base.based"),
        ("Conn{}.value", "Conn.value"),
        ("(&q.Svc{}).Far", "Svc.Far"),
        ("Conn(v).value", "Conn.value"),
        ("(*Conn)(nil).serve", "Conn.serve"),
        ("q.Svc(q.Svc{}).Far", "Svc.Far"),
    ] {
        let source = format!("func f(c *Conn, v Conn) {{ use({value}) }}\n");
        assert_eq!(said(&source), [format!("{want}: f")], "{source}");
    }
}

/// The places: an argument, a literal, a whole value, an assignment, `return`, a local.
#[test]
fn every_place_that_hands_a_value_on() {
    for (body, field) in [
        ("use(1, c.serve)", ""),
        ("go use(c.serve)", ""),
        ("use(F(c.serve))", ""),
        ("_ = C{Run: c.serve}", " field Run"),
        ("_ = []*C{{Run: c.serve}}", " field Run"),
        ("_ = C{c.serve, nil}", ""),
        ("_ = []F{c.serve}", ""),
        ("_ = map[string]F{\"a\": c.serve}", ""),
        ("var x C; x.Run = c.serve", " field Run"),
        ("var x C; x.Run, x.Any = c.serve, 1", " field Run"),
        ("var x []C; x[0].Run = c.serve", " field Run"),
        ("c.next.handler = c.serve", " field handler"),
        ("q.Hook = c.serve", ""),
        ("hook = c.serve", ""),
        ("table[\"a\"] = c.serve", ""),
        ("g := c.serve; g()", ""),
        ("var g F = c.serve; g()", ""),
        ("g, n := c.serve, 1; use(n); g()", ""),
        ("use(func() F { return c.serve }())", ""),
        ("defer func() { use(c.serve) }()", ""),
    ] {
        let source =
            format!("var hook F\n\nvar table map[string]F\n\nfunc f(c *Conn) {{ {body} }}\n");
        assert_eq!(said(&source), [format!("Conn.serve: f{field}")], "{source}");
    }
    let source = "func f(c *Conn) (F, error) { return c.serve, nil }\n";
    assert_eq!(said(source), ["Conn.serve: f"]);
    let source = "func (c *Conn) f() F { return /* why */ c.serve }\n";
    assert_eq!(said(source), ["Conn.serve: f"]);
}

/// A package-level value has no function around it.
#[test]
fn a_package_value_hands_a_method_on() {
    for (value, field) in [
        ("C{Run: global.serve}", " field Run"),
        ("[]F{global.serve}", ""),
        ("global.serve", ""),
        ("(*Conn).serve", ""),
    ] {
        let source = format!("var x = {value}\n");
        assert_eq!(
            said(&source),
            [format!("Conn.serve: var x{field}")],
            "{source}"
        );
    }
    let source = "var x = func(c *Conn) { use(c.serve) }\n";
    assert_eq!(said(source), ["Conn.serve: <anon@3:9>"]);
}

/// The functions in the places that only this step reads.
#[test]
fn a_function_in_the_new_places() {
    let lib = "func run() {}\n\nvar hook F\n\nvar table map[string]F\n\n";
    for (body, field) in [
        ("return run", ""),
        ("return (run)", ""),
        ("hook = run; return nil", ""),
        ("table[\"a\"] = run; return nil", ""),
        ("q.Hook = run; return nil", ""),
        ("g := run; return g", ""),
        ("var g F = run; return g", ""),
        ("c.next.handler = run; return nil", " field handler"),
        ("c.next.handler = (run); return nil", " field handler"),
        ("c.handler, hook = run, nil; return nil", " field handler"),
        (
            "hook, /* then */ c.handler = nil, run; return nil",
            " field handler",
        ),
        (
            "for _, c := range c.list { c.handler = run }; return nil",
            " field handler",
        ),
    ] {
        let source = format!("{lib}func f(c *Conn) F {{ {body} }}\n");
        assert_eq!(said(&source), [format!("run: f{field}")], "{source}");
    }
}

/// `x.F = run` where the older search for the type of `x` has no answer. The selector of no package
/// is a field, so the row can name it; without a field key it changes no call.
#[test]
fn an_assignment_to_a_field_of_an_unread_type() {
    for (function, value) in [
        ("func (c *C) f() { c.Run = VALUE }", "run"),
        ("func f() { c := &C{}; c.Run = VALUE; use(c) }", "run"),
        ("func f() { c := newC(); c.Run = VALUE }", "run"),
        ("func f(c *struct{ C }) { c.Run = VALUE }", "run"),
        ("func (c *C) f() { c.Run = VALUE }", "q.Go"),
        ("func f(c *C) { c.Run = VALUE }", "q.Go"),
        ("func f() { c := newC(); c.Run = VALUE }", "q.Go"),
    ] {
        let function = function.replace("VALUE", value);
        let source = format!("func run() {{}}\n\nfunc newC() *C {{ return nil }}\n\n{function}\n");
        let name = value.trim_start_matches("q.");
        assert_eq!(said(&source), [format!("{name}: f field Run")], "{source}");
    }
}

#[test]
fn control_no_row_for_what_is_no_method_value() {
    for body in [
        // Fields and locals that hold a function, or anything else.
        "use(c.handler)",
        "use(c.next.handler)",
        "use(c.list)",
        "g := c.handler; use(g)",
        // Calls.
        "c.serve()",
        "use(c.self())",
        "x := newConn(); x.serve()",
        // For nobody.
        "_ = c.serve",
        "_, g := c.serve, 1; use(g)",
        // A package.
        "use(q.Hook)",
        "use(q.Def)",
    ] {
        let source = format!("func f(c *Conn) {{ {body} }}\n");
        assert_eq!(said(&source), [""; 0], "{source}");
    }
}

/// The name of the receiver is read by scope: each `c` is the `*Other` that is nearer.
#[test]
fn the_nearest_declaration_is_the_receiver() {
    for (what, source) in [
        ("receiver", "func (c *Other) f() { use(c.serve) }"),
        ("parameter", "func f(c *Other) { use(c.serve) }"),
        (
            "named result",
            "func f() (c *Other) { use(c.serve); return }",
        ),
        (
            "literal parameter",
            "func f(c *Conn) { use(func(c *Other) { use(c.serve) }) }",
        ),
        (
            "literal result",
            "func f(c *Conn) { use(func() (c *Other) { use(c.serve); return }) }",
        ),
        (
            "local",
            "func f(c *Conn) { c.self(); { c := &Other{}; use(c.serve) } }",
        ),
        (
            "var",
            "func f(c *Conn) { c.self(); { var c *Other; use(c.serve) } }",
        ),
        (
            "init statement",
            "func f(c *Conn) { if c := newOther(); c != nil { use(c.serve) } }",
        ),
        (
            "range",
            "func f(c []*Other) { for _, c := range c { use(c.serve) } }",
        ),
        (
            "select",
            "func f(c *Conn, ch chan *Other) { select { case c := <-ch: use(c.serve) } }",
        ),
        (
            "type switch",
            "func f(c any) { switch c := c.(type) { case *Other: use(c.serve) } }",
        ),
        (
            "package variable",
            "var c *Other\n\nfunc f() { use(c.serve) }",
        ),
        (
            "after a scope",
            "func f(c *Other) { { c := newConn(); c.self() }; use(c.serve) }",
        ),
    ] {
        let got = said(&format!("{source}\n"));
        let right = ["Other.serve: f"];
        assert!(got == right || got.is_empty(), "{what}: {got:?}");
        // Known limit: the receiver of a call `c.serve()` is not read there either.
        assert_eq!(got.is_empty(), what == "select", "{what}: {got:?}");
    }
    // The initializer of a local belongs to the scope before it.
    let source = "func f(c *Conn) { { c := C{Run: c.serve}; use(c) } }\n";
    assert_eq!(said(source), ["Conn.serve: f field Run"]);
    let source = "func f(c *Conn) { { c := c.serve; c() } }\n";
    assert_eq!(said(source), ["Conn.serve: f"]);
}

/// A name that is no type here, although a type of the package has it.
#[test]
fn a_method_expression_names_a_type() {
    for (source, want) in [
        (
            "func f(Conn *Other) { use(Conn.serve) }",
            vec!["Other.serve: f"],
        ),
        (
            "func f(q *Conn) { r := q; use(r.serve) }",
            vec!["Conn.serve: f"],
        ),
        (
            "func f() { type Conn struct{ *Other }; use(Conn.serve) }",
            vec![],
        ),
        (
            "func f(Conn func(int) *Other) { use(Conn(1).value) }",
            vec!["Other.value: f"],
        ),
        (
            "func f() { use(Server.answer) }",
            vec!["A.answer: f", "B.answer: f"],
        ),
    ] {
        assert_eq!(said(&format!("{source}\n")), want, "{source}");
    }
}

/// An interface hands on the method of each type that implements it, as its call reaches them.
#[test]
fn an_interface_has_a_row_for_each_implementer() {
    for body in ["use(c.face.answer)", "s := c.face; use(s.answer)"] {
        let source = format!("func f(c *Conn) {{ {body} }}\n");
        assert_eq!(said(&source), ["A.answer: f", "B.answer: f"], "{source}");
    }
    // The parameter of a type without an implementer in the repository.
    let source = "type Far interface{ serve(int) }\n\nfunc f(c Far) { use(c.serve) }\n";
    assert_eq!(said(source), [""; 0]);
}

/// Known limits: a type parameter, a generic type, a type of an unread package.
#[test]
fn known_limit_receivers_without_a_type() {
    for source in [
        "func f[T Server](c T) { use(c.answer) }",
        "type G[T any] struct{}\n\nfunc (G[T]) serve() {}\n\nfunc f() { use(G[int].serve) }",
    ] {
        assert_eq!(said(&format!("{source}\n")), [""; 0], "{source}");
    }
}

/// The methods of a build and of a test.
#[test]
fn a_build_has_its_own_method() {
    let own = |tag: &str| {
        format!(
            "{tag}package p\n\nfunc (*T) serve() {{}}\n\nfunc f(t *T) any {{ return t.serve }}\n"
        )
    };
    let s = session(&[
        ("lib.go", "package p\n\ntype T struct{}\n\nfunc each(t *T) any { return t.serve }\n"),
        ("a.go", &own(LINUX)),
        ("b.go", &own(OTHER)),
        (
            "x_test.go",
            "package p\n\ntype H struct{}\n\nfunc (*H) help() {}\n\nfunc g(h *H) any { return h.help }\n",
        ),
    ]);
    // Known limit: `each` is compiled with either and gives no row, nor a target of the call.
    assert_eq!(rows(&s, "serve", "a.go"), ["f @ line 7"]);
    assert_eq!(rows(&s, "serve", "b.go"), ["f @ line 7"]);
    assert_eq!(rows(&s, "help", "x_test.go"), ["g @ line 7"]);
}

/// The records of the calls are the same with and without the values, and no call through a
/// field reaches a method that is only handed on.
#[test]
fn a_method_value_feeds_no_call() {
    let dump = |value: &str| {
        // The places of the calls stay where they are.
        let source = format!(
            "package p\n\nfunc f(c *Conn, x *C) {{ x.Run = {value:8}; use(nil); c.serve(); x.Run() }}\n"
        );
        let p = vetted(
            &[("lib.go", LIB), ("q/q.go", Q), ("use.go", &source)],
            &[""],
        );
        (
            p.graph.go_registrations.len(),
            queries::call_site_dump(&p.graph),
        )
    };
    let (none, before) = dump("nil");
    let (one, after) = dump("c.serve");
    assert_eq!((none, one), (0, 1));
    assert_eq!(before, after);
}

/// A value names the methods that its call in the same place has, if a type says so there.
#[test]
fn a_value_and_its_call_agree() {
    let typed = |value: &str| {
        let source = format!(
            "package p\n\nimport \"example/q\"\n\nvar free = &Conn{{}}\n\nvar _ q.Svc\n\n\
             func f(c *Conn, v Conn, a any, ch chan *Conn) {{\n\tuse({value})\n\t{value}()\n}}\n"
        );
        let p = vetted(
            &[("lib.go", LIB), ("q/q.go", Q), ("use.go", &source)],
            &[""],
        );
        let site = p.graph.calls.values().flatten().find(|site| {
            source.get(site.start_byte..site.end_byte) == Some(format!("{value}()").as_str())
        });
        let called = p.graph.resolve_call_site_full(site.unwrap()).resolved;
        let called: Vec<_> = called
            .iter()
            .filter(|callee| !callee.kind.as_str().starts_with("r6_"))
            .map(|callee| callee.target.clone())
            .collect();
        let rows = p.graph.go_registrations.iter();
        let mut handed: Vec<_> = rows.map(|row| row.target.clone()).collect();
        handed.sort();
        (handed, called)
    };
    for (value, targets) in [
        ("c.serve", 1),
        ("c.next.next.serve", 1),
        ("c.inner.deep", 1),
        ("c.based", 1),
        ("c.face.answer", 2),
        ("c.list[0].serve", 1),
        ("c.table[\"a\"].value", 1),
        ("newConn().self().serve", 1),
        ("global.next.serve", 1),
        ("a.(Server).answer", 2),
        ("a.(*Conn).serve", 1),
        ("free.serve", 1),
        ("q.Def.Far", 1),
        ("new(Conn).serve", 1),
        // Known limit of the call.
        ("(<-ch).serve", 0),
    ] {
        let (handed, called) = typed(value);
        assert_eq!(handed, called, "{value}");
        assert_eq!(handed.len(), targets, "{value}");
    }
}

#[test]
fn review_value_and_call_targets_agree() {
    let files = [
        (
            "lib.go",
            "package p; type T struct{}; func (T) Run() {}; var srv T;
             type U struct{}; func (U) Run() {}; func (U) Side() {};
             type I interface { Run() }; type J interface { Side() };
             func use(...any) {}",
        ),
        ("q/q.go", Q_REVIEW),
    ];
    let readable = "package p
import \"fmt\"
import \"example/q\"
func control(x q.Svc) { use(x.Run); x.Run() }
func sibling() { fmt.Println(1); use(srv.Run); srv.Run() }
func direct(j J) { use(j.(I).Run); j.(I).Run() }
func empty(j any) { use(j.(I).Run); j.(I).Run() }
func local(j J) { x := j.(I); use(x.Run); x.Run() }
func checked(j J) { x, ok := j.(I); if ok { use(x.Run); x.Run() } }
func changed(j J) { x := j.(I); x = T{}; use(x.Run); x.Run() }
func addressed(j J) { x := j.(I); use(&x); use(x.Run); x.Run() }
";
    let shadowed = "package p
import \"example/q\"
var _ q.T
func control() { use(U{}.Run); U{}.Run() }
func literal() { type T struct{ U }; use(T{}.Run); T{}.Run() }
func conversion(x struct{ U }) { type T struct{ U }; use(T(x).Run); T(x).Run() }
";
    let broken = format!(
        "{shadowed}
func qualified() {{
    type q struct{{ T U }}
    use(q.T{{}}.Run); q.T{{}}.Run()
}}
func broken() {{ x := }}
"
    );
    let boundary = format!("{shadowed}\nvar (\n    x func() /*\n    */ y = 1\n)\n");
    let mut observed = Vec::new();
    let mut expected = Vec::new();
    for (source, cases) in [
        (
            readable,
            &[
                ("control", &["q/q.go:Svc"][..]),
                ("sibling", &["lib.go:T"]),
                ("direct", &["lib.go:U"]),
                ("empty", &["lib.go:T", "lib.go:U", "q/q.go:Svc", "q/q.go:T"]),
                ("local", &["lib.go:U"]),
                ("checked", &["lib.go:U"]),
                (
                    "changed",
                    &["lib.go:T", "lib.go:U", "q/q.go:Svc", "q/q.go:T"],
                ),
                (
                    "addressed",
                    &["lib.go:T", "lib.go:U", "q/q.go:Svc", "q/q.go:T"],
                ),
            ][..],
        ),
        (
            &broken,
            &[
                ("control", &[][..]),
                ("literal", &[]),
                ("conversion", &[]),
                ("qualified", &[]),
            ],
        ),
        (
            &boundary,
            &[("control", &[][..]), ("literal", &[]), ("conversion", &[])],
        ),
    ] {
        let p = program(&[files[0], files[1], ("use.go", source)]);
        let graph = &p.graph;
        let describe =
            |id: &prism::call_graph::FunctionId| format!("{}:{}", id.file, graph.method_owners[id]);
        for (caller, want) in cases {
            let site = graph
                .calls
                .values()
                .flatten()
                .find(|site| site.caller.name == *caller && site.callee_name == "Run")
                .expect(caller);
            let mut called: Vec<_> = graph
                .resolve_call_site_full(site)
                .resolved
                .iter()
                .filter(|hit| !hit.kind.as_str().starts_with("r6_"))
                .filter(|hit| graph.method_owners.contains_key(hit.target))
                .map(|hit| describe(hit.target))
                .collect();
            let mut handed: Vec<_> = graph
                .go_registrations
                .iter()
                .filter(|row| row.enclosing.name == *caller)
                .map(|row| describe(&row.target))
                .collect();
            called.sort_unstable();
            handed.sort_unstable();
            observed.push(format!("{caller}: value={handed:?} call={called:?}"));
            expected.push(format!("{caller}: value={want:?} call={want:?}"));
        }
    }
    assert_eq!(observed.join("\n"), expected.join("\n"));
}

const Q_REVIEW: &str = "package q; type T struct{}; func (T) Run() {};
    type Svc struct{}; func (Svc) Run() {}";

#[test]
fn review_default_import_and_sibling_declarations() {
    let source = "import \"fmt\"
func f() {
    use((&Conn{}).serve)
    use((*Conn).serve)
    use(Conn.value)
    config.Run = handler
    config.Run, config.Any = handler, 1
    fmt.Println(config)
}
";
    assert_eq!(
        said(source),
        [
            "Conn.serve: f",
            "Conn.serve: f",
            "Conn.value: f",
            "handler: f field Run",
            "handler: f field Run"
        ]
    );
}

#[test]
fn review_fold_receiver_binding() {
    let source = "var instance = &Other{}
var self, this, cls = &Other{}, &Other{}, &Other{}

func (c *Conn) direct() {
    use(c.serve)
    if c := instance; c != nil { use(c.serve) }
    use(self.serve, this.serve, cls.serve)
    if c := &Other{}; c != nil { use(c.serve) }
}

func (c *Conn) promoted() {
    use(c.based)
    if c := instance; c != nil { use(c.based) }
}
";
    assert_eq!(
        said(source),
        [
            "Base.based: promoted",
            "Conn.serve: direct",
            "Other.based: promoted",
            "Other.serve: direct",
            "Other.serve: direct"
        ]
    );
}

#[test]
fn review_fold_unread_default_import() {
    let source = "import \"example.net/lib/v2\"
func imported() { svc.Hook = handler }
func control(c C) { c.Any, c.Run = handler, nil }
";
    assert_eq!(
        said(source),
        ["handler: control field Any", "handler: imported"]
    );
}

#[test]
fn review_fold_versioned_import_basename() {
    let source = "package p

import \"math/rand/v2\"

var _ = rand.Int
func handoff() { use(v2.serve, global.serve) }
";
    let lib = format!("{LIB}\nvar v2 *Conn\n");
    let p = vetted(
        &[("lib.go", &lib), ("q/q.go", Q), ("use.go", source)],
        &[""],
    );
    assert_eq!(described(&p.graph, source), ["Conn.serve: handoff"; 2]);
}

#[test]
fn review_fold_replaced_import() {
    use super::test_support::build_go_with_module;

    let source = "package p

import (
    \"fmt\"
    \"example.net/replaced\"
)

var _ = replaced.X
func sibling() {
    use(global.serve, Conn.value, Conn{}.value)
    config.Run = handler
    fmt.Println(config)
}
func control(c *Other) { use(c.serve) }
";
    let graph = build_go_with_module(
        &[
            ("go.mod", "module example\n\ngo 1.22\n\nrequire example.net/replaced v0.0.0\nreplace example.net/replaced => ./dep\n"),
            ("dep/go.mod", "module example.net/fork\n\ngo 1.22\n"),
            ("dep/dep.go", "package replaced\n\nconst X = 1\n"),
            ("lib.go", LIB),
            ("q/q.go", Q),
            ("use.go", source),
        ],
        "example",
    );
    assert_eq!(
        described(&graph, source),
        [
            "Conn.serve: sibling",
            "Conn.value: sibling",
            "Conn.value: sibling",
            "Other.serve: control",
            "handler: sibling field Run"
        ]
    );
}

#[test]
fn review_blank_and_parenthesized_destinations() {
    let source = "package p
var _ = global.serve
func f(t *Conn, c C) {
    _ = t.serve
    (_) = t.serve
    var _ = t.serve
    var a, /* blank */ _ = handler, t.serve
    use(a)
    c.Run = handler
    (c.Run) = handler
    a, b := handler
    var d, e = handler
    use(a, b, d, e)
}
";
    let p = program(&[("lib.go", LIB), ("q/q.go", Q), ("use.go", source)]);
    let mut rows: Vec<_> = p
        .graph
        .go_registrations
        .iter()
        .map(|row| {
            (
                row.enclosing.name.as_str(),
                row.target.name.as_str(),
                row.field.as_deref(),
                row.field_key.is_some(),
            )
        })
        .collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        [
            ("f", "handler", None, false),
            ("f", "handler", Some("Run"), false),
            ("f", "handler", Some("Run"), true),
            ("var _", "serve", None, false),
        ]
    );
}
