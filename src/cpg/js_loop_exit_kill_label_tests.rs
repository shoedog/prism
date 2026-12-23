//! #1096 round 3 (#797): the header exit of a constant-true loop also led round every kill of reaching definitions that is
//! no write each execution of its node performs. It goes only when every kill in the statement is on the accept
//! list of `js_loops/exit_cert.rs`. Truth and row format as in `js_loop_exit_cert_label_tests`.
use super::js_loop_exit_cert_label_tests::{check, check_in, row, TS};

/// A computed key in the pattern of a `for`..`in`/`of` head runs once per item, the iterated expression once per loop: neither with each visit
/// of the header node.
#[test]
fn a_write_in_a_pattern_key_or_an_iterable_keeps_the_exit() {
    check(
        &[
            row("of-pattern-key", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    for (const { [x = 4]: v } of it({})) {\n      void v;\n    }\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("in-pattern-key", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    for (const { [x = 4]: v } in bag()) {\n      void v;\n    }\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("await-of-pattern-key", "x@2->x@9", "async function f() {\n  let x = 2;\n  while (true) {\n    for await (const { [x = 4]: v } of it({})) {\n      void v;\n    }\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("iterable-before-an-inner-loop", "x@4->x@10", "function f() {\n  let x = 2;\n  for (const k of (x = 3, it(1))) {\n    x = 4;\n    while (true) {\n      if (k) break;\n      return 0;\n    }\n  }\n  sink(10, x);\n}\n"),
        ],
        true,
    );
}

/// Computed keys and static initializers run with the statement that holds them, wherever a test in it lets them.
#[test]
fn a_write_in_an_eager_part_of_a_callable_or_class_keeps_the_exit() {
    check(
        &[
            row("method-key-in-an-optional-call", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    g1()?.({ [x = 4]() {} });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("getter-key-right-of-and", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    c() && foo({ get [x = 4]() { return 1; } });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("class-method-key-right-of-and", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    const C = class { [c() && (x = 4)]() {} };\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("object-method-key-right-of-and", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    const p = { [c() && (x = 4)]() {} };\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("one-line-static-block", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    const C = class { static { if (c()) x = 4; } };\n    break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// control: kept at 98c9fdc5f too.
#[test]
fn a_static_field_of_a_skipped_class_keeps_the_exit() {
    check(
        &[
            row("static-field-of-a-skipped-class", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) { class C { static key = (x = 4); } }\n    break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// `var x;` stores nothing, and reaching definitions kills at it.
#[test]
fn a_bare_var_keeps_the_exit() {
    check(
        &[
            row("bare", "x@2->x@7", "function f() {\n  var x = 2;\n  while (true) {\n    var x;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("bare-after-another", "x@2->x@7", "function f() {\n  var x = 2;\n  while (true) {\n    var y, x;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("bare-before-another", "x@2->x@7", "function f() {\n  var x = 2;\n  while (true) {\n    var x, y = 1;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("read-after-the-loop", "x@6->x@8", "function f() {\n  while (true) {\n    var x;\n    var y = c();\n    if (!y) break;\n    x = 6;\n  }\n  sink(8, x);\n}\n"),
        ],
        true,
    );
    check_in(
        &TS,
        &[
            row("typed", "x@2->x@7", "function f() {\n  var x: any = 2;\n  while (true) {\n    var x: number;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("definite", "x@2->x@7", "function f() {\n  var x: any = 2;\n  while (true) {\n    var x!: number;\n    break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// A callback's own `x` is another variable, and reaching definitions takes its defs for the owner's.
#[test]
fn a_nested_callables_own_name_keeps_the_exit() {
    check(
        &[
            row("arrow-formal", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap((x) => { x = 4; });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("function-var", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(function () { var x; });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("arrow-var", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(() => { var x = 4; });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("arrow-pattern-formal", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(({ x }) => { x = 4; });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("arrow-rest-formal", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap((...x) => { x = 4; });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("function-expression-name", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(function x() { x = 4; });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("object-method", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap({ m(x) { x = 4; } });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("class-method", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(class { m(x) { x = 4; } });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("await-of-var", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(async (x) => { for await (var x of it(0)) foo(x); });\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("field-of-a-formal", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    wrap((o1) => { o1.x = 4; });\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("field-of-this", "this.x@2->this.x@7", "function f() {\n  this.x = 2;\n  while (true) {\n    wrap(function () { this.x = 4; });\n    break;\n  }\n  sink(7, this.x);\n}\n"),
        ],
        true,
    );
    check_in(
        &TS,
        &[
            row("parameter-property", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    wrap(class { constructor(public x: any) { x = 4; } });\n    break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// `o[k] = v` writes some property of `o`, and reaching definitions kills them all.
#[test]
fn a_computed_member_keeps_the_exit() {
    check(
        &[
            row("name-key", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    o1[k] = 0;\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("number-key", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    o1[0] = 0;\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("string-key", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    o1[\"y\"] = 0;\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("delete", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    delete o1[k];\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("update", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    o1[k]++;\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("array-pattern", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    [o1[k]] = [0];\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("object-pattern", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    ({ a: o1[k] } = q);\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("this", "this.x@2->this.x@7", "function f(k = \"kk\") {\n  this.x = 2;\n  while (true) {\n    this[k] = 0;\n    break;\n  }\n  sink(7, this.x);\n}\n"),
        ],
        true,
    );
    check_in(
        &TS,
        &[
            row("cast", "o1.x@2->o1.x@7", "function f(o1: any = {}, k = \"kk\") {\n  o1.x = 2;\n  while (true) {\n    (o1 as any)[k] = 0;\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
        ],
        true,
    );
}

/// Reaching definitions resolves a captured variable, and a name of a pattern, by its spelling: a block's own `x` kills it.
#[test]
fn a_block_name_spelled_like_an_outer_one_keeps_the_exit() {
    check(
        &[
            row("const-and-a-module-variable", "x@3->x@9", "let x;\nfunction f() {\n  x = 3;\n  while (true) {\n    const x = 5;\n    foo(x);\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("let-and-a-module-variable", "x@3->x@9", "let x;\nfunction f() {\n  x = 3;\n  while (true) {\n    let x = 0;\n    foo(x);\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("bare-let-and-a-module-variable", "x@3->x@9", "let x;\nfunction f() {\n  x = 3;\n  while (true) {\n    let x;\n    foo(x);\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("nested-block", "x@3->x@11", "let x;\nfunction f() {\n  x = 3;\n  while (true) {\n    {\n      const x = 6;\n      foo(x);\n    }\n    break;\n  }\n  sink(11, x);\n}\n"),
            row("of-head", "x@3->x@10", "let x;\nfunction f() {\n  x = 3;\n  while (true) {\n    for (const x of it(0)) {\n      foo(x);\n    }\n    break;\n  }\n  sink(10, x);\n}\n"),
            row("of-pattern-and-a-local", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    for (const [x] of it([0])) {\n      foo(x);\n    }\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("const-and-a-pattern-formal", "x@2->x@8", "function f({ x } = {}) {\n  x = 2;\n  while (true) {\n    const x = 4;\n    foo(x);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("captured-from-an-outer-function", "x@4->x@10", "function f() {\n  let x;\n  function g2() {\n    x = 4;\n    while (true) {\n      const x = 6;\n      foo(x);\n      break;\n    }\n    sink(10, x);\n  }\n  g2();\n}\n"),
        ],
        true,
    );
}

/// control: every execution of the node performs the write, so nothing needed the exit.
#[test]
fn the_accepted_positions_stay_corrected() {
    check(
        &[
            row("assignment", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("parenthesized", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    (x = 4);\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("compound", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    x += 1;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("update", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    x++;\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("member", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    o1.x = 4;\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("whole-object", "o1.x@2->o1.x@7", "function f(o1 = {}, k = \"kk\", q = {}) {\n  o1.x = 2;\n  while (true) {\n    o1 = { x: 4 };\n    break;\n  }\n  sink(7, o1.x);\n}\n"),
            row("beside-declarations", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    const a = 1, b1 = foo(a);\n    x = 5;\n    foo(b1);\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("beside-an-initialized-var", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    var y = foo();\n    x = 5;\n    foo(y);\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("fresh-head", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    for (const k of it(0)) {\n      foo(k);\n    }\n    x = 7;\n    break;\n  }\n  sink(10, x);\n}\n"),
            row("fresh-pattern-head", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    for (const { a, b: [d], ...r } of it({ b: [] })) {\n      foo(a, d, r);\n    }\n    x = 7;\n    break;\n  }\n  sink(10, x);\n}\n"),
        ],
        false,
    );
}

/// `let y;` stores `undefined` in a fresh binding each time it is evaluated, so unlike `var y;` it is a write that every execution of its node
/// performs. The second row is the loop of TypeScript's `parseCallExpressionRest`.
#[test]
fn a_bare_let_stays_corrected() {
    check(
        &[
            row("bare-let", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    let y;\n    x = 5;\n    y = foo(x);\n    foo(y);\n    break;\n  }\n  sink(10, x);\n}\n"),
        ],
        false,
    );
    check_in(
        &TS,
        &[
            row("parser-loop", "x@2->x@17", "function f() {\n  let x: any = 2;\n  while (true) {\n    x = 4;\n    let y: number | undefined;\n    const z = c();\n    if (z) {\n      y = foo(x);\n      continue;\n    }\n    if (y || b()) {\n      x = 12;\n      continue;\n    }\n    break;\n  }\n  sink(17, x);\n}\n"),
            row("definite-let", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    let y!: number;\n    x = 5;\n    foo(y);\n    break;\n  }\n  sink(9, x);\n}\n"),
        ],
        false,
    );
}

/// Known cost, not a loss: these writes happen with their node too, but their position is not on the list, so main's wrong `exact` stays.
#[test]
fn a_write_off_the_list_is_not_corrected() {
    check(
        &[
            row("argument", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    foo(x = 4);\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("chained", "x@3->x@8", "let y;\nfunction f() {\n  let x = 3;\n  while (true) {\n    y = x = 5;\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("condition", "x@2->x@9", "function f() {\n  let x = 2;\n  while (true) {\n    if ((x = 4)) {\n      foo();\n    }\n    break;\n  }\n  sink(9, x);\n}\n"),
            row("pattern-target", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    [x] = [4];\n    break;\n  }\n  sink(7, x);\n}\n"),
            row("call-outside-the-optional-chain", "x@3->x@8", "const o1 = { m: () => 0 };\nfunction f() {\n  let x = 3;\n  while (true) {\n    (o1?.m)(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("for-initializer", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    for (let i = 0; c(); i++) {\n      foo(i);\n    }\n    x = 7;\n    break;\n  }\n  sink(10, x);\n}\n"),
        ],
        true,
    );
}
