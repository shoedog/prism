//! A1 (#1089), Go only: labels for writes spelled inside the function literals of an owner.
//!
//! A def recorded inside a `func_literal` is placed on the owner statement that holds the literal,
//! as if the literal's body ran there. That placement is trusted only for a write that runs in
//! place (`in_place`): its literal, and every literal around it, is immediately invoked outside
//! `go`/`defer` (the recall lane's run-site rule, `go_literal_mode::immediately_invoked`) and is in
//! no case header or short-circuit operand; the write runs on every run of the creation statement;
//! it is the one write of its spelling in the literal, the creation statement spells it nowhere
//! else, and it lies on an interior line of the literal. Such a recorded def kills and is labelled
//! as in the base. Every other literal def (stored, escaping, under `go`/`defer`, passed as an
//! argument, bound and called, or never called, which is not modelled) loses that trust, and this
//! module gives the reaching-definitions pass the facts it needs (label-only: no edge, def or use
//! changes):
//! - Step 0: a literal def kills nothing (`no_kill`, read by `DefinitionBuckets::kill_sets`).
//! - L1: an edge whose candidate defs include a literal def is never decided by the reaching sets;
//!   it is `cfg_incomplete` (`literal_source`).
//! - L2: an `exact` edge from a def of direct code stays `exact` only when no literal write of the
//!   inventory can run between the def and the read, by a syntactic no-interference certificate
//!   (`refine_outer`); a read inside the writing literal never gets one. The inventory holds every
//!   literal write, in place or not; a trusted recorded def (and its syntactic target) is skipped
//!   for an edge of its own path, which the reaching sets decide.
//! - R: an `exact` recall-lane edge becomes `cfg_incomplete` when a literal that does not hold the
//!   read writes the contribution (`refine_recall`).
//!
//! The certificate (rule O's order proof with rule O's storage conditions): S1 the def binds one
//! activation-local variable declared in direct code, read on the use line only through direct
//! occurrences of it; S2 the def, the use and the write name the variable itself; O1 no parse error,
//! `goto` or label in the owner; O2 the creation statement of the write's outermost literal starts
//! on a later line than the use; O3 no `for` statement holds both. Out of model, as for `exact`
//! everywhere: a write through a pointer or another alias of the storage, and a callee's writes.
//!
//! `PRISM_GO_LITERAL_TRACE=1` writes one stderr line per moved label (step and first failed
//! condition); it never changes output.
use super::reach_memo::Reachability;
use super::statement_lookup::StatementLookup;
use super::{DefSite, Line};
use crate::access_path::{AccessPath, ARRAY_FIELD};
use crate::ast::ParsedFile;
use crate::cpg::binding_facts::{BindingFacts, BindingId};
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{is_declaring_name, is_plain_write_site, is_storage_access, FlowEdge};
use crate::languages::Language;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::OnceLock;
use tree_sitter::Node;

mod fields;
mod in_place;
mod targets;

type Span = (usize, usize);

const CFG_INCOMPLETE: FlowConfidence = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);

/// One literal write of the inventory.
#[derive(Clone, Debug)]
struct Entry {
    path: AccessPath,
    /// Innermost and outermost literal holding the write.
    inner: Span,
    outer: Span,
    /// The target is the bare identifier.
    plain: bool,
    /// Read by the target fallback.
    fallback: bool,
    /// For a literal def: its index; its binding is then the def's attachment.
    def: Option<usize>,
    /// The binding a syntactic target reassigns (`binding_at` its root).
    binding: Option<BindingId>,
    /// A recorded def whose base placement stands (`in_place`), or its syntactic target: the
    /// reaching sets decide an edge of its own path.
    modelled: bool,
}

/// One occurrence of a name on a line of the owner.
struct Occurrence {
    byte: usize,
    binding: BindingId,
    declaring: bool,
    storage: bool,
    in_literal: Option<Span>,
}

pub(super) struct GoLiteralWrites<'a> {
    parsed: &'a ParsedFile,
    owner: Node<'a>,
    /// Every `func_literal` of the owner, any depth.
    literals: Vec<Span>,
    no_kill: Vec<bool>,
    entries: Vec<Entry>,
    /// O1 fails: a parse error, a `goto` or a labeled statement.
    jumps: bool,
    /// `for` statements: byte span and line span.
    loops: Vec<(Span, (Line, Line))>,
    /// The creation statement of each outermost literal: (start byte, start line).
    creation: BTreeMap<Span, (usize, Line)>,
    lines: RefCell<HashMap<(String, Line), Rc<Vec<Occurrence>>>>,
    structs: OnceCell<fields::StructTable>,
    /// The plain struct type of a root declaration, by name and declaration index.
    root_types: RefCell<HashMap<(String, usize), Option<String>>>,
    trace: bool,
}

