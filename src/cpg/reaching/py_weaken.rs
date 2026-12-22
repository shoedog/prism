//! S4W: Python weaken-only relabel of reaching-definition labels (S4W-SPEC, issue #1085 family).
//!
//! A post-pass over one Python owner's label map, after both label loops. It moves a label only
//! `NameOnly(Killed) -> NameOnly(CfgIncomplete)`, for the keys of class K1: the all-tests-false
//! route of an `elif` chain is missing (`cfg.rs` follows only the first `alternative`), so an arm
//! write kills a def from before the chain on every unflagged route to a use after it. A use bound
//! by a `for` clause of a comprehension that holds it is another scope and never moves. The other
//! classes of the spec (W1 loop `else`, W5 `while True`, K2 pass-only arms) are left to S4. No key is
//! added or removed, so the DataFlow edge set is unchanged, and `worst` never brings a
//! `CfgIncomplete` back. Every other language returns before any syntax is read.
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{ExactFlowEdge, VarLocation};
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tree_sitter::Node;

mod census;
mod ledger;
use census::{census, Census};
use ledger::Class;
pub use ledger::PyWeakenLedger;
pub(crate) use ledger::{NAMES, PREFIX};

#[cfg(test)]
thread_local! { static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Test-only seam: run `f` with the pass off on this thread (the differential's control).
#[cfg(test)]
pub(crate) fn with_disabled<R>(f: impl FnOnce() -> R) -> R {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            OFF.with(|c| c.set(self.0));
        }
    }
    let _reset = Reset(OFF.with(|c| c.replace(true)));
    f()
}

fn disabled() -> bool {
    #[cfg(test)]
    return OFF.with(|c| c.get());
    #[cfg(not(test))]
    false
}

fn trace_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("PRISM_PY_WEAKEN_TRACE").is_ok_and(|v| v == "1"))
}

type Labels = BTreeMap<(VarLocation, VarLocation), FlowConfidence>;

/// Weaken the owner's labels (section 1). `trace` is true only for production passes, so the
/// trace's control passes print nothing twice.
pub(super) fn apply(
    parsed: &ParsedFile,
    func_node: &Node<'_>,
    labels: &mut Labels,
    exact_labels: &mut BTreeMap<ExactFlowEdge, FlowConfidence>,
    loop_carried: &mut BTreeSet<(VarLocation, VarLocation)>,
    trace: bool,
) -> PyWeakenLedger {
    let mut ledger = PyWeakenLedger::default();
    if parsed.language != Language::Python
        || func_node.kind() != "function_definition"
        || disabled()
    {
        return ledger;
    }
    let Some(cx) = Cx::of(parsed, *func_node) else {
        return ledger;
    };
    let mut censuses = HashMap::new();
    let mut moves = Vec::new();
    for ((d, u), label) in labels.iter() {
        let pair = Pair::of_legacy(d, u);
        if let Some(class) = cx.classify(&mut censuses, &pair, *label) {
            moves.push(((d.clone(), u.clone()), class));
        }
    }
    let skipped = twins(labels, &moves);
    let mut lines = Vec::new();
    let trace = trace && trace_enabled();
    for (key, class) in moves {
        let twin = skipped.contains(&key);
        if trace {
            let owner = func_node
                .child_by_field_name("name")
                .map_or("", |n| parsed.node_text(&n));
            let old = if labels[&key].is_exact() {
                "exact"
            } else {
                "killed"
            };
            lines.push(trace_line(twin, class, &parsed.path, owner, &key, old));
        }
        if twin {
            continue;
        }
        labels.insert(
            key.clone(),
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete),
        );
        loop_carried.remove(&key);
        ledger.bump(class);
    }
    if !lines.is_empty() {
        use std::io::Write;
        let out = &mut std::io::stderr().lock();
        for line in lines {
            let _ = writeln!(out, "{line}");
        }
    }
    // Supplemental byte-exact labels are empty for Python (section 1, point 3); mapped for uniformity.
    for (key, label) in exact_labels.iter_mut() {
        let pair = Pair {
            dl: key.from.line,
            ul: key.to.line,
            db: key.from.start_byte,
            ub: key.to.start_byte,
            from: &key.from.path,
            to: &key.to.path,
        };
        if cx.classify(&mut censuses, &pair, *label).is_some() {
            *label = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
        }
    }
    ledger
}

