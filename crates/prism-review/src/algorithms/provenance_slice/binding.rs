//! Python provenance origins matched by binding, not by spelling (S1b, Refs #1085).
//!
//! Every occurrence of the name on a diff line is resolved at its own position, and the line's
//! binding is the union over its reads; a line that only stores the name uses its stores and
//! formal declarations, and a line that only labels it (an attribute name, a keyword label, a
//! `def` name) uses the labels. A formal's name in a parameter list is a declaration: it binds
//! to that formal's Def and is never a read. A store binds to its own Def. A read is looked up
//! the way Python looks it up: in the callables whose body holds it, innermost first (a
//! default, an annotation or a decorator is evaluated in the enclosing scope; a class body is
//! never a scope for a method), then at module level. At each level the candidates are the
//! unkilled reaching Defs of the name's Uses on the line and the name's Defs in a statement
//! that runs before the read on the line, kept only when they belong to that level. The first
//! level with a candidate, or that binds the name itself (a Def directly in it or a formal of
//! that name), decides. A level that declares the name `nonlocal` adds its own reaching Defs
//! and passes the lookup outwards, unless a plain write in its own body dominates the read; a
//! level that declares it `global` decides with its own reaching Defs and, unless such a write
//! dominates the read, the module binding: the module-level statements that bind the name and
//! every write under `global` in any function (flow-insensitive). A name free in every
//! enclosing callable is bound the same way.
//!
//! A candidate whose assignment reads the same name on its right-hand side (`v = v + 1`,
//! `v += 1`, `v = v.strip()`, `v = f(v)`, `(v := f(v))`) is followed through the reaching Defs
//! of that read, up to [`MAX_HOPS`] hops; the origins found are a union. A call's result is
//! taken to derive from its same-name argument, whatever the callee does.
//!
//! `function_param` needs a read that reaches a formal's Def (through those hops), or, when the
//! read has no DataFlow candidate at all, a formal of the deciding callable that nothing in it
//! rebinds.

use super::scope::{self, Directive, Role};
use prism::access_path::AccessPath;
use prism::ast::ParsedFile;
use prism::cpg::{CpgContext, FlowConfidence, FlowDoubt};
use prism::data_flow::{VarAccessKind, VarLocation};
use prism::finding_confidence::EvidenceHop;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use tree_sitter::Node;

/// The longest rebinding chain followed from a bound definition.
const MAX_HOPS: usize = 8;

/// The definitions a Python name on a line is bound to.
pub(super) struct Binding {
    /// Candidate origin definitions, sorted; module-level statements appear as Defs of `<module>`.
    pub defs: Vec<VarLocation>,
    /// Owner keys of the levels that decided; `None` when no level did.
    pub owners: Option<BTreeSet<usize>>,
    /// A formal that a read reaches: its Def (through rebinding hops) or, when the read has no
    /// DataFlow endpoint, a formal of the deciding callable that nothing in it rebinds.
    pub formal: Option<Formal>,
    /// For each candidate reached through DataFlow edges, the hops from it to the read.
    pub paths: BTreeMap<VarLocation, Vec<EvidenceHop>>,
}

/// How an occurrence takes part in the binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Read,
    Write,
    Label,
}

/// A formal reached by a read, and the `def` (or `lambda`) line of its callable.
pub(super) struct Formal {
    /// The formal's Def, when the DataFlow graph holds the hop to the read.
    pub def: Option<VarLocation>,
    pub line: usize,
}

/// A candidate definition, how it was reached, and whether a read reached it.
struct Found {
    def: VarLocation,
    path: Option<Vec<EvidenceHop>>,
    by_read: bool,
}

#[derive(Default)]
struct Acc {
    defs: BTreeSet<VarLocation>,
    read_reached: BTreeSet<VarLocation>,
    paths: BTreeMap<VarLocation, Vec<EvidenceHop>>,
    owners: BTreeSet<usize>,
    /// `def` lines of callables whose unrebound formal a read without DataFlow candidates reaches.
    unrebound_formals: BTreeSet<usize>,
}