fn trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("PRISM_GO_LITERAL_TRACE").is_ok_and(|v| v == "1"))
}

fn contains(span: Span, byte: usize) -> bool {
    span.0 <= byte && byte < span.1
}

/// A Go statement kind (the grammar's `_statement` and `_simple_statement` supertypes).
fn is_statement(kind: &str) -> bool {
    matches!(
        kind,
        "assignment_statement"
            | "dec_statement"
            | "expression_statement"
            | "inc_statement"
            | "send_statement"
            | "short_var_declaration"
            | "block"
            | "break_statement"
            | "const_declaration"
            | "continue_statement"
            | "defer_statement"
            | "empty_statement"
            | "expression_switch_statement"
            | "fallthrough_statement"
            | "for_statement"
            | "go_statement"
            | "goto_statement"
            | "if_statement"
            | "labeled_statement"
            | "return_statement"
            | "select_statement"
            | "type_declaration"
            | "type_switch_statement"
            | "var_declaration"
    )
}

/// The certificate condition that failed, or the overlap that admitted a write without one.
#[derive(Clone, Copy, Debug)]
enum Why {
    S1,
    S2,
    O1,
    O2,
    O3,
    Fallback,
    /// The read lies inside the writing literal.
    Inside,
}

impl<'a> GoLiteralWrites<'a> {
    /// The facts of one Go owner, or `None` when the owner holds no function literal with a write.
    pub(super) fn build(
        parsed: &'a ParsedFile,
        owner: Node<'a>,
        defs: &[DefSite],
        n_recorded: usize,
        facts: &BindingFacts,
    ) -> Option<Self> {
        #[cfg(test)]
        if OFF.with(|off| off.get()) {
            return None;
        }
        if parsed.language != Language::Go {
            return None;
        }
        let mut literals = Vec::new();
        let mut outermost = Vec::new();
        let mut loops = Vec::new();
        let mut jumps = owner.has_error();
        let mut stack = vec![(owner, false)];
        while let Some((node, inside)) = stack.pop() {
            let literal = node.kind() == "func_literal";
            match node.kind() {
                "func_literal" => {
                    literals.push((node.start_byte(), node.end_byte()));
                    if !inside {
                        outermost.push(node);
                    }
                }
                "goto_statement" | "labeled_statement" => jumps = true,
                "for_statement" => loops.push((
                    (node.start_byte(), node.end_byte()),
                    (node.start_position().row + 1, node.end_position().row + 1),
                )),
                _ => {}
            }
            let mut cursor = node.walk();
            stack.extend(
                node.named_children(&mut cursor)
                    .map(|child| (child, inside || literal)),
            );
        }
        if literals.is_empty() {
            return None;
        }
        let innermost = |byte: usize| {
            literals
                .iter()
                .copied()
                .filter(|span| contains(*span, byte))
                .min_by_key(|span| span.1 - span.0)
        };
        let outer_of = |byte: usize| {
            literals
                .iter()
                .copied()
                .filter(|span| contains(*span, byte))
                .max_by_key(|span| span.1 - span.0)
        };
        // Every reassigning write target inside a literal, read from syntax (source 2).
        let mut sites = Vec::new();
        for literal in &outermost {
            targets::reassigning_targets(*literal, &mut sites);
        }
        let targets: Vec<targets::Target> = sites
            .into_iter()
            .flat_map(|site| targets::read(parsed, site))
            .filter(|t| innermost(t.root_byte).is_some())
            .collect();
        // The writes whose base placement stands (`in_place`): every literal def and target.
        let in_literal: Vec<usize> = (0..defs.len())
            .filter(|&i| innermost(defs[i].start_byte).is_some())
            .collect();
        let writes: Vec<in_place::Write<'_>> = in_literal
            .iter()
            .map(|&i| (defs[i].start_byte, &defs[i].path.base))
            .chain(targets.iter().map(|t| (t.root_byte, &t.path.base)))
            .filter_map(|(byte, base)| {
                Some(in_place::Write {
                    byte,
                    base,
                    outer: outer_of(byte)?,
                })
            })
            .collect();
        let trusted = in_place::trusted(parsed, &writes);
        let (def_trusted, target_trusted) = trusted.split_at(in_literal.len());
        let mut no_kill = vec![false; defs.len()];
        for (&i, &kept) in in_literal.iter().zip(def_trusted) {
            no_kill[i] = !kept;
        }
        let mut entries = Vec::new();
        // Source 1: every literal def, with the path the producer recorded.
        for (&index, &modelled) in in_literal.iter().zip(def_trusted) {
            let def = &defs[index];
            if index >= n_recorded || def.alias_derived {
                continue;
            }
            let (Some(inner), Some(outer)) = (innermost(def.start_byte), outer_of(def.start_byte))
            else {
                continue;
            };
            let plain = !def.path.has_fields()
                && parsed
                    .tree
                    .root_node()
                    .descendant_for_byte_range(def.start_byte, def.start_byte)
                    .is_some_and(|n| {
                        n.kind() == "identifier"
                            && n.start_byte() == def.start_byte
                            && is_plain_write_site(n)
                    });
            entries.push(Entry {
                path: def.path.clone(),
                inner,
                outer,
                plain,
                fallback: false,
                def: Some(index),
                binding: None,
                modelled,
            });
        }
        // Source 2: the targets; one at the byte and path of a recorded def it shares that def's
        // trust.
        for (target, &kept) in targets.into_iter().zip(target_trusted) {
            let (Some(inner), Some(outer)) =
                (innermost(target.root_byte), outer_of(target.root_byte))
            else {
                continue;
            };
            let modelled = kept
                && defs[..n_recorded].iter().any(|d| {
                    !d.alias_derived && d.start_byte == target.root_byte && d.path == target.path
                });
            // A reassignment resolves at its root: a Go function body has no use before its
            // declaration, and a `:=` declaration is visible only after its statement.
            let binding = facts.binding_at(&target.path.base, target.root_byte);
            entries.push(Entry {
                path: target.path,
                inner,
                outer,
                plain: target.plain,
                fallback: target.fallback,
                def: None,
                binding: Some(binding),
                modelled,
            });
        }
        if entries.is_empty() {
            return None;
        }
        let creation = outermost
            .iter()
            .map(|literal| {
                let statement = creation_statement(*literal);
                (
                    (literal.start_byte(), literal.end_byte()),
                    (statement.start_byte(), statement.start_position().row + 1),
                )
            })
            .collect();
        Some(Self {
            parsed,
            owner,
            literals,
            no_kill,
            entries,
            jumps,
            loops,
            creation,
            lines: RefCell::new(HashMap::new()),
            structs: OnceCell::new(),
            root_types: RefCell::new(HashMap::new()),
            trace: trace_enabled(),
        })
    }

