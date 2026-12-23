//! #1096 fold 1 (#797): a constant-true loop loses its header exit only when every other way out of it is drawn
//! (`js_loops/exit_cert.rs`). Rows are DataFlow labels; the truth of each was decided by running the function in
//! `node` with every choice of `b()`, `c()`, `n()` and `it()` (a def tags its value with its own line,
//! `sink(L, x)` reads on line L; `it(v)` is an array of zero or more `v`, `n()` a small integer).
//! LOST rows: an execution carries the pair, and main labels it `exact` through the header exit alone, because
//! the real way out is not drawn (or passes a node that also holds a write it skips). Before the fold each lost
//! its `exact`. KEPT rows: no execution carries the pair; the certificate still applies and main's `exact` goes.
use super::census_label_tests::{labels_of, labels_of_main_loops};
use crate::languages::Language;

pub(super) struct Row {
    name: &'static str,
    edge: &'static str,
    source: &'static str,
}

pub(super) const fn row(name: &'static str, edge: &'static str, source: &'static str) -> Row {
    Row { name, edge, source }
}

fn is_exact(labels: &[String]) -> bool {
    labels.iter().any(|l| l == "exact")
}

pub(super) const TS: [Language; 2] = [Language::TypeScript, Language::Tsx];
pub(super) const ALL: [Language; 3] = [Language::JavaScript, Language::TypeScript, Language::Tsx];

/// Every row is `exact` under main's loop CFG; each must be `exact` (`want`) or not at this head, in JS, TS and
/// TSX (three grammars, which spell some of these forms with different nodes).
pub(super) fn check(rows: &[Row], want: bool) {
    check_in(&ALL, rows, want);
}

pub(super) fn check_in(languages: &[Language], rows: &[Row], want: bool) {
    for (r, &language) in rows
        .iter()
        .flat_map(|r| languages.iter().map(move |l| (r, l)))
    {
        let main = labels_of_main_loops(language, r.source, r.edge);
        assert!(is_exact(&main), "{} {language:?}: main {main:?}", r.name);
    }
    check_head(languages, rows, want);
}

/// `check_in` for rows whose control main's loop CFG cannot give.
pub(super) fn check_head(languages: &[Language], rows: &[Row], want: bool) {
    let mut wrong = Vec::new();
    for (r, &language) in rows
        .iter()
        .flat_map(|r| languages.iter().map(move |l| (r, l)))
    {
        let head = labels_of(language, r.source, r.edge);
        if head.is_empty() || is_exact(&head) != want {
            wrong.push(format!("{} {language:?} {}: {head:?}", r.name, r.edge));
        }
    }
    assert!(wrong.is_empty(), "want exact={want}:\n{}", wrong.join("\n"));
}

/// The header of a `for`..`in`/`of` writes its variable on entering an iteration, not when the iterator is
/// exhausted; a `break` that ends the iteration, and an empty iterator, reach the code after it unwritten.
#[test]
fn a_loop_whose_break_ends_an_iterators_iteration_keeps_its_exit() {
    check(
        &[
            row("of", "x@5->x@9", "function f() {\n  let x = 2;\n  for (x of it(3)) {\n    while (true) {\n      x = 5;\n      if (c()) break;\n    }\n  }\n  sink(9, x);\n}\n"),
            row("in", "x@5->x@9", "function f() {\n  let x = 2;\n  for (x in it(3)) {\n    for (;;) {\n      x = 5;\n      if (c()) break;\n    }\n  }\n  sink(9, x);\n}\n"),
            row("await-of", "x@5->x@9", "async function f() {\n  let x = 2;\n  for await (x of it(3)) {\n    while (true) {\n      x = 5;\n      if (c()) break;\n    }\n  }\n  sink(9, x);\n}\n"),
            row("var", "x@4->x@8", "function f() {\n  for (var x of it(2)) {\n    while (true) {\n      x = 4;\n      if (c()) break;\n    }\n  }\n  sink(8, x);\n}\n"),
            row("do", "x@5->x@9", "function f() {\n  let x = 2;\n  for (x of it(3)) {\n    do {\n      x = 5;\n      if (c()) break;\n    } while (true);\n  }\n  sink(9, x);\n}\n"),
            row("arm", "x@6->x@11", "function f() {\n  let x = 2;\n  for (x of it(3)) {\n    if (c()) {\n      while (true) {\n        x = 6;\n        if (c()) break;\n      }\n    }\n  }\n  sink(11, x);\n}\n"),
            row("label", "x@6->x@11", "function f() {\n  let x = 2;\n  for (x of it(3)) {\n    lab: {\n      while (true) {\n        x = 6;\n        if (c()) break lab;\n      }\n    }\n  }\n  sink(11, x);\n}\n"),
            row("nested", "x@6->x@11", "function f() {\n  let x = 2;\n  for (const a of it(1)) {\n    for (x of it(4)) {\n      while (true) {\n        x = 6;\n        if (c()) break;\n      }\n    }\n  }\n  sink(11, x);\n}\n"),
            row("inner-empty", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    for (x of it(4)) {\n      foo();\n    }\n    if (b()) break;\n  }\n  sink(9, x);\n}\n"),
        ],
        true,
    );
}

