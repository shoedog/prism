use super::tests::load_graph;
use crate::resolution::ResolutionConfidence;
use std::path::Path;

fn table(mark: &str, count: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_receiver_field");
    let graph = load_graph(&root);
    let table = include_str!("../../../tests/fixtures/go_receiver_field/EXPECTED.tsv");
    let rows = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>());
    let mut sites: Vec<_> = graph.calls.values().flatten().collect();
    sites.sort_by_key(|site| (&site.caller.file, site.start_byte, site.end_byte));
    assert_eq!(sites.len(), rows.clone().count(), "one table row per call");
    let mut failures = Vec::new();
    let mut checked = 0;
    for (row, site) in rows.zip(sites) {
        assert_eq!(row[0], site.caller.file, "{row:?}");
        assert_eq!(row[1].parse::<usize>().unwrap(), site.line, "{row:?}");
        assert_eq!(row[3], site.callee_name, "{row:?}");
        if row[7] != mark {
            continue;
        }
        checked += 1;
        let outcome = graph.resolve_call_site_full(site);
        let mut targets: Vec<_> = outcome
            .resolved
            .iter()
            .map(|r| {
                let file = Path::new(&r.target.file)
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap();
                format!("{file}:{}", r.target.start_line)
            })
            .collect();
        targets.sort();
        let actual = if targets.is_empty() {
            format!("drop {:?}", outcome.drop.unwrap())
        } else {
            let grade = if outcome
                .resolved
                .iter()
                .all(|r| r.confidence == ResolutionConfidence::Exact)
            {
                "exact"
            } else {
                assert!(outcome
                    .resolved
                    .iter()
                    .all(|r| r.confidence == ResolutionConfidence::NameOnly));
                "names"
            };
            format!("{grade} {}", targets.join(","))
        };
        // The oracle annotates declarations whose files already identify their platforms.
        let expected = row[8].replace("(linux)", "").replace("(windows)", "");
        if actual != expected {
            failures.push(format!(
                "{}:{} {}: expected {}, got {actual}",
                row[0], row[1], row[2], row[8]
            ));
        }
    }
    assert_eq!(checked, count, "{mark} row count");
    assert!(
        failures.is_empty(),
        "{} of {checked} {mark} rows differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn receiver_field_red() {
    table("RED", 38);
}

#[test]
fn receiver_field_stay() {
    table("STAY", 54);
}
