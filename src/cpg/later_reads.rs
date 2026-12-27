//! Byte-keyed reads that feed only their own call argument binding.

mod facts;

use self::facts::{writes_pointer_receiver, Facts};
use super::go_argument_values::{Reader, Types, Values};
use super::go_loop_cycles::GoLoopCycles;
use super::var_index::VarIndex;
use super::walk_proofs::syntax::{ancestors, args, at, receiver, span};
use super::{CodePropertyGraph, CpgEdge, CpgNode, DfgLabelStats, VarAccess};
use crate::access_path::AccessPath;
use crate::ast::go::qualifier_scope::GoFileBindings;
use crate::ast::ParsedFile;
use crate::call_graph::{CallSite, CallSiteOrigin, FunctionId};
use crate::languages::Language;
use crate::resolution::go::build_profile::package_clause;
use crate::resolution::go::satisfiers::GoSatisfierMemo;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use petgraph::Direction::Incoming;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use tree_sitter::Node;

type Graph = DiGraph<CpgNode, CpgEdge>;
type IncomingDefinitions = Vec<(NodeIndex, super::FlowConfidence)>;
type ByteReads = BTreeMap<usize, (usize, NodeIndex)>;

fn supported(language: Language) -> bool {
    matches!(language, Language::Python | Language::Go)
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Read {
    pub(super) site: CallSite,
    pub(super) slot: usize,
}

impl CodePropertyGraph {
    /// A physical argument-only Use. It does not participate in the line projection.
    pub fn is_later_argument_read(&self, node: NodeIndex) -> bool {
        self.later_read(node).is_some()
    }

    /// Physical argument-only reads on this line, in byte order.
    pub(crate) fn later_argument_reads_at(
        &self,
        file: &str,
        line: usize,
        language: Language,
    ) -> Vec<NodeIndex> {
        if !supported(language) || self.later_reads.is_empty() {
            return Vec::new();
        }
        let mut reads: Vec<_> = self
            .later_reads
            .keys()
            .copied()
            .map(NodeIndex::new)
            .filter(|&node| {
                let read = self.node(node);
                read.file() == file && read.line() == line
            })
            .collect();
        reads.sort_unstable_by_key(|&node| self.node_sort_key(node));
        reads
    }

    pub(super) fn later_read(&self, node: NodeIndex) -> Option<&Read> {
        self.later_reads.get(&node.index())
    }
}

#[derive(Default)]
pub(super) struct Candidates<'a> {
    by_call: BTreeMap<(&'a str, usize, usize), ByteReads>,
    nodes: BTreeMap<usize, Candidate<'a>>,
    values: Values<'a>,
}

struct Candidate<'a> {
    read: Read,
    first: NodeIndex,
    origin_check: Option<Node<'a>>,
}

