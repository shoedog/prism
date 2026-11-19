use super::*;
use std::{collections::BTreeMap, sync::Arc};

#[test]
fn xread_s1p_local_census_cache_invalidation() {
    let mut p = ParsedFile::parse("a.c", "int f(){ return 0; }", Language::C).unwrap();
    assert!(std::ptr::eq(
        p.assignment_local_census(),
        p.assignment_local_census()
    ));
    assert!(p.assignment_local_census().get("HEADER").is_none());
    for text in ["#define HEADER(x) (x)", "#define HEADER(x) x ## x"] {
        p.set_c_census_texts(Arc::new(BTreeMap::from([("defs.h".into(), text.into())])));
        assert!(
            p.assignment_census.get().is_none(),
            "stamped-text change invalidates cache"
        );
        assert_eq!(*p.assignment_local_census(), CMacroCensus::of_file(&p));
        assert!(p.assignment_local_census().get("HEADER").is_some());
    }
    p.mark_c_family_skipped_in_repo();
    assert!(p.assignment_census.get().is_none());
    assert!(p.assignment_local_census().incomplete());
    let _ = p.assignment_local_census();
    p.set_c_census_lost(Arc::new(BTreeSet::from(["missing.h".into()])));
    assert!(p.assignment_census.get().is_none());
}

#[test]
fn xread_s1p_production_dfg_records_repository_census() {
    let files = BTreeMap::from([
        (
            "a.c".to_string(),
            ParsedFile::parse(
                "a.c",
                "int f(int x) {\n int a = HEADER(x);\n return a;\n}\n",
                Language::C,
            )
            .unwrap(),
        ),
        (
            "defs.h".to_string(),
            ParsedFile::parse("defs.h", "#define HEADER(x) ((x)+1)\n", Language::C).unwrap(),
        ),
    ]);
    let repo = CMacroCensus::from_files(&files);
    assert_ne!(repo.digest(), CMacroCensus::of_file(&files["a.c"]).digest());
    let graph = crate::cpg::CodePropertyGraph::build(&files);
    assert_eq!(graph.dfg.c_macro_census_digest(), repo.digest());
}
