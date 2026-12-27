use super::*;
use prism::navigation::types::{
    GraphEdge, GraphPayload, Location, Reachability, ReasoningSummary, SanitizerSite, SinkResult,
    Warning,
};

fn symbol(file: &str, path: &str, line: usize) -> SymbolRef {
    SymbolRef::Variable {
        file: file.into(),
        function: "f".into(),
        line,
        path: path.into(),
        access: "use".into(),
        start_byte: line,
        end_byte: line + 1,
        ordinal: 0,
    }
}

fn witness() -> Evidence {
    let file = "long-name-".repeat(11) + ".py";
    let source = |reachability, line, path: &str| SinkSourceResult {
        source: symbol(&file, path, line),
        reachability,
        reason: (reachability == Reachability::BoundaryExited)
            .then_some(prism::cpg::LossReason::DepthCap),
        graph_node: (reachability == Reachability::Reached).then_some(1),
        sanitizers_present_in_source_fn: if reachability == Reachability::Reached {
            vec!["advisory.escape".into()]
        } else {
            vec![]
        },
        sanitized_by: if reachability == Reachability::Sanitized {
            vec![SanitizerSite {
                category: "xss".into(),
                callee_text: "html.escape".into(),
                file: file.clone(),
                line: 8,
            }]
        } else {
            vec![]
        },
        descent_depth: if reachability == Reachability::Reached {
            1
        } else {
            0
        },
        through_state: false,
    };
    // Deliberately put the Reached sink last so counting only visible sinks would lie.
    let per_sink = (20..24)
        .map(|line| SinkResult {
            sink: symbol(&file, "sink", line),
            reachability: if line == 23 {
                Reachability::Reached
            } else {
                Reachability::BoundaryExited
            },
            sources: vec![
                source(Reachability::NotReached, 11, "ignored"),
                source(Reachability::Sanitized, 12, "cleaned"),
                source(Reachability::BoundaryExited, 13, "boundary"),
                if line == 23 {
                    source(Reachability::Reached, 14, "reached")
                } else {
                    source(Reachability::NotReached, 14, "other")
                },
            ],
            sources_omitted: 0,
        })
        .collect();
    let nodes = (1..=2)
        .map(|line| GraphNode {
            symbol: Some(symbol(&file, "value", line)),
            location: Location {
                file: file.clone(),
                start_line: line,
                end_line: line,
                start_byte: line,
                end_byte: line + 1,
            },
        })
        .collect();
    let edges = [
        "FutureEdge",
        "SanitizedBy",
        "ReturnFlow",
        "ReturnInput",
        "CallDescent",
        "RecoveredDefUse",
        "AssignmentPropagation",
        "DataFlow",
    ]
    .into_iter()
    .map(|kind| GraphEdge {
        from: 0,
        to: 1,
        kind: kind.into(),
    })
    .collect();
    Evidence {
        query: "taint_reaches".into(),
        items: vec![],
        truncated: false,
        warnings: vec![Warning {
            kind: WarningKind::Reasoning(ReasoningWarning::Cleansed {
                source_function: "f".into(),
            }),
            message: "advisory sanitizer elsewhere".into(),
            location: None,
        }],
        graph: Some(GraphPayload { nodes, edges }),
        reasoning: Some(ReasoningSummary {
            reachability: Some(Reachability::Reached),
            per_sink,
            source_count: 4,
            frontier_count: 0,
            sinks_omitted: 0,
        }),
    }
}

#[test]
fn witness_steps_are_complete_sorted_edges_and_tolerate_unknown_and_invalid_edges() {
    let mut evidence = witness();
    evidence.graph.as_mut().unwrap().edges.push(GraphEdge {
        from: 50,
        to: 1,
        kind: "Invalid endpoint".into(),
    });
    let edges = witness_edges(&evidence);
    assert_eq!(edges.len(), 8);
    assert!(edges.windows(2).all(|window| window[0] < window[1]));
    assert!(edges
        .iter()
        .all(|edge| edge.contains(" (value in f)` → `") && !edge.contains("Invalid endpoint")));
    assert!(edges
        .iter()
        .any(|edge| edge.ends_with("Unknown witness edge")));
}

