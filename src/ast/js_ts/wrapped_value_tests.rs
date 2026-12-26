//! The certificate of JavaScript, TypeScript and TSX row by row: what one statement certifies, on
//! the syntax alone.
use crate::ast::{ParsedFile, ValueFeedRole, WrappedValue};
use crate::languages::Language;

const ALL: [(&str, Language); 3] = [
    ("a.js", Language::JavaScript),
    ("a.ts", Language::TypeScript),
    ("a.tsx", Language::Tsx),
];

const TYPED: [(&str, Language); 2] = [("a.ts", Language::TypeScript), ("a.tsx", Language::Tsx)];

/// `target@line <- read@line.column:role, ..` per certified statement. Every span is checked to be
/// the bytes of the name on its line.
fn certified(path: &str, language: Language, source: &str) -> Vec<String> {
    let file = ParsedFile::parse(path, source, language).unwrap();
    // The column of the name whose bytes `span` is, on `line`.
    let column = |span: Option<(usize, usize)>, name: &str, line: usize| {
        let (start, end) = span.expect("an exact language sets every span");
        assert_eq!(&source[start..end], name, "{path}: {source}");
        let before = &source[..start];
        assert_eq!(before.matches('\n').count() + 1, line, "{path}: {source}");
        start - before.rfind('\n').map_or(0, |at| at + 1)
    };
    let show = |value: WrappedValue| {
        let reads = value.reads.iter().map(|read| {
            let role = match read.role {
                ValueFeedRole::Copy => "copy",
                ValueFeedRole::Operand => "operand",
                ValueFeedRole::Argument => "argument",
            };
            let at = column(read.span, &read.path.to_string(), read.line);
            format!("{}@{}.{at}:{role}", read.path, read.line)
        });
        let reads = reads.collect::<Vec<_>>().join(", ");
        column(
            value.target_span,
            &value.target.to_string(),
            value.target_line,
        );
        format!("{}@{} <- {reads}", value.target, value.target_line)
    };
    file.wrapped_values().into_iter().map(show).collect()
}

/// The statement in a function body; its first line is line 2.
fn in_function(statement: &str) -> String {
    format!("async function f(a, b, c) {{\n  {statement}\n}}\n")
}

