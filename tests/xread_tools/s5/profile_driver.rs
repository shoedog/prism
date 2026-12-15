// Included in the scratch observer driver for all three builds.
fn update_shape(update: Node<'_>) -> &'static str {
    let mut body = false;
    let mut bound = false;
    let mut child = update;
    for n in std::iter::successors(update.parent(), |n| n.parent()) {
        match n.kind() {
            "compound_statement" | "lambda_expression" | "block" => body = true,
            "array_declarator" | "abstract_array_declarator"
                if n.child_by_field_name("size") == Some(child) =>
            {
                bound = true
            }
            "init_declarator" | "variable_declarator" | "declaration" => {
                let decl = if n.kind() == "declaration" {
                    n
                } else {
                    n.parent().unwrap()
                };
                if body {
                    return "nested body";
                }
                if bound {
                    return "array bound";
                }
                if decl.parent().is_some_and(|p| p.kind() == "for_statement") {
                    return "for initializer";
                }
                if decl.child_by_field_name("value").is_some() {
                    return "condition declaration";
                }
                return if decl.child_by_field_name("declarator") == Some(n) {
                    "masked first declarator"
                } else {
                    "later declarator"
                };
            }
            _ => (),
        }
        child = n;
    }
    panic!(
        "update gain without declaration at {:?}",
        update.byte_range()
    )
}

fn s5_profile(
    index: &NavigationIndex,
    files: &BTreeMap<String, ParsedFile>,
    out: &Path,
    census: &CMacroCensus,
    lane: &str,
    family: &[Language],
) {
    if !matches!(
        lane,
        "redis"
            | "cpython"
            | "leveldb"
            | "leveldb_hpp_only"
            | "googletest"
            | "guava"
            | "vitess_java"
            | "cockroach_java"
    ) {
        return;
    }
    if std::env::var_os("PRISM_XREAD_PHASE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!("#S5-MACRO-CENSUS {lane}");
    }
    let dfg = &index.cpg().dfg;
    let mut dest = std::io::BufWriter::new(fs::File::create(out.join("s5-profile.jsonl")).unwrap());
    let mut defs = dfg.defs().peekable();
    for (path, file) in files {
        let mut locations = Vec::new();
        while defs.peek().is_some_and(|(k, _)| k.0 == *path) {
            let (_, locs) = defs.next().unwrap();
            if family.contains(&file.language) {
                locations.extend(locs.iter().map(|d| {
                    json!([
                        d.function,
                        d.function_start_line,
                        d.line,
                        d.start_byte,
                        d.end_byte,
                        d.path.to_string()
                    ])
                }));
            }
        }
        if !family.contains(&file.language) {
            continue;
        }
        let mut owners = Vec::new();
        for (i, n) in std::iter::once(file.tree.root_node())
            .chain(layer_observer::producer_owners(file))
            .enumerate()
        {
            let (lo, hi) = if i == 0 {
                (1, file.source.lines().count() + 1)
            } else {
                file.node_line_range(&n)
            };
            let lines = (lo..=hi).collect();
            let observed = file.observe_assignment_lvalue_spans(
                &n,
                &lines,
                prism::ast::AssignmentSpanRoute::Query,
                census,
            );
            let mut gains = Vec::new();
            for record in observed.iter().filter(|r| r.rule_id == "plain-update") {
                let (a, b) = record.baseline_id.capture;
                let update = n.descendant_for_byte_range(a, b).unwrap();
                assert_eq!(update.kind(), "update_expression");
                gains.push(json!([
                    record.span.start_byte,
                    record.span.end_byte,
                    record.span.path.to_string(),
                    update_shape(update)
                ]));
            }
            let name = (i != 0).then(|| file.dfg_owner_name(&n).unwrap());
            let alias = if i == 0 {
                Value::Null
            } else {
                let spans: Vec<_> = observed.into_iter().map(|r| r.span).collect();
                file.xread_s5_alias_profile(n, &lines, &spans)
            };
            owners.push(json!({"owner":[n.kind(),n.start_byte(),n.end_byte(),name],"line":lo,"aliases":alias,"gains":gains}));
        }
        writeln!(
            dest,
            "{}",
            json!({"path":path,"sha256":hash(file.source.as_bytes()),"language":file.language,
            "owners":owners,"defs":locations,"rd":dfg.rd_function_stats().get(path)})
        )
        .unwrap();
    }
    assert!(defs.next().is_none(), "unaccounted DFG definition file");
}
