//! `--taint-context imports` unites two runs and keeps the first one's finding for a sink. The
//! walk with the steps of `switch`, `match`, `if` and jumps (#1137, #1151) is left out of both, so
//! that no finding of it takes the place of a cross-file one.
#[path = "routing_fixture.rs"]
#[allow(dead_code)]
mod fixture;

use fixture::*;

const VIEWS: &str = "from flask import request
from service import submit


def handler(cfg):
    cmd = request.args.get('cmd')
    submit(cmd, cfg)
";
const SERVICE: &str = "from shell import emit


def submit(value, cfg):
    emit(value, cfg)
";
const MATCH: &str = "import os


def emit(data, cfg):
    data = data.strip()
    match cfg.mode:
        case 'off':
            return None
        case 'on':
            log()
        case _:
            return None
    os.system(data)
";
const CHAIN: &str = "import os


def emit(data, cfg):
    data = data.strip()
    if cfg.off:
        return None
    elif cfg.old:
        return None
    elif cfg.on:
        log()
    os.system(data)
";

/// File, line and text of each taint finding.
fn taint(fixture: &Fixture, mode: &str) -> Vec<(String, u64, String)> {
    let args = ["--no-cache", "--taint-context", mode];
    let output = execute(&mut fixture.command("taint", "json", &args));
    let document = json(&output);
    let mut found = Vec::new();
    for finding in document["findings"].as_array().expect("findings") {
        let text = |key: &str| finding[key].as_str().unwrap_or_default().to_string();
        if text("category").starts_with("taint_s") {
            let line = finding["line"].as_u64().unwrap();
            found.push((text("file"), line, text("description")));
        }
    }
    found
}

#[test]
fn the_cross_file_finding_stays_in_front_of_a_third_walk() {
    for (shell, sink) in [(MATCH, 13), (CHAIN, 12)] {
        let files = [
            ("views.py", VIEWS),
            ("service.py", SERVICE),
            ("shell.py", shell),
        ];
        let fixture = Fixture::new(&files, &[("views.py", &[6]), ("shell.py", &[5])]);
        let found = taint(&fixture, "imports");
        let of = |file: &str, line: u64| {
            let mut on = found.iter().filter(|(f, l, _)| f == file && *l == line);
            on.next().map(|(_, _, text)| text.as_str())
        };
        let text = of("shell.py", sink).unwrap_or_else(|| panic!("no sink in {found:?}"));
        assert!(text.contains("views.py:6"), "{text}");
        assert!(text.contains("service.py"), "{text}");
        assert!(of("views.py", 6).is_some(), "{found:?}");
        assert!(of("shell.py", 5).is_none(), "{found:?}");

        // Without the context the third walk finds the sink from the changed line of its own file.
        let found = taint(&fixture, "off");
        let text = "tainted value from line 5 reaches sink";
        let mut sinks = found.iter().filter(|(_, line, _)| *line == sink);
        assert!(sinks.any(|(_, _, t)| t.starts_with(text)), "{found:?}");
    }
}

/// With one file there is nothing to unite, and the mode still does not take the third walk.
#[test]
fn a_run_with_imports_does_not_take_the_third_walk() {
    let fixture = Fixture::new(&[("shell.py", MATCH)], &[("shell.py", &[5])]);
    assert_eq!(taint(&fixture, "imports"), []);
    assert_ne!(taint(&fixture, "off"), []);
}