/// `a: b:`: a `continue a` finds no loop directly under the label, so it draws no edge.
#[test]
fn a_loop_left_through_an_unresolved_jump_keeps_its_exit() {
    check(
        &[row("stacked-continue", "x@5->x@9", "function f() {\n  let x = 2;\n  a: b: while (c()) {\n    while (true) {\n      x = 5;\n      if (c()) continue a;\n    }\n  }\n  sink(9, x);\n}\n")],
        true,
    );
}

/// JS `switch` has no case dispatch, so a jump in a later case, and a jump after a `switch` left through one,
/// has no route from the loop's head.
#[test]
fn a_loop_holding_a_switch_keeps_its_exit() {
    check(
        &[
            row("default", "x@2->x@12", "function f() {\n  let x = 2;\n  outer: while (true) {\n    switch (n()) {\n      case 0:\n        x = 6;\n        break outer;\n      default:\n        break outer;\n    }\n  }\n  sink(12, x);\n}\n"),
            row("later-case", "x@2->x@13", "function f() {\n  let x = 2;\n  outer: while (true) {\n    switch (n()) {\n      case 0:\n        x = 6;\n        break outer;\n      case 1:\n        break outer;\n    }\n    foo();\n  }\n  sink(13, x);\n}\n"),
            row("no-default", "x@2->x@13", "function f() {\n  let x = 2;\n  while (true) {\n    switch (n()) {\n      case 0:\n        x = 6;\n        break;\n      case 1:\n        return;\n    }\n    break;\n  }\n  sink(13, x);\n}\n"),
            row("all-return", "x@2->x@12", "function f() {\n  let x = 2;\n  while (true) {\n    switch (n()) {\n      case 0:\n        return;\n      case 1:\n        return;\n    }\n    break;\n  }\n  sink(12, x);\n}\n"),
        ],
        true,
    );
}

/// A route that never enters the loop but is not drawn past it borrows the loop's exit: the cases after the
/// loop's or in a sibling arm (no dispatch), a `break` out of a labeled block, a write the sibling arm may skip,
/// and a first `if` arm that is empty or ends in a compound statement, whose exits the builder draws into the
/// `else` arm.
#[test]
fn a_loop_whose_exit_another_route_borrows_keeps_it() {
    check(
        &[
            row("case", "x@2->x@12", "function f() {\n  let x = 2;\n  switch (n()) {\n    case 0:\n      while (true) {\n        foo();\n        if (c()) return;\n      }\n    case 1:\n      foo();\n  }\n  sink(12, x);\n}\n"),
            row("labeled-block", "x@2->x@10", "function f() {\n  let x = 2;\n  lab: {\n    if (c()) break lab;\n    while (true) {\n      foo();\n      if (c()) return;\n    }\n  }\n  sink(10, x);\n}\n"),
            row("else-arm", "x@5->x@13", "function f() {\n  let x = 2;\n  if (c()) {\n    if (c()) {\n      x = 5;\n    }\n  } else {\n    while (true) {\n      x = 9;\n      if (b()) break;\n    }\n  }\n  sink(13, x);\n}\n"),
            row("else-after-empty-arm", "x@2->x@10", "function f() {\n  let x = 2;\n  if (c()) {\n  } else {\n    while (true) {\n      foo();\n      if (b()) return;\n    }\n  }\n  sink(10, x);\n}\n"),
            row("sibling-switch", "x@2->x@17", "function f() {\n  let x = 2;\n  if (c()) {\n    while (true) {\n      foo();\n      if (b()) return;\n    }\n  } else {\n    switch (n()) {\n      case 0:\n        foo();\n        break;\n      case 1:\n        x = 14;\n    }\n  }\n  sink(17, x);\n}\n"),
            row("sibling-write", "x@2->x@11", "function f() {\n  let x = 2;\n  if (c()) {\n    while (true) {\n      foo();\n      if (b()) return;\n    }\n  } else {\n    c() && (x = 9);\n  }\n  sink(11, x);\n}\n"),
        ],
        true,
    );
}

/// A `continue` in a later case before the loop, inside an enclosing loop. No control here: the pair became `exact`
/// with the loop rewrite (#785), which the control's CFG is older than.
#[test]
fn a_switch_before_the_loop_keeps_its_exit() {
    let r = row("earlier-switch", "x@4->x@17", "function f() {\n  let x = 2;\n  while (c()) {\n    x = 4;\n    switch (n()) {\n      case 0:\n        foo();\n        break;\n      case 1:\n        continue;\n    }\n    while (true) {\n      x = 13;\n      if (b()) break;\n    }\n  }\n  sink(17, x);\n}\n");
    let head = labels_of(Language::JavaScript, r.source, r.edge);
    assert!(is_exact(&head), "{head:?}");
}