    /// Step 0: per def, whether it is a literal def (it gens but kills nothing).
    pub(super) fn no_kill(&self) -> &[bool] {
        &self.no_kill
    }

    /// L1: the edge has a literal def among its candidate defs, so the reaching sets do not decide
    /// it. Traced when it applies.
    pub(super) fn literal_source(&self, edge: &FlowEdge, candidates: &[usize]) -> bool {
        let source = candidates
            .iter()
            .any(|&c| self.no_kill.get(c).copied().unwrap_or(false));
        if source && self.trace {
            self.emit("L1", "literal-def", edge);
        }
        source
    }

    fn emit(&self, step: &str, why: &str, edge: &FlowEdge) {
        eprintln!(
            "go-literal\t{step}\t{why}\t{}\t{}\t{}@{}:{}\t{}@{}:{}",
            edge.from.file,
            edge.from.function,
            edge.from.path,
            edge.from.line,
            edge.from.start_byte,
            edge.to.path,
            edge.to.line,
            edge.to.start_byte,
        );
    }

    /// The binding of the write `w` is the binding of def `c`, under `same_def_binding`'s relation
    /// (equal ids, a flat fallback on either side, a type-switch alias group).
    fn binding_matches(&self, facts: &BindingFacts, c: usize, w: &Entry) -> bool {
        if let Some(i) = w.def {
            return facts.same_def_binding(c, i);
        }
        let Some(binding) = &w.binding else {
            return false;
        };
        let def = facts.binding_of_def(c);
        def == binding
            || matches!(def, BindingId::FlatFallback(_))
            || matches!(binding, BindingId::FlatFallback(_))
            || matches!(binding, BindingId::Declaration(d) if facts.def_reaches_declaration(c, *d))
    }

