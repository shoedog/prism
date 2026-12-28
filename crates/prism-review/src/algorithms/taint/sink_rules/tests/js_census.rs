//! Census driver for the JS-family stable-local adapter (measurement apparatus: ignored by default,
//! test-only, not part of any product path).
//!
//! For every identifier that is the whole operand of a call argument or an assigned value, and
//! every real DFG edge that lands on that read's line under the same spelling, run `bind` and
//! `prove` on a one-edge path and write one TSV row. Ignored; set `JS_CENSUS_ROOTS` (a path
//! list) and `JS_CENSUS_OUT`.
//!
//! Reproduce (`<RUN>` wrappers are the lanes-run host throttles; plain `cargo test` works too). Every
//! command uses `--exact` because a substring filter would also run the other ignored tests:
//! - rows: `JS_CENSUS_ROOTS=<dir>[:<dir>..] JS_CENSUS_OUT=rows.tsv [JS_CENSUS_MAX_BYTES=1500000]
//!   cargo test --release -p prism-review --lib -- --ignored --exact
//!   algorithms::taint::sink_rules::tests::js_census::js_census` (files larger than
//!   `JS_CENSUS_MAX_BYTES` are skipped and reported on stderr);
//! - tables: `python3 -I js_census_analyze.py <existing outdir> rows.tsv` (writes `summary.txt` and
//!   the `table*.tsv` files; it does not write `all.tsv`);
//! - seed lines: `JS_SEED_TSV=<file<TAB>line list> JS_SEED_OUT=out.tsv` with `...::js_census_seed_lines`;
//! - one file's DFG edges: `JS_PROBE_FILE=<file> JS_PROBE_LINES=<n,m>` with `...::js_census_probe`.
//! The probe and seed tests skip when their variables are unset.

use super::js_proof_support::{identifiers, operation_of};
use super::*;
use crate::algorithms::taint::sink_rules::js_proof::{bind, prove, Input, SiteGuards};
use prism::cpg::CpgContext;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

