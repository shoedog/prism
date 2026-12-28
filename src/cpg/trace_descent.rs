//! Descent and ascent gates of the taint trace walker: which cross-function hops are crossed.

use std::collections::{BTreeMap, HashMap};

use crate::call_graph::{CallSite, FunctionId};
use crate::resolution::ResolutionConfidence;
use petgraph::graph::NodeIndex;

use super::trace::Relation;
use super::trace_cuts::byte_span;
use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, FlowDoubt, VarAccess};
use petgraph::visit::EdgeRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LossReason {
    SelfParam,
    SelfReturn,
    ReturnNotEnteredSite,
    DepthCap,
    TargetNotBinding,
    NoMatchingSite,
    AmbiguousSite,
    NotExact,
    UnprovenSlot,
    PolicyCeiling,
    UnprovenReturnInput,
    ShortcutSuppressed,
    CfgPruned,
    Unmodelled,
    NoGraphEdge,
    ReviewNoReturnFlow,
    ReviewNoRecoveredDefUse,
    ReviewCfgFilter,
    ReviewContextPolicy,
    SanitizerModel,
    OperandGranularity,
    UncertifiedFlow,
    MatcherAdmission,
}

impl std::fmt::Display for LossReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::SelfParam => "self_param",
            Self::SelfReturn => "self_return",
            Self::ReturnNotEnteredSite => "return_not_entered_site",
            Self::DepthCap => "depth_cap",
            Self::TargetNotBinding => "target_not_binding",
            Self::NoMatchingSite => "no_matching_site",
            Self::AmbiguousSite => "ambiguous_site",
            Self::NotExact => "not_exact",
            Self::UnprovenSlot => "unproven_slot",
            Self::PolicyCeiling => "policy_ceiling",
            Self::UnprovenReturnInput => "unproven_return_input",
            Self::ShortcutSuppressed => "shortcut_suppressed",
            Self::CfgPruned => "cfg_pruned",
            Self::Unmodelled => "unmodelled",
            Self::NoGraphEdge => "no_graph_edge",
            Self::ReviewNoReturnFlow => "review_no_return_flow",
            Self::ReviewNoRecoveredDefUse => "review_no_recovered_def_use",
            Self::ReviewCfgFilter => "review_cfg_filter",
            Self::ReviewContextPolicy => "review_context_policy",
            Self::SanitizerModel => "sanitizer_model",
            Self::OperandGranularity => "operand_granularity",
            Self::UncertifiedFlow => "uncertified_flow",
            Self::MatcherAdmission => "matcher_admission",
        })
    }
}

pub(super) type DescentGateKey = (
    String,    // caller file
    String,    // caller function
    usize,     // caller function start line
    usize,     // source occurrence line
    usize,     // source occurrence start byte
    usize,     // source occurrence end byte
    String,    // callee name
    String,    // target function file
    usize,     // target function start line
    NodeIndex, // target binding
);

/// What the descent gate has answered in one trace.
#[derive(Default)]
pub(super) struct DescentGates {
    pub(super) hops: BTreeMap<DescentGateKey, Result<(), LossReason>>,
    /// The certain targets of a call, by the address of its record in the graph of the trace: a
    /// call on an interface has a hop into each target, and each one asks about the same call.
    pub(super) targets: HashMap<*const CallSite, Vec<FunctionId>>,
}

pub(super) fn edge_own_not_exact(label: Option<FlowConfidence>) -> bool {
    match label {
        Some(FlowConfidence::Exact)
        | Some(FlowConfidence::NameOnly(
            FlowDoubt::Killed { .. }
            | FlowDoubt::SameLine
            | FlowDoubt::CfgIncomplete
            | FlowDoubt::AliasUnstable,
        )) => false,
        Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly | FlowDoubt::BuiltinCallback))
        | None => true,
    }
}

