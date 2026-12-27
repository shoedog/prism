//! #1310: cold, full-hit and partial-hit builds of a two-file project equal a clean build.
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::cpg::{CodePropertyGraph, CpgNode, VarAccess};
use crate::cpg_cache::{self, CacheResult};
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

/// Every node and edge without the node numbers, and the counters of the data flow.
fn graph_of(cpg: &CodePropertyGraph) -> Vec<String> {
    let mut graph: Vec<_> = cpg
        .graph
        .node_weights()
        .map(|node| format!("{node:?}"))
        .chain(cpg.graph.edge_references().map(|edge| {
            format!(
                "{:?} {:?} {:?}",
                cpg.graph[edge.source()],
                cpg.graph[edge.target()],
                edge.weight()
            )
        }))
        .collect();
    graph.sort();
    graph.push(format!("{:?}", cpg.dfg_label_stats));
    graph
}

/// Zero-width Uses of the parameter list of `self`, which starts on line 3.
fn signature_uses(cpg: &CodePropertyGraph) -> usize {
    cpg.graph
        .node_weights()
        .filter(|node| {
            matches!(node, CpgNode::Variable {
                function, line: 3, access: VarAccess::Use, start_byte, end_byte, ..
            } if function == "self" && start_byte == end_byte)
        })
        .count()
}

fn owner(body: &str) -> String {
    format!("package a\n\nfunc self(items []string, decl string) {{\n{body}}}\n")
}

const OTHER: &str = "package a\n\nfunc run(i T) {\n\tv := i.a\n\tself(v, \"x\")\n}\n";

#[test]
fn cold_cached_and_partial_builds_of_the_owner_and_the_other_file_are_equal() {
    let written = owner("\titems = append(items, \"a\")\n\tprintln(decl)\n");
    let twice = owner("\titems = append(items, \"a\")\n\titems = items[1:]\n\tprintln(decl)\n");
    let in_literal = owner("\tfunc() {\n\t\titems = nil\n\t}()\n\tprintln(decl)\n");
    let other = OTHER.replace("\"x\"", "\"y\"");
    // Each step edits one file: the owner, the other file, and both back.
    let steps: [(&str, &str, usize); 5] = [
        ("owner.go", &twice, 0),
        ("other.go", &other, 0),
        ("owner.go", &in_literal, 1),
        ("owner.go", &written, 0),
        ("other.go", OTHER, 0),
    ];

    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut files = BTreeMap::from([("owner.go", written.clone()), ("other.go", OTHER.into())]);
    for (file, source) in &files {
        std::fs::write(repo.path().join(file), source).unwrap();
    }
    let changed: Vec<_> = ["owner.go", "other.go"]
        .iter()
        .map(|path| serde_json::json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}))
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut clean = ReviewOptions::new(repo.path());
    clean.no_cache = true;

    let inputs = load_review_inputs(&cached, &diff).unwrap();
    let cold = build_context(&inputs, &cached).unwrap();
    let fresh = build_context(&inputs, &clean).unwrap();
    assert_eq!(graph_of(&cold.ctx.cpg), graph_of(&fresh.ctx.cpg), "cold");
    assert_eq!(signature_uses(&fresh.ctx.cpg), 0);
    drop((cold, fresh));

    for (index, (file, source, uses)) in steps.into_iter().enumerate() {
        let step = format!("step {index} ({file})");
        files.insert(file, source.to_string());
        std::fs::write(repo.path().join(file), source).unwrap();
        let updated = load_review_inputs(&cached, &diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        let load = || cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path());
        assert!(
            matches!(load(), CacheResult::PartialHit { changed_files, .. }
                if changed_files == BTreeSet::from([file.to_string()])),
            "{step}: not a partial hit of one file"
        );
        let partial = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &clean).unwrap();
        assert_eq!(signature_uses(&fresh.ctx.cpg), uses, "{step}");
        assert_eq!(
            graph_of(&partial.ctx.cpg),
            graph_of(&fresh.ctx.cpg),
            "{step}"
        );
        assert!(
            matches!(load(), CacheResult::Hit(_)),
            "{step}: not a full hit"
        );
        let warm = build_context(&updated, &cached).unwrap();
        assert_eq!(graph_of(&warm.ctx.cpg), graph_of(&fresh.ctx.cpg), "{step}");
    }
}
