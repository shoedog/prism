// Tool-only companion: same owner/line/census inputs, public candidate metadata.
// The original observer projection is returned unchanged and checked on replay.
fn inventory(p: &ParsedFile, census: &CMacroCensus) -> Value {
    let projected = original_inventory(p, census);
    let path = std::env::var_os("XREAD_CONTRIBUTION_TRACE").expect("trace output required");
    let mut output = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    let nodes = std::iter::once(p.tree.root_node()).chain(layer_observer::producer_owners(p));
    for (i,n) in nodes.enumerate() {
        let (a,b) = if i==0 {(1,p.source.lines().count()+1)} else {p.node_line_range(&n)};
        let observation = p.observe_assignment_lvalue_spans(&n, &(a..=b).collect(),
            prism::ast::AssignmentSpanRoute::Query, census);
        let record = |c: &prism::ast::AssignmentSpanContribution| json!({
            "span":{"start":c.span.start_byte,"end":c.span.end_byte,"line":c.span.line,"path":c.span.path.to_string()},
            "baseline_id":{"owner":c.baseline_id.owner,"emitter":c.baseline_id.emitter,
                "capture":c.baseline_id.capture,"discovery":c.baseline_id.discovery,"emission":c.baseline_id.emission},
            "rule":c.rule_id,"version":c.rule_version,"disposition":c.disposition,
            "macro_calls":c.macro_calls.iter().map(|(name,status)|json!([name,format!("{status:?}")])).collect::<Vec<_>>()});
        writeln!(output,"{}",json!({"path":p.path,"owner":projected[i]["owner"],
            "census_incomplete":census.incomplete(),"census_reasons":format!("{:?}",census.incomplete_reasons()),
            "emitted":observation.emitted.iter().map(record).collect::<Vec<_>>(),
            "removed":observation.removed.iter().map(record).collect::<Vec<_>>()})).unwrap();
    }
    projected
}
