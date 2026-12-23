//! #1096 fold 2 (#797): a constant-true loop loses its header exit only when the edge list holds the edge of every
//! completion in its statement (`js_loops/exit_cert.rs`). Truth, controls and row format as in
//! `js_loop_exit_cert_label_tests`; every row runs in JS, TS and TSX unless it uses type syntax.
use super::js_loop_exit_cert_label_tests::{check, check_head, check_in, row, ALL, TS};

/// The builder draws an arm's end only for a block that directly holds a statement: an unbraced arm, and one
/// that holds only an empty block, get no edge past the `if`.
#[test]
fn an_arm_whose_end_is_not_drawn_keeps_the_exit() {
    check(
        &[
            row("unbraced-first-arm-while", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    if (c())\n      void step();\n    else\n      return 0;\n    break;\n  }\n  sink(10, x);\n}\n"),
            row("unbraced-first-arm-for", "x@2->x@10", "function f() {\n  let x = 2;\n  for (;;) {\n    if (c())\n      void step();\n    else\n      return 0;\n    break;\n  }\n  sink(10, x);\n}\n"),
            row("unbraced-first-arm-call", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    if (c())\n      step();\n    else\n      return 0;\n    break;\n  }\n  sink(10, x);\n}\n"),
            row("unbraced-first-arm-else-if", "x@2->x@12", "function f() {\n  let x = 2;\n  while (true) {\n    if (c())\n      step();\n    else if (c())\n      continue;\n    else\n      return 0;\n    break;\n  }\n  sink(12, x);\n}\n"),
            row("unbraced-first-arm-braced-else", "x@2->x@11", "function f() {\n  let x = 2;\n  while (true) {\n    if (c())\n      step();\n    else {\n      return 0;\n    }\n    break;\n  }\n  sink(11, x);\n}\n"),
            row("unbraced-nested-if", "x@2->x@13", "function f() {\n  let x = 2;\n  while (true) {\n    if (c())\n      if (b())\n        step();\n      else\n        return 1;\n    else\n      return 0;\n    break;\n  }\n  sink(13, x);\n}\n"),
            row("nested-empty-first-arm-while", "x@2->x@11", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      {}\n    } else {\n      return 0;\n    }\n    break;\n  }\n  sink(11, x);\n}\n"),
            row("nested-empty-first-arm-for", "x@2->x@11", "function f() {\n  let x = 2;\n  for (;;) {\n    if (c()) {\n      {}\n    } else {\n      return 0;\n    }\n    break;\n  }\n  sink(11, x);\n}\n"),
            row("nested-empty-deep", "x@2->x@14", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      {\n        {\n        }\n      }\n    } else {\n      return 0;\n    }\n    break;\n  }\n  sink(14, x);\n}\n"),
            row("nested-empty-else", "x@2->x@11", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      return 0;\n    } else {\n      {}\n    }\n    break;\n  }\n  sink(11, x);\n}\n"),
            row("nested-empty-else-if", "x@2->x@13", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      {}\n    } else if (c()) {\n      continue;\n    } else {\n      return 0;\n    }\n    break;\n  }\n  sink(13, x);\n}\n"),
            row("nested-empty-labeled-break", "x@2->x@13", "function f() {\n  let x = 2;\n  out: while (true) {\n    while (true) {\n      if (c()) {\n        {}\n      } else {\n        break;\n      }\n      break out;\n    }\n  }\n  sink(13, x);\n}\n"),
        ],
        true,
    );
}

