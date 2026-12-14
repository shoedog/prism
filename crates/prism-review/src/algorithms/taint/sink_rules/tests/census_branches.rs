//! Controls of the old-visit observer, one per old selection branch (S2-WC).

use super::census_support::*;
use super::*;
use crate::algorithms::taint::go::sinks::{GO_CWE22_SINKS, GO_CWE78_SINKS};
use crate::algorithms::taint::js_ts::sink_tables::{
    JS_CWE22_SINKS, JS_CWE502_SINKS, JS_CWE78_SINKS, JS_CWE79_SINKS, JS_CWE89_SINKS,
    JS_CWE918_SINKS,
};
use crate::algorithms::taint::python::sink_tables::{
    PY_CWE502_SINKS, PY_CWE79_SINKS, PY_CWE89_SINKS, PY_CWE918_SINKS,
};
use crate::algorithms::taint::sink_rules::old_visits::{Family, Observer, Tag};

#[test]
fn both_go_exec_command_entries_stay_distinct() {
    let run = observe(
        &[("main.go", GO_EXEC, Language::Go)],
        &config("main.go", 3, &[]),
        |files| {
            let parsed = &files["main.go"];
            vec![
                x_path(parsed, ("func f(x string)", 3), ("\"-c\", x)", 3), true),
                x_path(parsed, ("func f(x string)", 3), ("Command(x)", 3), true),
            ]
        },
    );
    let entries: Vec<_> = run
        .observation
        .visits
        .iter()
        .filter(|v| v.family == Family::Structured)
        .map(|v| (v.line, v.tag.clone()))
        .collect();
    let entry = |ordinal| Tag::Entry {
        language: "Go".into(),
        table: "GO_CWE78_SINKS",
        ordinal,
    };
    assert_eq!(entries, [(4, entry(0)), (5, entry(2))]);
    assert_eq!(GO_CWE78_SINKS[0].call_path, GO_CWE78_SINKS[2].call_path);
    let census = census_of(&run, &[]);
    assert_eq!(census.count("parents.located.structured"), 2);
}

#[test]
fn every_table_entry_round_trips_to_its_own_ordinal() {
    use crate::algorithms::taint::sink_rules::old_visits::entry_tag;
    let parsed = |language, name| ParsedFile::parse(name, "", language).unwrap();
    let tables: [(
        Language,
        &str,
        &'static [prism::frameworks::SinkPattern],
        &str,
    ); 12] = [
        (
            Language::JavaScript,
            "a.js",
            JS_CWE79_SINKS,
            "JS_CWE79_SINKS",
        ),
        (
            Language::JavaScript,
            "a.js",
            JS_CWE89_SINKS,
            "JS_CWE89_SINKS",
        ),
        (
            Language::JavaScript,
            "a.js",
            JS_CWE918_SINKS,
            "JS_CWE918_SINKS",
        ),
        (
            Language::JavaScript,
            "a.js",
            JS_CWE502_SINKS,
            "JS_CWE502_SINKS",
        ),
        (
            Language::JavaScript,
            "a.js",
            JS_CWE78_SINKS,
            "JS_CWE78_SINKS",
        ),
        (
            Language::JavaScript,
            "a.js",
            JS_CWE22_SINKS,
            "JS_CWE22_SINKS",
        ),
        (Language::Python, "a.py", PY_CWE79_SINKS, "PY_CWE79_SINKS"),
        (Language::Python, "a.py", PY_CWE89_SINKS, "PY_CWE89_SINKS"),
        (Language::Python, "a.py", PY_CWE918_SINKS, "PY_CWE918_SINKS"),
        (Language::Python, "a.py", PY_CWE502_SINKS, "PY_CWE502_SINKS"),
        (Language::Go, "a.go", GO_CWE78_SINKS, "GO_CWE78_SINKS"),
        (Language::Go, "a.go", GO_CWE22_SINKS, "GO_CWE22_SINKS"),
    ];
    for (language, name, table, label) in tables {
        let file = parsed(language, name);
        for (ordinal, pattern) in table.iter().enumerate() {
            assert_eq!(
                entry_tag(&file, pattern),
                Tag::Entry {
                    language: format!("{language:?}"),
                    table: label,
                    ordinal
                },
                "{label}[{ordinal}] {}",
                pattern.call_path
            );
        }
    }
}

