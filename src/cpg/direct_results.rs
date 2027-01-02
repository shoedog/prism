//! Byte-identified direct call results for the additive return-flow walk.
use super::build::python_constructor_arguments::{
    formal_def,
    signature::{Actuals, Signature},
};
use super::go_returns::source_call;
use super::python_keyword_arguments::rebindings::Rebindings;
use super::trace_cuts::CrossingSite;
use super::trace_frames::Frame;
use super::var_index::{VarIndex, VarKeyRef};
use super::walk_proofs::{
    formals::formals,
    python_binding::{keyword_names::lexical_scope, KeywordReceiver},
    syntax,
};
use super::{CpgEdge, CpgNode, Relation, VarAccess};
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind};
use petgraph::graph::{DiGraph, NodeIndex};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct DirectResults {
    /// Each returned operand names its producer's first registered operand.
    pub(super) outputs: BTreeMap<usize, usize>,
    destinations: BTreeMap<usize, Vec<usize>>,
    pub(super) results: BTreeMap<usize, DirectResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct DirectResult {
    pub(super) ascent: Frame,
    pub(super) descent: Frame,
    pub(super) formal: usize,
}

impl DirectResults {
    pub(crate) fn contains(&self, node: NodeIndex) -> bool {
        self.results.contains_key(&node.index())
    }

    pub(super) fn targets(
        &self,
        from: NodeIndex,
    ) -> impl Iterator<Item = (NodeIndex, Relation)> + '_ {
        self.outputs
            .get(&from.index())
            .and_then(|producer| self.destinations.get(producer))
            .into_iter()
            .flatten()
            .map(|&to| (NodeIndex::new(to), Relation::ReturnFlow))
            .chain(
                self.results
                    .get(&from.index())
                    .map(|result| (NodeIndex::new(result.formal), Relation::CallDescent)),
            )
    }

    pub(super) fn crossing(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        relation: Relation,
    ) -> Option<&Frame> {
        match relation {
            Relation::ReturnFlow => self.results.get(&to.index()).map(|r| &r.ascent),
            Relation::CallDescent => self.results.get(&from.index()).map(|r| &r.descent),
            _ => None,
        }
    }
}

fn peel(mut value: Node<'_>) -> Node<'_> {
    while value.kind() == "parenthesized_expression" {
        let children = syntax::children(value);
        let [child] = children.as_slice() else { break };
        value = *child;
    }
    value
}

fn has_spread(args: &[Node<'_>]) -> bool {
    args.iter().any(|arg| {
        matches!(
            arg.kind(),
            "spread_element" | "list_splat" | "dictionary_splat" | "variadic_argument"
        )
    })
}

fn first_terminal(function: Node<'_>, language: Language) -> Option<usize> {
    crate::languages::go::statements::children(function.child_by_field_name("body")?, language)
        .find(|statement| {
            matches!(
                statement.kind(),
                "return_statement" | "throw_statement" | "raise_statement"
            )
        })
        .map(|statement| statement.end_byte())
}

fn physical_target<'a>(
    cg: &'a CallGraph,
    site: &CallSite,
    caller: &ParsedFile,
) -> Option<&'a FunctionId> {
    let pool = cg.resolve_call_site_binding(site).resolved;
    let [callee] = pool.as_slice() else {
        return None;
    };
    if site.receiver_local_type_shadowed
        || callee.confidence != ResolutionConfidence::Exact
        || matches!(
            callee.kind,
            ResolutionKind::R6SingleOwner | ResolutionKind::InterfaceDispatch
        )
        || (caller.language.is_js_family()
            && callee.target.file != site.caller.file
            && (callee.kind == ResolutionKind::FreeSingle
                || (callee.kind == ResolutionKind::ImportQualified
                    && !cg.js_ts_namespace_export_matches(site, callee.target))))
    {
        return None;
    }
    Some(callee.target)
}