impl<'a> Candidates<'a> {
    pub(super) fn collect(
        resolution: &GoSatisfierMemo<'a>,
        files: &'a BTreeMap<String, ParsedFile>,
        lookup: &VarIndex,
        graph: &mut Graph,
    ) -> Self {
        let calls = resolution.graph();
        let mut candidates = Self::default();
        let by_path = |path: &str| files.get(path);
        let mut types = Types::new(calls, &by_path);
        let mut pointer_methods = BTreeMap::<_, BTreeSet<_>>::new();
        let mut panic_packages = BTreeSet::new();
        for (file, parsed) in files
            .iter()
            .filter(|(_, parsed)| parsed.language == Language::Go)
        {
            if parsed.source.contains("panic")
                && GoFileBindings::declares_package_name(parsed, "panic")
            {
                if let Some(package) = go_package(file, parsed) {
                    panic_packages.insert(package);
                }
            }
            let root = parsed.tree.root_node();
            let mut cursor = root.walk();
            for method in root
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "method_declaration")
            {
                let Some(name) = method.child_by_field_name("name") else {
                    continue;
                };
                if writes_pointer_receiver(parsed, method) {
                    let name = parsed.node_text(&name);
                    let (start_line, end_line) = parsed.node_line_range(&method);
                    pointer_methods.entry(name).or_default().insert(FunctionId {
                        file: file.clone(),
                        name: name.into(),
                        start_line,
                        end_line,
                    });
                }
            }
        }
        let mut by_file = BTreeMap::<_, Vec<_>>::new();
        for site in calls
            .calls
            .values()
            .flatten()
            .chain(calls.python_constructors.incoming().map(|(_, site)| site))
        {
            if site.origin == CallSiteOrigin::Source {
                by_file
                    .entry(site.caller.file.as_str())
                    .or_default()
                    .push(site);
            }
        }
        for (file, sites) in by_file {
            let Some(parsed) = files.get(file).filter(|p| supported(p.language)) else {
                continue;
            };
            let pointer_receivers = sites
                .iter()
                .filter(|site| parsed.language == Language::Go && site.qualifier.is_some())
                .filter_map(|site| {
                    let targets = pointer_methods.get(site.callee_name.as_str())?;
                    let call = super::go_returns::source_call(parsed, site)?;
                    let actual = bare(receiver(call)?)?;
                    let resolved = resolution.resolve_site_execution(site);
                    // An unresolved selector can still call a known mutator, for
                    // example after a composite binding or a named type conversion.
                    (resolved.is_empty()
                        || resolved
                            .iter()
                            .any(|callee| targets.contains(callee.target)))
                    .then_some(actual.start_byte())
                })
                .collect();
            let builtin_panic = parsed.language == Language::Go
                && parsed.source.contains("panic")
                && go_package(file, parsed)
                    .is_some_and(|package| !panic_packages.contains(&package));
            let mut facts = Facts::new(parsed, pointer_receivers, builtin_panic);
            let mut reader =
                (parsed.language == Language::Go).then(|| Reader::new(&mut types, file, parsed));
            for site in sites {
                let key = (file, site.start_byte, site.end_byte);
                if candidates.by_call.contains_key(&key) {
                    continue;
                }
                let Some(call) = super::go_returns::source_call(parsed, site) else {
                    continue;
                };
                let caller = &site.caller;
                let arguments = args(call);
                if let Some(reader) = &mut reader {
                    candidates.values.read_call(reader, call, &arguments);
                }
                for (slot, arg) in arguments.into_iter().enumerate() {
                    // A converted or spread argument reads the variable inside.
                    let inside = candidates.values.get(file, span(arg));
                    let arg = inside
                        .and_then(|value| at(parsed, value.span))
                        .unwrap_or(arg);
                    let Some(actual) = bare(arg) else { continue };
                    let name = parsed.node_text(&actual);
                    let line = actual.start_position().row + 1;
                    let path = AccessPath::simple(name);
                    let Some(first) = lookup.get_ref(
                        graph,
                        super::var_index::VarKeyRef {
                            file: &caller.file,
                            function: &caller.name,
                            function_start_line: caller.start_line,
                            line,
                            path: &path,
                            access: VarAccess::Use,
                        },
                    ) else {
                        continue;
                    };
                    let CpgNode::Variable {
                        start_byte,
                        end_byte,
                        ..
                    } = &graph[first]
                    else {
                        continue;
                    };
                    let first_span = (*start_byte, *end_byte);
                    if first_span.0 >= actual.start_byte() {
                        continue;
                    }
                    let Some(mixed_origins) = facts.stable(name, first_span, actual) else {
                        continue;
                    };
                    let mut read = graph[first].clone();
                    if let CpgNode::Variable {
                        start_byte,
                        end_byte,
                        ..
                    } = &mut read
                    {
                        *start_byte = actual.start_byte();
                        *end_byte = actual.end_byte();
                    }
                    let node = graph.add_node(read);
                    candidates.nodes.insert(
                        node.index(),
                        Candidate {
                            read: Read {
                                site: site.clone(),
                                slot,
                            },
                            first,
                            origin_check: mixed_origins.then_some(actual),
                        },
                    );
                    candidates
                        .by_call
                        .entry(key)
                        .or_default()
                        .insert(actual.start_byte(), (actual.end_byte(), node));
                }
            }
        }
        candidates
    }

    pub(super) fn values(&self) -> &Values<'a> {
        &self.values
    }

    pub(super) fn lookup(
        &self,
        site: &CallSite,
        span: &std::ops::Range<usize>,
    ) -> Option<NodeIndex> {
        if site.origin != CallSiteOrigin::Source {
            return None;
        }
        // A spread feeds the variadic parameter only, which asks for the bytes of its value: the
        // whole argument finds no read for another parameter.
        let argument = (span.start, span.end);
        let spread = self.values.get(&site.caller.file, argument);
        if spread.is_some_and(|value| value.spread) {
            return None;
        }
        let reads =
            self.by_call
                .get(&(site.caller.file.as_str(), site.start_byte, site.end_byte))?;
        // Actual spans in a source call are disjoint.
        let (_, &(end, node)) = reads.range(span.clone()).next()?;
        (end <= span.end).then_some(node)
    }

    pub(super) fn contains(&self, node: NodeIndex) -> bool {
        self.nodes.contains_key(&node.index())
    }

    pub(super) fn indices(&self) -> impl Iterator<Item = NodeIndex> + '_ {
        self.nodes.keys().copied().map(NodeIndex::new)
    }

    // Candidate nodes are a suffix of the graph and still have no incident edges.
    // Compact them before return assembly creates more nodes.
    pub(super) fn retain_bound(
        &mut self,
        graph: &mut Graph,
        bound: &BTreeSet<usize>,
    ) -> BTreeMap<usize, usize> {
        self.by_call.clear();
        let mut retained = Vec::new();
        for (index, read) in std::mem::take(&mut self.nodes).into_iter().rev() {
            let node = graph
                .remove_node(NodeIndex::new(index))
                .expect("candidate suffix");
            if bound.contains(&index) {
                retained.push((index, node, read));
            }
        }
        retained
            .into_iter()
            .rev()
            .map(|(old, node, read)| {
                let new = graph.add_node(node).index();
                self.nodes.insert(new, read);
                (old, new)
            })
            .collect()
    }

    fn mixed_definitions(
        &self,
        graph: &Graph,
        files: &'a BTreeMap<String, ParsedFile>,
    ) -> BTreeMap<usize, IncomingDefinitions> {
        let mut owners = BTreeMap::new();
        for (&index, candidate) in &self.nodes {
            let Some(actual) = candidate.origin_check else {
                continue;
            };
            let caller = &candidate.read.site.caller;
            let parsed = &files[&caller.file];
            let owner = ancestors(actual.parent()).find(|node| {
                node.start_position().row + 1 == caller.start_line
                    && parsed.dfg_owner_name(node).as_deref() == Some(caller.name.as_str())
            });
            if let Some(owner) = owner {
                owners
                    .entry((caller.file.as_str(), owner.id()))
                    .or_insert_with(|| (owner, Vec::new()))
                    .1
                    .push((index, actual));
            }
        }
        let mut filtered = BTreeMap::new();
        let mut file_facts = BTreeMap::<_, crate::data_flow::LaterReadFileFacts>::new();
        for ((file, _), (owner, reads)) in owners {
            let mut reads: Vec<_> = reads
                .into_iter()
                .filter_map(|(index, actual)| {
                    let incoming = incoming_definitions(graph, self.nodes[&index].first);
                    (!incoming.is_empty()).then_some((index, actual, incoming))
                })
                .collect();
            let Some((first, ..)) = reads.first() else {
                continue;
            };
            let caller = &self.nodes[first].read.site.caller;
            crate::data_flow::retain_read_definitions(
                &files[file],
                owner,
                file_facts.entry(file).or_default(),
                reads
                    .iter_mut()
                    .map(|(_, actual, incoming)| (*actual, incoming)),
                |(def, _)| match &graph[*def] {
                    CpgNode::Variable {
                        file,
                        function,
                        function_start_line,
                        path,
                        line,
                        start_byte,
                        end_byte,
                        access: VarAccess::Def,
                        ..
                    } if *file == caller.file
                        && *function == caller.name
                        && *function_start_line == caller.start_line =>
                    {
                        Some((path, *start_byte, *end_byte, *line))
                    }
                    _ => None,
                },
                |(_, label)| *label,
            );
            filtered.extend(
                reads
                    .into_iter()
                    .map(|(index, _, incoming)| (index, incoming)),
            );
        }
        filtered
    }

    pub(super) fn publish(
        self,
        graph: &mut Graph,
        files: &'a BTreeMap<String, ParsedFile>,
        stats: &mut DfgLabelStats,
    ) -> BTreeMap<usize, Read> {
        // The representative is always an ordinary Use. Publication adds edges only to
        // candidates, so its incoming edges can be filtered before mutating the graph.
        let mut mixed = self.mixed_definitions(graph, files);
        let mut cycles = GoLoopCycles::default();
        self.nodes
            .into_iter()
            .map(|(index, Candidate { read, first, .. })| {
                let node = NodeIndex::new(index);
                if graph
                    .edges(node)
                    .any(|edge| matches!(edge.weight(), CpgEdge::DataFlow(_)))
                {
                    let incoming = mixed
                        .remove(&index)
                        .unwrap_or_else(|| incoming_definitions(graph, first));
                    for (def, label) in incoming {
                        stats.record_label(label);
                        if label.is_exact() && loop_carried(graph, files, &mut cycles, def, first) {
                            stats.dfg_label_loop_carried += 1;
                        }
                        graph.add_edge(def, node, CpgEdge::DataFlow(label));
                    }
                }
                (index, read)
            })
            .collect()
    }
}

