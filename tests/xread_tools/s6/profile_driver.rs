// Included only in the controller's three observation drivers.
fn s6_profile(
    index: &NavigationIndex,
    files: &BTreeMap<String, ParsedFile>,
    out: &Path,
    census: &CMacroCensus,
    lane: &str,
) {
    use prism::queries::{get_query, QueryKind};
    use tree_sitter::StreamingIterator;
    let tracing =
        std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1"));
    if tracing {
        eprintln!("#S6-TRACE {lane}");
    }
    let mut sites = Vec::new();
    for (path, file) in files.iter().filter(|(_, f)| f.language == Language::Cpp) {
        let root = file.tree.root_node();
        let lines = (1..=file.source.lines().count() + 1).collect();
        let mut gains = BTreeMap::new();
        for owner in std::iter::once(root).chain(file.all_functions()) {
            let observation = file.observe_assignment_lvalue_spans(
                &owner,
                &lines,
                prism::ast::AssignmentSpanRoute::Query,
                census,
            );
            for rec in observation
                .into_iter()
                .filter(|r| r.rule_id == "builtin-recovery")
            {
                let key = (rec.span.start_byte, rec.span.end_byte);
                let entry = gains.entry(key).or_insert_with(|| (rec, Vec::new()));
                entry.1.push((owner.start_byte(), owner.end_byte()));
            }
        }
        for (rec, owners) in gains.into_values() {
            let span = &rec.span;
            let (lo, hi) = rec.baseline_id.capture;
            let item = root.descendant_for_byte_range(lo, hi).unwrap();
            assert_eq!(item.byte_range(), lo..hi);
            let mut expr = item;
            while let Some(p) = expr.parent().filter(|p| p.kind() == "comma_expression") {
                expr = p;
            }
            let host = expr.parent().unwrap();
            let ground = if item.kind() == "assignment_expression" {
                "copy"
            } else if item.child_by_field_name("function").unwrap().kind() == "subscript_expression"
            {
                "array-suffix"
            } else {
                let args = item.child_by_field_name("arguments").unwrap();
                if args
                    .named_children(&mut args.walk())
                    .any(|n| n.kind() == "identifier")
                {
                    "visible-variable"
                } else {
                    "literal"
                }
            };
            let query = get_query(file.language, QueryKind::Assignments).unwrap();
            let mut cursor = tree_sitter::QueryCursor::new();
            let captured = cursor
                .matches(query, expr, file.source.as_bytes())
                .next()
                .is_some();
            let mut twins = BTreeSet::new();
            for (_, defs) in index.cpg().dfg.defs() {
                for d in defs.iter().filter(|d| {
                    d.file == *path
                        && d.start_byte == span.start_byte
                        && d.end_byte == span.end_byte
                        && d.path != span.path
                }) {
                    twins.insert(d.path.to_string());
                }
            }
            sites.push(json!({"path":path,"sha256":hash(file.source.as_bytes()),"start":span.start_byte,
                "end":span.end_byte,"line":span.line,"name":span.path.to_string(),"host":host.kind(),
                "ground":ground,"assignment_capture":captured,"source":file.source.lines().nth(span.line-1).unwrap(),
                "twins":twins,"owners":owners}));
        }
    }
    write(out, "s6-sites.json", &json!(sites));
}
