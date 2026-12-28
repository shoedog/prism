//! Test-only observer of the old detector selection sites (S2-WC).
//!
//! Input contract: valid source, default build, files the admission loop visits. The observer
//! records what `taint/run.rs` and the matchers it calls did on the parses they were given. It
//! grants no proof route, changes no output and does not exist in a non-test build. The joined
//! census over it is defined by `census.rs` and its tests, not by this text.

use crate::algorithms::taint::flat::SINK_PATTERNS;
use crate::algorithms::taint::go::sinks::{GO_CWE22_SINKS, GO_CWE78_SINKS};
use crate::algorithms::taint::js_ts::sink_tables::{
    JS_CWE22_SINKS, JS_CWE502_SINKS, JS_CWE78_SINKS, JS_CWE79_SINKS, JS_CWE89_SINKS,
    JS_CWE918_SINKS,
};
use crate::algorithms::taint::matches_sink;
use crate::algorithms::taint::python::sink_tables::{
    PY_CWE502_SINKS, PY_CWE79_SINKS, PY_CWE89_SINKS, PY_CWE918_SINKS,
};
use crate::algorithms::taint::sink_rules::NameSinks;
use crate::algorithms::taint_sinks::SinkClassifier;
use prism::ast::ParsedFile;
use prism::data_flow::{FlowPath, PathEdge};

use prism::frameworks::SinkPattern;
use prism::languages::Language;
use std::cell::RefCell;
use tree_sitter::Node;

/// The old admission branch that selected a detector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::algorithms::taint) enum Family {
    Flat,
    Configured,
    Wrapper,
    Structured,
    JsYaml,
    FlaskPath,
    FlaskInline,
    GoPrimary,
    GoPerPath,
    GoSecondary,
}

impl Family {
    pub(in crate::algorithms::taint) fn name(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Configured => "configured",
            Self::Wrapper => "wrapper",
            Self::Structured => "structured",
            Self::JsYaml => "js_yaml",
            Self::FlaskPath => "flask_path",
            Self::FlaskInline => "flask_inline",
            Self::GoPrimary => "go_primary",
            Self::GoPerPath => "go_per_path",
            Self::GoSecondary => "go_secondary",
        }
    }
}

/// What the old code matched: a flat rule, a name-detector origin, or a table entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::algorithms::taint) enum Tag {
    Flat(String),
    Name(String),
    Entry {
        language: String,
        table: &'static str,
        ordinal: usize,
    },
}

/// One selection by the old admission loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::algorithms::taint) struct Visit {
    pub(in crate::algorithms::taint) round: usize,
    pub(in crate::algorithms::taint) file: String,
    pub(in crate::algorithms::taint) line: usize,
    pub(in crate::algorithms::taint) family: Family,
    pub(in crate::algorithms::taint) tag: Tag,
    /// The parent's identifier/operator span or the selected call's callee leaf.
    pub(in crate::algorithms::taint) detector: Option<(usize, usize)>,
    /// The driving path and, when one edge drove it, that edge.
    pub(in crate::algorithms::taint) path: Option<(usize, Option<usize>)>,
    /// The old edge's destination span; `None` for a line hit or a spanless edge.
    pub(in crate::algorithms::taint) operand: Option<(usize, usize)>,
    pub(in crate::algorithms::taint) guard: Vec<String>,
}

#[derive(Default)]
pub(in crate::algorithms::taint) struct Observation {
    /// The final paths of each admission loop, in call order.
    pub(in crate::algorithms::taint) rounds: Vec<Vec<FlowPath>>,
    pub(in crate::algorithms::taint) visits: Vec<Visit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Table,
    FlaskRender,
    Yaml,
}

/// A selection a matcher made, waiting for the admission site that uses it.
#[derive(Clone, Copy)]
pub(in crate::algorithms::taint) struct Selected {
    line: usize,
    callee: Option<(usize, usize)>,
    pat: &'static SinkPattern,
    route: Route,
}

