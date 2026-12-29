//! Nested classes of one name (#529). `!` marks a certain target.

use super::super::member_calls::tests::targets;

/// `A` and `B` with an `Iterator` each; `own` stands in the one of `A`, `other` in that of `B`.
fn program(own: &str, other: &str) -> String {
    format!("class A {{\n class Iterator {{\n{own}\n }};\n}};\nclass B {{\n class Iterator {{\n{other}\n }};\n}};\n")
}

const CALLS: &str = "  bool AtEnd() const { return true; }\n  void Next(const Iterator* other) { if (AtEnd()) { other->AtEnd(); } }";

#[test]
fn cpp_nested_requires_its_own_method_body_and_a_baseless_head() {
    let own = "  static bool AtEnd(int) { return true; }";
    let other = "  static bool AtEnd(int) { return false; }";
    let direct = format!("{own}\n  bool go() {{ return AtEnd(1); }}");
    let with = |body: &str| program(body, other);
    let derived =
        |body: &str| with(body).replacen("class Iterator {", "class Iterator : B::Iterator {", 1);
    let rows = [
        ("body control", with(&direct), &["a.h:3"][..]),
        ("base", derived(&direct), &["a.h:3", "a.h:9"][..]),
        ("head error", with(&direct).replacen("class Iterator {", "class Iterator EXPORT {", 1), &["a.h:3", "a.h:9"]),
        ("blanked head macro", with(&direct).replacen("class Iterator {", "class EXPORT Iterator {", 1), &["a.h:3", "a.h:9"]),
        ("trailing return", with(&format!("  auto go() -> decltype(AtEnd(1)) {{ return true; }}\n{own}")), &["a.h:4", "a.h:9"]),
        ("default argument", with(&format!("{own}\n  bool go(bool x = AtEnd(1)) {{ return x; }}")), &["a.h:3", "a.h:9"]),
        ("noexcept", with(&format!("{own}\n  bool go() noexcept(noexcept(AtEnd(1))) {{ return true; }}")), &["a.h:3", "a.h:9"]),
        ("local class", with(&format!("{own}\n  bool go() {{ struct Local {{ bool invoke() {{ return AtEnd(1); }} }}; return Local{{}}.invoke(); }}")), &["a.h:3", "a.h:9"]),
        ("lambda", with(&format!("{own}\n  bool go() {{ return [] {{ return AtEnd(1); }}(); }}")), &["a.h:3", "a.h:9"]),
        ("IMPORT_ATEND", format!("#define IMPORT_ATEND(Base) using Base::AtEnd;\n{}", derived(&format!("{own}\n  IMPORT_ATEND(B::Iterator);\n  bool go() {{ return AtEnd(1); }}"))), &["a.h:11", "a.h:4"]),
    ];
    let failures: Vec<_> = rows
        .into_iter()
        .filter_map(|(row, text, expected)| {
            let found = targets(&[("a.h", &text)], "AtEnd(1)");
            (found != expected).then(|| format!("{row}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_bare_call_stays_in_its_own_nested_class() {
    let plain = program(CALLS, "  bool AtEnd() const { return true; }");
    let derived = plain.replacen("class Iterator {", "class Iterator : B::Iterator {", 1);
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
            "a base keeps both candidates",
            derived.clone(),
            "AtEnd()",
            &["a.h:3", "a.h:9"],
        ),
        (
            "brought in",
            derived.replace("  void Next", "  using B::Iterator::AtEnd; void Next"),
            "AtEnd()",
            &["a.h:3", "a.h:9"],
        ),
        (
            "brought in under a condition",
            derived.replace(
                "  void Next",
                "\n#ifdef USE\n  using B::Iterator::AtEnd;\n#endif\n  void Next",
            ),
            "AtEnd()",
            &["a.h:13", "a.h:3"],
        ),
        (
            "brought in by a macro",
            derived.replace("  void Next", "  IMPORT;\n  void Next"),
            "AtEnd()",
            &["a.h:10", "a.h:3"],
        ),
        (
            "brought in by a file",
            derived.replace("  void Next", "\n#include \"more.inc\"\n  void Next"),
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
            &["a.h:4"],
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
