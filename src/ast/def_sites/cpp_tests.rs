use super::*;

fn compare(source: &str, check: impl Fn(&[PathSpan], &[PathSpan])) {
    compare_routes(source, |_, old, new, _| check(old, new));
}

fn compare_routes(
    source: &str,
    check: impl Fn(AssignmentSpanRoute, &[PathSpan], &[PathSpan], &AssignmentSpanObservation),
) {
    let p = ParsedFile::parse("witness.h", source, Language::Cpp).unwrap();
    let census = CMacroCensus::of_file(&p);
    let lines = (1..=source.lines().count() + 1).collect();
    for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
        let request = Request {
            file: &p,
            owner: p.tree.root_node(),
            lines: &lines,
            route,
            census: &census,
        };
        let old = legacy::collect(&request, DefSiteDispatch::Cpp, false).0;
        let (new, observation) = super::super::collect(request, true);
        if route == AssignmentSpanRoute::Query {
            assert_eq!(
                p.assignment_lvalue_spans_with_census(&p.tree.root_node(), &lines, &census),
                new
            );
        }
        check(route, &old, &new, &observation);
    }
}

fn region(spans: &[PathSpan], start: usize, end: usize) -> Vec<&PathSpan> {
    spans
        .iter()
        .filter(|s| s.start_byte < end && start < s.end_byte)
        .collect()
}

