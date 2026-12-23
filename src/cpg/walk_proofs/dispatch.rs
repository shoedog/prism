//! Rule (iii), dispatch: the descent's target must belong to the call site's complete resolution
//! pool, and the pool must be one dispatch. A singleton Exact pool suffices. A larger pool
//! passes only when every grade is Exact and every target is proved a member of one Go
//! interface's method set; mixed grades, free or local same-name pools and member pools without
//! that proof refuse `not_exact` (a port of the classifier's `dispatch` and `go_dispatch`; its
//! navigation pool is replaced by the resolver's own).

use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;
use tree_sitter::Node;

use super::formals::formals;
use super::syntax::{actual_sites, call_at, children, field, owner, receiver, selector, span, txt};
use super::{ProofKey, SiteCert, Verdict};
use crate::ast::ParsedFile;
use crate::call_graph::{CallSite, FunctionId};
use crate::cpg::trace_proofs::Rule;
use crate::cpg::{
    CodePropertyGraph, CpgNode, FlowConfidence, LossReason, Relation, SameLineOrderView, VarAccess,
};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolvedCallee};

/// The call the reached actual belongs to, with the target the walk entered: the certificate
/// the dispatch proof (and its cache key) names. `None` when the bytes are not one call's actual.
pub(super) fn certify(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    from: NodeIndex,
    to: NodeIndex,
) -> Option<SiteCert> {
    let (
        CpgNode::Variable {
            file,
            function,
            function_start_line,
            start_byte,
            end_byte,
            access: VarAccess::Use,
            ..
        },
        CpgNode::Variable {
            file: target_file,
            function: target_function,
            function_start_line: target_start,
            access: VarAccess::Def,
            ..
        },
    ) = (cpg.node(from), cpg.node(to))
    else {
        return None;
    };
    let caller = (file.clone(), function.clone(), *function_start_line);
    let actual = (*start_byte, *end_byte);
    let sites = actual_sites(view.ledger_file(file)?, actual, &caller).ok()?;
    let [(call, slot, _)] = sites.as_slice() else {
        return None;
    };
    Some(SiteCert {
        file: file.clone(),
        caller,
        site: span(*call),
        actual,
        slot: *slot,
        target: (target_file.clone(), target_function.clone(), *target_start),
        family: "dispatch",
    })
}

/// The cache key of the dispatch proof of `from -> to`: the certified site, actual, target and
/// slot, never the walk's root, stack or budget.
pub(super) fn cache_key(
    cert: &SiteCert,
    relation: Relation,
    label: Option<FlowConfidence>,
    (from, to): (NodeIndex, NodeIndex),
) -> ProofKey {
    ProofKey::new(
        Rule::Iii,
        relation,
        cert.caller.clone(),
        cert.site,
        cert.actual,
        (from, to),
        cert.target.clone(),
        cert.slot,
        label,
    )
}

fn call_site<'a>(cpg: &'a CodePropertyGraph, cert: &SiteCert) -> Option<&'a CallSite> {
    cpg.call_graph
        .calls
        .iter()
        .filter(|(id, _)| {
            (&id.file, &id.name, id.start_line) == (&cert.caller.0, &cert.caller.1, cert.caller.2)
        })
        .flat_map(|(_, sites)| sites)
        .find(|site| (site.start_byte, site.end_byte) == cert.site)
}

/// The dispatch verdict for the certified site: its complete resolution pool, judged by
/// [`prove_pool`].
pub(in crate::cpg) fn prove_dispatch(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cert: &SiteCert,
) -> Verdict {
    let Some(site) = call_site(cpg, cert) else {
        return Verdict::Unknown("site_unbound");
    };
    let pool = cpg.call_graph.resolve_call_site_binding(site).resolved;
    prove_pool(view, cert, &pool)
}

/// The verdict for a site's resolution pool and the target the walk selected from it.
pub(in crate::cpg) fn prove_pool(
    view: &dyn SameLineOrderView,
    cert: &SiteCert,
    pool: &[ResolvedCallee<'_>],
) -> Verdict {
    let (file, name, line) = &cert.target;
    if pool.is_empty() {
        return Verdict::Unknown("pool_unbound");
    }
    if !pool.iter().any(|entry| {
        (
            &entry.target.file,
            &entry.target.name,
            entry.target.start_line,
        ) == (file, name, *line)
    }) {
        // Same file and name at another line: an identity the graph spells differently.
        return if pool
            .iter()
            .any(|entry| (&entry.target.file, &entry.target.name) == (file, name))
        {
            Verdict::Unknown("target_identity_unbound")
        } else {
            Verdict::Refused(LossReason::NotExact, "target_outside_pool")
        };
    }
    if pool
        .iter()
        .any(|entry| entry.confidence != ResolutionConfidence::Exact)
    {
        return Verdict::Refused(LossReason::NotExact, "nonexact_pool");
    }
    let proved = |family| {
        Verdict::Proved(SiteCert {
            family,
            ..cert.clone()
        })
    };
    if let [only] = pool {
        return proved(if only.kind == ResolutionKind::EmbeddedPromotion {
            "singleton_embedded_promotion"
        } else {
            "singleton_exact"
        });
    }
    let Some(parsed) = view.ledger_file(&cert.file) else {
        return Verdict::Unknown("no_source");
    };
    let Some(call) = call_at(parsed, cert.site) else {
        return Verdict::Unknown("emission_unbound");
    };
    if receiver(call).is_none() {
        return Verdict::Refused(LossReason::NotExact, "multiple_free_or_local");
    }
    if parsed.language == Language::Go
        && pool
            .iter()
            .all(|entry| entry.kind == ResolutionKind::InterfaceDispatch)
        && go_interface_dispatch(parsed, &cert.file, call, pool)
    {
        return proved("go_interface_dispatch");
    }
    Verdict::Refused(LossReason::NotExact, "multiple_member")
}

/// A method's signature: its parameter `(type, variadic)` pairs and result types, as written.
type Signature<'a> = (Vec<(Option<&'a str>, bool)>, Vec<Option<&'a str>>);

