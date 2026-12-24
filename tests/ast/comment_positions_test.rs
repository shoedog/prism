use crate::common::*;
use petgraph::visit::EdgeRef;
use prism::cpg::{CodePropertyGraph, CpgNode};

// Separate argument and parameter comments so a failure on either side is visible.
const COMMENT_POSITION_CASES: &[(Language, &str, &str)] = &[
    (Language::Python, "comments.py", "def f({P}):\n    return a + b\ndef caller(x, y):\n    return f({A})\n"),
    (Language::Go, "comments.go", "package p\nfunc f({P}) int { return a + b }\nfunc caller(x, y int) int { return f({A}) }\n"),
    (Language::C, "comments.c", "int f({P}) { return a + b; }\nint caller(int x, int y) { return f({A}); }\n"),
    (Language::Cpp, "comments.cpp", "int f({P}) { return a + b; }\nint caller(int x, int y) { return f({A}); }\n"),
    (Language::Rust, "comments.rs", "fn f({P}) -> i32 { a + b }\nfn caller(x: i32, y: i32) -> i32 { f({A}) }\n"),
    (Language::Lua, "comments.lua", "local function f({P}) return a + b end\nlocal function caller(x, y) return f({A}) end\n"),
];

fn commented_positions(first: &str, second: &str, comment: &str, position: usize) -> String {
    match position {
        0 => format!("{comment}{first}, {second}"),
        1 => format!("{first}, {comment}{second}"),
        2 => format!("{first}, {second}{comment}"),
        _ => unreachable!(),
    }
}

fn comment_position_styles(language: Language) -> &'static [&'static str] {
    match language {
        Language::Python => &["\n    # note\n"],
        Language::Lua => &["\n    -- note\n", " --[[ note ]] "],
        Language::Terraform => &["\n    # note\n", "\n    // note\n", " /* note */ "],
        _ => &["\n    // note\n", " /* note */ "],
    }
}

fn check_comment_positions(
    language: Language,
    path: &str,
    template: &str,
    position: usize,
    comment: &str,
    comment_parameters: bool,
) {
    let (first, second) = match language {
        Language::Go => ("a int", "b int"),
        Language::C | Language::Cpp => ("int a", "int b"),
        Language::Rust => ("a: i32", "b: i32"),
        _ => ("a", "b"),
    };
    let go_second = format!("{second},");
    let go_arg = "y,";
    let needs_comma = language == Language::Go && position == 2 && comment.starts_with('\n');
    let parameters = if comment_parameters {
        commented_positions(
            first,
            if needs_comma { &go_second } else { second },
            comment,
            position,
        )
    } else {
        format!("{first}, {second}")
    };
    let arguments = if comment_parameters {
        "x, y".to_string()
    } else {
        commented_positions(
            "x",
            if needs_comma { go_arg } else { "y" },
            comment,
            position,
        )
    };
    let source = template
        .replace("{P}", &parameters)
        .replace("{A}", &arguments);
    let parsed = ParsedFile::parse(path, &source, language).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    let callee = parsed.find_function_by_name("f").unwrap();
    let caller = parsed.find_function_by_name("caller").unwrap();
    let call_byte = source.rfind("f(").unwrap();
    let call_line = source[..call_byte].lines().count();
    let callee_line = callee.start_position().row + 1;
    assert_eq!(
        parsed.function_parameter_slots(&callee).as_deref(),
        Some(["a".to_string(), "b".to_string()].as_slice()),
        "{source}"
    );
    assert_eq!(
        parsed.call_argument_texts_at(call_byte, "f"),
        ["x", "y"],
        "{source}"
    );
    assert_eq!(
        parsed.call_argument_texts(call_line, "f"),
        ["x", "y"],
        "{source}"
    );
    assert_eq!(
        parsed.call_argument_text_at(call_line, "f", 0).as_deref(),
        Some("x"),
        "{source}"
    );
    assert_eq!(
        parsed.call_argument_text_at(call_line, "f", 1).as_deref(),
        Some("y"),
        "{source}"
    );
    assert_eq!(
        parsed.call_argument_text_at(call_line, "f", 2),
        None,
        "{source}"
    );

    let (sites, _) = parsed.function_calls_with_qualifier_and_spans_on_lines(
        &caller,
        &BTreeSet::from([call_line]),
        &BTreeSet::new(),
    );
    assert_eq!(
        sites.iter().map(|site| site.arg_count).collect::<Vec<_>>(),
        [Some(2)],
        "{source}"
    );

    let cpg = CodePropertyGraph::build(&BTreeMap::from([(path.to_string(), parsed)]));
    // Multiline calls can place either read on a later line than the call itself.
    for (argument, expected) in [("x", "a"), ("y", "b")] {
        let mut targets = BTreeSet::new();
        for edge in cpg
            .graph
            .edge_references()
            .filter(|edge| edge.weight().is_data_flow())
        {
            if let (
                CpgNode::Variable {
                    function: caller,
                    path: from,
                    ..
                },
                CpgNode::Variable {
                    function: callee,
                    path: to,
                    line,
                    ..
                },
            ) = (&cpg.graph[edge.source()], &cpg.graph[edge.target()])
            {
                if caller == "caller"
                    && callee == "f"
                    && from.base == argument
                    && *line == callee_line
                {
                    targets.insert(to.base.as_str());
                }
            }
        }
        assert_eq!(targets, BTreeSet::from([expected]), "{source}");
    }
}

