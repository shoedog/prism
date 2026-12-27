//! Wrapped call arguments in JavaScript, TypeScript and TSX (Refs #1093), end to end: the taint
//! walk and the flat taint of the default review over `tests/fixtures/value_feed_js/`. `rows.tsv`
//! holds, per function `r_<row>` of each file, the verdict before the hop (`base_*`) and the
//! expected one. A row where the two differ is RED without the hop; every other row is a control.
use crate::common::*;
use prism::navigation::types::Reachability;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::reasoning::types::ReasoningSummary;
use prism::repo_loader::load_repo;
use std::path::Path;
use std::sync::{Arc, OnceLock};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/value_feed_js");

struct Row {
    file: String,
    row: String,
    base: [char; 2], // walk, flat
    want: [char; 2],
    source: usize,
    sink: usize,
}

/// The seed (first `source()` line) and the sink (last `sink(` line) of `r_<row>`.
fn lines_of(text: &str, row: &str) -> (usize, usize) {
    let opens = |line: &str| {
        ["function ", "async function "]
            .iter()
            .find_map(|kw| line.strip_prefix(kw))
            .map(|rest| rest.split('(').next().unwrap_or("").to_string())
    };
    let mut inside = false;
    let (mut source, mut sink) = (0, 0);
    for (at, line) in text.lines().enumerate() {
        if let Some(name) = opens(line) {
            inside = name == format!("r_{row}");
        }
        if inside && source == 0 && line.contains("source()") {
            source = at + 1;
        }
        if inside && line.contains("sink(") {
            sink = at + 1;
        }
    }
    assert!(source > 0 && sink > 0, "row {row}: no source or sink");
    (source, sink)
}

fn text_of(name: &str) -> String {
    std::fs::read_to_string(Path::new(DIR).join(name)).unwrap()
}

fn rows() -> Vec<Row> {
    let texts: BTreeMap<_, _> = ["m.js", "m.ts", "m.tsx"]
        .into_iter()
        .map(|name| (name.to_string(), text_of(name)))
        .collect();
    let rows: Vec<_> = text_of("rows.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<_> = line.split('\t').collect();
            let verdict = |at: usize| cells[at].chars().next().unwrap();
            let (source, sink) = lines_of(&texts[cells[0]], cells[1]);
            Row {
                file: cells[0].to_string(),
                row: cells[1].to_string(),
                base: [verdict(3), verdict(5)],
                want: [verdict(4), verdict(6)],
                source,
                sink,
            }
        })
        .collect();
    assert_eq!(rows.len(), 114, "row count");
    rows
}

fn session_of(dir: &Path) -> NavigationSession {
    let repo = Arc::new(load_repo(dir).unwrap());
    NavigationSession {
        index: Arc::new(NavigationIndex::build(&repo)),
        repo,
    }
}

fn seed(file: &str, line: usize) -> SeedSpec {
    SeedSpec::Loc {
        file: file.to_string(),
        line,
    }
}

fn reasoning(
    session: &NavigationSession,
    file: &str,
    source: usize,
    sink: usize,
) -> ReasoningSummary {
    let found = taint_reaches(session, &[seed(file, source)], Some(&[seed(file, sink)]));
    found.unwrap().reasoning.unwrap()
}

/// The walk's verdict and the flat review's, for every row, over one index and one review context.
fn verdicts(rows: &[Row]) -> Vec<[char; 2]> {
    let session = session_of(Path::new(DIR));
    let ctx = CpgContext::build(&session.repo.files, None);
    rows.iter()
        .map(|row| {
            let walk = reasoning(&session, &row.file, row.source, row.sink).reachability;
            let diff = DiffInput {
                files: vec![DiffInfo {
                    file_path: row.file.clone(),
                    modify_type: ModifyType::Modified,
                    diff_lines: [row.source].into(),
                }],
            };
            let result = algorithms::run_slicing(
                &ctx,
                &diff,
                &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
            )
            .unwrap();
            let flat = result.blocks.iter().any(|block| {
                block
                    .file_line_map
                    .get(&row.file)
                    .is_some_and(|lines| lines.contains_key(&row.sink))
            });
            let letter = |reached| if reached { 'R' } else { 'N' };
            [letter(walk == Some(Reachability::Reached)), letter(flat)]
        })
        .collect()
}

fn mismatches(keep: impl Fn(&Row, usize) -> bool) -> Vec<String> {
    static GOT: OnceLock<Vec<[char; 2]>> = OnceLock::new();
    let rows = rows();
    let got = GOT.get_or_init(|| verdicts(&rows));
    let mut out = Vec::new();
    for (row, got) in rows.iter().zip(got) {
        for (at, mode) in ["walk", "flat"].into_iter().enumerate() {
            if keep(row, at) && got[at] != row.want[at] {
                out.push(format!(
                    "{} {} {mode}: want {} got {}",
                    row.file, row.row, row.want[at], got[at]
                ));
            }
        }
    }
    out
}

