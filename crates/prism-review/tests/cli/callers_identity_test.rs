use prism::ast::ParsedFile;
use prism::cpg::CpgContext;
use prism::diff::{DiffInfo, DiffInput, ModifyType};
use prism::languages::Language;
use prism::type_db::{RecordInfo, RecordKind, TypeDatabase};
use prism_review::output::to_callers_output;
use serde_json::{json, Value};

fn callers(sources: &[(&str, &str)], changes: &[(&str, &[usize])], depth: usize) -> Value {
    callers_with_types(sources, changes, depth, None)
}

fn callers_with_types(
    sources: &[(&str, &str)],
    changes: &[(&str, &[usize])],
    depth: usize,
    types: Option<&TypeDatabase>,
) -> Value {
    let files = sources
        .iter()
        .map(|&(path, source)| {
            (
                path.to_owned(),
                ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap(),
            )
        })
        .collect();
    let diff = DiffInput {
        files: changes
            .iter()
            .map(|&(file, lines)| DiffInfo {
                file_path: file.to_owned(),
                modify_type: ModifyType::Modified,
                diff_lines: lines.iter().copied().collect(),
            })
            .collect(),
    };
    serde_json::to_value(to_callers_output(
        &CpgContext::build(&files, types),
        &diff,
        depth,
    ))
    .unwrap()
}

