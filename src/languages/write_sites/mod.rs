//! Write sites and the FEEDS relation (track stmt-span, slice S0a; design of record #1093).
//!
//! A write site is a syntax node that writes one or more targets from a value (`t = v`, `for t in
//! v`, `t := v`, a formal without a default). For every name token of a file and every target of a
//! site, [`WriteSite::verdict`] answers three-valued: the token FEEDS the target (with the role of
//! the first non-transparent construct below the value root), provably does NOT feed it (with a
//! reason), or nothing is proved (`Unknown`, today's line rule stands).
//!
//! This module is grammar-generic: each table language supplies a [`Table`] (a closed kind list
//! checked against the grammar's `node-types.json` by the census test, a `site` function that
//! shapes a site and a `step` function that says how a value walk enters each kind). It reads no
//! graph and changes no output; S0a uses it only for the `PRISM_VALUE_FEED_TRACE` trace.
use crate::languages::Language;
use std::ops::Range;
use tree_sitter::Node;

mod go;
mod js_ts;
mod python;
mod walk;

pub(crate) use walk::children_by;

#[cfg(test)]
pub(crate) mod census;
#[cfg(test)]
mod census_negative_tests;
#[cfg(test)]
mod census_tests;
#[cfg(test)]
mod cert_tests;
#[cfg(test)]
mod go_forms_tests;
#[cfg(test)]
mod go_tests;
#[cfg(test)]
mod js_ts_tests;
#[cfg(test)]
mod python_forms_tests;
#[cfg(test)]
mod python_tests;
#[cfg(test)]
mod relation_api_tests;
#[cfg(test)]
mod review1_tests;
#[cfg(test)]
mod walk_tests;

/// What the value IS, seen from the target: the first non-transparent construct below the root.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FeedRole {
    Copy,
    Operand,
    Argument,
    Receiver,
    Member,
    Element,
    Key,
}

impl FeedRole {
    pub(crate) const ALL: [FeedRole; 7] = [
        FeedRole::Copy,
        FeedRole::Operand,
        FeedRole::Argument,
        FeedRole::Receiver,
        FeedRole::Member,
        FeedRole::Element,
        FeedRole::Key,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            FeedRole::Copy => "copy",
            FeedRole::Operand => "operand",
            FeedRole::Argument => "argument",
            FeedRole::Receiver => "receiver",
            FeedRole::Member => "member",
            FeedRole::Element => "element",
            FeedRole::Key => "key",
        }
    }
}

/// Every role met between the value root and the read (bit = `FeedRole as u8`). `Feeds(role)` is
/// the outermost one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RoleSet(u8);

impl RoleSet {
    pub(crate) fn insert(&mut self, role: FeedRole) {
        self.0 |= 1 << role as u8;
    }
    pub(crate) fn contains(self, role: FeedRole) -> bool {
        self.0 & (1 << role as u8) != 0
    }
    pub(crate) fn iter(self) -> impl Iterator<Item = FeedRole> {
        FeedRole::ALL.into_iter().filter(move |r| self.contains(*r))
    }
}

/// Why a token provably does not feed a target. Trace names (`name()`) follow DESIGN 4.1:
/// `outside_value` is split into its four syntactic cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum NotFeedsReason {
    /// Not inside the site (another statement, a header condition, a loop body).
    Outside,
    /// Same site, the value is paired with another target (element-wise).
    PairedElsewhere,
    /// Inside the site, in no value: a target, an annotation, a nested site's target.
    SiteSlot,
    /// The object a member or subscript STORE writes into.
    OwnReceiver,
    /// Inside a deferred region (lambda, function literal) the statement only STORES: no call lies
    /// between the region and the value root (owner decision 1).
    ClosureValue,
    /// Test of a conditional expression, a comprehension `if` (owner decision 2).
    ControlTest,
    /// A slot whose value is dropped: a `yield` operand, a non-final sequence operand, the first
    /// slot of a Go `range` over a slice, array or string literal (the index).
    DiscardedSlot,
    /// Grammar-proven non-read: attribute or field name, keyword-argument name, type name.
    NotARead,
    /// The target has no value (formal without default, `except .. as`, bare annotation, `var x T`).
    NoValue,
}

