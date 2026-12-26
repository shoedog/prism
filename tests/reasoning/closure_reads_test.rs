//! `taint-reaches` finds a value where a closure reads it (#1256).
//!
//! Every case gives the verdict from the seed line to the sink line and the complete list of
//! reached `(line, name)`. The `.js` programs were run with Node (stubs for outside names, then
//! `page("console.log('ran')")` or `page("secret")`); "Node:" is what each prints. A program
//! built by [`page`] is `function page(input) { const q = input; BODY }`, so BODY starts at line 3.

use super::taint_reaches_test::{fixture, Fixture};
use prism::navigation::types::{Reachability, SymbolRef};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;

type Reached = Vec<(usize, String)>;

fn page(body: &str) -> String {
    format!("function page(input) {{\n  const q = input;\n{body}}}\n")
}

fn loc(file: &str, line: usize) -> SeedSpec {
    SeedSpec::Loc {
        file: file.into(),
        line,
    }
}

fn verdict(fixture: &Fixture, file: &str, seed: usize, sink: usize) -> Reachability {
    let evidence = taint_reaches(
        &fixture.session,
        &[loc(file, seed)],
        Some(&[loc(file, sink)]),
    )
    .expect("witness mode");
    evidence
        .reasoning
        .and_then(|summary| summary.reachability)
        .expect("aggregate verdict")
}

