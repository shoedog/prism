//! Test-only join of the old detector visits with supplied child evidence (S2-WC).
//!
//! Input contract: valid source, default build, files the admission loop visits. The census is
//! defined by `join` and its helpers and pinned by `tests/census_controls.rs`. `children` are
//! supplied: the S2-W writer receipts or a test stand-in. An adapter decision that does not
//! exist yet is `Decision::Pending`, never a refusal.

use super::old_visits::{Family, Observation, Tag, Visit};
use super::Selection;
use prism::ast::ParsedFile;
use prism::data_flow::VarAccessKind;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Span = (usize, usize);
pub(super) type FindingKey = (String, usize);

/// One admitted finding of one analysis (input, variant, file, line, category).
#[derive(Clone, Debug)]
pub(super) struct Admission {
    pub(super) input: String,
    pub(super) variant: String,
    pub(super) file: String,
    pub(super) line: usize,
    pub(super) category: String,
    pub(super) severity: String,
}

/// A sink of either category: a pre-existing flow is an admitted sink too (#622).
pub(super) fn is_sink(admission: &Admission) -> bool {
    matches!(
        admission.category.as_str(),
        "taint_sink" | "taint_sink_preexisting"
    )
}

/// F's refusal reasons, in F's first-applicable order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Refusal {
    FrameworkSourceFlat,
    WrongSlot,
    UnresolvedBinding,
    CleansedOrSafe,
    UnmodeledRole,
}

impl Refusal {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::FrameworkSourceFlat => "framework_source_flat",
            Self::WrongSlot => "wrong_slot",
            Self::UnresolvedBinding => "unresolved_binding",
            Self::CleansedOrSafe => "cleansed_or_safe",
            Self::UnmodeledRole => "unmodeled_role",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Decision {
    Proved(Vec<(&'static str, bool)>),
    Refused(Refusal),
    Pending,
}

impl Decision {
    pub(super) fn proved(rows: &[Selection]) -> Self {
        Self::Proved(rows.iter().map(|(row, weak)| (row.id(), *weak)).collect())
    }
}

/// The detector family of a parent: what kind of detector was selected. The admission branch
/// that reached it (path, YAML, Flask, Go routes) is a channel of the parent, not its identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum DetectorFamily {
    Flat,
    Configured,
    Wrapper,
    Structured,
}

impl DetectorFamily {
    pub(super) fn of(branch: Family) -> Self {
        match branch {
            Family::Flat => Self::Flat,
            Family::Configured => Self::Configured,
            Family::Wrapper => Self::Wrapper,
            _ => Self::Structured,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Configured => "configured",
            Self::Wrapper => "wrapper",
            Self::Structured => "structured",
        }
    }
}

/// A located detector site: where the old code (or a child) says the parent is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Parent {
    pub(super) file: String,
    pub(super) line: usize,
    pub(super) family: DetectorFamily,
    pub(super) tag: Tag,
    pub(super) span: Span,
}

impl Parent {
    /// The parent a visit selected, at the located `span`.
    pub(super) fn of(visit: &Visit, span: Span) -> Self {
        Self {
            file: visit.file.clone(),
            line: visit.line,
            family: DetectorFamily::of(visit.family),
            tag: visit.tag.clone(),
            span,
        }
    }
}

/// A supplied operand decision. `edge` is (round, path, edge) when a path drove it.
#[derive(Clone, Debug)]
pub(super) struct Child {
    pub(super) parent: Parent,
    /// `None` keys the child by its parent alone (a visit with no located operand).
    pub(super) operand: Option<Span>,
    pub(super) slot: Option<usize>,
    pub(super) decision: Decision,
    pub(super) edge: Option<(usize, usize, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Unmatched {
    pub(super) file: String,
    pub(super) line: usize,
    pub(super) family: Family,
    pub(super) tag: Tag,
    pub(super) raw_visits: usize,
}

/// One common parent and the sorted public ids its proved children select.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Common {
    pub(super) parent: Parent,
    pub(super) ids: Vec<String>,
}

#[derive(Default)]
pub(super) struct Census {
    counts: BTreeMap<String, usize>,
    first: BTreeMap<String, String>,
    unmatched: Vec<Unmatched>,
    rules: BTreeMap<FindingKey, Vec<String>>,
    multi_rd: BTreeSet<FindingKey>,
    common: Vec<Common>,
}

impl Census {
    pub(super) fn count(&self, key: &str) -> usize {
        self.counts.get(key).copied().unwrap_or(0)
    }

