//! The certificate row by row: what one statement certifies, on the syntax alone.
use super::{ValueFeedRole, WrappedValue};
use crate::ast::ParsedFile;
use crate::languages::Language;

/// `target@line <- read@line:role, ..` per certified statement.
fn certified(path: &str, language: Language, source: &str) -> Vec<String> {
    let file = ParsedFile::parse(path, source, language).unwrap();
    let show = |value: WrappedValue| {
        let reads = value.reads.iter().map(|read| {
            let role = match read.role {
                ValueFeedRole::Copy => "copy",
                ValueFeedRole::Operand => "operand",
                ValueFeedRole::Argument => "argument",
            };
            format!("{}@{}:{role}", read.path, read.line)
        });
        let reads = reads.collect::<Vec<_>>().join(", ");
        format!("{}@{} <- {reads}", value.target, value.target_line)
    };
    file.wrapped_values().into_iter().map(show).collect()
}

/// The statement in a function body; its first line is line 2.
fn python(statement: &str) -> Vec<String> {
    let body: String = statement.lines().map(|l| format!("    {l}\n")).collect();
    certified(
        "a.py",
        Language::Python,
        &format!("def f(a, b, c):\n{body}"),
    )
}

fn go(statement: &str) -> Vec<String> {
    let source = format!("package p\nfunc f(a, b, c string) {{\n{statement}\n}}\n");
    certified("a.go", Language::Go, &source)
}

#[test]
fn python_certified_shapes_and_roles() {
    let rows = [
        ("t = (\na\n)", "t@2 <- a@3:copy"),
        ("t = \\\na", "t@2 <- a@3:copy"),
        ("t = (\na\n+ b)", "t@2 <- a@3:operand, b@4:operand"),
        ("t = f(\na,\nk=b)", "t@2 <- a@3:argument, b@4:argument"),
        // The role is the outermost construct's.
        ("t = 1 + f(\na)", "t@2 <- a@3:operand"),
        ("t = f(\na + b)", "t@2 <- a@3:argument, b@3:argument"),
        ("t = await f(\na)", "t@2 <- a@3:argument"),
        ("t = (\na if b\nelse c)", "t@2 <- a@3:operand, c@4:operand"),
        ("t = (a\nor b)", "t@2 <- b@3:operand"),
        ("t = f'''\n{a!r:>4}'''", "t@2 <- a@3:operand"),
        ("t = ('x'\nf'{a}')", "t@2 <- a@3:operand"),
        ("t: str = f(\na)", "t@2 <- a@3:argument"),
        ("t += f(\na)", "t@2 <- a@3:argument"),
        (
            "a.x.y = f(\nb.z,\nc)",
            "a.x.y@2 <- b.z@3:argument, c@4:argument",
        ),
        ("t = f(a,\nb)  # note", "t@2 <- b@3:argument"),
        // A chain that goes on from a call takes in the arguments of that call.
        ("t = f(\na).g()", "t@2 <- a@3:argument"),
        ("t = f(\na).x.y", "t@2 <- a@3:argument"),
        (
            "t = (\nq.f(a)\n.g(k=b)\n.h(c)\n)",
            "t@2 <- a@3:argument, b@4:argument, c@5:argument",
        ),
        ("t = (await f(\na)).x", "t@2 <- a@3:argument"),
        ("t = 1 + f(\na).x", "t@2 <- a@3:operand"),
        // A condition passed to a call: a query builder takes in both sides.
        ("t = f(\na.x == b)", "t@2 <- a.x@3:argument, b@3:argument"),
        ("t = f(\na.x == 1)", "t@2 <- a.x@3:argument"),
        (
            "t = f(\n1 < a.x <= b)",
            "t@2 <- a.x@3:argument, b@3:argument",
        ),
        (
            "t = q.f(\n(a.x == b) & ~(a.y != c) | d\n).g()",
            "t@2 <- a.x@3:argument, a.y@3:argument, b@3:argument, c@3:argument, d@3:argument",
        ),
        // A read twice on one line is one node.
        ("t = (\na + f(a))", "t@2 <- a@3:operand"),
        // A nested scope that does not repeat the name on the line refuses nothing.
        ("t = f(\na,\nlambda q: q)", "t@2 <- a@3:argument"),
    ];
    for (statement, want) in rows {
        assert_eq!(python(statement), [want], "{statement}");
    }
}

#[test]
fn python_refused_shapes() {
    let rows = [
        // targets
        "t = u = f(\na)",
        "t, u = f(\na)",
        "(t) = f(\na)",
        "t[0] = f(\na)",
        "f(b).x = f(\na)",
        "(b\n.x) = f(\na)",
        // the read is on the target's line, or on two lines
        "t = f(a,\n1)",
        "t = f(\na\n.x)",
        // statements that share a line, are no assignment, or hold an error
        "t = f(\na); u = 1",
        "t = f(\na);",
        "u = 1; t = f(\na)",
        "if b: t = f(\na)",
        "return f(\na)",
        "t: f(\na)",
        "t = f(\na, ?)",
        // nested writes and mixed occurrences on one node
        "t = f(\na, (b := 1))",
        "t = f(\na, g(lambda: a))",
        "t = f(\na, [a for a in b])",
        "t = f(lambda: t,\na)",
        // routes
        "t = [\na]",
        "t = f(\n[a])",
        "t = '%s' % (\na,)",
        "t = {\n'k': a}",
        "t = f(\nx for x in a)",
        "t = f(\nlambda: a)",
        "t = f(\n*a)",
        "t = f(\na == 1)",
        "t = f(\na == b)",
        "t = f(\na is b)",
        "t = f(\na.x is b)",
        "t = f(\na.x in b)",
        "t = f(\na.x == b in c)",
        "t = f(\na not in b)",
        "t = f(\nnot a)",
        "t = f(\n~a.g())",
        "t = f(\nk=a.x == b)",
        "t = (\na.x == b)",
        "t = f(\n**a)",
        "t = f(\na[0])",
        "t = f(\nb[a])",
        "t = f(\na.g())",
        // a chain that starts at no call, a callee that is called, and a receiver by name
        "t = [\na].g()",
        "t = (a\n+ b).g()",
        "t = f(\na)()",
        "t = f(\na)[0].g()",
        "t = (a\n.b.g())",
        "t = f(\n-a)",
        "t = (1 if\na else 2)",
        "t = (\na\nor 1)",
        "t = f'''{b:{\na}}'''",
        "t = (yield\na)",
        "t = len(\na)",
        "t = isinstance(\na, b)",
        "for t in f(\na): pass",
        "with f(\na) as t: pass",
        "del a",
    ];
    for statement in rows {
        assert_eq!(python(statement), [""; 0], "{statement}");
    }
}

