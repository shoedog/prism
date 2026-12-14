// Independent grammar inventory for the witness overlay and corpus drivers.
// Include targets without a surviving exact condition contribution.
fn raw_sites(file: &ParsedFile) -> Vec<(usize, usize)> {
    let mut sites = Vec::new();
    let mut pending = vec![file.tree.root_node()];
    while let Some(node) = pending.pop() {
        pending.extend(node.named_children(&mut node.walk()));
        if node.kind() != "assignment_expression" {
            continue;
        }
        let mut target = node.child_by_field_name("left");
        while let Some(group) = target.filter(|n| n.kind() == "parenthesized_expression") {
            let mut cursor = group.walk();
            let mut operands = group
                .named_children(&mut cursor)
                .filter(|n| n.kind() != "comment");
            target = operands.next().filter(|_| operands.next().is_none());
        }
        if target.is_some_and(|n| n.kind() == "conditional_expression") {
            sites.push((node.start_byte(), node.end_byte()));
        }
    }
    sites.sort_unstable();
    sites
}