fn reached(fixture: &Fixture, file: &str, seed: usize) -> Reached {
    let evidence =
        taint_reaches(&fixture.session, &[loc(file, seed)], None).expect("frontier mode");
    let mut out: Reached = evidence
        .items
        .iter()
        .map(|item| {
            let name = match &item.symbol {
                Some(SymbolRef::Variable { path, .. }) => path.clone(),
                other => format!("{other:?}"),
            };
            (item.location.start_line, name)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[track_caller]
fn check_in(
    file: &str,
    source: &str,
    seed: usize,
    sink: usize,
    want: Reachability,
    list: &[(usize, &str)],
) {
    let fixture = fixture(&[(file, source)]);
    let list: Reached = list
        .iter()
        .map(|&(line, name)| (line, name.to_string()))
        .collect();
    assert_eq!(
        (
            verdict(&fixture, file, seed, sink),
            reached(&fixture, file, seed)
        ),
        (want, list),
        "{file}:{seed} -> {sink}\n{source}"
    );
}

/// A `.js` program built by [`page`]: the seed is line 2.
#[track_caller]
fn check(body: &str, sink: usize, want: Reachability, list: &[(usize, &str)]) {
    check_in("a.js", &page(body), 2, sink, want, list);
}

use Reachability::{NotReached, Reached as Yes, Sanitized};

const BUTTON: &str = r#"export function Page() {
  const q = window.location.search;
  const run = () => {
    eval(q);
  };
  return <button onClick={run} />;
}
"#;

// ---- Reached through a closure -------------------------------------------------------------

#[test]
fn handler_of_a_component() {
    check_in("a.tsx", BUTTON, 2, 4, Yes, &[(2, "q"), (4, "q")]);
}

#[test]
fn effect_callback() {
    // Node: ran
    check(
        "  useEffect(() => {\n    eval(q);\n  }, [q]);\n",
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q"), (5, "q")],
    );
}

#[test]
fn closure_in_a_closure() {
    // Node: ran
    check(
        "  const outer = () => {\n    const inner = () => {\n      eval(q);\n    };\n    inner();\n  };\n  outer();\n",
        5,
        Yes,
        &[(2, "input"), (2, "q"), (5, "q")],
    );
}

#[test]
fn expression_arrow_inside_a_block_closure() {
    // Node: ran
    check(
        "  const outer = () => {\n    const inner = () => eval(q);\n    inner();\n  };\n  outer();\n",
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn callback_written_in_an_attribute() {
    check_in(
        "a.tsx",
        &page("  return <button onClick={() => {\n    eval(q);\n  }} />;\n"),
        2,
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn const_from_an_object_pattern() {
    // Node: ran
    let source = "function page(input) {\n  const { q } = input;\n  const run = () => {\n    eval(q.text);\n  };\n  run();\n}\n";
    check_in(
        "a.js",
        source,
        2,
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn const_from_a_renamed_pattern_element() {
    // Node: ran
    let source = "function page(input) {\n  const { a: q } = input;\n  const run = () => {\n    eval(q.text);\n  };\n  run();\n}\n";
    check_in(
        "a.js",
        source,
        2,
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn const_copy_made_in_the_outer_function() {
    // Node: ran
    check(
        "  const y = q;\n  const run = () => {\n    eval(y);\n  };\n  run();\n",
        5,
        Yes,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "y"), (5, "y")],
    );
}

#[test]
fn closure_created_in_a_block() {
    // Node: ran
    check(
        "  if (c) {\n    const run = () => {\n      eval(q);\n    };\n    run();\n  }\n",
        5,
        Yes,
        &[(2, "input"), (2, "q"), (5, "q")],
    );
}

#[test]
fn closure_in_an_arm_on_its_own_line() {
    // Node: ran
    check(
        "  const run = c\n    ? () => {\n      eval(q);\n    }\n    : null;\n  run();\n",
        5,
        Yes,
        &[(2, "input"), (2, "q"), (5, "q")],
    );
}

#[test]
fn argument_of_an_optional_call() {
    // Node: ran
    check(
        "  f?.(() => {\n    eval(q);\n  });\n",
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn async_arrow() {
    // Node: ran
    check(
        "  const run = async () => {\n    eval(q);\n  };\n  run();\n",
        4,
        Yes,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn object_literal_method_and_shorthand_read() {
    // Node: {"q":"secret"}
    check(
        "  const api = {\n    send() {\n      console.log(JSON.stringify({ q }));\n    }\n  };\n  api.send();\n",
        5,
        Yes,
        &[(2, "input"), (2, "q"), (5, "q")],
    );
}

#[test]
fn closure_seeded_from_inside_a_closure() {
    // Reached on the base too: the seed line hosts two owners, so nothing is pruned.
    // Node: ran
    check_in(
        "a.js",
        &page("  const run = () => {\n    const y = q;\n    const go = () => {\n      eval(y);\n    };\n    go();\n  };\n  run();\n"),
        4,
        6,
        Yes,
        &[(4, "q"), (4, "y"), (6, "y")],
    );
}

// ---- Sanitizers ----------------------------------------------------------------------------

#[test]
fn sanitized_capture_is_not_reached_but_ordinary_sanitization_stays() {
    // Node: clean
    check(
        "  const safe = DOMPurify.sanitize(q);\n  const run = () => {\n    document.write(safe);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "safe"), (5, "safe")],
    );
    check(
        "  const safe = DOMPurify.sanitize(q);\n  document.write(safe);\n",
        4,
        Sanitized,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "safe"), (4, "safe")],
    );
}

#[test]
fn raw_value_beside_the_sanitized_one() {
    // Node: cleansecret
    check(
        "  const safe = DOMPurify.sanitize(q);\n  const run = () => {\n    document.write(safe + q);\n  };\n  run();\n",
        5,
        Yes,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "safe"), (5, "q"), (5, "safe")],
    );
}

#[test]
fn second_raw_definition_to_the_same_sink() {
    // Node: cleansecret
    check(
        "  const safe = DOMPurify.sanitize(q);\n  const raw = q;\n  const run = () => {\n    document.write(safe + raw);\n  };\n  run();\n",
        6,
        Yes,
        &[
            (2, "input"),
            (2, "q"),
            (3, "q"),
            (3, "safe"),
            (4, "q"),
            (4, "raw"),
            (6, "raw"),
            (6, "safe"),
        ],
    );
}

// ---- Controls ------------------------------------------------------------------------------

#[test]
fn control_overwritten_let() {
    // Node: safe
    check_in(
        "a.js",
        "function page(input) {\n  let q = input;\n  const read = () => {\n    console.log(q);\n  };\n  q = \"safe\";\n  read();\n}\n",
        2,
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_shadowed_in_the_closure() {
    // Node: safe
    check(
        "  const run = () => {\n    const q = \"safe\";\n    console.log(q);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_parameter_of_the_closure() {
    // Node: safe
    check(
        "  const run = (q) => {\n    console.log(q);\n  };\n  run(\"safe\");\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_member_written_before_the_call() {
    // Node: safe
    check(
        "  const box = { v: q };\n  const run = () => {\n    console.log(box.v);\n  };\n  box.v = \"safe\";\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "box"), (3, "q"), (7, "box"), (7, "box.v")],
    );
}

#[test]
fn control_ref_written_before_the_call() {
    // Node: safe
    check(
        "  const ref = { current: q };\n  const run = () => {\n    console.log(ref.current);\n  };\n  ref.current = \"safe\";\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "ref"), (7, "ref"), (7, "ref.current")],
    );
}

#[test]
fn control_element_updated_or_deleted() {
    // Node: NaN
    check(
        "  const box = { v: q };\n  const run = () => {\n    console.log(box.v);\n  };\n  box[\"v\"]++;\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "box"), (3, "q"), (7, "box")],
    );
    // Node: undefined
    check(
        "  const box = { v: q };\n  const run = () => {\n    console.log(box.v);\n  };\n  delete box.v;\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "box"), (3, "q"), (7, "box")],
    );
}

#[test]
fn control_deep_member_written() {
    // Node: safe
    check(
        "  const ref = { current: { x: q } };\n  ref.current.x = \"safe\";\n  const run = () => {\n    console.log(ref.current.x);\n  };\n  run();\n",
        6,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "ref"), (4, "ref"), (4, "ref.current.x")],
    );
}

#[test]
fn control_member_write_in_the_closure() {
    // Node: (nothing)
    check(
        "  const run = () => {\n    q.x = 1;\n  };\n  run();\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_created_after_both_arms_return() {
    // Node: (nothing)
    check(
        "  if (q) {\n    return 1;\n  } else {\n    return 2;\n  }\n  const run = () => {\n    console.log(q);\n  };\n  run();\n",
        9,
        NotReached,
        &[(2, "input"), (2, "q"), (3, "q")],
    );
}

#[test]
fn control_created_after_a_return() {
    // Node: (nothing)
    check(
        "  return 1;\n  const run = () => {\n    console.log(q);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_inner_created_after_both_arms_return() {
    // Node: (nothing)
    check(
        "  const outer = () => {\n    if (input) {\n      return 1;\n    } else {\n      return 2;\n    }\n    const inner = () => {\n      console.log(q);\n    };\n    inner();\n  };\n  outer();\n",
        10,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_inner_created_after_a_return() {
    // Node: (nothing)
    check(
        "  const outer = () => {\n    return 1;\n    const inner = () => {\n      console.log(q);\n    };\n    inner();\n  };\n  outer();\n",
        6,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_read_after_a_return_in_the_closure() {
    // Node: (nothing)
    check(
        "  const run = () => {\n    return 1;\n    console.log(q);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_parameter_of_a_later_declarator() {
    // Node: safe
    check(
        "  const a = () => {\n    return 1;\n  }, b = (q) => {\n    console.log(q);\n  };\n  b(\"safe\");\n",
        6,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_conditional_creation_on_a_shared_line() {
    // Node: (nothing)
    check(
        "  const run = c ? () => {\n    console.log(q);\n  } : () => \"safe\";\n  run();\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
    // Node: (nothing)
    check(
        "  const run = c && (() => {\n    console.log(q);\n  });\n  if (run) {\n    run();\n  }\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
    // Node: (nothing)
    check(
        "  let run = () => \"safe\";\n  if (c) run = () => {\n    console.log(q);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_short_circuit_arms_on_a_shared_line() {
    for operator in ["||", "??"] {
        // Node: (nothing)
        check(
            &format!("  const run = c {operator} (() => {{\n    console.log(q);\n  }});\n"),
            4,
            NotReached,
            &[(2, "input"), (2, "q")],
        );
    }
    // Node: (nothing)
    check(
        "  let run = () => \"safe\";\n  run ||= () => {\n    console.log(q);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_statement_that_does_not_begin_its_line() {
    // Node: ran
    check(
        "  noop(); const run = () => {\n    eval(q);\n  };\n  run();\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
    // Node: ran
    check(
        "  const run = () => {\n    noop(); eval(q);\n  };\n  run();\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn control_overwritten_copy_in_the_closure() {
    // Node: safe
    check(
        "  const run = () => {\n    let y = q;\n    y = \"safe\";\n    console.log(y);\n  };\n  run();\n",
        6,
        NotReached,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn control_value_leaving_through_an_outer_variable() {
    // The closure's read of `q` is an end: `out` is not followed.
    // Node: secret
    check(
        "  let out = \"safe\";\n  const run = () => {\n    out = q;\n  };\n  run();\n  console.log(out);\n",
        8,
        NotReached,
        &[(2, "input"), (2, "q"), (5, "q")],
    );
}

// ---- Known limits --------------------------------------------------------------------------

#[test]
fn limit_let_never_written_again() {
    // Node: ran
    check_in(
        "a.js",
        "function page(input) {\n  let q = input;\n  const run = () => {\n    eval(q);\n  };\n  run();\n}\n",
        2,
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn limit_arrow_created_before_the_const() {
    // Node: ran
    check_in(
        "a.js",
        "function page(input) {\n  const read = () => {\n    eval(q);\n  };\n  const q = input;\n  read();\n}\n",
        5,
        3,
        NotReached,
        &[(5, "input"), (5, "q")],
    );
}

#[test]
fn limit_function_declaration() {
    // Node: ran
    check(
        "  function run() {\n    eval(q);\n  }\n  run();\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn limit_copy_made_in_the_closure() {
    // Node: ran
    check(
        "  const run = () => {\n    const y = q;\n    eval(y);\n  };\n  run();\n",
        5,
        NotReached,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn limit_call_out_of_a_closure() {
    // Node: ran
    let source = page("  const run = () => {\n    helper(q);\n  };\n  run();\n")
        + "function helper(v) {\n  eval(v);\n}\n";
    check_in(
        "a.js",
        &source,
        2,
        9,
        NotReached,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

#[test]
fn limit_value_returned_by_a_closure() {
    // Node: secret
    check(
        "  const get = () => {\n    return q;\n  };\n  const o = get();\n  console.log(o);\n",
        7,
        NotReached,
        &[(2, "input"), (2, "q"), (4, "q")],
    );
}

// ---- Unchanged -----------------------------------------------------------------------------

#[test]
fn unchanged_parameter_read_in_a_closure() {
    // Node: ran
    let source =
        "function page(input) {\n  const run = () => {\n    eval(input);\n  };\n  run();\n}\n";
    // A parameter seed is not pruned.
    check_in("a.js", source, 1, 3, Yes, &[(1, "input"), (3, "input")]);
    // A read of the parameter is not a read of the seed's `const`.
    check(
        "  const run = () => {\n    eval(input);\n  };\n  run();\n",
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
}

#[test]
fn unchanged_expression_arrow_in_the_outer_function() {
    // Node: ran
    check(
        "  const f = () => eval(q);\n  f();\n",
        3,
        Yes,
        &[(2, "input"), (2, "q"), (3, "f"), (3, "q"), (4, "f")],
    );
}

#[test]
fn unchanged_program_without_closures() {
    // Node: ran
    check(
        "  const y = q;\n  eval(y);\n",
        4,
        Yes,
        &[(2, "input"), (2, "q"), (3, "q"), (3, "y"), (4, "y")],
    );
}

#[test]
fn unchanged_nested_functions_of_python_and_go() {
    check_in(
        "a.py",
        "def page(input):\n    q = input\n    def run():\n        eval(q)\n    run()\n",
        2,
        4,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
    // Go finds a read in a closure today.
    check_in(
        "a.go",
        "package main\n\nfunc page(input string) {\n\tq := input\n\trun := func() {\n\t\tsink(q)\n\t}\n\trun()\n}\n",
        4,
        6,
        Yes,
        &[(4, "input"), (4, "q"), (6, "q")],
    );
}

#[test]
fn unchanged_public_walk_functions() {
    let fixture = fixture(&[("a.tsx", BUTTON)]);
    let cpg = fixture.session.index.cpg();
    let order = prism::reasoning::order::AstOrderView::new(cpg, &fixture.session.repo.files);
    let roots = cpg
        .nodes_at("a.tsx", 2)
        .into_iter()
        .filter(|&node| {
            cpg.to_var_location(node)
                .is_some_and(|at| at.path.to_string() == "q")
        })
        .collect::<Vec<_>>();
    assert!(!roots.is_empty());
    for trace in [
        cpg.taint_trace_nodes(&roots, Some(&order)),
        cpg.taint_trace_nodes_with_mode(&roots, Some(&order), prism::cpg::ReturnFlowMode::On),
        cpg.taint_trace(&[("a.tsx".to_string(), 2)]),
    ] {
        assert!(trace
            .frontier()
            .into_iter()
            .all(|node| cpg.to_var_location(node).is_none_or(|at| at.line != 4)));
    }
}

#[test]
fn unchanged_review_taint_findings() {
    use prism::slice::{SliceConfig, SlicingAlgorithm};
    use prism_review::api::{
        build_context, load_review_inputs, run_review, AlgorithmParams, ReviewOptions,
    };
    let findings = |source: &str| {
        let fixture = tempfile::tempdir().unwrap();
        std::fs::write(fixture.path().join("a.tsx"), source).unwrap();
        let mut options = ReviewOptions::new(fixture.path());
        options.no_cache = true;
        let inputs = load_review_inputs(
            &options,
            r#"{"files":[{"file_path":"a.tsx","modify_type":"Modified","diff_lines":[2]}]}"#,
        )
        .unwrap();
        let built = build_context(&inputs, &options).unwrap();
        run_review(
            &built.ctx,
            &inputs,
            &[SlicingAlgorithm::Taint],
            &SliceConfig::default(),
            &AlgorithmParams::default(),
            fixture.path(),
        )
        .findings
        .iter()
        .map(|finding| (finding.line, finding.category.clone()))
        .collect::<Vec<_>>()
    };
    assert_eq!(findings(BUTTON), Vec::new());
    // The same sink outside the closure is a finding, so the empty list above is not vacuous.
    let direct = BUTTON.replace(
        "const run = () => {\n    eval(q);\n  };",
        "eval(q);\n  const run = null;",
    );
    assert_eq!(
        findings(&direct),
        vec![
            (3, Some("taint_sink".to_string())),
            (2, Some("taint_source".to_string()))
        ]
    );
}

// ---- Witness -------------------------------------------------------------------------------

#[test]
fn witness_is_the_definition_path_and_the_data_flow_edge() {
    let fixture = fixture(&[(
        "a.js",
        &page("  const y = q;\n  const run = () => {\n    eval(y);\n  };\n  run();\n"),
    )]);
    let evidence = taint_reaches(&fixture.session, &[loc("a.js", 2)], Some(&[loc("a.js", 5)]))
        .expect("witness mode");
    let graph = evidence.graph.expect("witness graph");
    let edges: Vec<(usize, usize, &str)> = graph
        .edges
        .iter()
        .map(|edge| {
            (
                graph.nodes[edge.from].location.start_line,
                graph.nodes[edge.to].location.start_line,
                edge.kind.as_str(),
            )
        })
        .collect();
    assert_eq!(edges.last(), Some(&(3, 5, "DataFlow")), "{edges:?}");
    assert_eq!(edges.first().map(|edge| edge.0), Some(2), "{edges:?}");
}

#[test]
fn a_finalizer_does_not_certify_following_code_after_a_jump() {
    for (jump, want) in [
        ("return;", NotReached),
        ("throw 0;", NotReached),
        ("noop();", Yes),
        ("const nested = () => { return; };", Yes),
    ] {
        let source = page(&format!(
            "  const cb = () => {{\n    try {{\n      {jump}\n    }} finally {{\n      cleanup();\n    }}\n    consume(q);\n  }};\n"
        ));
        assert_eq!(
            verdict(&fixture(&[("a.js", &source)]), "a.js", 2, 9),
            want,
            "{source}"
        );
    }
    check(
        "  try {\n    return;\n  } finally {\n    cleanup();\n  }\n  const cb = () => {\n    consume(q);\n  };\n",
        9,
        NotReached,
        &[(2, "input"), (2, "q")],
    );
    check(
        "  const cb = () => {\n    try {\n      return;\n    } finally {\n      consume(q);\n    }\n  };\n",
        7,
        Yes,
        &[(2, "input"), (2, "q"), (7, "q")],
    );
}

#[test]
fn limit_catch_after_a_bare_return() {
    check(
        "  const cb = () => {\n    try {\n      return;\n    } catch (err) {\n      consume(q);\n    }\n  };\n",
        7,
        Yes,
        &[(2, "input"), (2, "q"), (7, "q")],
    );
}

#[test]
fn limit_overwritten_alias_has_the_same_bypass_in_straight_line_code() {
    let prefix = "  const safe = DOMPurify.sanitize(q);\n  const raw1 = q;\n  const raw2 = raw1;\n  const box = { value: raw2 };\n  const a = box;\n  a.value = safe;\n  const value = preferSafe ? safe : box.value;\n";
    for (suffix, sink) in [
        ("  console.log(value);\n", 10),
        ("  const cb = () => {\n    console.log(value);\n  };\n", 11),
    ] {
        let source = page(&format!("{prefix}{suffix}"));
        assert_eq!(
            verdict(&fixture(&[("a.js", &source)]), "a.js", 2, sink),
            Yes
        );
    }
}

#[test]
fn capture_witness_ends_at_each_concrete_use() {
    let source = page("  const run = () => {\n    consume(q, q);\n  };\n");
    let fixture = fixture(&[("a.js", &source)]);
    let evidence = taint_reaches(&fixture.session, &[loc("a.js", 2)], Some(&[loc("a.js", 4)]))
        .expect("witness mode");
    let summary = evidence.reasoning.unwrap();
    assert_eq!(summary.reachability, Some(Yes));
    let graph = evidence.graph.unwrap();
    let mut ends = Vec::new();
    for sink in summary.per_sink {
        if let SymbolRef::Variable {
            path,
            start_byte,
            end_byte,
            ..
        } = &sink.sink
        {
            if path != "q" || start_byte == end_byte {
                continue;
            }
            assert_eq!(sink.reachability, Yes, "{sink:?}");
            let endpoint = sink
                .sources
                .iter()
                .find_map(|source| source.graph_node)
                .unwrap();
            assert_eq!(graph.nodes[endpoint].symbol.as_ref(), Some(&sink.sink));
            ends.push(*start_byte);
        }
    }
    let first = source.find("q, q").unwrap();
    ends.sort_unstable();
    assert_eq!(ends, [first, first + 3]);
}