/// A first arm that ends in an `if`: its end is drawn from that `if`'s line only, so the paths through the inner
/// arms go to the `else` arm, and when that arm leaves nothing carries them past the `if`. Main has these pairs
/// `exact` through the next iteration (inner arm -> `else` arm -> header -> exit), which the in-test control, a
/// CFG without the loop rewrite, does not draw; the control was taken with main's binary.
#[test]
fn an_arm_that_ends_in_an_if_beside_one_that_leaves_keeps_the_exit() {
    check_head(
        &ALL,
        &[
            row("else-continue-while", "x@7->x@15", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      if (b()) {\n        x = 7;\n      }\n    } else {\n      step();\n      continue;\n    }\n    break;\n  }\n  sink(15, x);\n}\n"),
            row("else-continue-for", "x@7->x@15", "function f() {\n  let x = 2;\n  for (;;) {\n    x = 4;\n    if (c()) {\n      if (b()) {\n        x = 7;\n      }\n    } else {\n      step();\n      continue;\n    }\n    break;\n  }\n  sink(15, x);\n}\n"),
            row("else-continue-do", "x@7->x@15", "function f() {\n  let x = 2;\n  do {\n    x = 4;\n    if (c()) {\n      if (b()) {\n        x = 7;\n      }\n    } else {\n      step();\n      continue;\n    }\n    break;\n  } while (true);\n  sink(15, x);\n}\n"),
            row("nested-if-else", "x@7->x@17", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      if (b()) {\n        x = 7;\n      } else {\n        foo();\n      }\n    } else {\n      step();\n      continue;\n    }\n    break;\n  }\n  sink(17, x);\n}\n"),
            row("else-if-chain-leaves", "x@7->x@17", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      if (b()) {\n        x = 7;\n      }\n    } else if (c()) {\n      step();\n      continue;\n    } else {\n      continue;\n    }\n    break;\n  }\n  sink(17, x);\n}\n"),
            row("else-break-of-the-inner-loop", "x@8->x@18", "function f() {\n  let x = 2;\n  out: while (true) {\n    while (true) {\n      x = 5;\n      if (c()) {\n        if (b()) {\n          x = 8;\n        }\n      } else {\n        step();\n        break;\n      }\n      break out;\n    }\n    if (c()) return 0;\n  }\n  sink(18, x);\n}\n"),
            row("nested-if-in-a-block", "x@8->x@17", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      {\n        if (b()) {\n          x = 8;\n        }\n      }\n    } else {\n      step();\n      continue;\n    }\n    break;\n  }\n  sink(17, x);\n}\n"),
            row("nested-if-in-a-label", "x@8->x@17", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      lab: {\n        if (b()) {\n          x = 8;\n        }\n      }\n    } else {\n      step();\n      continue;\n    }\n    break;\n  }\n  sink(17, x);\n}\n"),
        ],
        true,
    );
}

/// control: the same shapes with every edge drawn; main's wrong `exact` stays corrected.
#[test]
fn arms_whose_ends_are_drawn_stay_corrected() {
    check(
        &[
            row("simple-first-arm-else-leaves", "x@2->x@12", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      step();\n    } else {\n      return 0;\n    }\n    break;\n  }\n  sink(12, x);\n}\n"),
            row("simple-first-arm-else-if-leaves", "x@2->x@14", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      step();\n    } else if (c()) {\n      continue;\n    } else {\n      return 0;\n    }\n    break;\n  }\n  sink(14, x);\n}\n"),
            row("first-arm-ends-in-a-loop", "x@2->x@14", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      for (; c();) {\n        step();\n      }\n    } else {\n      continue;\n    }\n    break;\n  }\n  sink(14, x);\n}\n"),
            row("first-arm-leaves", "x@2->x@12", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      return 0;\n    } else {\n      step();\n    }\n    if (b()) break;\n  }\n  sink(12, x);\n}\n"),
            row("unbraced-arms-own-lines", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c())\n      step();\n    if (b())\n      break;\n  }\n  sink(10, x);\n}\n"),
            row("trailing-comments", "x@2->x@10", "function f() {\n  let x = 2;\n  while (true) { // read\n    x = 4; // set\n    if (c()) { // more\n      foo(); // one\n    }\n    if (b()) break; // done\n  } // end\n  sink(10, x);\n}\n"),
        ],
        false,
    );
}

/// Known cost, not a loss: a first arm that ends in an `if` beside an arm that goes on. The end of the inner arm
/// is drawn into the other arm, not past the `if`, so the certificate refuses and main's wrong `exact` stays.
#[test]
fn an_arm_that_ends_in_an_if_beside_one_that_goes_on_is_not_corrected() {
    check(
        &[
            row("nested-if-both-arms-go-on", "x@2->x@14", "function f() {\n  let x = 2;\n  while (true) {\n    x = 4;\n    if (c()) {\n      if (b()) {\n        step();\n      }\n    } else {\n      foo();\n    }\n    if (b()) break;\n  }\n  sink(14, x);\n}\n"),
        ],
        true,
    );
}