impl NotFeedsReason {
    pub(crate) fn name(self) -> &'static str {
        match self {
            NotFeedsReason::Outside => "outside",
            NotFeedsReason::PairedElsewhere => "paired_elsewhere",
            NotFeedsReason::SiteSlot => "site_slot",
            NotFeedsReason::OwnReceiver => "own_receiver",
            NotFeedsReason::ClosureValue => "closure_value",
            NotFeedsReason::ControlTest => "test_only",
            NotFeedsReason::DiscardedSlot => "discarded_slot",
            NotFeedsReason::NotARead => "not_a_read",
            NotFeedsReason::NoValue => "no_value",
        }
    }
}

/// Unknown tags with a meaning of their own (DESIGN 4.1); any other tag is an unlisted grammar
/// kind (`unlisted_kind:<kind>` in the trace).
pub(crate) const UNKNOWN_CALLBACK: &str = "callback_position";
pub(crate) const UNKNOWN_PROJECTION: &str = "projection";
pub(crate) const UNKNOWN_CROSS_OWNER: &str = "cross_owner";
pub(crate) const UNKNOWN_ERROR: &str = "ERROR";
/// A formal of a lambda or function literal called where it stands: its arguments may feed it.
pub(crate) const UNKNOWN_CALLED_IN_PLACE: &str = "called_in_place";
pub(crate) const UNKNOWN_TAGS: &[&str] = &[
    UNKNOWN_CALLBACK,
    UNKNOWN_PROJECTION,
    UNKNOWN_CROSS_OWNER,
    UNKNOWN_ERROR,
    UNKNOWN_CALLED_IN_PLACE,
    "lambda_default",
    "deref_store",
    "type_switch_alias",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FeedVerdict {
    Feeds(FeedRole),
    NotFeeds(NotFeedsReason),
    Unknown(&'static str),
}

/// One name token inside a value (or inside a store target), with its verdict for the targets that
/// value feeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValueRead {
    pub span: Range<usize>,
    pub verdict: FeedVerdict,
    pub path: RoleSet,
    /// The token is the direct callee of a call (`wrap` in `wrap(x)`).
    pub callee_name: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct SiteTarget {
    /// The whole target expression (`t`, `o.f`, `d[k]`, `*p`).
    pub span: Range<usize>,
    /// Its base name token; `None` when the target is not rooted at a name.
    pub base: Option<Range<usize>>,
    /// Index into `WriteSite::groups`; `None` = explained, no value.
    pub group: Option<u32>,
    /// Target-side tokens: `Feeds(Key)` indexes, `NotFeeds(OwnReceiver)` objects, self-reads.
    pub own: Vec<ValueRead>,
    /// `Some`: every token inside the site is `Unknown(tag)` for this target (a projection slot).
    pub unknown: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub(crate) struct WriteSite {
    /// Grammar kind of the site node.
    pub kind: &'static str,
    /// The site's extent for `Outside`: from the node's start to the end of its last target or
    /// value root (a `for` statement's body is outside its header).
    pub span: Range<usize>,
    /// The site node's own byte range.
    pub node_span: Range<usize>,
    pub targets: Vec<SiteTarget>,
    /// Each sorted by `span.start`; targets of an all <- all pairing share one.
    pub groups: Vec<Vec<ValueRead>>,
    /// `Some`: every pair of this site is Unknown (ERROR inside, unprovable pattern).
    pub unknown: Option<&'static str>,
    /// Ranges, possibly outside the site, whose tokens may feed every target of the site through a
    /// construct the table does not pair (a Go const repeating an earlier initializer, a `match`
    /// subject, the arguments of a literal called in place): `Unknown(tag)` there.
    pub remote: Vec<(Range<usize>, &'static str)>,
}

fn holds(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn find_read<'a>(reads: &'a [ValueRead], token: &Range<usize>) -> Option<&'a ValueRead> {
    let at = reads.partition_point(|r| r.span.start < token.start);
    reads[at..]
        .iter()
        .take_while(|r| r.span.start == token.start)
        .find(|r| r.span == *token)
}

impl WriteSite {
    /// Total: any name token of the file gets a verdict against target `t`. Order: `unknown` (inside
    /// the site, or anywhere for an ERROR site); a `remote` range => its Unknown tag; `own`; `group == None` => NoValue; token outside
    /// `span` => Outside; a projection target => Unknown; in the target's group => recorded
    /// verdict; in another group => PairedElsewhere; else SiteSlot.
    pub(crate) fn verdict(&self, t: usize, token: &Range<usize>) -> FeedVerdict {
        let inside = holds(&self.span, token);
        if let Some(tag) = self.unknown {
            if inside || tag == UNKNOWN_ERROR {
                return FeedVerdict::Unknown(tag);
            }
        }
        let Some(target) = self.targets.get(t) else {
            return FeedVerdict::Unknown("no_target");
        };
        if let Some((_, tag)) = self.remote.iter().find(|(r, _)| holds(r, token)) {
            return FeedVerdict::Unknown(tag);
        }
        if let Some(read) = target.own.iter().find(|r| r.span == *token) {
            return read.verdict;
        }
        let Some(group) = target.group else {
            return FeedVerdict::NotFeeds(NotFeedsReason::NoValue);
        };
        if !inside {
            return FeedVerdict::NotFeeds(NotFeedsReason::Outside);
        }
        if let Some(tag) = target.unknown {
            return FeedVerdict::Unknown(tag);
        }
        if let Some(read) = self
            .groups
            .get(group as usize)
            .and_then(|g| find_read(g, token))
        {
            return read.verdict;
        }
        let elsewhere = self
            .groups
            .iter()
            .enumerate()
            .any(|(i, g)| i != group as usize && find_read(g, token).is_some());
        if elsewhere {
            FeedVerdict::NotFeeds(NotFeedsReason::PairedElsewhere)
        } else {
            FeedVerdict::NotFeeds(NotFeedsReason::SiteSlot)
        }
    }

    /// The occurrence `verdict` reads for target `t`, when it reads one: the target's own read of
    /// the token, else its group's. Its metadata (callee flag, path) belongs to that verdict.
    pub(crate) fn occurrence(&self, t: usize, token: &Range<usize>) -> Option<&ValueRead> {
        let target = self.targets.get(t)?;
        if let Some(read) = target.own.iter().find(|r| r.span == *token) {
            return Some(read);
        }
        let group = self.groups.get(target.group? as usize)?;
        find_read(group, token)
    }
}

/// Disposition of a grammar kind; the census test requires one per concrete named kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KindClass {
    /// A write site (its `site` arm shapes it).
    Site,
    /// Part of a target or of a formal list.
    TargetPart,
    /// An expression with a `step` rule.
    Value,
    /// A deferred region: closure value or callback position.
    Deferred,
    /// An expression whose reads are Unknown (or, by DESIGN, a discarded slot).
    UnknownValue,
    /// Binds a name or a slot, but is not a value site (imports, definitions, `del`, `match`).
    BindingUnmodelled,
    /// A statement or container.
    Statement,
    /// Type-level syntax.
    TypeLevel,
    /// A leaf.
    Leaf,
}

pub(crate) struct Table {
    /// Every concrete named kind of the grammar, once.
    pub kinds: &'static [(&'static str, KindClass)],
    /// Leaf kinds a Use or Def can sit on.
    pub name_leaves: &'static [&'static str],
    /// Kinds with left+right / name+value / alias that write nothing (read by the census).
    #[cfg_attr(not(test), allow(dead_code))]
    pub non_write_pairs: &'static [&'static str],
    /// Every (kind, field) the table reads (checked by the census).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fields: &'static [(&'static str, &'static [&'static str])],
    /// Called on every node, pre-order.
    pub site: for<'t> fn(Node<'t>, &[u8]) -> Option<SiteShape<'t>>,
    pub step: for<'t> fn(Node<'t>, &[u8]) -> Step<'t>,
}

