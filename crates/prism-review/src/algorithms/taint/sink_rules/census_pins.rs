//! Pin census (S2-WC): the joined census over a directory of pinned review inputs.
//!
//! Input contract: valid source, default build, files the admission loop visits. Each input is
//! loaded and built like `prism --algorithm taint` (`load_review_inputs`, `build_context`,
//! `run_algorithm`), once per analysis variant: baseline (context off) and expanded (import
//! context). The adapter decisions do not exist yet, so every located operand is supplied as a
//! pending child. The report is defined by `join` and `report`, not by this text.
//!
//! `cargo test -p prism-review --lib census_pinned_inputs -- --ignored` with `PIN_INPUTS=<dir>`
//! (holding `inputs.tsv`, rows `name<TAB>repo<TAB>diff`, relative paths read against the
//! directory) and `PIN_OUT=<report path>`.

use super::census::{join, Admission, Census, Child, Decision, Parent};
use super::old_visits::{Family, Observation, Observer, Visit};
use crate::api::{
    build_context, load_review_inputs, run_algorithm, run_review_authorized, AlgorithmParams,
    ReviewAuthority, ReviewInputs, ReviewOptions, TaintContextMode,
};
use anyhow::{bail, Context, Result};
use prism::ast::ParsedFile;
use prism::cpg::CpgContext;
use prism::slice::{SliceConfig, SliceFinding, SlicingAlgorithm};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

struct Pin {
    name: String,
    repo: PathBuf,
    diff: PathBuf,
}

fn read_pins(dir: &Path) -> Result<Vec<Pin>> {
    let manifest = dir.join("inputs.tsv");
    let text = std::fs::read_to_string(&manifest)
        .with_context(|| format!("read {}", manifest.display()))?;
    let resolve = |cell: &str| {
        let path = Path::new(cell);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            dir.join(path)
        }
    };
    let mut pins = Vec::new();
    for (number, row) in text.lines().enumerate() {
        let row = row.trim_end();
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = row.split('\t').collect();
        if cells.len() < 3 {
            bail!(
                "{}:{}: expected name, repo, diff",
                manifest.display(),
                number + 1
            );
        }
        if cells[0] == "name" && number == 0 {
            continue;
        }
        pins.push(Pin {
            name: cells[0].to_string(),
            repo: resolve(cells[1]),
            diff: resolve(cells[2]),
        });
    }
    if pins.is_empty() {
        bail!("{} lists no input", manifest.display());
    }
    Ok(pins)
}

fn run_variant(
    inputs: &ReviewInputs,
    ctx: &CpgContext<'_>,
    repo: &Path,
    expanded: bool,
) -> Result<(Observation, Vec<SliceFinding>)> {
    // The observer is thread-local: enable it on the thread that runs the admission loop.
    prism::api::with_build_pool(|| {
        let observer = Observer::enable();
        let mut params = AlgorithmParams::default();
        let config = SliceConfig::default();
        let findings = if expanded {
            params.taint_context.mode = TaintContextMode::Imports;
            run_review_authorized(
                ctx,
                ReviewAuthority::capture(inputs),
                &[SlicingAlgorithm::Taint],
                &config,
                &params,
                repo,
            )
            .findings
        } else {
            run_algorithm(SlicingAlgorithm::Taint, ctx, inputs, &config, &params, repo)?.findings
        };
        Ok((observer.finish(), findings))
    })
}

fn admissions(input: &str, variant: &str, findings: &[SliceFinding]) -> Vec<Admission> {
    findings
        .iter()
        .map(|f| Admission {
            input: input.to_string(),
            variant: variant.to_string(),
            file: f.file.clone(),
            line: f.line,
            category: f.category.clone().unwrap_or_default(),
            severity: f.severity.clone(),
        })
        .collect()
}

