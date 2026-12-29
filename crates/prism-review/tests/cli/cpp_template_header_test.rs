use serde_json::{json, Value};

fn review(files: &[(&str, &str)], changes: &[(&str, &[usize])], algorithms: &str) -> Value {
    let repo = tempfile::tempdir().unwrap();
    for (path, source) in files {
        std::fs::write(repo.path().join(path), source).unwrap();
    }
    let diff = repo.path().join("change.json");
    let files: Vec<_> = changes.iter().map(|(path, lines)| {
        json!({"file_path": path, "modify_type": "Modified", "diff_lines": lines})
    }).collect();
    std::fs::write(&diff, json!({"files": files}).to_string()).unwrap();
    let output = crate::prism_bin()
        .unwrap()
        .args(["--no-cache", "-r"])
        .arg(repo.path())
        .arg("-d")
        .arg(&diff)
        .args(["-a", algorithms, "-f", "json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn cpp_template_header_only_review_slices() {
    let cases = [
        ("default", "constexpr int answer() { return 1; }\ntemplate<int N = answer()>\nint run(int v) {\n  return v;\n}\nint use() { return run(1); }\n", 2, 2, 5, Some(6)),
        ("requires", "template<class T> constexpr bool check() { return true; }\ntemplate<class T>\nrequires (check<T>())\nint run(T v) {\n  return v;\n}\nint use() { return run(1); }\n", 2, 3, 6, Some(7)),
        ("nested", "template<class T> struct K { template<class U> static int run(U); };\ntemplate<class T>\ntemplate<class U>\nint K<T>::run(U v) {\n  return v;\n}\nint use() { return K<int>::run(1); }\n", 2, 2, 6, None),
        ("friend", "struct K {\n  template<class T>\n  friend\n  int run(K, T v) {\n    return v;\n  }\n};\nint use() { return run(K{}, 1); }\n", 2, 3, 6, None),
    ];
    let mut failures = Vec::new();
    for (case, source, first, header, last, caller) in cases {
        let doc = review(&[("a.cc", source)], &[("a.cc", &[header])],
            "parentfunction,barrier,vertical,spiral,gradient,leftflow,fullflow,thin,horizontal,contract,relevant,taint");
        for result in doc["results"].as_array().unwrap() {
            let algorithm = result["algorithm"].as_str().unwrap();
            let blocks = result["slices"].as_array().unwrap();
            let marked = |line| {
                blocks
                    .iter()
                    .any(|b| b["diff_lines"].as_array().unwrap().contains(&json!(line)))
            };
            let includes = |line| {
                blocks
                    .iter()
                    .any(|b| b["slice_lines"].as_array().unwrap().contains(&json!(line)))
            };
            let ok = match algorithm {
                "ParentFunction" => {
                    blocks.len() == 1
                        && marked(header)
                        && blocks[0]["slice_lines"] == json!((first..=last).collect::<Vec<_>>())
                }
                "BarrierSlice" | "VerticalSlice" | "GradientSlice" if caller.is_some() => {
                    marked(header) && includes(caller.unwrap())
                }
                "SpiralSlice" => {
                    marked(header)
                        && includes(first)
                        && includes(last)
                        && caller.is_none_or(includes)
                }
                "HorizontalSlice" => {
                    marked(header)
                        && includes(first)
                        && includes(last)
                        && caller.is_none_or(includes)
                }
                "LeftFlow" | "FullFlow" | "RelevantSlice" if case == "default" => {
                    marked(header) && includes(1)
                }
                "LeftFlow" | "FullFlow" | "RelevantSlice" => marked(header) && includes(last),
                "ThinSlice" | "Taint" => marked(header),
                "ContractSlice" => result["findings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["function_name"] == "run"),
                "BarrierSlice" | "VerticalSlice" | "GradientSlice" => true,
                _ => panic!("unexpected algorithm: {algorithm}"),
            };
            if !ok {
                failures.push(format!("{case} {algorithm}: {blocks:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn cpp_template_header_cleanup_does_not_release_body_lock() {
    let cases = [
        (
            "requires",
            "struct Mutex {\n    bool held = false;\n    void lock() { held = true; }\n    void unlock() { held = false; }\n};\ntemplate<class T>\nrequires requires(T &m) { m.unlock(); }\nvoid work(T &m) {\n    m.lock();\n}\nint main() {\n    Mutex m;\n    work(m);\n    return m.held ? 0 : 1;\n}\n",
            9,
            "m.lock();",
            "m.lock(); m.unlock();",
        ),
        (
            "default",
            "int lock() { return 0; }\nconstexpr int unlock() { return 0; }\ntemplate<int N = unlock()>\nint work() {\n    lock();\n    return N;\n}\nint main() { return work(); }\n",
            5,
            "    lock();",
            "    lock(); unlock();",
        ),
    ];
    let mut failures = Vec::new();
    for (case, source, line, lock, release) in cases {
        let released = source.replace(lock, release);
        for (program, expected) in [(source, 2), (released.as_str(), 0)] {
            let doc = review(&[("a.cc", program)], &[("a.cc", &[line])], "absence");
            let count = doc["findings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|finding| {
                    finding["function_name"] == "work"
                        && finding["line"] == line
                        && finding["description"].as_str().unwrap().contains("without")
                })
                .count();
            if count != expected {
                failures.push(format!("{case}: expected {expected} warnings, got {count}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Whether the compiler evaluates a call in the header is not told apart.
#[test]
fn cpp_template_header_argument_flow() {
    let cases = [
        (
            "default",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\n\ntemplate<int N = transform(seed)>\nint work() {\n    return N;\n}\nint main() { return work() != 18; }\n",
            6,
        ),
        (
            "constraint",
            "constexpr bool accept(int x) {\n    return x == 17;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nrequires (accept(seed))\nint work(T x) {\n    return x;\n}\nint main() { return work(18) != 18; }\n",
            6,
        ),
        (
            "requires expression",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nrequires requires { transform(seed); }\nint work() { return 0; }\n",
            6,
        ),
        (
            "decltype",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nauto work() -> decltype(transform(seed)) { return 0; }\n",
            6,
        ),
        (
            "noexcept",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nint work() noexcept(transform(seed) != 0) { return 0; }\n",
            6,
        ),
        (
            "noexcept expression",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nint work(T) requires (noexcept(transform(seed))) { return 0; }\n",
            6,
        ),
        (
            "sizeof",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\n\ntemplate<int N = sizeof(transform(seed))>\nint work() { return N; }\n",
            6,
        ),
        (
            "exception specification",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nvoid work() noexcept(transform(seed) == 18) {}\n",
            6,
        ),
        (
            "nested requirement",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T>\nrequires requires { requires (transform(seed) == 18); }\nint work() { return 0; }\n",
            6,
        ),
        (
            "body",
            "constexpr int transform(int x) {\n    return x + 1;\n}\nconstexpr int seed = 17;\ntemplate<class T> int work() {\n    int result = transform(seed);\n    return result;\n}\n",
            6,
        ),
    ];
    let mut failures = Vec::new();
    for (case, source, line) in cases {
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(repo.path().join("a.cc"), source).unwrap();
        let nav = |args: &[&str]| {
            crate::prism_bin()
                .unwrap()
                .args(["nav", "--no-cache"])
                .args(args)
                .arg("--repo")
                .arg(repo.path())
                .output()
                .unwrap()
        };
        let graph = nav(&["dfg-stats", "--edges"]);
        assert!(graph.status.success(), "{case}: {:?}", graph.stderr);
        let edges = String::from_utf8(graph.stdout).unwrap();
        let argument_edges: Vec<Value> = edges
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|edge| {
                edge["from"]["line"] == line
                    && edge["from"]["path"]["base"] == "seed"
                    && edge["from"]["access"] == "use"
                    && edge["to"]["line"] == 1
                    && edge["to"]["path"]["base"] == "x"
                    && edge["to"]["access"] == "def"
            })
            .collect();
        let flow = nav(&[
            "taint-reaches",
            "--source",
            &format!("a.cc:{line}"),
            "--sink",
            "a.cc:2",
            "--format",
            "json",
        ]);
        let answer: Value = serde_json::from_slice(&flow.stdout).unwrap();
        let reached = answer["reasoning"]["reachability"] == "Reached";
        let exact = argument_edges.len() == 1 && argument_edges[0]["confidence"] == "exact";
        if !(exact && reached) {
            failures.push(format!("{case}: edges {argument_edges:?}, reach {answer}"));
        }
    }

    let same_line = [
        ("template<int N = take(seed)> int work() { return other(seed); }", "other"),
        ("template<class T = decltype(take(seed))> int work() { return other(seed); }", "other"),
        ("template<template<int = take(seed)> class K = Tag> int work() { return other(seed); }", "other"),
        ("template<class T>\nrequires (take(seed) == 18) int work() { return take(seed); }", "take"),
        ("template<class T> requires C<T, (take(seed))> int work() { return other(seed); }", "other"),
        ("template<class T> requires requires { take(\nseed); } int work() { return other(seed); }", "other"),
        // Tree-sitter puts the guarded constraint in an ERROR child of the wrapper.
        ("template<class T>\n#ifdef X\nrequires (take(seed))\n#endif\nint work() { return other(seed); }", "other"),
        ("struct Box { template<int N = take(seed)> friend int work(Box) { return other(seed); } };", "other"),
        ("template<int M> struct Box { template<int N> static int work(); };\ntemplate<int M = take(seed)> template<int N = other(seed)> int Box<M>::work() { return N; }", "other"),
    ];
    let prelude = "constexpr int take(int x) { return x + 1; }\nconstexpr int other(int v) { return v; }\nconstexpr int seed = 17;\ntemplate<int N> struct Tag {};\ntemplate<class T, int N> concept C = true;\n";
    for (case, second_callee) in same_line {
        let source = format!("{prelude}{case}\n");
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(repo.path().join("a.cc"), &source).unwrap();
        let graph = crate::prism_bin()
            .unwrap()
            .env("PRISM_EDGES_BYTES", "1")
            .env("PRISM_S1_TRACE", "1")
            .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
            .arg(repo.path())
            .output()
            .unwrap();
        assert!(graph.status.success(), "{case}: {:?}", graph.stderr);
        let edges: Vec<Value> = String::from_utf8(graph.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let arguments: Vec<Value> = String::from_utf8(graph.stderr)
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("PRISM_S1 "))
            .map(|line| serde_json::from_str(line).unwrap())
            .filter(|row: &Value| row["event"] == "ordinary_argument")
            .collect();
        for (callee, start) in [
            (
                "take",
                source
                    .find("take(seed)")
                    .or_else(|| source.find("take(\nseed)"))
                    .unwrap(),
            ),
            (
                second_callee,
                source.rfind(&format!("{second_callee}(seed)")).unwrap(),
            ),
        ] {
            let end = start + source[start..].find(')').unwrap() + 1;
            let arg = start + source[start..end].find("seed").unwrap();
            let param = if callee == "take" { "x" } else { "v" };
            let call = json!([start, end]);
            let operand = json!([arg, arg + 4]);
            let bound = arguments
                .iter()
                .filter(|row| {
                    row["call_bytes"] == call
                        && row["argument_bytes"] == operand
                        && row["callee_def"]["Variable"]["function"] == callee
                        && row["callee_def"]["Variable"]["path"]["base"] == param
                })
                .count();
            let emitted = edges
                .iter()
                .filter(|edge| {
                    edge["from"]["start_byte"] == arg
                        && edge["from"]["end_byte"] == arg + 4
                        && edge["from"]["path"]["base"] == "seed"
                        && edge["from"]["access"] == "use"
                        && edge["to"]["start_byte"]
                            == source.find(&format!("int {param}")).unwrap() + 4
                        && edge["to"]["path"]["base"] == param
                        && edge["to"]["access"] == "def"
                        && edge["confidence"] == "exact"
                })
                .count();
            if (bound, emitted) != (1, 1) {
                failures.push(format!("{case}: {callee} call {call}, argument {operand}, bound {bound}, emitted {emitted}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn cpp_template_header_arguments_keep_main_occurrences() {
    let mut failures = Vec::new();
    for case in include_str!("../../../../tests/fixtures/cpp_template_header_arguments.txt")
        .split("// case ")
        .filter(|case| !case.is_empty())
    {
        let (name, marked) = case.split_once('\n').unwrap();
        let take_span = |text: &str, marker| {
            let (before, marked) = text.split_once(marker)?;
            let (span, after) = marked.split_once(marker).unwrap();
            Some((
                [before.len(), before.len() + span.len()],
                format!("{before}{span}{after}"),
            ))
        };
        let (target, source) = take_span(marked, '@').unwrap();
        let (expected, source) = match take_span(&source, '`') {
            Some((span, source)) => (Some(json!(span)), source),
            None => (None, source),
        };
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(repo.path().join("a.cc"), &source).unwrap();
        let graph = crate::prism_bin()
            .unwrap()
            .env("PRISM_EDGES_BYTES", "1")
            .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
            .arg(repo.path())
            .output()
            .unwrap();
        assert!(graph.status.success(), "{name}: {:?}", graph.stderr);
        let reads: Vec<_> = String::from_utf8(graph.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|edge| {
                edge["to"]["start_byte"] == target[0]
                    && edge["to"]["end_byte"] == target[1]
                    && edge["to"]["access"] == "def"
                    && edge["from"]["access"] == "use"
                    && edge["confidence"] == "exact"
            })
            .map(|edge| json!([edge["from"]["start_byte"], edge["from"]["end_byte"]]))
            .collect();
        let passed = match &expected {
            Some(span) => reads.contains(span),
            None => reads.is_empty(),
        };
        if !passed {
            failures.push(format!("{name}: expected {expected:?}, got {reads:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Known limit: a template header has reads and no definitions. An argument that assigns binds what
/// it reads; the written place gives an edge in a parameter default and none in the header.
#[test]
fn cpp_template_header_argument_that_assigns() {
    let kinds = |capacity: &str| {
        let source = format!(
            "constexpr int round_size(int size) {{ return (size + 7) & ~7; }}\n{capacity}\n"
        );
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(repo.path().join("a.cc"), &source).unwrap();
        let graph = crate::prism_bin()
            .unwrap()
            .env("PRISM_EDGES_BYTES", "1")
            .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
            .arg(repo.path())
            .output()
            .unwrap();
        let parameter = source.find("size)").unwrap();
        String::from_utf8(graph.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|edge| edge["to"]["start_byte"] == parameter && edge["from"]["path"] != "size")
            .map(|edge| edge["from"]["access"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let literal = "[]{\n int words[1] = {};\n return round_size(words[0] =\n 5);\n}()";
    let header = kinds(&format!(
        "template<int N = {literal}>\nconstexpr int capacity() {{ return N; }}"
    ));
    let default = kinds(&format!("int capacity(int n = {literal}) {{ return n; }}"));
    assert_eq!(header, ["use".to_owned()].into());
    assert_eq!(default, ["def".to_owned(), "use".to_owned()].into());
}

#[test]
fn cpp_template_header_review_finds_first_same_line_overload() {
    let source = "template<class T>\nint f(T v) { return v; } int f() {\n    return 2;\n}\nint main() { return f(1) != 1; }\n";
    for (line, expected) in [(1, json!([1, 2])), (3, json!([2, 3, 4]))] {
        let doc = review(
            &[("a.cc", source)],
            &[("a.cc", &[line])],
            "barrier,vertical",
        );
        for result in doc["results"].as_array().unwrap() {
            let covers_owner = result["slices"].as_array().unwrap().iter().any(|block| {
                block["diff_lines"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(line))
                    && block["slice_lines"] == expected
            });
            assert!(covers_owner, "line {line}: {result}");
        }
    }
}

#[test]
fn cpp_template_header_seeds_cycles_peers_and_boundary_review() {
    let cycle = [("a.cc", "int caller(int);\ntemplate<class T>\nint run(T x) { return caller(x); }\nint caller(int x) { return run(x); }\n")];
    let peers = [("a.cc", "struct R { int v; };\ntemplate<int N = 0>\nint first(R *p) { return p->v; }\nint second(R *p) { return p->v; }\nint third(R *p) { return p->v; }\n")];
    let mut failures = Vec::new();
    for (algorithm, files) in [("circular", &cycle[..]), ("peer", &peers[..])] {
        let body = review(files, &[("a.cc", &[3])], algorithm);
        assert!(
            !body["slices"].as_array().unwrap().is_empty(),
            "{algorithm}"
        );
        let header = review(files, &[("a.cc", &[2])], algorithm);
        let blocks = header["slices"].as_array().unwrap();
        if blocks.len() != 1
            || !blocks[0]["diff_lines"]
                .as_array()
                .unwrap()
                .contains(&json!(2))
        {
            failures.push(format!("{algorithm}: {blocks:?}"));
        }
    }

    let boundary = [
        ("a.cc", "#include \"b.hpp\"\nint main() {\n    int value = run();\n    return value;\n}\n"),
        ("b.hpp", "constexpr bool error(int x) { return x == 0; }\ntemplate <int N = 0>\nrequires (error(N))\nint run() {\n    return N;\n}\n"),
    ];
    let body = review(
        &boundary,
        &[("b.hpp", &[5]), ("a.cc", &[])],
        "echo,membrane",
    );
    for result in body["results"].as_array().unwrap() {
        assert!(
            !result["findings"].as_array().unwrap().is_empty(),
            "{result}"
        );
    }
    let header = review(
        &boundary,
        &[("b.hpp", &[3]), ("a.cc", &[])],
        "echo,membrane",
    );
    for result in header["results"].as_array().unwrap() {
        let blocks = result["slices"].as_array().unwrap();
        let callers = result["findings"].as_array().unwrap();
        let marked = blocks
            .iter()
            .any(|b| b["diff_lines"].as_array().unwrap().contains(&json!(3)));
        let names_caller = callers
            .iter()
            .any(|f| f["function_name"] == "main" && f["file"] == "a.cc");
        if !marked || !names_caller {
            failures.push(format!("{}: {result}", result["algorithm"]));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
