//! Paired round-two observations through both production collectors.
use super::*;

const BOTH: [Language; 2] = [Language::C, Language::Cpp];

fn update(language: Language, source: &str, marker: &str, removed: bool) {
    let byte = source.rfind(marker).unwrap();
    let end = byte + marker.strip_suffix("++").unwrap().len();
    let file = ParsedFile::parse("probe", source, language).unwrap();
    let census = CMacroCensus::of_file(&file);
    let lines = (1..=source.lines().count()).collect();
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let obs =
            file.observe_assignment_lvalue_spans(&file.tree.root_node(), &lines, route, &census);
        let exact =
            |c: &AssignmentSpanContribution| c.span.start_byte == byte && c.span.end_byte == end;
        assert_eq!(
            obs.emitted.iter().any(exact),
            !removed,
            "{route:?} {source}"
        );
        assert_eq!(
            obs.removed
                .iter()
                .any(|c| exact(c) && c.rule_id == "fixed-evaluation"),
            removed,
            "{route:?} {source}"
        );
    }
}

fn aggregate(declaration: &str, twin: &str) {
    let make = |d| {
        format!("#include <typeinfo>\nstruct Poly{{virtual ~Poly();}}; struct A{{Poly& operator++(int);}}; void f(int p){{{{ {d} auto &k=typeid(p++); }}}}")
    };
    update(Language::Cpp, &make(twin), "p++", true);
    update(Language::Cpp, &make(declaration), "p++", false);
}

#[test]
fn xread_s4b_r2_anonymous_aggregates() {
    for kind in ["union", "struct", "class"] {
        aggregate(
            &format!("{kind} {{ A p; }};"),
            &format!("{kind} {{ A p; }} u;"),
        );
    }
    for kind in ["union", "struct"] {
        // C grammar control: an objectless block declaration supplies no
        // positive scope evidence. C11 does not inject its fields here.
        let make = |d| format!("void f(int *p){{ {kind} {{int *p;}} {d}; int k=sizeof(*p++); }}");
        update(Language::C, &make("u"), "p++", true);
        update(Language::C, &make(""), "p++", false);
    }
}

#[test]
fn xread_s4b_r2_nested_anonymous_union() {
    aggregate("union {struct {A p;};};", "union Named {struct {A p;};};");
    aggregate("static union {A p;};", "static union {A p;} u;");
    let c = |object| {
        format!("void f(int *p){{union {{struct {{int *p;}};}} {object}; int k=sizeof(*p++);}}")
    };
    update(Language::C, &c("u"), "p++", true);
    update(Language::C, &c(""), "p++", false);
}

#[test]
fn xread_s4b_r2_anonymous_union_directive() {
    aggregate(
        "union {\n#include \"members.h\"\n};",
        "union Named {\n#include \"members.h\"\n};",
    );
    let c = |open, close| {
        format!("void f(int *p){{{open} union {{\n#include \"members.h\"\n}}; {close} int k=sizeof(*p++);}}")
    };
    update(Language::C, &c("{", "}"), "p++", true);
    update(Language::C, &c("", ""), "p++", false);
}

#[test]
fn xread_s4b_r2_joined_binder_name() {
    for lang in BOTH {
        let make = |separator| {
            format!("void f(int n,int (*q)[n],int *constp){{{{int (*const{separator}p)[n]=q; int k=sizeof(*constp++);}}}}")
        };
        update(lang, &make(" "), "constp++", true);
        update(lang, &make("\\\n"), "constp++", false);
    }
}

#[test]
fn xread_s4b_r2_joined_type() {
    for lang in BOTH {
        let make = |sep| {
            format!("struct S{{int x;}}; void f(int n){{typedef int structS[n];\nstruct{sep}S *p; int k=sizeof(*p++);}}")
        };
        update(lang, &make(" "), "p++", true);
        update(lang, &make("\\\n"), "p++", false);
    }
}

#[test]
fn xread_s4b_r2_splice_enters_binder_line() {
    for lang in BOTH {
        let prefix = |s| format!("void f(){{\n/* {s} */ int *p;\nint k=sizeof(*p++);}}");
        update(lang, &prefix("ordinary"), "p++", true);
        update(lang, &prefix("??!"), "p++", false);
        for join in ["\\ ", "\\\t", "??/"] {
            let make = |suffix| {
                format!("void f(int n,int (*p)[n]){{{{\n// discarded {suffix}\r\nint *p;\nint k=sizeof(*p++);}}}}")
            };
            update(lang, &make(""), "p++", true);
            update(lang, &make(join), "p++", false);
        }
    }
}

#[test]
fn xread_s4b_r2_spliced_tag_definition() {
    for lang in BOTH {
        let make = |suffix| {
            format!("typedef long A; struct S{{A wide;}}; void f(){{\n// discarded {suffix}\nstruct S{{int small;}};\nstruct S *p; int k=sizeof(*p++);}}")
        };
        update(lang, &make(""), "p++", true);
        update(lang, &make("??/"), "p++", false);
    }
}