/// The operand candidates of the selected site: the arguments of the call whose callee holds
/// `detector`, the value of an assignment whose target holds it, or an HTML attribute itself.
fn operand_candidates(parsed: &ParsedFile, detector: (usize, usize)) -> Vec<(usize, usize)> {
    let Some(leaf) = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(detector.0, detector.1)
    else {
        return Vec::new();
    };
    let holds = |outer: Option<tree_sitter::Node<'_>>| {
        outer.is_some_and(|n| n.start_byte() <= detector.0 && detector.1 <= n.end_byte())
    };
    for node in std::iter::successors(Some(leaf), tree_sitter::Node::parent) {
        if node.kind() == "jsx_attribute" {
            return vec![(node.start_byte(), node.end_byte())];
        }
        let callee = node
            .child_by_field_name("function")
            .or_else(|| node.child_by_field_name("constructor"));
        if holds(callee) {
            let Some(arguments) = node.child_by_field_name("arguments") else {
                return Vec::new();
            };
            let mut cursor = arguments.walk();
            return arguments
                .named_children(&mut cursor)
                .filter(|n| !n.is_extra())
                // A keyword argument's operand is its value; the keyword is a label.
                .map(|n| match n.kind() {
                    "keyword_argument" => n.child_by_field_name("value").unwrap_or(n),
                    _ => n,
                })
                .map(|n| (n.start_byte(), n.end_byte()))
                .collect();
        }
        if parsed.language.is_assignment_node(node.kind())
            && holds(node.child_by_field_name("left"))
        {
            return node
                .child_by_field_name("right")
                .map(|n| vec![(n.start_byte(), n.end_byte())])
                .unwrap_or_default();
        }
    }
    Vec::new()
}

/// Where an old edge destination lies relative to the operand candidates of its site.
enum Destination {
    /// Inside a candidate, at a node whose kind is listed in `READ_KINDS`.
    Operand((usize, usize)),
    /// Inside a candidate, but the destination's node kind is not on `READ_KINDS` (a literal,
    /// a JS property key).
    NotRead,
    /// Inside no candidate (an assignment target, a callee, a Python keyword-argument label).
    Outside,
}

/// The kinds of node an edge destination may be to count as a read: identifiers and the
/// member/field/attribute/selector/subscript expressions that name a path. Every other kind
/// (literals of any language, labels such as property names, comments) is not a read.
pub(super) const READ_KINDS: &[&str] = &[
    "identifier",
    "shorthand_property_identifier",
    "this",
    "member_expression",
    "attribute",
    "selector_expression",
    "field_expression",
    "subscript_expression",
    "subscript",
    "index_expression",
];

fn classify(parsed: &ParsedFile, detector: (usize, usize), at: (usize, usize)) -> Destination {
    let candidate = operand_candidates(parsed, detector)
        .into_iter()
        .filter(|c| c.0 <= at.0 && at.1 <= c.1)
        .min_by_key(|c| c.1 - c.0);
    let Some(operand) = candidate else {
        return Destination::Outside;
    };
    let leaf = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(at.0, at.1);
    if leaf.is_some_and(|n| READ_KINDS.contains(&n.kind())) {
        Destination::Operand(operand)
    } else {
        Destination::NotRead
    }
}

/// Prospective children, every adapter decision pending. An edge-driven visit whose destination
/// is a read inside an operand candidate of its selected site gives a child at that operand; one
/// whose destination lies outside every candidate (an assignment target) or in literal text
/// gives none. A located visit with no destination (line hit, spanless edge, per-path) gives a
/// child keyed by its parent alone, only for a parent that has no operand child, so such a
/// parent is pending rather than unreached.
pub(super) fn pending_children(
    observation: &Observation,
    files: &BTreeMap<String, ParsedFile>,
) -> Vec<Child> {
    let child = |v: &Visit, span, operand, edge| Child {
        parent: Parent::of(v, span),
        operand,
        slot: None,
        decision: Decision::Pending,
        edge,
    };
    let mut children = Vec::new();
    let mut bare: Vec<Child> = Vec::new();
    for v in &observation.visits {
        let Some(span) = v.detector else { continue };
        let Some(destination) = v.operand else {
            bare.push(child(v, span, None, None));
            continue;
        };
        let Some(parsed) = files.get(&v.file) else {
            continue;
        };
        let Destination::Operand(operand) = classify(parsed, span, destination) else {
            continue;
        };
        let Some((path, Some(edge))) = v.path else {
            continue;
        };
        children.push(child(v, span, Some(operand), Some((v.round, path, edge))));
    }
    let covered: BTreeSet<Parent> = children.iter().map(|c| c.parent.clone()).collect();
    let mut seen = BTreeSet::new();
    children.extend(
        bare.into_iter()
            .filter(|c| !covered.contains(&c.parent) && seen.insert(c.parent.clone())),
    );
    children
}

fn span(span: Option<(usize, usize)>) -> String {
    span.map_or("-".to_string(), |(a, b)| format!("{a}-{b}"))
}

