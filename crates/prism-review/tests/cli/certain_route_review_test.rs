//! A finding that a certain route proves keeps its grade beside a shorter doubtful one (#1259).

use serde_json::{json, Value};

struct Program {
    file: &'static str,
    /// Three functions, each calling the next; the last holds the sink. `BODY` stands for the lines
    /// after the certain call `one(s)`.
    text: &'static str,
    source: &'static str,
    /// The value goes into the last function by a copy, which is no certain step.
    copy: &'static str,
    /// The same call without the value.
    clean: &'static str,
}

const PROGRAMS: [Program; 4] = [
    Program {
        file: "a.go",
        text: "package main\n\nimport (\n\t\"os/exec\"\n\n\t\"github.com/gin-gonic/gin\"\n)\n\n\
            func last(x string) {\n\tprintln(1)\n\texec.Command(\"sh\", \"-c\", x).Run()\n\tprintln(2)\n}\n\n\
            func two(x string) {\n\tprintln(1)\n\tlast(x)\n\tprintln(2)\n}\n\n\
            func one(x string) {\n\tprintln(1)\n\ttwo(x)\n\tprintln(2)\n}\n\n\
            func handler(c *gin.Context) {\n\ts := c.Param(\"file\")\n\tone(s)\nBODY}\n",
        source: "s := ",
        copy: "\tt := s\n\tlast(t)\n",
        clean: "\tt := \"\"\n\tlast(t)\n",
    },
    Program {
        file: "a.py",
        text: "import os\nfrom flask import request\n\n\n\
            def last(x):\n    print(1)\n    os.system(x)\n    print(2)\n\n\n\
            def two(x):\n    print(1)\n    last(x)\n    print(2)\n\n\n\
            def one(x):\n    print(1)\n    two(x)\n    print(2)\n\n\n\
            def handler():\n    s = request.args.get(\"file\")\n    one(s)\nBODY",
        source: "s = ",
        copy: "    t = s\n    last(t)\n",
        clean: "    t = \"\"\n    last(t)\n",
    },
    Program {
        file: "a.ts",
        text: "import { exec } from \"child_process\";\nimport express from \"express\";\nconst app = express();\n\n\
            function last(x: string) {\n  console.log(1);\n  exec(x);\n  console.log(2);\n}\n\n\
            function two(x: string) {\n  console.log(1);\n  last(x);\n  console.log(2);\n}\n\n\
            function one(x: string) {\n  console.log(1);\n  two(x);\n  console.log(2);\n}\n\n\
            app.get(\"/\", function handler(req, res) {\n  const s = req.query.file as string;\n  one(s);\nBODY});\n",
        source: "const s = ",
        copy: "  const t = s;\n  last(t);\n",
        clean: "  const t = \"\";\n  last(t);\n",
    },
    Program {
        file: "a.c",
        text: "#include <stdlib.h>\n#include <stdio.h>\n\n\
            static void last(char *x) {\n    puts(\"1\");\n    system(x);\n    puts(\"2\");\n}\n\n\
            static void two(char *x) {\n    puts(\"1\");\n    last(x);\n    puts(\"2\");\n}\n\n\
            static void one(char *x) {\n    puts(\"1\");\n    two(x);\n    puts(\"2\");\n}\n\n\
            void handler(void) {\n    char *s = getenv(\"FILE\");\n    one(s);\nBODY}\n",
        source: "char *s = ",
        copy: "    char *t = s;\n    last(t);\n",
        clean: "    char *t = \"\";\n    last(t);\n",
    },
];

/// The confidence of each sink finding, with its line.
fn sinks(file: &str, text: &str, source: &str, args: &[&str]) -> Vec<(u64, String)> {
    sinks_in(&[(file, text)], &[], source, args)
}