impl Table {
    pub(crate) fn is_name_leaf(&self, node: Node<'_>) -> bool {
        node.is_named() && self.name_leaves.contains(&node.kind())
    }
    pub(crate) fn class_of(&self, kind: &str) -> Option<KindClass> {
        self.kinds.iter().find(|(k, _)| *k == kind).map(|(_, c)| *c)
    }
}

/// The table of a language, `None` when the language has none (output is then unchanged).
pub(crate) fn table(language: Language) -> Option<&'static Table> {
    match language {
        Language::Python => python::table(),
        Language::Go => go::table(),
        Language::JavaScript | Language::TypeScript | Language::Tsx => js_ts::table(language),
        Language::Java
        | Language::C
        | Language::Cpp
        | Language::Rust
        | Language::Lua
        | Language::Terraform
        | Language::Bash => None,
    }
}

/// Every write site of the file in source order; `None` when the language has no table.
pub(crate) fn collect(language: Language, root: Node<'_>, source: &[u8]) -> Option<Vec<WriteSite>> {
    let table = table(language)?;
    Some(walk::collect_sites(table, root, source))
}

/// What a language's `site` returns (tree lifetimes stay inside `collect`).
pub(crate) struct SiteShape<'t> {
    pub node: Node<'t>,
    pub pairs: Vec<Pair<'t>>,
    /// `Some`: the whole site is Unknown (also set by `collect` for a node with an error inside).
    pub unknown: Option<&'static str>,
    /// Nodes, possibly outside the site, whose tokens are `Unknown(tag)` for every target.
    pub remote: Vec<(Node<'t>, &'static str)>,
}