#[test]
fn fitting_removes_edges_then_sources_then_sink_rows_without_recomputing_verdicts() {
    let session = crate::tools::test_support::session(&[]);
    let ctx = ToolContext::new(
        &session,
        80_000,
        Default::default(),
        StructuredContentMode::OmitDefaultPath,
    );
    let evidence = witness();
    let view = View::new(&ctx, &evidence, 4, false, Verbosity::Detailed);
    assert_eq!(
        view.fit(80_000, MORE_BYTES).unwrap().shown,
        Shown {
            rows: 4,
            sources: 16,
            edges: 8
        }
    );
    for (rows, sources, edges) in [(4, 4, 2), (4, 2, 0), (4, 0, 0), (2, 0, 0)] {
        let desired = view
            .candidate(view.budget(80_000), rows, sources, edges, MORE_BYTES)
            .unwrap();
        let cap = desired.result.content_text.len();
        let result = view.fit(cap, MORE_BYTES).expect("fits at its exact length");
        assert_eq!(
            result.shown, desired.shown,
            "{}",
            result.result.content_text
        );
        let text = result.result.content_text;
        assert!(text.contains("Cleansed:"));
        if rows < 4 {
            assert!(text.contains("Partial result — aggregate unavailable"));
            assert!(!text.contains("Verdict:"));
        } else {
            assert!(text.contains("Verdict: Reached"));
        }
        if sources == 2 {
            assert!(text.contains("(reached in f)` · Reached"));
            assert!(text.contains("descent depth 1"));
            assert!(text.contains("boundary depth_cap"));
            assert!(text.contains("Sanitized by"));
            assert!(!text.contains("(ignored)"));
        }
        if sources == 0 {
            assert!(!text.contains("- Source "));
        }
    }
}

#[test]
fn tight_wire_cap_is_measured_in_each_mode_and_has_an_effective_recovery_step() {
    let session = crate::tools::test_support::session(&[]);
    let mut evidence = witness();
    // Make canonical wire cost matter with 120 sources on each sink.
    for sink in &mut evidence.reasoning.as_mut().unwrap().per_sink {
        sink.sources = (0..30).flat_map(|_| sink.sources.iter().cloned()).collect();
    }
    for mode in [
        StructuredContentMode::OmitDefaultPath,
        StructuredContentMode::Always,
    ] {
        let ctx = ToolContext::new(&session, 12_000, Default::default(), mode);
        let result = shape(&ctx, evidence.clone(), 50, 80_000, Verbosity::Detailed);
        assert!(!result.is_error, "{}", result.content_text);
        assert!(result.wire_len(mode) <= crate::transport::payload_budget(12_000));
        assert_eq!(
            result
                .to_call_tool_result_value(mode)
                .get("structuredContent")
                .is_some(),
            mode == StructuredContentMode::Always
        );
        assert!(result.content_text.contains(taint_narrow(true)));
        assert!(!result.content_text.contains("Set max_view_bytes="));
        assert!(result.content_text.contains("Verdict: Reached"));
    }
}

#[test]
fn markdown_keeps_query_truncation_boundary_reason_and_variable_owner() {
    let session = crate::tools::test_support::session(&[]);
    let ctx = ToolContext::for_test(&session);
    let mut evidence = witness();
    evidence.graph = None;
    evidence.truncated = true;
    evidence.warnings.push(Warning {
        kind: WarningKind::Reasoning(ReasoningWarning::InterproceduralBoundary {
            sink: "sink".into(),
            reason: Some(prism::cpg::LossReason::DepthCap),
        }),
        message: "Reached an interprocedural boundary".into(),
        location: None,
    });
    let text = shape(&ctx, evidence, 100, 32_000, Verbosity::Concise).content_text;
    assert!(
        text.lines().any(|line| {
            line.contains("Reached an interprocedural boundary") && line.contains("(depth_cap)")
        }),
        "{text}"
    );
    assert!(text.contains("(sink in f)"), "{text}");
    assert!(text.contains("query truncated"), "{text}");
    assert!(!text.contains("verbosity="), "{text}");
}

#[test]
fn markdown_keeps_go_return_locations() {
    let session = crate::tools::test_support::session(&[]);
    let ctx = ToolContext::for_test(&session);
    let mut evidence = witness();
    let message = "Go interface return on the recorded paths to app.go:12, app.go:13";
    evidence.warnings.push(Warning {
        kind: WarningKind::Reasoning(ReasoningWarning::GoInterfaceReturn),
        message: message.to_owned(),
        location: None,
    });
    let text = shape(&ctx, evidence, 100, 32_000, Verbosity::Concise).content_text;
    assert!(text.contains(message), "{text}");
}
