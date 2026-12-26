//! Go returned field (#1259): a cold build, a cache hit and a rebuild after one file changed give
//! the same `taint-reaches` answer.

use prism::navigation::types::Reachability;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::repo_loader::load_repo;
use std::sync::Arc;

const CALLER: &str = "package main\n\nfunc c(src T) {\n\td := src\n\ta := get(d)\n\tsink(a)\n}\n";
const CALLEE: &str = "package main\n\ntype T struct{ Name string }\n\nfunc use(v ...any) {}\n\nfunc get(p T) string {\n\tuse(p)\n\treturn p.Name\n}\n";

#[test]
fn go_returned_field_matches_no_cache_cache_hit_and_changed_callee() {
    let (repo_dir, cache_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let write = |path: &str, source: &str| {
        std::fs::write(repo_dir.path().join(path), source).unwrap();
    };
    write("go.mod", "module example.test/m\n");
    write("a.go", CALLER);
    write("b.go", CALLEE);

    // Whether the sink line is reached from the seed line, and whether the CPG was a cache hit.
    let ask = |cached: bool| {
        let repo = load_repo(repo_dir.path()).unwrap();
        let index = if cached {
            NavigationIndex::build_cached_under(&repo, cache_dir.path())
        } else {
            NavigationIndex::build(&repo)
        };
        let hit = index.cpg_loaded_from_cache();
        let session = NavigationSession {
            repo: Arc::new(repo),
            index: Arc::new(index),
        };
        let loc = |line| SeedSpec::Loc {
            file: "a.go".into(),
            line,
        };
        let evidence = taint_reaches(&session, &[loc(4)], Some(&[loc(6)])).expect("taint_reaches");
        let reached = evidence.reasoning.expect("reasoning summary").reachability;
        (reached, hit)
    };
    // No cache, a new cache, and a hit on it.
    let all_three = |want: Reachability| {
        assert_eq!(ask(false), (Some(want), None));
        assert_eq!(ask(true), (Some(want), Some(false)));
        assert_eq!(ask(true), (Some(want), Some(true)));
    };

    all_three(Reachability::Reached);
    // The callee takes the formal's address; the caller's file stays as cached.
    write(
        "b.go",
        &CALLEE.replace("\tuse(p)\n", "\tuse(p)\n\tuse(&p)\n"),
    );
    all_three(Reachability::NotReached);
    write("b.go", CALLEE);
    // The rebuild over the changed cache, then a hit on it.
    assert_eq!(ask(true), (Some(Reachability::Reached), Some(false)));
    assert_eq!(ask(true), (Some(Reachability::Reached), Some(true)));
    assert_eq!(ask(false), (Some(Reachability::Reached), None));
}