fn incoming_definitions(graph: &Graph, first: NodeIndex) -> IncomingDefinitions {
    graph
        .edges_directed(first, Incoming)
        .filter_map(|edge| {
            let CpgEdge::DataFlow(label) = *edge.weight() else {
                return None;
            };
            Some((edge.source(), label))
        })
        .collect()
}

// A copied local edge has the same owner and line pair as its representative.
fn loop_carried(
    graph: &Graph,
    files: &BTreeMap<String, ParsedFile>,
    cycles: &mut GoLoopCycles,
    def: NodeIndex,
    read: NodeIndex,
) -> bool {
    matches!((&graph[def], &graph[read]),
        (CpgNode::Variable { file, function, function_start_line, line: from, access: VarAccess::Def, .. },
         CpgNode::Variable { file: to_file, function: to_fn, function_start_line: to_start, line: to, .. })
        if (file, function, function_start_line) == (to_file, to_fn, to_start)
            && cycles.is_loop_carried(files, file, *function_start_line, *from, *to))
}

fn go_package<'a>(file: &'a str, parsed: &ParsedFile) -> Option<(&'a Path, String)> {
    Some((Path::new(file).parent()?, package_clause(parsed)?))
}

/// Whether these bytes are the bare value of a Go or Python call argument.
pub(crate) fn is_bare_argument_read(parsed: &ParsedFile, bounds: (usize, usize)) -> bool {
    if !supported(parsed.language) {
        return false;
    }
    let Some(read) = at(parsed, bounds).filter(|node| span(*node) == bounds) else {
        return false;
    };
    let Some((arg, list)) = ancestors(Some(read)).find_map(|arg| {
        let list = arg.parent()?;
        (list.kind() == "argument_list").then_some((arg, list))
    }) else {
        return false;
    };
    bare(arg) == Some(read)
        && list.parent().is_some_and(|call| {
            parsed.language.is_call_node(call.kind())
                && parsed.language.call_arguments(&call) == Some(list)
        })
}

fn bare(mut node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "keyword_argument" {
        node = node.child_by_field_name("value")?;
    }
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        node = node
            .named_children(&mut cursor)
            .find(|child| !child.is_extra())?;
    }
    (node.kind() == "identifier").then_some(node)
}
