// Compiled only in the S5 observer overlay. Ask the producer's classifier and hazard census.
impl ParsedFile {
    pub fn xread_s5_alias_profile(
        &self,
        owner: Node<'_>,
        lines: &BTreeSet<usize>,
        spans: &[PathSpan],
    ) -> serde_json::Value {
        if self.language == Language::Java {
            return self.xread_java_alias_profile(owner, lines, spans);
        }
        let (aliases, raw) = super::Producer::build_alias_map(self, &owner, lines);
        let policy = TwinPolicy::for_owner(self, &owner, spans, &aliases, &raw);
        let hazards = std::cell::OnceCell::new();
        let mut decisions = Vec::new();
        for span in spans {
            let Some(target) = super::Producer::resolve_path(&aliases, &span.path) else {
                continue;
            };
            let class = c_family::classify(self, &owner, span);
            let refused = span.path.is_simple()
                && class.disposition == Disposition::BindingWrite
                && hazards
                    .get_or_init(|| {
                        c_family_hazards::tokens(self, &owner, &c_family_hazards::file_names(self))
                    })
                    .contains(&target.base);
            decisions.push(serde_json::json!({
                "start":span.start_byte, "end":span.end_byte, "line":span.line, "path":span.path.to_string(),
                "target":target.to_string(), "rule":class.rule, "disposition":format!("{:?}",class.disposition),
                "suppressed":policy.suppresses_span(span.start_byte), "refusal":refused.then_some("C-family target hazard")
            }));
        }
        serde_json::json!({"raw":raw,"resolved":aliases,"decisions":decisions})
    }
}