/// What follows `?.` in a chain may be skipped with the rest of the chain.
#[test]
fn a_write_in_an_optional_calls_argument_keeps_the_exit() {
    check(
        &[
            row("call-while", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("call-for", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  for (;;) {\n    g?.(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("call-chain", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.(1).m(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("index-chain", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.(1).k[x = 5];\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("call-of-optional-member", "x@2->x@8", "function f() {\n  let x = 2;\n  const o = c() ? { m: (v) => ({ m: () => 0, k: [() => 0] }), p: { m: () => 0, k: [() => 0] } } : null;\n  while (true) {\n    o?.m?.(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("parenthesized-callee-optional-call", "x@2->x@8", "function f() {\n  let x = 2;\n  const o = c() ? { m: (v) => ({ m: () => 0, k: [() => 0] }), p: { m: () => 0, k: [() => 0] } } : null;\n  while (true) {\n    (o?.m)?.(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("argument-in-a-call", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.(foo(x = 5));\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("initializer", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    const r = g?.(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
        ],
        true,
    );
    check_in(
        &TS,
        &[
            row("generic", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v: any) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.<number>(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("non-null-callee", "x@2->x@8", "function f() {\n  let x = 2;\n  const o: any = c() ? { m: (v: any) => ({ m: () => 0, k: [() => 0] }), p: { m: () => 0, k: [() => 0] } } : null;\n  while (true) {\n    o?.m!(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("call-beyond-non-null", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v: any) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.(1)!.m(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("index-beyond-non-null", "x@2->x@8", "function f() {\n  let x = 2;\n  const o: any = c() ? { m: (v: any) => ({ m: () => 0, k: [() => 0] }), p: { m: () => 0, k: [() => 0] } } : null;\n  while (true) {\n    o?.p!.k[x = 5];\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("index-of-non-null", "x@2->x@8", "function f() {\n  let x = 2;\n  const o: any = c() ? { m: (v: any) => ({ m: () => 0, k: [() => 0] }), p: { m: () => 0, k: [() => 0] } } : null;\n  while (true) {\n    o?.p!.k![x = 5];\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("non-null-receiver", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v: any) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g!?.(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("cast-in-the-argument", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = c() ? (v: any) => ({ m: () => 0, k: [() => 0] }) : undefined;\n  while (true) {\n    g?.([x = 5] as any);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("cast-of-the-chain", "x@2->x@8", "function f() {\n  let x = 2;\n  const o: any = c() ? { m: (v: any) => ({ m: () => 0, k: [() => 0] }), p: { m: () => 0, k: [() => 0] } } : null;\n  while (true) {\n    const r = o?.p!.m(x = 5) as any;\n    break;\n  }\n  sink(8, x);\n}\n"),
        ],
        true,
    );
}

/// Known cost, not a loss: parentheses end the chain, so the call outside them always evaluates its arguments (or
/// throws), but an argument is no accepted position, and main's wrong `exact` stays.
#[test]
fn a_write_outside_the_optional_chain_is_not_corrected() {
    check(
        &[
            row("parenthesized-chain", "x@2->x@8", "function f() {\n  let x = 2;\n  const o = { m: (v) => 0, k: [() => 0] };\n  while (true) {\n    (o?.m)(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("plain-call", "x@2->x@8", "function f() {\n  let x = 2;\n  const g = (v) => 0;\n  while (true) {\n    g(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("callback", "x@2->x@9", "function f() {\n  let x = 2;\n  const g = (v) => 0;\n  while (true) {\n    g?.(() => { y = 1; });\n    x = 6;\n    break;\n  }\n  sink(9, x);\n}\n"),
        ],
        true,
    );
    check_in(
        &TS,
        &[
            row("parenthesized-cast-of-a-chain", "x@2->x@8", "function f() {\n  let x = 2;\n  const o: any = { m: (v: any) => 0, k: [() => 0] };\n  while (true) {\n    (o?.m as any)(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("non-null-without-a-chain", "x@2->x@8", "function f() {\n  let x = 2;\n  const o: any = { m: (v: any) => 0, k: [() => 0] };\n  while (true) {\n    o!.m!(x = 5);\n    break;\n  }\n  sink(8, x);\n}\n"),
            row("generic-call", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    foo<number>(x = 4);\n    break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}

/// Statements that share a line share a node: a write there counts for both, so the exit stays. The last two rows
/// are controls, kept before this rule too.
#[test]
fn statements_that_share_a_line_keep_the_exit() {
    check(
        &[
            row("else-on-the-arms-last-line", "x@2->x@8", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      foo(); } else x = 5;\n    if (b()) break;\n  }\n  sink(8, x);\n}\n"),
            row("else-after-an-unbraced-arm", "x@2->x@8", "function f() {\n  let x = 2;\n  while (true) {\n    if (c())\n      x = 5; else foo();\n    if (b()) break;\n  }\n  sink(8, x);\n}\n"),
            row("write-where-a-call-ends-beside-else", "x@2->x@8", "function f() {\n  let x = 2;\n  while (true) {\n    if (c()) {\n      foo(\n      x = 6); } else break;\n  }\n  sink(8, x);\n}\n"),
            row("condition-ends-on-the-arms-line", "x@2->x@8", "function f() {\n  let x = 2;\n  while (true) {\n    if (c(\n    )) x = 5; else foo();\n    if (b()) break;\n  }\n  sink(8, x);\n}\n"),
            row("one-line-block", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    q: { if (c()) break q; x = 4; }\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
            row("one-line-inner-loop", "x@2->x@7", "function f() {\n  let x = 2;\n  while (true) {\n    while (c()) x = 4;\n    if (b()) break;\n  }\n  sink(7, x);\n}\n"),
        ],
        true,
    );
}
