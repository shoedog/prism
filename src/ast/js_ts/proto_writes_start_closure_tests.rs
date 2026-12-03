//! Receiver-start walk branches that no matrix row reaches. Each probe edits the allow-list walk
//! of `tests/proto_writes_matrix/starts` (the `allow` template of `run.mjs`) and pins the grade of
//! its final store; a grade other than `sufficient` is the conservative refusal of a start the
//! walk cannot prove fresh.
use super::proto_writes::GuardState;
use crate::{ast::ParsedFile, languages::Language};

/// The `allow` template with hooks: `TOP` before the function, `PRE` before the allow-list,
/// `MID` after the start, `POST` before the store.
fn source(hooks: &[(&str, &str)]) -> String {
    let mut text = String::from(
        "@TOP@function set(root, path, value) {\n  @PRE@const allowed = new Set([\"settings\"]);\n  \
         const keys = path.split(\".\");\n  let cursor@START@;\n  @MID@for (const key of keys.slice(0, -1)) {\n    \
         if (!allowed.has(key)) return root;\n    cursor = cursor[key];\n    if (cursor == null) return root;\n  }\n  \
         @POST@cursor[keys[keys.length - 1]] = value;\n  return root;\n}\n\nmodule.exports = set;\n",
    );
    for slot in ["TOP", "PRE", "START", "MID", "POST"] {
        let fill = hooks
            .iter()
            .find(|(name, _)| *name == slot)
            .map_or(if slot == "START" { " = root" } else { "" }, |(_, code)| {
                *code
            });
        text = text.replace(&format!("@{slot}@"), fill);
    }
    text
}

/// The grade of the one fact of the final store.
fn grade(text: &str) -> GuardState {
    let file = ParsedFile::parse("probe.js", text, Language::JavaScript).unwrap();
    let line = text
        .lines()
        .position(|line| line.contains("cursor[keys[keys.length - 1]] = value"))
        .unwrap()
        + 1;
    let facts = file.js_ts_proto_writes();
    let grades: Vec<_> = facts
        .iter()
        .filter(|fact| fact.line == line)
        .map(|fact| fact.guard)
        .collect();
    assert_eq!(grades.len(), 1, "{grades:?} in\n{text}");
    grades[0]
}

fn deep(inner: &str) -> String {
    format!("{}{inner}{}", "(".repeat(130), ")".repeat(130))
}

fn check(name: &str, hooks: &[(&str, &str)], want: GuardState) {
    assert_eq!(grade(&source(hooks)), want, "{name}");
}

#[test]
fn the_control_and_the_harmless_reads_stay_sufficient() {
    use GuardState::Sufficient;
    check("base", &[], Sufficient);
    // A membership test on the local `Set` reads the value and keeps nothing of it.
    check(
        "has",
        &[("POST", "if (allowed.has(cursor)) return root;\n  ")],
        Sufficient,
    );
    check(
        "bag_only_called",
        &[
            ("PRE", "const bag = new Set();\n  "),
            (
                "POST",
                "if (bag.has(cursor)) return root;\n  bag.add(1);\n  ",
            ),
        ],
        Sufficient,
    );
    // A shadowing binding of the set's name is another variable, not a use of it.
    check(
        "has_shadow",
        &[(
            "POST",
            "if (allowed.has(cursor)) return root;\n  const f = (allowed) => allowed.size;\n  ",
        )],
        Sufficient,
    );
    // A key position and an earlier operand of a sequence only read the value.
    check("key_read", &[("POST", "table[cursor];\n  ")], Sufficient);
    check("sequence_last", &[("POST", "(0, cursor);\n  ")], Sufficient);
}

#[test]
fn a_start_the_walk_cannot_account_for_is_partial() {
    use GuardState::Partial;
    // More than 128 ancestors between an occurrence and its scope is no proof.
    let deep_start = format!("const t = {};\n  ", deep("cursor"));
    check("deep_cursor", &[("POST", &deep_start)], Partial);
    let deep_set = format!(
        "if (allowed.has(cursor)) return root;\n  const t = {};\n  ",
        deep("allowed")
    );
    check("deep_set", &[("POST", &deep_set)], Partial);
    // The membership test holds only when every other use of the set is a method call.
    check(
        "set_escapes",
        &[(
            "POST",
            "if (allowed.has(cursor)) return root;\n  sink(allowed);\n  ",
        )],
        Partial,
    );
    // The same holds for a set that is not the guard's allow-list.
    let bag_escapes = "if (bag.has(cursor)) return root;\n  sink(bag);\n  ";
    check(
        "bag_escapes",
        &[("PRE", "const bag = new Set();\n  "), ("POST", bag_escapes)],
        Partial,
    );
    let bag_deep = format!(
        "if (bag.has(cursor)) return root;\n  const t = {};\n  ",
        deep("bag")
    );
    check(
        "bag_deep",
        &[("PRE", "const bag = new Set();\n  "), ("POST", &bag_deep)],
        Partial,
    );
    // ... and only for a local built by the native `Set`.
    for (name, pre, test) in [
        ("call_collection", "", "getSet().has(cursor)"),
        ("param_collection", "", "path.has(cursor)"),
        ("array_collection", "const bag = [];\n  ", "bag.has(cursor)"),
    ] {
        let post = format!("if ({test}) return root;\n  ");
        check(name, &[("PRE", pre), ("POST", &post)], Partial);
    }
    // Only the listed natives carry a value without keeping it, and `Object.assign` only into a
    // plain object.
    check("freeze", &[("POST", "Object.freeze(cursor);\n  ")], Partial);
    check(
        "assign_into_call",
        &[("POST", "Object.assign(make(), cursor);\n  ")],
        Partial,
    );
    check(
        "assign_into_create_with_properties",
        &[(
            "POST",
            "Object.assign(Object.create(null, {}), cursor);\n  ",
        )],
        Partial,
    );
    // A binding another function writes, or one nothing writes, has no complete write list.
    check(
        "start_captured",
        &[("POST", "const f = () => { cursor = value; };\n  ")],
        Partial,
    );
    check(
        "holder_captured",
        &[(
            "POST",
            "let h = cursor; const f = () => { h = value; };\n  ",
        )],
        Partial,
    );
    check("start_never_written", &[("START", "")], Partial);
}
