//! S4W: Python weaken-only relabel of reaching-definition labels (S4W-SPEC, issue #1085 family).
//!
//! A post-pass over one Python owner's label map, after both label loops. It moves a label only
//! `Exact -> NameOnly(CfgIncomplete)` or `NameOnly(Killed) -> NameOnly(CfgIncomplete)`, for the keys
//! of four syntax classes where the line-granular CFG invents or misses a route: W1 (a loop `else`
//! bypassed by the header -> after edge), W5 (`while True`, left only by `break`, whose break edges
//! are missing), K1 (the all-tests-false route of an `elif` chain is missing) and K2 (a pass-only
//! `if` arm or `except` handler has no node). No key is added or removed, so the DataFlow edge set
//! is unchanged, and `worst` never brings a `CfgIncomplete` back. Every other language returns
//! before any syntax is read.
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

/// The owner's trigger regions (section 2.0).
struct Cx<'t> {
    parsed: &'t ParsedFile,
    owner: Node<'t>,
    /// Every loop of the owner's own syntax (for `crosses`' enclosing-loop case).
    loops: Vec<Node<'t>>,
    /// Loops with an `else`, or `while` with a constant-true condition, with `owned(L)`.
    trigger_loops: Vec<(Node<'t>, Vec<Node<'t>>)>,
    ifs: Vec<Node<'t>>,
    tries: Vec<Node<'t>>,
}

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

