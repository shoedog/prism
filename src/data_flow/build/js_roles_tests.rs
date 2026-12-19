//! Rule R, slice R1 (#1090): role-certified removal of named JS-family pairs whose use line holds
//! no lexical read of the name (property names, object keys, labels, JSX attribute names and
//! erased TypeScript type positions). Rows come from the track's fixture table (`ROWS.tsv`):
//! ruleU p1-p6, 684 t1-t11, the ruleU2 keep controls, plus R1-observable guard and lowering rows
//! (`guards.js`, `extra.tsx`, `pragma.js`). A drop row fails on the base; a keep row that the base
//! already satisfies is a control.
use super::{FileRefs, Producer};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeSet;
use std::path::PathBuf;

const FILES: [&str; 8] = [
    "ruleu.ts",
    "t684.ts",
    "keep.js",
    "roles.ts",
    "jsx.tsx",
    "extra.tsx",
    "pragma.js",
    "guards.js",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/js_roles")
}

fn language(file: &str) -> Language {
    match file.rsplit('.').next() {
        Some("js") => Language::JavaScript,
        Some("ts") => Language::TypeScript,
        Some("tsx") => Language::Tsx,
        other => panic!("fixture extension {other:?}"),
    }
}

fn parse(file: &str) -> ParsedFile {
    let source = std::fs::read_to_string(root().join(file)).unwrap();
    ParsedFile::parse(file, &source, language(file)).unwrap()
}

fn refs(file: &str) -> FileRefs {
    let parsed = parse(file);
    Producer::file_refs(&file.to_owned(), &parsed)
}