/// The same over several files; the source is in the first of the changed ones.
fn sinks_in(
    changed: &[(&str, &str)],
    unchanged: &[(&str, &str)],
    source: &str,
    args: &[&str],
) -> Vec<(u64, String)> {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in changed.iter().chain(unchanged) {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let (file, text) = changed[0];
    let diff = dir.path().join("diff.json");
    let files: Vec<_> = changed
        .iter()
        .map(|(file, _)| json!({"file_path": file, "modify_type": "Modified", "diff_lines": [1]}))
        .collect();
    std::fs::write(&diff, json!({ "files": files }).to_string()).unwrap();
    let line = 1 + text.lines().position(|l| l.contains(source)).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(dir.path())
        .arg("--diff")
        .arg(&diff)
        .args(["--algorithm", "taint", "--format", "sarif", "--no-cache"])
        .args(["--resolution", "scoped"])
        .args(["--taint-source", &format!("{file}:{line}")])
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    let sarif: Value = serde_json::from_slice(&out.stdout).unwrap();
    let results = sarif["runs"][0]["results"].as_array().unwrap();
    results
        .iter()
        .filter(|r| {
            let rule = r["ruleId"].as_str().unwrap();
            rule.starts_with("prism/taint/taint_sink")
        })
        .map(|r| {
            let at = &r["locations"][0]["physicalLocation"]["region"]["startLine"];
            let grade = r["properties"]["confidence"].as_str().unwrap();
            let grade = match r["properties"]["parse_quality"].as_str() {
                Some("clean") | None => grade.to_string(),
                Some(quality) => format!("{grade}, {quality}"),
            };
            (at.as_u64().unwrap(), grade)
        })
        .collect()
}

const CERTAIN: [&str; 2] = ["--min-confidence", "exact"];

#[test]
fn a_certain_route_keeps_its_grade_beside_a_shorter_doubtful_one() {
    for p in &PROGRAMS {
        let run = |body: &str, args: &[&str]| {
            sinks(p.file, &p.text.replace("BODY", body), p.source, args)
        };
        let alone = run("", &[]);
        assert_eq!(alone.len(), 1, "{}", p.file);
        assert_eq!(alone[0].1, "exact", "{}", p.file);
        for body in ["", p.clean, p.copy] {
            assert_eq!(run(body, &[]), alone, "{} {body}", p.file);
            assert_eq!(run(body, &CERTAIN), alone, "{} {body}", p.file);
        }
    }
}

/// The copy alone: no certain route, so the grade does not rise.
#[test]
fn a_doubtful_route_alone_stays_doubtful() {
    for p in &PROGRAMS {
        let text = p.text.replace("one(s)", "one(\"\")");
        let text = text.replace("BODY", p.copy);
        let found = sinks(p.file, &text, p.source, &[]);
        assert_eq!(found.len(), 1, "{}", p.file);
        assert_eq!(found[0].1, "unlabeled", "{}", p.file);
        assert_eq!(sinks(p.file, &text, p.source, &CERTAIN), [], "{}", p.file);
    }
}

/// The route of a sink that only the run with context sees decides whether the finding counts: it has
/// to pass a context file. So a certain route beside it, which passes none, does not take its place.
/// Known limit: the finding keeps the lower grade.
#[test]
fn a_finding_through_taint_context_stays_beside_a_certain_route() {
    let call = |name: &str, callee: &str| {
        format!(
            "function {name}(x: string) {{\n  console.log(1);\n  {callee}(x);\n  console.log(2);\n}}\n"
        )
    };
    let imports = "import { last } from \"./barrel\";\nimport { via } from \"./ctx\";\n";
    let calls = call("two", "last") + &call("mid", "two") + &call("one", "mid");
    let handler = "export function handler() {\n  const s = process.env.NAME as string;\nBODY}\n";
    let sink =
        "import { exec } from \"child_process\";\n".to_string() + "export " + &call("last", "exec");
    let via = "import { last } from \"./b\";\n".to_string() + "export " + &call("via", "last");
    let doubtful = "  const t = s;\n  via(t);\n";
    for body in [doubtful.to_string(), format!("  one(s);\n{doubtful}")] {
        let a = format!("{imports}{calls}{handler}").replace("BODY", &body);
        let unchanged = [
            ("barrel.ts", "export { last } from \"./b\";\n"),
            ("ctx.ts", via.as_str()),
        ];
        let found = sinks_in(
            &[("a.ts", a.as_str()), ("b.ts", sink.as_str())],
            &unchanged,
            "const s = ",
            &["--taint-context", "imports"],
        );
        assert_eq!(found, [(4, "unlabeled".to_string())], "{body}");
    }
}

/// OPEN, another cause: a finding names one source, the nearest above the sink in its file, and is
/// graded by the routes from that one. A certain route from a source further up does not count.
#[test]
fn known_limit_a_nearer_source_with_a_doubtful_route_gives_the_grade() {
    let text = |second: &str| {
        format!(
            "import os\nfrom flask import request\n\n\ndef handler():\n    s = request.args.get(\"a\")\n\
             {second}    os.system(s + t)\n"
        )
    };
    let far = sinks("a.py", &text("    t = \"\"\n"), "s = ", &[]);
    assert_eq!(far, [(8, "exact".to_string())]);
    let near = text("    r = request.args.get(\"b\")\n    t = r\n");
    let near = sinks("a.py", &near, "s = ", &["--taint-source", "a.py:7"]);
    assert_eq!(near, [(9, "unlabeled".to_string())]);
}

/// A certain route that was there before keeps its place: the files on it decide the tier. Here
/// the longer one comes through a file that prism reads in part.
#[test]
fn a_finding_that_was_certain_keeps_its_route() {
    let last = "import os\n\ndef last(x, y):\n    print(1)\n    os.system(x + y)\n    print(2)\n";
    let relay =
        "from sink import last\n\ndef two(x):\n    print(1)\n    last(x, \"\")\n    print(2)\n\n\
                 def one(x):\n    print(1)\n    two(x)\n    print(2)\n\ntext = t\"value {1}\"\n";
    let of = |calls: &str| {
        let text = format!(
            "from sink import last\nfrom z import one\n\ndef handler():\n    s = input()\n{calls}"
        );
        let changed = [("a.py", text.as_str()), ("sink.py", last), ("z.py", relay)];
        sinks_in(&changed, &[], "s = ", &[])
    };
    let clean = [(5, "exact".to_string())];
    assert_eq!(of("    last(\"\", s)\n"), clean);
    assert_eq!(of("    one(s)\n    t = s\n    last(t, s)\n"), clean);
    // Through that file alone it is certain, and the file is named.
    let alone = [(5, "exact, degraded".to_string())];
    assert_eq!(of("    one(s)\n"), alone);
    assert_eq!(of("    one(s)\n    t = s\n    last(t, \"\")\n"), alone);
}

/// OPEN, another cause (#1115): evidence belongs to the line of the sink and not to its operand, and
/// a sink names the nearest source above it although another one reaches it. The program without the
/// copy has these grades too; the copy does not change them any more.
#[test]
fn known_limit_the_line_gives_the_grade_and_not_the_operand() {
    let calls = "def two(x):\n    print(1)\n    last(x, \"true\")\n    print(2)\n\n\
                 def one(x):\n    print(1)\n    two(x)\n    print(2)\n\n";
    let of = |sink: &str, copy: &str| {
        let text = format!(
            "import os\nnoise = input()\n\ndef last(x, y):\n    print(1)\n    {sink}\n    print(2)\n\n\
             {calls}def handler():\n    s = input()\n    one(s)\n{copy}"
        );
        sinks("a.py", &text, "s = ", &["--taint-source", "a.py:2"])
    };
    let exact = [(6, "exact".to_string())];
    // `y` has the value by a copy only; the certain route leads to `x` on the same line.
    let beside = "print(os.system(y), x)";
    assert_eq!(of(beside, "    u = s\n    last(\"safe\", u)\n"), exact);
    assert_eq!(of(beside, "    t = s\n    u = s\n    last(t, u)\n"), exact);
    // The finding names line 2, which reaches nothing.
    assert_eq!(of("os.system(x)", ""), exact);
    assert_eq!(of("os.system(x)", "    t = s\n    last(t, \"\")\n"), exact);
}

/// OPEN: the walk goes through constructors in a stage of its own, after all ordinary routes. A place
/// that an ordinary route reached takes no certain route through one, as before.
#[test]
fn known_limit_a_certain_route_through_a_constructor_gives_way() {
    let of = |copy: &str| {
        let text = format!(
            "import os\n\ndef run(x):\n    print(1)\n    os.system(x)\n    print(2)\n\n\
             class Job:\n    def __init__(self, x):\n        print(1)\n        run(x)\n        print(2)\n\n\
             def handler():\n    s = input()\n    Job(s)\n{copy}"
        );
        sinks("a.py", &text, "s = ", &[])
    };
    assert_eq!(of(""), [(5, "exact".to_string())]);
    let beside = of("    t = s\n    run(t)\n");
    assert_eq!(beside, [(5, "unlabeled".to_string())]);
}