fn synchronous(function: Node<'_>, language: Language) -> bool {
    if function.has_error()
        || function.child_by_field_name("body").is_none()
        || matches!(
            function.kind(),
            "generator_function" | "generator_function_declaration"
        )
    {
        return false;
    }
    let mut cursor = function.walk();
    if function
        .children(&mut cursor)
        .any(|child| matches!(child.kind(), "async" | "*"))
    {
        return false;
    }
    if language == Language::Python {
        let mut scan = syntax::children(function);
        while let Some(node) = scan.pop() {
            match node.kind() {
                "yield" => return false,
                "function_definition" | "decorated_definition" | "lambda" | "class_definition" => {}
                _ => scan.extend(syntax::children(node)),
            }
        }
    }
    true
}

fn single_go_result(function: Node<'_>) -> bool {
    function
        .child_by_field_name("result")
        .is_some_and(|result| {
            if result.kind() != "parameter_list" {
                return true;
            }
            let parts = syntax::children(result);
            let [part] = parts.as_slice() else {
                return false;
            };
            let mut cursor = part.walk();
            part.children_by_field_name("name", &mut cursor).count() <= 1
        })
}

fn returned_uses(
    parsed: &ParsedFile,
    function: Node<'_>,
    target: &FunctionId,
    lookup: &VarIndex,
    graph: &DiGraph<CpgNode, CpgEdge>,
    hidden: &BTreeSet<NodeIndex>,
) -> Vec<NodeIndex> {
    if parsed.language == Language::Go && !single_go_result(function) {
        return Vec::new();
    }
    let terminal = first_terminal(function, parsed.language);
    parsed
        .return_value_nodes(&function)
        .iter()
        .filter_map(|ret| {
            if terminal.is_some_and(|end| end <= ret.start_byte) {
                return None;
            }
            let [value] = ret.values.as_slice() else {
                return None;
            };
            let operand = peel(syntax::at(parsed, (value.start_byte, value.end_byte))?);
            if operand.kind() != "identifier" {
                return None;
            }
            let path = AccessPath::simple(parsed.node_text(&operand));
            lookup
                .get_ref(
                    graph,
                    VarKeyRef {
                        file: &target.file,
                        function: &target.name,
                        function_start_line: target.start_line,
                        line: operand.start_position().row + 1,
                        path: &path,
                        access: VarAccess::Use,
                    },
                )
                .filter(|from| {
                    !hidden.contains(from)
                        && matches!(graph[*from],
            CpgNode::Variable {start_byte, end_byte, ..}
                if (start_byte, end_byte) == syntax::span(operand))
                })
        })
        .collect()
}

fn site_frame(site: &CallSite, callee: &FunctionId, slot: usize) -> Frame {
    Frame {
        caller: site.caller.clone(),
        callee: callee.clone(),
        site: CrossingSite {
            start_byte: site.start_byte,
            end_byte: site.end_byte,
            slot: Some(slot),
        },
    }
}