    pub(super) fn location(&self, key: &str) -> Option<&str> {
        self.first.get(key).map(String::as_str)
    }

    pub(super) fn unmatched(&self) -> &[Unmatched] {
        &self.unmatched
    }

    /// The final public ids of an admitted key.
    pub(super) fn rules(&self, file: &str, line: usize) -> &[String] {
        self.rules
            .get(&(file.to_string(), line))
            .map_or(&[], Vec::as_slice)
    }

    /// The common parents, each with the sorted ids its own proved children select.
    pub(super) fn common(&self) -> &[Common] {
        &self.common
    }

    pub(super) fn multi_rd_keys(&self) -> &BTreeSet<FindingKey> {
        &self.multi_rd
    }

    pub(super) fn counts(&self) -> &BTreeMap<String, usize> {
        &self.counts
    }

    pub(super) fn locations(&self) -> &BTreeMap<String, String> {
        &self.first
    }
}

impl Census {
    fn bump(&mut self, key: impl Into<String>, by: usize) {
        *self.counts.entry(key.into()).or_default() += by;
    }

    fn bump_at(&mut self, key: &str, file: &str, line: usize) {
        self.bump(key, 1);
        self.first
            .entry(key.to_string())
            .or_insert_with(|| format!("{file}:{line}"));
    }

    /// Fold another input's census in, tagging first locations with `label`.
    pub(super) fn merge(&mut self, label: &str, other: Census) {
        for (key, value) in other.counts {
            self.bump(key, value);
        }
        for (key, value) in other.first {
            self.first
                .entry(key)
                .or_insert_with(|| format!("{label}:{value}"));
        }
        self.unmatched
            .extend(other.unmatched.into_iter().map(|mut u| {
                u.file = format!("{label}:{}", u.file);
                u
            }));
        self.common.extend(other.common.into_iter().map(|mut c| {
            c.parent.file = format!("{label}:{}", c.parent.file);
            c
        }));
        self.multi_rd.extend(
            other
                .multi_rd
                .into_iter()
                .map(|(f, l)| (format!("{label}:{f}"), l)),
        );
        self.rules.extend(
            other
                .rules
                .into_iter()
                .map(|((f, l), v)| ((format!("{label}:{f}"), l), v)),
        );
    }