#[test]
fn go_shadow_is_distinguished_from_calls_to_serve() {
    let out = callers(
        &[
            ("lib.go", "package p\n\nfunc serve() error { return nil }\n"),
            (
                "use.go",
                "package p\n\nfunc hook() { serve() }\nfunc h0() { serve() }; func h1() { panic(\"elsewhere\") }\nfunc shadow(serve func()) { serve() }\n",
            ),
        ],
        &[("lib.go", &[3]), ("use.go", &[2])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([
            {"name": "hook", "file": "use.go", "call_line": 3, "depth": 1},
            {"name": "h0", "file": "use.go", "call_line": 4, "depth": 1},
            {"name": "shadow", "file": "use.go", "call_line": 5, "depth": 1, "match": "name"}
        ])
    );
}

#[test]
fn go_methods_keep_separate_touched_and_visited_identities() {
    let out = callers(
        &[(
            "run.go",
            "package p\ntype Server struct{}; func (Server) Run() {}\ntype Worker struct{}; func (Worker) Run() {}\nfunc start() { w := Worker{}; w.Run() }\nfunc (Server) Launch() { start() }\nfunc (Worker) Launch() { start() }\n",
        )],
        &[("run.go", &[2, 3])],
        2,
    );
    assert_eq!(
        out["callers"],
        json!([
            {"function": "Run", "file": "run.go", "line_range": [2, 2], "callers": [
                {"name": "start", "file": "run.go", "call_line": 4, "depth": 1, "match": "name"},
                {"name": "Launch", "file": "run.go", "call_line": 5, "depth": 2, "match": "name"},
                {"name": "Launch", "file": "run.go", "call_line": 6, "depth": 2, "match": "name"}
            ]},
            {"function": "Run", "file": "run.go", "line_range": [3, 3], "callers": [
                {"name": "start", "file": "run.go", "call_line": 4, "depth": 1},
                {"name": "Launch", "file": "run.go", "call_line": 5, "depth": 2},
                {"name": "Launch", "file": "run.go", "call_line": 6, "depth": 2}
            ]}
        ])
    );
}

#[test]
fn js_unknown_receiver_is_a_name_match_and_a_resolved_site_wins() {
    // Four candidate owners exceed the resolver's fanout cap for an unknown receiver.
    let out = callers(
        &[(
            "run.js",
            concat!(
                "class Worker { run() {} }\nclass Server { run() {} }\n",
                "class Other { run() {} }\nclass Spare { run() {} }\n",
                "function unknown(obj) { obj.run(); }\nfunction top() { unknown({}); }\n",
                "function mixed(obj) {\n  obj.run();\n  const w = new Worker();\n  w.run();\n}\n",
            ),
        )],
        &[("run.js", &[1])],
        2,
    );
    let rows = out["callers"][0]["callers"].as_array().unwrap();
    for expected in [
        json!({"name": "unknown", "file": "run.js", "call_line": 5, "depth": 1, "match": "name"}),
        json!({"name": "mixed", "file": "run.js", "call_line": 10, "depth": 1}),
        json!({"name": "top", "file": "run.js", "call_line": 6, "depth": 2, "match": "name"}),
    ] {
        assert!(rows.contains(&expected), "missing {expected} in {out}");
    }
    assert_eq!(rows.len(), 3, "{out}");
}

#[test]
fn js_unknown_receiver_with_candidate_targets_keeps_both_callers() {
    let out = callers(
        &[(
            "run.js",
            "class Worker { run() {} }\nclass Server { run() {} }\nfunction unknown(obj) { obj.run(); }\n",
        )],
        &[("run.js", &[1, 2])],
        1,
    );
    let entries = out["callers"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{out}");
    for entry in entries {
        assert_eq!(
            entry["callers"],
            json!([
                {"name": "unknown", "file": "run.js", "call_line": 3, "depth": 1}
            ])
        );
    }
}

#[test]
fn python_decorated_definition_and_body_share_the_resolved_identity() {
    let out = callers(
        &[(
            "app.py",
            "@decorator\ndef target():\n    pass\n\ndef caller():\n    target()\n",
        )],
        &[("app.py", &[3])],
        1,
    );
    assert_eq!(
        out["callers"],
        json!([
            {"function": "target", "file": "app.py", "line_range": [1, 3], "callers": [
                {"name": "caller", "file": "app.py", "call_line": 6, "depth": 1}
            ]}
        ])
    );
}

#[test]
fn glib_registrations_keep_their_synthetic_caller() {
    let out = callers(
        &[("callback.c", "void hook() {}\nvoid setup() {\n    g_signal_connect(bus, sig, G_CALLBACK(hook), 0);\n    g_signal_connect(bus, sig2, G_CALLBACK(hook), 0);\n}\n")],
        &[("callback.c", &[1])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([
            {"name": "g_signal_connect", "file": "callback.c", "call_line": 3, "depth": 1,
                "trust": "untrusted_ipc", "caller_type": "dbus_callback"}
        ])
    );
}

#[test]
fn resolved_path_wins_over_a_shorter_name_match() {
    let out = callers(
        &[(
            "run.js",
            "function run() {}\nfunction middle() { run(); }\nfunction top(run) {\n  run();\n  middle();\n}\nfunction above() { top(); }\n",
        )],
        &[("run.js", &[1])],
        3,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([
            {"name": "middle", "file": "run.js", "call_line": 2, "depth": 1},
            {"name": "top", "file": "run.js", "call_line": 5, "depth": 2},
            {"name": "above", "file": "run.js", "call_line": 7, "depth": 3}
        ])
    );
}

fn name_match(name: &str, file: &str, call_line: usize) -> Value {
    json!({"name": name, "file": file, "call_line": call_line, "depth": 1, "match": "name"})
}

#[test]
fn fold_js_override_keeps_base_caller() {
    let out = callers(
        &[("a.js", "class Base {\n  run() { return 7; }\n  caller() { return this.run(); }\n}\nclass Child extends Base {\n  run() { return 8; }\n}\nconsole.log(new Child().caller());\n")],
        &[("a.js", &[6])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "a.js", 3)])
    );
}

#[test]
fn fold_ts_override_keeps_base_caller() {
    let out = callers(
        &[("a.ts", "class Base {\n  run() { return 7; }\n  caller() { return this.run(); }\n}\nclass Child extends Base {\n  run() { return 8; }\n}\nconsole.log(new Child().caller());\n")],
        &[("a.ts", &[6])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "a.ts", 3)])
    );
}

