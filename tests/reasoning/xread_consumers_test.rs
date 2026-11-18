use prism::navigation::{types::Reachability, NavigationIndex, NavigationSession};
use prism::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches};
use prism::repo_loader::load_repo;
use std::sync::Arc;

#[test]
fn xread_consumer_target_reach_and_isolation() {
    for (path, prefix, suffix, offset) in [
        ("a.c", "", "", 0),
        ("a.cpp", "", "", 0),
        ("A.java", "class A {\n", "}\n", 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(path),format!("{prefix}int f(int x) {{\n int y=x;\n int z=0;\n sink(y);\n sink(z);\n return y;\n}}\n{suffix}")).unwrap();
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let index = Arc::new(NavigationIndex::build(&repo));
        let session = NavigationSession { repo, index };
        for (sink, reached) in [(4, true), (5, false)] {
            let evidence = taint_reaches(
                &session,
                &[SeedSpec::Loc {
                    file: path.into(),
                    line: 2 + offset,
                }],
                Some(&[SeedSpec::Loc {
                    file: path.into(),
                    line: sink + offset,
                }]),
            )
            .unwrap();
            assert_eq!(
                evidence.reasoning.as_ref().unwrap().reachability == Some(Reachability::Reached),
                reached,
                "{path}:{sink}"
            );
            let encoded = serde_json::to_vec(&evidence).unwrap();
            assert!(!encoded.is_empty());
            if reached {
                let graph = evidence.graph.unwrap();
                assert!(!graph.edges.is_empty() && !graph.nodes.is_empty());
            }
        }
    }
}