pub(super) fn collect(
    cg: &CallGraph,
    files: &BTreeMap<String, ParsedFile>,
    lookup: &VarIndex,
    hidden: &BTreeSet<NodeIndex>,
    graph: &mut DiGraph<CpgNode, CpgEdge>,
) -> DirectResults {
    let mut bindings = DirectResults::default();
    let mut declarations = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut rebindings = Rebindings::new(cg, files);
    let mut go_locals = BTreeMap::new();
    let mut terminals = BTreeMap::new();
    for (owner, sites) in &cg.calls {
        let Some(caller) = files.get(&owner.file) else {
            continue;
        };
        if !caller.language.is_js_family()
            && !matches!(caller.language, Language::Python | Language::Go)
        {
            continue;
        }
        let mut by_span = BTreeMap::new();
        for site in sites
            .iter()
            .filter(|site| site.origin == crate::call_graph::CallSiteOrigin::Source)
        {
            by_span
                .entry((site.start_byte, site.end_byte))
                .and_modify(|entry| *entry = None)
                .or_insert(Some(site));
        }
        for &outer in by_span.values().flatten() {
            let Some(call) = source_call(caller, outer) else {
                continue;
            };
            let executing = syntax::owner(call.parent());
            if executing.is_some_and(|function| {
                !syntax::owned_by(
                    caller,
                    executing,
                    &(owner.file.clone(), owner.name.clone(), owner.start_line),
                ) || terminals
                    .entry((&owner.file, function.id()))
                    .or_insert_with(|| first_terminal(function, caller.language))
                    .is_some_and(|end| end <= call.start_byte())
                    || !function
                        .child_by_field_name("body")
                        .is_some_and(|body| syntax::covers(body, syntax::span(call)))
            }) {
                continue;
            }
            let args = syntax::args(call);
            if has_spread(&args) {
                continue;
            }
            let actual_results = args
                .iter()
                .enumerate()
                .filter_map(|(slot, arg)| {
                    by_span
                        .get(&syntax::span(peel(*arg)))?
                        .map(|inner| (slot, inner))
                })
                .collect::<Vec<_>>();
            if actual_results.is_empty() {
                continue;
            }
            let mut target_at = |site: &CallSite| {
                if caller.language == Language::Go
                    && site.qualifier.is_none()
                    && syntax::ancestors(executing)
                        .filter(|node| {
                            matches!(
                                node.kind(),
                                "function_declaration" | "method_declaration" | "func_literal"
                            )
                        })
                        .any(|node| {
                            go_locals
                                .entry((&owner.file, node.id()))
                                .or_insert_with(|| caller.function_local_value_bindings(&node))
                                .as_ref()
                                .is_none_or(|names| names.contains(&site.callee_name))
                        })
                {
                    return None;
                }
                physical_target(cg, site, caller)
            };
            let ctor = cg.python_constructors.link(outer);
            let Some(consumer) = ctor.map(|link| &link.target).or_else(|| target_at(outer)) else {
                continue;
            };
            let mut declaration = |target: &FunctionId| {
                *declarations.entry(target.clone()).or_insert_with(|| {
                    let parsed = files.get(&target.file)?;
                    let function = parsed.unwrap_decorated(
                        super::build::callee_params::locate_function(parsed, target)?,
                    );
                    (parsed.language == caller.language
                        || (parsed.language.is_js_family() && caller.language.is_js_family()))
                    .then_some(())?;
                    synchronous(function, parsed.language).then_some((parsed, function))
                })
            };
            let Some((consumer_file, function)) = declaration(consumer) else {
                continue;
            };
            let formals = if caller.language == Language::Python {
                let Some(actuals) = Actuals::at_call(caller, call) else {
                    continue;
                };
                let Some(signature) = Signature::read(consumer_file, function) else {
                    continue;
                };
                let Some(receiver) = python_offset(
                    cg,
                    &mut rebindings,
                    caller,
                    outer,
                    call,
                    consumer_file,
                    consumer,
                    function,
                    ctor.map(|link| link.called_class()),
                ) else {
                    continue;
                };
                if !signature.accepts(&actuals, receiver) {
                    continue;
                }
                signature
                    .fixed
                    .iter()
                    .skip(receiver)
                    .map(|formal| Some(formal.name))
                    .collect()
            } else {
                formals(function)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|formal| {
                        formal
                            .binding
                            .filter(|node| !formal.rest && node.kind() == "identifier")
                    })
                    .collect::<Vec<_>>()
            };
            let mut param_names = BTreeSet::new();
            if formals
                .iter()
                .flatten()
                .any(|formal| !param_names.insert(consumer_file.node_text(formal)))
            {
                continue;
            }
            for (slot, inner) in actual_results {
                let Some(formal) = formals
                    .get(slot)
                    .copied()
                    .flatten()
                    // A Go formal read only through fields takes no call result (#1259).
                    .filter(|formal| !consumer_file.go_field_only_at(formal.byte_range()))
                    .and_then(|formal| formal_def(consumer_file, consumer, formal, lookup, graph))
                    .filter(|formal| !hidden.contains(formal))
                else {
                    continue;
                };
                let Some(inner_call) = source_call(caller, inner).filter(|call| {
                    call.kind() != "new_expression" && !has_spread(&syntax::args(*call))
                }) else {
                    continue;
                };
                let Some(producer) = target_at(inner).filter(|_| {
                    cg.python_constructors.target(inner).is_none()
                        && cg.js_ts_super_constructor_target(inner).is_none()
                }) else {
                    continue;
                };
                let Some((producer_file, function)) = declaration(producer) else {
                    continue;
                };
                if producer_file.language == Language::Python {
                    let Some(receiver) = python_offset(
                        cg,
                        &mut rebindings,
                        caller,
                        inner,
                        inner_call,
                        producer_file,
                        producer,
                        function,
                        None,
                    ) else {
                        continue;
                    };
                    let Some(actuals) = Actuals::at_call(caller, inner_call) else {
                        continue;
                    };
                    if Signature::read(producer_file, function)
                        .is_none_or(|signature| !signature.accepts(&actuals, receiver))
                    {
                        continue;
                    }
                }
                let leaves = returns.entry(producer).or_insert_with(|| {
                    returned_uses(producer_file, function, producer, lookup, graph, hidden)
                });
                if leaves.is_empty() {
                    continue;
                }
                let occurrence = graph.add_node(CpgNode::ReturnValue {
                    file: owner.file.clone(),
                    function: owner.name.clone(),
                    function_start_line: owner.start_line,
                    line: inner.line,
                    return_start_byte: inner.start_byte,
                    return_end_byte: inner.end_byte,
                    child_slot: 0,
                    start_byte: inner.start_byte,
                    end_byte: inner.end_byte,
                });
                bindings.results.insert(
                    occurrence.index(),
                    DirectResult {
                        ascent: site_frame(inner, producer, 0),
                        descent: site_frame(outer, consumer, slot),
                        formal: formal.index(),
                    },
                );
                bindings
                    .destinations
                    .entry(leaves[0].index())
                    .or_insert_with(|| {
                        bindings
                            .outputs
                            .extend(leaves.iter().map(|leaf| (leaf.index(), leaves[0].index())));
                        Vec::new()
                    })
                    .push(occurrence.index());
            }
        }
    }
    bindings
}