pub(crate) struct Pair<'t> {
    pub targets: Vec<TargetShape<'t>>,
    pub value: ValueShape<'t>,
}

pub(crate) enum ValueShape<'t> {
    /// Explained, no value.
    None,
    /// `imposed`: the outermost role (`for`/`range` Element, augmented Operand).
    Expr {
        root: Node<'t>,
        imposed: Option<FeedRole>,
    },
    /// Several roots walked as one value (the value or key positions of a Go map literal).
    Parts {
        roots: Vec<Node<'t>>,
        imposed: Option<FeedRole>,
    },
    /// Every name token below the roots gets `verdict` (a discarded or projected slot, a default
    /// value read by another owner).
    Uniform {
        roots: Vec<Node<'t>>,
        verdict: FeedVerdict,
    },
    /// Every token inside the site is Unknown for these targets.
    Unknown(&'static str),
}

pub(crate) struct TargetShape<'t> {
    pub node: Node<'t>,
    pub base: Option<Node<'t>>,
    /// Every name token below: `NotFeeds(OwnReceiver)`.
    pub receiver: Vec<Node<'t>>,
    /// Index expressions of a store: walked as values with role Key.
    pub keys: Vec<Node<'t>>,
    /// Augmented, `++`, `--`: the target expression is also read, role Operand.
    pub self_read: bool,
    /// Receiver tokens are `Unknown(tag)` instead (Go `*p = v`).
    pub unknown: Option<&'static str>,
}

impl<'t> TargetShape<'t> {
    /// A plain name target.
    pub(crate) fn name(node: Node<'t>) -> Self {
        Self {
            node,
            base: Some(node),
            receiver: Vec::new(),
            keys: Vec::new(),
            self_read: false,
            unknown: None,
        }
    }
}

pub(crate) enum Step<'t> {
    /// Name token that reads a variable.
    Read,
    /// Name token that is not a read (NotARead) or a nested target (SiteSlot).
    Token(NotFeedsReason),
    /// No name token below.
    Opaque,
    /// Every named non-extra child listed with its slot (see [`children_by`]).
    Children(Vec<(Node<'t>, Slot)>),
    /// Unlisted kind: every name token below is `Unknown(node.kind())`.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// Transparent.
    Same,
    /// Sets the role when none is set yet (outermost wins); always added to the path set.
    Role(FeedRole),
    /// Argument list of a call: role Argument, and a call now lies on the path.
    Arguments,
    /// Callee expression of a call.
    Callee,
    /// Object of a member/subscript READ: Member, or stays in the callee chain.
    Object,
    /// A deferred region: `ClosureValue` when no call lies on the path, else Unknown
    /// `callback_position`.
    Deferred,
    /// Every name token below gets this verdict.
    Stop(NotFeedsReason),
    Unknown(&'static str),
}
