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
    full: Evidence,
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
    structured_cut: bool,
}

impl Candidate {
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
    fn candidates(
        &self,
        view: ViewOptions,
        cap: usize,
        mode: StructuredContentMode,
    ) -> Vec<Candidate> {
        let all = view_count(&self.evidence);
        let mut out = Vec::new();
        for shown in (0..=all).rev() {
            for carried in (shown..=all).rev() {
                let mut result = self.carrier(carried, cap);
                let clipped = shown < all;
                let view_data = build_view(
                    &self.session,
                    &self.evidence,
                    view,
                    &self.kind,
                    shown,
                    self.total,
                    self.total_edges,
                    self.clipped(),
                    (mode == StructuredContentMode::Always).then_some(carried),
                    clipped,
                    ViewDetails::Plain,
                );
                result.content_text = render_view(&view_data, view.format);
                insert_view_meta(&mut result.meta, view, clipped);
                out.push(Candidate {
                    shown,
                    carried,
                    wire: result.wire_len(mode),
                    text: result.content_text,
                    structured_cut: mode == StructuredContentMode::Always
                        && (self.clipped() || carried < all),
                });
            }
        }
        out
    }

    fn shape(&self, max_view_bytes: usize, cap: usize) -> McpToolResult {
        self.shape_mode(max_view_bytes, cap, StructuredContentMode::OmitDefaultPath)
    }

    fn shape_mode(
        &self,
        max_view_bytes: usize,
        cap: usize,
        mode: StructuredContentMode,
    ) -> McpToolResult {
        shape_navigation_result(
            &self.session,
            &self.full,
            self.evidence.clone(),
            self.total,
            self.total_edges,
            self.clipped(),
            Verbosity::Concise,
            cap,
            self.at(max_view_bytes),
            self.kind.clone(),
            ConciseShapeMode::Slim,
            mode,
        )
    }

    fn at(&self, max_view_bytes: usize) -> ViewOptions {
        let mut view = self.view;
        view.max_view_bytes = max_view_bytes;
        view
    }

