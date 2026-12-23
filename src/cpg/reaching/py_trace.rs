//! `PRISM_PY_CFG_TRACE=1` writes the certificates of every Python function that is built, and the solver
//! inputs of the certified ones, to stderr (Refs #1085, S4.1). The switch is read once; unset, nothing is
//! computed. The trace never changes an output, and a cache hit builds nothing (`--no-cache`).
//!
//! One JSON object per line; the order of the owners is not fixed (they are built in parallel). An owner:
//! `owner`, `file`, `first` (decorators included), `last` (trailing comments aside), `refused` (the reasons;
//! such an owner has this row only). A certified owner also has
//! - `nodes`: every node of the graph, also one that no edge touches;
//! - `edges`: `[from, to]`;
//! - `stores`: `[name, byte, node]`, the bare names its statements bind, formals aside;
//! - `reads`: `[name, byte, time, node]`, outside nested bodies; `time` as in `read_roles::When`, or
//!   `shadowed` where a comprehension or lambda binds the name;
//! - `gen`: `[name, byte, node, class]`, the solver's definitions of bare names, nested bodies aside: `real`
//!   (a store or formal stands there), `fabricated` (none does) or `twin` (made for an alias);
//! - `kill`: `[node, name, byte]`, the definitions of other nodes that `node` kills;
//! - `names`: `[name, condition]`, the conditions that refuse every pair of the name.
//!
//! A node is `entry`, `12-14` (its lines), `turn:12` or `bind:12` (the two phases of the `for` on line 12).
//! Bytes are file offsets. Then, for a certified owner, one object per def-use edge between bare names that its
//! own solve made, wherever its lines lie: `pair`: `[name, definition byte, use line, [failed conditions]]`. An
//! edge into a nested function's header (a default, a decorator) or body has a row too; bytes tell them apart,
//! and a line that reads the name in both is refused (`read_nested`).
//!
//! Last, one object per label that the owner's graph changed (`py_labels`), with the owner's three fields:
//! `moved`: `[name, definition byte, use line, label before, label after]`. Both are the label that the solve
//! stores for the pair of lines (the worst of its edges: an alias twin may have the same ends), `killed` with its
//! line: `killed@21`. A changed line alone has a row too.
use super::census_pass::Pass;
use super::py_inputs::{self, PyInputs};
use super::DefSite;
use crate::ast::python::read_roles::When;
use crate::ast::ParsedFile;
use crate::cfg::py_owner::{last_line, PyNode, ENTRY};
use crate::cpg::binding_facts::BindingFacts;
use crate::cpg::FlowConfidence;
use crate::data_flow::{FlowEdge, VarLocation};
use crate::languages::Language;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::sync::OnceLock;
use tree_sitter::Node;

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("PRISM_PY_CFG_TRACE").is_ok_and(|v| v == "1"))
}

/// Whether this solve writes: the switch is on and it is the production pass (one per owner).
fn writes(pass: Pass) -> bool {
    enabled() && matches!(pass, Pass::Census | Pass::CensusLogged)
}

/// The fields that name an owner in every row.
fn head(parsed: &ParsedFile, owner: Node<'_>) -> Option<Value> {
    let name = parsed.unwrap_decorated(owner).child_by_field_name("name")?;
    Some(json!({
        "file": parsed.path, "owner": parsed.node_text(&name), "first": parsed.node_line_range(&owner).0,
    }))
}

/// Writes the `moved` rows of one owner; `None` when nothing is to be written.
pub(super) fn moves(pass: Pass, parsed: &ParsedFile, owner: Node<'_>) -> Option<Value> {
    writes(pass).then(|| head(parsed, owner)).flatten()
}

pub(super) type Labels = BTreeMap<(VarLocation, VarLocation), FlowConfidence>;

/// The rows for what differs between two label maps of one owner.
pub(super) fn moved(mut head: Value, before: &Labels, after: &Labels) {
    let name = |label: FlowConfidence| match label.kill_line() {
        Some(line) => format!("killed@{line}"),
        None => label.doubt_spelling().unwrap_or("exact").to_owned(),
    };
    let mut text = String::new();
    for ((from, to), &old) in before {
        let new = after[&(from.clone(), to.clone())];
        if old != new {
            let ends = (&from.path.base, from.start_byte, to.line);
            head["moved"] = json!([ends.0, ends.1, ends.2, name(old), name(new)]);
            text += &format!("{head}\n");
        }
    }
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
}

/// Write the rows of `owner`.
pub(super) fn owner(
    pass: Pass,
    parsed: &ParsedFile,
    owner: &Node<'_>,
    defs: &[DefSite],
    edges: (&[FlowEdge], &[FlowEdge]),
) {
    if parsed.language != Language::Python || !writes(pass) {
        return;
    }
    let mut text = String::new();
    for row in rows(parsed, *owner, defs, edges) {
        text += &row.to_string();
        text.push('\n');
    }
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
}

