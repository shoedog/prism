//! Select the callee of a physical entry and preserve paths through shared storage.

use std::io::Write;

use petgraph::graph::NodeIndex;

use super::{CodePropertyGraph, CrossingSite, Frame, Hop};
use crate::call_graph::{CallSite, FunctionId};
use crate::cpg::go_returns::{ordinary_return_target, GoVariant};
use crate::cpg::{CpgNode, VarAccess};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolvedCallee};

#[derive(Clone, Debug)]
pub(in crate::cpg) struct EntryFrame {
    pub(super) frame: Frame,
    pub(super) check_storage: bool,
}

impl EntryFrame {
    pub(super) fn ordinary(frame: Frame) -> Self {
        Self {
            frame,
            check_storage: false,
        }
    }
}

fn same_owner(target: &FunctionId, owner: Option<(&str, &str, usize)>) -> bool {
    owner
        == Some((
            target.file.as_str(),
            target.name.as_str(),
            target.start_line,
        ))
}

pub(super) fn entry_frame(
    cpg: &CodePropertyGraph,
    site: &CallSite,
    to: NodeIndex,
    variant: Option<&GoVariant>,
) -> Option<EntryFrame> {
    let mut outcome = cpg.call_graph.resolve_call_site_binding(site);
    // Test the whole binding pool before projecting it to one selected Go target.
    if !all_exact(&outcome.resolved) {
        return None;
    }
    if let Some(variant) = variant {
        outcome
            .resolved
            .retain(|entry| entry.target == &variant.kept);
    }
    let owner = cpg.node_owner(to);
    let ordinary = ordinary_return_target(&outcome);
    let callee = if let [single] = outcome.resolved.as_slice() {
        (outcome.preserved_return_target != Some(single.target) || same_owner(single.target, owner))
            .then_some(single)?
    } else {
        let mut matches = outcome
            .resolved
            .iter()
            .filter(|entry| same_owner(entry.target, owner));
        let callee = matches.next()?;
        if matches.any(|entry| entry.target != callee.target) {
            return None;
        }
        callee
    };
    let frame = Frame {
        caller: site.caller.clone(),
        site: CrossingSite {
            start_byte: site.start_byte,
            end_byte: site.end_byte,
            slot: None,
        },
        callee: callee.target.clone(),
    };
    // Previously framed singleton, preserved Go and projected Go entries keep their rule.
    let check_storage = ordinary.is_none_or(|entry| entry.target != callee.target);
    Some(EntryFrame {
        frame,
        check_storage,
    })
}

fn all_exact(targets: &[ResolvedCallee<'_>]) -> bool {
    targets
        .iter()
        .all(|entry| entry.confidence == ResolutionConfidence::Exact)
}

/// Count each admitted storage hop that clears a frame, including in continuation walks.
pub(super) fn log_storage_clear(hop: &Hop<'_>) {
    if CodePropertyGraph::walk_proof_frame_diagnostics() {
        let _ = writeln!(
            std::io::stderr().lock(),
            "taint-walk-frames-storage cleared=1 projected={}",
            hop.go_variant.is_some()
        );
    }
}

/// A represented path through persistent storage may resume in a different activation. The
/// CPG's static owner alone cannot distinguish those activations. Keep the data-flow hop and
/// forget the new frame unless this is a plain declaration in the executing Go body. Treat
/// all other writes conservatively, including dereferences, fields, captures and bare reassignments.
pub(super) fn may_write_shared_storage(hop: &Hop<'_>) -> bool {
    let CpgNode::Variable {
        path,
        file,
        function_start_line,
        start_byte,
        end_byte,
        access: VarAccess::Def,
        ..
    } = hop.cpg.node(hop.to)
    else {
        return false;
    };
    if !path.fields.is_empty() {
        return true;
    }
    let local_go_declaration = || {
        let parsed = hop
            .view?
            .ledger_file(file)
            .filter(|parsed| parsed.language == Language::Go)?;
        let name = parsed
            .tree
            .root_node()
            .descendant_for_byte_range(*start_byte, *end_byte)?;
        if name.kind() != "identifier"
            || name.byte_range() != (*start_byte..*end_byte)
            || parsed.node_text(&name) != path.base
        {
            return None;
        }
        let parent = name.parent()?;
        let declares = match parent.kind() {
            "var_spec" => parent
                .children_by_field_name("name", &mut parent.walk())
                .any(|n| n == name),
            "expression_list" => parent.parent().is_some_and(|declaration| {
                declaration.kind() == "short_var_declaration"
                    && declaration.child_by_field_name("left") == Some(parent)
            }),
            _ => false,
        };
        let owner = std::iter::successors(Some(parent), |node| node.parent()).find(|node| {
            matches!(
                node.kind(),
                "function_declaration" | "method_declaration" | "func_literal"
            )
        })?;
        (declares
            && owner.kind() != "func_literal"
            && owner.start_position().row + 1 == *function_start_line)
            .then_some(())
    };
    local_go_declaration().is_none()
}