struct Recorder {
    observation: Observation,
    pending: Vec<Selected>,
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

/// RAII enable/reset of the thread-local recorder.
pub(in crate::algorithms::taint) struct Observer(());

impl Observer {
    pub(in crate::algorithms::taint) fn enable() -> Self {
        RECORDER.with_borrow_mut(|slot| {
            assert!(slot.is_none(), "an observer is already enabled");
            *slot = Some(Recorder {
                observation: Observation::default(),
                pending: Vec::new(),
            });
        });
        Self(())
    }

    pub(in crate::algorithms::taint) fn finish(self) -> Observation {
        RECORDER
            .with_borrow_mut(Option::take)
            .map(|recorder| recorder.observation)
            .unwrap_or_default()
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        RECORDER.with_borrow_mut(|slot| *slot = None);
    }
}

fn record(f: impl FnOnce(&mut Recorder)) {
    RECORDER.with_borrow_mut(|slot| {
        if let Some(recorder) = slot {
            f(recorder);
        }
    });
}

fn span(node: &Node<'_>) -> (usize, usize) {
    (node.start_byte(), node.end_byte())
}

/// The callee leaf: `c` in `a.b.c(..)`, the identifier itself otherwise.
fn leaf(mut node: Node<'_>) -> (usize, usize) {
    loop {
        let field = match node.kind() {
            "member_expression" => "property",
            "attribute" => "attribute",
            "selector_expression" => "field",
            _ => return span(&node),
        };
        match node.child_by_field_name(field) {
            Some(next) => node = next,
            None => return span(&node),
        }
    }
}

pub(in crate::algorithms::taint) fn callee_leaf(call: &Node<'_>) -> Option<(usize, usize)> {
    let function = call
        .child_by_field_name("function")
        .or_else(|| call.child_by_field_name("constructor"))?;
    Some(leaf(function))
}

fn tables(parsed: &ParsedFile) -> Vec<(&'static str, &'static [SinkPattern])> {
    let language = parsed.language;
    if language.is_js_family() {
        vec![
            ("JS_CWE79_SINKS", JS_CWE79_SINKS),
            ("JS_CWE89_SINKS", JS_CWE89_SINKS),
            ("JS_CWE918_SINKS", JS_CWE918_SINKS),
            ("JS_CWE502_SINKS", JS_CWE502_SINKS),
            ("JS_CWE78_SINKS", JS_CWE78_SINKS),
            ("JS_CWE22_SINKS", JS_CWE22_SINKS),
        ]
    } else if language == Language::Python {
        vec![
            ("PY_CWE79_SINKS", PY_CWE79_SINKS),
            ("PY_CWE89_SINKS", PY_CWE89_SINKS),
            ("PY_CWE918_SINKS", PY_CWE918_SINKS),
            ("PY_CWE502_SINKS", PY_CWE502_SINKS),
        ]
    } else if language == Language::Go {
        let mut tables = vec![
            ("GO_CWE78_SINKS", GO_CWE78_SINKS),
            ("GO_CWE22_SINKS", GO_CWE22_SINKS),
        ];
        if let Some(framework) = parsed.framework() {
            tables.push((framework.name, framework.sinks));
        }
        tables
    } else {
        Vec::new()
    }
}

/// The table entry a selected pattern is: language, table and ordinal within the table.
/// Entries are told apart by address first and by value (path, category, slots, whether a
/// semantic check exists) second, so Go's two `exec.Command` entries stay distinct.
pub(in crate::algorithms::taint) fn entry_tag(parsed: &ParsedFile, pat: &SinkPattern) -> Tag {
    let language = format!("{:?}", parsed.language);
    let tables = tables(parsed);
    let same_value = |row: &SinkPattern| {
        row.call_path == pat.call_path
            && row.category == pat.category
            && row.tainted_arg_indices == pat.tainted_arg_indices
            && row.semantic_check.is_some() == pat.semantic_check.is_some()
    };
    let found = tables
        .iter()
        .find_map(|(table, rows)| {
            let ordinal = rows.iter().position(|row| std::ptr::eq(row, pat))?;
            Some((*table, ordinal))
        })
        .or_else(|| {
            tables.iter().find_map(|(table, rows)| {
                let ordinal = rows.iter().position(same_value)?;
                Some((*table, ordinal))
            })
        });
    let (table, ordinal) = found.unwrap_or(("unlisted", usize::MAX));
    Tag::Entry {
        language,
        table,
        ordinal,
    }
}

fn push_pending(
    line: usize,
    callee: Option<(usize, usize)>,
    pat: &'static SinkPattern,
    route: Route,
) {
    record(|recorder| {
        recorder.pending.push(Selected {
            line,
            callee,
            pat,
            route,
        });
    });
}

fn path_position(
    paths: &[FlowPath],
    path: &FlowPath,
    edge: Option<&PathEdge>,
) -> Option<(usize, Option<usize>)> {
    let index = paths
        .iter()
        .position(|candidate| std::ptr::eq(candidate, path))?;
    let edge = edge.and_then(|edge| path.edges.iter().position(|e| std::ptr::eq(e, edge)));
    Some((index, edge))
}

struct Site<'a> {
    file: &'a str,
    line: usize,
    family: Family,
    tag: Tag,
    detector: Option<(usize, usize)>,
    path: Option<(usize, Option<usize>)>,
    operand: Option<(usize, usize)>,
    guard: Vec<String>,
}

