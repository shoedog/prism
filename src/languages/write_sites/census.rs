//! Census of a write-site table against its grammar (DESIGN 4.4; brief section 6, Z1 to Z5).
//! Test-only: every function returns the list of violations, empty when the table is closed.
use super::walk::{lower, named_children};
use super::{KindClass, Step, Table, ValueShape};
use crate::languages::Language;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The parsed `node-types.json` of a language.
pub(crate) struct Schema {
    nodes: Vec<Value>,
}

impl Schema {
    pub(crate) fn of(language: Language) -> Self {
        let nodes: Vec<Value> =
            serde_json::from_str(language.node_types_json()).expect("node-types.json parses");
        Self { nodes }
    }

    /// A schema from a `node-types.json` text (the census's own negative rows).
    pub(crate) fn from_json(text: &str) -> Self {
        let nodes: Vec<Value> = serde_json::from_str(text).expect("schema parses");
        Self { nodes }
    }

    fn named(&self) -> impl Iterator<Item = &Value> {
        self.nodes.iter().filter(|n| n["named"] == true)
    }

    pub(crate) fn supertypes(&self) -> BTreeSet<String> {
        self.named()
            .filter(|n| n.get("subtypes").is_some())
            .filter_map(|n| n["type"].as_str().map(str::to_string))
            .collect()
    }

    /// Named kinds declared or referenced (a field, children or subtype entry), minus supertypes.
    /// A referenced kind need not be declared (`as_pattern_target` in tree-sitter-python).
    pub(crate) fn universe(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut refer = |types: &Value| {
            for t in types.as_array().into_iter().flatten() {
                if t["named"] == true {
                    if let Some(k) = t["type"].as_str() {
                        out.insert(k.to_string());
                    }
                }
            }
        };
        for n in &self.nodes {
            if n["named"] == true {
                refer(&Value::Array(vec![n.clone()]));
            }
            if let Some(fields) = n.get("fields").and_then(Value::as_object) {
                for f in fields.values() {
                    refer(&f["types"]);
                }
            }
            if let Some(children) = n.get("children") {
                refer(&children["types"]);
            }
            if let Some(subtypes) = n.get("subtypes") {
                refer(subtypes);
            }
        }
        let supers = self.supertypes();
        out.retain(|k| !supers.contains(k));
        out
    }

    pub(crate) fn fields_of(&self, kind: &str) -> BTreeSet<String> {
        self.named()
            .filter(|n| n["type"] == kind)
            .filter_map(|n| n.get("fields").and_then(Value::as_object))
            .flat_map(|f| f.keys().cloned())
            .collect()
    }

    /// Transitive named subtypes of a supertype.
    pub(crate) fn subtypes(&self, supertype: &str) -> BTreeSet<String> {
        let by_name: BTreeMap<&str, &Value> = self
            .named()
            .filter_map(|n| Some((n["type"].as_str()?, n)))
            .collect();
        let mut out = BTreeSet::new();
        let mut work = vec![supertype.to_string()];
        while let Some(k) = work.pop() {
            let Some(n) = by_name.get(k.as_str()) else {
                continue;
            };
            for t in n["subtypes"].as_array().into_iter().flatten() {
                if t["named"] != true {
                    continue;
                }
                if let Some(s) = t["type"].as_str() {
                    if out.insert(s.to_string()) {
                        work.push(s.to_string());
                    }
                }
            }
        }
        let supers = self.supertypes();
        out.retain(|k| !supers.contains(k));
        out
    }
}

/// Z1: the table's kinds equal the universe, no kind twice.
pub(crate) fn z1_closed(table: &Table, schema: &Schema) -> Vec<String> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for (k, _) in table.kinds {
        if !seen.insert(*k) {
            errors.push(format!("kind listed twice: {k}"));
        }
    }
    let universe = schema.universe();
    for k in &universe {
        if !seen.contains(k.as_str()) {
            errors.push(format!("grammar kind without a class: {k}"));
        }
    }
    for k in &seen {
        if !universe.contains(*k) {
            errors.push(format!("table kind not in the grammar: {k}"));
        }
    }
    errors
}

/// Z2: every (kind, field) the table reads exists in the schema.
pub(crate) fn z2_fields(table: &Table, schema: &Schema) -> Vec<String> {
    let mut errors = Vec::new();
    for (kind, fields) in table.fields {
        let have = schema.fields_of(kind);
        for f in *fields {
            if !have.contains(*f) {
                errors.push(format!("{kind} has no field {f}"));
            }
        }
    }
    errors
}

