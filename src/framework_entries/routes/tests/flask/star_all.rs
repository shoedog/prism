//! Guard for issue #1015: a star import of a package can load a submodule that only the
//! package's literal `__all__` names. The import walk follows such an entry as a possible
//! submodule, exactly as it follows a named import member, so a child that submodule installs
//! fails the `Star` clause (the proof is withheld, never a wrong one). The mechanism is
//! CONSTRUCTED (zero incidence in the 17-application census). Non-literal `__all__` is not
//! followed and behaves as before.
//!
//! Row names: `<shape>`; `control_<shape>` keeps the proof. Every row pairs the callback
//! outcome with the direct `Clause` verdict of `child` at the app's module scope.
use super::round_one::{module_verdict, pair, resolved, APP};
use super::*;
use crate::framework_entries::routes::receivers::Clause;

const ISSUE: &str = "https://github.com/shoedog/prism/issues/1015";

fn app() -> String {
    format!(
        "{APP}import old as child\nfrom pkg import *\napp.add_url_rule('/x', endpoint='x', view_func=child.handle)\n"
    )
}

/// The four-file chain of #1015; `all` is `pkg/bootstrap/__init__.py`, `loader` is its submodule.
fn chain(all: &str, loader: &str) -> Vec<(&'static str, String)> {
    vec![
        ("app.py", app()),
        ("pkg/__init__.py", "from .bootstrap import *\n".into()),
        ("pkg/bootstrap/__init__.py", all.into()),
        ("pkg/bootstrap/loader.py", loader.into()),
        ("pkg/child.py", "def handle(): pass\n".into()),
        ("old.py", "def handle(): pass\n".into()),
    ]
}