fn push_visit(site: Site<'_>) {
    record(|recorder| {
        let round = recorder.observation.rounds.len().saturating_sub(1);
        recorder.observation.visits.push(Visit {
            round,
            file: site.file.to_string(),
            line: site.line,
            family: site.family,
            tag: site.tag,
            detector: site.detector,
            path: site.path,
            operand: site.operand,
            guard: site.guard,
        });
    });
}

fn guard_of(path: &FlowPath) -> Vec<String> {
    path.cleansed_for.iter().map(|c| format!("{c:?}")).collect()
}

/// The old operand: the edge destination, absent for a spanless edge.
fn operand_of(edge: &PathEdge) -> Option<(usize, usize)> {
    (edge.to.start_byte < edge.to.end_byte).then_some((edge.to.start_byte, edge.to.end_byte))
}

fn inline_visit(parsed: &ParsedFile, line: usize, family: Family, selected: Option<Selected>) {
    let Some(selected) = selected else { return };
    push_visit(Site {
        file: &parsed.path,
        line,
        family,
        tag: entry_tag(parsed, selected.pat),
        detector: selected.callee,
        path: None,
        operand: None,
        guard: Vec::new(),
    });
}

/// Hooks. Each is called from one `#[cfg(test)]` line at the old selection site.
///
/// A matcher notes what it selected (`selected_*`); the admission site clears the notes before
/// it asks the matcher (`begin_site`) and takes them right after (`take_selected`), so a call
/// made for cleansing or strength never reaches a visit.
pub(in crate::algorithms::taint) fn begin_site() {
    record(|recorder| recorder.pending.clear());
}

pub(in crate::algorithms::taint) fn selected_call(
    _parsed: &ParsedFile,
    call: &Node<'_>,
    pat: &'static SinkPattern,
) {
    push_pending(
        call.start_position().row + 1,
        callee_leaf(call),
        pat,
        Route::Table,
    );
}

pub(in crate::algorithms::taint) fn selected_render(
    _parsed: &ParsedFile,
    call: &Node<'_>,
    pat: &'static SinkPattern,
) {
    push_pending(
        call.start_position().row + 1,
        callee_leaf(call),
        pat,
        Route::FlaskRender,
    );
}

pub(in crate::algorithms::taint) fn selected_yaml(
    _parsed: &ParsedFile,
    call: &Node<'_>,
    pat: &'static SinkPattern,
) {
    push_pending(
        call.start_position().row + 1,
        callee_leaf(call),
        pat,
        Route::Yaml,
    );
}

