//! #1165 point 4: the shown count of an agent view against an exhaustive search over every count
//! of shown items and every count of canonical items behind them.

use super::*;
use crate::concise_shape::ConciseShapeMode;
use crate::input::EvidenceProfile;

const WIDE_CAP: usize = 80_000;

struct Case {
    name: &'static str,
    session: NavigationSession,
    evidence: Evidence,
    total: usize,
    total_edges: usize,
    view: ViewOptions,
    kind: NavigationViewKind,
}

/// One view that could be returned.
struct Candidate {
    shown: usize,
    carried: usize,
    text: String,
    wire: usize,
}

impl Candidate {
    /// This view with the line that names the limits, when it is a cut Markdown view.
    fn with_limits_named(&self, max_view_bytes: usize) -> Option<Self> {
        let head = "truncated: true\n";
        let line = format!("clipped: by max_view_bytes={max_view_bytes} or the MCP result cap\n");
        let text = self.text.replacen(head, &format!("{head}{line}"), 1);
        (text != self.text).then(|| Self {
            // The newline is two bytes in JSON.
            wire: self.wire + line.len() + 1,
            text,
            ..*self
        })
    }

    fn fits(&self, max_view_bytes: usize, budget: usize) -> bool {
        self.text.len() <= max_view_bytes && self.wire <= budget
    }
}

impl Case {
    fn clipped(&self) -> bool {
        self.total > view_count(&self.evidence)
    }

    fn carrier(&self, carried: usize, cap: usize) -> McpToolResult {
        build_agent_carrier_with_count(
            &self.evidence,
            carried,
            self.total,
            self.clipped(),
            Verbosity::Concise,
            cap,
        )
    }

    /// Every view, best first: most shown items, then most canonical items.
    fn candidates(&self, view: ViewOptions, cap: usize) -> Vec<Candidate> {
        let all = view_count(&self.evidence);
        let mut out = Vec::new();
        for shown in (0..=all).rev() {
            for carried in (shown..=all).rev() {
                let result = compose_view_result(
                    &self.session,
                    &self.evidence,
                    self.carrier(carried, cap),
                    view,
                    &self.kind,
                    shown,
                    self.total,
                    self.total_edges,
                    self.clipped(),
                    carried,
                    shown < all,
                );
                out.push(Candidate {
                    shown,
                    carried,
                    wire: result.wire_len(StructuredContentMode::Always),
                    text: result.content_text,
                });
            }
        }
        out
    }

    fn shape(&self, max_view_bytes: usize, cap: usize) -> McpToolResult {
        shape_navigation_result(
            &self.session,
            &self.evidence,
            self.evidence.clone(),
            self.total,
            self.total_edges,
            self.clipped(),
            Verbosity::Concise,
            cap,
            self.at(max_view_bytes),
            self.kind.clone(),
            ConciseShapeMode::Slim,
            StructuredContentMode::OmitDefaultPath,
        )
    }

    fn at(&self, max_view_bytes: usize) -> ViewOptions {
        let mut view = self.view;
        view.max_view_bytes = max_view_bytes;
        view
    }

    #[track_caller]
    fn check(&self, candidates: &[Candidate], max_view_bytes: usize, cap: usize) {
        let budget = crate::transport::payload_budget(cap);
        let label = format!("{} max_view_bytes={max_view_bytes} cap={cap}", self.name);
        let got = self.shape(max_view_bytes, cap);
        if got.is_error {
            let one = self.carrier(1, cap).wire_len(StructuredContentMode::Always);
            assert!(one > budget, "{label}: an error although one item fits");
            return;
        }
        let best = candidates.iter().find(|c| c.fits(max_view_bytes, budget));
        let Some(best) = best else {
            assert_eq!(got.meta["prism/view_notice_only"], json!(true), "{label}");
            return;
        };
        assert!(!got.meta.contains_key("prism/view_notice_only"), "{label}");
        // The line that names the limits is there when it costs nothing.
        let named = (best.shown < view_count(&self.evidence))
            .then(|| best.with_limits_named(max_view_bytes))
            .flatten()
            .filter(|named| named.fits(max_view_bytes, budget));
        let text = &named.as_ref().unwrap_or(best).text;
        assert_eq!(&got.content_text, text, "{label}: best {}", best.shown);
        assert_eq!(structured_count(&got), best.carried, "{label}");
        assert!(got.wire_len(StructuredContentMode::Always) <= budget);
    }
}

