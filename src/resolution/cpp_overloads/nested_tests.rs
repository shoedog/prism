//! Nested classes of one name (#529). `!` marks a certain target.

use super::super::member_calls::tests::targets;

/// `A` and `B` with an `Iterator` each; `own` stands in the one of `A`, `other` in that of `B`.
fn program(own: &str, other: &str) -> String {
    format!("class A {{\n class Iterator {{\n{own}\n }};\n}};\nclass B {{\n class Iterator {{\n{other}\n }};\n}};\n")
}

const CALLS: &str = "  bool AtEnd() const { return true; }\n  void Next(const Iterator* other) { if (AtEnd()) { other->AtEnd(); } }";

#[test]
fn a_bare_call_stays_in_its_own_nested_class() {
    let plain = program(CALLS, "  bool AtEnd() const { return true; }");
    let failures: Vec<_> = [
        (
            "two outer classes",
            plain.clone(),
            "AtEnd()",
            &["a.h:3"][..],
        ),
        // The class of a receiver is not known.
        (
            "a receiver",
            plain.clone(),
            "other->AtEnd()",
            &["a.h:3", "a.h:9"],
        ),
        (
            "a base of the same name is hidden",
            plain.replace(
                "class Iterator {\n  bool AtEnd() const { return true; }\n  void",
                "class Iterator : B::Iterator {\n  bool AtEnd() const { return true; }\n  void",
            ),
            "AtEnd()",
            &["a.h:3"],
        ),
        (
            "brought in",
            plain.replace("  void Next", "  using B::Iterator::AtEnd; void Next"),
            "AtEnd()",
            &["a.h:3", "a.h:9"],
        ),
        (
            "brought in under a condition",
            plain.replace(
                "  void Next",
                "\n#ifdef USE\n  using B::Iterator::AtEnd;\n#endif\n  void Next",
            ),
            "AtEnd()",
            &["a.h:13", "a.h:3"],
        ),
        (
            "brought in by a macro",
            plain.replace("  void Next", "  IMPORT;\n  void Next"),
            "AtEnd()",
            &["a.h:10", "a.h:3"],
        ),
        (
            "brought in by a file",
            plain.replace("  void Next", "\n#include \"more.inc\"\n  void Next"),
            "AtEnd()",
            &["a.h:11", "a.h:3"],
        ),
        (
            "the own one under a condition",
            plain.replacen(
                "  bool AtEnd() const { return true; }",
                "#if X\n  bool AtEnd() const { return true; }\n#endif",
                1,
            ),
            "AtEnd()",
            &["a.h:11", "a.h:4"],
        ),
        (
            "not in the own class",
            plain.replacen("AtEnd() const", "End() const", 1),
            "AtEnd()",
            &["a.h:9!"],
        ),
        (
            "an overload stays",
            plain.replacen(
                "  bool AtEnd()",
                "  bool AtEnd(int a) const { return true; }\n  bool AtEnd()",
                1,
            ),
            "AtEnd()",
            &["a.h:3", "a.h:4"],
        ),
        (
            "a class that is not nested",
            format!("{plain}class Iterator {{\n bool AtEnd() const {{ return true; }}\n}};\n"),
            "AtEnd()",
            &["a.h:13", "a.h:3"],
        ),
        (
            "one class in two namespaces",
            format!("namespace m {{\n{plain}}}\nnamespace n {{\n{plain}}}\n"),
            "AtEnd()",
            &["a.h:17", "a.h:4"],
        ),
        (
            "a class in a function",
            plain
                .replace("class B {", "void g() {")
                .replacen("};\n};\n", "};\n}\n", 2),
            "AtEnd()",
            &["a.h:3", "a.h:9"],
        ),
        (
            "templates",
            plain
                .replace("class A", "template <class T>\nclass A")
                .replace("class B", "template <class T>\nclass B"),
            "AtEnd()",
            &["a.h:4"],
        ),
    ]
    .into_iter()
    .filter_map(|(name, text, call, expected)| {
        let found = targets(&[("a.h", &text)], call);
        (found != *expected).then(|| format!("{name}: {found:?} != {expected:?}"))
    })
    .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