#[test]
fn xread_s2_whole_f6_targets() {
    for (source, targets) in [
        (
            include_str!("../../../tests/xread_tools/s2/f6/subscript_proxy.cpp"),
            &["v[1]", "vc[1]", "v[2]", "v[3]"][..],
        ),
        (
            include_str!("../../../tests/xread_tools/s2/f6/out_iter.cpp"),
            &["*it++", "*q++", "*++it"][..],
        ),
        (
            include_str!("../../../tests/xread_tools/s2/f6/conv_cast_target.cpp"),
            &["static_cast<int &>(c)", "(int &)c", "static_cast<int &>(d)"][..],
        ),
        (
            include_str!("../../../tests/xread_tools/s2/f6/ov_ctx_more.cpp"),
            &["(b, c)", "*&a", "static_cast<int &>(d)"][..],
        ),
        (
            include_str!("../../../tests/xread_tools/s2/f6/stored_functor.cpp"),
            &["h.fn(o)", "ph->fn(o)", "h.arr[0](o)", "(*h.pf)(o)"][..],
        ),
        (
            include_str!("../../../tests/xread_tools/s2/f6/fnptr_target.cpp"),
            &["fp(o)", "fr(o)", "(*fp)(o)"][..],
        ),
    ] {
        let parsed = ParsedFile::parse("witness.cpp", source, Language::Cpp).unwrap();
        let root = parsed.tree.root_node();
        let census = CMacroCensus::of_file(&parsed);
        let lines = (1..=source.lines().count()).collect();
        let request = Request {
            file: &parsed,
            owner: root,
            lines: &lines,
            route: AssignmentSpanRoute::Query,
            census: &census,
        };
        compare(source, |old, new| {
            for target in targets {
                let sites: Vec<_> = source.match_indices(target).collect();
                assert!(!sites.is_empty(), "{target}");
                for (a, _) in sites {
                    let node = root.descendant_for_byte_range(a, a + target.len()).unwrap();
                    let mut pending = vec![node];
                    let mut checked = 0;
                    while let Some(part) = pending.pop() {
                        pending.extend(part.named_children(&mut part.walk()));
                        if part.start_byte() < a || part.end_byte() > a + target.len() {
                            continue;
                        }
                        checked += 1;
                        let probe = PathSpan {
                            path: crate::access_path::AccessPath::simple(parsed.node_text(&part)),
                            line: part.start_position().row + 1,
                            start_byte: part.start_byte(),
                            end_byte: part.end_byte(),
                        };
                        assert!(protected(&request, part, &probe, &[]), "{target}: {part:?}");
                    }
                    assert!(checked > 0, "{target}");
                    // The declaration carrier may legitimately disappear. Select all
                    // contributions originating inside the actual target, as in S0b.
                    let select = |spans: &[PathSpan]| {
                        spans
                            .iter()
                            .filter(|s| a <= s.start_byte && s.end_byte <= a + target.len())
                            .cloned()
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(select(old), select(new), "{target} at {a}");
                }
            }
        });
    }
}

#[test]
fn xread_s2_array_binding_and_element_read() {
    let source = "int f(int x) { int a[] = {x}; return consume(a[0]); }";
    let p = ParsedFile::parse("array.cpp", source, Language::Cpp).unwrap();
    let element = source.find("a[0]").unwrap();
    assert!(p
        .rvalue_identifier_spans_on_lines(&p.all_functions()[0], &[1].into_iter().collect())
        .iter()
        .any(|s| s.start_byte == element && s.path.base == "a"));
    compare(source, |old, new| {
        let a = source.find("a[]").unwrap();
        let binding = |spans: &[PathSpan]| {
            spans
                .iter()
                .filter(|s| s.start_byte == a && s.end_byte == a + 3 && s.path.to_string() == "a[]")
                .cloned()
                .collect::<Vec<_>>()
        };
        assert!(!binding(old).is_empty());
        assert_eq!(binding(old), binding(new));
        assert!(!new.iter().any(|s| s.path.to_string() == "a"));
        let read = source.find("{x}").unwrap() + 1;
        assert!(region(new, read, read + 1).is_empty());
        let element = source.find("a[0]").unwrap();
        assert!(region(new, element, element + 4).is_empty());
    });
}

#[test]
fn xread_s2_scalar_same_spelling_and_protected_bundles() {
    let source = "#define ID(x) (x)\nint f(int o) { int n = o; int q = (o = 1) + ID(o) + sizeof(o++) + noexcept(o = 1); return n+q; }";
    compare(source, |old, new| {
        let read = source.find("n = o").unwrap() + 4;
        assert!(!region(old, read, read + 1).is_empty());
        assert!(region(new, read, read + 1).is_empty());
        let a = source.find("noexcept").unwrap();
        assert!(region(new, a, a + "noexcept(o = 1)".len()).is_empty());
        let size = source.find("sizeof(o++)").unwrap();
        assert!(!region(old, size, size + 11).is_empty());
        assert!(region(new, size, size + 11).is_empty());
        for text in ["(o = 1)", "ID(o)"] {
            let a = source.find(text).unwrap();
            assert_eq!(
                region(old, a, a + text.len()),
                region(new, a, a + text.len()),
                "{text}"
            );
        }
    });
}

#[test]
fn xread_s2_ambiguous_and_damaged_declarations_stay_frozen() {
    let source = "void f(T o) { T x(Unknown); T(y) = o; int damaged = o + ; int clean = o; }";
    compare(source, |old, new| {
        for text in ["T x(Unknown)", "T(y) = o", "int damaged = o +"] {
            let a = source.find(text).unwrap();
            assert_eq!(
                region(old, a, a + text.len()),
                region(new, a, a + text.len()),
                "{text}"
            );
        }
        let a = source.find("clean = o").unwrap() + 8;
        assert!(region(new, a, a + 1).is_empty());
    });
}

#[test]
fn xread_s2_known_macro_and_evaluation_bundles_across_qualifiers() {
    let source = "#define STEP(x) x ## x\nint f(int o) { int n = ns::STEP(o) + typeid(o++).hash_code() + sizeof(o=1); int q = unknown(o); auto l = [&] { [[assume(o > 0)]]; }; return n+q; }";
    compare_routes(source, |_, old, new, observation| {
        let fixed_removals: Vec<_> = observation
            .removed
            .iter()
            .filter(|c| c.rule_id == "fixed-evaluation")
            .map(|c| c.span.clone())
            .collect();
        let start = source.find("assume(").unwrap();
        assert!(region(new, start, start + "assume(o > 0)".len()).is_empty());
        for text in ["ns::STEP(o)", "typeid(o++)", "sizeof(o=1)"] {
            let a = source.find(text).unwrap();
            let selected = |spans: &[PathSpan]| {
                spans
                    .iter()
                    .filter(|s| a <= s.start_byte && s.end_byte <= a + text.len())
                    .cloned()
                    .collect::<Vec<_>>()
            };
            if text == "ns::STEP(o)" {
                assert_eq!(selected(new), selected(old), "{text}");
            } else {
                // S2 preserved these bundles. The dotted initializer's wide
                // carrier never supplied an origin inside typeid(o++). The
                // assignment in sizeof has its own exact capture.
                assert_eq!(selected(old).is_empty(), text == "typeid(o++)", "{text}");
                assert_eq!(selected(old), selected(&fixed_removals), "{text}");
                assert!(selected(new).is_empty(), "{text}");
            }
        }
        let a = source.find("unknown(o)").unwrap() + 8;
        assert!(!region(old, a, a + 1).is_empty());
        assert!(region(new, a, a + 1).is_empty());
    });
    // Without the dotted carrier the same scalar operand really emits o.
    let twin = "#include <typeinfo>\nvoid f(int o) { auto &v = typeid(o++); }";
    let a = twin.find("o++").unwrap();
    compare(twin, |old, new| {
        assert!(old
            .iter()
            .any(|s| s.start_byte == a && s.end_byte == a + 1 && s.path.to_string() == "o"));
        assert!(region(new, a, a + 1).is_empty());
    });
}

#[test]
fn xread_s4b_r1_qualified_callee_and_shadowing_declaration() {
    let long_callee = format!("ns{}::step", " ".repeat(16_384));
    for (prefix, callee, fixed) in [
        ("", "ns::step", true),
        // Clang declares a pointer to a VLA here. The grammar sees a call to
        // ns::T inside a subscript and assignment expression statement.
        (
            "int rows[2][n]; ns::T (*o)[n] = (decltype(o))(void *)rows;",
            "ns::step",
            false,
        ),
        ("", long_callee.as_str(), false),
    ] {
        let source = format!(
            "namespace ns {{ typedef int T; int step(); }}
             int f(int *o, int n) {{ {{ {prefix} int k = {callee}() + sizeof(*o++); return k; }} }}"
        );
        let start = source.find("o++").unwrap();
        let exact = |s: &PathSpan| {
            s.start_byte == start && s.end_byte == start + 1 && s.path.to_string() == "o"
        };
        compare_routes(&source, |route, old, new, observation| {
            let baseline = old.iter().filter(|s| exact(s)).count();
            assert!(baseline > 0, "{route:?} {source}");
            let kept = new.iter().filter(|s| exact(s)).count();
            let removed = observation
                .removed
                .iter()
                .filter(|c| exact(&c.span) && c.rule_id == "fixed-evaluation")
                .count();
            assert_eq!(
                (kept, removed),
                if fixed { (0, baseline) } else { (baseline, 0) },
                "{route:?} {source}"
            );
        });
    }
}

#[test]
fn xread_s2_local_method_and_capture_have_distinct_writes() {
    let src="int f(int o) { auto l = [k=o,&o]() { struct L { int g(int v) { int n = v; v = n; return v; } }; o = k; return o; }; return l(); }";
    compare(src, |old, new| {
        for text in ["v = n", "o = k"] {
            let a = src.find(text).unwrap();
            let select = |spans: &[PathSpan]| {
                spans
                    .iter()
                    .filter(|s| s.start_byte == a && s.end_byte == a + 1)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert!(!select(old).is_empty());
            assert_eq!(select(new), select(old));
        }
        let a = src.find("n = v").unwrap() + 4;
        assert!(!new.iter().any(|s| s.start_byte == a && s.end_byte == a + 1));
    });
}

#[test]
fn xread_s2_typed_prototype_and_ambiguous_sibling() {
    let src = "int f(int o) { int proto(int q); T ambiguous(Other); int n(o); return o; }";
    let p = ParsedFile::parse("prototype.cpp", src, Language::Cpp).unwrap();
    let a = src.find("Other").unwrap();
    let observation = p.observe_assignment_lvalue_spans(
        &p.tree.root_node(),
        &[1].into_iter().collect(),
        AssignmentSpanRoute::Query,
        &CMacroCensus::of_file(&p),
    );
    assert!(observation
        .iter()
        .any(|c| c.span.start_byte == a && c.disposition == "unresolved-declaration"));
    compare(src, |old, new| {
        let q = src.find("int q").unwrap() + 4;
        assert!(!region(old, q, q + 1).is_empty());
        assert!(region(new, q, q + 1).is_empty());
        let a = src.find("Other").unwrap();
        assert_eq!(region(new, a, a + 5), region(old, a, a + 5));
    });
}

#[test]
fn xread_s2_attributed_array_does_not_gain_a_plain_binding() {
    let src="int f(int o) { int a[2] [[maybe_unused]] = {o,0}; int n [[maybe_unused]] = o; return a[0]+n; }";
    compare(src, |_, new| {
        assert!(!new.iter().any(|s| s.path.to_string() == "a"));
        let a = src.find("n [[").unwrap();
        assert_eq!(
            new.iter()
                .filter(|s| s.start_byte == a && s.end_byte == a + 1 && s.path.to_string() == "n")
                .count(),
            1
        );
    });
}

#[test]
fn xread_s2_direct_init_existing_name_and_missing_use() {
    let src = "int f(int o) {\n int n(o);\n std::mutex mtx;\n return n;\n}";
    let p = ParsedFile::parse("direct.cpp", src, Language::Cpp).unwrap();
    let owner = p.all_functions().into_iter().next().unwrap();
    assert!(!p
        .rvalue_identifiers_on_lines(&owner, &[2].into_iter().collect())
        .iter()
        .any(|(name, line)| name == "o" && *line == 2));
    compare(src, |old, new| {
        for name in ["n", "mtx"] {
            let start = if name == "n" {
                src.find("n(o)").unwrap()
            } else {
                src.find(name).unwrap()
            };
            let select = |spans: &[PathSpan]| {
                spans
                    .iter()
                    .filter(|s| s.start_byte == start && s.path.to_string() == name)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert!(!select(old).is_empty(), "{name}");
            assert_eq!(select(old), select(new), "{name}");
        }
    });
}

#[test]
fn xread_s2_owner_cannot_change_another_owners_span() {
    let source = "int f(int o) { int n = o; return n; } int g() { return 0; }";
    let p = ParsedFile::parse("owners.cpp", source, Language::Cpp).unwrap();
    let root = p.tree.root_node();
    let functions = p.all_functions();
    let census = CMacroCensus::of_file(&p);
    let lines = [1].into_iter().collect();
    let mut req = Request {
        file: &p,
        owner: functions[0],
        lines: &lines,
        route: AssignmentSpanRoute::Query,
        census: &census,
    };
    let start = source.find("= o").unwrap() + 2;
    let leaf = root.descendant_for_byte_range(start, start + 1).unwrap();
    let span = PathSpan {
        path: crate::access_path::AccessPath::simple("o"),
        line: 1,
        start_byte: start,
        end_byte: start + 1,
    };
    assert!(matches!(
        classify(&req, leaf, &span, false, &[]),
        Action::Remove
    ));
    req.owner = functions[1];
    assert!(matches!(
        classify(&req, leaf, &span, false, &[]),
        Action::Unresolved
    ));
}

// Compare the complete multiset inside the marked source window. Each spelling
// in a window identifies one location; repetitions assert duplicate emissions.
fn expect_tokens(source: &str, window: &str, spans: &[PathSpan], expected: &[&str]) {
    let start = source.find(window).unwrap();
    assert_eq!(source.matches(window).count(), 1, "{window} in {source}");
    let got: Vec<_> = spans
        .iter()
        .filter(|s| start <= s.start_byte && s.end_byte <= start + window.len())
        .map(|s| (s.start_byte, s.end_byte, s.path.to_string()))
        .collect();
    let want: Vec<_> = expected
        .iter()
        .map(|&token| {
            let a = start + window.find(token).unwrap();
            (a, a + token.len(), token.to_owned())
        })
        .collect();
    assert_eq!(got, want, "{window} in {source}");
}

fn probe(source: &str, window: &str, base: &[&str], after: &[&str]) {
    let parsed = ParsedFile::parse("probe.cpp", source, Language::Cpp).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    compare(source, |old, new| {
        expect_tokens(source, window, old, base);
        expect_tokens(source, window, new, after);
    });
}

#[test]
fn xread_s2_nested_binding_regions() {
    // 6cbea184: the declaration walks its first init_declarator, including
    // children without a named field (even keyword tokens). The separate
    // init_declarator capture starts at its target and never enters the value.
    for (header, tokens) in [
        ("[](int param)", &["int", "param"][..]),
        ("[&o]", &["o"]),
        ("[o]", &["o"]),
        ("[=]", &[]),
        ("[&]", &[]),
        ("[this]", &["this"]),
        ("[*this]", &["this"]),
        ("[k=rhs]", &["k", "rhs"]),
        ("[&k=rhs]", &["k", "rhs"]),
        ("[]<class T, int N>()", &["class", "T", "int", "N"]),
        (
            "[](auto x) requires Good<T>",
            &["auto", "x", "requires", "Good", "T"],
        ),
    ] {
        let src = format!(
            "template<class> concept Good = true; using T = int; int read;
            struct Host {{ void f(int o, int rhs) {{ auto l = {header} {{ return read; }}; }} }};"
        );
        let kept = if header == "[&k=rhs]" { tokens } else { &[] };
        probe(&src, header, tokens, kept);
        probe(&src, "return read", &["return", "read"], &[]);
    }
    let src = "auto l = [](auto x) requires requires(int local) { local + x; } { return x; };";
    probe(src, "(int local)", &["int", "local"], &[]);
    let src = "auto l = [](int p) { return p; };";
    probe(src, "(int p)", &["int", "p"], &[]);
    probe(src, "return p", &["return", "p"], &[]);
    // The parameter producer and the assignment collector take the exact lexical owner.
    let src = "int f(int o) { auto l = [&o](int p) { o = 1; return p; }; return l(o); }";
    let parsed = ParsedFile::parse("owner.cpp", src, Language::Cpp).unwrap();
    let root = parsed.tree.root_node();
    let start = src.find("[&o]").unwrap();
    let end = src.find("};").unwrap() + 1;
    let lambda = root.descendant_for_byte_range(start, end).unwrap();
    assert_eq!(
        (lambda.kind(), lambda.byte_range()),
        ("lambda_expression", start..end)
    );
    let formal = src.find("int p").unwrap() + 4;
    assert_eq!(
        parsed.function_parameter_occurrences(&lambda),
        vec![("p".to_owned(), formal, formal + 1)]
    );
    let outer = parsed
        .all_functions()
        .into_iter()
        .find(|n| n.kind() == "function_definition")
        .unwrap();
    let outer_formal = src.find("int o").unwrap() + 4;
    assert_eq!(
        parsed.function_parameter_occurrences(&outer),
        vec![("o".to_owned(), outer_formal, outer_formal + 1)]
    );
    let census = CMacroCensus::of_file(&parsed);
    let store = src.find("o = 1").unwrap();
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        for owner in [outer, lambda] {
            let got = parsed.observe_assignment_lvalue_spans(
                &owner,
                &[1].into_iter().collect(),
                route,
                &census,
            );
            for byte in [start + 2, formal] {
                assert!(!got
                    .iter()
                    .any(|c| c.span.start_byte <= byte && byte < c.span.end_byte));
            }
            assert!(got.iter().any(|c| c.span.path.to_string() == "o"
                && (c.span.start_byte, c.span.end_byte) == (store, store + 1)
                && c.baseline_id.owner == (owner.start_byte(), owner.end_byte())
                && &src[c.baseline_id.capture.0..c.baseline_id.capture.1] == "o = 1"));
        }
    }
    // Capture initialization can itself execute an assignment.
    let src = "int f(int o) { auto l = [k = (o = 1)] { return k; }; return l(); }";
    probe(src, "o = 1", &["o", "o"], &["o", "o"]);
    probe(src, "k =", &["k"], &[]);
    // S4b owns the whole sizeof expression operand, including the constraint.
    let src = "auto s = sizeof([](auto x) requires Good<T> { return x; });";
    probe(src, "Good<T>", &["Good", "T"], &["Good", "T"]);
    // Only the first declarator gets the outer value walk.
    let later = "void f(int o) { int a = 0, n = [o](int p) { return p; }(1); }";
    probe(later, "[o](int p)", &[], &[]);
    // With an ellipsis, legacy's dot-text fallback stops on the *outer* init.
    let pack = "int read; template<class... Ts> void f(Ts... args) { auto l = [args...] { return read; }; }";
    probe(pack, "[args...]", &[], &[]);
    compare(pack, |old, new| {
        let wide = "l = [args...] { return read; }";
        expect_tokens(pack, wide, old, &["l", wide]);
        expect_tokens(pack, wide, new, &["l"]);
    });
}

#[test]
fn xread_s2_local_tags_and_members() {
    for tag in ["class", "struct", "union"] {
        let src = format!("auto l = [] {{ {tag} Local {{ int field; }}; return read; }};");
        probe(&src, &format!("{tag} Local"), &[tag, "Local"], &[]);
        probe(&src, "int ", &["int"], &[]);
        compare_routes(&src, |route, old, new, observation| {
            // Only Manual independently collects field_declaration.
            let manual = route == AssignmentSpanRoute::Manual;
            expect_tokens(
                &src,
                "field",
                old,
                if manual {
                    &["field", "field"]
                } else {
                    &["field"]
                },
            );
            expect_tokens(&src, "field", new, if manual { &["field"] } else { &[] });
            if manual {
                let field = observation
                    .iter()
                    .find(|c| c.span.path.base == "field")
                    .unwrap();
                let (a, b) = field.baseline_id.capture;
                assert_eq!(&src[a..b], "int field;");
            }
        });
        probe(&src, "return read", &["return", "read"], &[]);
    }
    let src = "auto l = [] { class Forward; enum E { item=rhs }; };";
    probe(src, "class Forward", &["class", "Forward"], &[]);
    probe(src, "enum E", &["enum", "E"], &[]);
    probe(src, "item=rhs", &["item", "rhs"], &[]);
    let src = "auto l = [] { struct S { int method(int arg) { int n = arg; return n; } }; };";
    probe(src, "int method", &["int", "method"], &[]);
    probe(src, "method(int arg)", &["method", "int", "arg"], &[]);
    probe(src, "= arg", &["arg", "arg"], &[]);
}

#[test]
fn xread_s2_block_names_inside_initializer() {
    // Independently of either discovery route these names are reached by
    // recursion from the outer initializer. Neighboring operands still drop.
    for (stmt, base) in [
        (
            "typedef int First, Second;",
            &["typedef", "int", "First", "Second"][..],
        ),
        ("using Alias=Other;", &["using", "Alias", "Other"]),
        ("namespace A=B;", &["namespace", "A", "B"]),
        (
            "using Lib::Inner::item;",
            &["using", "Lib", "Inner", "item"],
        ),
        (
            "using namespace Lib::Nested;",
            &["using", "namespace", "Lib", "Nested"],
        ),
        ("using enum Lib::Kind;", &["using", "enum", "Lib", "Kind"]),
        ("done: return read;", &["done", "return", "read"]),
        ("#define PLUS(arg) arg+1", &["PLUS", "arg"]),
        ("#define LIMIT 1", &["LIMIT"]),
    ] {
        let src = format!("auto l = [] {{\n{stmt}\n}};");
        probe(&src, stmt, base, &[]);
    }
}

#[test]
fn xread_s2_structured_binding_declarator() {
    let src = "auto [a,b] = rhs;";
    probe(src, "[a,b]", &["a", "a", "b", "b"], &["a", "a", "b", "b"]);
    probe(src, "rhs", &["rhs"], &[]);
}

#[test]
fn xread_s2_range_declarator() {
    let src = "auto l = [] { for (int item : seq) {} };";
    probe(src, "int item : seq", &["int", "item", "seq"], &[]);
}

#[test]
fn xread_s2_catch_declarator() {
    let src = "auto l = [] { try {} catch (int err) { return err; } };";
    probe(src, "(int err)", &["int", "err"], &[]);
    probe(src, "return err", &["return", "err"], &[]);
}

#[test]
fn xread_s2_pointer_to_member_binding() {
    let src = "int C::*pm = src;";
    compare(src, |old, new| {
        let a = src.find("*pm").unwrap();
        let expected = region(old, a, a + 3);
        assert_eq!(expected.len(), 2);
        for s in &expected {
            assert_eq!(
                (s.start_byte, s.end_byte, s.path.to_string()),
                (a, a + 3, "pm".into())
            );
        }
        assert_eq!(region(new, a, a + 3), expected);
    });
    probe(src, "src", &["src"], &[]);
}

#[test]
fn xread_s2_nonplain_attributed_name_is_unresolved() {
    // The dot in the attribute yields both wide legacy spans even when the
    // identifier fails is_plain_ident. Check the disposition as well as geometry.
    for (name, plain) in [("price$", false), ("price", true)] {
        let src = format!("int {name} [[deprecated(\"x.y\")]] = src;");
        let target = format!("{name} [[deprecated(\"x.y\")]]");
        let init = format!("{target} = src");
        compare_routes(&src, |_, old, new, observation| {
            let labels: Vec<_> = observation.iter().map(|c| c.disposition).collect();
            if plain {
                assert_eq!(old.len(), 2);
                expect_tokens(&src, &init, new, &[name]);
                assert_eq!(labels, ["binding-write"]);
            } else {
                expect_tokens(&src, &init, old, &[&target, &init]);
                assert_eq!(old, new);
                assert_eq!(labels, ["unresolved-declaration"; 2]);
            }
        });
    }
}

#[test]
fn xread_s2_qualified_name_has_no_binding_proof() {
    let src = "int C::v = rhs; int w = read;";
    probe(
        src,
        "C::v = rhs",
        &["C", "C", "v", "v", "rhs"],
        &["C", "C", "v", "v", "rhs"],
    );
    probe(src, "w = read", &["w", "w", "read"], &["w", "w"]);
}

#[path = "cpp_reference_tests.rs"]
mod reference;