fn go_signature<'a>(parsed: &'a ParsedFile, function: Node<'a>) -> Signature<'a> {
    let params = formals(function)
        .unwrap_or_default()
        .iter()
        .map(|formal| (txt(parsed, formal.type_node), formal.rest))
        .collect();
    let results = match field(Some(function), &["result"]) {
        Some(list) if list.kind() == "parameter_list" => children(list)
            .into_iter()
            .flat_map(|part| {
                let mut cursor = part.walk();
                let names = part.children_by_field_name("name", &mut cursor).count();
                std::iter::repeat_n(txt(parsed, field(Some(part), &["type"])), names.max(1))
            })
            .collect(),
        Some(single) => vec![txt(parsed, Some(single))],
        None => Vec::new(),
    };
    (params, results)
}

/// The receiver type text of a Go method declaration (`T`, `*T`).
fn receiver_type<'a>(parsed: &'a ParsedFile, method: Node<'a>) -> Option<&'a str> {
    let declaration = *children(field(Some(method), &["receiver"])?).first()?;
    txt(parsed, field(Some(declaration), &["type"]))
}

/// Every package-level `type_spec` and every `method_declaration` of the file. A type declared
/// inside a function body is never a candidate: a declared function's formal cannot name it, and
/// a function literal's formal can, which is why `go_interface_dispatch` refuses literal callers.
fn declarations(parsed: &ParsedFile) -> (Vec<Node<'_>>, Vec<Node<'_>>) {
    let (mut types, mut methods) = (Vec::new(), Vec::new());
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "type_spec" if is_package_level(node) => types.push(node),
            "method_declaration" => methods.push(node),
            _ => {}
        }
        stack.extend(children(node));
    }
    (types, methods)
}

/// A `type_spec` whose `type_declaration` is a direct child of the source file.
fn is_package_level(spec: Node<'_>) -> bool {
    spec.parent()
        .and_then(|declaration| declaration.parent())
        .is_some_and(|top| top.kind() == "source_file")
}

/// Go: the receiver is a parameter of the caller typed as an interface declared in this file, and
/// every pool target is a method of that name and signature whose declaring receiver type
/// implements every method of the interface (the whole method set, by name and signature).
pub(in crate::cpg) fn go_interface_dispatch(
    parsed: &ParsedFile,
    file: &str,
    call: Node<'_>,
    pool: &[ResolvedCallee<'_>],
) -> bool {
    let (Some(recv), Some(caller)) = (receiver(call), owner(Some(call))) else {
        return false;
    };
    if recv.kind() != "identifier" || caller.kind() == "func_literal" {
        return false;
    }
    let recv_name = txt(parsed, Some(recv));
    let declared: Vec<_> = formals(caller)
        .unwrap_or_default()
        .into_iter()
        .filter(|formal| txt(parsed, formal.binding) == recv_name)
        .collect();
    let [declared] = declared.as_slice() else {
        return false;
    };
    let Some(recv_type) = txt(parsed, declared.type_node) else {
        return false;
    };
    let (types, methods) = declarations(parsed);
    let interfaces: Vec<_> = types
        .into_iter()
        .filter(|spec| txt(parsed, field(Some(*spec), &["name"])) == Some(recv_type))
        .map(|spec| field(Some(spec), &["type"]))
        .collect();
    let [Some(interface)] = interfaces.as_slice() else {
        return false;
    };
    let elems = children(*interface);
    if interface.kind() != "interface_type"
        || elems.is_empty()
        || elems
            .iter()
            .any(|elem| !matches!(elem.kind(), "method_elem" | "method_spec"))
    {
        return false;
    }
    let required: BTreeMap<_, _> = elems
        .iter()
        .map(|elem| {
            (
                txt(parsed, field(Some(*elem), &["name"])),
                go_signature(parsed, *elem),
            )
        })
        .collect();
    let member = txt(parsed, selector(call));
    let Some(wanted) = required.get(&member) else {
        return false;
    };
    pool.iter().all(|entry| {
        let target: &FunctionId = entry.target;
        let mut named = methods.iter().copied().filter(|method| {
            parsed.node_line_range(method) == (target.start_line, target.end_line)
                && txt(parsed, field(Some(*method), &["name"])) == Some(target.name.as_str())
        });
        let (Some(method), None) = (named.next(), named.next()) else {
            return false;
        };
        let Some(declaring) = receiver_type(parsed, method) else {
            return false;
        };
        target.file == file
            && txt(parsed, field(Some(method), &["name"])) == member
            && go_signature(parsed, method) == *wanted
            && required.iter().all(|(name, signature)| {
                methods.iter().any(|spec| {
                    receiver_type(parsed, *spec) == Some(declaring)
                        && txt(parsed, field(Some(*spec), &["name"])) == *name
                        && go_signature(parsed, *spec) == *signature
                })
            })
    })
}