fn outcome(files: &[(&'static str, String)]) -> (Vec<(String, String)>, Result<(), Clause>) {
    let sources: Vec<(&str, &str)> = files.iter().map(|(p, s)| (*p, s.as_str())).collect();
    (resolved(&sources), module_verdict(&sources, "child"))
}

#[test]
fn star_all_entry_loads_a_submodule_that_installs_the_child() {
    let (got, verdict) = outcome(&chain("__all__ = ['loader']\n", "import pkg.child\n"));
    assert_eq!(verdict, Err(Clause::Star));
    assert!(!got.contains(&pair("old.py", "handle")), "{got:?}");
}
#[test]
fn control_the_submodule_leaves_the_child_alone() {
    let (got, verdict) = outcome(&chain("__all__ = ['loader']\n", "marker = 1\n"));
    assert_eq!(verdict, Ok(()));
    assert_eq!(got, [pair("old.py", "handle")]);
}
#[test]
fn control_the_all_entry_names_a_definition_not_a_submodule() {
    let all = "__all__ = ['helper']\nhelper = 1\n";
    let (got, verdict) = outcome(&chain(all, "import pkg.child\n"));
    assert_eq!(verdict, Ok(()));
    assert_eq!(got, [pair("old.py", "handle")]);
}
#[test]
fn control_the_installing_submodule_is_not_named_by_all() {
    let (got, verdict) = outcome(&chain("__all__ = ['other']\n", "import pkg.child\n"));
    assert_eq!(verdict, Ok(()));
    assert_eq!(got, [pair("old.py", "handle")]);
}
#[test]
fn control_a_plain_module_has_no_submodules() {
    // `pkg/bootstrap.py` is a module: `pkg.bootstrap.loader` cannot exist, whatever its `__all__`.
    let mut files = chain("", "");
    files.retain(|(path, _)| !path.starts_with("pkg/bootstrap/"));
    files.push((
        "pkg/bootstrap.py",
        "__all__ = ['loader']\nloader = 1\n".into(),
    ));
    files.push(("pkg/loader.py", "import pkg.child\n".into()));
    // The nested file exists but `pkg/bootstrap.py` makes `pkg.bootstrap` a module, not a package.
    files.push(("pkg/bootstrap/loader.py", "import pkg.child\n".into()));
    let (got, verdict) = outcome(&files);
    assert_eq!(verdict, Ok(()));
    assert_eq!(got, [pair("old.py", "handle")]);
}
#[test]
fn a_non_literal_all_already_withholds_and_is_unchanged() {
    // Not part of the guard: an `__all__` that is not a literal list leaves the export set
    // undetermined, so the star clause withheld the proof before this change as well.
    let (got, verdict) = outcome(&chain("__all__ = names()\n", "import pkg.child\n"));
    assert_eq!(verdict, Err(Clause::Star));
    assert!(!got.contains(&pair("old.py", "handle")), "{got:?}");
}

#[test]
fn control_no_all_in_the_star_imported_package_is_unchanged() {
    let (got, verdict) = outcome(&chain("marker = 1\n", "import pkg.child\n"));
    assert_eq!(verdict, Ok(()));
    assert_eq!(got, [pair("old.py", "handle")]);
}
#[test]
fn an_all_that_is_not_one_direct_assignment_already_withholds_and_is_unchanged() {
    // Two `__all__` sites, or one inside an `if`: the export set is undetermined, so the star
    // clause withheld before this change; the guard adds no entry for them.
    for all in [
        "__all__ = ['loader']\n__all__ += ['marker']\n",
        "if flag:\n    __all__ = ['loader']\n",
    ] {
        let (got, verdict) = outcome(&chain(all, "import pkg.child\n"));
        assert_eq!(verdict, Err(Clause::Star), "{all}");
        assert!(!got.contains(&pair("old.py", "handle")), "{all}: {got:?}");
    }
}
#[test]
fn a_star_import_of_a_module_outside_the_repository_adds_nothing() {
    let mut files = chain("__all__ = ['loader']\n", "import pkg.child\n");
    files[1].1.push_str("from external_lib import *\n");
    let (got, verdict) = outcome(&files);
    assert_eq!(verdict, Err(Clause::Star));
    assert!(!got.contains(&pair("old.py", "handle")), "{got:?}");
    // The same initializer with a harmless loader keeps the proof.
    let mut files = chain("__all__ = ['loader']\n", "marker = 1\n");
    files[1].1.push_str("from external_lib import *\n");
    let (got, verdict) = outcome(&files);
    assert_eq!(verdict, Ok(()));
    assert_eq!(got, [pair("old.py", "handle")]);
}

fn note_of(files: &[(&'static str, String)]) -> Option<String> {
    let sources: Vec<(&str, &str)> = files.iter().map(|(p, s)| (*p, s.as_str())).collect();
    let files = parsed(&sources);
    let bindings = index_python(&files);
    for _ in 0..2 {
        flask_facts(&bindings, "app.py", &SetupContext::default());
    }
    bindings.star_all_note()
}
#[test]
fn the_note_names_the_issue_and_is_one_per_bindings_for_two_withheld_proofs() {
    let mut files = chain("__all__ = ['loader']\n", "import pkg.child\n");
    files[0]
        .1
        .push_str("app.add_url_rule('/y', endpoint='y', view_func=child.handle)\n");
    let note = note_of(&files).expect("a note");
    assert!(note.contains(ISSUE) && note.contains("'pkg'"), "{note}");
    assert!(!note.contains('\n'), "{note}");
}
#[test]
fn control_no_note_without_a_withheld_proof() {
    assert_eq!(
        note_of(&chain("__all__ = ['loader']\n", "marker = 1\n")),
        None
    );
    assert_eq!(
        note_of(&chain("__all__ = ['other']\n", "import pkg.child\n")),
        None
    );
}
#[test]
fn the_note_is_written_once_per_guard() {
    let once = std::sync::Once::new();
    let mut written = Vec::new();
    for _ in 0..2 {
        crate::framework_entries::routes::receivers::refusals::note_once(&once, "note", |line| {
            written.push(line.to_owned())
        });
    }
    assert_eq!(written, ["note"]);
}

fn listing_reasons(files: &[(&'static str, String)]) -> Vec<Reason> {
    let files: BTreeMap<String, ParsedFile> = files
        .iter()
        .map(|(path, source)| {
            let file = ParsedFile::parse(path, source, Language::Python).unwrap();
            ((*path).to_owned(), file)
        })
        .collect();
    let table = routes(
        &files,
        &CallGraph::empty(),
        &ManifestSnapshot::default(),
        None,
    )
    .unwrap();
    table
        .summary()
        .diagnostics
        .iter()
        .map(|d| d.reason)
        .collect()
}
#[test]
fn the_listing_reports_the_star_refusal_for_the_chain_and_none_for_the_control() {
    // `routes()` also writes the note (once per process, to stderr) on the first call.
    let reasons = listing_reasons(&chain("__all__ = ['loader']\n", "import pkg.child\n"));
    assert!(reasons.contains(&Reason::StarImport), "{reasons:?}");
    let reasons = listing_reasons(&chain("__all__ = ['loader']\n", "marker = 1\n"));
    assert!(!reasons.contains(&Reason::StarImport), "{reasons:?}");
}
#[test]
fn a_star_refusal_with_no_star_all_path_reports_no_note() {
    // A star refusal that is not the #1015 path: the listing reports it and writes no note.
    let files = [
        (
            "app.py",
            format!(
                "{APP}from views import handle\nfrom lib import *\napp.add_url_rule('/x', endpoint='x', view_func=handle)\n"
            ),
        ),
        ("lib.py", "def handle(): pass\n".to_owned()),
        ("views.py", "def handle(): pass\n".to_owned()),
    ];
    let reasons = listing_reasons(&files);
    assert!(reasons.contains(&Reason::StarImport), "{reasons:?}");
}