#[test]
fn fold_py_override_keeps_base_caller() {
    let out = callers(
        &[("a.py", "class Base:\n    def run(self): return 7\n    def caller(self): return self.run()\nclass Child(Base):\n    def run(self): return 8\nprint(Child().caller())\n")],
        &[("a.py", &[5])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "a.py", 3)])
    );
}

#[test]
fn fold_java_override_keeps_implicit_receiver_caller() {
    let out = callers(
        &[("Main.java", "class Base {\n    int run() { return 7; }\n    int caller() { return run(); }\n}\nclass Child extends Base {\n    int run() { return 8; }\n}\nclass Main { public static void main(String[] a) { System.out.println(new Child().caller()); } }\n")],
        &[("Main.java", &[6])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "Main.java", 3)])
    );
}

#[test]
fn fold_js_super_in_another_file_is_a_caller() {
    let out = callers(
        &[
            ("base.js", "export class Base {\n  save(x) { return x; }\n}\n"),
            ("child.js", "import { Base } from './base.js';\nclass Child extends Base {\n  save(x) { return super.save(x); }\n}\n"),
        ],
        &[("base.js", &[2])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([{"name": "save", "file": "child.js", "call_line": 3, "depth": 1}])
    );
}

#[test]
fn a_super_constructor_call_is_a_caller_of_its_own_target_only() {
    let base = "export class A {\n  constructor() {}\n}\nexport class B {\n  constructor() {}\n}\n";
    let job = |name: &str| {
        format!(
            "import {{ {name} }} from './base';\nclass Job extends {name} {{\n  constructor() {{\n    super();\n  }}\n}}\n"
        )
    };
    let out = callers(
        &[
            ("base.ts", base),
            ("ua.ts", &job("A")),
            ("ub.ts", &job("B")),
        ],
        &[("base.ts", &[2, 5])],
        1,
    );
    for (i, file) in ["ua.ts", "ub.ts"].into_iter().enumerate() {
        assert_eq!(
            out["callers"][i]["callers"],
            json!([{"name": "constructor", "file": file, "call_line": 4, "depth": 1}])
        );
    }
}

#[test]
fn fold_java_super_in_another_file_is_a_caller() {
    let out = callers(
        &[
            (
                "Base.java",
                "class Base {\n  int save(int x) { return x; }\n}\n",
            ),
            (
                "Child.java",
                "class Child extends Base {\n  int save(int x) { return super.save(x); }\n}\n",
            ),
        ],
        &[("Base.java", &[2])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([{"name": "save", "file": "Child.java", "call_line": 2, "depth": 1}])
    );
}

#[test]
fn fold_go_call_to_a_local_function_marks_the_other_package() {
    let out = callers(
        &[
            ("lib/lib.go", "package lib\nfunc Run() {}\n"),
            (
                "use.go",
                "package main\nfunc Run() {}\nfunc caller() { Run() }\n",
            ),
        ],
        &[("lib/lib.go", &[2]), ("use.go", &[2])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "use.go", 3)])
    );
    assert_eq!(
        out["callers"][1]["callers"],
        json!([
            {"name": "caller", "file": "use.go", "call_line": 3, "depth": 1}
        ])
    );
}

#[test]
fn fold_py_calls_resolved_elsewhere_are_marked() {
    let out = callers(
        &[
            ("lib.py", "def run(): pass\n"),
            ("changed.py", "def run(): pass\nclass Other:\n    def m(self): pass\n"),
            ("use.py", "from lib import run\nclass Base:\n    def m(self): pass\n    def caller(self): return self.m()\ndef plain(): return run()\n"),
        ],
        &[("changed.py", &[1, 3]), ("lib.py", &[1])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("plain", "use.py", 5)])
    );
    assert_eq!(
        out["callers"][1]["callers"],
        json!([name_match("caller", "use.py", 4)])
    );
    assert_eq!(
        out["callers"][2]["callers"],
        json!([
            {"name": "plain", "file": "use.py", "call_line": 5, "depth": 1}
        ])
    );
}

