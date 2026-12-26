//! The empty struct type in a Go signature (#1180).

use super::test_support::build_go;
use prism::call_graph::CallGraph;
use prism::resolution::ResolutionConfidence;
use std::collections::BTreeSet;

/// The targets of the one call of `method` in `caller`, by file. Every target must be certain.
fn certain_files(graph: &CallGraph, caller: &str, method: &str) -> BTreeSet<String> {
    let mut sites = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.name == caller && site.callee_name == method);
    let site = sites.next().expect("call site");
    assert!(sites.next().is_none(), "two sites of {method} in {caller}");
    graph
        .resolve_call_site_full(site)
        .resolved
        .into_iter()
        .map(|hit| {
            assert_eq!(hit.confidence, ResolutionConfidence::Exact, "{hit:?}");
            hit.target.file.clone()
        })
        .collect()
}

fn files(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

/// `use` calls `I.M`, whose one parameter is written `required`; `t.go` declares `T.M` with `t`
/// and `u.go` declares `U.M` with `u`.
fn parameter_targets(required: &str, t: &str, u: &str) -> BTreeSet<String> {
    let interface = format!("package p\ntype I interface{{ M(x {required}) }}\n");
    let value = required.strip_prefix("...").unwrap_or(required);
    let caller = format!("package p\nfunc use(i I, value {value}) {{ i.M(value) }}\n");
    let first = format!("package p\ntype T struct{{ n int }}\nfunc (T) M(x {t}) {{}}\n");
    let second = format!("package p\ntype U struct{{ n int }}\nfunc (U) M(x {u}) {{}}\n");
    let graph = build_go(&[
        ("i.go", &interface),
        ("use.go", &caller),
        ("t.go", &first),
        ("u.go", &second),
    ]);
    certain_files(&graph, "use", "M")
}

#[test]
fn done_with_an_empty_struct_channel_dispatches_both_methods() {
    let graph = build_go(&[
        (
            "kv.go",
            "package p\ntype KV interface {\n\tDone() <-chan struct{}\n\tStop()\n}\n\
             func use(kv KV) { kv.Stop(); kv.Done() }\n",
        ),
        (
            "t.go",
            "package p\ntype T struct{}\nfunc (T) Done() <-chan struct{} { return nil }\n\
             func (T) Stop() {}\n",
        ),
        (
            "other.go",
            "package p\ntype Other struct{}\nfunc (Other) Stop() {}\n",
        ),
    ]);
    for method in ["Stop", "Done"] {
        assert_eq!(certain_files(&graph, "use", method), files(&["t.go"]));
    }
}

#[test]
fn a_type_built_from_the_empty_struct_is_comparable() {
    for form in [
        "struct{}",
        "*struct{}",
        "[]struct{}",
        "[4]struct{}",
        "map[string]struct{}",
        "map[struct{}]int",
        "chan struct{}",
        "func(struct{}) error",
        "func() struct{}",
        "...struct{}",
        "[]map[string]chan<- struct{}",
    ] {
        assert_eq!(
            parameter_targets(form, form, "int"),
            files(&["t.go"]),
            "{form}"
        );
    }
}

#[test]
fn an_empty_struct_result_is_part_of_the_signature() {
    let graph = build_go(&[
        (
            "i.go",
            "package p\ntype I interface{ M() (struct{}, error) }\nfunc use(i I) { i.M() }\n",
        ),
        (
            "t.go",
            "package p\ntype T struct{}\nfunc (T) M() (struct{}, error) { return struct{}{}, nil }\n",
        ),
        (
            "u.go",
            "package p\ntype U struct{}\nfunc (U) M() (int, error) { return 0, nil }\n",
        ),
    ]);
    assert_eq!(certain_files(&graph, "use", "M"), files(&["t.go"]));
}

#[test]
fn comments_and_line_breaks_inside_the_braces_do_not_matter() {
    for written in [
        "struct{ /* nothing */ }",
        "struct {\n}",
        "struct {\n\t// nothing\n}",
        "struct /* between */ {}",
    ] {
        assert_eq!(
            parameter_targets(written, "struct{}", "int"),
            files(&["t.go"]),
            "interface writes {written:?}"
        );
        assert_eq!(
            parameter_targets("struct{}", written, "int"),
            files(&["t.go"]),
            "method writes {written:?}"
        );
    }
}

#[test]
fn the_result_of_an_interface_method_with_an_empty_struct_is_known() {
    let graph = build_go(&[
        (
            "api.go",
            "package p\ntype Stream interface { Recv(); ID() }\ntype File struct{}\n\
             type Watcher interface {\n\tWatch(stop <-chan struct{}) Stream\n\
             \tOpen(set map[string]struct{}) (*File, error)\n}\n",
        ),
        (
            "use.go",
            "package p\nfunc chain(w Watcher) { w.Watch(nil).Recv() }\n\
             func local(w Watcher) { s := w.Watch(nil); s.Recv() }\n\
             func open(w Watcher) { f, _ := w.Open(nil); f.Close() }\n",
        ),
        (
            "s.go",
            "package p\ntype S struct{}\nfunc (S) Recv() {}\nfunc (S) ID() {}\n",
        ),
        ("file.go", "package p\nfunc (*File) Close() {}\n"),
        (
            "decoy.go",
            "package p\ntype Decoy struct{}\nfunc (Decoy) Recv() {}\nfunc (Decoy) Close() {}\n",
        ),
    ]);
    for caller in ["chain", "local"] {
        assert_eq!(certain_files(&graph, caller, "Recv"), files(&["s.go"]));
    }
    assert_eq!(certain_files(&graph, "open", "Close"), files(&["file.go"]));
}

#[test]
fn an_alias_of_the_empty_struct_is_the_empty_struct() {
    let graph = build_go(&[
        (
            "api/api.go",
            "package api\ntype Empty = struct{ /* nothing */ }\n",
        ),
        (
            "app/i.go",
            "package app\nimport \"example/api\"\ntype E = struct{}\n\
             type I interface{ M(x E) }\ntype J interface{ N(x api.Empty) }\n\
             func use(i I, j J) { i.M(E{}); j.N(E{}) }\n",
        ),
        (
            "app/t.go",
            "package app\ntype T struct{}\nfunc (T) M(x struct{}) {}\nfunc (T) N(x struct{}) {}\n",
        ),
        (
            "app/u.go",
            "package app\ntype U struct{}\nfunc (U) M(x E) {}\nfunc (U) N(x E) {}\n",
        ),
        (
            "app/defined.go",
            "package app\ntype D struct{}\ntype V struct{}\nfunc (V) M(x D) {}\nfunc (V) N(x D) {}\n",
        ),
    ]);
    for method in ["M", "N"] {
        assert_eq!(
            certain_files(&graph, "use", method),
            files(&["app/t.go", "app/u.go"]),
            "{method}"
        );
    }
}

#[test]
fn a_promoted_method_with_an_empty_struct_supplies_the_interface() {
    let graph = build_go(&[
        (
            "i.go",
            "package p\ntype I interface { Done() <-chan struct{}; Stop() }\n\
             func use(i I) { i.Stop(); i.Done() }\n",
        ),
        (
            "base.go",
            "package p\ntype Base struct{}\nfunc (Base) Done() <-chan struct{} { return nil }\n",
        ),
        (
            "t.go",
            "package p\ntype T struct{ Base }\nfunc (T) Stop() {}\n",
        ),
    ]);
    assert_eq!(certain_files(&graph, "use", "Stop"), files(&["t.go"]));
    assert_eq!(certain_files(&graph, "use", "Done"), files(&["base.go"]));
}

#[test]
fn an_asserted_interface_with_an_empty_struct_names_the_types_that_fit() {
    let graph = build_go(&[
        (
            "i.go",
            "package p\ntype Stopper interface{ Stop() }\n\
             type KV interface { Stop(); Done() <-chan struct{} }\n\
             func local(s Stopper) { kv, _ := s.(KV); kv.Stop() }\n\
             func direct(s Stopper) { s.(KV).Stop() }\n",
        ),
        (
            "t.go",
            "package p\ntype T struct{}\nfunc (T) Stop() {}\n\
             func (T) Done() <-chan struct{} { return nil }\n",
        ),
        (
            "u.go",
            "package p\ntype U struct{}\nfunc (U) Stop() {}\n\
             func (U) Done() chan struct{} { return nil }\n",
        ),
    ]);
    for caller in ["local", "direct"] {
        assert_eq!(
            certain_files(&graph, caller, "Stop"),
            files(&["t.go"]),
            "{caller}"
        );
    }
}

#[test]
fn channel_directions_of_the_empty_struct_are_three_types() {
    let directions = ["chan struct{}", "<-chan struct{}", "chan<- struct{}"];
    for required in directions {
        for written in directions {
            let expected = if required == written {
                files(&["t.go"])
            } else {
                files(&[])
            };
            assert_eq!(
                parameter_targets(required, written, "int"),
                expected,
                "{required} against {written}"
            );
        }
    }
}

// Written form, grouped equivalent, canonical text.
const NESTED_CHANNELS: [(&str, &str, &str); 6] = [
    ("chan<- chan $", "chan<- (chan $)", "chan<- chan $"),
    ("chan<- <-chan $", "chan<- (<-chan $)", "chan<- <-chan $"),
    ("<-chan <-chan $", "<-chan (<-chan $)", "<-chan <-chan $"),
    (
        "chan<- chan<- chan $",
        "chan<- (chan<- (chan $))",
        "chan<- chan<- chan $",
    ),
    ("chan (<-chan $)", "chan ((<-chan $))", "chan <-chan $"),
    (
        "<-chan chan<- chan $",
        "<-chan (chan<- (chan $))",
        "<-chan chan<- chan $",
    ),
];

#[test]
fn nested_channel_directions_match_in_both_signature_positions() {
    let mut differences = Vec::new();
    for element in ["struct{}", "int"] {
        for (index, (written, grouped, _)) in NESTED_CHANNELS.into_iter().enumerate() {
            let distinct = NESTED_CHANNELS[(index + 1) % NESTED_CHANNELS.len()].1;
            for (required, matching) in [(written, grouped), (grouped, written)] {
                let required = required.replace('$', element);
                let matching = matching.replace('$', element);
                let distinct = distinct.replace('$', element);
                let targets = parameter_targets(&required, &matching, &distinct);
                if targets != files(&["t.go"]) {
                    differences.push(format!(
                        "{required} vs {matching} and {distinct}: {targets:?}"
                    ));
                }
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn nested_channel_signature_text_preserves_direction_after_alias_expansion() {
    let mut differences = Vec::new();
    for element in ["struct{}", "int"] {
        let mut source =
            format!("package p\ntype Bidi = chan {element}\ntype Recv = <-chan {element}\n");
        for (index, (written, grouped, _)) in NESTED_CHANNELS.into_iter().enumerate() {
            let written = written.replace('$', element);
            let grouped = grouped.replace('$', element);
            source.push_str(&format!(
                "type I{index} interface {{ A({written}); B({grouped}) }}\n"
            ));
        }
        source.push_str("type Aliases interface { A(chan<- Bidi); B(chan Recv) }\n");
        let graph = build_go(&[("i.go", &source)]);
        for (owner, declarations) in &graph.go_interface_declarations {
            let declaration = declarations.first().unwrap();
            let expected = if owner.name == "Aliases" {
                [NESTED_CHANNELS[0].2, NESTED_CHANNELS[4].2]
            } else {
                let index: usize = owner.name[1..].parse().unwrap();
                [NESTED_CHANNELS[index].2; 2]
            };
            for (method, expected) in ["A", "B"].into_iter().zip(expected) {
                let expected = format!("({})()", expected.replace('$', element));
                let actual = declaration.method_signatures.get(method);
                if actual != Some(&expected) {
                    differences.push(format!(
                        "{element} {}.{method}: {actual:?}, expected {expected}",
                        owner.name
                    ));
                }
            }
        }
        assert_eq!(
            graph.go_interface_declarations.len(),
            NESTED_CHANNELS.len() + 1
        );
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn nested_distinct_does_not_get_an_exact_target() {
    for required in ["chan (<-chan struct{})", "chan Recv"] {
        let source = format!(
            "package p\ntype Recv = <-chan struct{{}}\n\
             type I interface {{ M({required}); Stop() }}\n\
             type T struct{{}}\nfunc (T) M(chan<- chan struct{{}}) {{}}\nfunc (T) Stop() {{}}\n\
             func use(x I) {{ x.Stop() }}\n"
        );
        let graph = build_go(&[("main.go", &source)]);
        assert_eq!(
            certain_files(&graph, "use", "Stop"),
            files(&[]),
            "{required}"
        );
    }
}

#[test]
fn nested_assertion_loss_keeps_the_exact_target() {
    let graph = build_go(&[(
        "main.go",
        "package p\ntype Bidi = chan struct{}\n\
         type Src interface { M(chan<- Bidi); Stop() }\ntype I interface { Stop() }\n\
         type T struct{}\nfunc (T) M(chan<- chan struct{}) {}\nfunc (T) Stop() {}\n\
         var _ Src = T{}\nfunc use(x Src) { x.(I).Stop() }\n",
    )]);
    assert_eq!(certain_files(&graph, "use", "Stop"), files(&["main.go"]));
}

#[test]
fn channel_direction_ignores_comments() {
    assert_eq!(
        parameter_targets("chan /* c */ <- int", "chan<- int", "chan int"),
        files(&["t.go"])
    );
}

#[test]
fn unexpected_channel_arrow_stays_unread() {
    assert_eq!(
        parameter_targets("<-chan int", "<-chan <- int", "int"),
        files(&[])
    );
}

#[test]
fn a_struct_type_with_error_or_missing_brace_stays_unread() {
    let mut differences = Vec::new();
    for invalid in ["struct ? {}", "struct{"] {
        let source = format!(
            "package p\ntype I interface {{ M(struct{{}}); Stop() }}\n\
             type T struct{{}}\nfunc (T) M(x {invalid}) {{}}\nfunc (T) Stop() {{}}\n\
             func use(x I) {{ x.Stop() }}\n"
        );
        let graph = build_go(&[("main.go", &source)]);
        let signature = &graph
            .go_method_declarations
            .values()
            .flatten()
            .find(|declaration| declaration.method_name == "M")
            .unwrap()
            .signature;
        let targets = certain_files(&graph, "use", "Stop");
        if signature.is_some() || !targets.is_empty() {
            differences.push(format!(
                "{invalid}: signature {signature:?}, targets {targets:?}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn a_struct_type_with_fields_stays_unread() {
    for written in [
        "struct{ A int }",
        "struct{ T }",
        "struct {\n\t// one\n\tA int\n}",
        "struct /* between */ { A int }",
        "[]struct{ A int }",
        "map[string]struct{ A int }",
        "func(struct{ A int })",
    ] {
        assert_eq!(
            parameter_targets(written, written, "int"),
            files(&[]),
            "{written}"
        );
        assert_eq!(
            parameter_targets("struct{}", written, "int"),
            files(&[]),
            "{written}"
        );
    }
}

#[test]
fn the_empty_struct_is_not_the_empty_interface_or_a_defined_type() {
    for (required, written) in [
        ("struct{}", "interface{}"),
        ("interface{}", "struct{}"),
        ("struct{}", "any"),
        ("any", "struct{}"),
        ("struct{}", "D"),
        ("struct{}", "*struct{}"),
    ] {
        let interface =
            format!("package p\ntype D struct{{}}\ntype I interface{{ M(x {required}) }}\n");
        let method = format!("package p\ntype T struct{{ n int }}\nfunc (T) M(x {written}) {{}}\n");
        let graph = build_go(&[
            ("i.go", &interface),
            (
                "use.go",
                &format!("package p\nfunc use(i I, value {required}) {{ i.M(value) }}\n"),
            ),
            ("t.go", &method),
        ]);
        assert_eq!(
            certain_files(&graph, "use", "M"),
            files(&[]),
            "{required} against {written}"
        );
    }
}

#[test]
fn a_type_parameter_is_not_the_empty_struct() {
    let graph = build_go(&[
        (
            "i.go",
            "package p\ntype I interface{ M(x struct{}) }\nfunc use(i I) { i.M(struct{}{}) }\n",
        ),
        (
            "g.go",
            "package p\ntype G[E any] struct{}\nfunc (G[E]) M(x E) {}\nvar _ G[struct{}]\n",
        ),
    ]);
    assert_eq!(certain_files(&graph, "use", "M"), files(&[]));
}