/// One Python file's binding context; caches line anchors, the file's Defs and module bindings.
pub(super) struct PyFile<'c, 'a> {
    ctx: &'c CpgContext<'a>,
    parsed: &'c ParsedFile,
    file: &'c str,
    anchors: RefCell<HashMap<usize, Vec<VarLocation>>>,
    file_defs: RefCell<HashMap<String, Vec<VarLocation>>>,
    module_defs: RefCell<HashMap<String, Vec<VarLocation>>>,
    directives: RefCell<HashMap<(usize, String), Directive>>,
}

impl<'c, 'a> PyFile<'c, 'a> {
    pub(super) fn new(ctx: &'c CpgContext<'a>, parsed: &'c ParsedFile, file: &'c str) -> Self {
        Self {
            ctx,
            parsed,
            file,
            anchors: RefCell::default(),
            file_defs: RefCell::default(),
            module_defs: RefCell::default(),
            directives: RefCell::default(),
        }
    }

    /// Bind the occurrences of `name` on `line` and take the union: its reads when the line reads
    /// it, else its writes and formal declarations, else its labels.
    pub(super) fn bind(&self, line: usize, name: &str) -> Binding {
        let mut acc = Acc::default();
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        let mut labels = Vec::new();
        for occ in self
            .parsed
            .identifiers_on_line(line)
            .into_iter()
            .filter(|node| self.parsed.node_text(node) == name)
        {
            match scope::role(&occ) {
                Role::Formal(callable) => writes.push((occ, Some(callable))),
                Role::Label => labels.push(occ),
                Role::Value if scope::is_store_target(&occ) => writes.push((occ, None)),
                Role::Value => reads.push(occ),
            }
        }
        if !reads.is_empty() {
            for occ in &reads {
                self.bind_value(occ, line, name, Mode::Read, &mut acc);
            }
        } else if !writes.is_empty() {
            for (occ, formal_of) in &writes {
                match formal_of {
                    Some(callable) => self.bind_formal(occ, callable, name, &mut acc),
                    None => self.bind_value(occ, line, name, Mode::Write, &mut acc),
                }
            }
        } else {
            for occ in &labels {
                self.bind_value(occ, line, name, Mode::Label, &mut acc);
            }
        }
        let formal = acc
            .read_reached
            .iter()
            .find_map(|def| {
                scope::formal_definition_callable(self.parsed, def.start_byte, def.end_byte)
                    .filter(|callable| owner_key(self.parsed, callable) == def.function_start_line)
                    .map(|callable| Formal {
                        def: Some(def.clone()),
                        line: self.parsed.node_line_range(&callable).0,
                    })
            })
            .or_else(|| {
                acc.unrebound_formals
                    .first()
                    .map(|&line| Formal { def: None, line })
            });
        Binding {
            defs: acc.defs.into_iter().collect(),
            owners: (!acc.owners.is_empty()).then_some(acc.owners),
            formal,
            paths: acc.paths,
        }
    }

    /// A formal's name in a parameter list binds to that formal's Def; it is never a read.
    fn bind_formal(&self, occ: &Node<'_>, callable: &Node<'_>, name: &str, acc: &mut Acc) {
        let key = owner_key(self.parsed, callable);
        let found = self
            .file_defs(name)
            .into_iter()
            .filter(|def| def.function_start_line == key && def.start_byte == occ.start_byte())
            .map(|def| Found {
                def,
                path: None,
                by_read: false,
            })
            .collect();
        self.finish(found, Some(key), name, acc);
    }