fn rows(
    parsed: &ParsedFile,
    owner: Node<'_>,
    defs: &[DefSite],
    (edges, exact_edges): (&[FlowEdge], &[FlowEdge]),
) -> Vec<Value> {
    let Some(mut head) = head(parsed, owner) else {
        return Vec::new();
    };
    let facts = BindingFacts::new(parsed, &owner, defs, edges.iter().chain(exact_edges));
    let built = py_inputs::build(parsed, owner, defs, &facts);
    let mut row = head.clone();
    row["last"] = json!(last_line(owner));
    row["refused"] = json!(built.as_ref().err().cloned().unwrap_or_default());
    let Ok(inputs) = built else {
        return vec![row];
    };
    describe(&inputs, defs, &mut row);
    let mut out = vec![row];
    for edge in edges {
        let (from, to) = (&edge.from, &edge.to);
        if from.path.is_simple() && from.path == to.path {
            let failed = inputs
                .names
                .conditions((&from.path, from.start_byte), (&to.path, to.line));
            let failed: Vec<_> = failed.into_iter().map(|c| c.name()).collect();
            head["pair"] = json!([from.path.base, from.start_byte, to.line, failed]);
            out.push(head.clone());
        }
    }
    out
}

fn describe(inputs: &PyInputs, defs: &[DefSite], row: &mut Value) {
    let PyInputs {
        graph,
        names,
        placed,
        gen,
        kill,
    } = inputs;
    let label = |node: usize| match graph.nodes[node] {
        PyNode::Entry => "entry".to_owned(),
        PyNode::Lines(first, last) => format!("{first}-{last}"),
        PyNode::Turn(line) => format!("turn:{line}"),
        PyNode::Bind(line) => format!("bind:{line}"),
    };
    let place = |byte: usize| graph.node_at(byte).map(label);
    let mut nodes: Vec<_> = (0..graph.nodes.len()).map(label).collect();
    nodes.sort_unstable();
    let mut edges = BTreeSet::new();
    for (from, successors) in graph.successors.iter().enumerate() {
        edges.extend(successors.iter().map(|&to| (label(from), label(to))));
    }
    let mut stores = BTreeSet::new();
    for (name, list) in &names.stores {
        stores.extend(list.iter().map(|s| (name, s.byte, place(s.byte))));
    }
    let mut reads = BTreeSet::new();
    for (name, list) in &names.reads {
        for read in list.iter().filter(|read| read.when != When::Nested) {
            let time = if read.shadowed {
                "shadowed"
            } else {
                read.when.name()
            };
            reads.insert((name, read.byte, time, place(read.byte)));
        }
    }
    // A record whose base is no name (a call, an index) is none of the pair certificate's.
    let named = |def: &DefSite| def.path.is_simple() && is_identifier(&def.path.base);
    let mut own = BTreeSet::new();
    let mut spelled: BTreeSet<&str> = names.stores.keys().map(String::as_str).collect();
    spelled.extend(names.formals.keys().map(String::as_str));
    for (def, node) in defs.iter().zip(placed) {
        if named(def) && !names.in_nested(def.start_byte) {
            let class = if def.alias_derived {
                "twin"
            } else if names.binds(&def.path.base, def.start_byte) {
                "real"
            } else {
                "fabricated"
            };
            own.insert((&def.path.base, def.start_byte, node.map(label), class));
            spelled.insert(&def.path.base);
        }
    }
    let mut kills = BTreeSet::new();
    for node in (0..gen.len()).filter(|&node| node != ENTRY) {
        // A definition without a node reaches nothing: what kills it says nothing.
        let killed = kill[node]
            .members()
            .filter(|&index| placed[index].is_some());
        for def in killed.map(|index| &defs[index]).filter(|def| named(def)) {
            kills.insert((label(node), &def.path.base, def.start_byte));
        }
    }
    let refused: Vec<_> = spelled
        .into_iter()
        .flat_map(|name| {
            let failed = names.name_conditions(name).into_iter();
            failed.map(move |condition| (name, condition.name()))
        })
        .collect();
    row["nodes"] = json!(nodes);
    row["edges"] = json!(edges);
    row["stores"] = json!(stores);
    row["reads"] = json!(reads);
    row["gen"] = json!(own);
    row["kill"] = json!(kills);
    row["names"] = json!(refused);
}

fn is_identifier(text: &str) -> bool {
    text.chars().all(|c| c == '_' || c.is_alphanumeric())
        && !text.starts_with(|c: char| c.is_ascii_digit())
        && !text.is_empty()
}
