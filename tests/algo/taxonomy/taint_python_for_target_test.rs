//! Taint through Python `for` targets (Refs #1085, design D2a, `fixtures/for-target`).
//! Rows marked `control` pass on the base too; `known_limit` rows pin flows this slice keeps lost.
use crate::common::*;

fn taint_sink_lines(source: &str, diff_lines: &[usize]) -> BTreeSet<usize> {
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let files = BTreeMap::from([("a.py".to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: "a.py".to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: diff_lines.iter().copied().collect(),
        }],
    };
    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        None,
    )
    .unwrap();
    result
        .findings
        .iter()
        .filter(|f| f.category.as_deref() == Some("taint_sink"))
        .map(|f| f.line)
        .collect()
}

/// `fixtures/for-target/a.py`, diff lines 6, 12, 17, 23, 29.
const FOR_TARGET: &str = r#"import os
from flask import request


def loop_sink():
    cmds = request.args.getlist("c")
    for cmd in cmds:
        os.system(cmd)


def direct_sink():
    cmd = request.args.get("c")
    os.system(cmd)


def tuple_loop():
    items = request.form.items()
    for key, value in items:
        os.system(value)


def comp_sink():
    cmds = request.args.getlist("c")
    out = [os.system(c) for c in cmds]
    return out


def with_sink():
    path = request.args.get("p")
    with open(path) as fh:
        data = fh.read()
    os.system(data)
"#;

#[test]
fn test_python_taint_for_target_fixture_has_five_sinks() {
    let sinks = taint_sink_lines(FOR_TARGET, &[6, 12, 17, 23, 29]);
    assert_eq!(sinks, BTreeSet::from([8, 13, 19, 24, 32]), "{sinks:?}");
}

const ASYNC_FOR: &str = r#"import os
from flask import request


async def loop_sink():
    cmds = request.args.getlist("c")
    async for cmd in cmds:
        os.system(cmd)
"#;

#[test]
fn test_python_taint_async_for_target_reaches_sink() {
    let sinks = taint_sink_lines(ASYNC_FOR, &[6]);
    assert_eq!(sinks, BTreeSet::from([8]), "{sinks:?}");
}

/// A header whose iterable is read on other lines than the target, beside the plain multi-line
/// assignment, and the one-line forms of both.
const SPLIT: &str = r#"import os
from flask import request


def ml_assign(b):
    cmd = request.args.get("c")
    x = wrap(
        cmd,
        b
    )
    os.system(x)


def ml_for(b):
    cmd = request.args.get("c")
    for x in wrap(
        cmd,
        b
    ):
        os.system(x)


def one_line_assign(b):
    cmd = request.args.get("c")
    x = wrap(cmd, b)
    os.system(x)


def one_line_for(b):
    cmd = request.args.get("c")
    for x in wrap(cmd, b):
        os.system(x)
"#;

#[test]
fn test_python_taint_control_one_line_assign_reaches_sink() {
    assert!(taint_sink_lines(SPLIT, &[24]).contains(&26));
}

#[test]
fn test_python_taint_one_line_for_header_reaches_sink() {
    assert!(taint_sink_lines(SPLIT, &[30]).contains(&32));
}

/// The wrapped-assignment hop (`src/cpg/value_feed.rs`) joins the read of `cmd` to `x` two lines up.
#[test]
fn test_python_taint_multi_line_assign_reaches_sink() {
    let sinks = taint_sink_lines(SPLIT, &[6]);
    assert!(sinks.contains(&11), "{sinks:?}");
}

#[test]
fn test_python_taint_control_known_limit_multi_line_header_loses_the_flow() {
    // Existing limit: the walk joins a read to a def only on the same line, except in a wrapped
    // assignment; the read of `cmd` sits on a later line than the def of `x`. Not fixed here.
    let sinks = taint_sink_lines(SPLIT, &[15]);
    assert!(!sinks.contains(&20), "{sinks:?}");
}

/// A parenthesized tuple target split over lines, beside the same split tuple assignment.
const SPLIT_TUPLE: &str = r#"import os
from flask import request


def assign_first():
    pair = request.args.get("c")
    (k,
     v) = pair
    os.system(k)


def assign_second():
    pair = request.args.get("c")
    (k,
     v) = pair
    os.system(v)


def for_first():
    pairs = request.args.items()
    for (k,
         v) in pairs:
        os.system(k)


def for_second():
    pairs = request.args.items()
    for (k,
         v) in pairs:
        os.system(v)
"#;

#[test]
fn test_python_taint_control_split_tuple_assign_second_name_reaches_sink() {
    assert!(taint_sink_lines(SPLIT_TUPLE, &[13]).contains(&16));
}

#[test]
fn test_python_taint_split_tuple_for_second_name_reaches_sink() {
    assert!(taint_sink_lines(SPLIT_TUPLE, &[27]).contains(&30));
}

#[test]
fn test_python_taint_control_known_limit_split_tuple_first_name_loses_the_flow() {
    // As for the assignment: `k` is defined on the line above the iterable's read.
    let sinks = taint_sink_lines(SPLIT_TUPLE, &[6, 20]);
    assert!(!sinks.contains(&9) && !sinks.contains(&23), "{sinks:?}");
}

/// PR #1111 review 2 finding 2 (sol), a known limit of the statement-span track (#1093): the
/// walk's same-line hop joins any read on a line to every def on that line, and the new header
/// defs give it more defs to join. Each sink below is a false flow (`item` never holds `key`).
const SAME_LINE_HEADER: &str = r#"import os
from flask import request


def subscript_target():
    key = request.args.get("k")
    box = [None, None]
    for item, box[key] in [(0, 1)]:
        os.system(item)


def inline_suite():
    key = request.args.get("k")
    for item in (0,): note(key)
    os.system(item)


def destructured_sibling():
    key = request.args.get("k")
    for item, _ in [(0, key)]:
        os.system(item)


def import_sibling():
    key = request.args.get("k")
    import math as item; note(key)
    os.system(item)
"#;

#[test]
fn known_limit_same_line_header_subscript_target_joins_the_key_read() {
    assert!(taint_sink_lines(SAME_LINE_HEADER, &[6]).contains(&9));
}

#[test]
fn known_limit_same_line_header_inline_suite_joins_the_body_read() {
    assert!(taint_sink_lines(SAME_LINE_HEADER, &[13]).contains(&15));
}

#[test]
fn known_limit_same_line_header_destructured_sibling_joins_the_other_component() {
    assert!(taint_sink_lines(SAME_LINE_HEADER, &[19]).contains(&21));
}

#[test]
fn known_limit_same_line_header_import_sibling_joins_the_statement_beside_it() {
    assert!(taint_sink_lines(SAME_LINE_HEADER, &[25]).contains(&27));
}
