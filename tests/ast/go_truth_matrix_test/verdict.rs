//! Per-row verdicts of the Go truth matrix (port of `compare.py`'s comparison and report).

use super::grammar::{Row, Scope, Sym};
use std::collections::{BTreeMap, BTreeSet};

/// One prism data-flow edge, reduced to what the comparison reads: `(file, from path, from line,
/// to line)` is the key and `label` is `exact`, the doubt spelling, or `<doubt>@<kill_line>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeObs {
    pub file: String,
    pub from_path: String,
    pub from_line: usize,
    pub to_line: usize,
    pub to_path: String,
    pub label: String,
}

pub type EdgeIndex = BTreeMap<(String, String, usize, usize), Vec<EdgeObs>>;

pub fn index_edges(edges: impl IntoIterator<Item = EdgeObs>) -> EdgeIndex {
    let mut index = EdgeIndex::new();
    for e in edges {
        let key = (e.file.clone(), e.from_path.clone(), e.from_line, e.to_line);
        index.entry(key).or_default().push(e);
    }
    index
}

/// The verdict of a row with truth `sym` given the sorted, deduplicated labels prism put on its
/// edges (empty = no edge).
pub fn verdict(sym: Sym, labels: &[String]) -> &'static str {
    let exact = labels.iter().any(|l| l == "exact");
    let killed = labels.iter().any(|l| l.starts_with("killed"));
    match sym {
        Sym::Reaches if labels.is_empty() => "MISSING",
        Sym::Reaches if exact => "ok",
        Sym::Reaches if killed && labels.len() == 1 => "FALSE-KILLED",
        Sym::Reaches => "doubt",
        Sym::Never if labels.is_empty() => "ok",
        Sym::Never if exact => "WRONG-EXACT",
        Sym::Never if killed => "ok-killed",
        Sym::Never => "false-edge",
        Sym::NotExact if exact => "WRONG-EXACT(model)",
        Sym::NotExact => "ok",
        Sym::Indirect if labels.is_empty() => "indirect:none",
        Sym::Indirect => "indirect:edge",
        Sym::Report => "report",
    }
}

/// `['a', 'b']`, or `none` for no labels.
fn show(labels: &[String]) -> String {
    if labels.is_empty() {
        return "none".to_owned();
    }
    let quoted: Vec<String> = labels.iter().map(|l| format!("'{l}'")).collect();
    format!("[{}]", quoted.join(", "))
}

fn sorted_labels(edges: &[EdgeObs]) -> Vec<String> {
    let set: BTreeSet<&str> = edges.iter().map(|e| e.label.as_str()).collect();
    set.into_iter().map(str::to_owned).collect()
}

/// One parsed fixture file.
pub struct Fixture {
    pub file: String,
    pub rows: Vec<Row>,
    pub scopes: Vec<Scope>,
}