    fn bind_value(&self, occ: &Node<'_>, line: usize, name: &str, mode: Mode, acc: &mut Acc) {
        let levels = scope::levels(occ);
        if mode == Mode::Write {
            // A store binds in the scope it runs in (or the one its directive names): its own Def.
            if let Some(level) = levels.first() {
                let key = owner_key(self.parsed, level);
                let own = self.reaching(level, key, line, name, occ, mode);
                self.finish(own, Some(key), name, acc);
            }
            return;
        }
        let is_read = mode == Mode::Read;
        let mut carried = Vec::new();
        for level in &levels {
            let key = owner_key(self.parsed, level);
            let own = self.reaching(level, key, line, name, occ, mode);
            let dominated = || scope::dominating_write(level, self.parsed, occ.start_byte(), name);
            match self.directive(level, name) {
                Directive::Global => {
                    carried.extend(own);
                    if !dominated() {
                        carried.extend(self.module_found(name, is_read));
                    }
                    return self.finish(carried, Some(key), name, acc);
                }
                Directive::Nonlocal => {
                    carried.extend(own);
                    if dominated() {
                        return self.finish(carried, Some(key), name, acc);
                    }
                }
                Directive::None => {
                    if !own.is_empty() {
                        carried.extend(own);
                        return self.finish(carried, Some(key), name, acc);
                    }
                    if self.binds(level, key, name) {
                        if is_read && carried.is_empty() && self.unrebound_formal(level, key, name)
                        {
                            acc.unrebound_formals
                                .insert(self.parsed.node_line_range(level).0);
                        }
                        return self.finish(carried, Some(key), name, acc);
                    }
                }
            }
        }
        if !levels.is_empty() {
            carried.extend(self.module_found(name, is_read));
        }
        self.finish(carried, None, name, acc)
    }

    /// The candidates of one level for an occurrence. A read takes the unkilled reaching Defs in
    /// the level of the name's Uses on the line and the Defs in the level of a statement before
    /// it on the line; a store takes its own Def; a label takes both, every Def on the line.
    fn reaching(
        &self,
        level: &Node<'_>,
        key: usize,
        line: usize,
        name: &str,
        occ: &Node<'_>,
        mode: Mode,
    ) -> Vec<Found> {
        let mut out = Vec::new();
        for anchor in self
            .anchors(line, name)
            .into_iter()
            .filter(|anchor| anchor.function_start_line == key)
        {
            match anchor.kind {
                VarAccessKind::Def => {
                    let wanted = match mode {
                        Mode::Read => {
                            anchor.start_byte == anchor.end_byte
                                || scope::runs_before(
                                    self.parsed,
                                    anchor.start_byte,
                                    anchor.end_byte,
                                    occ,
                                )
                        }
                        Mode::Write => anchor.start_byte == occ.start_byte(),
                        Mode::Label => true,
                    };
                    if wanted && self.directly_in(level, key, &anchor, name) {
                        out.push(Found {
                            def: anchor,
                            path: None,
                            by_read: false,
                        });
                    }
                }
                VarAccessKind::Use if mode != Mode::Write => {
                    for (pred, hop) in self.live_preds(&anchor, name) {
                        if self.directly_in(level, key, &pred, name) {
                            out.push(Found {
                                def: pred,
                                path: Some(vec![hop]),
                                by_read: mode == Mode::Read,
                            });
                        }
                    }
                }
                VarAccessKind::Use => {}
            }
        }
        out
    }

    /// The Defs of `name` with an edge into `use_loc` that is not labelled killed, with that hop.
    fn live_preds(&self, use_loc: &VarLocation, name: &str) -> Vec<(VarLocation, EvidenceHop)> {
        let dfg = &self.ctx.cpg.dfg;
        let Some(preds) = dfg.predecessors(use_loc) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for pred in preds.iter() {
            if pred.kind != VarAccessKind::Def || pred.path.base != name {
                continue;
            }
            let Some(confidence) = dfg.label(pred, use_loc) else {
                continue;
            };
            if matches!(
                confidence,
                FlowConfidence::NameOnly(FlowDoubt::Killed { .. })
            ) {
                continue;
            }
            let hop = EvidenceHop::DataFlow {
                from: pred.clone(),
                to: use_loc.clone(),
                confidence,
            };
            out.push((pred.clone(), hop));
        }
        out
    }

