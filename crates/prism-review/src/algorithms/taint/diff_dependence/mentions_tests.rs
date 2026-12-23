//! Which words a touched line stands for, and which names a function has.
use super::*;
use prism::languages::Language;

fn words(language: Language, source: &str, rows: &[usize]) -> BTreeSet<String> {
    let parsed = ParsedFile::parse("f", source, language).unwrap();
    let mut words = BTreeSet::new();
    add_touched(&parsed, &rows.iter().copied().collect(), &mut words);
    words
}

#[track_caller]
fn check(words: &BTreeSet<String>, yes: &[&str], no: &[&str]) {
    for word in yes {
        assert!(words.contains(*word), "{word} is in {words:?}");
    }
    for word in no {
        assert!(!words.contains(*word), "{word} is not in {words:?}");
    }
}

const APP: &str = "import { a } from 'b';
app.get(
  '/one',
  guard(true),
  one,
  (req) => {
    inner(req);
  },
);
export function setup(first) {
  second();
  if (third) {
    fourth('run');
  }
}
class C extends D {
  field = fifth;
  method(sixth) {
    seventh();
  }
}
";

#[test]
fn a_line_stands_for_its_outermost_statement() {
    let of = |rows: &[usize]| words(Language::TypeScript, APP, rows);
    check(&of(&[1]), &["a", "b"], &["app"]);
    check(
        &of(&[3]),
        &["app", "get", "one", "guard", "req"],
        &["inner", "setup"],
    );
    check(&of(&[7]), &["inner", "one"], &["setup"]);
    check(&of(&[10]), &["setup", "first"], &["second", "fourth"]);
    check(
        &of(&[13]),
        &["third", "fourth", "run"],
        &["second", "setup"],
    );
    check(&of(&[17]), &["field", "fifth"], &["C", "method", "seventh"]);
    check(&of(&[18]), &["method", "sixth"], &["seventh", "fifth"]);
    check(&of(&[16]), &["C", "D"], &["field", "method"]);
    assert!(of(&[]).is_empty());
}

#[test]
fn a_header_has_its_decorators_and_a_go_body_its_statements() {
    let python = "@guard\n@route('/x')\ndef f(a):\n    b()\n    c()\n";
    let of = |rows: &[usize]| words(Language::Python, python, rows);
    check(&of(&[1]), &["guard", "route", "x", "f", "a"], &["b", "c"]);
    check(&of(&[4]), &["b"], &["f", "c"]);
    let go = "package p\n\nfunc main() {\n\ta(b)\n\tc(func() { d() })\n}\n";
    let of = |rows: &[usize]| words(Language::Go, go, rows);
    check(&of(&[4]), &["a", "b"], &["main", "c", "d"]);
    check(&of(&[5]), &["c", "d"], &["a"]);
}

#[test]
fn a_word_is_whole_and_a_dollar_splits_it_too() {
    let mut words = BTreeSet::new();
    add_words("runTool rerun_run `${one}$two` \"/a-b\"", &mut words);
    check(
        &words,
        &["runTool", "rerun_run", "one", "$two", "two", "a", "b"],
        &["run"],
    );
}

/// The names of the function that holds `SITE`.
fn named(language: Language, source: &str) -> BTreeSet<String> {
    let parsed = ParsedFile::parse("f", source, language).unwrap();
    let line = source.lines().position(|l| l.contains("SITE")).unwrap() + 1;
    let holding = super::super::holding_functions(&parsed, line, &BTreeSet::new());
    assert_eq!(holding.len(), 1, "{source}");
    names(&parsed, holding[0])
}

#[test]
fn a_function_goes_by_the_names_around_it() {
    for source in [
        "function run(a) {\n  SITE(a);\n}",
        "const run = (a) => {\n  SITE(a);\n};",
        "const run = wrap(async (a) => {\n  SITE(a);\n});",
        "exports.run = function (a) {\n  SITE(a);\n};",
        "exports['run'] = function (a) {\n  SITE(a);\n};",
        "const c = {\n  run: (a) => {\n    SITE(a);\n  },\n};",
        "const c = {\n  'run': (a) => {\n    SITE(a);\n  },\n};",
        "class C {\n  run(a) {\n    SITE(a);\n  }\n}",
        "class C {\n  #run = (a) => {\n    SITE(a);\n  };\n}",
        "const run = p.then((a) => {\n  SITE(a);\n}).async(1);",
        "function run(a) {\n  a.then((b) => {\n    SITE(b);\n  });\n}",
    ] {
        let names = named(Language::TypeScript, source);
        check(&names, &["run"], &["exports", "wrap", "async", "then", "a"]);
    }
    let class = named(
        Language::Python,
        "class V(B):\n    def f(self):\n        SITE()\n",
    );
    check(&class, &["V", "f"], &["B", "self"]);
    let go = "package p\nfunc (t *Tools[T]) run(a string) {\n\tSITE(a)\n}\n";
    check(
        &named(Language::Go, go),
        &["run", "Tools"],
        &["t", "T", "a", "string"],
    );
    let plain = "app.get('/x', (a) => {\n  SITE(a);\n});";
    assert!(named(Language::JavaScript, plain).is_empty());
    let c = "static int *run(int a) {\n  SITE(a);\n}\n";
    check(&named(Language::C, c), &["run"], &["int", "a"]);
}
