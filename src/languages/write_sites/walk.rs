//! The grammar-generic value walk and the lowering of a [`SiteShape`] into a [`WriteSite`]. The
//! walk enters each child through its slot's class in the generated table (or the language's
//! `rule` for a slot classified by position or context) and asks the language's `leaf` function
//! for each name token; a slot the table does not hold makes every token below `Unknown`.
use super::{
    FeedRole, FeedVerdict, FileCx, LeafVerdict, NotFeedsReason, Pair, RoleSet, SiteShape,
    SiteTarget, SlotClass, Table, TargetShape, ValueRead, ValueShape, WriteSite, UNKNOWN_CALLBACK,
    UNKNOWN_ERROR,
};
use tree_sitter::Node;

/// Named non-extra children of `node`, in order.
pub(crate) fn named_children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|c| !c.is_extra())
        .collect()
}

#[derive(Clone, Copy)]
struct State {
    role: Option<FeedRole>,
    path: RoleSet,
    /// Inside a callee chain whose role is not set yet.
    chain: bool,
    /// A call lies on the path (its callee or its arguments).
    call: bool,
    /// This node is the direct callee of a call.
    direct_callee: bool,
    /// A structural (non-value) slot lies on the path.
    structural: bool,
    stop: Option<FeedVerdict>,
}

impl State {
    fn root(imposed: Option<FeedRole>) -> Self {
        let mut path = RoleSet::default();
        if let Some(role) = imposed {
            path.insert(role);
        }
        Self {
            role: imposed,
            path,
            chain: false,
            call: false,
            direct_callee: false,
            structural: false,
            stop: None,
        }
    }

    fn uniform(verdict: FeedVerdict) -> Self {
        Self {
            stop: Some(verdict),
            ..Self::root(None)
        }
    }

    fn set_role(&mut self, role: FeedRole) {
        if self.chain {
            // DESIGN 4.1 / brief 5.1: in a callee chain an argument list is Argument, an index Key,
            // any other expression is walked with Receiver preset.
            self.chain = false;
            self.role = Some(match role {
                FeedRole::Argument | FeedRole::Key => role,
                _ => FeedRole::Receiver,
            });
        } else if self.role.is_none() {
            self.role = Some(role);
        }
        self.path.insert(role);
    }

    fn enter(self, class: SlotClass) -> Self {
        use NotFeedsReason::{ControlTest, DiscardedSlot, NotARead, SiteSlot};
        let mut s = self;
        s.direct_callee = false;
        let stop = |reason| Some(FeedVerdict::NotFeeds(reason));
        match class {
            SlotClass::Same => {}
            SlotClass::Role(role) => s.set_role(role),
            SlotClass::Arguments => {
                s.set_role(FeedRole::Argument);
                s.call = true;
            }
            SlotClass::Callee => {
                s.chain = s.role.is_none();
                s.call = true;
                s.direct_callee = true;
            }
            SlotClass::Object => {
                if !s.chain {
                    s.set_role(FeedRole::Member);
                }
            }
            SlotClass::Structural => s.structural = true,
            SlotClass::Deferred => {
                s.stop = Some(if s.call || s.chain {
                    FeedVerdict::Unknown(UNKNOWN_CALLBACK)
                } else {
                    FeedVerdict::NotFeeds(NotFeedsReason::ClosureValue)
                });
            }
            SlotClass::Label | SlotClass::Declared => s.stop = stop(NotARead),
            SlotClass::Test => s.stop = stop(ControlTest),
            SlotClass::Discarded => s.stop = stop(DiscardedSlot),
            SlotClass::NestedTarget => s.stop = stop(SiteSlot),
            SlotClass::Undecided(tag) | SlotClass::Rule(tag) => {
                s.stop = Some(FeedVerdict::Unknown(tag))
            }
        }
        s
    }
}

struct Walker<'a> {
    table: &'static Table,
    source: &'a [u8],
    cx: &'a FileCx,
    out: Vec<ValueRead>,
}