pub(in crate::algorithms::taint) fn selected_attribute(
    _parsed: &ParsedFile,
    attribute: &Node<'_>,
    pat: &'static SinkPattern,
) {
    let name = attribute
        .named_child(0)
        .map_or_else(|| span(attribute), |n| span(&n));
    push_pending(
        attribute.start_position().row + 1,
        Some(name),
        pat,
        Route::Table,
    );
}

pub(in crate::algorithms::taint) fn take_selected() -> Option<Selected> {
    RECORDER.with_borrow_mut(|slot| {
        let recorder = slot.as_mut()?;
        let last = recorder.pending.last().copied();
        recorder.pending.clear();
        last
    })
}

/// A flat identifier admitted on a path edge: built-in, configured or wrapper, first outcome.
pub(in crate::algorithms::taint) fn flat(
    classifier: &SinkClassifier,
    names: &NameSinks<'_>,
    paths: &[FlowPath],
    path: &FlowPath,
    edge: &PathEdge,
    parsed: &ParsedFile,
    id: &Node<'_>,
) {
    let text = parsed.node_text(id);
    let (family, tag) =
        if let Some(hit) = classifier.classify(&edge.to.file, parsed, *id, text, SINK_PATTERNS) {
            let rule = match hit.rule() {
                "legacy" => {
                    let pattern = SINK_PATTERNS.iter().find(|p| matches_sink(text, p));
                    format!("legacy:{}", pattern.copied().unwrap_or(""))
                }
                rule => rule.to_string(),
            };
            (Family::Flat, Tag::Flat(rule))
        } else if let Some((index, name)) = names
            .admission_patterns()
            .enumerate()
            .find(|(_, name)| matches_sink(text, name))
        {
            let family = if index < names.configured.len() {
                Family::Configured
            } else {
                Family::Wrapper
            };
            (family, Tag::Name(name.to_string()))
        } else {
            return;
        };
    push_visit(Site {
        file: &edge.to.file,
        line: edge.to.line,
        family,
        tag,
        detector: Some(span(id)),
        path: path_position(paths, path, Some(edge)),
        operand: operand_of(edge),
        guard: guard_of(path),
    });
}

/// A structured outcome admitted on a path edge (`selected` is what its matcher chose).
pub(in crate::algorithms::taint) fn structured(
    path: &FlowPath,
    edge: &PathEdge,
    paths: &[FlowPath],
    parsed: &ParsedFile,
    selected: Option<Selected>,
) {
    let family = match selected {
        Some(s) if s.route == Route::FlaskRender => Family::FlaskPath,
        _ => Family::Structured,
    };
    push_visit(Site {
        file: &edge.to.file,
        line: edge.to.line,
        family,
        tag: selected.map_or_else(
            || Tag::Flat("unselected".into()),
            |s| entry_tag(parsed, s.pat),
        ),
        detector: selected.and_then(|s| s.callee),
        path: path_position(paths, path, Some(edge)),
        operand: operand_of(edge),
        guard: guard_of(path),
    });
}

/// A JS inline-source YAML line, selected by the call whose note carries this line.
pub(in crate::algorithms::taint) fn yaml(parsed: &ParsedFile, line: usize) {
    let selected = RECORDER.with_borrow(|slot| {
        slot.as_ref()?
            .pending
            .iter()
            .find(|s| s.route == Route::Yaml && s.line == line)
            .copied()
    });
    inline_visit(parsed, line, Family::JsYaml, selected);
}

pub(in crate::algorithms::taint) fn flask_inline(
    parsed: &ParsedFile,
    line: usize,
    selected: Option<Selected>,
) {
    inline_visit(parsed, line, Family::FlaskInline, selected);
}

pub(in crate::algorithms::taint) fn go_primary(
    parsed: &ParsedFile,
    line: usize,
    selected: Option<Selected>,
) {
    inline_visit(parsed, line, Family::GoPrimary, selected);
}

