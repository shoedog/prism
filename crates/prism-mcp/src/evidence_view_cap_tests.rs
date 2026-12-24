use super::*;
use crate::concise_shape::ConciseShapeMode;
use crate::freshness::{apply_freshness_report, view_text_reserve, FreshnessReport};
use crate::input::EvidenceProfile;
use crate::output::MAX_RESULT_CHARS_FLOOR;

#[test]
fn cap_constrained_repo_map_retains_near_maximal_visible_nodes_with_composed_sizing() {
    // 80 nested paths exceed the 12,000-byte wire cap when combined with canonical
    // `structuredContent`, exercising the composed carrier + view binary search.
    let files_owned: Vec<(String, String)> = (0..80)
        .map(|i| {
            (
                format!("packages/workspace_domain_{i:02}/services/handler_module_{i:02}.py"),
                format!("def handle_{i:02}():\n    return {i}\n"),
            )
        })
        .collect();
    let file_refs: Vec<(&str, &str)> = files_owned
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let session = crate::tools::test_support::session(&file_refs);

    let evidence = prism::navigation::module_graph::repo_map(&session);
    let total = evidence.graph.as_ref().unwrap().nodes.len();
    let total_edges = evidence.graph.as_ref().unwrap().edges.len();
    assert_eq!(total, 80);

    let result = shape_navigation_result(
        &session,
        &evidence,
        evidence.clone(),
        total,
        total_edges,
        false,
        Verbosity::Concise,
        MAX_RESULT_CHARS_FLOOR,
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
        NavigationViewKind::RepoMap,
        ConciseShapeMode::Slim,
        StructuredContentMode::OmitDefaultPath,
    );
    assert!(!result.is_error);
    let budget = crate::transport::payload_budget(MAX_RESULT_CHARS_FLOOR);
    assert!(
        result.wire_len(StructuredContentMode::Always) <= budget,
        "wire_len {} exceeded budget {budget}",
        result.wire_len(StructuredContentMode::Always)
    );
    let nodes_line = result
        .content_text
        .lines()
        .find(|line| line.starts_with("nodes: "))
        .unwrap_or_else(|| panic!("missing nodes summary line in:\n{}", result.content_text));
    let visible: usize = nodes_line
        .strip_prefix("nodes: ")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        visible >= 25 && visible < 80,
        "expected clipped cap-boundary visible count in 25..80 (previously collapsed to ~2), got {visible} ({nodes_line})"
    );
}

#[test]
fn stale_freshness_reserve_keeps_final_view_text_within_max_view_bytes() {
    let files_owned: Vec<(String, String)> = (0..30)
        .map(|i| {
            (
                format!("src/pkg_{i:02}/worker_{i:02}.py"),
                format!("def work_{i:02}():\n    return {i}\n"),
            )
        })
        .collect();
    let file_refs: Vec<(&str, &str)> = files_owned
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let session = crate::tools::test_support::session(&file_refs);
    let evidence = prism::navigation::module_graph::repo_map(&session);
    let total = evidence.graph.as_ref().unwrap().nodes.len();

    let report = FreshnessReport {
        stale: true,
        total_changed: 2,
        changed_paths: vec![
            "src/pkg_00/worker_00.py".into(),
            "src/pkg_01/worker_01.py".into(),
        ],
    };

    for max_view_bytes in [120usize, 900, 1500] {
        let mut view = ViewOptions::default_markdown(EvidenceProfile::Orientation);
        view.max_view_bytes = max_view_bytes;
        let mut result = shape_navigation_result_with_reserve(
            &session,
            &evidence,
            evidence.clone(),
            total,
            0,
            false,
            Verbosity::Concise,
            40_000,
            view,
            NavigationViewKind::RepoMap,
            ConciseShapeMode::Slim,
            StructuredContentMode::OmitDefaultPath,
            view_text_reserve(&report),
        );
        apply_freshness_report(&mut result, &report, 40_000);
        assert!(
            result.content_text.len() <= max_view_bytes,
            "stale content_text len {} exceeded max_view_bytes {max_view_bytes}:\n{}",
            result.content_text.len(),
            result.content_text
        );
    }
}