macro_rules! comment_position_tests {
    ($args:ident, $params:ident, $lang:ident) => {
        #[test]
        fn $args() {
            check_language_comment_positions(Language::$lang, false);
        }
        #[test]
        fn $params() {
            check_language_comment_positions(Language::$lang, true);
        }
    };
}

fn check_language_comment_positions(language: Language, parameters: bool) {
    let (_, path, source) = COMMENT_POSITION_CASES
        .iter()
        .find(|row| row.0 == language)
        .unwrap();
    for comment in comment_position_styles(language) {
        for position in 0..3 {
            check_comment_positions(language, path, source, position, comment, parameters);
        }
    }
}

comment_position_tests!(
    comment_positions_python_args,
    comment_positions_python_params,
    Python
);
comment_position_tests!(comment_positions_go_args, comment_positions_go_params, Go);
comment_position_tests!(comment_positions_c_args, comment_positions_c_params, C);
comment_position_tests!(
    comment_positions_cpp_args,
    comment_positions_cpp_params,
    Cpp
);
comment_position_tests!(
    comment_positions_rust_args,
    comment_positions_rust_params,
    Rust
);
comment_position_tests!(
    comment_positions_lua_args,
    comment_positions_lua_params,
    Lua
);

#[test]
fn comment_positions_java_and_terraform_argument_lists() {
    for (lang, template) in [
        (Language::Java, "class C { static int f(int a, int b) { return a + b; } static int caller(int x, int y) { return f({A}); } }"),
        (Language::Terraform, "locals { result = f({A}) }"),
    ] {
        for comment in comment_position_styles(lang) {
            for position in 0..3 {
                let source = template.replace("{A}", &commented_positions("x", "y", comment, position));
                let parsed = ParsedFile::parse("test", &source, lang).unwrap();
                assert!(!parsed.tree.root_node().has_error(), "{source}");
                assert_eq!(parsed.call_argument_texts_at(source.rfind("f(").unwrap(), "f"), ["x", "y"], "{source}");
            }
        }
    }
}

#[test]
fn comment_positions_java_parameter_declarations() {
    for comment in comment_position_styles(Language::Java) {
        for position in 0..3 {
            let params = commented_positions("int a", "int b", comment, position);
            let source = format!("class C {{ static int f({params}) {{ return a + b; }} }}");
            let parsed = ParsedFile::parse("test.java", &source, Language::Java).unwrap();
            assert!(!parsed.tree.root_node().has_error(), "{source}");
            let function = parsed.find_function_by_name("f").unwrap();
            let params = function.child_by_field_name("parameters").unwrap();
            let declarations: Vec<_> = params
                .named_children(&mut params.walk())
                .filter_map(|parameter| parameter.child_by_field_name("name"))
                .map(|name| parsed.node_text(&name))
                .collect();
            assert_eq!(declarations, ["a", "b"], "{source}");
            assert_eq!(parsed.function_parameter_slots(&function), None);
        }
    }
}

#[test]
fn comment_positions_bash_commands_have_argument_fields_and_no_formal_list() {
    // An unquoted # ends the physical line. A command can span a separate
    // comment line inside a command substitution, but the comment and command
    // are siblings. Positional shell parameters are implicit.
    let source = "f() { echo \"$1\" \"$2\"; }\nvalue=$(\n  # before\n  f x y # after\n)\n";
    let parsed = ParsedFile::parse("test.sh", source, Language::Bash).unwrap();
    let root = parsed.tree.root_node();
    assert!(!root.has_error(), "{source}");
    let function = parsed.find_function_by_name("f").unwrap();
    assert_eq!(parsed.function_parameter_slots(&function), None);
    let byte = source.find("f x").unwrap();
    let command = root
        .descendant_for_byte_range(byte, byte + "f x y".len())
        .unwrap();
    assert_eq!(command.kind(), "command");
    let args: Vec<_> = command
        .children_by_field_name("argument", &mut command.walk())
        .map(|arg| parsed.node_text(&arg))
        .collect();
    assert_eq!(args, ["x", "y"]);
}

