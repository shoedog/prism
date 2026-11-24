// Included only in the three S3a observer executables.
fn java_profile(
    index: &NavigationIndex,
    files: &BTreeMap<String, ParsedFile>,
    out: &Path,
    census: &CMacroCensus,
) {
    let mut dest =
        std::io::BufWriter::new(fs::File::create(out.join("java-profile.jsonl")).unwrap());
    for (path, p) in files.iter().filter(|(_, p)| p.language == Language::Java) {
        let mut declarations = Vec::new();
        let mut stack = vec![p.tree.root_node()];
        while let Some(node) = stack.pop() {
            stack.extend(node.named_children(&mut node.walk()));
            if node.kind() != "variable_declarator" {
                continue;
            }
            let parent = node.parent().unwrap();
            let first = parent
                .named_children(&mut parent.walk())
                .find(|n| n.kind() == "variable_declarator");
            declarations.push(json!({
                "range":node.byte_range(), "first":first==Some(node),
                "clean":std::iter::successors(Some(node),|n| n.parent()).all(|n|
                    !n.is_error() && !(n.has_error() && matches!(n.kind(),
                        "local_variable_declaration" | "field_declaration" | "constant_declaration" | "variable_declarator"))),
                "initialized":node.child_by_field_name("value").is_some(),
                "name":node.child_by_field_name("name").map(|n| json!([n.start_byte(),n.end_byte(),p.node_text(&n)]))
            }));
        }
        let mut aliases = Vec::new();
        for owner in layer_observer::producer_owners(p) {
            let (a, b) = p.node_line_range(&owner);
            let lines = (a..=b).collect();
            let spans = p
                .observe_assignment_lvalue_spans(
                    &owner,
                    &lines,
                    prism::ast::AssignmentSpanRoute::Query,
                    census,
                )
                .into_iter()
                .map(|c| c.span)
                .collect::<Vec<_>>();
            aliases.push(json!([
                owner.start_byte(),
                owner.end_byte(),
                p.dfg_owner_name(&owner),
                p.xread_java_alias_profile(owner, &lines, &spans)
            ]));
        }
        writeln!(dest,"{}",json!({"path":path,"sha256":hash(p.source.as_bytes()),
            "declarations":declarations,"aliases":aliases,"rd":index.cpg().dfg.rd_function_stats().get(path)})).unwrap();
    }
}
