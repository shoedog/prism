// Included only in the scratch observer library, inside alias_occurrence.
impl ParsedFile {
    pub fn xread_java_alias_profile(
        &self,
        owner: Node<'_>,
        lines: &BTreeSet<usize>,
        spans: &[PathSpan],
    ) -> serde_json::Value {
        let (aliases, raw) = super::Producer::build_alias_map(self, &owner, lines);
        let policy = TwinPolicy::for_owner(self, &owner, spans, &aliases, &raw);
        let mut decisions = Vec::new();
        for span in spans {
            if let Some(target) = super::Producer::resolve_path(&aliases, &span.path) {
                let classification = java::classify(self, span);
                decisions.push(serde_json::json!({
                    "start":span.start_byte, "end":span.end_byte, "path":span.path.to_string(),
                    "target":target.to_string(), "rule":classification.rule,
                    "disposition":format!("{:?}",classification.disposition),
                    "suppressed":policy.suppresses_span(span.start_byte)
                }));
            }
        }
        serde_json::json!({"raw":raw,"resolved":aliases,"decisions":decisions})
    }
}
