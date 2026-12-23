//! PROTOTYPE of #1133 step 3, off by default (`PRISM_PROTO_PROPERTY_FLOW=edges|fields`): values
//! through Python accessors with an Exact access.
//!
//! `edges`: what a getter returns flows to the read `r.prop`, and the right side of `r.x = v` to
//! the setter's formal. `fields` adds `self.f = v` in any method of the getter's class to the
//! `self.f` a used getter reads: one field of one class stands for every instance.
use super::callee_returns::function_key;
use super::*;
use crate::call_graph::{PropertyAccessKind, PropertyAccessRecord};
use tree_sitter::Node;

type Owner = (String, String, usize);

struct Occurrence {
    node: NodeIndex,
    def: bool,
    start: usize,
    end: usize,
    path: AccessPath,
}

pub(super) fn assemble(
    records: &BTreeSet<PropertyAccessRecord>,
    files: &BTreeMap<String, ParsedFile>,
    hidden: &BTreeSet<NodeIndex>,
    graph: &mut DiGraph<CpgNode, CpgEdge>,
) {
    let mode = std::env::var("PRISM_PROTO_PROPERTY_FLOW").unwrap_or_default();
    let trace = std::env::var_os("PRISM_PROTO_PROPERTY_TRACE").is_some();
    if mode != "edges" && mode != "fields" {
        return;
    }
    let started = std::time::Instant::now();
    let exact: Vec<_> = records
        .iter()
        .filter(|record| record.confidence == ResolutionConfidence::Exact)
        .collect();
    let owner = |id: &FunctionId| (id.file.clone(), id.name.clone(), id.start_line);
    let mut owners: BTreeSet<Owner> = BTreeSet::new();
    let mut getter_files: BTreeSet<&str> = BTreeSet::new();
    for record in &exact {
        owners.insert(owner(&record.enclosing));
        owners.insert(owner(&record.accessor));
        if record.kind == PropertyAccessKind::Read {
            getter_files.insert(&record.accessor.file);
        }
    }
    let mut by_owner: BTreeMap<Owner, Vec<Occurrence>> = BTreeMap::new();
    let mut self_defs: BTreeMap<String, Vec<(Owner, Occurrence)>> = BTreeMap::new();
    for node in graph.node_indices() {
        let CpgNode::Variable {
            path,
            file,
            function,
            function_start_line,
            access,
            start_byte,
            end_byte,
            ..
        } = &graph[node]
        else {
            continue;
        };
        if hidden.contains(&node) || !getter_files.contains(file.as_str()) && owners.is_empty() {
            continue;
        }
        let at = || Occurrence {
            node,
            def: *access == VarAccess::Def,
            start: *start_byte,
            end: *end_byte,
            path: path.clone(),
        };
        let key = (file.clone(), function.clone(), *function_start_line);
        if mode == "fields"
            && *access == VarAccess::Def
            && path.base == "self"
            && path.fields.len() == 1
            && getter_files.contains(file.as_str())
        {
            self_defs
                .entry(file.clone())
                .or_default()
                .push((key.clone(), at()));
        }
        if owners.contains(&key) {
            by_owner.entry(key).or_default().push(at());
        }
    }
    let functions: BTreeMap<&str, BTreeMap<(usize, String), Node<'_>>> = exact
        .iter()
        .map(|record| record.accessor.file.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|file| {
            let parsed = files.get(file)?;
            let all = parsed.all_functions();
            let keyed = all.into_iter();
            Some((
                file,
                keyed
                    .filter_map(|node| Some((function_key(parsed, &node)?, node)))
                    .collect(),
            ))
        })
        .collect();
    let none = Vec::new();
    let mut edges: BTreeSet<(NodeIndex, NodeIndex, &'static str)> = BTreeSet::new();
    let mut returned: BTreeMap<&FunctionId, Vec<NodeIndex>> = BTreeMap::new();
    for record in &exact {
        let id = &record.accessor;
        let Some(accessor_file) = files.get(&id.file) else {
            continue;
        };
        let Some(&function) = functions
            .get(id.file.as_str())
            .and_then(|all| all.get(&(id.start_line, id.name.clone())))
        else {
            continue;
        };
        let inside = by_owner.get(&owner(id)).unwrap_or(&none);
        let around = by_owner.get(&owner(&record.enclosing)).unwrap_or(&none);
        let Some(parsed) = files.get(&record.site.file) else {
            continue;
        };
        if record.kind == PropertyAccessKind::Read {
            let first = !returned.contains_key(id);
            let sources = returned.entry(id).or_insert_with(|| {
                let values = accessor_file.return_value_nodes(&function);
                let values: Vec<_> = values.into_iter().flat_map(|ret| ret.values).collect();
                inside
                    .iter()
                    .filter(|at| {
                        !at.def
                            && values
                                .iter()
                                .any(|v| v.start_byte <= at.start && at.end <= v.end_byte)
                            && accessor_file.is_semantic_value_use(at.start, at.end)
                            && !whole_instance(inside, at)
                    })
                    .map(|at| at.node)
                    .collect()
            });
            for to in around.iter().filter(|at| {
                !at.def
                    && at.start == record.site.start_byte
                    && at.end >= record.site.end_byte
                    && at.path.fields.first() == Some(&id.name)
            }) {
                edges.extend(sources.iter().map(|&from| (from, to.node, "return")));
            }
            if first && mode == "fields" {
                let class = std::iter::successors(Some(function), |node| node.parent())
                    .find(|node| node.kind() == "class_definition");
                let stores = self_defs.get(&id.file);
                for (_, store) in stores.into_iter().flatten().filter(|(from, store)| {
                    *from != owner(id)
                        && class.is_some_and(|class| {
                            class.start_byte() <= store.start && store.end <= class.end_byte()
                        })
                }) {
                    for read in inside.iter().filter(|at| {
                        !at.def
                            && at.path.base == "self"
                            && at.path.fields.first() == store.path.fields.first()
                    }) {
                        edges.insert((store.node, read.node, "field"));
                    }
                }
            }
        } else {
            let formals = accessor_file.function_parameter_occurrences(&function);
            let Some((_, start, _)) = formals.get(1) else {
                continue;
            };
            let Some(value) = assigned_value(parsed, record.site.start_byte, record.site.end_byte)
            else {
                continue;
            };
            for formal in inside.iter().filter(|at| at.def && at.start == *start) {
                for from in around.iter().filter(|at| {
                    !at.def
                        && value.start_byte() <= at.start
                        && at.end <= value.end_byte()
                        && parsed.is_semantic_value_use(at.start, at.end)
                        && !whole_instance(around, at)
                }) {
                    edges.insert((from.node, formal.node, "write"));
                }
            }
        }
    }
    for &(from, to, kind) in &edges {
        let confidence = match kind {
            "field" => ResolutionConfidence::NameOnly,
            _ => ResolutionConfidence::Exact,
        };
        graph.add_edge(
            from,
            to,
            CpgEdge::DataFlow(FlowConfidence::from(confidence)),
        );
        if trace {
            let at = |node: NodeIndex| match &graph[node] {
                CpgNode::Variable {
                    path,
                    file,
                    start_byte,
                    end_byte,
                    line,
                    ..
                } => serde_json::json!({
                    "file": file, "line": line, "start": start_byte, "end": end_byte, "path": path.to_string(),
                }),
                _ => serde_json::Value::Null,
            };
            eprintln!(
                "PROPFLOW {}",
                serde_json::json!({"kind": kind, "from": at(from), "to": at(to)})
            );
        }
    }
    if trace {
        eprintln!(
            "PROPFLOW-SUM {}",
            serde_json::json!({"edges": edges.len(), "exact": exact.len(), "us": started.elapsed().as_micros() as u64})
        );
    }
}

/// The `self` of `self.f`: the instance is not the value.
fn whole_instance(all: &[Occurrence], at: &Occurrence) -> bool {
    at.path.base == "self"
        && at.path.fields.is_empty()
        && all.iter().any(|o| o.start == at.start && o.end > at.end)
}

/// The value assigned to the attribute at these bytes; only for a plain target.
fn assigned_value(parsed: &ParsedFile, start: usize, end: usize) -> Option<Node<'_>> {
    let target = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start, end)?;
    let statement = target.parent()?;
    if !matches!(statement.kind(), "assignment" | "augmented_assignment")
        || statement.child_by_field_name("left") != Some(target)
    {
        return None;
    }
    let mut value = statement.child_by_field_name("right")?;
    while value.kind() == "assignment" {
        value = value.child_by_field_name("right")?;
    }
    Some(value)
}