    /// Record a level's decision and follow each candidate's rebinding chain.
    fn finish(&self, found: Vec<Found>, key: Option<usize>, name: &str, acc: &mut Acc) {
        acc.owners.extend(key);
        let mut queue: VecDeque<(Found, usize)> = found.into_iter().map(|f| (f, 0)).collect();
        while let Some((found, depth)) = queue.pop_front() {
            let newly_read = found.by_read && acc.read_reached.insert(found.def.clone());
            if let Some(path) = &found.path {
                acc.paths
                    .entry(found.def.clone())
                    .or_insert_with(|| path.clone());
            }
            let new_def = acc.defs.insert(found.def.clone());
            if !(new_def || newly_read) || depth >= MAX_HOPS {
                continue;
            }
            queue.extend(
                self.rebinding_hops(&found, name)
                    .into_iter()
                    .map(|next| (next, depth + 1)),
            );
        }
    }

    /// The Defs that reach the same-name reads on a candidate's right-hand side, in its scope.
    fn rebinding_hops(&self, found: &Found, name: &str) -> Vec<Found> {
        let def = &found.def;
        if def.function_start_line == 0 || def.start_byte == def.end_byte {
            return Vec::new();
        }
        let scope = self.resolved_scope(def.start_byte, def.end_byte, name);
        let mut out = Vec::new();
        for read in scope::rebinding_reads(self.parsed, def.start_byte, def.end_byte, name) {
            let read_line = read.start_position().row + 1;
            for anchor in self.anchors(read_line, name).into_iter().filter(|anchor| {
                anchor.kind == VarAccessKind::Use
                    && anchor.function_start_line == def.function_start_line
                    && anchor.function == def.function
            }) {
                for (pred, hop) in self.live_preds(&anchor, name) {
                    let same_scope = pred.function_start_line == def.function_start_line
                        && pred.function == def.function
                        && (pred.start_byte == pred.end_byte
                            || self
                                .resolved_scope(pred.start_byte, pred.end_byte, name)
                                .map(|n| n.id())
                                == scope.map(|n| n.id()));
                    if !same_scope {
                        continue;
                    }
                    let path = found.path.as_ref().map(|path| {
                        let mut path = path.clone();
                        path.push(hop.clone());
                        path
                    });
                    out.push(Found {
                        def: pred,
                        path: path.or_else(|| Some(vec![hop])),
                        by_read: found.by_read,
                    });
                }
            }
        }
        out
    }

    /// The module binding of `name`: module-level statements that bind it and writes made under
    /// `global` in any function.
    fn module_found(&self, name: &str, by_read: bool) -> Vec<Found> {
        self.module_defs(name)
            .into_iter()
            .map(|def| Found {
                def,
                path: None,
                by_read,
            })
            .collect()
    }

    fn module_defs(&self, name: &str) -> Vec<VarLocation> {
        if let Some(defs) = self.module_defs.borrow().get(name) {
            return defs.clone();
        }
        let mut defs: Vec<VarLocation> = scope::module_bindings(self.parsed, name)
            .into_iter()
            .map(|id| VarLocation {
                file: self.file.to_string(),
                function: "<module>".to_string(),
                function_start_line: 0,
                line: id.start_position().row + 1,
                path: AccessPath::simple(name),
                start_byte: id.start_byte(),
                end_byte: id.end_byte(),
                kind: VarAccessKind::Def,
            })
            .collect();
        defs.extend(self.file_defs(name).into_iter().filter(|def| {
            def.start_byte != def.end_byte
                && scope::scope_at(self.parsed, def.start_byte, def.end_byte).is_some_and(
                    |callable| {
                        owner_key(self.parsed, &callable) == def.function_start_line
                            && self.directive(&callable, name) == Directive::Global
                    },
                )
        }));
        self.module_defs
            .borrow_mut()
            .insert(name.to_string(), defs.clone());
        defs
    }

