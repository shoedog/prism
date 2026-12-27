//! The shapes of the `useState` syntax that `taint-reaches` admits, and the reads it takes for
//! first-render reads.

use std::collections::BTreeSet;

use super::ReactState;
use crate::ast::ParsedFile;
use crate::languages::Language;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("a.jsx", source, Language::JavaScript).unwrap()
}

/// Each admitted setter call as its line and its names, in byte order.
fn calls(parsed: &ParsedFile, react: &ReactState) -> Vec<(usize, Vec<String>)> {
    react
        .setters
        .iter()
        .map(|call| {
            let line = parsed.source[..react.pairs[call.pair].owner.1]
                .lines()
                .count();
            let names = call.names.iter().map(|name| {
                let mut path = vec![name.base.clone()];
                path.extend(name.fields.clone());
                path.join(".")
            });
            let at = call.names.first().map_or(line, |name| name.line);
            (at, names.collect())
        })
        .collect()
}

#[test]
fn a_setter_call_takes_the_names_that_stand_in_a_display_as_values() {
    let parsed = parse(
        "import { useState } from \"react\";
function A() {
  const [x, setX] = useState(0);
  setX({ k: p, m() {}, ...q.r, [c]: d });
  setX([a1, b1 || c1, d1 ?? e1, f1 && g1, h1 + i1]);
  setX(`${t} ${u.v}`);
  setX({ s: this.w, n: this, i: arr[0], j: call(j1), k: new K(k1), l: !m });
  setX([cond ? y : z, (o), () => fn, tag`${no}`]);
  setX(cond ? y : z);
  setX({ a: two }, 2);
  setX(...rest);
  setX();
  o.setX({ a: member });
  { const setX = other; setX({ a: shadowed }); }
}
",
    );
    let found = calls(&parsed, &parsed.js_ts_react_state());
    let names = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found,
        [
            (4, names(&["p", "q.r", "d"])),
            (5, names(&["a1", "b1", "c1", "d1", "e1", "g1"])),
            (6, names(&["t", "u.v"])),
            (7, names(&["this.w"])),
            (8, names(&["y", "z", "o"])),
        ]
    );
}

#[test]
fn a_pair_needs_two_names_and_the_use_state_of_react() {
    let parsed = parse(
        "import React, { useState as make } from \"react\";
import * as R from \"react\";
import other from \"preact\";
function A() {
  const [a, setA] = make(0);
  const [b, setB] = React.useState(0);
  const [c, setC,] = R.useState(0);
  const [d, d] = make(0);
  const [e, setE] = other.useState(0);
  const [f, setF] = a.React.useState(0);
  const [g, setG] = (0, make)(0);
  const [h, setH] = React.useReducer(0);
  const [i] = make(0);
  const [, setJ] = make(0);
  const [k, setK, l] = make(0);
  let [m, setM] = make(0);
}
",
    );
    let pairs: Vec<_> = parsed
        .js_ts_react_state()
        .pairs
        .into_iter()
        .map(|pair| pair.state_name)
        .collect();
    assert_eq!(pairs, ["a", "b", "c"]);
}

#[test]
fn a_first_render_read_is_in_a_react_hook_callback_with_no_dependencies() {
    let parsed = parse(
        "import { useState, useEffect, useMemo, useCallback } from \"react\";
function A() {
  const [x, setX] = useState(0);
  useEffect((() => x), []);
  const f = () => x;
  useEffect(() => x, [x]);
  useEffect(other, () => x, []);
  useMemo(() => x, [/* none */]);
  useMemo(() => x, []); x;
  useCallback(() => () => x, []);
  register(() => x, []);
  useEffect(() => x);
}
",
    );
    let state = parsed.js_ts_react_state().pairs[0].state;
    assert_eq!(
        parsed.js_ts_first_render_lines(state),
        BTreeSet::from([4, 8, 10])
    );
}

#[test]
fn a_file_without_the_text_or_the_family_has_no_state() {
    let without = parse("import { a } from \"react\";\nfunction A() { a(); }\n");
    assert_eq!(without.js_ts_react_state(), ReactState::default());
    let python = ParsedFile::parse("a.py", "x = useState(0)\n", Language::Python).unwrap();
    assert_eq!(python.js_ts_react_state(), ReactState::default());
}

#[test]
fn review_round_one_line_matching_requires_a_declaration() {
    let parsed = parse(
        r#"import { useState } from "react";
function Page(v) {
  const [x, setX] = useState({});
  console.log(this.text, v); setX({ text: this.text, copy: v });
}
"#,
    );
    let react = parsed.js_ts_react_state();
    let names: Vec<_> = react.setters[0]
        .names
        .iter()
        .map(|name| (name.base.as_str(), name.one_binding))
        .collect();
    assert_eq!(names, [("this", false), ("v", true)]);
}

#[test]
fn review_round_one_empty_dependency_wrappers() {
    let cases = [
        ("(useEffect)((() => x), ([]));", true),
        ("useEffect((() => x) as EffectCallback, [] as const);", true),
        (
            "useEffect((() => x) satisfies EffectCallback, [] satisfies []);",
            true,
        ),
        ("useEffect((() => x)!, []!);", true),
        ("useEffect(<EffectCallback>(() => x), <[]>[]);", true),
        ("useEffect((() => x) as EffectCallback, [x]);", false),
        ("useEffect((0, () => x), []);", false),
        ("useEffect(() => x, [,]);", false),
        ("useEffect(() => x, [0] as const);", false),
        ("(useEffect as typeof useEffect)(() => x, []);", false),
    ];
    let wrong: Vec<_> = cases
        .into_iter()
        .filter(|&(effect, withheld)| {
            let source = format!(
                "import {{ useState, useEffect }} from 'react';\nfunction Page() {{\n  const [x, setX] = useState({{}});\n  {effect}\n}}"
            );
            let parsed = ParsedFile::parse("a.ts", &source, Language::TypeScript).unwrap();
            assert!(!parsed.tree.root_node().has_error(), "{effect}");
            let state = parsed.js_ts_react_state().pairs[0].state;
            parsed.js_ts_first_render_lines(state).contains(&4) != withheld
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}
