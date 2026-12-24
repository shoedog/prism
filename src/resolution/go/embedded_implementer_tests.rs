use super::tests::load_graph;
use std::path::Path;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_embedded_implementers")
}

#[test]
fn a_partial_method_set_is_not_consulted_for_a_concrete_call() {
    use crate::resolution::go::promoted_snapshot::{
        consult_promoted_snapshot, GoPromotedSnapshotConsult,
    };
    let graph = load_graph(&root());
    let snapshot = graph.go_promoted_selector_snapshot();
    let owner = snapshot
        .owners
        .keys()
        .find(|owner| owner.package_dir == "unread" && owner.name == "Shallow")
        .unwrap();
    assert_eq!(
        consult_promoted_snapshot(snapshot, &graph.go_method_declarations, owner, "Name"),
        GoPromotedSnapshotConsult::ConflictDrop
    );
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