/// One `PRISM_PY_WEAKEN_TRACE` line (section 4).
fn trace_line(
    twin: bool,
    class: Class,
    file: &str,
    owner: &str,
    (d, u): &(VarLocation, VarLocation),
    old: &str,
) -> String {
    let kind = if twin { "py-weaken-twin" } else { "py-weaken" };
    format!(
        "{kind}\t{}\t{file}\t{owner}\t{}@{}:{}\t{}@{}:{}\t{old}",
        class.name(),
        d.path,
        d.line,
        d.start_byte,
        u.path,
        u.line,
        u.start_byte
    )
}

/// Section 2.6: the keys of a `(dl, p_from, ul, p_to)` group left with two `CfgIncomplete` labels
/// after the moves are parallel CPG records; such a group keeps all its labels.
fn twins(
    labels: &Labels,
    moves: &[((VarLocation, VarLocation), Class)],
) -> BTreeSet<(VarLocation, VarLocation)> {
    let group =
        |(d, u): &(VarLocation, VarLocation)| (d.line, d.path.clone(), u.line, u.path.clone());
    let moved: BTreeSet<_> = moves.iter().map(|(k, _)| k.clone()).collect();
    let wanted: BTreeSet<_> = moved.iter().map(group).collect();
    let mut after: BTreeMap<_, Vec<&(VarLocation, VarLocation)>> = BTreeMap::new();
    for (key, label) in labels {
        let g = group(key);
        let cfg =
            moved.contains(key) || *label == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
        if cfg && wanted.contains(&g) {
            after.entry(g).or_default().push(key);
        }
    }
    after
        .into_values()
        .filter(|keys| keys.len() >= 2)
        .flatten()
        .filter(|key| moved.contains(*key))
        .cloned()
        .collect()
}

struct Pair<'a> {
    dl: usize,
    ul: usize,
    db: usize,
    ub: usize,
    from: &'a AccessPath,
    to: &'a AccessPath,
}

impl<'a> Pair<'a> {
    fn of_legacy(d: &'a VarLocation, u: &'a VarLocation) -> Self {
        Pair {
            dl: d.line,
            ul: u.line,
            db: d.start_byte,
            ub: u.start_byte,
            from: &d.path,
            to: &u.path,
        }
    }
}

/// The owner's `elif` chains (section 2.0, narrowed to K1).
struct Cx<'t> {
    parsed: &'t ParsedFile,
    owner: Node<'t>,
    chains: Vec<Node<'t>>,
}

/// Nested scopes: the owner's own syntax stops at them (a nested def or class name still counts as a
/// write, section 2.0).
const SCOPES: [&str; 8] = [
    "function_definition",
    "class_definition",
    "decorated_definition",
    "lambda",
    "list_comprehension",
    "set_comprehension",
    "dictionary_comprehension",
    "generator_expression",
];

const COMPREHENSIONS: [&str; 4] = [
    "list_comprehension",
    "set_comprehension",
    "dictionary_comprehension",
    "generator_expression",
];

const ABRUPT: [&str; 4] = [
    "return_statement",
    "raise_statement",
    "break_statement",
    "continue_statement",
];

fn statements(block: Node) -> Vec<Node> {
    let mut c = block.walk();
    block
        .named_children(&mut c)
        .filter(|n| n.kind() != "comment")
        .collect()
}

fn first(n: Node) -> usize {
    n.start_position().row + 1
}

fn last(n: Node) -> usize {
    n.end_position().row + 1
}

fn alternatives(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.children_by_field_name("alternative", &mut c).collect()
}

