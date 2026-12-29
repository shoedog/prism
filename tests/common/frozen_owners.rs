// The owners of a file as the frozen X-READ census has them (#818). It was taken when the function
// list held a C++ template twice, with and without its `template <..>`, and a class template once.
// Production has the definition only (#529). The frozen rows of a header stay checked here, since
// the readers take any node.
fn frozen_owners(file: &ParsedFile) -> Vec<tree_sitter::Node<'_>> {
    if file.language != Language::Cpp {
        return file.all_functions();
    }
    let mut owners = file.all_functions();
    let mut open = vec![file.tree.root_node()];
    while let Some(node) = open.pop() {
        if node.kind() == "template_declaration" {
            owners.push(node);
        }
        open.extend(node.named_children(&mut node.walk()));
    }
    owners.sort_by_key(|node| (node.start_byte(), std::cmp::Reverse(node.end_byte())));
    owners
}
