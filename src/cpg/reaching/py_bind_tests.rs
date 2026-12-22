//! The bind node's graph surgery (Refs #1085, D2b).
use super::splice;

#[test]
fn splice_puts_the_bind_node_on_every_header_to_body_edge() {
    // 0 -> 1 (header), 1 -> 2 (body, twice), 1 -> 3 (exit), 2 -> 1 (back edge).
    let mut successors = vec![
        vec![(1, false)],
        vec![(2, false), (3, false), (2, true)],
        vec![(1, false)],
        vec![],
    ];
    let mut predecessors = vec![vec![], vec![0, 2], vec![1, 1], vec![1]];
    let bind = splice(&mut successors, &mut predecessors, 1, 2);
    assert_eq!(bind, 4);
    assert_eq!(successors[1], vec![(4, false), (3, false), (4, true)]);
    assert_eq!(
        successors[4],
        vec![(2, false)],
        "one unflagged header edge: unflagged"
    );
    assert_eq!(predecessors[2], vec![4]);
    assert_eq!(predecessors[4], vec![1, 1]);
    assert_eq!(predecessors[3], vec![1], "the exit is untouched");
}

#[test]
fn splice_keeps_a_flagged_entry_flagged() {
    let mut successors = vec![vec![(1, true)], vec![]];
    let mut predecessors = vec![vec![], vec![0]];
    let bind = splice(&mut successors, &mut predecessors, 0, 1);
    assert_eq!(successors[0], vec![(bind, true)]);
    assert_eq!(successors[bind], vec![(1, true)]);
}