impl Walker<'_> {
    fn push(&mut self, node: Node<'_>, verdict: FeedVerdict, path: RoleSet, callee: bool) {
        self.out.push(ValueRead {
            span: node.start_byte()..node.end_byte(),
            verdict,
            path,
            callee_name: callee,
        });
    }

    /// Every name token below `node` (itself included) gets `verdict`.
    fn uniform(&mut self, node: Node<'_>, verdict: FeedVerdict, path: RoleSet) {
        if node.is_extra() {
            return;
        }
        if self.table.is_name_leaf(node, self.source, self.cx) {
            self.push(node, verdict, path, false);
            return;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.uniform(child, verdict, path);
        }
    }

    fn walk(&mut self, node: Node<'_>, st: State) {
        if node.is_extra() {
            return;
        }
        if let Some(verdict) = st.stop {
            return self.uniform(node, verdict, st.path);
        }
        if node.is_error() || node.is_missing() {
            return self.uniform(node, FeedVerdict::Unknown(UNKNOWN_ERROR), st.path);
        }
        if !node.is_named() {
            return;
        }
        if let Some(class) = self.table.leaf_class(node.kind()) {
            return self.leaf(node, class, st);
        }
        let mut cursor = node.walk();
        if !cursor.goto_first_child() {
            return;
        }
        let mut index = 0;
        loop {
            let child = cursor.node();
            if child.is_named() && !child.is_extra() {
                let field = cursor.field_name().unwrap_or("*");
                let class = match self.table.slot(node.kind(), field, child.kind()) {
                    Some(SlotClass::Rule(name)) => {
                        (self.table.rule)(name, node, child, index, self.source, self.cx)
                    }
                    Some(class) => class,
                    // No row: the walk abstains below (a runtime shape the grammar does not list).
                    None => SlotClass::Undecided(node.kind()),
                };
                self.walk(child, st.enter(class));
                index += 1;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }

    fn leaf(&mut self, node: Node<'_>, class: super::LeafClass, st: State) {
        let callee = st.direct_callee;
        match (self.table.leaf)(node, class, self.source, self.cx) {
            LeafVerdict::Skip => {}
            LeafVerdict::NotRead => {
                let verdict = FeedVerdict::NotFeeds(NotFeedsReason::NotARead);
                self.push(node, verdict, st.path, callee)
            }
            LeafVerdict::Unknown(tag) => {
                self.push(node, FeedVerdict::Unknown(tag), st.path, callee)
            }
            LeafVerdict::Read if st.structural => {
                self.push(node, FeedVerdict::Unknown("structural"), st.path, callee)
            }
            LeafVerdict::Read => {
                let role = st.role.unwrap_or(if st.chain {
                    FeedRole::Receiver
                } else {
                    FeedRole::Copy
                });
                let mut path = st.path;
                path.insert(role);
                self.push(node, FeedVerdict::Feeds(role), path, st.direct_callee);
            }
        }
    }

    fn take(&mut self) -> Vec<ValueRead> {
        let mut reads = std::mem::take(&mut self.out);
        reads.sort_by_key(|r| (r.span.start, r.span.end));
        reads
    }
}

fn span(node: Node<'_>) -> std::ops::Range<usize> {
    node.start_byte()..node.end_byte()
}

/// Lower one target: its receiver, keys and self-read become `own` reads.
fn lower_target(
    w: &mut Walker<'_>,
    target: &TargetShape<'_>,
    group: Option<u32>,
    unknown: Option<&'static str>,
) -> SiteTarget {
    let operand = {
        let mut p = RoleSet::default();
        p.insert(FeedRole::Operand);
        p
    };
    let receiver_verdict = match target.unknown {
        Some(tag) => FeedVerdict::Unknown(tag),
        None => FeedVerdict::NotFeeds(NotFeedsReason::OwnReceiver),
    };
    for node in &target.receiver {
        if target.self_read {
            // The receiver is read: walk it by the value rules, so a field name, a keyword label
            // or a type name in it stays a non-read.
            w.walk(*node, State::root(Some(FeedRole::Operand)));
        } else {
            w.uniform(*node, receiver_verdict, RoleSet::default());
        }
    }
    for key in &target.keys {
        w.walk(*key, State::root(Some(FeedRole::Key)));
    }
    if target.self_read {
        if let Some(base) = target.base {
            if !w.out.iter().any(|r| r.span == span(base)) {
                w.push(base, FeedVerdict::Feeds(FeedRole::Operand), operand, false);
            }
        }
    }
    let own = w.take();
    SiteTarget {
        span: span(target.node),
        base: target.base.map(span),
        group,
        own,
        unknown,
    }
}

fn lower_pair(w: &mut Walker<'_>, pair: &Pair<'_>, site: &mut WriteSite, end: &mut usize) {
    for t in &pair.targets {
        *end = (*end).max(t.node.end_byte());
    }
    let (group, unknown) = match &pair.value {
        ValueShape::None => (None, None),
        ValueShape::Unknown(tag) => {
            site.groups.push(Vec::new());
            (Some(site.groups.len() as u32 - 1), Some(*tag))
        }
        ValueShape::Expr { root, imposed } => {
            *end = (*end).max(root.end_byte());
            w.walk(*root, State::root(*imposed));
            site.groups.push(w.take());
            (Some(site.groups.len() as u32 - 1), None)
        }
        ValueShape::Parts { roots, imposed } => {
            for root in roots {
                *end = (*end).max(root.end_byte());
                w.walk(*root, State::root(*imposed));
            }
            site.groups.push(w.take());
            (Some(site.groups.len() as u32 - 1), None)
        }
        ValueShape::Uniform { roots, verdict } => {
            for root in roots {
                *end = (*end).max(root.end_byte());
                w.walk(*root, State::uniform(*verdict));
            }
            site.groups.push(w.take());
            (Some(site.groups.len() as u32 - 1), None)
        }
    };
    for t in &pair.targets {
        let lowered = lower_target(w, t, group, unknown);
        site.targets.push(lowered);
    }
}

/// Lower a shape into owned data.
pub(super) fn lower(
    table: &'static Table,
    shape: &SiteShape<'_>,
    source: &[u8],
    cx: &FileCx,
) -> WriteSite {
    let node = shape.node;
    let mut w = Walker {
        table,
        source,
        cx,
        out: Vec::new(),
    };
    let mut site = WriteSite {
        kind: node.kind(),
        span: node.start_byte()..node.start_byte(),
        node_span: span(node),
        targets: Vec::new(),
        groups: Vec::new(),
        unknown: if node.has_error() {
            Some(UNKNOWN_ERROR)
        } else {
            shape.unknown
        },
        remote: shape
            .remote
            .iter()
            .map(|(n, tag)| (span(*n), *tag))
            .collect(),
        candidates: shape.candidates.clone(),
        region: shape.region.clone(),
    };
    let mut end = node.start_byte();
    for pair in &shape.pairs {
        lower_pair(&mut w, pair, &mut site, &mut end);
    }
    site.span = node.start_byte()..end.min(node.end_byte()).max(node.start_byte());
    site
}

/// Every site of the tree, pre-order (source order of the site nodes).
pub(super) fn collect_sites(
    table: &'static Table,
    root: Node<'_>,
    source: &[u8],
    cx: &FileCx,
) -> Vec<WriteSite> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if let Some(shape) = (table.site)(node, source, cx) {
            out.push(lower(table, &shape, source, cx));
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}
