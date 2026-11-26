// Included by the Java profile observer builds.
fn java_profile(
    index: &NavigationIndex,
    files: &BTreeMap<String, ParsedFile>,
    out: &Path,
    census: &CMacroCensus,
) {
    let mut dest =
        std::io::BufWriter::new(fs::File::create(out.join("java-profile.jsonl")).unwrap());
    for (path, p) in files.iter().filter(|(_, p)| p.language == Language::Java) {
        let (declarations, writes) =
            profile_declarations::inventory(p, java_spelling::spelling_limit(p));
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
        writeln!(
            dest,
            "{}",
            json!({"path":path,"sha256":hash(p.source.as_bytes()),
            "declarations":declarations,"write_targets":writes,"aliases":aliases,
            "rd":index.cpg().dfg.rd_function_stats().get(path)})
        )
        .unwrap();
    }
}