impl CodePropertyGraph {
    /// Is `to` a parameter binding reached by an arg→param call edge from `from`?
    ///
    /// Parameter defs and one-line body locals can share the function start line. Statement nodes are
    /// also line-deduped, so byte/statement heuristics misclassify locals in minified multi-function
    /// lines. The boundary we need to preserve is narrower and edge-sensitive: a recursive/self call
    /// whose DataFlow edge lands on the callee parameter. If call resolution misses that self-call,
    /// this stays intra-function and fails open rather than manufacturing a false `NotReached`.
    pub(super) fn is_parameter_binding_from(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        rel: Relation,
    ) -> bool {
        if rel != Relation::DataFlow {
            return false;
        }
        if self.constructor_argument(from, to).is_some() || self.is_later_argument_read(from) {
            return true;
        }
        let CpgNode::Variable {
            access: VarAccess::Def,
            function: callee_name,
            ..
        } = &self.graph[to]
        else {
            return false;
        };
        // Here the line counts too: a JSX prop is filed at the first read of its name on the line,
        // which can stand before the element (`next && <Node current={next} />`).
        let line = self.graph[from].line();
        self.own_calls(callee_name, from)
            .any(|site| site.line == line || holds(site, byte_span(&self.graph[from])))
    }

    /// The calls of `from`'s owner that write the name `callee`; none for a `from` that is no
    /// variable.
    fn own_calls<'a>(
        &'a self,
        callee: &str,
        from: NodeIndex,
    ) -> impl Iterator<Item = &'a CallSite> {
        let owner = self
            .node_owner(from)
            .filter(|_| matches!(self.graph[from], CpgNode::Variable { .. }));
        self.call_graph
            .callers
            .get(callee)
            .into_iter()
            .flatten()
            .filter(move |site| {
                let caller = &site.caller;
                owner
                    == Some((
                        caller.file.as_str(),
                        caller.name.as_str(),
                        caller.start_line,
                    ))
            })
    }

    /// Is `from -> to` a Use bound straight to a Use of the same owner by one of that owner's
    /// own recursive calls (the producer connects an actual of `f({a: x})` to the reads of
    /// `p.a` in `f`)? Such a hop has no formal Def to enter, so the ordinary crossing test
    /// misses it, yet it is the self-call descent the walk refuses as `self_param`.
    pub(super) fn is_recursive_use_binding(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        rel: Relation,
    ) -> bool {
        if rel != Relation::DataFlow {
            return false;
        }
        let (
            CpgNode::Variable {
                access: VarAccess::Use,
                file,
                function,
                function_start_line,
                start_byte,
                end_byte,
                ..
            },
            CpgNode::Variable {
                access: VarAccess::Use,
                file: to_file,
                function: to_function,
                function_start_line: to_start,
                ..
            },
        ) = (&self.graph[from], &self.graph[to])
        else {
            return false;
        };
        if (file, function, function_start_line) != (to_file, to_function, to_start) {
            return false;
        }
        // The call-graph route: a site of the owner's own name holds the actual. A renamed
        // call (`const again = f; again({a: x})`) is filed under another name, so the graph's
        // own pairing is read as well.
        self.call_graph.callers.get(function).is_some_and(|sites| {
            sites.iter().any(|site| {
                site.caller.file == *file
                    && site.caller.name == *function
                    && site.caller.start_line == *function_start_line
                    && site.start_byte <= *start_byte
                    && *end_byte <= site.end_byte
            })
        }) || self.reads_own_formal(to)
    }

    /// Is `use_node` a read of a formal of its own owner: a DataFlow edge from a Def of the
    /// same path base on the owner's first line (where the producer puts every formal's Def)?
    /// A Use-to-Use edge into such a read is the producer's actual-to-formal binding of a call
    /// to the owner itself, whatever the site is spelled as. An ordinary local Def to Use edge
    /// never reaches here (the source of the hop is a Use).
    fn reads_own_formal(&self, use_node: NodeIndex) -> bool {
        let CpgNode::Variable {
            path,
            file,
            function,
            function_start_line,
            ..
        } = &self.graph[use_node]
        else {
            return false;
        };
        self.graph
            .edges_directed(use_node, petgraph::Direction::Incoming)
            .filter(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
            .any(|edge| {
                matches!(&self.graph[edge.source()], CpgNode::Variable {
                    access: VarAccess::Def,
                    path: def_path,
                    file: def_file,
                    function: def_function,
                    function_start_line: def_start,
                    line,
                    ..
                } if def_path.base == path.base
                    && (def_file, def_function, def_start)
                        == (file, function, function_start_line)
                    && line == function_start_line)
            })
    }

    /// Under Exact, a binding edge's own `call_nameonly` or `builtin_callback`
    /// doubt refuses as `not_exact` before consulting any site proof. Only
    /// existing read-side doubts can proceed to the site check, so the
    /// lane-9 `builtin_callback` doubt is refused when it becomes available.
    ///
    /// The call is the one whose argument the occurrence is ([`Self::binding_site`]):
    /// `no_matching_site` if no call of the name holds it, `ambiguous_site` if the bytes do not
    /// name one. That call must resolve Exactly to the target owner.
    pub(super) fn descend_target(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        binding_label: Option<FlowConfidence>,
        descent_gate_cache: &mut DescentGates,
    ) -> Result<(), LossReason> {
        if edge_own_not_exact(binding_label) {
            return Err(LossReason::NotExact);
        }
        if !self.is_binding_target(to) {
            return Err(LossReason::TargetNotBinding);
        }
        self.descend_site(from, to, descent_gate_cache)
    }

    fn is_binding_target(&self, to: NodeIndex) -> bool {
        matches!(
            self.graph[to],
            CpgNode::Variable {
                access: VarAccess::Def,
                ..
            }
        )
    }

    fn descend_site(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        descent_gate_cache: &mut DescentGates,
    ) -> Result<(), LossReason> {
        if self.constructor_argument(from, to).is_some() {
            return Ok(());
        }
        let CpgNode::Variable {
            file: target_file,
            function: target_fn,
            function_start_line: target_fn_start_line,
            ..
        } = &self.graph[to]
        else {
            return Err(LossReason::TargetNotBinding);
        };

        let CpgNode::Variable {
            file: caller_file,
            function: caller_fn,
            function_start_line: caller_fn_start_line,
            line: source_line,
            start_byte: source_start_byte,
            end_byte: source_end_byte,
            ..
        } = &self.graph[from]
        else {
            return Err(LossReason::TargetNotBinding);
        };

        let cache_key = (
            caller_file.clone(),
            caller_fn.clone(),
            *caller_fn_start_line,
            *source_line,
            *source_start_byte,
            *source_end_byte,
            target_fn.clone(),
            target_file.clone(),
            *target_fn_start_line,
            to,
        );
        if let Some(can_descend) = descent_gate_cache.hops.get(&cache_key) {
            return *can_descend;
        }

        let result = self.binding_site(from, to).and_then(|site| {
            let certain = || {
                let resolved = self.call_graph.resolve_call_site_binding_targets(site);
                resolved
                    .into_iter()
                    .filter(|entry| entry.confidence == ResolutionConfidence::Exact)
                    .map(|entry| entry.target.clone())
                    .collect()
            };
            descent_gate_cache
                .targets
                .entry(std::ptr::from_ref(site))
                .or_insert_with(certain)
                .iter()
                .any(|target| {
                    target.file == *target_file
                        && target.name == *target_fn
                        && target.start_line == *target_fn_start_line
                })
                .then_some(())
                .ok_or(LossReason::NotExact)
        });
        descent_gate_cache.hops.insert(cache_key, result);
        result
    }

    /// The call that binds the argument occurrence `from` to the parameter `to`: of the calls that
    /// write the target's name and hold the occurrence, the innermost one that has it as an
    /// argument. In `total(new) - total(old)` one call holds `old`; in `f(a, f(b))` both hold `b`
    /// and the inner one binds it.
    pub(super) fn binding_site(
        &self,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Result<&CallSite, LossReason> {
        if let Some(binding) = self.constructor_argument(from, to) {
            return Ok(&binding.site);
        }
        if let Some(read) = self.later_read(from) {
            return Ok(&read.site);
        }
        let CpgNode::Variable {
            function: target, ..
        } = &self.graph[to]
        else {
            return Err(LossReason::TargetNotBinding);
        };
        let span = byte_span(&self.graph[from]);
        let holding: Vec<_> = self
            .own_calls(target, from)
            .filter(|site| holds(site, span))
            .collect();
        argument_site(&holding, span)
    }

    pub(super) fn return_flow_ascent(
        &self,
        from: NodeIndex,
        to: NodeIndex,
    ) -> Result<(), LossReason> {
        let owner = self.node_file_fn(from).ok_or(LossReason::NoMatchingSite)?;
        let mut candidate = false;
        for site in self.return_sites(to) {
            let resolved = self.call_graph.resolve_call_site_binding(site);
            let matches_owner = |target: &crate::call_graph::FunctionId| {
                (&target.file, &target.name, target.start_line) == (&owner.0, &owner.1, owner.2)
            };
            if super::go_returns::ordinary_return_target(&resolved)
                .is_some_and(|entry| matches_owner(entry.target))
            {
                return Ok(());
            }
            candidate |= resolved
                .resolved
                .iter()
                .any(|entry| matches_owner(entry.target));
        }
        Err(if candidate {
            LossReason::NotExact
        } else {
            LossReason::NoMatchingSite
        })
    }

    pub(super) fn return_sites(&self, to: NodeIndex) -> impl Iterator<Item = &CallSite> {
        let owner = self.node_file_fn(to);
        self.call_graph
            .calls
            .iter()
            .filter(move |(id, _)| {
                owner.as_ref().is_some_and(|(file, name, start)| {
                    (&id.file, &id.name, id.start_line) == (file, name, *start)
                })
            })
            .flat_map(|(_, sites)| sites)
    }

    pub(super) fn crossing_kind(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        rel: Relation,
        label: Option<FlowConfidence>,
    ) -> Option<super::BoundaryKind> {
        use super::BoundaryKind::*;
        let from_owner = self.node_file_fn(from)?;
        let to_owner = self.node_file_fn(to)?;
        if from_owner != to_owner {
            Some(CrossFunction)
        } else if rel == Relation::ReturnFlow {
            Some(SelfFunctionReturn)
        } else if label == Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly))
            || label == Some(FlowConfidence::NameOnly(FlowDoubt::BuiltinCallback))
            || self.is_parameter_binding_from(from, to, rel)
        {
            Some(SelfFunctionParam)
        } else {
            None
        }
    }

    pub(super) fn crossing_gate(
        &self,
        kind: super::BoundaryKind,
        relation: Relation,
        from: NodeIndex,
        to: NodeIndex,
        label: Option<FlowConfidence>,
        depth: usize,
        cache: &mut DescentGates,
        policy: Option<&super::TaintCrossingPolicy<'_>>,
    ) -> Result<(), LossReason> {
        use super::BoundaryKind::*;
        match kind {
            SelfFunctionParam => return Err(LossReason::SelfParam),
            SelfFunctionReturn => return Err(LossReason::SelfReturn),
            CrossFunction => {}
        }
        if depth >= super::trace::MAX_TAINT_DESCENT_DEPTH {
            return Err(LossReason::DepthCap);
        }
        if relation == Relation::ReturnFlow {
            return self.return_flow_ascent(from, to);
        }
        self.descend_target(from, to, label, cache)?;
        if policy.is_some() && self.admitted_data_flow_label(policy, from, to).is_none() {
            return Err(LossReason::PolicyCeiling);
        }
        Ok(())
    }
}