    #[track_caller]
    fn check(
        &self,
        candidates: &[Candidate],
        max_view_bytes: usize,
        cap: usize,
        mode: StructuredContentMode,
    ) {
        let budget = crate::transport::payload_budget(cap);
        let label = format!(
            "{} max_view_bytes={max_view_bytes} cap={cap} mode={mode:?}",
            self.name
        );
        let retry_count = if mode == StructuredContentMode::Always && self.clipped() {
            let widened = shape_navigation_result(
                &self.session,
                &self.full,
                self.full.clone(),
                self.total,
                self.total_edges,
                false,
                Verbosity::Concise,
                cap,
                self.at(max_view_bytes),
                self.kind.clone(),
                ConciseShapeMode::Slim,
                mode,
            );
            structured_count(&widened)
        } else {
            0
        };
        let fits = |candidate: &&Candidate| {
            let advice = if !candidate.structured_cut {
                0
            } else if candidate.carried < retry_count {
                format!(" Set max_results={}.", self.total).len()
            } else {
                1 + details::narrow(&self.kind).len()
            };
            candidate.fits(max_view_bytes, budget.saturating_sub(advice))
        };
        let got = self.shape_mode(max_view_bytes, cap, mode);
        let best = candidates.iter().find(fits);
        if got.is_error {
            let one = self.carrier(1, cap).wire_len(mode);
            assert!(
                one > budget || best.is_none(),
                "{label}: an error although a candidate fits"
            );
            return;
        }
        assert!(got.content_text.len() <= max_view_bytes, "{label}");
        assert!(got.wire_len(mode) <= budget, "{label}");
        let Some(best) = best else {
            assert_eq!(got.meta["prism/view_notice_only"], json!(true), "{label}");
            return;
        };
        assert!(!got.meta.contains_key("prism/view_notice_only"), "{label}");
        assert_eq!(shown(&got), best.shown, "{label}: {}", got.content_text);
        assert_eq!(structured_count(&got), best.carried, "{label}");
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
    let full = evidence.clone();
    evidence.items.truncate(max_results.unwrap_or(total));
    Case {
        name,
        session,
        evidence,
        total,
        total_edges: 0,
        view,
        full,
        kind: NavigationViewKind::Callers {
            depth: 1,
            confidence: CallConfidence::All,
        },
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
        full: evidence.clone(),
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
        for mode in [
            StructuredContentMode::Always,
            StructuredContentMode::OmitDefaultPath,
        ] {
            // The byte limit alone: every size at which a view starts to fit, and steps between.
            let candidates = case.candidates(case.view, WIDE_CAP, mode);
            let mut limits: BTreeSet<usize> = candidates
                .iter()
                .flat_map(|c| [c.text.len() - 1, c.text.len()])
                .collect();
            limits.extend((1..candidates[0].text.len()).step_by(97));
            for limit in limits {
                case.check(&candidates, limit, WIDE_CAP, mode);
            }
            // The wire cap alone, and both limits together.
            let envelope = WIDE_CAP - crate::transport::payload_budget(WIDE_CAP);
            let caps: BTreeSet<usize> = candidates
                .iter()
                .flat_map(|c| [c.wire + envelope - 1, c.wire + envelope])
                .collect();
            let longest = candidates.iter().map(|c| c.text.len()).max().unwrap();
            for cap in caps {
                let candidates = case.candidates(case.view, cap, mode);
                for limit in [longest, candidates[0].text.len() * 2 / 3] {
                    case.check(&candidates, limit, cap, mode);
                }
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
    let candidates = case.candidates(case.view, WIDE_CAP, StructuredContentMode::OmitDefaultPath);
    let one = candidates.iter().find(|c| c.shown == 1).unwrap();
    let tight = case.shape(one.text.len(), WIDE_CAP);
    assert!(
        tight.content_text.contains("nodes: 1 of 11"),
        "{}",
        tight.content_text
    );
    assert!(
        tight
            .content_text
            .contains("Shown 1/11. max_view_bytes=80000"),
        "{}",
        tight.content_text
    );
    let roomy = case.shape(one.text.len() + 80, WIDE_CAP);
    assert_eq!(shown(&roomy), 1, "{}", roomy.content_text);
    assert!(
        roomy.content_text.contains("Set max_view_bytes=80000."),
        "{}",
        roomy.content_text
    );
}

/// A view without room for its header gives a notice: the fullest one that fits, never cut.
#[test]
fn the_notice_is_whole_at_each_limit() {
    let case = repo_map_case(
        "notice",
        &[("a.py", PLAIN), ("z.py", PLAIN)],
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    for (max_view_bytes, notice) in [
        (200, "0 of 2 shown. Set max_view_bytes=80000."),
        (40, "0 of 2 shown. Set max_view_bytes=80000."),
        (20, "0 of 2 shown."),
        (7, "Cut"),
        (3, "Cut"),
        (2, ""),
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
    let mode = StructuredContentMode::Always;
    let with_empty_notice = |cap| {
        let mut carrier = case.carrier(7, cap);
        insert_view_meta(&mut carrier.meta, case.view, true);
        carrier
            .meta
            .insert("prism/view_notice_only".into(), json!(true));
        carrier.wire_len(mode)
    };
    let cap = with_empty_notice(9_999) + 98 + envelope;
    assert!((1_000..10_000).contains(&cap), "{cap}");
    for cap in [cap, cap - 96] {
        let result = case.shape_mode(200, cap, mode);
        assert_eq!(result.meta["prism/view_notice_only"], json!(true));
        assert_eq!(structured_count(&result), 7);
        assert!(result.wire_len(mode) <= crate::transport::payload_budget(cap));
    }
}

#[test]
fn default_view_budget_is_32k() {
    assert_eq!(
        crate::input::parse_nodes_at(&json!({"file":"a.py","line":1}))
            .unwrap()
            .view
            .max_view_bytes,
        32_000
    );
}

#[test]
fn markdown_item_prints_its_location_once() {
    let case = callers_case(
        "locations",
        ViewOptions::default_markdown(EvidenceProfile::Impact),
        None,
    );
    let result = case.shape(32_000, WIDE_CAP);
    for row in result
        .content_text
        .lines()
        .filter(|line| line.contains("score="))
    {
        let location = row.split('`').nth(1).unwrap();
        let start = location
            .rsplit_once('-')
            .map_or(location, |(start, _)| start);
        assert_eq!(row.matches(start).count(), 1, "{row}");
        assert!(
            row.contains("function ") && row.contains("call site line"),
            "{row}"
        );
    }
    assert!(!result
        .content_text
        .lines()
        .any(|line| line.starts_with("## function ")));
}

#[test]
fn omitted_copy_leaves_room_for_more_visible_items() {
    let paths: Vec<_> = (0..90)
        .map(|i| format!("module_{i:02}_{}.py", "x".repeat(80)))
        .collect();
    let files: Vec<_> = paths.iter().map(|path| (path.as_str(), PLAIN)).collect();
    let case = repo_map_case(
        "tight wire",
        &files,
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    let cap = 12_000;
    let omitted = case.shape(32_000, cap);
    let always = shape_navigation_result(
        &case.session,
        &case.evidence,
        case.evidence.clone(),
        case.total,
        case.total_edges,
        false,
        Verbosity::Concise,
        cap,
        case.at(32_000),
        case.kind,
        ConciseShapeMode::Slim,
        StructuredContentMode::Always,
    );
    assert!(
        shown(&omitted) > shown(&always),
        "shown in both modes: {}",
        shown(&always)
    );
    assert!(
        omitted.wire_len(StructuredContentMode::OmitDefaultPath)
            <= crate::transport::payload_budget(cap)
    );
}

fn shown(result: &McpToolResult) -> usize {
    let text = &result.content_text;
    if result.meta[CONTENT_TEXT_FORMAT_META_KEY] == json!("agent_json") {
        let view: Value = serde_json::from_str(text).unwrap();
        return view["summary"]["visible_items"].as_u64().unwrap() as usize;
    }
    text.lines()
        .find_map(|line| {
            line.strip_prefix("items: ")
                .or_else(|| line.strip_prefix("matches: "))
                .or_else(|| line.strip_prefix("Shown "))
                .or_else(|| line.split_once(" matches.").map(|(count, _)| count))
        })
        .unwrap()
        .split([' ', '/'])
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

fn advised_limit(text: &str, option: &str) -> usize {
    let (_, after) = text
        .split_once(&format!("Set {option}="))
        .unwrap_or_else(|| panic!("{text}"));
    after.split('.').next().unwrap().parse().unwrap()
}

#[test]
fn cut_advice_names_the_effective_limit() {
    let view = ViewOptions::default_markdown(EvidenceProfile::Impact);
    let case = callers_case("view byte cut", view, None);
    let byte_cut = case.shape(900, WIDE_CAP);
    assert!(byte_cut.content_text.contains("shown."));
    let more_bytes = advised_limit(&byte_cut.content_text, "max_view_bytes");
    assert!(shown(&case.shape(more_bytes, WIDE_CAP)) > shown(&byte_cut));

    let result_cut = callers_case("max results", view, Some(2)).shape(32_000, WIDE_CAP);
    assert!(result_cut.content_text.contains("2 of 6 shown."));
    let more_results = advised_limit(&result_cut.content_text, "max_results");
    let more = callers_case("max results retry", view, Some(more_results)).shape(32_000, WIDE_CAP);
    assert!(shown(&more) > shown(&result_cut));

    let json_cut = callers_case(
        "JSON max results",
        agent_json(EvidenceProfile::Impact),
        Some(2),
    )
    .shape(32_000, WIDE_CAP);
    let text: Value = serde_json::from_str(&json_cut.content_text).unwrap();
    assert_eq!(
        text["cut_advice"],
        format!("Set max_results={more_results}.")
    );
    assert!(text["summary"].get("canonical_items").is_none());
}

#[test]
fn a_server_cut_advises_narrowing_even_at_the_max_view_bytes() {
    let paths: Vec<_> = (0..12)
        .map(|idx| format!("a{idx:02}_{}.py", "x".repeat(175)))
        .collect();
    let mut files: Vec<_> = paths.iter().map(|path| (path.as_str(), PLAIN)).collect();
    files.extend([
        ("b.py", PLAIN),
        ("c.py", PLAIN),
        ("d.py", PLAIN),
        (
            "z.py",
            "import b\nimport c\nimport d\n\ndef run():\n    return b.f() + c.f() + d.f()\n",
        ),
    ]);
    let broad = repo_map_case(
        "broad",
        &files,
        ViewOptions::default_markdown(EvidenceProfile::Orientation),
    );
    let narrow = |cap| {
        let tool = crate::registry::ToolRegistry::nav_v1();
        let ctx = crate::registry::ToolContext::new(
            &broad.session,
            cap,
            ConciseShapeMode::Slim,
            StructuredContentMode::OmitDefaultPath,
        );
        (tool.get("nav_module_deps").unwrap().handler)(&ctx, &json!({"file":"z.py"}))
    };
    // Pick a tight cap at which the narrower scope both fits and shows more entries.
    let cap = (700..1_600)
        .find(|&cap| {
            let result = broad.shape(MAX_VIEW_BYTES_CAP, cap);
            let narrower = narrow(cap);
            result.content_text.contains("shown. Narrow the query.")
                && !result.meta.contains_key("prism/view_notice_only")
                && !narrower.meta.contains_key("prism/view_notice_only")
                && shown(&narrower) > shown(&result)
        })
        .expect("a cap where narrowing increases the shown count");
    let result = broad.shape(MAX_VIEW_BYTES_CAP, cap);
    assert!(result.content_text.contains("shown. Narrow the query."));
    assert!(!result.content_text.contains("Set max_view_bytes="));
}

#[test]
fn forty_byte_view_has_a_whole_notice() {
    let case = callers_case(
        "tiny",
        ViewOptions::default_markdown(EvidenceProfile::Impact),
        None,
    );
    let result = case.shape(40, WIDE_CAP);
    assert_eq!(result.content_text, "0/6 matches. max_view_bytes=80000");
}