#[test]
fn each_old_branch_fires_its_hook_with_the_expected_tag() {
    // flat
    let src = "function f(x) {\n  eval(x);\n}\n";
    let run = observe(
        &[("a.js", src, Language::JavaScript)],
        &config("a.js", 1, &[]),
        |files| {
            vec![x_path(
                &files["a.js"],
                ("function f(x)", 1),
                ("eval(x)", 1),
                true,
            )]
        },
    );
    let flat = visits_of(&run, Family::Flat);
    assert_eq!(flat.len(), 1, "{:?}", run.observation.visits);
    assert!(
        matches!(&flat[0].tag, Tag::Flat(rule) if rule.contains("eval")),
        "{:?}",
        flat[0].tag
    );
    let eval = run.files["a.js"].source.find("eval").unwrap();
    assert_eq!(flat[0].detector, Some((eval, eval + 4)));
    assert!(flat[0].operand.is_some());

    // configured
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    assert_eq!(visits_of(&run, Family::Configured).len(), 1);

    // wrapper (a variadic C wrapper around a format sink)
    let src = "#include <stdarg.h>\nvoid log_msg(const char *fmt, ...) {\n  va_list ap;\n  va_start(ap, fmt);\n  vprintf(fmt, ap);\n}\nvoid f(char *x) {\n  log_msg(x);\n}\n";
    let run = observe(
        &[("a.c", src, Language::C)],
        &config("a.c", 7, &[]),
        |files| {
            vec![x_path(
                &files["a.c"],
                ("void f(char *x)", 7),
                ("log_msg(x)", 7),
                true,
            )]
        },
    );
    let wrapper = visits_of(&run, Family::Wrapper);
    assert_eq!(wrapper.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(wrapper[0].tag, Tag::Name("=log_msg".into()));

    // structured JS
    let src = "const fs = require('fs');\nfunction f(x) {\n  fs.readFile(x);\n}\n";
    let run = observe(
        &[("a.js", src, Language::JavaScript)],
        &config("a.js", 2, &[]),
        |files| {
            vec![x_path(
                &files["a.js"],
                ("function f(x)", 2),
                ("readFile(x)", 2),
                true,
            )]
        },
    );
    let structured = visits_of(&run, Family::Structured);
    assert_eq!(structured.len(), 1, "{:?}", run.observation.visits);
    entry_in(
        &structured[0].tag,
        "JavaScript",
        "JS_CWE22_SINKS",
        "readFile",
        &[JS_CWE22_SINKS],
    );

    // structured Python
    let src = "import requests\ndef f(x):\n    requests.get(x)\n";
    let run = observe(
        &[("a.py", src, Language::Python)],
        &config("a.py", 2, &[]),
        |files| vec![x_path(&files["a.py"], ("def f(x)", 2), ("get(x)", 2), true)],
    );
    let structured = visits_of(&run, Family::Structured);
    assert_eq!(structured.len(), 1, "{:?}", run.observation.visits);
    entry_in(
        &structured[0].tag,
        "Python",
        "PY_CWE918_SINKS",
        "requests.get",
        &[PY_CWE918_SINKS],
    );

    // structured Go
    let run = observe(
        &[("main.go", GO_EXEC, Language::Go)],
        &config("main.go", 3, &[]),
        |files| {
            vec![x_path(
                &files["main.go"],
                ("func f(x string)", 3),
                ("Command(x)", 3),
                true,
            )]
        },
    );
    let structured = visits_of(&run, Family::Structured);
    assert_eq!(structured.len(), 1, "{:?}", run.observation.visits);
    entry_in(
        &structured[0].tag,
        "Go",
        "GO_CWE78_SINKS",
        "exec.Command",
        &[GO_CWE78_SINKS],
    );

    // JS YAML inline
    let src = "import express from \"express\";\n\nconst app = express();\n\napp.post(\"/yaml\", (req, res) => {\n  return load(req.body.payload);\n});\n\nconst { load } = require(\"js-yaml\");\n";
    let run = observe(
        &[("app.js", src, Language::JavaScript)],
        &config("app.js", 5, &[]),
        |_| Vec::new(),
    );
    let yaml = visits_of(&run, Family::JsYaml);
    assert_eq!(yaml.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(
        (yaml[0].line, yaml[0].path, yaml[0].operand),
        (6, None, None)
    );
    assert!(yaml[0].detector.is_some());
    entry_in(
        &yaml[0].tag,
        "JavaScript",
        "JS_CWE502_SINKS",
        "load",
        &[JS_CWE502_SINKS],
    );

    // Flask path: render_template_string reached through a path
    let src = "from flask import render_template_string\ndef f(x):\n    return render_template_string(x)\n";
    let run = observe(
        &[("a.py", src, Language::Python)],
        &config("a.py", 2, &[]),
        |files| {
            vec![x_path(
                &files["a.py"],
                ("def f(x)", 2),
                ("string(x)", 2),
                true,
            )]
        },
    );
    let flask = visits_of(&run, Family::FlaskPath);
    assert_eq!(flask.len(), 1, "{:?}", run.observation.visits);
    entry_in(
        &flask[0].tag,
        "Python",
        "PY_CWE79_SINKS",
        "render_template_string",
        &[PY_CWE79_SINKS],
    );
    assert_eq!(flask[0].path, Some((0, Some(0))));

    // Flask inline, both arms: the source shares the sink call and no path drives it
    let render = "from flask import request, render_template_string\ndef f():\n    return render_template_string(\"{{ x|safe }}\", x=request.args.get('a'))\n";
    let generic = "import requests\nfrom flask import request\ndef f():\n    return requests.get(request.args.get('u'))\n";
    for (src, line, table, call_path, rows) in [
        (
            render,
            3,
            "PY_CWE79_SINKS",
            "render_template_string",
            PY_CWE79_SINKS,
        ),
        (
            generic,
            4,
            "PY_CWE918_SINKS",
            "requests.get",
            PY_CWE918_SINKS,
        ),
    ] {
        let run = observe(
            &[("a.py", src, Language::Python)],
            &config("a.py", line, &[]),
            |_| Vec::new(),
        );
        let inline = visits_of(&run, Family::FlaskInline);
        assert_eq!(inline.len(), 1, "{:?}", run.observation.visits);
        assert_eq!(
            (inline[0].line, inline[0].path, inline[0].operand),
            (line, None, None)
        );
        assert!(inline[0].detector.is_some());
        entry_in(&inline[0].tag, "Python", table, call_path, &[rows]);
    }
}

#[test]
fn the_three_go_inline_branches_fire_their_hooks() {
    // primary: no path originates at the source line
    let run = observe(
        &[("main.go", GO_OPEN, Language::Go)],
        &config("main.go", 4, &[]),
        |_| Vec::new(),
    );
    let primary = visits_of(&run, Family::GoPrimary);
    assert_eq!(primary.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(
        (primary[0].line, primary[0].path, primary[0].operand),
        (4, None, None)
    );
    entry_in(
        &primary[0].tag,
        "Go",
        "GO_CWE22_SINKS",
        "os.Open",
        &[GO_CWE22_SINKS],
    );

    // per-path: a path originates at the source line and matches
    let run = observe(
        &[("main.go", GO_OPEN, Language::Go)],
        &config("main.go", 4, &[]),
        |files| {
            let parsed = &files["main.go"];
            let from = loc(
                parsed,
                "x",
                at(parsed, "_ = os.Open(x)", "x"),
                VarAccessKind::Def,
                3,
                true,
            );
            let to = loc(
                parsed,
                "x",
                at(parsed, "Open(x)", "x"),
                VarAccessKind::Use,
                3,
                true,
            );
            vec![flow(from, to)]
        },
    );
    let per_path = visits_of(&run, Family::GoPerPath);
    assert_eq!(per_path.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(per_path[0].path, Some((0, None)));
    assert_eq!(per_path[0].operand, None);
    entry_in(
        &per_path[0].tag,
        "Go",
        "GO_CWE22_SINKS",
        "os.Open",
        &[GO_CWE22_SINKS],
    );

    // secondary: a path originates but matches nothing; the inline source==sink shape fires
    let run = observe(
        &[("main.go", GO_GIN, Language::Go)],
        &config("main.go", 6, &[]),
        |files| {
            let parsed = &files["main.go"];
            let from = loc(
                parsed,
                "zz",
                at(parsed, "c.File(", "File"),
                VarAccessKind::Def,
                5,
                true,
            );
            let mut to = from.clone();
            to.kind = VarAccessKind::Use;
            vec![flow(from, to)]
        },
    );
    let secondary = visits_of(&run, Family::GoSecondary);
    assert_eq!(secondary.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(
        (secondary[0].line, secondary[0].path, secondary[0].operand),
        (6, None, None)
    );
    assert!(matches!(secondary[0].tag, Tag::Entry { .. }));
}

#[test]
fn the_recorder_is_off_by_default_and_resets_when_dropped() {
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    assert!(!run.observation.visits.is_empty());
    drop(Observer::enable());
    let census = census_of(&run, &[]);
    assert_eq!(census.count("visits.raw"), run.observation.visits.len());
    // Running without an observer records nothing and does not panic.
    let _ = Observer::enable().finish();
}

#[test]
fn a_cleansed_structured_match_is_not_a_visit_and_leaves_no_stale_note() {
    let go =
        "package main\nimport \"os/exec\"\nfunc f(x string) {\n\t_ = exec.Command(x).Run()\n}\n";
    for cleansed in [false, true] {
        let run = observe(
            &[("main.go", go, Language::Go)],
            &config("main.go", 3, &[]),
            |files| {
                let mut path = x_path(
                    &files["main.go"],
                    ("func f(x string)", 3),
                    ("Command(x)", 3),
                    true,
                );
                if cleansed {
                    path.cleansed_for.insert(SanitizerCategory::OsCommand);
                }
                vec![path]
            },
        );
        let structured = visits_of(&run, Family::Structured);
        assert_eq!(structured.len(), usize::from(!cleansed), "{cleansed}");
        for visit in &run.observation.visits {
            assert!(visit.detector.is_some(), "{visit:?}");
        }
    }
}

#[test]
fn a_visit_records_the_driving_paths_guard() {
    let run = observe(
        &[("a.js", AUDIT, Language::JavaScript)],
        &config("a.js", 1, &["=audit"]),
        |files| {
            let mut path = x_path(&files["a.js"], ("function f(x)", 1), ("audit(x)", 1), true);
            path.cleansed_for.insert(SanitizerCategory::Sqli);
            vec![path]
        },
    );
    assert_eq!(run.observation.visits.len(), 1);
    assert_eq!(run.observation.visits[0].guard, ["Sqli"]);
}