fn field_in_parent(node: Node<'_>) -> String {
    let Some(parent) = node.parent() else {
        return String::new();
    };
    let mut cursor = parent.walk();
    if cursor.goto_first_child() {
        loop {
            if cursor.node().id() == node.id() {
                return cursor.field_name().unwrap_or("").to_string();
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    String::new()
}

fn stop(kind: &str) -> bool {
    kind.ends_with("statement")
        || kind.ends_with("declaration")
        || kind.contains("function")
        || kind == "method_definition"
        || kind == "arrow_function"
        || kind == "program"
        || kind == "class_body"
        || kind == "variable_declarator"
}

fn chain(start: Node<'_>) -> String {
    let mut parts = Vec::new();
    let mut at = Some(start);
    while let Some(node) = at {
        let field = field_in_parent(node);
        parts.push(if field.is_empty() {
            node.kind().to_string()
        } else {
            format!("{}.{}", node.kind(), field)
        });
        if stop(node.kind()) && node != start {
            break;
        }
        at = node.parent();
    }
    parts.join("<")
}

fn walk(root: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(root).unwrap().filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let kind = entry.file_type().unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if kind.is_dir() {
            if !name.starts_with('.') && !matches!(name.as_str(), "node_modules" | "target") {
                walk(&entry.path(), out);
            }
        } else if kind.is_file() {
            let lang = entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .and_then(Language::from_extension);
            if matches!(
                lang,
                Some(Language::JavaScript | Language::TypeScript | Language::Tsx)
            ) {
                out.push(entry.path());
            }
        }
    }
}

fn count_lines(parsed: &ParsedFile) -> (BTreeMap<usize, usize>, BTreeMap<usize, usize>) {
    let mut calls = BTreeMap::new();
    let mut declarators = BTreeMap::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        let row = node.start_position().row + 1;
        match node.kind() {
            "call_expression" | "new_expression" => *calls.entry(row).or_default() += 1,
            "variable_declarator" => *declarators.entry(row).or_default() += 1,
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    (calls, declarators)
}

fn clean(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

#[test]
#[ignore]
fn js_census() {
    let roots = std::env::var_os("JS_CENSUS_ROOTS").expect("JS_CENSUS_ROOTS");
    let out_path = std::env::var_os("JS_CENSUS_OUT").expect("JS_CENSUS_OUT");
    let max_bytes: usize = std::env::var("JS_CENSUS_MAX_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1_500_000);
    let mut out = BufWriter::new(fs::File::create(&out_path).unwrap());
    writeln!(
        out,
        "corpus\tfile\tline\tread_bytes\tname\tverdict\tread_chain\tdest_chain\tdest_is_read\tdef_chain\tdef_line\tdef_width\tto_width\tdef_exact_token\tto_kind\tsibling_defs\tcalls_on_def_line\tdeclarators_on_def_line\tinit_kind\tdef_is_formal\tdecl_kw\tat_program\tparam_info\tdecl_parent"
    )
    .unwrap();
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for root in std::env::split_paths(&roots) {
        let before = files.len();
        let mut found = Vec::new();
        walk(&root, &mut found);
        let label = root
            .to_string_lossy()
            .rsplit('/')
            .take(2)
            .collect::<Vec<_>>()
            .join("/");
        files.extend(found.into_iter().map(|p| (label.clone(), p)));
        eprintln!(
            "census: {} -> {} files",
            root.display(),
            files.len() - before
        );
    }
    let guards = SiteGuards::default();
    let (mut n_files, mut n_rows, mut skipped) = (0usize, 0usize, 0usize);
    for (corpus, path) in files {
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        if source.len() > max_bytes {
            eprintln!("census: skip big {}", path.display());
            skipped += 1;
            continue;
        }
        let language = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Language::from_extension)
            .unwrap();
        let name = path.to_string_lossy().to_string();
        let Ok(parsed) = ParsedFile::parse(&name, &source, language) else {
            continue;
        };
        let map: BTreeMap<String, ParsedFile> = [(
            name.clone(),
            ParsedFile::parse(&name, &source, language).unwrap(),
        )]
        .into();
        let ctx = CpgContext::build(&map, None);
        let mut edges: Vec<PathEdge> = Vec::new();
        let mut def_sites: BTreeMap<usize, BTreeSet<(String, usize)>> = BTreeMap::new();
        for edge in ctx.cpg.dfg.edges().iter() {
            let edge = edge.to_owned();
            if edge.from.kind == VarAccessKind::Def {
                def_sites
                    .entry(edge.from.line)
                    .or_default()
                    .insert((format!("{:?}", edge.from.path), edge.from.start_byte));
            }
            edges.push(PathEdge {
                from: edge.from.into(),
                to: edge.to.into(),
            });
        }
        let mut by_line: BTreeMap<(usize, String), Vec<usize>> = BTreeMap::new();
        for (i, edge) in edges.iter().enumerate() {
            if edge.to.kind == VarAccessKind::Use && edge.from.kind == VarAccessKind::Def {
                by_line
                    .entry((edge.to.line, format!("{:?}", edge.to.path)))
                    .or_default()
                    .push(i);
            }
        }
        let (calls, declarators) = count_lines(&parsed);
        // Every identifier operand of an argument or assigned value.
        let mut stack = vec![parsed.tree.root_node()];
        let mut reads = Vec::new();
        while let Some(node) = stack.pop() {
            if node.kind() == "identifier" && operation_of(node).is_some() {
                reads.push(node);
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
        let _ = identifiers;
        reads.sort_by_key(|n| n.start_byte());
        for read in reads {
            let text = parsed.node_text(&read).to_string();
            let line = read.start_position().row + 1;
            let key = (line, format!("{:?}", AccessPath::simple(&text)));
            let Some(candidates) = by_line.get(&key) else {
                continue;
            };
            let (operation, target, role) = operation_of(read).unwrap();
            for &index in candidates {
                let edge = &edges[index];
                let path = FlowPath {
                    edges: vec![edge.clone()],
                    cleansed_for: BTreeSet::new(),
                };
                let verdict = match bind(&parsed, operation, target, role, FLAT).and_then(|site| {
                    prove(
                        &parsed,
                        (&parsed.path, line),
                        site,
                        read,
                        Input::Edge {
                            path: &path,
                            edge_index: 0,
                        },
                        &guards,
                    )
                }) {
                    Ok(_) => "ACCEPT".to_string(),
                    Err(refusal) => format!("{refusal:?}"),
                };
                let root = parsed.tree.root_node();
                let def_node = root
                    .descendant_for_byte_range(edge.from.start_byte, edge.from.end_byte)
                    .unwrap_or(root);
                let to_node = root
                    .descendant_for_byte_range(edge.to.start_byte, edge.to.end_byte)
                    .unwrap_or(root);
                let dest =
                    crate::algorithms::taint::sink_rules::js_proof::destination(&parsed, &edge.to);
                let dest_chain = dest.map(chain).unwrap_or_else(|| "NONE".into());
                let dest_is_read = dest.map(|d| d.byte_range() == read.byte_range());
                let declarator = successors(Some(def_node), Node::parent)
                    .take(6)
                    .find(|n| n.kind() == "variable_declarator");
                let init_kind = declarator
                    .and_then(|d| d.child_by_field_name("value"))
                    .map(|v| v.kind().to_string())
                    .unwrap_or_else(|| "-".into());
                let is_formal = successors(Some(def_node), Node::parent)
                    .take(6)
                    .any(|n| n.kind() == "formal_parameters");
                let siblings = def_sites
                    .get(&edge.from.line)
                    .map(|s| s.len().saturating_sub(1))
                    .unwrap_or(0);
                let decl_kw = declarator
                    .and_then(|d| d.parent())
                    .map(|p| {
                        if p.kind() == "variable_declaration" {
                            "var".to_string()
                        } else {
                            parsed
                                .node_text(&p)
                                .split_whitespace()
                                .next()
                                .unwrap_or("?")
                                .to_string()
                        }
                    })
                    .unwrap_or_else(|| "-".into());
                let at_program = successors(Some(def_node), Node::parent).all(|n| {
                    !parsed
                        .language
                        .callable_boundary_node_types()
                        .contains(&n.kind())
                });
                let param = successors(Some(def_node), Node::parent)
                    .take(4)
                    .find(|n| n.kind().ends_with("_parameter"));
                let param_info = param
                    .map(|p| {
                        let mut cursor = p.walk();
                        let mut parts: Vec<String> = p
                            .children(&mut cursor)
                            .filter(|c| c.byte_range() != def_node.byte_range())
                            .map(|c| c.kind().to_string())
                            .collect();
                        parts.insert(0, p.kind().to_string());
                        parts.join(",")
                    })
                    .unwrap_or_else(|| "-".into());
                let decl_parent = declarator
                    .and_then(|d| d.parent())
                    .and_then(|p| p.parent())
                    .map(|p| chain(p).split('<').take(2).collect::<Vec<_>>().join("<"))
                    .unwrap_or_else(|| "-".into());
                writeln!(
                    out,
                    "{}\t{}\t{}\t{}-{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    corpus,
                    clean(&name),
                    line,
                    read.start_byte(),
                    read.end_byte(),
                    clean(&text),
                    verdict,
                    clean(&chain(read)),
                    clean(&dest_chain),
                    dest_is_read.map(|b| b.to_string()).unwrap_or_default(),
                    clean(&chain(def_node)),
                    edge.from.line,
                    edge.from.end_byte - edge.from.start_byte,
                    edge.to.end_byte - edge.to.start_byte,
                    parsed.node_text(&def_node) == text && def_node.kind() == "identifier",
                    to_node.kind(),
                    siblings,
                    calls.get(&edge.from.line).copied().unwrap_or(0),
                    declarators.get(&edge.from.line).copied().unwrap_or(0),
                    init_kind,
                    is_formal,
                    decl_kw,
                    at_program,
                    clean(&param_info),
                    clean(&decl_parent),
                )
                .unwrap();
                n_rows += 1;
            }
        }
        n_files += 1;
        if n_files % 200 == 0 {
            eprintln!("census: {n_files} files, {n_rows} rows");
        }
    }
    out.flush().unwrap();
    eprintln!("census: done {n_files} files, {n_rows} rows, skipped {skipped}");
}

/// Probe: print every DFG edge touching the given lines of one file (`JS_PROBE_FILE`, `JS_PROBE_LINES`).
#[test]
#[ignore]
fn js_census_probe() {
    let Ok(file) = std::env::var("JS_PROBE_FILE") else {
        eprintln!("js_census_probe: JS_PROBE_FILE unset, skipped");
        return;
    };
    let lines: Vec<usize> = std::env::var("JS_PROBE_LINES")
        .unwrap()
        .split(',')
        .map(|l| l.parse().unwrap())
        .collect();
    let source = fs::read_to_string(&file).unwrap();
    let language = Path::new(&file)
        .extension()
        .and_then(|e| e.to_str())
        .and_then(Language::from_extension)
        .unwrap();
    let parsed = ParsedFile::parse(&file, &source, language).unwrap();
    let map: BTreeMap<String, ParsedFile> = [(
        file.clone(),
        ParsedFile::parse(&file, &source, language).unwrap(),
    )]
    .into();
    let ctx = CpgContext::build(&map, None);
    let mut n = 0;
    for edge in ctx.cpg.dfg.edges().iter() {
        let edge = edge.to_owned();
        if lines.contains(&edge.to.line) || lines.contains(&edge.from.line) {
            n += 1;
            eprintln!(
                "probe edge {:?} def L{} [{}-{}] -> use L{} [{}-{}] path {:?}",
                edge.from.kind,
                edge.from.line,
                edge.from.start_byte,
                edge.from.end_byte,
                edge.to.line,
                edge.to.start_byte,
                edge.to.end_byte,
                edge.to.path
            );
        }
    }
    eprintln!(
        "probe: {n} edges, tree error={}",
        parsed.tree.root_node().has_error()
    );
}

/// Seed-line census: for each `file<TAB>line` of `JS_SEED_TSV` (a finding's "tainted value from line N"),
/// write `file<TAB>line<TAB>defs<TAB>names` to `JS_SEED_OUT`, where `defs` is the number of distinct
/// definition tokens that have an outgoing DFG edge on that line of a one-file CPG.
#[test]
#[ignore]
fn js_census_seed_lines() {
    let Ok(seed_tsv) = std::env::var("JS_SEED_TSV") else {
        eprintln!("js_census_seed_lines: JS_SEED_TSV unset, skipped");
        return;
    };
    let input = fs::read_to_string(seed_tsv).unwrap();
    let mut out = String::new();
    let mut cache: BTreeMap<String, BTreeMap<(usize, usize), String>> = BTreeMap::new();
    for row in input.lines() {
        let (file, line) = row.split_once('\t').unwrap();
        let line: usize = line.parse().unwrap();
        if !cache.contains_key(file) {
            let source = fs::read_to_string(file).unwrap();
            let language = Path::new(file)
                .extension()
                .and_then(|e| e.to_str())
                .and_then(Language::from_extension)
                .unwrap();
            let map: BTreeMap<String, ParsedFile> = [(
                file.to_string(),
                ParsedFile::parse(file, &source, language).unwrap(),
            )]
            .into();
            let ctx = CpgContext::build(&map, None);
            let mut defs = BTreeMap::new();
            for edge in ctx.cpg.dfg.edges().iter() {
                let edge = edge.to_owned();
                if edge.from.kind == VarAccessKind::Def {
                    defs.insert(
                        (edge.from.line, edge.from.start_byte),
                        format!("{:?}", edge.from.path),
                    );
                }
            }
            cache.insert(file.to_string(), defs);
        }
        let defs = &cache[file];
        let here: Vec<&String> = defs
            .range((line, 0)..(line + 1, 0))
            .map(|(_, n)| n)
            .collect();
        out.push_str(&format!(
            "{file}\t{line}\t{}\t{}\n",
            here.len(),
            here.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    fs::write(std::env::var("JS_SEED_OUT").unwrap(), out).unwrap();
}