/// Z3: every kind with left+right, name+value or alias is a Site or a declared non-write pair.
pub(crate) fn z3_field_pairs(table: &Table, schema: &Schema) -> Vec<String> {
    let mut errors = Vec::new();
    let mut pairs = BTreeSet::new();
    for kind in schema.universe() {
        let f = schema.fields_of(&kind);
        let has = |a: &str| f.contains(a);
        if (has("left") && has("right")) || (has("name") && has("value")) || has("alias") {
            pairs.insert(kind);
        }
    }
    for kind in &pairs {
        let site = table.class_of(kind) == Some(KindClass::Site);
        let declared = table.non_write_pairs.contains(&kind.as_str());
        if site == declared {
            errors.push(format!(
                "{kind}: field pair needs exactly one of Site or non_write_pairs (site {site}, declared {declared})"
            ));
        }
    }
    for k in table.non_write_pairs {
        if !pairs.contains(*k) {
            errors.push(format!(
                "non_write_pairs holds {k}, which has no field pair"
            ));
        }
    }
    errors
}

/// Z4: every expression kind has a deliberate rule.
pub(crate) fn z4_expressions(table: &Table, schema: &Schema, supertypes: &[&str]) -> Vec<String> {
    let mut errors = Vec::new();
    for s in supertypes {
        for kind in schema.subtypes(s) {
            match table.class_of(&kind) {
                Some(
                    KindClass::Value
                    | KindClass::Deferred
                    | KindClass::UnknownValue
                    | KindClass::Site
                    | KindClass::Leaf,
                ) => {}
                other => errors.push(format!("expression kind {kind} has class {other:?}")),
            }
        }
    }
    errors
}

fn name_leaves(table: &Table, node: Node<'_>, out: &mut Vec<std::ops::Range<usize>>) {
    if node.is_extra() {
        return;
    }
    if table.is_name_leaf(node) {
        out.push(node.start_byte()..node.end_byte());
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        name_leaves(table, child, out);
    }
}

/// Z5 (part): every step over the value tree below `node` is total.
fn steps_total(table: &Table, node: Node<'_>, source: &[u8], errors: &mut Vec<String>) {
    if node.is_extra() || !node.is_named() || node.is_error() {
        return;
    }
    match (table.step)(node, source) {
        Step::Read | Step::Token(_) => {
            if !table.is_name_leaf(node) {
                errors.push(format!(
                    "{} read as a token but is no name leaf",
                    node.kind()
                ));
            }
        }
        Step::Opaque => {
            let mut names = Vec::new();
            name_leaves(table, node, &mut names);
            if !names.is_empty() {
                errors.push(format!("Opaque {} holds a name leaf", node.kind()));
            }
        }
        Step::Unknown => {}
        Step::Children(list) => {
            let listed: Vec<usize> = list.iter().map(|(c, _)| c.id()).collect();
            let all: Vec<usize> = named_children(node).iter().map(|c| c.id()).collect();
            if listed != all {
                errors.push(format!("Children of {} omit a child", node.kind()));
            }
            for (child, _) in list {
                steps_total(table, child, source, errors);
            }
        }
    }
}

/// Z5: on a real tree, every name token under a value root is recorded exactly once in its group,
/// every receiver and key token exactly once in `own`, and every step is total.
pub(crate) fn z5_totality(table: &'static Table, root: Node<'_>, source: &[u8]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut stack = vec![root];
    let mut sites = 0;
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
        let Some(shape) = (table.site)(node, source) else {
            continue;
        };
        sites += 1;
        let site = lower(table, &shape, source);
        let mut group = 0usize;
        let mut target = 0usize;
        for pair in &shape.pairs {
            let roots: Vec<Node<'_>> = match &pair.value {
                ValueShape::None => Vec::new(),
                ValueShape::Unknown(_) => {
                    group += 1;
                    target += pair.targets.len();
                    continue;
                }
                ValueShape::Expr { root, .. } => vec![*root],
                ValueShape::Parts { roots, .. } | ValueShape::Uniform { roots, .. } => {
                    roots.clone()
                }
            };
            if !matches!(pair.value, ValueShape::None) {
                let mut want = Vec::new();
                for r in &roots {
                    name_leaves(table, *r, &mut want);
                    if matches!(
                        pair.value,
                        ValueShape::Expr { .. } | ValueShape::Parts { .. }
                    ) {
                        steps_total(table, *r, source, &mut errors);
                    }
                }
                want.sort_by_key(|r| (r.start, r.end));
                let got: Vec<_> = site.groups[group].iter().map(|r| r.span.clone()).collect();
                if want != got {
                    errors.push(format!(
                        "{} at {}: group tokens {got:?} != name leaves {want:?}",
                        site.kind, site.node_span.start
                    ));
                }
                group += 1;
            }
            for t in &pair.targets {
                let mut want = Vec::new();
                for r in &t.receiver {
                    name_leaves(table, *r, &mut want);
                }
                for k in &t.keys {
                    name_leaves(table, *k, &mut want);
                    steps_total(table, *k, source, &mut errors);
                }
                if t.self_read {
                    if let Some(b) = t.base {
                        let b = b.start_byte()..b.end_byte();
                        if !want.contains(&b) {
                            want.push(b);
                        }
                    }
                }
                want.sort_by_key(|r| (r.start, r.end));
                let got: Vec<_> = site.targets[target]
                    .own
                    .iter()
                    .map(|r| r.span.clone())
                    .collect();
                if want != got {
                    errors.push(format!(
                        "{} target {target}: own tokens {got:?} != {want:?}",
                        site.kind
                    ));
                }
                target += 1;
            }
        }
    }
    if sites == 0 {
        errors.push("no site in the tree".into());
    }
    errors
}