/// (file, row, path, def line, use line).
type Row = (&'static str, &'static str, &'static str, usize, usize);

/// R1 removes these pairs: every occurrence of the name on the use line has a non-read role.
const DROPS: &[Row] = &[
    // ruleU p1-p5: `text = existing.text` (the property name blocked rule U).
    ("ruleu.ts", "p1", "text", 2, 4),
    ("ruleu.ts", "p1", "text", 2, 6),
    ("ruleu.ts", "p1", "text", 4, 6),
    ("ruleu.ts", "p1", "text", 6, 4),
    ("ruleu.ts", "p2", "text", 11, 13),
    ("ruleu.ts", "p2", "text", 11, 15),
    ("ruleu.ts", "p2", "text", 13, 15),
    ("ruleu.ts", "p2", "text", 15, 13),
    ("ruleu.ts", "p3", "text", 20, 22),
    ("ruleu.ts", "p4", "text", 28, 30),
    ("ruleu.ts", "p5", "text", 35, 37),
    // 684 t1-t6, t8, t10: the only `x` on the line is in an erased type position.
    ("t684.ts", "t1", "x", 1, 3),
    ("t684.ts", "t2", "x", 5, 7),
    ("t684.ts", "t3", "x", 9, 11),
    ("t684.ts", "t4", "x", 14, 16),
    ("t684.ts", "t5", "x", 19, 21),
    ("t684.ts", "t5", "x", 19, 22),
    ("t684.ts", "t6", "x", 24, 26),
    ("t684.ts", "t8", "x", 34, 36),
    ("t684.ts", "t8", "x", 34, 37),
    ("t684.ts", "t8", "x", 34, 38),
    ("t684.ts", "t10", "x", 46, 48),
    ("t684.ts", "t10", "x", 46, 49),
    // Lowering boundary is name-specific: a non-factory JSX attribute name is no read.
    ("extra.tsx", "j5", "Q", 8, 10),
    ("pragma.js", "j7", "k", 9, 11),
    // Guard passes in strict code: the property `x` and the target are the line's only `x`.
    ("guards.js", "gs1", "x", 9, 11),
    // A `var` redeclarator name beside a property name.
    ("guards.js", "d1", "text", 21, 23),
];

/// R1 keeps these pairs (each is on the base: controls, abstentions and R2-R4 rows).
const KEEPS: &[Row] = &[
    // Reads beside the write or the property name.
    ("ruleu.ts", "p1-read", "text", 2, 8),
    ("ruleu.ts", "p1-read", "existing", 1, 4),
    ("ruleu.ts", "p1-member", "end", 1, 6),
    // Nested-callable occurrence: R abstains until R4 (p6, t7, t11).
    ("ruleu.ts", "p6", "text", 43, 45),
    ("t684.ts", "t7", "x", 29, 31),
    ("t684.ts", "t11", "x", 51, 53),
    ("t684.ts", "t11", "x", 51, 54),
    // Value operands are read (684 t9; `y as typeof x`).
    ("t684.ts", "t9", "x", 40, 42),
    ("t684.ts", "t9", "x", 40, 43),
    ("t684.ts", "t9", "x", 40, 44),
    ("t684.ts", "t3-value", "y", 9, 11),
    ("t684.ts", "t4-value", "y", 14, 16),
    ("t684.ts", "t6-value", "y", 24, 26),
    ("t684.ts", "t8-value", "y", 34, 36),
    // ruleU2 one-line keep controls.
    ("keep.js", "o1", "x", 2, 4),
    ("keep.js", "o2", "x", 8, 10),
    ("keep.js", "o3", "x", 14, 16),
    ("keep.js", "o4", "x", 20, 22),
    ("keep.js", "o5", "x", 26, 28),
    ("keep.js", "o6", "x", 32, 34),
    ("keep.js", "o7", "x", 38, 40),
    ("keep.js", "o8", "x", 44, 46),
    ("keep.js", "o9", "x", 50, 52),
    ("keep.js", "o10", "x", 56, 58),
    ("keep.js", "o11", "x", 62, 64),
    ("keep.js", "o12", "x", 68, 70),
    ("keep.js", "r4", "x", 74, 76),
    ("keep.js", "e4", "x", 80, 82),
    ("keep.js", "e5-r2", "x", 87, 89),
    ("keep.js", "e5b", "x", 138, 140),
    // Owner guard (ga, ge, gx) and the R2 strict row (gs keeps in R1: a nested target).
    ("keep.js", "ga", "x", 93, 95),
    ("keep.js", "gs-r2", "x", 99, 101),
    ("keep.js", "ge", "x", 104, 106),
    ("keep.js", "gx", "x", 109, 111),
    ("guards.js", "ga1", "x", 1, 4),
    ("guards.js", "ga1", "x", 2, 4),
    ("guards.js", "ge1", "x", 14, 17),
    ("guards.js", "ge1", "x", 15, 17),
    // Formals are not on R1's non-read list: the signature line keeps its pairs.
    ("guards.js", "gs1-formal", "x", 9, 7),
    ("guards.js", "nested1", "text", 27, 29),
    // Member-span abstention (mp) and its neighbours.
    ("keep.js", "mp", "x.p", 132, 133),
    ("keep.js", "mp", "x", 131, 132),
    ("keep.js", "mp", "x", 131, 134),
    // Role boundaries c1-c6 (reads), decorated and accessor rows (nested until R4).
    ("roles.ts", "c1", "X", 2, 4),
    ("roles.ts", "c2", "X", 8, 10),
    ("roles.ts", "c3", "X", 14, 16),
    ("roles.ts", "c4", "X", 20, 22),
    ("roles.ts", "c5", "X", 26, 28),
    ("roles.ts", "c6", "x", 32, 34),
    ("roles.ts", "lm", "X", 44, 46),
    ("roles.ts", "lu-r4", "X", 50, 52),
    ("roles.ts", "lp", "X", 67, 69),
    ("roles.ts", "lq", "X", 73, 75),
    ("roles.ts", "lr-r4", "X", 79, 81),
    // JSX: element name and attribute value read (j1); factory names (j3, j4, j6).
    ("jsx.tsx", "j1", "X", 2, 4),
    ("jsx.tsx", "j3", "React", 14, 16),
    ("jsx.tsx", "j3", "React", 14, 13),
    ("jsx.tsx", "j3", "React", 16, 13),
    ("extra.tsx", "j4", "React", 2, 4),
    ("pragma.js", "j6", "h", 3, 5),
];

/// No pair on the base, none after R1 (role rows: un, lb, nt, c7, im, j2).
const ABSENT: &[Row] = &[
    ("keep.js", "un", "undefined", 115, 117),
    ("keep.js", "lb", "x", 120, 122),
    ("keep.js", "nt", "target", 126, 128),
    ("roles.ts", "c7", "X", 38, 40),
    ("roles.ts", "im", "meta", 56, 58),
    ("jsx.tsx", "j2", "X", 8, 10),
];

fn key(e: &crate::data_flow::FlowEdge) -> (String, usize, usize) {
    (e.from.path.to_string(), e.from.line, e.to.line)
}

fn has(refs: &FileRefs, path: &str, def: usize, use_line: usize) -> bool {
    refs.edges
        .iter()
        .any(|e| key(e) == (path.to_owned(), def, use_line))
}

#[test]
fn rule_r1_rows() {
    let mut failures = Vec::new();
    for file in FILES {
        let refs = refs(file);
        for &(f, row, path, def, use_line) in DROPS.iter().filter(|r| r.0 == file) {
            if has(&refs, path, def, use_line) {
                failures.push(format!(
                    "{f} {row}: {path}@{def} -> {path}@{use_line} must be dropped"
                ));
            }
        }
        for &(f, row, path, def, use_line) in KEEPS.iter().filter(|r| r.0 == file) {
            if !has(&refs, path, def, use_line) {
                failures.push(format!(
                    "{f} {row}: {path}@{def} -> {path}@{use_line} must be kept"
                ));
            }
        }
        for &(f, row, path, def, use_line) in ABSENT.iter().filter(|r| r.0 == file) {
            if has(&refs, path, def, use_line) {
                failures.push(format!(
                    "{f} {row}: {path}@{def} -> {path}@{use_line} has no pair"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// e4 and mp: the surviving endpoints keep the base's bytes (the collectors are not filtered).
#[test]
fn rule_r1_surviving_endpoint_bytes() {
    let keep = refs("keep.js");
    let find = |path: &str, def: usize, use_line: usize| {
        keep.edges
            .iter()
            .find(|e| key(e) == (path.to_owned(), def, use_line))
            .map(|e| {
                (
                    e.from.start_byte,
                    e.from.end_byte,
                    e.to.start_byte,
                    e.to.end_byte,
                )
            })
    };
    assert_eq!(
        find("x", 80, 82),
        Some((985, 986, 1016, 1017)),
        "e4 endpoint is the first collected span"
    );
    assert_eq!(
        find("x.p", 132, 133),
        Some((1697, 1700, 1720, 1733)),
        "mp member read"
    );
}

/// One line per Def, Use and edge (with bytes and label) plus the file's statistics.
fn render(refs: &FileRefs) -> Vec<String> {
    let loc = |l: &crate::data_flow::VarLocation| {
        format!(
            "{}@{}:{}@{}[{}..{}]",
            l.function, l.function_start_line, l.path, l.line, l.start_byte, l.end_byte
        )
    };
    let mut out = BTreeSet::new();
    for locs in refs.defs.values() {
        out.extend(locs.iter().map(|l| format!("D {}", loc(l))));
    }
    for locs in refs.uses.values() {
        out.extend(locs.iter().map(|l| format!("U {}", loc(l))));
    }
    for e in &refs.edges {
        let label = refs.labels.get(&(e.from.clone(), e.to.clone()));
        out.insert(format!("E {} -> {} {label:?}", loc(&e.from), loc(&e.to)));
    }
    let mut lines: Vec<String> = out.into_iter().collect();
    lines.push(format!("S {:?}", refs.rd_function_stats));
    lines
}

fn snapshot_path() -> PathBuf {
    root().join("base.snapshot")
}

/// Node identity, endpoint bytes, labels and statistics equal the base's (frozen in
/// `base.snapshot`); the only difference is the declared drop set (removal only).
/// `PRISM_JS_ROLES_BLESS=1` rewrites the snapshot from the base behaviour.
#[test]
fn rule_r1_parity_with_base_snapshot() {
    if std::env::var_os("PRISM_JS_ROLES_BLESS").is_some() {
        let mut text = String::new();
        for file in FILES {
            text.push_str(&format!("# {file}\n"));
            for line in render(&refs(file)) {
                text.push_str(&line);
                text.push('\n');
            }
        }
        std::fs::write(snapshot_path(), text).unwrap();
    }
    let snapshot = std::fs::read_to_string(snapshot_path()).unwrap();
    let mut base: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    let mut current = "";
    for line in snapshot.lines() {
        if let Some(file) = line.strip_prefix("# ") {
            current = file;
        } else {
            base.entry(current).or_default().push(line);
        }
    }
    let mut failures = Vec::new();
    for file in FILES {
        let head = render(&refs(file));
        let head_set: BTreeSet<&str> = head.iter().map(String::as_str).collect();
        let base_set: BTreeSet<&str> = base
            .get(file)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        for line in head_set.difference(&base_set) {
            failures.push(format!("{file}: added or changed: {line}"));
        }
        for line in base_set.difference(&head_set) {
            // A removed edge must be a declared drop (matched on path, def line and use line).
            let dropped = line.strip_prefix("E ").is_some_and(|edge| {
                DROPS
                    .iter()
                    .filter(|r| r.0 == file)
                    .any(|&(_, _, path, def, use_line)| {
                        let from = format!(":{path}@{def}[");
                        let to = format!(":{path}@{use_line}[");
                        edge.split(" -> ").next().is_some_and(|f| f.contains(&from))
                            && edge.split(" -> ").nth(1).is_some_and(|t| t.contains(&to))
                    })
            });
            if !dropped {
                failures.push(format!("{file}: removed without a declared drop: {line}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// `cap`: a pair R drops still counts toward the fallback pair cap, so an owner the base withholds
/// stays withheld, the exact-cap replay keeps an owner (`count == cap`), and the pattern-formal owner
/// still retries with its legacy definitions. Both owners are RD-unavailable (over the line cap) and
/// each holds one R1 pair (`text = end.text;`). Counts are the base's: `f` 4 pairs; `g` 5 with its
/// pattern formal, 3 with legacy definitions.
#[test]
fn rule_r1_cap_counts_dropped_pairs() {
    let noop = "  noop();\n".repeat(4100);
    let source = format!(
        "function f(x, end) {{\n  let text = x;\n  log();\n  text = end.text;\n  use(text);\n{noop}}}\n\
         function g({{ a }}, end) {{\n  let text = a;\n  log();\n  text = end.text;\n  use(text, a);\n{noop}}}\n"
    );
    let parsed = ParsedFile::parse("cap.js", &source, Language::JavaScript).unwrap();
    let file = parsed.path.clone();
    let run = |cap| Producer::file_refs_with_cap(&file, &parsed, Some(cap));
    let owner_edges =
        |r: &FileRefs, name: &str| r.edges.iter().filter(|e| e.from.function == name).count();
    let pattern_def = |r: &FileRefs| {
        r.edges
            .iter()
            .any(|e| e.from.function == "g" && e.from.path.base == "a")
    };
    // Exact-cap replay: f has 4 prospective pairs; cap 4 keeps it; g retries with legacy defs.
    let at_cap = run(4);
    assert_eq!(at_cap.rd_function_stats.fallback_functions_capped, 0);
    assert!(owner_edges(&at_cap, "f") > 0);
    assert!(
        owner_edges(&at_cap, "g") > 0 && !pattern_def(&at_cap),
        "g replays with legacy definitions"
    );
    // One below: f is withheld with the base's count; g still replays (3 legacy pairs).
    let below = run(3);
    assert_eq!(below.rd_function_stats.fallback_functions_capped, 1);
    assert_eq!(below.rd_function_stats.fallback_edges_capped, 4);
    assert_eq!(owner_edges(&below, "f"), 0);
    assert!(
        owner_edges(&below, "g") > 0 && !pattern_def(&below),
        "g replays with legacy definitions"
    );
    // Below g's legacy count: both withheld, counted with every prospective pair.
    let both = run(2);
    assert_eq!(both.rd_function_stats.fallback_functions_capped, 2);
    assert_eq!(both.rd_function_stats.fallback_edges_capped, 7);
    // Room for g's pattern formal: the augmented owner is kept.
    assert!(pattern_def(&run(5)));
}