#[allow(clippy::too_many_arguments)]
fn python_offset<'a>(
    cg: &CallGraph,
    rebindings: &mut Rebindings<'a>,
    caller: &'a ParsedFile,
    site: &'a CallSite,
    call: Node<'a>,
    target_file: &'a ParsedFile,
    target: &'a FunctionId,
    function: Node<'a>,
    called_class: Option<(&'a str, &'a str)>,
) -> Option<usize> {
    if let Some(receiver) = cg.python_class_method_offset(site, target) {
        return Some(receiver);
    }
    let scope = lexical_scope(function);
    let binding_file = called_class.map_or(target_file.path.as_str(), |(file, _)| file);
    if caller.path != binding_file {
        let local = site
            .qualifier
            .as_deref()
            .and_then(|path| path.split('.').next())
            .unwrap_or_else(|| site.effective_source_callee_name());
        if rebindings
            .names(caller)
            .scope_names(caller.tree.root_node(), local)
            .any(|node| !matches!(node.kind(), "import_statement" | "import_from_statement"))
        {
            return None;
        }
    }
    if rebindings.declaration_rebound(target_file, function) {
        return None;
    }
    if let Some(class) = called_class {
        return (!rebindings.declaration_rebound(target_file, scope)
            && !rebindings.import_rebound(site, class))
        .then_some(1);
    }
    if scope.kind() == "class_definition" {
        if rebindings.attribute_rebound(target_file, target_file, scope, &target.name)
            || rebindings.attribute_rebound(caller, target_file, scope, &target.name)
        {
            return None;
        }
    } else if rebindings.import_rebound(site, (&target.file, &target.name)) {
        return None;
    }
    KeywordReceiver::read(target_file, function, Some(rebindings.names(target_file)))?.offset(
        caller,
        call,
        target_file,
        function,
    )
}
