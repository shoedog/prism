// Appended only to the three S7 drivers. Scan the loaded C++ files rather
// than deriving the target population from successful removals or stderr.
fn s7_profile(files: &BTreeMap<String, ParsedFile>, census: &CMacroCensus, out: &Path, lane: &str) {
    if std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!("#S7-TRACE {lane}");
    }
    let mut inventory = Vec::new();
    for (path, file) in files.iter().filter(|(_, f)| f.language == Language::Cpp) {
        let targets = raw_sites(file);
        let mut removed = Vec::new();
        let root = file.tree.root_node();
        if !targets.is_empty() {
            let lines = (1..=file.source.lines().count() + 1).collect();
            for owner in std::iter::once(root).chain(file.all_functions()) {
                let obs = file.observe_assignment_lvalue_spans(
                    &owner,
                    &lines,
                    prism::ast::AssignmentSpanRoute::Query,
                    census,
                );
                for record in obs
                    .removed
                    .iter()
                    .filter(|r| r.rule_id == "builtin-conditional")
                {
                    removed.push(
                        json!({"start":record.span.start_byte,"end":record.span.end_byte,
                        "id":format!("{:?}", record.baseline_id)}),
                    );
                }
            }
        }
        inventory.push(json!({"path":path,"sha256":hash(file.source.as_bytes()),
            "error":root.has_error(),"targets":targets,"removed":removed}));
    }
    write(out, "s7-sites.json", &json!(inventory));
}