fn check_js_formal_comments(language: Language, path: &str) {
    let template = "function f({P}) { return a + b; }\nfunction caller(x, y) { return f({A}); }";
    for comment in ["\n// line\n", " /* block */ ", " /** doc */ "] {
        for position in 0..3 {
            check_comment_positions(language, path, template, position, comment, true);
        }
    }
}

fn check_js_special_formals(language: Language, path: &str, rest: bool) {
    let second = if language == Language::JavaScript {
        "b"
    } else {
        "b: number"
    };
    let template = "function f({P}) { return a + b; }\nfunction caller(x, y) { return f({A}); }";
    let (params, expected_slots) = if rest {
        let annotation = if language == Language::JavaScript {
            ""
        } else {
            ": number[]"
        };
        (
            format!("/** first */ a, /* rest */ ...b{annotation} /* end */"),
            vec!["a"],
        )
    } else {
        (
            format!("/* first */ a = 0, /** next */ {second}"),
            vec!["a", "b"],
        )
    };
    let source = template.replace("{P}", &params).replace("{A}", "x, y");
    let parsed = ParsedFile::parse(path, &source, language).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    let callee = parsed.find_function_by_name("f").unwrap();
    let slots = parsed.function_parameter_slots(&callee);
    let cpg = CodePropertyGraph::build(&BTreeMap::from([(path.to_string(), parsed)]));
    let actual: BTreeSet<_> = cpg
        .graph
        .edge_references()
        .filter(|edge| edge.weight().is_data_flow())
        .filter_map(
            |edge| match (&cpg.graph[edge.source()], &cpg.graph[edge.target()]) {
                (
                    CpgNode::Variable {
                        function: caller,
                        path: from,
                        ..
                    },
                    CpgNode::Variable {
                        function: callee,
                        path: to,
                        line: 1,
                        ..
                    },
                ) if caller == "caller" && callee == "f" => {
                    Some((from.base.as_str(), to.base.as_str()))
                }
                _ => None,
            },
        )
        .collect();
    assert_eq!(actual, BTreeSet::from([("x", "a"), ("y", "b")]), "{source}");
    assert_eq!(slots.unwrap(), expected_slots, "{source}");
}

#[test]
fn comment_round1_javascript_formals() {
    check_js_formal_comments(Language::JavaScript, "comments.js");
}

#[test]
fn comment_round1_typescript_formals() {
    check_js_formal_comments(Language::TypeScript, "comments.ts");
}

#[test]
fn comment_round1_tsx_formals() {
    check_js_formal_comments(Language::Tsx, "comments.tsx");
}

#[test]
fn comment_round1_javascript_defaults() {
    check_js_special_formals(Language::JavaScript, "comments.js", false);
}

#[test]
fn comment_round1_typescript_defaults() {
    check_js_special_formals(Language::TypeScript, "comments.ts", false);
}

#[test]
fn comment_round1_javascript_rest() {
    check_js_special_formals(Language::JavaScript, "comments.js", true);
}

#[test]
fn comment_round1_typescript_rest() {
    check_js_special_formals(Language::TypeScript, "comments.ts", true);
}

#[test]
fn comment_round1_formal_prefix_callable_shapes() {
    let cases = [
        (
            Language::JavaScript,
            "const f = (/* c */ a, {x}, b) => a;",
            "arrow_function",
            vec!["a"],
        ),
        (
            Language::JavaScript,
            "use(function (/* c */ a, b) { return a; });",
            "function_expression",
            vec!["a", "b"],
        ),
        (
            Language::TypeScript,
            "class C { m(/* c */ this: C, /** c */ a: number, b?: number) {} }",
            "method_definition",
            vec!["a", "b"],
        ),
        (
            Language::TypeScript,
            "class C { constructor(/* c */ a: number, b?: number) {} }",
            "method_definition",
            vec!["a", "b"],
        ),
    ];
    let mut failures = Vec::new();
    for (language, source, kind, expected) in cases {
        let parsed = ParsedFile::parse("formals", source, language).unwrap();
        assert!(!parsed.tree.root_node().has_error(), "{source}");
        let function = parsed
            .all_functions()
            .into_iter()
            .find(|node| node.kind() == kind)
            .unwrap();
        let actual = parsed.function_parameter_slots(&function).unwrap();
        if actual != expected {
            failures.push(format!("{source}: expected {expected:?}, got {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