fn callers_case(name: &'static str, view: ViewOptions, max_results: Option<usize>) -> Case {
    let long = format!("pkg/{}.py", "n".repeat(120));
    let call =
        |name: &str| format!("from lib import target\n\ndef {name}():\n    return target()\n");
    let files = [
        (
            "lib.py".to_string(),
            "def target():\n    return 1\n".to_string(),
        ),
        (long, call("caller_with_quite_a_long_name")),
        ("q.py".to_string(), call("q")),
        (
            "r.py".to_string(),
            format!("{}\ndef r2():\n    return target()\n", call("r")),
        ),
        ("tests/test_s.py".to_string(), call("test_s")),
        ("t.py".to_string(), call("t")),
    ];
    let refs: Vec<_> = files
        .iter()
        .map(|(p, s)| (p.as_str(), s.as_str()))
        .collect();
    let session = crate::tools::test_support::session(&refs);
    let mut evidence =
        prism::navigation::queries::callers(&session, Some("target"), Some("lib.py"), None, 1)
            .unwrap();
    let total = evidence.items.len();
    assert_eq!(total, 6);
    evidence.items.truncate(max_results.unwrap_or(total));
    Case {
        name,
        session,
        evidence,
        total,
        total_edges: 0,
        view,
        kind: NavigationViewKind::Callers,
    }
}

fn repo_map_case(name: &'static str, files: &[(&str, &str)], view: ViewOptions) -> Case {
    let session = crate::tools::test_support::session(files);
    let evidence = prism::navigation::module_graph::repo_map(&session);
    let graph = evidence.graph.as_ref().unwrap();
    let (total, total_edges) = (graph.nodes.len(), graph.edges.len());
    Case {
        name,
        session,
        evidence,
        total,
        total_edges,
        view,
        kind: NavigationViewKind::RepoMap,
    }
}

fn agent_json(profile: EvidenceProfile) -> ViewOptions {
    ViewOptions {
        format: ViewFormat::AgentJson,
        ..ViewOptions::default_markdown(profile)
    }
}

const PLAIN: &str = "def f():\n    return 1\n";

fn long_name() -> String {
    format!("{}.py", "a".repeat(100))
}

#[test]
fn the_shown_count_is_the_largest_that_fits() {
    let impact = ViewOptions::default_markdown(EvidenceProfile::Impact);
    let orientation = ViewOptions::default_markdown(EvidenceProfile::Orientation);
    let long = long_name();
    let two = [(long.as_str(), PLAIN), ("z.py", PLAIN)];
    let seven = [
        (
            long.as_str(),
            "from z import f\n\ndef g():\n    return f()\n",
        ),
        ("b.py", PLAIN),
        ("c.py", PLAIN),
        ("dir/with/several/parts/d.py", PLAIN),
        ("e.py", "from z import f\n\ndef h():\n    return f()\n"),
        ("tests/test_f.py", PLAIN),
        ("z.py", PLAIN),
    ];
    let mut lines = impact;
    lines.snippets = SnippetPolicy::Line;
    for case in [
        repo_map_case("two nodes", &two, orientation),
        repo_map_case("seven nodes", &seven, orientation),
        repo_map_case(
            "seven nodes, json",
            &seven,
            agent_json(EvidenceProfile::Orientation),
        ),
        callers_case("callers", impact, None),
        callers_case("callers with lines", lines, None),
        callers_case("callers, json", agent_json(EvidenceProfile::Impact), None),
        callers_case("callers after max_results", impact, Some(4)),
    ] {
        // The byte limit alone: every size at which a view starts to fit, and steps between.
        let candidates = case.candidates(case.view, WIDE_CAP);
        let mut limits: BTreeSet<usize> = candidates
            .iter()
            .flat_map(|c| [c.text.len() - 1, c.text.len()])
            .collect();
        limits.extend((1..candidates[0].text.len()).step_by(97));
        for limit in limits {
            case.check(&candidates, limit, WIDE_CAP);
        }
        // The wire cap alone, and both limits together.
        let envelope = WIDE_CAP - crate::transport::payload_budget(WIDE_CAP);
        let caps: BTreeSet<usize> = candidates
            .iter()
            .flat_map(|c| [c.wire + envelope - 1, c.wire + envelope])
            .collect();
        let longest = candidates.iter().map(|c| c.text.len()).max().unwrap();
        for cap in caps {
            let candidates = case.candidates(case.view, cap);
            for limit in [longest, candidates[0].text.len() * 2 / 3] {
                case.check(&candidates, limit, cap);
            }
        }
    }
}