#[test]
fn xread_s4b_r2_operand_and_literal_boundaries() {
    for lang in BOTH {
        let make = |tail| {
            format!("#define UNUSED a \\\n+ b\nconst char *g=\"a\\\nb\";\nvoid f(int *p){{char s[]=\"ab\"; int c='a'; int k=sizeof(*p++ /* {tail} */);}}")
        };
        update(lang, &make("clean"), "p++", true);
        for tail in [
            "\\\n", "\\ \n", "??=", "??/", "??'", "??(", "??)", "??!", "??<", "??>", "??-",
        ] {
            update(lang, &make(tail), "p++", false);
        }
        // Round 3: a splice anywhere in the owner, a literal included,
        // refuses (owner-level belt); one outside the owner does not.
        for splice in ["\\\n", "\\ \n", "\\\r\n"] {
            let inside = format!("void f(int *p){{char s[]=\"a{splice}b\"; int k=sizeof(*p++);}}");
            update(lang, &inside, "p++", false);
            let outside =
                format!("const char *g=\"a{splice}b\";\nvoid f(int *p){{int k=sizeof(*p++);}}");
            update(lang, &outside, "p++", true);
        }
        update(
            lang,
            "void f(){int c='a\\\n'; int *p; int k=sizeof(*p++);}",
            "p++",
            false,
        );
        update(
            lang,
            "void f(){int c='a'; int *p; int k=sizeof(*p++);}",
            "p++",
            true,
        );
    }
}

