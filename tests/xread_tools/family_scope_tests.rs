//! Controller-only native regression: family parsing keeps the production census.
use super::*;

#[test]
fn family_manifest_reachability() {
    let hashes=BTreeMap::from([
        ("c-census:aggregate".into(),"c".into()),
        ("js_paths_occupancy".into(),"js".into()),
        ("go.mod".into(),"go".into()),
    ]);
    let c=[Language::C,Language::Cpp];
    let before=family_manifest_hashes(&hashes,&c);
    assert_eq!(before,BTreeMap::from([("c-census:aggregate".into(),"c".into())]));
    let mut changed=hashes.clone();changed.insert("js_paths_occupancy".into(),"different".into());
    assert_eq!(before,family_manifest_hashes(&changed,&c));
    changed.insert("c-census:aggregate".into(),"different".into());
    assert_ne!(before,family_manifest_hashes(&changed,&c));
    assert!(family_manifest_hashes(&changed,&[Language::Java]).is_empty());
}

#[test]
fn whole_family_load_and_census() {
    prism::build_pool::install(|| {
        let root=std::env::temp_dir().join(format!("xread-family-{}",std::process::id()));
        fs::create_dir(&root).unwrap();fs::create_dir(root.join("outside")).unwrap();
        for (path,text) in [
            ("a.c","#include \"facts.py\"\nint a(){return 1;}"),
            ("outside/b.cc","int b(){return 2;}"),
            ("facts.py","#define ID(x) (x)\n"),
            ("T.java","class T { int f(){return 1;} }"),
            ("other.py","def f():\n return 1\n"),
        ] {fs::write(root.join(path),text).unwrap();}
        fs::write(root.join("bad.c"),[0xff]).unwrap();
        let family=[Language::C,Language::Cpp];
        let (mut full,fi)=repo_loader::xread_load_family_scope(&root,&family,false).unwrap();
        let (scoped,si)=repo_loader::xread_load_family_scope(&root,&family,true).unwrap();
        assert_eq!(fi,si);assert_eq!(si.len(),3);
        assert!(si.iter().any(|(p,h,_)| p=="bad.c" && h==&hash(&[0xff])));
        assert!(scoped.skipped.iter().any(|s| s.path=="bad.c"));
        assert!(full.files.contains_key("other.py"));
        assert!(repo_loader::xread_name_collisions(&full.files,&family)["collisions"].as_array().unwrap().is_empty());
        assert_eq!(scoped.files.keys().cloned().collect::<Vec<_>>(),vec!["a.c","outside/b.cc"]);
        assert_eq!(CMacroCensus::from_files(&full.files).digest(),CMacroCensus::from_files(&scoped.files).digest());
        assert_eq!(repo_loader::c_census_input_texts(&full.files),repo_loader::c_census_input_texts(&scoped.files));
        assert!(repo_loader::c_census_input_texts(&scoped.files).unwrap().contains_key("facts.py"));
        let lane=json!({"census_rule":"test"});
        let full_census=CMacroCensus::from_files(&full.files);
        let scoped_census=CMacroCensus::from_files(&scoped.files);
        let scoped_inputs=scope_inputs(&scoped,&family,&lane,&scoped_census);
        full.manifest_hashes.insert("js_paths_occupancy".into(),"foreign-only".into());
        let full_inputs=scope_inputs(&full,&family,&lane,&full_census);
        assert_eq!(full_inputs["census_digest"],scoped_inputs["census_digest"]);
        assert!(full_inputs["excluded_manifest_entries"].as_array().unwrap().contains(&json!("js_paths_occupancy")));
        full.manifest_hashes.insert("c-census:aggregate".into(),"relevant-drift".into());
        assert_ne!(scope_inputs(&full,&family,&lane,&full_census)["census_digest"],scoped_inputs["census_digest"]);
        let (java,ji)=repo_loader::xread_load_family_scope(&root,&[Language::Java],true).unwrap();
        assert_eq!(ji.len(),1);assert_eq!(java.files.keys().cloned().collect::<Vec<_>>(),vec!["T.java"]);
        assert_eq!(scope_inputs(&full,&[Language::Java],&lane,&full_census)["census_digest"],
            scope_inputs(&java,&[Language::Java],&lane,&CMacroCensus::from_files(&java.files))["census_digest"]);
        fs::remove_dir_all(root).unwrap();
    });
}

#[test]
fn foreign_collision_changes_family_identity() {
    prism::build_pool::install(|| {
        use prism::call_graph::CallGraph;
        let root=std::env::temp_dir().join(format!("xread-collision-{}",std::process::id()));
        fs::create_dir(&root).unwrap();
        for (path,text) in [
            ("a.c","int helper(int x){return x;}"),
            ("b.c","int run(int x){return helper(x);}"),
            ("foreign.py","def helper(x):\n return x\n"),
        ] {fs::write(root.join(path),text).unwrap();}
        let family=[Language::C,Language::Cpp];
        let (full,_)=repo_loader::xread_load_family_scope(&root,&family,false).unwrap();
        let (scoped,_)=repo_loader::xread_load_family_scope(&root,&family,true).unwrap();
        let census=repo_loader::xread_name_collisions(&full.files,&family);
        assert_eq!(census["colliding_files"],json!(["foreign.py"]));
        assert_eq!(census["collisions"][0]["name"],"helper");
        let projection=|files: &BTreeMap<String,ParsedFile>| {
            let cg=CallGraph::build(files);
            let site=cg.calls.values().flatten().find(|s|s.caller.file=="b.c" && s.callee_name=="helper").unwrap();
            cg.resolve_call_site_full(site).resolved.iter().map(|r|
                format!("{}:{:?}:{:?}",r.target.file,r.confidence,r.kind)).collect::<Vec<_>>()
        };
        let full_projection=projection(&full.files);let family_projection=projection(&scoped.files);
        assert_eq!(full_projection.len(),1);assert_eq!(family_projection.len(),1);
        // The identity gate must FAIL: same endpoint, different unfiltered-pool label.
        assert_ne!(full_projection,family_projection);
        assert!(full_projection[0].contains("NameOnly"));
        assert!(family_projection[0].contains("Exact"));
        fs::remove_dir_all(root).unwrap();
    });
}
