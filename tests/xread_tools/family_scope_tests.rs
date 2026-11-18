//! Controller-only native regression: family parsing keeps the production census.
use super::*;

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
        let (full,fi)=repo_loader::xread_load_family_scope(&root,&family,false).unwrap();
        let (scoped,si)=repo_loader::xread_load_family_scope(&root,&family,true).unwrap();
        assert_eq!(fi,si);assert_eq!(si.len(),3);
        assert!(si.iter().any(|(p,h,_)| p=="bad.c" && h==&hash(&[0xff])));
        assert!(scoped.skipped.iter().any(|s| s.path=="bad.c"));
        assert!(full.files.contains_key("other.py"));
        assert_eq!(scoped.files.keys().cloned().collect::<Vec<_>>(),vec!["a.c","outside/b.cc"]);
        assert_eq!(CMacroCensus::from_files(&full.files).digest(),CMacroCensus::from_files(&scoped.files).digest());
        assert_eq!(repo_loader::c_census_input_texts(&full.files),repo_loader::c_census_input_texts(&scoped.files));
        assert!(repo_loader::c_census_input_texts(&scoped.files).unwrap().contains_key("facts.py"));
        let (java,ji)=repo_loader::xread_load_family_scope(&root,&[Language::Java],true).unwrap();
        assert_eq!(ji.len(),1);assert_eq!(java.files.keys().cloned().collect::<Vec<_>>(),vec!["T.java"]);
        fs::remove_dir_all(root).unwrap();
    });
}
