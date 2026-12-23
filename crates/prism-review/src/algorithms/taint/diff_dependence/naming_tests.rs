//! Which mentions of `run` on a touched line hand it over, form by form.
use super::*;
use prism::languages::Language;

/// Whether `line`, the last line of `text`, names the function on the line of `SITE`.
fn named(language: Language, text: &str, line: &str) -> bool {
    let source = format!("{text}\n{line}\n");
    let parsed = ParsedFile::parse("f", &source, language).unwrap();
    let mut mentions = Mentions::default();
    mentions.read(&parsed, source.lines().count());
    let site = text.lines().position(|l| l.contains("SITE")).unwrap() + 1;
    let holding = super::super::holding_functions(&parsed, site, &BTreeSet::new());
    assert_eq!(holding.len(), 1, "{line}");
    mentions.name_one_of(&parsed, holding[0])
}

#[track_caller]
fn check(language: Language, text: &str, yes: &[&str], no: &[&str]) {
    for line in yes {
        assert!(named(language, text, line), "names it: {line}");
    }
    for line in no {
        assert!(!named(language, text, line), "does not name it: {line}");
    }
}

#[test]
fn python_forms() {
    let function = "def run(a):\n    SITE(a)\n";
    check(
        Language::Python,
        function,
        &[
            "f(run)",
            "f(g(run))",
            "f(view=run)",
            "f(v.run)",
            "x = run",
            "x = v.run",
            "xs = [('a', run)]",
            "xs = {'a': run}",
            "xs += [run]",
        ],
        &[
            "run(1)",
            "v.run(1)",
            "x = run(1)",
            "run = 1",
            "v.run = 1",
            "run, x = 1, 2",
            "from v import run",
            "from v import x as run",
            "f(run=1)",
            "f('run')",
            "f(run.x)",
            "def g(run): pass",
            "def g(x: run): pass",
            "x = 1  # run",
        ],
    );
    let method = "class Run(View):\n    def post(self, a):\n        SITE(a)\n";
    check(
        Language::Python,
        method,
        &[
            "f(Run)",
            "f(Run.as_view())",
            "f(v.Run.as_view())",
            "f(x.post)",
        ],
        &[
            "x = Run()",
            "from v import Run",
            "class Run: pass",
            "x.post(1)",
        ],
    );
}

#[test]
fn javascript_forms() {
    let forms: (&[&str], &[&str]) = (
        &[
            "f(run);",
            "f(...run);",
            "f({ a: run });",
            "f({ run });",
            "f([a, run]);",
            "x = c.run;",
            "const x = run;",
            "module.exports = { run };",
            "export { run };",
            "export { run as x };",
            "f(c ? run : a);",
            "f(run.bind(c));",
            "f(c.run.bind(c));",
        ],
        &[
            "run(1);",
            "c.run(1);",
            "new run();",
            "f({ run: 1 });",
            "import { run } from 'v';",
            "const { run } = v;",
            "const run = 1;",
            "exports.run = 1;",
            "export { x as run };",
            "function g(run) {}",
            "f('run');",
            "f(run.name);",
        ],
    );
    for text in [
        "function run(a) {\n  SITE(a);\n}",
        "const run = (a) => {\n  SITE(a);\n};",
        "const run = wrap(async (a) => {\n  SITE(a);\n});",
        "exports.run = function (a) {\n  SITE(a);\n};",
        "const c = {\n  run: (a) => {\n    SITE(a);\n  },\n};",
        "class C {\n  run(a) {\n    SITE(a);\n  }\n}",
        "class C {\n  run = (a) => {\n    SITE(a);\n  };\n}",
        "function run(a) {\n  a.then((b) => {\n    SITE(b);\n  });\n}",
    ] {
        check(Language::TypeScript, text, forms.0, forms.1);
    }
}

#[test]
fn go_forms() {
    let method = "package p\nfunc (t *Tools) run(a string) {\n\tSITE(a)\n}\n";
    check(
        Language::Go,
        method,
        &[
            "var x = t.run",
            "var x = f(t.run)",
            "var x = &Tools{}",
            "var x = map[string]F{\"a\": t.run}",
        ],
        &[
            "var x = t.run(1)",
            "var run = 1",
            "import \"run\"",
            "type run struct{}",
            "func g(run int) {}",
            "func g(t *Tools) {}",
        ],
    );
}

/// An argument on a line of its own stands for the whole list, not for what other lists hold.
#[test]
fn an_argument_line_stands_for_its_list() {
    let source = "function run(a) {\n  SITE(a);\n}\nf(\n  '/a',\n  guard,\n  run,\n);\ng(\n  '/b',\n  other,\n  [run],\n  h(run),\n);\n";
    let parsed = ParsedFile::parse("f", source, Language::JavaScript).unwrap();
    let holding = super::super::holding_functions(&parsed, 2, &BTreeSet::new());
    let at = |line| {
        let mut mentions = Mentions::default();
        mentions.read(&parsed, line);
        mentions.name_one_of(&parsed, holding[0])
    };
    assert!(at(5) && at(6) && at(7));
    assert!(
        !at(4) && !at(8),
        "the call itself and its end hand nothing over"
    );
    assert!(!at(10) && !at(11));
}
