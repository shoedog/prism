//! Real proofs for the taint walk's crossings (lane 8, I-walk; DESIGN 5.2). A proof reads the
//! call site from the parsed files the walk's view hands out, and answers `Proved`, `Refused`
//! (with the walk's own reason) or `Unknown`. It holds rule (i), the occurrence proof, rule (ii),
//! the emission proof, rule (iii), the dispatch proof, rule (iv), the slot proof (with its
//! element fence), rule (v), the value version proof, the return-flow certificate (which one
//! assigned call a return hop returns into; it feeds the framed walk, not `prove_rule`), and the
//! per-walk cache; the other rules panic by name when asked for (`trace_proofs.rs`).
//!
//! Nothing here runs unless a real rule or compare mode is switched on.

mod destructure;
pub(super) mod dispatch;
mod emission;
mod fence;
pub(super) mod formals;
mod occurrence;
pub(super) mod python_binding;
mod return_flow;
mod returns;
mod slot;
mod spread;
pub(super) mod syntax;
pub(super) mod tripwire;
mod value_role;
mod version;

pub(super) use dispatch::prove_dispatch;
#[cfg(test)]
pub(super) use dispatch::prove_pool;
pub(super) use fence::element_fence;
#[cfg(test)]
pub(super) use fence::read_only;
pub(super) use return_flow::prove_return_flow;
use return_flow::return_flow_certificate;
pub(super) use returns::return_statement_line;
pub(super) use slot::prove_slot;
pub(super) use value_role::prove_return_input;
pub(super) use version::prove_version;
#[cfg(test)]
pub(super) use version::verdict_for_labels;

use std::cell::RefCell;
use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;

use super::trace_proofs::Rule;
use super::{CodePropertyGraph, CpgNode, FlowConfidence, LossReason, Relation, SameLineOrderView};
use syntax::OwnerId;