    /// Overlap of the write path `w` with `p` (same root spelling): O1 `affects`, or O2 promoted
    /// spellings not proved disjoint from this file.
    fn overlap(
        &self,
        facts: &BindingFacts,
        w: &AccessPath,
        p: &AccessPath,
        root: Option<&BindingId>,
    ) -> bool {
        if w.base != p.base {
            return false;
        }
        if super::def_buckets::affects(w, p) {
            return true;
        }
        if !w.has_fields() || !p.has_fields() || super::def_buckets::affects(p, w) {
            return false;
        }
        // Neither is a prefix of the other: find the first component that differs.
        let at = w
            .fields
            .iter()
            .zip(&p.fields)
            .position(|(a, b)| a != b)
            .expect("neither path is a prefix of the other");
        let (prefix, x, y) = (&w.fields[..at], &w.fields[at], &p.fields[at]);
        if prefix.iter().any(|f| f == ARRAY_FIELD) {
            return true;
        }
        let Some(binding @ BindingId::Declaration(declaration)) = root else {
            return true;
        };
        let key = (w.base.clone(), *declaration);
        let cached = self.root_types.borrow().get(&key).cloned();
        let root_type = cached.unwrap_or_else(|| {
            let found = fields::root_type(self.parsed, self.owner, facts, &w.base, binding);
            self.root_types.borrow_mut().insert(key, found.clone());
            found
        });
        let Some(root_type) = root_type else {
            return true;
        };
        let structs = self
            .structs
            .get_or_init(|| fields::StructTable::of_file(self.parsed));
        !structs.disjoint(&root_type, prefix, x, y)
    }

    /// The occurrences of `name` on `line` inside the owner, memoised.
    fn occurrences(&self, facts: &BindingFacts, name: &str, line: Line) -> Rc<Vec<Occurrence>> {
        if let Some(found) = self.lines.borrow().get(&(name.to_owned(), line)) {
            return found.clone();
        }
        let lo = self.parsed.line_start_byte(line);
        let hi = self.parsed.line_start_byte(line + 1);
        let mut list = Vec::new();
        let mut stack = vec![self.owner];
        while let Some(node) = stack.pop() {
            if node.end_byte() <= lo || node.start_byte() >= hi {
                continue;
            }
            if node.kind() == "identifier" {
                if node.start_byte() >= lo && self.parsed.node_text(&node) == name {
                    let byte = node.start_byte();
                    list.push(Occurrence {
                        byte,
                        binding: facts.binding_at(name, byte),
                        declaring: is_declaring_name(node),
                        storage: is_storage_access(node),
                        in_literal: self
                            .literals
                            .iter()
                            .copied()
                            .filter(|span| contains(*span, byte))
                            .min_by_key(|span| span.1 - span.0),
                    });
                }
                continue;
            }
            let mut cursor = node.walk();
            stack.extend(node.named_children(&mut cursor));
        }
        let list = Rc::new(list);
        self.lines
            .borrow_mut()
            .insert((name.to_owned(), line), list.clone());
        list
    }