#[test]
fn test_value_feed_js_covered_rows_cross_the_line() {
    let wrong = mismatches(|row, at| row.base[at] != row.want[at]);
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

/// Control: one-line rows, refused shapes and in-repo calls keep the verdict they had.
#[test]
fn test_value_feed_js_control_every_other_row_keeps_its_verdict() {
    let wrong = mismatches(|row, at| row.base[at] == row.want[at]);
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

/// The seed stands on the argument's own line, which has no statement of its own.
#[test]
fn test_value_feed_js_a_continuation_line_seed_reaches_the_sink() {
    let session = session_of(Path::new(DIR));
    for file in ["m.js", "m.ts", "m.tsx"] {
        let text = text_of(file);
        let (source, sink) = lines_of(&text, "j02");
        let argument = (source..sink)
            .find(|&at| text.lines().nth(at - 1) == Some("    src,"))
            .unwrap();
        let verdict = reasoning(&session, file, argument, sink).reachability;
        assert_eq!(verdict, Some(Reachability::Reached), "{file}");
    }
}

fn sink_lines(path: &str, source: &str, diff_line: usize) -> BTreeSet<usize> {
    let parsed = ParsedFile::parse(path, source, Language::JavaScript).unwrap();
    let files = BTreeMap::from([(path.to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: [diff_line].into(),
        }],
    };
    algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        None,
    )
    .unwrap()
    .findings
    .iter()
    .filter(|finding| finding.category.as_deref() == Some("taint_sink"))
    .map(|finding| finding.line)
    .collect()
}

#[test]
fn test_value_feed_js_wrapped_command_is_a_sink_finding() {
    let wrapped = "const cp = require('child_process');\nfunction f(req) {\n  const name = req.query.name;\n  const command = wrap(\n    name,\n  );\n  cp.exec(command);\n}\n";
    assert!(sink_lines("a.js", wrapped, 3).contains(&7));
    // Control: the second statement on the wrapped call's last line reads the source.
    let neighbour = "const cp = require('child_process');\nfunction f(req) {\n  const name = req.query.name;\n  const command = wrap(\n    1,\n  ); log(name);\n  cp.exec(command);\n}\n";
    assert!(!sink_lines("a.js", neighbour, 3).contains(&7));
}

/// The parity fixture `s2-js-sanitizer-through-return`: a wrapped call argument of a callee that
/// sanitizes stays sanitized, as its one-line twin does.
#[test]
fn test_value_feed_js_wrapped_sanitizer_through_a_callee_stays_sanitized() {
    let wrapped = include_str!("../../taint_parity/s2-js-sanitizer-through-return/a.js");
    let one_line = wrapped.replace("sanitize(\n    t);", "sanitize(t);\n");
    assert_ne!(wrapped, one_line, "the fixture changed shape");
    for source in [wrapped, one_line.as_str()] {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.js"), source).unwrap();
        let line_of = |mark: &str| source.lines().position(|l| l.contains(mark)).unwrap() + 1;
        let summary = reasoning(
            &session_of(dir.path()),
            "a.js",
            line_of("@SRC"),
            line_of("@SINK"),
        );
        assert_eq!(
            summary.reachability,
            Some(Reachability::Sanitized),
            "{source}"
        );
    }
}

fn assert_limit_verdict(file: &str, source: &str, want: Reachability) {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join(file), source).unwrap();
    let line_of = |mark: &str| source.lines().position(|l| l.ends_with(mark)).unwrap() + 1;
    let summary = reasoning(
        &session_of(dir.path()),
        file,
        line_of("@SRC"),
        line_of("@SINK"),
    );
    assert_eq!(summary.reachability, Some(want), "{source}");
}

/// Known limit: a value feed admits both arguments, while the sanitizer proof covers its first
/// argument. A wrapped second occurrence reaches the sink without that proof in both languages.
#[test]
fn test_value_feed_known_limit_repeated_sanitizer_argument() {
    use Reachability::{Reached, Sanitized};
    for (value, want) in [
        ("escapeHtml(x, x)", Sanitized),
        ("escapeHtml(x,\n    x\n  )", Reached),
        ("escapeHtml(\n    x\n  )", Sanitized),
    ] {
        let source = format!(
            "async function f() {{\n  const x = source(); // @SRC\n  const t = {value};\n  sink(t); // @SINK\n}}\n"
        );
        assert_limit_verdict("a.js", &source, want);
    }
    for (value, want) in [
        ("html.escape(x, x)", Sanitized),
        ("html.escape(x,\n        x\n    )", Reached),
    ] {
        let source = format!(
            "import html\n\ndef f():\n    x = input()  # @SRC\n    t = {value}\n    sink(t)  # @SINK\n"
        );
        assert_limit_verdict("a.py", &source, want);
    }
}

/// Known limit (#1256): the closure-read step starts from definitions reached by the first walk.
/// A wrapped call result reached only by a value feed is absent at its closure read.
#[test]
fn test_value_feed_js_known_limit_wrapped_result_read_in_a_closure() {
    use Reachability::{NotReached, Reached};
    let body = |value: &str| {
        format!("function f(p) {{\n  const x = source(); // @SRC\n  const t = {value};\n  const later = () => {{\n    sink(t); // @SINK\n  }};\n  return later;\n}}\n")
    };
    for (value, want) in [("format(x)", Reached), ("format(\n    x\n  )", NotReached)] {
        assert_limit_verdict("a.js", &body(value), want);
    }
}