/// Do the call's bytes hold `span`?
fn holds(site: &CallSite, (start, end): (usize, usize)) -> bool {
    site.start_byte <= start && end <= site.end_byte
}

/// The call of `holding` (one caller's calls that write the target's name and hold the occurrence)
/// whose argument the occurrence is.
fn argument_site<'a>(
    holding: &[&'a CallSite],
    (start, end): (usize, usize),
) -> Result<&'a CallSite, LossReason> {
    match holding {
        [] => Err(LossReason::NoMatchingSite),
        // An empty occurrence is inside a call only strictly before the call's exclusive end
        // (`g(t)` ending at byte 168 does not contain `[168, 168)`).
        [site] if start == site.end_byte => Err(LossReason::NoMatchingSite),
        [site] => Ok(site),
        _ if start == end => Err(LossReason::AmbiguousSite),
        _ => {
            // Calls that hold the same bytes are nested, so the innermost is the shortest. A call
            // that has the occurrence in its receiver (`x` in `x.f(y)`, `(x).f(y)`, `g(x).f(y)`)
            // does not have it as an argument.
            let width = |site: &CallSite| site.end_byte - site.start_byte;
            // A receiver that is one name has no value inside it, and may stand before the bytes of
            // the call: a method call in a Rust macro starts at the method's name.
            let compound =
                |receiver: &&String| receiver.contains(|c: char| !c.is_alphanumeric() && c != '_');
            let receives = |site: &CallSite| {
                let receiver = site.qualifier.as_ref().filter(compound);
                let receiver = receiver.map_or(0, String::len);
                site.start_byte == start || end <= site.start_byte + receiver
            };
            let taking = || holding.iter().filter(|site| !receives(site));
            let least = taking().map(|site| width(site)).min();
            let mut innermost = taking().filter(|site| Some(width(site)) == least);
            match (innermost.next(), innermost.next()) {
                (Some(site), None) => Ok(site),
                _ => Err(LossReason::AmbiguousSite),
            }
        }
    }
}