/// The call site a proof certified: the call node's bytes, the reached actual's bytes and the
/// argument position it occupies, with the owners on both sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SiteCert {
    pub file: String,
    pub caller: OwnerId,
    pub site: (usize, usize),
    pub actual: (usize, usize),
    pub slot: usize,
    pub target: OwnerId,
    pub family: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict {
    Proved(SiteCert),
    /// A value version proved (rule v): it certifies no call site, so it carries only its
    /// family.
    VersionProved(&'static str),
    /// Provably not a hop the walk may take; `&str` names the shape.
    Refused(LossReason, &'static str),
    /// The evidence at hand does not decide.
    Unknown(&'static str),
}

impl Verdict {
    /// `(verdict, reason, family)` as the compare lines print them.
    pub(super) fn describe(&self) -> (&'static str, String, &'static str) {
        match self {
            Self::Proved(cert) => ("proved", "-".into(), cert.family),
            Self::VersionProved(family) => ("proved", "-".into(), family),
            Self::Refused(reason, family) => ("refused", reason.to_string(), family),
            Self::Unknown(family) => ("unknown", "-".into(), family),
        }
    }
}

/// What a verdict depends on. Root, depth, budget and exclusions are never part of it: a proof
/// is a property of the hop, not of the walk that reached it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ProofKey {
    rule: Rule,
    relation: Relation,
    caller: OwnerId,
    site: (usize, usize),
    value: (usize, usize),
    from: NodeIndex,
    to: NodeIndex,
    target: OwnerId,
    slot: usize,
    label: Option<FlowConfidence>,
}

impl ProofKey {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        rule: Rule,
        relation: Relation,
        caller: OwnerId,
        site: (usize, usize),
        value: (usize, usize),
        (from, to): (NodeIndex, NodeIndex),
        target: OwnerId,
        slot: usize,
        label: Option<FlowConfidence>,
    ) -> Self {
        Self {
            rule,
            relation,
            caller,
            site,
            value,
            from,
            to,
            target,
            slot,
            label,
        }
    }

    /// The key of a hop between two variable occurrences. The site is the legacy gate's
    /// candidate when it has exactly one (the proof itself may certify another); the slot is
    /// only known after a proof, so it stays unset here.
    fn of_hop(
        cpg: &CodePropertyGraph,
        rule: Rule,
        relation: Relation,
        label: Option<FlowConfidence>,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Option<Self> {
        let (
            CpgNode::Variable {
                file,
                function,
                function_start_line,
                start_byte,
                end_byte,
                ..
            },
            CpgNode::Variable {
                file: target_file,
                function: target_function,
                function_start_line: target_start,
                ..
            },
        ) = (cpg.node(from), cpg.node(to))
        else {
            return None;
        };
        let site = cpg
            .binding_site(from, to)
            .map_or((usize::MAX, usize::MAX), |site| {
                (site.start_byte, site.end_byte)
            });
        Some(Self::new(
            rule,
            relation,
            (file.clone(), function.clone(), *function_start_line),
            site,
            (*start_byte, *end_byte),
            (from, to),
            (target_file.clone(), target_function.clone(), *target_start),
            usize::MAX,
            label,
        ))
    }
}

type GoReturnCertificate = Result<(SiteCert, Option<String>), &'static str>;

/// Per Go body: whether it stores nothing itself.
pub(super) type Storeless = RefCell<BTreeMap<crate::call_graph::FunctionId, bool>>;

/// Verdicts of one walk entry, shared by every root it walks.
#[derive(Debug, Default)]
pub(super) struct ProofCache {
    go_returns: BTreeMap<(NodeIndex, NodeIndex), GoReturnCertificate>,
    return_targets: return_flow::ReturnTargets,
    // These projection decisions depend on the graph and view, independent of the root.
    pub(super) go_projection: Option<std::rc::Rc<super::go_returns::ProjectionCache>>,
    pub(super) go_neighbors: BTreeMap<
        (NodeIndex, Option<(super::trace_feeds::FeedKind, bool)>),
        Vec<super::trace_feeds::NeighborHop>,
    >,
    pub(super) go_return_frames:
        BTreeMap<(NodeIndex, NodeIndex), Option<super::trace_frames::Frame>>,
    pub(super) go_ascent: BTreeMap<(NodeIndex, NodeIndex), Result<(), LossReason>>,
    /// Whether a Go body one of several targets enters stores nothing itself (#1382).
    pub(super) go_storeless: Storeless,
    verdicts: BTreeMap<ProofKey, Verdict>,
    /// Rule (v) depends on the walk's root, so its verdicts are keyed by it as well.
    versions: BTreeMap<(ProofKey, NodeIndex), Verdict>,
}

impl ProofCache {
    pub(super) fn go_return_certificate(
        &mut self,
        cpg: &CodePropertyGraph,
        view: &dyn SameLineOrderView,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Result<&(SiteCert, Option<String>), &'static str> {
        self.go_returns
            .entry((from, to))
            .or_insert_with(|| {
                return_flow_certificate(cpg, view, from, to, &mut self.return_targets)
            })
            .as_ref()
            .map_err(|reason| *reason)
    }

    #[cfg(test)]
    pub(super) fn contains(&self, key: &ProofKey) -> bool {
        self.verdicts.contains_key(key)
    }

    /// How many hops hold a verdict.
    #[cfg(test)]
    pub(super) fn entries(&self) -> usize {
        self.verdicts.len() + self.versions.len()
    }
}

/// What the walk hands a proof: the parsed-file view (absent for graph-only entries), the
/// hop's edge label and the cache.
pub(super) struct ProofCtx<'a> {
    pub view: Option<&'a dyn SameLineOrderView>,
    pub label: Option<FlowConfidence>,
    /// The walk's parent entry for the hop's `from` under the root being walked.
    pub parent: Option<(NodeIndex, Relation)>,
    pub cache: &'a mut ProofCache,
}

impl ProofCtx<'_> {
    /// The view, when it holds the parsed file of both endpoints.
    pub(super) fn evidence(
        &self,
        cpg: &CodePropertyGraph,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Option<&dyn SameLineOrderView> {
        let view = self.view?;
        [from, to]
            .into_iter()
            .all(|node| view.ledger_file(cpg.node(node).file()).is_some())
            .then_some(view)
    }
}

/// Rule `rule`'s verdict for the crossing `from -> to`, uncached.
pub(super) fn prove_rule(
    rule: Rule,
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
) -> Verdict {
    if let Some(verdict) = constructor_proof(rule, cpg, from, to) {
        return verdict;
    }
    match rule {
        Rule::I => occurrence::prove_occurrence(cpg, view, from, to),
        Rule::Iii => match dispatch::certify(cpg, view, from, to) {
            Some(cert) => prove_dispatch(cpg, view, &cert),
            None => Verdict::Unknown("no_site"),
        },
        Rule::Iv => match occurrence::inspect(cpg, view, from, to) {
            occurrence::Outcome::Site(cert) => prove_slot(cpg, view, &cert, to),
            // Another rule's business (i, ii): this one cannot decide a hop with no site.
            _ => Verdict::Unknown("no_site"),
        },
        Rule::V => panic!("walk proof rule `v` needs the walk's root: use `prove_for_root`"),
        Rule::Ii => match occurrence::inspect(cpg, view, from, to) {
            occurrence::Outcome::Site(cert) => emission::prove_emission(cpg, view, &cert),
            occurrence::Outcome::Multiple => {
                Verdict::Refused(LossReason::AmbiguousSite, "indistinguishable_emissions")
            }
            occurrence::Outcome::Refused(_) => {
                Verdict::Refused(LossReason::NoMatchingSite, "no_compatible_emission")
            }
            occurrence::Outcome::Unknown(family) => Verdict::Unknown(family),
        },
        _ => panic!("walk proof rule `{}` is not implemented", rule.name()),
    }
}

/// [`prove_rule`] through the per-walk cache; `Unknown` when no view holds both files.
pub(super) fn prove(
    rule: Rule,
    cpg: &CodePropertyGraph,
    ctx: &mut ProofCtx<'_>,
    relation: Relation,
    from: NodeIndex,
    to: NodeIndex,
) -> Verdict {
    let Some(view) = ctx.evidence(cpg, from, to) else {
        return Verdict::Unknown("no_view");
    };
    if let Some(verdict) = constructor_proof(rule, cpg, from, to) {
        return verdict;
    }
    if rule == Rule::ReturnInput {
        // Cheap (one return list and a walk up the expression), and not keyed by a variable pair.
        return prove_return_input(cpg, view, from, to);
    }
    if rule == Rule::Iii {
        let Some(cert) = dispatch::certify(cpg, view, from, to) else {
            return Verdict::Unknown("no_site");
        };
        let key = dispatch::cache_key(&cert, relation, ctx.label, (from, to));
        if let Some(verdict) = ctx.cache.verdicts.get(&key) {
            return verdict.clone();
        }
        let verdict = prove_dispatch(cpg, view, &cert);
        ctx.cache.verdicts.insert(key, verdict.clone());
        return verdict;
    }
    let Some(key) = ProofKey::of_hop(cpg, rule, relation, ctx.label, from, to) else {
        return Verdict::Unknown("not_variable");
    };
    if let Some(verdict) = ctx.cache.verdicts.get(&key) {
        return verdict.clone();
    }
    let verdict = prove_rule(rule, cpg, view, from, to);
    ctx.cache.verdicts.insert(key, verdict.clone());
    verdict
}

fn constructor_proof(
    rule: Rule,
    cpg: &CodePropertyGraph,
    from: NodeIndex,
    to: NodeIndex,
) -> Option<Verdict> {
    if !matches!(rule, Rule::I | Rule::Ii | Rule::Iii | Rule::Iv) {
        return None;
    }
    cpg.constructor_certificate(from, to).map(Verdict::Proved)
}

/// [`prove`] for any rule; rule (v) also reads the walk's `root` (and is cached under it).
pub(super) fn prove_for_root(
    rule: Rule,
    cpg: &CodePropertyGraph,
    ctx: &mut ProofCtx<'_>,
    relation: Relation,
    (from, to, root): (NodeIndex, NodeIndex, NodeIndex),
) -> Verdict {
    if rule != Rule::V {
        return prove(rule, cpg, ctx, relation, from, to);
    }
    let Some(key) = ProofKey::of_hop(cpg, rule, relation, ctx.label, from, to) else {
        return Verdict::Unknown("not_variable");
    };
    let key = (key, root);
    if let Some(verdict) = ctx.cache.versions.get(&key) {
        return verdict.clone();
    }
    let verdict = prove_version(cpg, ctx.parent, from, root);
    ctx.cache.versions.insert(key, verdict.clone());
    verdict
}
