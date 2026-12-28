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