/// The D-5 reference evidence of one visit on an admitted key.
fn evidence_line(
    input: &str,
    variant: &str,
    v: &Visit,
    files: &BTreeMap<String, ParsedFile>,
) -> String {
    let dest = match (v.operand, v.detector, files.get(&v.file)) {
        (None, _, _) => "none",
        (Some(at), Some(span), Some(parsed)) => match classify(parsed, span, at) {
            Destination::Operand(_) => "read",
            Destination::NotRead => "not_read",
            Destination::Outside => "outside",
        },
        _ => "unlocated",
    };
    let channel = match v.path {
        Some((path, Some(edge))) => format!("path#{path}.{edge}"),
        Some((path, None)) => format!("path#{path}"),
        None => "inline".to_string(),
    };
    format!(
        "evidence\t{input}\t{variant}\t{}:{}\t{}\t{:?}\tparent={}\toperand={}\tdest={dest}\t{channel}\tguard={}\n",
        v.file,
        v.line,
        v.family.name(),
        v.tag,
        span(v.detector),
        span(v.operand),
        v.guard.join("+"),
    )
}

struct Report {
    total: Census,
    inputs: String,
    evidence: String,
    errors: Vec<String>,
}

fn census_input(pin: &Pin, report: &mut Report) -> Result<()> {
    let diff = std::fs::read_to_string(&pin.diff)
        .with_context(|| format!("read {}", pin.diff.display()))?;
    let mut options = ReviewOptions::new(&pin.repo);
    options.no_cache = true;
    let inputs = load_review_inputs(&options, &diff)?;
    let built = build_context(&inputs, &options)?;
    for (variant, expanded) in [("baseline", false), ("expanded", true)] {
        let (observation, findings) = run_variant(&inputs, &built.ctx, &pin.repo, expanded)?;
        let admitted = admissions(&pin.name, variant, &findings);
        let sinks: BTreeSet<_> = admitted
            .iter()
            .filter(|a| a.category == "taint_sink")
            .map(|a| (a.file.clone(), a.line))
            .collect();
        let children = pending_children(&observation, &inputs.files);
        let census = join(&admitted, &observation, &children, &inputs.files);
        report.inputs.push_str(&format!(
            "input\t{}\t{variant}\tsinks={}\tvisits={}\tmissing_operand={}\tline_hit={}\tparents={}\tunmatched={}\tmulti_rd_children={}\tmulti_rd_keys={}\n",
            pin.name,
            sinks.len(),
            census.count("visits.raw"),
            census.count("visits.missing_operand"),
            census.count("visits.line_hit"),
            census.count("parents.located"),
            census.count("unmatched.groups"),
            census.count("multi_rd.children"),
            census.count("multi_rd.keys"),
        ));
        for v in observation
            .visits
            .iter()
            .filter(|v| sinks.contains(&(v.file.clone(), v.line)))
        {
            report
                .evidence
                .push_str(&evidence_line(&pin.name, variant, v, &inputs.files));
        }
        report
            .total
            .merge(&format!("{}/{variant}", pin.name), census);
    }
    Ok(())
}

/// The joined report over every pin: totals, per-input rows, then the D-5 evidence.
pub(super) fn census_pins(dir: &Path) -> Result<String> {
    let mut report = Report {
        total: Census::default(),
        inputs: String::new(),
        evidence: String::new(),
        errors: Vec::new(),
    };
    for pin in read_pins(dir)? {
        if let Err(error) = census_input(&pin, &mut report) {
            report
                .errors
                .push(format!("error\t{}\t{error:#}\n", pin.name));
        }
    }
    let mut text = String::from("# totals (adapter decisions pending)\n");
    text.push_str(&report.total.render());
    text.push_str("# inputs\n");
    text.push_str(&report.inputs);
    text.push_str("# evidence\n");
    text.push_str(&report.evidence);
    text.push_str("# errors\n");
    text.push_str(&report.errors.concat());
    Ok(text)
}

