//! Taint findings after a JS constant-true loop (#1096 fold 1, #797). The flat walk admits a sink only on a line
//! the CFG reaches from the source: when the loop's header exit is left out although the way out it stood in for is
//! not drawn, a true `taint_sink` finding disappears. Rows marked `control` pass before the fold too.
use crate::common::*;

/// The `taint_sink` lines of `f(req, s)`: `const cmd = req.body.cmd;` on line 2 (the changed line), `body` from
/// line 3, then `exec(cmd);`. Returns the lines and the sink's line.
fn sinks_after(body: &str) -> (BTreeSet<usize>, usize) {
    sinks_in(Language::JavaScript, body)
}

fn sinks_in(language: Language, body: &str) -> (BTreeSet<usize>, usize) {
    let name = match language {
        Language::TypeScript => "a.ts",
        Language::Tsx => "a.tsx",
        _ => "a.js",
    };
    let source =
        format!("function f(req, s) {{\n  const cmd = req.body.cmd;\n{body}  exec(cmd);\n}}\n");
    let sink = 3 + body.lines().count();
    let parsed = ParsedFile::parse(name, &source, language).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{source}");
    let files = BTreeMap::from([(name.to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: name.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([2]),
        }],
    };
    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        None,
    )
    .unwrap();
    let lines = result
        .findings
        .iter()
        .filter(|f| f.category.as_deref() == Some("taint_sink"))
        .map(|f| f.line)
        .collect();
    (lines, sink)
}

fn assert_reported(rows: &[(&str, &str)]) {
    let lost: Vec<&str> = rows
        .iter()
        .filter(|(_, body)| {
            let (lines, sink) = sinks_after(body);
            lines != BTreeSet::from([sink])
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        lost.is_empty(),
        "sink after the loop not reported: {lost:?}"
    );
}

#[test]
fn test_javascript_taint_sink_after_a_constant_loop_with_a_switch() {
    assert_reported(&[
        ("break after a switch left through `default`", "  while (true) {\n    switch (s.next()) {\n      case 1:\n        continue;\n      default:\n        s.step();\n    }\n    break;\n  }\n"),
        ("labeled break in a later case", "  outer: while (true) {\n    switch (s.next()) {\n      case 1:\n        s.step();\n        break;\n      case 2:\n        break outer;\n    }\n  }\n"),
        ("`for (;;)`, `continue` in the first case", "  outer: for (;;) {\n    switch (s.next()) {\n      case 1:\n        continue;\n      case 2:\n        break outer;\n    }\n  }\n"),
        ("break after a switch whose later case breaks", "  while (true) {\n    switch (s.next()) {\n      case 1:\n        return;\n      case 2:\n        break;\n    }\n    break;\n  }\n"),
        ("`default` ending in `break`", "  while (true) {\n    switch (s.next()) {\n      case 1:\n        return;\n      default:\n        s.step();\n        break;\n    }\n    break;\n  }\n"),
        ("no `default`, every case returns", "  while (true) {\n    switch (s.next()) {\n      case 1:\n        return;\n      case 2:\n        return;\n    }\n    break;\n  }\n"),
        ("scanner loop", "  while (true) {\n    switch (s.next()) {\n      case 1:\n        continue;\n      case 2:\n        s.step();\n        break;\n      default:\n        break;\n    }\n    break;\n  }\n"),
        ("`do`..`while (true)`", "  do {\n    switch (s.next()) {\n      case 1:\n        continue;\n      default:\n        s.step();\n    }\n    break;\n  } while (true);\n"),
    ]);
}

#[test]
fn test_javascript_taint_sink_after_a_constant_loop_left_by_an_escaped_label() {
    assert_reported(&[
        (
            "escaped jump",
            "  outer: while (true) {\n    s.step();\n    if (s.done()) break \\u006futer;\n  }\n",
        ),
        (
            "escaped jump, braced",
            "  outer: while (true) {\n    s.step();\n    if (s.done()) break \\u{6f}uter;\n  }\n",
        ),
        (
            "escaped declaration",
            "  \\u006futer: while (true) {\n    s.step();\n    if (s.done()) break outer;\n  }\n",
        ),
    ]);
}

/// The route to the sink does not enter the loop, but the CFG draws it only through the loop's exit.
#[test]
fn test_javascript_taint_sink_beside_a_constant_loop() {
    assert_reported(&[
        ("empty first arm", "  if (s.more()) {\n  } else {\n    while (true) {\n      if (s.done()) return;\n    }\n  }\n"),
        ("labeled block", "  lab: {\n    if (s.done()) break lab;\n    while (true) {\n      if (s.next()) return;\n    }\n  }\n"),
        ("switch in the other arm", "  if (s.more()) {\n    while (true) {\n      if (s.done()) return;\n    }\n  } else {\n    switch (s.next()) {\n      case 1:\n        s.step();\n        break;\n      case 2:\n        s.skip();\n        break;\n    }\n  }\n"),
        ("loop in the first case", "  switch (s.next()) {\n    case 1:\n      while (true) {\n        if (s.done()) return;\n      }\n    case 2:\n      s.step();\n  }\n"),
    ]);
}

/// #1096 fold 2: the only way to the `break` is an arm whose end the CFG does not draw.
#[test]
fn test_js_ts_taint_sink_after_a_constant_loop_with_an_undrawn_arm() {
    let rows = [
        ("unbraced first arm", "  while (true) {\n    if (s.done())\n      void s.step();\n    else\n      return 0;\n    break;\n  }\n"),
        ("arm holding an empty block", "  while (true) {\n    if (s.done()) {\n      {}\n    } else {\n      return 0;\n    }\n    break;\n  }\n"),
        ("unbraced `else if` chain", "  while (true) {\n    if (s.done())\n      void s.step();\n    else if (s.more())\n      continue;\n    else\n      return 0;\n    break;\n  }\n"),
    ];
    for language in [Language::JavaScript, Language::TypeScript, Language::Tsx] {
        for (name, body) in rows {
            let (lines, sink) = sinks_in(language, body);
            assert_eq!(lines, BTreeSet::from([sink]), "{name} {language:?}");
        }
    }
}

/// control: a drawn way out keeps the finding, and the code after a loop left only by `return` never runs.
#[test]
fn test_javascript_taint_sink_after_a_constant_loop_controls() {
    assert_reported(&[
        ("plain break", "  while (true) {\n    s.step();\n    if (s.done()) break;\n  }\n"),
        ("two-way loop with a switch", "  while (s.more()) {\n    switch (s.next()) {\n      case 1:\n        continue;\n      default:\n        s.step();\n    }\n    break;\n  }\n"),
        ("loop in the `else` arm", "  if (s.more()) {\n    if (s.next()) {\n      s.step();\n    }\n  } else {\n    while (true) {\n      if (s.done()) return;\n    }\n  }\n"),
        ("loop inside a case", "  switch (s.next()) {\n    case 1:\n      while (true) {\n        if (s.done()) break;\n      }\n  }\n"),
    ]);
    let (lines, _) =
        sinks_after("  while (true) {\n    s.step();\n    if (s.done()) return;\n  }\n");
    assert!(lines.is_empty(), "dead code after the loop: {lines:?}");
}