    /// A deterministic text report: counts, first locations, unmatched groups, bucket keys.
    pub(super) fn render(&self) -> String {
        let mut out = String::new();
        for (key, value) in &self.counts {
            out.push_str(&format!("count\t{key}\t{value}\n"));
        }
        for (key, value) in &self.first {
            out.push_str(&format!("first\t{key}\t{value}\n"));
        }
        for u in &self.unmatched {
            out.push_str(&format!(
                "unmatched\t{}:{}\t{}\t{:?}\t{}\n",
                u.file,
                u.line,
                u.family.name(),
                u.tag,
                u.raw_visits
            ));
        }
        for c in &self.common {
            out.push_str(&format!(
                "common\t{}:{}\t{}\t{:?}\t{}-{}\t{}\n",
                c.parent.file,
                c.parent.line,
                c.parent.family.name(),
                c.parent.tag,
                c.parent.span.0,
                c.parent.span.1,
                c.ids.join(",")
            ));
        }
        for (file, line) in &self.multi_rd {
            out.push_str(&format!("multi_rd_key\t{file}:{line}\n"));
        }
        out
    }
}

/// One merged child: the same parent, operand and prospective slot count once.
struct Merged {
    decision: Decision,
    /// Every edge that contributed to the child with that edge's own decision, in supplied order.
    edges: Vec<((usize, usize, usize), Decision)>,
}

fn merge_decisions(a: Decision, b: Decision) -> Decision {
    match (a, b) {
        (Decision::Proved(mut x), Decision::Proved(y)) => {
            for row in y {
                if !x.contains(&row) {
                    x.push(row);
                }
            }
            Decision::Proved(x)
        }
        (proved @ Decision::Proved(_), _) | (_, proved @ Decision::Proved(_)) => proved,
        (Decision::Pending, _) | (_, Decision::Pending) => Decision::Pending,
        (Decision::Refused(x), Decision::Refused(y)) => Decision::Refused(x.min(y)),
    }
}

/// Join the visits (old) with the supplied children (D) on the admitted population.
pub(super) fn join(
    admitted: &[Admission],
    observation: &Observation,
    children: &[Child],
    files: &BTreeMap<String, ParsedFile>,
) -> Census {
    let mut census = Census::default();
    let mut sinks: BTreeMap<FindingKey, &Admission> = BTreeMap::new();
    let mut seen_keys = BTreeSet::new();
    for a in admitted {
        if seen_keys.insert((a.file.clone(), a.line, a.category.clone())) {
            census.bump(format!("admission.keys.{}", a.category), 1);
        }
        if is_sink(a) {
            sinks.entry((a.file.clone(), a.line)).or_insert(a);
        }
    }

    // Visits: admitted-key denominators; the rest is a separate population.
    let mut parents: BTreeMap<Parent, (usize, BTreeSet<Family>)> = BTreeMap::new();
    let mut groups: BTreeMap<(FindingKey, Family, Tag), usize> = BTreeMap::new();
    let mut unadmitted: BTreeSet<(FindingKey, Family)> = BTreeSet::new();
    let mut visited: BTreeSet<FindingKey> = BTreeSet::new();
    for v in &observation.visits {
        let key = (v.file.clone(), v.line);
        if !sinks.contains_key(&key) {
            census.bump("unadmitted.visits", 1);
            unadmitted.insert((key, v.family));
            continue;
        }
        visited.insert(key.clone());
        census.bump("visits.raw", 1);
        census.bump(format!("visits.raw.{}", v.family.name()), 1);
        // An edge-driven visit with no destination span; line hits and per-path visits have
        // no edge, so they are counted under their own keys.
        let own = match (v.path, v.operand) {
            (Some((_, Some(_))), None) => Some("missing_operand"),
            (None, _) => Some("line_hit"),
            (Some((_, None)), _) => Some("path_no_edge"),
            _ => None,
        };
        if let Some(own) = own {
            census.bump(format!("visits.{own}"), 1);
            if own != "path_no_edge" {
                census.bump(format!("visits.{own}.{}", v.family.name()), 1);
            }
        }
        match v.detector {
            Some(span) => {
                let parent = Parent::of(v, span);
                let entry = parents.entry(parent).or_default();
                entry.0 += 1;
                entry.1.insert(v.family);
            }
            None => {
                census.bump_at("visits.unlocated", &v.file, v.line);
                *groups.entry((key, v.family, v.tag.clone())).or_default() += 1;
            }
        }
    }
    for (file, line) in sinks.keys().filter(|key| !visited.contains(*key)) {
        census.bump_at("admission.sink_keys_without_visit", file, *line);
    }
    for ((file, line), family) in &unadmitted {
        census.bump_at(&format!("unadmitted.keys.{}", family.name()), file, *line);
    }
    for ((key, family, tag), raw_visits) in groups {
        census.bump_at("unmatched.groups", &key.0, key.1);
        census.bump("unmatched.raw_visits", raw_visits);
        census.unmatched.push(Unmatched {
            file: key.0,
            line: key.1,
            family,
            tag,
            raw_visits,
        });
    }
    for (parent, (_, channels)) in &parents {
        census.bump("parents.located", 1);
        census.bump(format!("parents.located.{}", parent.family.name()), 1);
        for channel in channels {
            census.bump(format!("parents.channels.{}", channel.name()), 1);
        }
        if channels.len() > 1 {
            census.bump_at("parents.multi_channel", &parent.file, parent.line);
        }
    }

    // Children: merged by (parent, operand, prospective slot); proved beats pending beats refused.
    type ChildKey = (Parent, Option<Span>, Option<usize>);
    let mut merged: BTreeMap<ChildKey, Merged> = BTreeMap::new();
    for child in children {
        let key = (child.parent.file.clone(), child.parent.line);
        if !sinks.contains_key(&key) {
            census.bump("children.unadmitted", 1);
            continue;
        }
        let id = (child.parent.clone(), child.operand, child.slot);
        match merged.remove(&id) {
            Some(mut prior) => {
                prior
                    .edges
                    .extend(child.edge.map(|e| (e, child.decision.clone())));
                merged.insert(
                    id,
                    Merged {
                        decision: merge_decisions(prior.decision, child.decision.clone()),
                        edges: prior.edges,
                    },
                );
            }
            None => {
                merged.insert(
                    id,
                    Merged {
                        decision: child.decision.clone(),
                        edges: child
                            .edge
                            .map(|e| (e, child.decision.clone()))
                            .into_iter()
                            .collect(),
                    },
                );
            }
        }
    }
    let mut proved_parents: BTreeSet<&Parent> = BTreeSet::new();
    let mut child_parents: BTreeSet<&Parent> = BTreeSet::new();
    let mut by_parent: BTreeMap<&Parent, Vec<&Decision>> = BTreeMap::new();
    let mut contributions: BTreeMap<FindingKey, Vec<(&'static str, bool)>> = BTreeMap::new();
    let mut parent_ids: BTreeMap<&Parent, BTreeSet<&'static str>> = BTreeMap::new();
    for ((parent, _, _), child) in &merged {
        census.bump("children.total", 1);
        child_parents.insert(parent);
        by_parent.entry(parent).or_default().push(&child.decision);
        match &child.decision {
            Decision::Proved(rows) => {
                census.bump("children.proved", 1);
                proved_parents.insert(parent);
                // One child contributes each id once; any strong row of the id wins.
                let mut reduced: BTreeMap<&'static str, bool> = BTreeMap::new();
                for (id, weak) in rows {
                    *reduced.entry(id).or_insert(true) &= *weak;
                }
                parent_ids
                    .entry(parent)
                    .or_default()
                    .extend(reduced.keys().copied());
                contributions
                    .entry((parent.file.clone(), parent.line))
                    .or_default()
                    .extend(reduced);
            }
            Decision::Pending => census.bump("children.pending", 1),
            Decision::Refused(reason) => {
                census.bump("children.refused", 1);
                census.bump_at(
                    &format!("children.refused.{}", reason.name()),
                    &parent.file,
                    parent.line,
                );
            }
        }
    }

    // Parents: old (located visits) against D (parents of proved children).
    let old: BTreeSet<&Parent> = parents.keys().collect();
    census.bump("parents.common", old.intersection(&proved_parents).count());
    for parent in old.intersection(&proved_parents) {
        let ids = parent_ids[*parent]
            .iter()
            .map(|id| id.to_string())
            .collect();
        census.common.push(Common {
            parent: (*parent).clone(),
            ids,
        });
    }
    census.bump("parents.d_only", proved_parents.difference(&old).count());
    census.bump(
        "parents.d_candidate_only",
        child_parents
            .iter()
            .filter(|p| !old.contains(*p) && !proved_parents.contains(*p))
            .count(),
    );
    for parent in old.difference(&proved_parents) {
        let decisions = by_parent.get(*parent).map(Vec::as_slice).unwrap_or(&[]);
        let reason = if decisions.iter().any(|d| matches!(d, Decision::Pending)) {
            "pending"
        } else {
            decisions
                .iter()
                .filter_map(|d| match d {
                    Decision::Refused(reason) => Some(*reason),
                    _ => None,
                })
                .min()
                .map_or("unreached", Refusal::name)
        };
        census.bump_at("parents.old_only", &parent.file, parent.line);
        census.bump_at(
            &format!("parents.old_only.reason.{reason}"),
            &parent.file,
            parent.line,
        );
    }

    publication(&mut census, &sinks, contributions);
    multi_rd(&mut census, &merged, observation, files);
    census
}

/// Publication stages, kept apart: same-id collapses, all-weak overrides, admitted-empty.
fn publication(
    census: &mut Census,
    sinks: &BTreeMap<FindingKey, &Admission>,
    contributions: BTreeMap<FindingKey, Vec<(&'static str, bool)>>,
) {
    for (key, admission) in sinks {
        let rows = contributions.get(key).map_or(&[][..], Vec::as_slice);
        let mut ids: BTreeMap<&str, bool> = BTreeMap::new();
        for (id, weak) in rows {
            let all_weak = ids.entry(id).or_insert(true);
            *all_weak &= *weak;
        }
        census.bump("publication.contributions", rows.len());
        census.bump("publication.ids", ids.len());
        census.bump("publication.collapses", rows.len() - ids.len());
        if ids.is_empty() {
            census.bump_at("publication.admitted_empty", &key.0, key.1);
        }
        for all_weak in ids.values() {
            if *all_weak && admission.severity == "warning" {
                census.bump_at("publication.all_weak_overrides", &key.0, key.1);
            }
        }
        census
            .rules
            .insert(key.clone(), ids.keys().map(|id| id.to_string()).collect());
    }
}

/// What one edge says about the multi-definition bucket.
enum Reach {
    Bucket,
    Unknown,
    No,
}

/// Does `to` locate the sole read of its binding on its line while more than one definition
/// edge of `paths` reaches that same use? Unknown when the read cannot be located.
fn reach(
    to: &prism::data_flow::VarLocation,
    paths: &[prism::data_flow::FlowPath],
    files: &BTreeMap<String, ParsedFile>,
) -> Reach {
    let Some(parsed) = files.get(&to.file) else {
        return Reach::Unknown;
    };
    if to.start_byte >= to.end_byte {
        return Reach::Unknown;
    }
    let name = to.var_name();
    let reads: Vec<_> = parsed
        .identifiers_on_line(to.line)
        .into_iter()
        .filter(|id| parsed.node_text(id) == name)
        .collect();
    let [read] = reads.as_slice() else {
        return if reads.is_empty() {
            Reach::Unknown
        } else {
            Reach::No
        };
    };
    // A field path's destination spans the member expression; its base is the read.
    if !(read.start_byte() < to.end_byte && to.start_byte < read.end_byte()) {
        return Reach::Unknown;
    }
    let definitions: BTreeSet<_> = paths
        .iter()
        .flat_map(|p| &p.edges)
        .filter(|e| {
            e.to.file == to.file
                && e.to.line == to.line
                && (e.to.start_byte, e.to.end_byte) == (to.start_byte, to.end_byte)
                && e.to.var_name() == name
                // A definition of the same variable; other tokens of its line are sources.
                && e.from.var_name() == name
                && e.from.kind == VarAccessKind::Def
        })
        // One definition per line: a line's coalesced spans of the name are one definition.
        .map(|e| (e.from.file.clone(), e.from.line))
        .collect();
    if definitions.len() < 2 {
        Reach::No
    } else {
        Reach::Bucket
    }
}

/// An unproved operand, over every edge that contributed to it, by that edge's own decision:
/// an edge whose decision is unresolved or pending, whose old destination locates the sole read
/// of its binding on its line while more than one definition edge reaches the same use, puts
/// the operand in the bucket (once). Unknown reachability is its own count.
fn multi_rd(
    census: &mut Census,
    merged: &BTreeMap<(Parent, Option<Span>, Option<usize>), Merged>,
    observation: &Observation,
    files: &BTreeMap<String, ParsedFile>,
) {
    for ((parent, _, _), child) in merged {
        if matches!(child.decision, Decision::Proved(_)) {
            continue;
        }
        let mut bucket: Option<&'static str> = None;
        let mut unknown = false;
        for &((round, path, edge), ref decision) in &child.edges {
            let cause = match decision {
                Decision::Refused(Refusal::UnresolvedBinding) => "unresolved_binding",
                Decision::Pending => "pending",
                _ => continue,
            };
            let Some(paths) = observation.rounds.get(round) else {
                continue;
            };
            let Some(to) = paths
                .get(path)
                .and_then(|p| p.edges.get(edge))
                .map(|e| &e.to)
            else {
                continue;
            };
            match reach(to, paths, files) {
                Reach::Bucket => bucket = Some(stronger_cause(bucket, cause)),
                Reach::Unknown => unknown = true,
                Reach::No => {}
            }
        }
        if let Some(cause) = bucket {
            census.bump_at("multi_rd.children", &parent.file, parent.line);
            census.bump(format!("multi_rd.cause.{cause}"), 1);
            if census.multi_rd.insert((parent.file.clone(), parent.line)) {
                census.bump("multi_rd.keys", 1);
            }
        } else if unknown {
            census.bump_at("multi_rd.unknown", &parent.file, parent.line);
        }
    }
}

/// The causes a multiple-definition operand can carry, strongest first. An operand whose edges
/// carry different causes is labelled by the strongest, so the label never depends on receipt
/// order (S2-JS entry gate).
pub(super) const CAUSE_PRECEDENCE: [&str; 2] = ["unresolved_binding", "pending"];

pub(super) fn stronger_cause(held: Option<&'static str>, cause: &'static str) -> &'static str {
    debug_assert!(CAUSE_PRECEDENCE.contains(&cause), "unranked cause {cause}");
    // An unranked cause is the weakest, and ties break on the name, so the label never depends
    // on the order the causes arrive in.
    let key = |c: &'static str| {
        (
            CAUSE_PRECEDENCE
                .iter()
                .position(|p| *p == c)
                .unwrap_or(usize::MAX),
            c,
        )
    };
    match held {
        Some(held) if key(held) <= key(cause) => held,
        _ => cause,
    }
}