/// The golden lines for `fixtures` (in the given order) against `edges`: one line per truth row,
/// then one `UNLISTED` line per prism edge between two tagged lines of one function that no row
/// names, then the verdict histogram. The row line format is `compare.py --all`'s, byte for byte.
pub fn report(fixtures: &[Fixture], edges: &EdgeIndex) -> Vec<String> {
    let mut out = Vec::new();
    let mut hist: BTreeMap<String, usize> = BTreeMap::new();
    let mut covered = BTreeSet::new();
    for fx in fixtures {
        for r in &fx.rows {
            let key = (fx.file.clone(), r.var.clone(), r.dline, r.uline);
            let got = edges.get(&key).map(Vec::as_slice).unwrap_or(&[]);
            let labels = sorted_labels(got);
            let v = verdict(r.sym, &labels);
            *hist.entry(v.to_owned()).or_default() += 1;
            out.push(format!(
                "{v:18} {}:{:32} {:8} {}>{} ({}->{}) truth {}  prism {}",
                fx.file,
                r.func,
                r.var,
                r.dtag,
                r.utag,
                r.dline,
                r.uline,
                r.sym.as_char(),
                show(&labels)
            ));
            covered.insert(key);
        }
        for sc in &fx.scopes {
            let tagged: BTreeSet<usize> = sc.tagged.iter().copied().collect();
            for ((f, var, dl, ul), got) in edges {
                let inside = |l: usize| sc.start <= l && l <= sc.end && tagged.contains(&l);
                if *f != fx.file || covered.contains(&(f.clone(), var.clone(), *dl, *ul)) {
                    continue;
                }
                if inside(*dl) && inside(*ul) {
                    let to: BTreeSet<&str> = got.iter().map(|e| e.to_path.as_str()).collect();
                    let to: Vec<String> = to.iter().map(|t| format!("'{t}'")).collect();
                    out.push(format!(
                        "{:18} {}:{:32} {:8} ({dl}->{ul}) prism {} to=[{}]",
                        "UNLISTED",
                        fx.file,
                        sc.func,
                        var,
                        show(&sorted_labels(got)),
                        to.join(", ")
                    ));
                    *hist.entry("UNLISTED".to_owned()).or_default() += 1;
                }
            }
        }
    }
    let counts: Vec<String> = hist.iter().map(|(k, n)| format!("{k}={n}")).collect();
    out.push(format!("--- {}", counts.join(" ")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn plus_means_the_def_must_reach_the_use() {
        let cases = [
            (l(&[]), "MISSING"),
            (l(&["exact"]), "ok"),
            (l(&["cfg_incomplete", "exact"]), "ok"),
            (l(&["killed@4"]), "FALSE-KILLED"),
            (l(&["killed@4", "sameline"]), "doubt"),
            (l(&["sameline"]), "doubt"),
        ];
        for (labels, want) in cases {
            assert_eq!(verdict(Sym::Reaches, &labels), want, "{labels:?}");
        }
    }

    #[test]
    fn minus_means_no_exact_edge_may_exist() {
        let cases = [
            (l(&[]), "ok"),
            (l(&["exact"]), "WRONG-EXACT"),
            (l(&["killed@4"]), "ok-killed"),
            (l(&["cfg_incomplete"]), "false-edge"),
            (l(&["killed@4", "sameline"]), "ok-killed"),
        ];
        for (labels, want) in cases {
            assert_eq!(verdict(Sym::Never, &labels), want, "{labels:?}");
        }
    }

    #[test]
    fn bang_forbids_exact_and_tilde_and_question_only_observe() {
        assert_eq!(verdict(Sym::NotExact, &l(&["exact"])), "WRONG-EXACT(model)");
        assert_eq!(verdict(Sym::NotExact, &l(&[])), "ok");
        assert_eq!(verdict(Sym::NotExact, &l(&["sameline"])), "ok");
        assert_eq!(verdict(Sym::Indirect, &l(&[])), "indirect:none");
        assert_eq!(verdict(Sym::Indirect, &l(&["exact"])), "indirect:edge");
        assert_eq!(verdict(Sym::Report, &l(&["exact"])), "report");
        assert_eq!(verdict(Sym::Report, &l(&[])), "report");
    }

    fn edge(from: usize, to: usize, label: &str) -> EdgeObs {
        EdgeObs {
            file: "a.go".into(),
            from_path: "x".into(),
            from_line: from,
            to_line: to,
            to_path: "x".into(),
            label: label.into(),
        }
    }

    #[test]
    fn an_edge_between_tagged_lines_that_no_row_names_is_unlisted() {
        let row = Row {
            func: "f".into(),
            var: "x".into(),
            dline: 2,
            uline: 3,
            sym: Sym::Reaches,
            dtag: "d1".into(),
            utag: "u1".into(),
        };
        let scope = Scope {
            func: "f".into(),
            start: 1,
            end: 6,
            tagged: vec![2, 3, 5],
            rows: 1,
        };
        let fx = Fixture {
            file: "a.go".into(),
            rows: vec![row],
            scopes: vec![scope],
        };
        let edges = index_edges([
            edge(2, 3, "exact"),
            edge(3, 5, "sameline"),
            edge(3, 4, "exact"),
            edge(3, 9, "exact"),
        ]);
        let lines = report(&fx_slice(&fx), &edges);
        assert!(lines[0].starts_with("ok "), "{}", lines[0]);
        assert!(lines[1].starts_with("UNLISTED"), "{}", lines[1]);
        assert!(
            lines[1].ends_with("(3->5) prism ['sameline'] to=['x']"),
            "{}",
            lines[1]
        );
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[2], "--- UNLISTED=1 ok=1");
    }

    fn fx_slice(fx: &Fixture) -> Vec<Fixture> {
        vec![Fixture {
            file: fx.file.clone(),
            rows: fx.rows.clone(),
            scopes: fx.scopes.clone(),
        }]
    }
}