    /// Whether `level` binds `name` itself: a Def directly in it, or a formal of that name.
    fn binds(&self, level: &Node<'_>, key: usize, name: &str) -> bool {
        self.file_defs(name)
            .iter()
            .any(|def| self.directly_in(level, key, def, name))
            || self
                .parsed
                .function_parameter_names(level)
                .iter()
                .any(|formal| formal == name)
    }

    /// Whether `name` is a formal of `level` that nothing in `level` rebinds: no Def of it in the
    /// level but a formal's own, and no store of it in the level's body (nested scopes aside).
    fn unrebound_formal(&self, level: &Node<'_>, key: usize, name: &str) -> bool {
        if !self
            .parsed
            .function_parameter_names(level)
            .iter()
            .any(|formal| formal == name)
        {
            return false;
        }
        let rebound = self.file_defs(name).iter().any(|def| {
            self.directly_in(level, key, def, name)
                && scope::formal_definition_callable(self.parsed, def.start_byte, def.end_byte)
                    .is_none_or(|callable| callable.id() != level.id())
        });
        !rebound && !scope::stores_in_body(level, self.parsed, name)
    }

    /// A location of `level`'s owner whose scope, passing through callables that declare the
    /// name `nonlocal`, is `level`; a location with an empty span is judged by its owner alone.
    fn directly_in(&self, level: &Node<'_>, key: usize, loc: &VarLocation, name: &str) -> bool {
        if loc.function_start_line != key {
            return false;
        }
        if loc.start_byte == loc.end_byte {
            return true;
        }
        let mut scope = scope::scope_at(self.parsed, loc.start_byte, loc.end_byte);
        while let Some(current) = scope {
            if current.id() == level.id() {
                return true;
            }
            if self.directive(&current, name) != Directive::Nonlocal {
                return false;
            }
            scope = scope::levels(&current).into_iter().next();
        }
        false
    }

    /// The scope a span is evaluated in for `name`: callables that declare it `nonlocal` pass
    /// the binding to the callable around them.
    fn resolved_scope(&self, start: usize, end: usize, name: &str) -> Option<Node<'c>> {
        let mut scope = scope::scope_at(self.parsed, start, end)?;
        while self.directive(&scope, name) == Directive::Nonlocal {
            scope = scope::levels(&scope).into_iter().next()?;
        }
        Some(scope)
    }

    fn directive(&self, callable: &Node<'_>, name: &str) -> Directive {
        *self
            .directives
            .borrow_mut()
            .entry((callable.id(), name.to_string()))
            .or_insert_with(|| scope::directive(callable, self.parsed, name))
    }

    fn anchors(&self, line: usize, name: &str) -> Vec<VarLocation> {
        let mut cache = self.anchors.borrow_mut();
        let all = cache.entry(line).or_insert_with(|| {
            self.ctx
                .cpg
                .nodes_at(self.file, line)
                .into_iter()
                .filter_map(|node| self.ctx.cpg.to_var_location(node))
                .collect()
        });
        all.iter()
            .filter(|loc| loc.path.base == name)
            .cloned()
            .collect()
    }

    fn file_defs(&self, name: &str) -> Vec<VarLocation> {
        self.file_defs
            .borrow_mut()
            .entry(name.to_string())
            .or_insert_with(|| self.ctx.cpg.all_defs_of(self.file, name))
            .clone()
    }
}

/// The DFG owner key of a level: its start line, the decorator's line for a decorated `def`.
pub(super) fn owner_key(parsed: &ParsedFile, level: &Node<'_>) -> usize {
    let owner = match level.parent() {
        Some(parent) if parent.kind() == "decorated_definition" => parent,
        _ => *level,
    };
    parsed.node_line_range(&owner).0
}