/// Relation-level row support: a parsed source and its FEEDS facts, queried by token text and line.
pub(crate) struct Fixture {
    pub parsed: crate::ast::ParsedFile,
    pub feeds: crate::ast::value_feed::FileFeeds,
}

impl Fixture {
    /// Panics when the language has no table (the RED state of S0a: the relation is missing).
    pub(crate) fn new(path: &str, source: &str, language: Language) -> Self {
        let parsed = crate::ast::ParsedFile::parse(path, source, language).expect("parses");
        let feeds = parsed
            .value_feeds()
            .unwrap_or_else(|| panic!("no FEEDS relation for {language:?}: the table is missing"));
        Self { parsed, feeds }
    }

    fn text(&self, span: &std::ops::Range<usize>) -> &str {
        &self.parsed.source[span.clone()]
    }

    /// The `nth` name token spelled `name` on `line`.
    pub(crate) fn token(&self, name: &str, line: usize, nth: usize) -> std::ops::Range<usize> {
        self.feeds
            .tokens_on_line(line)
            .iter()
            .filter(|t| self.text(t) == name)
            .nth(nth)
            .cloned()
            .unwrap_or_else(|| panic!("no token `{name}` #{nth} on line {line}"))
    }

    /// The first (site, target) on `line` whose base is spelled `name`.
    pub(crate) fn target(&self, name: &str, line: usize) -> (u32, u32) {
        self.feeds
            .targets_on_line(line)
            .iter()
            .copied()
            .find(|&(s, t)| {
                let target = &self.feeds.sites[s as usize].targets[t as usize];
                target.base.as_ref().is_some_and(|b| self.text(b) == name)
            })
            .unwrap_or_else(|| panic!("no site target `{name}` on line {line}"))
    }

    pub(crate) fn verdict_nth(
        &self,
        read: &str,
        read_line: usize,
        nth: usize,
        target: &str,
        target_line: usize,
    ) -> super::FeedVerdict {
        let (s, t) = self.target(target, target_line);
        self.feeds.verdict(s, t, &self.token(read, read_line, nth))
    }

    pub(crate) fn verdict(
        &self,
        read: &str,
        read_line: usize,
        target: &str,
        target_line: usize,
    ) -> super::FeedVerdict {
        self.verdict_nth(read, read_line, 0, target, target_line)
    }

    /// Whether the first token `read` on `read_line` is recorded as a direct callee in the site of
    /// `target`.
    pub(crate) fn callee(
        &self,
        read: &str,
        read_line: usize,
        target: &str,
        target_line: usize,
    ) -> bool {
        let (s, _) = self.target(target, target_line);
        let tok = self.token(read, read_line, 0);
        self.feeds.sites[s as usize]
            .groups
            .iter()
            .flatten()
            .any(|r| r.span == tok && r.callee_name)
    }

    /// No site has a target starting on any of `lines`.
    pub(crate) fn no_target_on(&self, lines: std::ops::RangeInclusive<usize>) -> bool {
        lines
            .into_iter()
            .all(|l| self.feeds.targets_on_line(l).is_empty())
    }

    /// The target `name` on `line` belongs to a site without a value.
    pub(crate) fn no_value(&self, name: &str, line: usize) -> bool {
        let (s, t) = self.target(name, line);
        self.feeds.sites[s as usize].targets[t as usize]
            .group
            .is_none()
    }
}