#[test]
fn xread_s4b_r2_parameter_list_under_operator() {
    for lang in BOTH {
        for (kind, outer, inner) in [
            ("struct", "int x;", "Alias x;"),
            ("union", "int x;", "Alias x;"),
            ("enum", "outer_item", "inner_item"),
        ] {
            for word in ["__typeof__", "typeof", "typeof_unqual"] {
                for op in ["sizeof", "alignof", "_Alignof", "__alignof", "__alignof__"] {
                    let make = |decl| {
                        format!("typedef long Alias; {kind} S{{{outer}}}; void f(){{{decl} {kind} S *p; int k=sizeof(*p++);}}")
                    };
                    let inner = format!("{kind} S{{{inner}}}");
                    // For C++ these nested definitions are grammar controls.
                    let fixed = if lang == Language::C {
                        format!("void proto({inner} x);")
                    } else {
                        "void proto(int x);".to_string()
                    };
                    update(lang, &make(fixed), "p++", true);
                    update(
                        lang,
                        &make(format!("{word}({op}({inner})) v;")),
                        "p++",
                        false,
                    );
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Origin {
    Absent,
    Retained,
    Removed,
}

fn statement_origin(lang: Language, source: &str, marker: &str, expected: Origin) {
    let file = ParsedFile::parse("probe", source, lang).unwrap();
    let owner = file.tree.root_node();
    let census = CMacroCensus::of_file(&file);
    let lines = (1..=source.lines().count()).collect();
    let start = source.rfind(marker).unwrap();
    let name = marker.strip_suffix("++").unwrap();
    let span = PathSpan {
        path: AccessPath::simple(name),
        start_byte: start,
        end_byte: start + name.len(),
        line: source[..start].bytes().filter(|&b| b == b'\n').count() + 1,
    };
    let dispatch = match lang {
        Language::C => DefSiteDispatch::C,
        Language::Cpp => DefSiteDispatch::Cpp,
        _ => unreachable!(),
    };
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let request = Request {
            file: &file,
            owner,
            route,
            lines: &lines,
            census: &census,
        };
        let (_, raw) = legacy::collect(&request, dispatch, true);
        let obs = file.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
        let ids = |cs: &[AssignmentSpanContribution]| {
            cs.iter()
                .filter(|c| c.span == span)
                .map(|c| c.baseline_id.clone())
                .collect::<Vec<_>>()
        };
        let baseline = ids(&raw);
        assert_eq!(
            baseline.is_empty(),
            matches!(expected, Origin::Absent),
            "{route:?} {source}"
        );
        let removed = matches!(expected, Origin::Removed);
        // Also exercise the lookup decision on the original bare statement,
        // whose postfix update has no historical assignment target.
        assert_eq!(
            rule(&request, &span, &mut BTreeMap::new()),
            removed.then_some("fixed-evaluation"),
            "{route:?} {source}"
        );
        let (selected, other) = if removed {
            (&obs.removed, &obs.emitted)
        } else {
            (&obs.emitted, &obs.removed)
        };
        assert_eq!(ids(selected), baseline, "{route:?} {source}");
        assert!(ids(other).is_empty(), "{route:?} {source}");
        for c in selected.iter().filter(|c| c.span == span) {
            if removed {
                assert_eq!(c.rule_id, "fixed-evaluation", "{route:?} {source}");
            } else {
                assert_eq!(c.disposition, "unresolved-evaluation", "{route:?} {source}");
            }
        }
    }
}

fn statement_pair(
    lang: Language,
    make: impl Fn(&str) -> String,
    stmt: &str,
    fixed: &str,
    marker: &str,
) {
    // Legacy declaration discovery walks this initializer and supplies an
    // exact origin for both forms, including the expression-statement parse.
    let capture = |s| make(&format!("int capture = ({{ {s} 0; }});"));
    statement_origin(lang, &capture(stmt), marker, Origin::Retained);
    statement_origin(lang, &capture(fixed), marker, Origin::Removed);
    statement_origin(lang, &make(stmt), marker, Origin::Absent);
    statement_origin(lang, &make(fixed), marker, Origin::Removed);
}

fn own_declaration(stmt: &str) {
    for lang in BOTH {
        let make =
            |s: &str| format!("int *p; void f(int n,int (*vp)[n]){{typedef int V[n];{{ {s} }}}}");
        statement_pair(lang, make, stmt, "int *p; int k=sizeof(*p++);", "p++");
    }
}

#[test]
fn xread_s4b_r2_same_statement_comma() {
    own_declaration("V (*p), *q = (p=vp, (V *)(unsigned long)sizeof(*p++));");
}

#[test]
fn xread_s4b_r2_same_statement_assignment() {
    own_declaration("V (*p) = (V *)(unsigned long)sizeof(*p++);");
}

#[test]
fn xread_s4b_r2_same_statement_binary() {
    own_declaration("__typeof__(*vp) *p = (void *)(unsigned long)sizeof(*p++);");
}

#[test]
fn xread_s4b_r2_same_statement_cpp_conversion() {
    let make = |stmt: &str| {
        format!("#include <typeinfo>\nstruct P{{virtual ~P();}}; struct T{{T(); T(const std::type_info&); P& operator++(int);}};void f(int o){{{{{stmt}}}}}")
    };
    statement_pair(
        Language::Cpp,
        make,
        "T(o), v=typeid(o++);",
        "int x=1; const auto &v=typeid(o++);",
        "o++",
    );
    // The statement declares x; the later spelling of o is outside the prefix.
    statement_origin(
        Language::Cpp,
        &make("int capture = ({ T(x), v=typeid(o++), w=typeid(o); 0; });"),
        "o++",
        Origin::Removed,
    );
}

// Round-3 review specimens (astra findings 1-3). Each hazard changes the
// compiler's tokens where the tree does not see it; the twin without the
// hazard still removes.
#[test]
fn xread_s4b_r3_owner_phase_belt() {
    for lang in BOTH {
        // A doubled backslash before a newline moves the literal's closing quote.
        let quote = |s: &str| {
            format!("int f(int n,int (*p)[n]){{\n {{\nconst char *s=\"a{s}; int *p; // \";\nint k=sizeof(*p++); return k;\n}}}}\n")
        };
        update(lang, &quote("\\\\\n\""), "p++", false);
        update(lang, &quote("\""), "p++", true);
        // A splice joins `/` and `*` into a comment opener.
        let comment = |join: &str| {
            format!("int probe(int n,int (*p)[n]) {{\n {{\n  int a = 4 /{join}* (&n);\n  int *p;\n  // */ ;\n  int k=sizeof(*p++);\n  return k;\n }}\n}}\n")
        };
        update(lang, &comment("\\\n"), "p++", false);
        update(lang, &comment("\n"), "p++", true);
    }
    // Continued line comments hide the operator keywords of a recovered alignof.
    let recovered = |mark: &str| {
        format!("int f(int n) {{\n  int k =\n  // first {mark}\n  _Alignof\n  (\n  // second {mark}\n  __typeof__\n  (\n  n++\n  ));\n  return n;\n}}\n")
    };
    update(Language::C, &recovered("??/"), "n++", false);
    update(Language::C, &recovered("\\ "), "n++", false);
    update(Language::C, &recovered("plain"), "n++", true);
}

#[test]
fn xread_s7_block_lookup_isolation() {
    let prefix = "struct S{int v;}; int f(int x)";
    for (body, marker, name, tag) in [
        ("return sizeof(x++);", "x++", "x", false),
        ("struct S *p; return sizeof(*p++);", "p++", "S", true),
    ] {
        for (text, found) in [
            (format!("{prefix}{{ {body} }}"), true),
            (format!("{prefix}{{ return [&]{{ {body} }}(); }}"), false),
        ] {
            let file = ParsedFile::parse("lookup.cpp", &text, Language::Cpp).unwrap();
            let owner = file.tree.root_node();
            let req = Request {
                file: &file,
                owner,
                lines: &BTreeSet::from([1]),
                route: AssignmentSpanRoute::Query,
                census: &CMacroCensus::of_file(&file),
            };
            let start = text.find(marker).unwrap();
            let at = owner.descendant_for_byte_range(start, start + 1).unwrap();
            assert_eq!(
                types::visible(&req, at, name, tag).is_some(),
                found,
                "{text}"
            );
        }
    }
}