fn named(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

/// The conditions of an `if_statement`: its own and each `elif` condition.
fn conditions(s: Node) -> Vec<Node> {
    let mut out: Vec<Node> = s.child_by_field_name("condition").into_iter().collect();
    for alt in alternatives(s) {
        if alt.kind() == "elif_clause" {
            out.extend(alt.child_by_field_name("condition"));
        }
    }
    out
}

impl<'t> Cx<'t> {
    fn of(parsed: &'t ParsedFile, owner: Node<'t>) -> Option<Self> {
        let mut cx = Cx {
            parsed,
            owner,
            chains: Vec::new(),
        };
        if let Some(body) = owner.child_by_field_name("body") {
            cx.collect(body);
        }
        (!cx.chains.is_empty()).then_some(cx)
    }

    fn collect(&mut self, n: Node<'t>) {
        if SCOPES.contains(&n.kind()) {
            return;
        }
        if n.kind() == "if_statement" && alternatives(n).iter().any(|a| a.kind() == "elif_clause") {
            self.chains.push(n);
        }
        for child in named(n) {
            self.collect(child);
        }
    }

    /// Whether `byte` lies in the owner's own syntax (not inside a nested def, class or lambda).
    fn in_own(&self, byte: usize) -> bool {
        if byte < self.owner.start_byte() || byte >= self.owner.end_byte() {
            return false;
        }
        let Some(mut n) = self.owner.descendant_for_byte_range(byte, byte) else {
            return false;
        };
        while n != self.owner {
            if matches!(
                n.kind(),
                "function_definition" | "class_definition" | "lambda"
            ) {
                return false;
            }
            let Some(p) = n.parent() else { return false };
            n = p;
        }
        true
    }

    /// Whether the use at `byte` is a name `base` bound by a `for` clause of a comprehension that
    /// holds it: the comprehension's own scope, not the def's. The first clause's iterable runs in
    /// the enclosing scope, so a use there is not held by that comprehension.
    fn comprehension_bound(&self, byte: usize, base: &str) -> bool {
        let Some(mut n) = self.owner.descendant_for_byte_range(byte, byte) else {
            return false;
        };
        while n != self.owner {
            if COMPREHENSIONS.contains(&n.kind())
                && self.binds(n, base)
                && !in_first_iterable(n, byte)
            {
                return true;
            }
            let Some(p) = n.parent() else { return false };
            n = p;
        }
        false
    }

    /// Whether a `for` clause of comprehension `c` binds `base` (any identifier of its target).
    fn binds(&self, c: Node, base: &str) -> bool {
        fn spelled(n: Node, src: &str, base: &str) -> bool {
            (n.kind() == "identifier" && n.utf8_text(src.as_bytes()) == Ok(base))
                || named(n).into_iter().any(|m| spelled(m, src, base))
        }
        named(c)
            .into_iter()
            .filter(|k| k.kind() == "for_in_clause")
            .filter_map(|k| k.child_by_field_name("left"))
            .any(|left| spelled(left, &self.parsed.source, base))
    }

    fn classify(
        &self,
        censuses: &mut HashMap<(AccessPath, AccessPath), Census>,
        pair: &Pair,
        label: FlowConfidence,
    ) -> Option<Class> {
        let killed = matches!(label, FlowConfidence::NameOnly(FlowDoubt::Killed { .. }));
        if !killed
            || pair.from.base != pair.to.base
            || !self.in_own(pair.db)
            || !self.in_own(pair.ub)
            || self.comprehension_bound(pair.ub, &pair.to.base)
        {
            return None;
        }
        let census = censuses
            .entry((pair.from.clone(), pair.to.clone()))
            .or_insert_with(|| census(self.parsed, self.owner, pair.from, pair.to));
        let (dl, ul) = (pair.dl, pair.ul);
        let k1 = self.chains.iter().any(|&s| {
            dl < first(s)
                && ul > last(s)
                && census.clear(dl, first(s))
                && census.clear(last(s), ul)
                && !conditions(s).into_iter().any(|c| census.any(c))
                && alternatives(s)
                    .iter()
                    .filter(|a| a.kind() == "else_clause")
                    .all(|e| {
                        !census.any(*e)
                            && e.child_by_field_name("body").is_none_or(|b| {
                                !statements(b).iter().any(|st| ABRUPT.contains(&st.kind()))
                            })
                    })
        });
        k1.then_some(Class::K1)
    }
}

/// Whether `byte` lies in the iterable of the first `for` clause of comprehension `c`.
fn in_first_iterable(c: Node, byte: usize) -> bool {
    let Some(clause) = named(c).into_iter().find(|k| k.kind() == "for_in_clause") else {
        return false;
    };
    let mut w = clause.walk();
    let start = clause
        .children_by_field_name("right", &mut w)
        .map(|r| r.start_byte())
        .min();
    start.is_some_and(|s| s <= byte && byte < clause.end_byte())
}

#[cfg(test)]
#[path = "py_weaken_tests.rs"]
mod tests;