/// The example of the issue: the view of both nodes is shorter than the view of the first.
#[test]
fn a_view_that_fits_whole_is_shown_whole() {
    let long = long_name();
    let case = repo_map_case(
        "issue",
        &[(long.as_str(), PLAIN), ("z.py", PLAIN)],
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    let text = case.shape(640, WIDE_CAP).content_text;
    assert!(text.contains("nodes: 2 of 2"), "{text}");
    assert!(!text.contains("truncated"), "{text}");
}

#[test]
fn a_cut_markdown_view_names_the_limit_to_raise() {
    let case = callers_case(
        "cut",
        ViewOptions::default_markdown(EvidenceProfile::Impact),
        None,
    );
    let cut = case.shape(1_400, WIDE_CAP).content_text;
    assert!(
        cut.contains("clipped: by max_view_bytes=1400 or the MCP result cap\n"),
        "{cut}"
    );
    let whole = case.shape(12_000, WIDE_CAP).content_text;
    assert!(!whole.contains("clipped"), "{whole}");
    // `max_results` cuts before the view does: that is another limit.
    let fewer = callers_case("fewer", case.view, Some(4)).shape(12_000, WIDE_CAP);
    assert!(fewer.content_text.contains("truncated: true\n"));
    assert!(!fewer.content_text.contains("clipped"));
}

/// Review round 1 of #1166: a view of one node fits in 550 bytes, but not with the line that names
/// the limits.
#[test]
fn naming_the_limits_costs_no_item() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/sanitizer-suite-python/sanitized"
    );
    let files: Vec<(String, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect();
    let refs: Vec<_> = files
        .iter()
        .map(|(p, s)| (p.as_str(), s.as_str()))
        .collect();
    let mut case = repo_map_case(
        "sanitized",
        &refs,
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    let graph = case.evidence.graph.as_mut().unwrap();
    graph.nodes.truncate(2);
    graph.edges.retain(|edge| edge.from < 2 && edge.to < 2);
    let tight = case.shape(550, WIDE_CAP).content_text;
    assert!(tight.contains("nodes: 1 of 11"), "{tight}");
    assert!(!tight.contains("clipped"), "{tight}");
    let roomy = case.shape(620, WIDE_CAP).content_text;
    assert!(roomy.contains("nodes: 1 of 11"), "{roomy}");
    assert!(roomy.contains("clipped: by max_view_bytes=620"), "{roomy}");
}

/// A view without room for its header gives a notice: the fullest one that fits, never cut.
#[test]
fn the_notice_is_whole_and_names_both_limits() {
    let case = repo_map_case(
        "notice",
        &[("a.py", PLAIN), ("z.py", PLAIN)],
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    for (max_view_bytes, notice) in [
        (
            200,
            "Clipped by max_view_bytes=200 or the MCP result cap; see structuredContent.",
        ),
        (
            74,
            "Clipped by max_view_bytes=74 or the MCP result cap; see structuredContent.",
        ),
        (73, "max_view_bytes=73 or MCP result cap"),
        (40, "max_view_bytes=40 or MCP result cap"),
        (35, "max_view_bytes=35 or MCP result cap"),
        (34, "clipped"),
        (7, "clipped"),
        (6, ""),
        (1, ""),
    ] {
        let result = case.shape(max_view_bytes, WIDE_CAP);
        assert_eq!(result.meta["prism/view_notice_only"], json!(true));
        assert_eq!(result.content_text, notice, "{max_view_bytes}");
    }
}

/// Review round 2 of #1166: a notice longer than the 98 bytes it had before took a node from
/// `structuredContent` when the result cap was just large enough.
#[test]
fn the_notice_costs_no_carried_item() {
    let files: Vec<String> = (0..7).map(|i| format!("module_{i}.py")).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|f| (f.as_str(), PLAIN)).collect();
    let case = repo_map_case(
        "notice at the cap",
        &files,
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    let envelope = WIDE_CAP - crate::transport::payload_budget(WIDE_CAP);
    // The cap stands in the payload: take the size at a cap of as many digits.
    let carrier = case
        .carrier(7, 9_999)
        .wire_len(StructuredContentMode::Always);
    let cap = carrier + 98 + envelope;
    assert!((1_000..10_000).contains(&cap), "{cap}");
    let result = case.shape(200, cap);
    assert_eq!(result.meta["prism/view_notice_only"], json!(true));
    assert_eq!(structured_count(&result), 7);
}
