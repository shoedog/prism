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
            {"function": "Run", "file": "run.go", "line_range": [2, 2], "callers": []},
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
fn fold_js_super_in_another_file_keeps_caller() {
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
        json!([name_match("save", "child.js", 3)])
    );
}

#[test]
fn fold_java_super_in_another_file_keeps_caller() {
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
        json!([name_match("save", "Child.java", 2)])
    );
}

#[test]
fn fold_go_plain_call_to_a_local_function_excludes_other_package() {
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
    assert_eq!(out["callers"][0]["callers"], json!([]));
    assert_eq!(
        out["callers"][1]["callers"],
        json!([
            {"name": "caller", "file": "use.go", "call_line": 3, "depth": 1}
        ])
    );
}

#[test]
fn fold_py_import_excludes_other_function_but_self_call_keeps_other_method() {
    let out = callers(
        &[
            ("lib.py", "def run(): pass\n"),
            ("changed.py", "def run(): pass\nclass Other:\n    def m(self): pass\n"),
            ("use.py", "from lib import run\nclass Base:\n    def m(self): pass\n    def caller(self): return self.m()\ndef plain(): return run()\n"),
        ],
        &[("changed.py", &[1, 3]), ("lib.py", &[1])],
        1,
    );
    assert_eq!(out["callers"][0]["callers"], json!([]));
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
fn fold_ts_import_excludes_other_function_but_this_call_keeps_other_method() {
    let out = callers(
        &[
            ("lib.ts", "export function run() {}\n"),
            ("changed.ts", "export function run() {}\nclass Other {\n  m() {}\n}\n"),
            ("use.ts", "import { run } from './lib';\nclass Base {\n  m() {}\n  caller() { this.m(); }\n}\nfunction plain() { run(); }\n"),
        ],
        &[("changed.ts", &[1, 3]), ("lib.ts", &[1])],
        1,
    );
    assert_eq!(out["callers"][0]["callers"], json!([]));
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
fn fold_cpp_template_wrapper_and_body_share_wider_range() {
    let out = callers(
        &[("a.cpp", "template<class T>\nint run(T) { return 8; }\nint caller() { return run(1); }\nint main() { return caller() == 8 ? 0 : 1; }\n")],
        &[("a.cpp", &[1, 2])],
        1,
    );
    let entries = out["callers"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{out}");
    assert_eq!(entries[0]["line_range"], json!([1, 2]));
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
            &json!([1, 2]),
            &json!([3, 4]),
            &json!([5, 5]),
            &json!([7, 7]),
            &json!([10, 10])
        ],
        "{out}"
    );
}