#[test]
fn fold_ts_calls_resolved_elsewhere_are_marked() {
    let out = callers(
        &[
            ("lib.ts", "export function run() {}\n"),
            ("changed.ts", "export function run() {}\nclass Other {\n  m() {}\n}\n"),
            ("use.ts", "import { run } from './lib';\nclass Base {\n  m() {}\n  caller() { this.m(); }\n}\nfunction plain() { run(); }\n"),
        ],
        &[("changed.ts", &[1, 3]), ("lib.ts", &[1])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("plain", "use.ts", 6)])
    );
    assert_eq!(
        out["callers"][1]["callers"],
        json!([name_match("caller", "use.ts", 4)])
    );
    assert_eq!(
        out["callers"][2]["callers"],
        json!([
            {"name": "plain", "file": "use.ts", "call_line": 6, "depth": 1}
        ])
    );
}

#[test]
fn fold_cpp_declaration_keeps_caller_of_other_overload() {
    let out = callers(
        &[
            ("lib.h", "int run(int);\n"),
            ("lib.cpp", "#include \"lib.h\"\nint run(int) { return 7; }\n"),
            ("a.cpp", "#include \"lib.h\"\nint run(double) { return 8; }\nint caller() { return run(1); }\nint main() { return caller() == 7 ? 0 : 1; }\n"),
        ],
        &[("lib.cpp", &[2]), ("a.cpp", &[1]), ("lib.h", &[1])],
        1,
    );
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "a.cpp", 3)])
    );
}

fn cpp_virtual_callers(caller: &str) -> Value {
    let mut types = TypeDatabase::default();
    for name in ["Base", "Child"] {
        types.records.insert(
            name.into(),
            RecordInfo {
                name: name.into(),
                kind: RecordKind::Struct,
                fields: vec![],
                bases: if name == "Child" {
                    vec!["Base".into()]
                } else {
                    vec![]
                },
                virtual_methods: [("Run".into(), "int()".into())].into(),
                size: None,
                file: "a.cpp".into(),
            },
        );
    }
    let source = format!("struct Base {{ virtual int Run() {{ return 7; }} }};\nstruct Child : Base {{ virtual int Run() override {{ return 8; }} }};\n{caller}");
    callers_with_types(&[("a.cpp", &source)], &[("a.cpp", &[2])], 1, Some(&types))
}

#[test]
fn fold_cpp_qualified_call_does_not_inherit_graph_confidence() {
    let out = cpp_virtual_callers("int caller(Child &c) { return c.Base::Run(); }\nint main() { Child c; return caller(c) == 7 ? 0 : 1; }\n");
    assert_eq!(out["callers"][0]["callers"], json!([]));
}

#[test]
fn fold_cpp_virtual_call_uses_site_line() {
    let out = cpp_virtual_callers("int caller(Base &c) {\n    c.Base::Run();\n    return c.Run();\n}\nint main() { Child c; return caller(c) == 8 ? 0 : 1; }\n");
    assert_eq!(
        out["callers"][0]["callers"],
        json!([name_match("caller", "a.cpp", 5)])
    );
}