#[test]
#[ignore = "pin census: set PIN_INPUTS=<dir with inputs.tsv> and PIN_OUT=<report>"]
fn census_pinned_inputs() {
    let dir = std::env::var("PIN_INPUTS").expect("PIN_INPUTS");
    let out = std::env::var("PIN_OUT").expect("PIN_OUT");
    let text = census_pins(Path::new(&dir)).expect("census");
    std::fs::write(&out, &text).expect("write report");
    assert!(!text.contains("\nerror\t"), "some inputs failed; see {out}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_census_runs_end_to_end_on_a_synthetic_pin() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        write(
            &root.join("repo/a.js"),
            "function f(req) {\n  eval(req.body);\n}\n",
        );
        write(
            &root.join("diff.json"),
            r#"{"files":[{"file_path":"a.js","modify_type":"Modified","diff_lines":[1]}]}"#,
        );
        write(
            &root.join("inputs.tsv"),
            "name\trepo\tdiff\nsynthetic\trepo\tdiff.json\n",
        );
        let text = census_pins(root).unwrap();
        let row = |prefix: &str| {
            text.lines()
                .find(|l| l.starts_with(prefix))
                .unwrap_or_else(|| panic!("{prefix} in {text}"))
                .to_string()
        };
        assert!(
            text.contains("# errors\n") && !text.contains("\nerror\t"),
            "{text}"
        );
        assert!(
            row("count\tadmission.keys.taint_sink\t").ends_with("\t2"),
            "{text}"
        );
        assert!(
            !text.contains("admission.sink_keys_without_visit"),
            "{text}"
        );
        assert!(row("count\tvisits.raw.flat\t").ends_with("\t2"), "{text}");
        assert!(
            text.contains("evidence\tsynthetic\tbaseline\ta.js:2\tflat"),
            "{text}"
        );
        assert!(
            text.contains("input\tsynthetic\texpanded\tsinks=1"),
            "{text}"
        );
        assert_eq!(Family::Flat.name(), "flat");
    }

    #[test]
    fn a_malformed_manifest_row_or_an_empty_one_is_an_error() {
        let dir = tempfile::TempDir::new().unwrap();
        write(&dir.path().join("inputs.tsv"), "only-one-cell\n");
        assert!(read_pins(dir.path()).is_err());
        write(&dir.path().join("inputs.tsv"), "name\trepo\tdiff\n");
        assert!(read_pins(dir.path()).is_err());
        assert!(read_pins(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn manifest_paths_resolve_against_the_directory_unless_absolute_and_skip_notes() {
        let dir = tempfile::TempDir::new().unwrap();
        let absolute = dir.path().join("elsewhere");
        let manifest = format!(
            "name\trepo\tdiff\n# a note\n\nrel\trepo\tdiff.json\nabs\t{}\t{}\n",
            absolute.display(),
            absolute.join("d.json").display()
        );
        write(&dir.path().join("inputs.tsv"), &manifest);
        let pins = read_pins(dir.path()).unwrap();
        let names: Vec<_> = pins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["rel", "abs"]);
        assert_eq!(pins[0].repo, dir.path().join("repo"));
        assert_eq!(pins[0].diff, dir.path().join("diff.json"));
        assert_eq!(pins[1].repo, absolute);
        assert_eq!(pins[1].diff, absolute.join("d.json"));
    }

    #[test]
    fn evidence_names_the_channel_that_drove_the_visit() {
        let visit = |path| Visit {
            round: 0,
            file: "a.js".into(),
            line: 2,
            family: Family::Flat,
            tag: crate::algorithms::taint::sink_rules::old_visits::Tag::Flat("r".into()),
            detector: Some((1, 2)),
            path,
            operand: None,
            guard: vec!["Sqli".into(), "Xss".into()],
        };
        let channel = |path| {
            let line = evidence_line("in", "baseline", &visit(path), &BTreeMap::new());
            line.split('\t').nth(9).unwrap().to_string()
        };
        assert_eq!(channel(Some((3, Some(1)))), "path#3.1");
        assert_eq!(channel(Some((3, None))), "path#3");
        assert_eq!(channel(None), "inline");
        let line = evidence_line("in", "baseline", &visit(None), &BTreeMap::new());
        assert!(line.contains("\tdest=none\t"), "{line}");
        assert!(line.ends_with("guard=Sqli+Xss\n"), "{line}");
    }

    #[test]
    fn an_input_that_cannot_be_read_is_reported_and_does_not_stop_the_others() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        write(
            &root.join("repo/a.js"),
            "function f(req) {\n  eval(req.body);\n}\n",
        );
        write(
            &root.join("diff.json"),
            r#"{"files":[{"file_path":"a.js","modify_type":"Modified","diff_lines":[1]}]}"#,
        );
        write(
            &root.join("inputs.tsv"),
            "name\trepo\tdiff\nbroken\trepo\tno-such-diff.json\ngood\trepo\tdiff.json\n",
        );
        let text = census_pins(root).unwrap();
        let errors = text.split("# errors\n").nth(1).unwrap();
        assert!(errors.starts_with("error\tbroken\t"), "{text}");
        assert!(errors.contains("no-such-diff.json"), "{text}");
        assert!(!errors.contains("error\tgood"), "{text}");
        assert!(text.contains("input\tgood\tbaseline\t"), "{text}");
        assert!(!text.contains("input\tbroken"), "{text}");
    }
}