    /// L2: the label of an edge from a def of direct code. Only an `exact` label moves.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn refine_outer(
        &self,
        label: FlowConfidence,
        edge: &FlowEdge,
        candidates: &[usize],
        defs: &[DefSite],
        facts: &BindingFacts,
        flat: impl FnOnce() -> bool,
    ) -> FlowConfidence {
        if !label.is_exact() || candidates.is_empty() || candidates.iter().any(|&c| self.no_kill[c])
        {
            return label;
        }
        let root = candidates
            .iter()
            .map(|&c| facts.binding_of_def(c))
            .find(|b| matches!(b, BindingId::Declaration(_)));
        let name = &edge.to.path.base;
        let on_use_line = self.occurrences(facts, name, edge.to.line);
        // (i) overlap with the use or the def path; (iii) the name occurs on the use line.
        if on_use_line.is_empty() {
            return label;
        }
        let spelled: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|w| {
                !(w.modelled && w.path == edge.to.path && w.path == edge.from.path)
                    && (self.overlap(facts, &w.path, &edge.to.path, root)
                        || self.overlap(facts, &w.path, &edge.from.path, root))
            })
            .collect();
        if spelled.is_empty() {
            return label;
        }
        // (ii) the write's binding is a candidate's, unless the edge was classified on the flat
        // sets, where the spelling alone decides.
        let flat = flat();
        let writes: Vec<&Entry> = spelled
            .into_iter()
            .filter(|w| {
                flat || candidates
                    .iter()
                    .any(|&c| self.binding_matches(facts, c, w))
            })
            .collect();
        for w in writes {
            // A use-line occurrence inside the write's innermost literal: the literal can run its
            // write before that read, and no certificate orders the two.
            let verdict = if on_use_line.iter().any(|o| contains(w.inner, o.byte)) {
                Err(Why::Inside)
            } else {
                self.certify(edge, candidates, defs, facts, w, &on_use_line)
            };
            if let Err(why) = verdict {
                if self.trace {
                    let direct = |p: &AccessPath| super::def_buckets::affects(&w.path, p);
                    let overlap = if direct(&edge.to.path) || direct(&edge.from.path) {
                        "O1"
                    } else {
                        "O2"
                    };
                    self.emit("L2", &format!("{why:?} overlap={overlap}"), edge);
                }
                return CFG_INCOMPLETE;
            }
        }
        label
    }

    /// The no-interference certificate for one write (S1, S2, O1, O2, O3).
    fn certify(
        &self,
        edge: &FlowEdge,
        candidates: &[usize],
        defs: &[DefSite],
        facts: &BindingFacts,
        w: &Entry,
        on_use_line: &[Occurrence],
    ) -> Result<(), Why> {
        if w.fallback {
            return Err(Why::Fallback);
        }
        // S1: one activation-local variable, read on the use line through direct occurrences.
        let name = &edge.to.path.base;
        for &c in candidates {
            if !matches!(facts.binding_of_def(c), BindingId::Declaration(_)) {
                return Err(Why::S1);
            }
            let resolves = |o: &Occurrence| match &o.binding {
                BindingId::Declaration(d) => {
                    *facts.binding_of_def(c) == o.binding || facts.def_reaches_declaration(c, *d)
                }
                _ => false,
            };
            if on_use_line
                .iter()
                .filter(|o| !o.declaring)
                .any(|o| !resolves(o) || o.in_literal.is_some())
            {
                return Err(Why::S1);
            }
        }
        if !facts.unclassified_binding_lines(name).is_empty() {
            return Err(Why::S1);
        }
        // S2: the variable itself.
        let plain_def = |def: &DefSite| {
            !def.path.has_fields()
                && self
                    .parsed
                    .tree
                    .root_node()
                    .descendant_for_byte_range(def.start_byte, def.start_byte)
                    .is_some_and(|n| {
                        n.kind() == "identifier"
                            && n.start_byte() == def.start_byte
                            && is_plain_write_site(n)
                    })
        };
        if edge.to.path.has_fields()
            || edge.from.path.has_fields()
            || w.path.has_fields()
            || !w.plain
            || !candidates.iter().all(|&c| plain_def(&defs[c]))
            || on_use_line.iter().any(|o| o.storage)
        {
            return Err(Why::S2);
        }
        if self.jumps {
            return Err(Why::O1);
        }
        let Some(&(creation_byte, creation_line)) = self.creation.get(&w.outer) else {
            return Err(Why::O2);
        };
        if creation_line <= edge.to.line {
            return Err(Why::O2);
        }
        if self.loops.iter().any(|(span, (first, last))| {
            contains(*span, creation_byte) && *first <= edge.to.line && edge.to.line <= *last
        }) {
            return Err(Why::O3);
        }
        Ok(())
    }

    /// R: an admitted recall edge from the contribution `d` to a read at `read_byte`. Only an
    /// `exact` label moves; there is no certificate (a contribution is a field path).
    pub(super) fn refine_recall(
        &self,
        label: FlowConfidence,
        edge: &FlowEdge,
        d: usize,
        defs: &[DefSite],
        facts: &BindingFacts,
    ) -> FlowConfidence {
        if !label.is_exact() {
            return label;
        }
        let contribution = &defs[d].path;
        let root = facts.binding_of_def(d);
        let moved = self.entries.iter().any(|w| {
            !contains(w.inner, edge.to.start_byte)
                && self.binding_matches(facts, d, w)
                && self.overlap(facts, &w.path, contribution, Some(root))
        });
        if !moved {
            return label;
        }
        if self.trace {
            self.emit("R", "recall", edge);
        }
        CFG_INCOMPLETE
    }
}