#[test]
fn fold_cpp_template_header_and_body_are_one_entry() {
    let out = callers(
        &[("a.cpp", "template<class T>\nint run(T) { return 8; }\nint caller() { return run(1); }\nint main() { return caller() == 8 ? 0 : 1; }\n")],
        &[("a.cpp", &[1, 2])],
        1,
    );
    let entries = out["callers"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{out}");
    assert_eq!(entries[0]["line_range"], json!([2, 2]));
    assert_eq!(
        entries[0]["callers"],
        json!([
            {"name": "caller", "file": "a.cpp", "call_line": 3, "depth": 1}
        ])
    );
}

#[test]
fn fold_cpp_overloads_specializations_and_same_named_methods_stay_separate() {
    let out = callers(
        &[(
            "a.cpp",
            concat!(
                "template<class T>\nint run(T) { return 1; }\n",
                "template<>\nint run<double>(double) { return 2; }\n",
                "int run(int) { return 3; }\n",
                "struct First {\n  int run() { return 4; }\n};\n",
                "struct Second {\n  int run() { return 5; }\n};\n",
            ),
        )],
        &[("a.cpp", &[1, 2, 3, 4, 5, 7, 10])],
        1,
    );
    let ranges: Vec<_> = out["callers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| &entry["line_range"])
        .collect();
    assert_eq!(
        ranges,
        [
            &json!([2, 2]),
            &json!([4, 4]),
            &json!([5, 5]),
            &json!([7, 7]),
            &json!([10, 10])
        ],
        "{out}"
    );
}

/// Programs in which the call runs the changed function although Prism resolves it, as exact, to
/// another one. A target is no proof against a caller, so each stays, with the mark.
#[test]
fn fold_an_exact_target_elsewhere_drops_no_caller() {
    let programs: [(&[(&str, &str)], (&str, usize), Value); 6] = [
        // A generic type implements the interface.
        (
            &[("a.go", "package p\ntype Runner interface{ Run() }\ntype Plain struct{}\nfunc (Plain) Run() {}\ntype Box[T any] struct{}\nfunc (Box[T]) Run() {}\nfunc execute(r Runner) { r.Run() }\nfunc use() { execute(Box[int]{}) }\n")],
            ("a.go", 6),
            name_match("execute", "a.go", 7),
        ),
        // A conditional import.
        (
            &[
                ("fast.py", "def parse(x): return x\n"),
                ("app.py", "try:\n    from fast import parse\nexcept ImportError:\n    def parse(x): return x\ndef caller(x): return parse(x)\n"),
            ],
            ("fast.py", 1),
            name_match("caller", "app.py", 5),
        ),
        // A name that is written again.
        (
            &[
                ("fast.js", "export function run() {}\n"),
                ("app.js", "import * as fast from './fast.js';\nfunction run() {}\nrun = fast.run;\nfunction caller() { run(); }\n"),
            ],
            ("fast.js", 1),
            name_match("caller", "app.js", 4),
        ),
        // A static function of a header beside an external one.
        (
            &[
                ("common.h", "static inline void init(void) {}\n"),
                ("use.c", "#include \"common.h\"\nvoid driver(void) { init(); }\n"),
                ("other.c", "void init(void) {}\n"),
            ],
            ("common.h", 1),
            name_match("driver", "use.c", 2),
        ),
        // A weak definition that the linker replaces.
        (
            &[
                ("weak.c", "__attribute__((weak)) int run(void) { return 1; }\nint caller(void) { return run(); }\n"),
                ("strong.c", "int run(void) { return 2; }\n"),
            ],
            ("strong.c", 1),
            name_match("caller", "weak.c", 2),
        ),
        // A module file that one platform replaces.
        (
            &[
                ("src/lib.rs", "#[cfg_attr(target_os = \"macos\", path = \"mac.rs\")]\nmod implementation;\nuse implementation::run;\npub fn caller() { run() }\n"),
                ("src/implementation.rs", "pub fn run() {}\n"),
                ("src/mac.rs", "pub fn run() {}\n"),
            ],
            ("src/mac.rs", 1),
            name_match("caller", "src/lib.rs", 4),
        ),
    ];
    for (sources, (file, line), expected) in programs {
        let out = callers(sources, &[(file, &[line])], 1);
        assert_eq!(out["callers"][0]["callers"], json!([expected]), "{file}");
    }
}

/// Two functions with one name and one last line that are no template and its definition.
#[test]
fn fold_cpp_function_and_method_of_a_local_class_stay_separate() {
    let out = callers(
        &[(
            "a.cpp",
            "int run()\n{\n struct L { int\n  run() { return 1; } }; return L().run(); }\n",
        )],
        &[("a.cpp", &[1, 4])],
        1,
    );
    let ranges: Vec<_> = out["callers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["line_range"].clone())
        .collect();
    assert_eq!(ranges, [json!([1, 4]), json!([3, 4])]);
}

fn entries(out: &Value) -> Vec<(String, Value, usize)> {
    let entries = out["callers"].as_array().unwrap().iter();
    entries
        .map(|entry| {
            let resolved = entry["callers"].as_array().unwrap().iter();
            (
                entry["function"].as_str().unwrap().to_string(),
                entry["line_range"].clone(),
                resolved.filter(|row| row.get("match").is_none()).count(),
            )
        })
        .collect()
}

/// A diff knows only the line. With several functions on it, the one that the syntax tree gives
/// for the line is listed, with its own callers.
#[test]
fn fold_functions_that_share_a_line_keep_their_callers() {
    for (source, line, expected) in [
        (
            "function z() { return 1; } function a() { return 2; }\nfunction caller() { return z(); }\n",
            1,
            ("z", json!([1, 1])),
        ),
        (
            "function a() {\n  return 1;\n} function z() { return 2; }\nfunction caller() { return a(); }\n",
            2,
            ("a", json!([1, 3])),
        ),
        (
            "class A { run() { return 1; } } class B { run() {\n  return 2;\n} }\nfunction callA() { const a = new A(); return a.run(); }\n",
            1,
            ("run", json!([1, 1])),
        ),
    ] {
        let out = callers(&[("a.js", source)], &[("a.js", &[line])], 1);
        let (name, range) = expected;
        assert_eq!(entries(&out), [(name.to_string(), range, 1)], "{source}");
    }
}

#[test]
fn fold_cpp_template_is_one_entry_wherever_it_begins() {
    for (source, lines, expected) in [
        // After a comment, and in a namespace on the same line.
        (
            "/* doc */ template<class T>\nint run(T x) {\n  return x;\n}\nint caller() { return run(1); }\n",
            &[1, 3][..],
            vec![json!([2, 4])],
        ),
        (
            "namespace N { template<class T>\nint run(T x) {\n  return x;\n} }\nint caller() { return N::run(1); }\n",
            &[1, 3][..],
            vec![json!([2, 4])],
        ),
        // Two headers, and a friend.
        (
            "template<class T> struct Box { template<class U> int run(U); };\ntemplate<class T>\ntemplate<class U>\nint Box<T>::run(U x) {\n  return x;\n}\nint caller() { return Box<int>{}.run(7); }\n",
            &[2, 3, 4, 5][..],
            vec![json!([4, 6])],
        ),
        (
            "struct Box {\n  template<class U>\n  friend int run(Box, U x) {\n    return x;\n  }\n};\nint caller() { return run(Box{}, 1); }\n",
            &[2][..],
            vec![json!([3, 5])],
        ),
        // A method of a local class is a function of its own.
        (
            "template<class T>\nint run(T x) { struct Local {\n  int run() {\n    return 1; } }; return Local().run(); }\nint caller() { return run(1); }\n",
            &[1, 2, 4][..],
            vec![json!([2, 4]), json!([3, 4])],
        ),
    ] {
        let out = callers(&[("a.cpp", source)], &[("a.cpp", lines)], 1);
        let ranges: Vec<_> = entries(&out).into_iter().map(|entry| entry.1).collect();
        assert_eq!(ranges, expected, "{source}");
    }
}

/// A line in an anonymous function has no entry, and never that of a neighbour on the line.
#[test]
fn fold_a_line_in_an_anonymous_function_has_no_entry() {
    let owner = "function owner() {\n  return [1].map(x => {\n    return x;\n  }); } function sibling() { return 2; }\nfunction useSibling() { return sibling(); }\n";
    let top = "[1].map((x) => {\n\n  return x; }); function sibling() { return 2; }\nfunction useSibling() { return sibling(); }\n";
    for source in [owner, top] {
        let out = callers(&[("a.js", source)], &[("a.js", &[3])], 1);
        assert_eq!(entries(&out), [], "{source}");
    }
    // The function's own line has one.
    let out = callers(&[("a.js", owner)], &[("a.js", &[1, 3])], 1);
    assert_eq!(entries(&out), [("owner".into(), json!([1, 4]), 0)]);
}
