use super::tests::load_graph;
use crate::resolution::ResolutionConfidence;
use std::path::Path;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_embedded_implementers")
}

/// `Shallow.Name` (depth 1) stands above the unread `sync.Mutex` (depth 2): the strict index
/// marks the type conflicting, and a call still has its one target (#1257).
#[test]
fn a_method_above_an_unread_embed_answers_a_concrete_call() {
    use crate::resolution::go::promoted_snapshot::GoPromotedSnapshotVerdict;
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("unread")).unwrap();
    for file in ["go.mod", "unread/a.go"] {
        std::fs::copy(root().join(file), temp.path().join(file)).unwrap();
    }
    std::fs::write(
        temp.path().join("unread/call.go"),
        "package unread\n\nfunc callName(s Shallow) { s.Name() }\n",
    )
    .unwrap();
    let graph = load_graph(temp.path());
    let (_, owner) = graph
        .go_promoted_selector_snapshot()
        .owners
        .iter()
        .find(|(owner, _)| owner.package_dir == "unread" && owner.name == "Shallow")
        .unwrap();
    assert_eq!(owner.verdict, GoPromotedSnapshotVerdict::ProfileConflict);

    let call = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == "callName")
        .unwrap();
    let outcome = graph.resolve_call_site_full(call);
    let targets: Vec<_> = outcome
        .resolved
        .iter()
        .map(|r| (r.target.file.as_str(), r.target.name.as_str(), r.confidence))
        .collect();
    assert_eq!(
        targets,
        [("unread/a.go", "Name", ResolutionConfidence::Exact)]
    );
    let declared = std::fs::read_to_string(root().join("unread/a.go")).unwrap();
    let line = declared
        .lines()
        .position(|line| line.starts_with("func (shallowName) Name()"))
        .unwrap()
        + 1;
    assert_eq!(outcome.resolved[0].target.start_line, line);
}

#[test]
fn unread_embeds_are_part_of_profile_comparison() {
    use crate::resolution::go::promoted_snapshot::GoPromotedSnapshotVerdict;
    let graph = load_graph(&root());
    let snapshot = graph.go_promoted_selector_snapshot();
    let branch = snapshot
        .interface_owners
        .iter()
        .find(|(owner, _)| owner.package_dir == "r1_profiles" && owner.name == "Branch")
        .unwrap()
        .1;
    assert_eq!(branch.verdict, GoPromotedSnapshotVerdict::ProfileConflict);
    assert!(
        branch
            .declarations
            .iter()
            .all(|profile| profile.promoted_methods.is_empty()),
        "different unread embeds must conflict"
    );
}

#[test]
fn repair_r10_partial_interface_method_set_stays_conflicting() {
    use crate::resolution::go::promoted_snapshot::{
        consult_promoted_snapshot_method, GoPromotedSnapshotMethodConsult,
        GoPromotedSnapshotVerdict,
    };

    let graph = load_graph(&root());
    let snapshot = graph.go_promoted_selector_snapshot();
    let (identity, owner) = snapshot
        .interface_owners
        .iter()
        .find(|(owner, _)| owner.package_dir == "r1_variants" && owner.name == "Wrapper")
        .unwrap();
    assert_eq!(owner.verdict, GoPromotedSnapshotVerdict::ProfileConflict);
    assert_eq!(
        consult_promoted_snapshot_method(snapshot, &graph.go_method_declarations, identity, "Name"),
        GoPromotedSnapshotMethodConsult::ConflictDrop
    );
    let [profile] = owner.declarations.as_slice() else {
        panic!("expected one Wrapper declaration: {owner:?}");
    };
    assert!(profile.promoted_methods.is_empty());
    assert!(profile.interface_methods.is_empty());
    let call_methods: Vec<_> = profile
        .beside_unread
        .iter()
        .map(|entry| entry.method.as_str())
        .collect();
    assert_eq!(call_methods, ["Name"]);
}