/// The nearest statement ancestor of an outermost literal, projected to the enclosing `select` or
/// `switch` when the literal lies in a case header (its operands are evaluated on entry, before any
/// arm, whatever the source order of the arms).
fn creation_statement(literal: Node<'_>) -> Node<'_> {
    if let Some(statement) = in_place::case_header_statement(literal) {
        return statement;
    }
    let mut node = literal;
    while let Some(parent) = node.parent() {
        if is_statement(parent.kind()) {
            return parent;
        }
        if matches!(parent.kind(), "function_declaration" | "method_declaration") {
            break;
        }
        node = parent;
    }
    node
}

/// The edge was classified on the flat reaching sets (`classify_edge`'s `lookup_uncertain ||
/// construct_uncertain`): the spelling alone then relates a write to the edge.
#[allow(clippy::too_many_arguments)]
pub(super) fn flat_classified(
    parsed: &ParsedFile,
    edge: &FlowEdge,
    candidates: &[usize],
    facts: &BindingFacts,
    statements: &mut StatementLookup<'_>,
    line_index: &BTreeMap<Line, usize>,
    mapped_defs: &[Option<usize>],
    paths: &mut Reachability<'_>,
) -> bool {
    if candidates
        .iter()
        .any(|&index| facts.lookup_requires_flat_fallback(parsed, edge, index))
    {
        return true;
    }
    let Some(use_node) = statements
        .get(edge.to.line)
        .and_then(|line| line_index.get(&line).copied())
    else {
        return false;
    };
    facts
        .unclassified_binding_lines(&edge.to.path.base)
        .into_iter()
        .filter_map(|line| statements.get(line))
        .filter_map(|line| line_index.get(&line).copied())
        .any(|construct| {
            candidates.iter().any(|&index| {
                mapped_defs[index].is_some_and(|def_node| {
                    paths.path_exists(def_node, construct)
                        && paths.reaches_target(construct, use_node)
                })
            })
        })
}

/// L2 over one owner's edges: the identity when the owner has no facts.
pub(super) struct L2<'r, 'a> {
    lits: Option<&'r GoLiteralWrites<'a>>,
    defs: &'r [DefSite],
    mapped_defs: &'r [Option<usize>],
    facts: &'r BindingFacts,
    line_index: &'r BTreeMap<Line, usize>,
}

impl<'r, 'a> L2<'r, 'a> {
    pub(super) fn new(
        lits: Option<&'r GoLiteralWrites<'a>>,
        defs: &'r [DefSite],
        mapped_defs: &'r [Option<usize>],
        facts: &'r BindingFacts,
        line_index: &'r BTreeMap<Line, usize>,
    ) -> Self {
        Self {
            lits,
            defs,
            mapped_defs,
            facts,
            line_index,
        }
    }

    /// The label of one edge after L2. `paths` and `statements` are the owner's, for the
    /// flat-classification test (`flat_classified`) when a write is related by spelling.
    pub(super) fn refine(
        &self,
        label: FlowConfidence,
        edge: &FlowEdge,
        candidates: &[usize],
        statements: &mut StatementLookup<'_>,
        paths: &mut Reachability<'_>,
    ) -> FlowConfidence {
        let Some(lits) = self.lits else {
            return label;
        };
        let (parsed, facts, defs) = (lits.parsed, self.facts, self.defs);
        lits.refine_outer(label, edge, candidates, defs, facts, || {
            flat_classified(
                parsed,
                edge,
                candidates,
                facts,
                statements,
                self.line_index,
                self.mapped_defs,
                paths,
            )
        })
    }
}

#[cfg(test)]
thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` with every change of A1 switched off on this thread, for the gate tests that compare
/// the two arms on one tree: the literal-write facts (Step 0, L1, L2, R) and the Go selector-operand
/// descent of the capture collector (`capture::without_go_operands`), so the arm is the merge base's
/// Go labelling. The producer must run on this thread.
#[cfg(test)]
pub(crate) fn without<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            OFF.with(|off| off.set(self.0));
        }
    }
    let _reset = Reset(OFF.with(|off| off.replace(true)));
    super::capture::without_go_operands(f)
}

#[cfg(test)]
#[path = "go_literal_writes_fold1_tests.rs"]
mod fold1_tests;
#[cfg(test)]
#[path = "go_literal_writes_fold2_tests.rs"]
mod fold2_tests;
#[cfg(test)]
#[path = "go_literal_writes_more_tests.rs"]
mod more_tests;
#[cfg(test)]
#[path = "go_literal_writes_tests.rs"]
mod tests;