const COMPOUND: [&str; 9] = [
    "if_statement",
    "for_statement",
    "while_statement",
    "try_statement",
    "with_statement",
    "match_statement",
    "function_definition",
    "class_definition",
    "decorated_definition",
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

fn pass_only(block: Option<Node>) -> bool {
    block.is_some_and(|b| {
        let s = statements(b);
        !s.is_empty() && s.iter().all(|n| n.kind() == "pass_statement")
    })
}

fn simple(n: Node) -> bool {
    !COMPOUND.contains(&n.kind())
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

/// The arms of an `if_statement`: its consequence, each `elif` consequence, the `else` body.
fn arms(s: Node) -> Vec<Option<Node>> {
    let mut out = vec![s.child_by_field_name("consequence")];
    for alt in alternatives(s) {
        out.push(match alt.kind() {
            "elif_clause" => alt.child_by_field_name("consequence"),
            _ => alt.child_by_field_name("body"),
        });
    }
    out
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

fn handlers(t: Node) -> Vec<Node> {
    named(t)
        .into_iter()
        .filter(|n| matches!(n.kind(), "except_clause" | "except_group_clause"))
        .collect()
}

fn clause_block(n: Node) -> Option<Node> {
    named(n).into_iter().find(|c| c.kind() == "block")
}

impl<'t> Cx<'t> {
    fn of(parsed: &'t ParsedFile, owner: Node<'t>) -> Option<Self> {
        let mut cx = Cx {
            parsed,
            owner,
            loops: Vec::new(),
            trigger_loops: Vec::new(),
            ifs: Vec::new(),
            tries: Vec::new(),
        };
        if let Some(body) = owner.child_by_field_name("body") {
            cx.collect(body);
        }
        let any = !cx.trigger_loops.is_empty() || !cx.ifs.is_empty() || !cx.tries.is_empty();
        any.then_some(cx)
    }

    fn collect(&mut self, n: Node<'t>) {
        match n.kind() {
            k if SCOPES.contains(&k) => return,
            "for_statement" | "while_statement" => {
                self.loops.push(n);
                if n.child_by_field_name("alternative").is_some() || self.const_true(n) {
                    self.trigger_loops.push((n, owned_breaks(n)));
                }
            }
            "if_statement" => {
                let arms = arms(n);
                let elif = alternatives(n).iter().any(|a| a.kind() == "elif_clause");
                if elif || (arms.len() >= 2 && arms.iter().any(|a| pass_only(*a))) {
                    self.ifs.push(n);
                }
            }
            "try_statement" => {
                if handlers(n).iter().any(|h| pass_only(clause_block(*h))) {
                    self.tries.push(n);
                }
            }
            _ => {}
        }
        for child in named(n) {
            self.collect(child);
        }
    }

    fn const_true(&self, n: Node) -> bool {
        n.kind() == "while_statement"
            && n.child_by_field_name("condition").is_some_and(|c| {
                super::element_recall::literal_truth(c, &self.parsed.source) == Some(true)
            })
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

    fn classify(
        &self,
        censuses: &mut HashMap<(AccessPath, AccessPath), Census>,
        pair: &Pair,
        label: FlowConfidence,
    ) -> Option<Class> {
        let exact = label.is_exact();
        let killed = matches!(label, FlowConfidence::NameOnly(FlowDoubt::Killed { .. }));
        if !(exact || killed)
            || pair.from.base != pair.to.base
            || !self.in_own(pair.db)
            || !self.in_own(pair.ub)
        {
            return None;
        }
        let census = censuses
            .entry((pair.from.clone(), pair.to.clone()))
            .or_insert_with(|| census(self.parsed, self.owner, pair.from, pair.to));
        let (dl, ul) = (pair.dl, pair.ul);
        let mut hits = BTreeSet::new();
        for (index, (l, breaks)) in self.trigger_loops.iter().enumerate() {
            let l = *l;
            if !self.crosses(l, dl, ul) {
                continue;
            }
            let has_else = l.child_by_field_name("alternative").is_some();
            let constant = self.const_true(l);
            let free = match census.free.get(&index) {
                Some(free) => *free,
                None => {
                    let free = breaks.iter().any(|b| !dominated(census, *b, Some(l), None));
                    census.free.insert(index, free);
                    free
                }
            };
            let quiet = free || follows_break(self.owner, census, l, breaks, pair.db);
            if exact && !quiet && has_else && else_kills_or_exits(census, l) {
                hits.insert(Class::W1);
            }
            if exact && !quiet && constant {
                hits.insert(Class::W5);
            }
            if killed
                && constant
                && quiet
                && dl < ul
                && census.clear(last(l), ul)
                && (dl >= first(l) || census.clear(dl, first(l)))
            {
                hits.insert(Class::W5);
            }
        }
        if killed {
            for &s in &self.ifs {
                let around = dl < first(s) && ul > last(s);
                if !around
                    || !census.clear(dl, first(s))
                    || !census.clear(last(s), ul)
                    || conditions(s).into_iter().any(|c| census.any(c))
                {
                    continue;
                }
                let alts = alternatives(s);
                let elif = alts.iter().any(|a| a.kind() == "elif_clause");
                let quiet_else = alts.iter().filter(|a| a.kind() == "else_clause").all(|e| {
                    !census.any(*e)
                        && e.child_by_field_name("body").is_none_or(|b| {
                            !statements(b).iter().any(|st| ABRUPT.contains(&st.kind()))
                        })
                });
                if elif && quiet_else {
                    hits.insert(Class::K1);
                }
                let arms = arms(s);
                if arms.len() >= 2 && arms.iter().any(|a| pass_only(*a)) {
                    hits.insert(Class::K2);
                }
            }
            for &t in &self.tries {
                let in_body = t
                    .child_by_field_name("body")
                    .is_some_and(|b| b.start_byte() <= pair.db && pair.db < b.end_byte());
                let finally = named(t).into_iter().find(|n| n.kind() == "finally_clause");
                if in_body
                    && ul > last(t)
                    && finally.is_none_or(|f| !census.any(f))
                    && census.clear(last(t), ul)
                {
                    hits.insert(Class::K2);
                }
            }
        }
        hits.into_iter().next()
    }

    /// Section 2.0 `crosses(L, D, U)`.
    fn crosses(&self, l: Node, dl: usize, ul: usize) -> bool {
        if ul <= last(l) {
            return false;
        }
        if dl < first(l) {
            return true;
        }
        let inside = match l.child_by_field_name("alternative") {
            Some(e) => dl < first(e),
            None => dl <= last(l),
        };
        if inside {
            return true;
        }
        dl > last(l)
            && ul < dl
            && self.loops.iter().any(|m| {
                *m != l
                    && m.start_byte() <= l.start_byte()
                    && l.end_byte() <= m.end_byte()
                    && dl <= last(*m)
            })
    }
}

/// `owned(L)`: the `break`s whose innermost enclosing loop is `l`.
fn owned_breaks(l: Node) -> Vec<Node> {
    fn walk<'t>(n: Node<'t>, out: &mut Vec<Node<'t>>) {
        match n.kind() {
            "break_statement" => out.push(n),
            k if SCOPES.contains(&k) => {}
            "for_statement" | "while_statement" => {
                // A nested loop's `else` belongs to the enclosing loop.
                if let Some(e) = n.child_by_field_name("alternative") {
                    walk(e, out);
                }
            }
            _ => {
                for c in named(n) {
                    walk(c, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    if let Some(body) = l.child_by_field_name("body") {
        walk(body, &mut out);
    }
    out
}

/// Section 2.0 `followsBreak(L, D)`.
fn follows_break(owner: Node, census: &Census, l: Node, breaks: &[Node], db: usize) -> bool {
    let Some(body) = l.child_by_field_name("body") else {
        return false;
    };
    if db < body.start_byte() || db >= body.end_byte() || breaks.is_empty() {
        return false;
    }
    // The innermost own simple statement holding the def.
    let Some(mut s) = owner.descendant_for_byte_range(db, db) else {
        return false;
    };
    loop {
        let Some(p) = s.parent() else { return false };
        if p.kind() == "block" {
            break;
        }
        if SCOPES[..3].contains(&p.kind()) || p.kind() == "lambda" {
            return false;
        }
        s = p;
    }
    if !simple(s) || !census.any(s) {
        return false;
    }
    let mut cur = s;
    loop {
        let Some(block) = cur.parent().filter(|b| b.kind() == "block") else {
            return false;
        };
        for t in statements(block)
            .into_iter()
            .filter(|t| t.start_byte() >= cur.end_byte())
        {
            let hit: Vec<Node> = breaks
                .iter()
                .copied()
                .filter(|b| t.start_byte() <= b.start_byte() && b.end_byte() <= t.end_byte())
                .collect();
            if !hit.is_empty() {
                let stop = Some((block, cur.end_byte()));
                return hit.into_iter().any(|b| !dominated(census, b, None, stop));
            }
            if (simple(t) && census.kills(t)) || ABRUPT.contains(&t.kind()) {
                return false;
            }
        }
        let Some(holder) = block.parent() else {
            return false;
        };
        if holder == l {
            return false;
        }
        cur = match holder.kind() {
            "if_statement" | "with_statement" => holder,
            "elif_clause" | "else_clause" => match holder.parent() {
                Some(s) if s.kind() == "if_statement" => s,
                _ => return false,
            },
            _ => return false,
        };
    }
}

/// Section 2.1 `elseKillsOrExits(L)`.
fn else_kills_or_exits(census: &Census, l: Node) -> bool {
    l.child_by_field_name("alternative")
        .and_then(|e| e.child_by_field_name("body"))
        .is_some_and(|b| {
            statements(b)
                .into_iter()
                .any(|st| (simple(st) && census.kills(st)) || ABRUPT.contains(&st.kind()))
        })
}

/// Section 2.0 `dominated(B, n)`: climbing from `b`, some simple statement before its ancestor in
/// a block, or a header passed on the way, kills the value. With `stop = (block, after)`, the climb
/// ends at that block and counts only its statements after byte `after`; else it ends at `l`'s
/// body and counts `l`'s own header.
fn dominated(census: &Census, b: Node, l: Option<Node>, stop: Option<(Node, usize)>) -> bool {
    let mut cur = b;
    loop {
        let Some(parent) = cur.parent() else {
            return false;
        };
        if parent.kind() == "block" {
            let stop_here = stop.filter(|(k, _)| *k == parent);
            let lo = stop_here.map_or(parent.start_byte(), |(_, after)| after);
            let before = statements(parent).into_iter().any(|s| {
                s.start_byte() >= lo
                    && s.end_byte() <= cur.start_byte()
                    && simple(s)
                    && census.kills(s)
            });
            if before {
                return true;
            }
            if stop_here.is_some() {
                return false;
            }
            cur = parent;
            continue;
        }
        if Some(parent) == l {
            if parent.child_by_field_name("body") != Some(cur) {
                return false;
            }
            return match parent.kind() {
                "for_statement" => ["left", "right"]
                    .iter()
                    .filter_map(|f| parent.child_by_field_name(f))
                    .any(|h| census.kills(h)),
                _ => parent
                    .child_by_field_name("condition")
                    .is_some_and(|h| census.kills(h)),
            };
        }
        let header = match parent.kind() {
            "if_statement" => conditions(parent)
                .into_iter()
                .filter(|c| c.start_byte() < cur.start_byte())
                .any(|c| census.kills(c)),
            "elif_clause" => parent
                .child_by_field_name("condition")
                .is_some_and(|c| census.kills(c)),
            "with_statement" => named(parent)
                .into_iter()
                .filter(|c| c.kind() == "with_clause")
                .any(|c| census.kills(c)),
            // The handler's header (`except E as x`, `except* E as x`): its alias and any walrus.
            "except_clause" | "except_group_clause" => clause_block(parent)
                .is_some_and(|b| census.kills_span(parent.start_byte(), b.start_byte())),
            // A nested loop's `else` is passed without counting; its body holds no owned break.
            "for_statement" | "while_statement"
                if parent.child_by_field_name("alternative") != Some(cur) =>
            {
                return false
            }
            "function_definition" | "class_definition" | "lambda" | "module" => return false,
            _ => false,
        };
        if header {
            return true;
        }
        cur = parent;
    }
}

#[cfg(test)]
#[path = "py_weaken_tests.rs"]
mod tests;