/// The header -> `foo()` edge is the owner's only CFG edge: without it reaching definitions refuses the owner.
#[test]
fn a_loop_with_an_empty_body_keeps_its_exit() {
    check(
        &[
            row(
                "update",
                "x@1->x@2",
                "function f(x) {\n  for (;; sink(2, x)) {}\n  foo();\n}\n",
            ),
            row(
                "initializer",
                "x@1->x@2",
                "function f(x) {\n  for (let i = sink(2, x); ; ) {}\n  foo();\n}\n",
            ),
            row(
                "comment",
                "x@1->x@2",
                "function f(x) {\n  for (;; sink(2, x)) {\n    // wait\n  }\n  foo();\n}\n",
            ),
        ],
        true,
    );
}

/// A write its node may skip (a one-line `if`, `&&`, `??=`, ...) kills at the node: the path that skips it reached
/// the code after the loop only through the header exit.
#[test]
fn a_loop_with_a_skippable_write_keeps_its_exit() {
    check(
        &[
            row("one-line-if", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) x = 4;\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
            row("one-line-else", "x@2->x@6", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) x = 4; else break;\n  }\n  sink(6, x);\n}\n"),
            row("and", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    c() && (x = 4);\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
            row("condition", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    if (c() && (x = 4)) foo();\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
            row("ternary", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    c() ? x = 4 : foo();\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
            row("nullish-assign", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    x ??= 4;\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
            row("inner-for-update", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    for (; c(); x = 4) {\n      foo();\n    }\n    if (b()) break;\n  }\n  sink(9, x);\n}\n"),
            row("inner-for-update-list", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    for (let i = 0; c(); i++, x = 4) {\n      foo();\n    }\n    if (b()) break;\n  }\n  sink(9, x);\n}\n"),
            row("optional-call", "x@2->x@8", "function f() {\n  let x = 2;\n  while (true) {\n    const o = c() ? { m() {} } : null;\n    o?.m(x = 5);\n    if (b()) break;\n  }\n  sink(8, x);\n}\n"),
            row("pattern-default", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    const [y = (x = 4)] = it(1);\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// The builder draws no edge from an `if` past an empty arm beside another arm, and statements that share a line
/// share a node, so a jump on it also passes the writes after it.
#[test]
fn a_loop_whose_if_has_an_undrawn_exit_keeps_its_exit() {
    check(
        &[
            row("empty-then", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n    } else {\n      x = 6;\n    }\n    if (b()) break;\n  }\n  sink(10, x);\n}\n"),
            row("empty-else", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      x = 5;\n    } else {\n    }\n    if (b()) break;\n  }\n  sink(10, x);\n}\n"),
            row("joined-line", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    if (b()) break; x = 4;\n    foo();\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// Known cost, not a loss: a kill off the accept list (a condition, a `for` initializer, a callback's own formal)
/// keeps the exit, so main's wrong `exact` stays.
#[test]
fn a_kill_off_the_accept_list_is_not_corrected() {
    check(
        &[
            row("condition-write", "x@2->x@6", "function f() {\n  let x = 2;\n  while (true) {\n    if ((x = 4) && b()) break;\n  }\n  sink(6, x);\n}\n"),
            row("inner-for-own-update", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    for (let i = 0; c(); i++) {\n      foo();\n    }\n    if (b()) break;\n  }\n  sink(10, x);\n}\n"),
            row("callable-switch", "x@2->x@12", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    foo((k) => {\n      switch (k) {\n        case 1: return 2;\n      }\n    });\n    if (b()) break;\n  }\n  sink(12, x);\n}\n"),
        ],
        true,
    );
}

/// Forms near a refused one that the certificate still covers: main's wrong `exact` stays corrected.
#[test]
fn covered_forms_near_a_refused_one_stay_corrected() {
    check(
        &[
            row("fresh-iterator-binding", "x@4->x@10", "function f() {\n  let x = 2;\n  for (const k of it(1)) {\n    x = 4;\n    while (true) {\n      x = 6;\n      if (b()) break;\n    }\n  }\n  sink(10, x);\n}\n"),
            row("inner-fresh-iterator", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    for (const k of it(1)) {\n      foo(k);\n    }\n    if (b()) break;\n  }\n  sink(10, x);\n}\n"),
            row("break-of-the-iterator", "x@4->x@11", "function f() {\n  let x = 2;\n  out: while (c()) {\n    x = 4;\n    while (true) {\n      x = 6;\n      if (b()) break out;\n    }\n    foo();\n  }\n  sink(11, x);\n}\n"),
            row("stacked-break", "x@2->x@7", "function f() {\n  let x = 2;\n  a: b: while (true) {\n    x = 4;\n    if (b()) break a;\n  }\n  sink(7, x);\n}\n"),
            row("one-line-jump-arms", "x@2->x@8", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) return;\n    if (b()) break;\n  }\n  sink(8, x);\n}\n"),
        ],
        false,
    );
}