/// Go branch 2: a path originating at the source line drove the match; no single edge did.
pub(in crate::algorithms::taint) fn go_per_path(
    paths: &[FlowPath],
    path: &FlowPath,
    parsed: &ParsedFile,
    line: usize,
    selected: Option<Selected>,
) {
    let Some(selected) = selected else { return };
    push_visit(Site {
        file: &parsed.path,
        line,
        family: Family::GoPerPath,
        tag: entry_tag(parsed, selected.pat),
        detector: selected.callee,
        path: path_position(paths, path, None),
        operand: None,
        guard: guard_of(path),
    });
}

pub(in crate::algorithms::taint) fn go_secondary(
    parsed: &ParsedFile,
    line: usize,
    selected: Option<Selected>,
) {
    inline_visit(parsed, line, Family::GoSecondary, selected);
}

pub(in crate::algorithms::taint) fn replace_fixture_paths(paths: &mut Vec<FlowPath>) {
    if let Some(fixture) = FIXTURE_PATHS.with_borrow_mut(Option::take) {
        *paths = fixture;
    }
    record(|recorder| recorder.observation.rounds.push(paths.clone()));
}

thread_local! {
    static FIXTURE_PATHS: RefCell<Option<Vec<FlowPath>>> = const { RefCell::new(None) };
}

pub(in crate::algorithms::taint) fn with_fixture_paths(paths: Vec<FlowPath>, run: impl FnOnce()) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            FIXTURE_PATHS.with_borrow_mut(|fixture| *fixture = None);
        }
    }
    FIXTURE_PATHS.with_borrow_mut(|fixture| {
        assert!(fixture.is_none());
        *fixture = Some(paths);
    });
    let _reset = Reset;
    run();
}

#[test]
fn raw_visit_fixtures_preserve_admission_without_rules() {
    use crate::algorithms::taint::{run, TaintConfig};
    use prism::access_path::AccessPath;
    use prism::ast::ParsedFile;
    use prism::cpg::CpgContext;
    use prism::data_flow::{FlowPath, PathEdge, VarAccessKind, VarLocation};
    use prism::diff::DiffInput;
    use prism::languages::Language;
    use std::collections::{BTreeMap, BTreeSet};

    let file = "a.js";
    let parsed = ParsedFile::parse(
        file,
        "function f(x) {\n  audit(x);\n}\n",
        Language::JavaScript,
    )
    .unwrap();
    let from = VarLocation {
        file: file.into(),
        function: "f".into(),
        function_start_line: 1,
        line: 1,
        path: AccessPath::simple("x"),
        start_byte: 11,
        end_byte: 12,
        kind: VarAccessKind::Def,
    };
    let mut to = from.clone();
    to.line = 2;
    to.kind = VarAccessKind::Use;
    let x = parsed.source.find("audit(x").unwrap() + "audit(".len();
    to.start_byte = x;
    to.end_byte = x + 1;
    let located = FlowPath {
        edges: vec![PathEdge {
            from: from.clone().into(),
            to: to.into(),
        }],
        cleansed_for: BTreeSet::new(),
    };
    let mut spanless = located.clone();
    std::sync::Arc::make_mut(&mut spanless.edges[0].to).end_byte = x;
    let mut unlocated = located.clone();
    std::sync::Arc::make_mut(&mut unlocated.edges[0].to).start_byte += 1;
    std::sync::Arc::make_mut(&mut unlocated.edges[0].to).end_byte += 1;
    let files = BTreeMap::from([(file.into(), parsed)]);
    let ctx = CpgContext::build(&files, None);
    let diff = DiffInput::parse_unified_diff("");
    let config = TaintConfig {
        sources: vec![(file.into(), 1)],
        extra_sinks: vec!["=audit".into()],
        taint_from_diff: false,
        ..TaintConfig::default()
    };
    for paths in [
        vec![spanless.clone(), spanless],
        vec![located],
        vec![unlocated],
    ] {
        with_fixture_paths(paths, || {
            let result = run::slice(&ctx, &diff, &config).unwrap();
            let finding = result
                .findings
                .iter()
                .find(|f| f.line == 2 && f.category.as_deref() == Some("taint_sink"))
                .expect("raw visits preserve admission");
            assert!(finding.rules.is_empty());
        });
    }
}
