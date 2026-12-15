#[path = "../common/mod.rs"]
mod common;
use common::*;
use petgraph::visit::EdgeRef;
use prism::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};

fn edges(g: &CodePropertyGraph) -> Vec<String> {
    let mut rows: Vec<_> = g
        .graph
        .edge_references()
        .map(|e| {
            serde_json::to_string(&(&g.graph[e.source()], &g.graph[e.target()], e.weight()))
                .unwrap()
        })
        .collect();
    rows.sort();
    rows
}
fn calls(g: &CodePropertyGraph) -> Vec<u8> {
    bincode::serialize(&g.call_graph).unwrap()
}

#[test]
fn xread_consumer_cache_matrix() {
    for (path, language, prefix, suffix) in [
        ("a.c", Language::C, "", ""),
        ("a.cpp", Language::Cpp, "", ""),
        ("A.java", Language::Java, "class A {\n", "}\n"),
    ] {
        let mut sources=BTreeMap::from([(path.to_string(),format!("{prefix}int g(int x) {{ return x; }}\nint f(int x) {{ int y=g(x); return y; }}\n{suffix}")),("defs.h".into(),"#define VALUE(x) (x)\n".into())]);
        for n in 0..8 {
            sources.insert(
                format!("spare{n}.c"),
                format!("int spare{n}(void) {{ return {n}; }}\n"),
            );
        }
        let parse = |s: &BTreeMap<String, String>| {
            s.iter()
                .map(|(p, s)| {
                    (
                        p.clone(),
                        ParsedFile::parse(p, s, if p == path { language } else { Language::C })
                            .unwrap(),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        let mut files = parse(&sources);
        let mut current = CodePropertyGraph::build(&files);
        let cache = TempDir::new().unwrap();
        assert!(matches!(
            load_cache(&compute_file_hashes(&sources), false, cache.path()),
            CacheResult::Miss
        ));
        let initial_calls = calls(&current);
        assert!(!edges(&current).is_empty());
        for edited in [path, "defs.h"] {
            let before = compute_file_hashes(&sources);
            save_cache(&current, &before, false, cache.path()).unwrap();
            let hit = match load_cache(&before, false, cache.path()) {
                CacheResult::Hit(g) => g,
                _ => panic!("full hit"),
            };
            assert_eq!(
                common::dfg_roundtrip::cpg_bytes(&current),
                common::dfg_roundtrip::cpg_bytes(&hit)
            );
            assert_eq!(calls(&hit), initial_calls);
            if edited == path {
                sources
                    .get_mut(edited)
                    .unwrap()
                    .push_str("// source edit\n");
            } else {
                sources.insert(
                    edited.into(),
                    "#define VALUE(x) ((x)+1)\n#define OTHER(x) (x)\n".into(),
                );
            }
            let old_census =
                prism::call_graph::c::macro_census::CMacroCensus::from_files(&files).digest();
            files = parse(&sources);
            let after = compute_file_hashes(&sources);
            let new_census =
                prism::call_graph::c::macro_census::CMacroCensus::from_files(&files).digest();
            assert_eq!(old_census != new_census, edited == "defs.h");
            let (cg, dfg, changed) = match load_cache(&after, false, cache.path()) {
                CacheResult::PartialHit {
                    cached_call_graph,
                    cached_dfg,
                    changed_files,
                } => (cached_call_graph, cached_dfg, changed_files),
                _ => panic!("partial hit"),
            };
            assert_eq!(changed, BTreeSet::from([edited.to_string()]));
            current = CodePropertyGraph::build_incremental(cg, dfg, &changed, &files, None);
            let fresh = CodePropertyGraph::build(&files);
            assert_eq!(edges(&current), edges(&fresh));
            assert_eq!(calls(&current), calls(&fresh));
            assert_eq!(calls(&current), initial_calls);
            let diff = DiffInput {
                files: vec![DiffInfo {
                    file_path: path.into(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::from([2]),
                }],
            };
            let scoped = CpgContext::build_scoped(&files, &diff, None);
            assert!(scoped.scope.is_some());
            let owner = |g: &CodePropertyGraph| {
                edges(g)
                    .into_iter()
                    .filter(|s| s.contains(path))
                    .collect::<Vec<_>>()
            };
            assert_eq!(owner(&scoped.cpg), owner(&current));
        }
        save_cache(
            &current,
            &compute_file_hashes(&sources),
            false,
            cache.path(),
        )
        .unwrap();
        let file = cache.path().join("cpg-cache-v2.bin");
        let mut bytes = std::fs::read(&file).unwrap();
        let version = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        bytes[..4].copy_from_slice(&(version - 1).to_le_bytes());
        std::fs::write(file, bytes).unwrap();
        assert!(matches!(
            load_cache(&compute_file_hashes(&sources), false, cache.path()),
            CacheResult::Miss
        ));
    }
}