#[test]
fn python_scopes() {
    let run = |source| certified("a.py", Language::Python, source);
    // No function, no owner; a class body's names are not the function's.
    assert_eq!(run("t = f(\n    a)\n"), [""; 0]);
    assert_eq!(
        run("def f(a):\n    class C:\n        t = g(\n            a)\n"),
        [""; 0]
    );
    assert_eq!(
        run("class C:\n    def f(self, a):\n        t = g(\n            a)\n"),
        ["t@3 <- a@4:argument"]
    );
}

#[test]
fn go_certified_shapes_and_roles() {
    let rows = [
        ("t := f(\na,\n)", "t@3 <- a@4:argument"),
        ("t = \"x\" +\na", "t@3 <- a@4:operand"),
        ("t += f(\na)", "t@3 <- a@4:argument"),
        ("var t = f(\na)", "t@3 <- a@4:argument"),
        ("var t string = f(\na) // note", "t@3 <- a@4:argument"),
        ("t := f(\na).(string)", "t@3 <- a@4:argument"),
        ("a.X.Y =\nb.Z", "a.X.Y@3 <- b.Z@4:copy"),
        ("t := f(\nT(a))", "t@3 <- a@4:argument"),
        ("t := f(\na).G()", "t@3 <- a@4:argument"),
        ("t := f(\na).X.Y", "t@3 <- a@4:argument"),
        ("t := q.\nF(a).\nG(b)", "t@3 <- a@4:argument, b@5:argument"),
        (
            "t := func() int {\nu := f(\na)\nreturn u\n}",
            "u@4 <- a@5:argument",
        ),
    ];
    for (statement, want) in rows {
        assert_eq!(go(statement), [want], "{statement}");
    }
}

#[test]
fn go_type_assertion_inside_a_chain_feeds_the_result() {
    assert_eq!(go("t := f(\na,\n).(T).G()"), ["t@3 <- a@4:argument"]);
    assert!(go("t := f(\na,\n)[0].(T).G()").is_empty());
}

#[test]
fn go_refused_shapes() {
    let rows = [
        // targets
        "t, err := f(\na)",
        "t, _ := f(\na)",
        "_ = f(\na)",
        "(t) = f(\na)",
        "t, u := a,\nb",
        "t[0] = f(\na)",
        "*t = f(\na)",
        "var t, u = f(\na)",
        "var (\nt = f(\na)\n)",
        "const t = f(\na)",
        // statements that share a line
        "t := f(\na); u := 1",
        "if t := f(\na); t != \"\" {\n}",
        "t := f(\na) /* x */",
        "for t := range f(\na) {\n}",
        "return f(\na)",
        // mixed occurrences on one node
        "t := f(\na, func(a string) {})",
        // routes
        "t := f(\n[]string{a})",
        "t := T{\nX: a}",
        "t := T{\na: b}",
        "t := f(\nfunc() string { return a })",
        "t := f(\na...)",
        "t := f(\n&a)",
        "t := f(\n*a)",
        "t := f(\n-a)",
        "t := f(\n<-a)",
        "t := f(\na[0])",
        "t := f(\n[]byte(a))",
        // Read as a conversion to a generic type.
        "t := f[int](\na)",
        "t := f(\na == b)",
        "t := f(\na && b)",
        "t := f(\na.G())",
        "t := T{\na}.G()",
        "t := f(\na)()",
        "t := f(\na)[0].G()",
        "t := a.\nB.G()",
        "t := f(\ntrue, nil, iota)",
        "t := len(\na)",
        "t := unsafe.Sizeof(\na)",
        "t := new(\na)",
        "switch t := f(\na).(type) {\n}",
    ];
    for statement in rows {
        assert_eq!(go(statement), [""; 0], "{statement}");
    }
}

/// Go ends a statement at a line break where Tree-sitter may read on: no answer in such a file.
#[test]
fn go_file_without_boundary_agreement_gives_nothing() {
    let agreed = "package p\nfunc f(a string) {\n\tt := g(\n\t\ta,\n\t)\n\tuse(t)\n}\n";
    assert_eq!(certified("a.go", Language::Go, agreed).len(), 1);
    let broken = format!("{agreed}var x = 1\x0c\nvar y = 2\n");
    let file = ParsedFile::parse("a.go", &broken, Language::Go).unwrap();
    assert!(!file.go_boundary_agreed());
    assert_eq!(certified("a.go", Language::Go, &broken), [""; 0]);
}

#[test]
fn other_languages_have_no_tables() {
    let source = "function f(a) {\n  const t = g(\n    a,\n  );\n}\n";
    assert_eq!(certified("a.js", Language::JavaScript, source), [""; 0]);
}