/// Known limit: the definition's edge goes to the first occurrence of the name on the line.
/// An earlier key or spread can leave the certified argument without an incoming edge.
#[test]
fn test_value_feed_js_known_limit_earlier_key_or_spread_on_argument_line() {
    use Reachability::{NotReached, Reached};
    for (value, want) in [
        (r#"format({ x: "fixed" }, x)"#, Reached),
        ("format(\n    { x: \"fixed\" }, x\n  )", NotReached),
        ("format(...x, x)", Reached),
        ("format(\n    ...x, x\n  )", NotReached),
    ] {
        let source = format!(
            "function f() {{\n  const x = source(); // @SRC\n  const t = {value};\n  sink(t); // @SINK\n}}\n"
        );
        assert_limit_verdict("a.js", &source, want);
    }
}

/// Known limit: a callback read of the argument's name on the same line makes the certificate
/// refuse that argument.
#[test]
fn test_value_feed_js_known_limit_callback_reads_name_on_argument_line() {
    use Reachability::{NotReached, Reached};
    for (value, want) in [
        ("format(x, () => x)", Reached),
        ("format(\n    x, () => x\n  )", NotReached),
    ] {
        let source = format!(
            "function f() {{\n  const x = source(); // @SRC\n  const t = {value};\n  sink(t); // @SINK\n}}\n"
        );
        assert_limit_verdict("a.js", &source, want);
    }
}

/// `value_feed_stages/helper_twice.py` as JavaScript: a helper the ordinary walk entered with the
/// raw value and a wrapped assignment enters again.
const HELPER_TWICE: &str = "\
function once(p) {
  return p;
}

function outer(q) {
  const kept = once(q);
  return kept;
}

function sanitized_wrapped(src) { // seed
  const a = src;
  const b = a; // raw
  const first = once(b);
  const safe = escapeHtml(
    src,
  );
  const second = once(safe);
  observe(second); // sink
}

function sanitized_one_line(src) { // seed
  const a = src;
  const b = a; // raw
  const first = once(b);
  const safe = escapeHtml(src);
  const second = once(safe);
  observe(second); // sink
}

function plain_wrapped(src) { // seed
  const a = src;
  const b = a; // raw
  const first = once(b);
  const value = convert( // value
    src,
  );
  const second = once(value);
  observe(second); // sink
}

function plain_one_line(src) { // seed
  const a = src;
  const b = a; // raw
  const first = once(b);
  const value = convert(src); // value
  const second = once(value);
  observe(second); // sink
}

function deeper_wrapped(src) { // seed
  const first = outer(src); // raw
  const value = convert( // value
    src,
  );
  const second = once(value);
  observe(second); // sink
}

function deeper_one_line(src) { // seed
  const first = outer(src); // raw
  const value = convert(src); // value
  const second = once(value);
  observe(second); // sink
}
";

/// The line marked `// <mark>` inside `function <name>`.
fn marked(text: &str, name: &str, mark: &str) -> usize {
    let opens = format!("function {name}(");
    let start = text.lines().position(|l| l.starts_with(&opens)).unwrap();
    let comment = format!("// {mark}");
    let mut after = text.lines().skip(start);
    start + after.position(|l| l.ends_with(&comment)).unwrap() + 1
}

/// The verdict is the one-line twin's, and the witness goes through the wrapped value, in by the
/// call it leaves by, not through the raw value of the other call.
#[test]
fn test_value_feed_js_a_helper_entered_twice_reads_as_its_one_line_twin() {
    use Reachability::{Reached, Sanitized};
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("a.js"), HELPER_TWICE).unwrap();
    let session = session_of(dir.path());
    let mut wrong = Vec::new();
    for (name, want) in [
        ("sanitized_one_line", Sanitized),
        ("sanitized_wrapped", Sanitized),
        ("plain_one_line", Reached),
        ("plain_wrapped", Reached),
        ("deeper_one_line", Reached),
        ("deeper_wrapped", Reached),
    ] {
        let at = |mark| marked(HELPER_TWICE, name, mark);
        let found = taint_reaches(
            &session,
            &[seed("a.js", at("seed"))],
            Some(&[seed("a.js", at("sink"))]),
        )
        .unwrap();
        let got = found.reasoning.unwrap().reachability.unwrap();
        if got != want {
            wrong.push(format!("{name}: want {want:?} got {got:?}"));
        }
        let lines: Vec<_> = found
            .graph
            .iter()
            .flat_map(|graph| &graph.nodes)
            .map(|node| node.location.start_line)
            .collect();
        let raw = lines.contains(&at("raw"));
        if raw || (want == Reached && !lines.contains(&at("value"))) {
            wrong.push(format!("{name}: witness lines {lines:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