fn assert_rows(languages: &[(&str, Language)], rows: &[(&str, &str)]) {
    let mut wrong = Vec::new();
    for &(path, language) in languages {
        for (statement, want) in rows {
            let got = certified(path, language, &in_function(statement));
            if got != [*want] {
                wrong.push(format!("{path} {statement:?}: want {want} got {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

fn assert_refused(languages: &[(&str, Language)], statements: &[&str]) {
    let mut wrong = Vec::new();
    for &(path, language) in languages {
        for statement in statements {
            let got = certified(path, language, &in_function(statement));
            if !got.is_empty() {
                wrong.push(format!("{path} {statement:?}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

#[test]
fn certified_shapes_and_roles() {
    let one = "t@2 <- a@3.0:argument";
    assert_rows(
        &ALL,
        &[
            (
                "const t = g(\na,\nb);",
                "t@2 <- a@3.0:argument, b@4.0:argument",
            ),
            ("let t = (g(\n(a)));", "t@2 <- a@3.1:argument"),
            ("const t = await g(\na);", one),
            ("var t = g(\na);", one),
            ("t = g(\na);", one),
            ("const t = g(h(\na));", one),
            ("const t = o.m(\na);", one),
            ("const t = this.x.m(\na);", one),
            ("const t = super.m(\na);", one),
            ("const t =\na;", "t@2 <- a@3.0:copy"),
            ("const t = await\na;", "t@2 <- a@3.0:copy"),
            (
                "const t = g(\na, a);",
                "t@2 <- a@3.0:argument, a@3.3:argument",
            ),
            ("const t = g(a,\nb); // note", "t@2 <- b@3.0:argument"),
            // Without a `;` the grammar takes the comment into the statement.
            ("const t = g(\na) // note", one),
            ("t = g(\na) // note", one),
            // A comment among the arguments is no argument.
            ("const t = g(\n/* x */ a);", "t@2 <- a@3.8:argument"),
            // A function on the line that does not repeat the name refuses nothing.
            ("const t = g(\na, () => q);", one),
        ],
    );
}

/// Only the occurrence on the listed route is a read: by its bytes.
#[test]
fn a_refused_occurrence_beside_a_certified_one_gives_nothing() {
    let first = "t@2 <- a@3.0:argument";
    assert_rows(
        &ALL,
        &[
            ("const t = g(\na, ...a);", first),
            ("const t = g(\na, a ? 1 : 2);", first),
            ("const t = g(\na, a.b);", first),
            ("const t = g(\n...a, a);", "t@2 <- a@3.6:argument"),
        ],
    );
}

#[test]
fn typed_shapes() {
    assert_rows(
        &TYPED,
        &[
            ("const t: string = g(\na);", "t@2 <- a@3.0:argument"),
            ("const t = g<string>(\na);", "t@2 <- a@3.0:argument"),
        ],
    );
}

#[test]
fn refused_shapes() {
    assert_refused(
        &ALL,
        &[
            // targets and statements
            "const {t} = g(\na);",
            "const [t] = g(\na);",
            "o.t = g(\na);",
            "this.t = g(\na);",
            "(t) = g(\na);",
            "const t = g(\na), u = 1;",
            "t += g(\na);",
            "t ||= g(\na);",
            "const t = g(\na); u();",
            "u(); const t = g(\na);",
            "const t = g(\na) /* x */;",
            "const t = g(\na); /* x */",
            "const t = g(\na) /* x */",
            "const t = g(\na) // x\n;",
            "t = g(\na) /* x */;",
            "const t = g(\na b);",
            "for (const t = g(\na);;) {}",
            "return g(\na);",
            "g(\na);",
            "const t = g(a,\n1);",
            "const t;",
            // nested writes
            "const t = g(\na, (b = 1));",
            "const t = g(\na, b++);",
            "const t = g(\na, (b += 1));",
            "const t = g(\na, () => { b = 1; });",
            "t = g(\na, (b = 1));",
            // a name in a function on its line
            "const t = g(\na, () => a);",
            "const t = g(\na, function () { return a; });",
            "const t = g(\na, class { m() { return a; } });",
            // A method of an object literal is a function too, and `{a}` in one reads `a`.
            "const t = g(\na, { m() { return a; } });",
            "const t = g(\na, { get m() { return a; } });",
            "const t = g(\na, () => ({ a }));",
            "const t = g(() => t,\na);",
            // callees and calls
            "const t = g(\n...a);",
            "const t = new K(\na);",
            "const t = g?.(\na);",
            "const t = o?.m(\na);",
            "const t = o?.n.m(\na);",
            "const t = o.m?.(\na);",
            "const t = g()(\na);",
            "const t = o[b](\na);",
            "const t = o.this.#m(\na);",
            "const t = (g)(\na);",
            "const t = import(\na);",
            "const t = g`${\na}`;",
            // routes
            "const t = `${\na}`;",
            "const t = b +\na;",
            "const t = c ?\na : b;",
            "const t = b ||\na;",
            "const t = b ??\na;",
            "const t = g(\n[a]);",
            "const t = g(\n{a});",
            "const t = g(\n{k: a});",
            "const t = g(\na.b);",
            "const t = g(\na?.b);",
            "const t = g(\na[0]);",
            "const t = g(\nthis.a);",
            "const t = g(\n() => a);",
            "const t = g(\ntypeof a);",
            "const t = g(\n!a);",
            "const t = g(\na, \n-a).x;",
            "const t = (b,\na);",
            "const t = yield\na;",
        ],
    );
}

#[test]
fn refused_typed_shapes() {
    assert_refused(
        &TYPED,
        &[
            "const t = g(\na as T);",
            "const t = g(\na!);",
            "const t = g(\na) as T;",
            "const t = g(\na satisfies T);",
            "const t = g(\na)!;",
            "const t = o!.m(\na);",
            "const t = <T>g(\na);",
        ],
    );
}

/// A statement in no function, in a class body or in a `static` block gives nothing; a method of a
/// class is a function.
#[test]
fn scopes() {
    let statement = "const t = g(\n  a);\n";
    for (path, language) in ALL {
        let run = |source: &str| certified(path, language, source);
        assert_eq!(run(statement), [""; 0], "{path}");
        assert_eq!(run("t = g(\n  a);\n"), [""; 0], "{path}");
        assert_eq!(
            run(&format!(
                "function f(a) {{\nclass C {{\n  t = g(\n    a);\n}}\n}}\n"
            )),
            [""; 0],
            "{path}"
        );
        assert_eq!(
            run(&format!("class C {{\nstatic {{\n{statement}}}\n}}\n")),
            [""; 0],
            "{path}"
        );
        for body in [
            format!("class C {{\n  m(a) {{\n{statement}}}\n}}\n"),
            format!("const h = (a) => {{\n{statement}}};\n"),
            format!("const h = function (a) {{\n{statement}}};\n"),
            format!("function* h(a) {{\n{statement}}}\n"),
            format!("const h = function* (a) {{\n{statement}}};\n"),
            format!("class C {{\nstatic {{\n  u(() => {{\n{statement}}});\n}}\n}}\n"),
        ] {
            assert_eq!(run(&body).len(), 1, "{path}: {body}");
        }
    }
}

/// A file with a parse error elsewhere still certifies a clean statement; the erroneous one not.
#[test]
fn a_parse_error_refuses_its_own_statement() {
    let source = "function f(a) {\n  const t = g(\n    a b);\n  const u = g(\n    a);\n}\n";
    for (path, language) in ALL {
        assert_eq!(
            certified(path, language, source),
            ["u@4 <- a@5.4:argument"],
            "{path}"
        );
    }
}
