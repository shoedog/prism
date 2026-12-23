//! What one Python function does with the object a bare name denotes (slice K1 of the member
//! tag, `member.rs`): each occurrence of the name, how it reads the object and what it may write
//! into it. Pure syntax over closed lists; an occurrence no list names is [`Event::Escape`], after
//! which nothing is claimed about the object's members.

use std::collections::BTreeSet;

use tree_sitter::Node;

use super::syntax::{ancestors, binding_leaves, children, covers, owner, span, txt};
use super::syntax::{lhs_rhs, FUNCTIONS};
use crate::ast::ParsedFile;

pub(super) type Span = (usize, usize);

/// What an occurrence reads of the object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Read {
    /// `p[k]`, `p.get(k)`, `k in p`, ..: one member, under a plain literal key or an unknown one.
    Key(Option<String>),
    /// `for k in p`, `p.keys()`: the keys, never a member's value.
    Labels,
    /// A store or `del` target `p[k] = ..`: the object is located, nothing is read.
    Target,
    /// A rebinding of the name (`p = ..`): no read of the object.
    Bind,
    /// Anything else.
    Whole,
}

/// What an occurrence may write into the object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Event {
    None,
    /// A store under a top-level key (`None`: not a plain literal). `dep`: the value, or a dynamic
    /// key, may derive from the object itself.
    Store {
        key: Option<String>,
        dep: bool,
    },
    /// A write through the member (`p["b"].append(x)`, `fill(p["b"], x)`), listed only when `x` may
    /// derive from the object.
    Member(Option<String>),
    /// The member is named by a local that something derived from the object is written into
    /// (`x = p["b"]; x.append(p["a"])`), at whatever point.
    MemberAlias(Option<String>),
    /// `p = <expression that may derive from the object>`: a later read may see the new object,
    /// whose members are not tracked.
    Rebound,
    /// The bare object is an argument of the call at `site`.
    Call {
        site: Span,
        arg: Span,
    },
    /// `return p`.
    Returned,
    /// An alias, a mutator, a store of the object itself, a nested writer, an unlisted form.
    Escape,
}

#[derive(Debug, Clone)]
pub(super) struct Fact {
    pub at: usize,
    pub line: usize,
    pub read: Read,
    pub event: Event,
    /// The statement holding the occurrence.
    stmt: Span,
    /// Whether that is an expression statement (an assignment included).
    simple: bool,
    /// The loops of the function around it, outermost last.
    loops: Vec<Span>,
}

impl Fact {
    /// Whether the event of `self` may have run when `later` is evaluated: earlier in the text, in
    /// the same statement, or both in one loop. An assignment stores when its statement ends.
    pub(super) fn may_precede(&self, later: &Fact) -> bool {
        if self.shares_loop(&later.loops) {
            return true;
        }
        if self.at == later.at {
            return false;
        }
        match self.event {
            Event::Store { .. } | Event::Rebound if self.simple => self.stmt.1 <= later.at,
            _ => self.at < later.at || self.stmt == later.stmt,
        }
    }

    /// Whether the event may run after the Def at byte `def` took effect.
    pub(super) fn may_follow(&self, def: usize) -> bool {
        self.at > def || self.loops.iter().any(|l| l.0 <= def && def < l.1)
    }

    fn shares_loop(&self, loops: &[Span]) -> bool {
        self.loops.iter().any(|l| loops.contains(l))
    }
}

/// Methods that take the member's key first and write nothing under another key.
const KEYED: [&str; 5] = ["get", "pop", "__getitem__", "__contains__", "__delitem__"];
/// Methods that put nothing into the object.
const READ_ONLY: [&str; 15] = [
    "get",
    "keys",
    "values",
    "items",
    "copy",
    "index",
    "count",
    "pop",
    "popitem",
    "clear",
    "__getitem__",
    "__contains__",
    "__delitem__",
    "__len__",
    "__iter__",
];
/// Builtins that neither write nor keep an argument.
pub(super) const PURE: [&str; 18] = [
    "len",
    "isinstance",
    "type",
    "bool",
    "str",
    "repr",
    "print",
    "id",
    "hash",
    "sorted",
    "list",
    "dict",
    "tuple",
    "set",
    "frozenset",
    "sum",
    "any",
    "all",
];
/// Methods of a container that keep an argument.
pub(super) const KEEPS: [&str; 6] = ["append", "appendleft", "add", "insert", "put", "setdefault"];
const LOOPS: [&str; 2] = ["for_statement", "while_statement"];

/// The key a plain string literal spells: no prefix but `r`/`u`, no escape, no interpolation, no
/// concatenation. `None` for every other expression. Lower-cased, so keys that differ in case
/// only are never told apart (a header mapping ignores case).
pub(super) fn literal_key(parsed: &ParsedFile, node: Node<'_>) -> Option<String> {
    let node = peel(node);
    if node.kind() != "string" || node.has_error() {
        return None;
    }
    let text = txt(parsed, Some(node))?;
    let open = text.find(['"', '\''])?;
    if !matches!(&text[..open], "" | "r" | "R" | "u" | "U") || text.contains('\\') {
        return None;
    }
    let body = &text[open..];
    let quote = ["\"\"\"", "'''", "\"", "'"]
        .into_iter()
        .find(|q| body.starts_with(q) && body.len() >= 2 * q.len() && body.ends_with(q))?;
    let key = &body[quote.len()..body.len() - quote.len()];
    // A carriage return is normalised by Python's reader.
    (!key.contains('\r')).then(|| key.to_lowercase())
}

fn peel(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        match children(node).as_slice() {
            [only] => node = *only,
            _ => break,
        }
    }
    node
}

fn is_field(parent: Node<'_>, name: &str, node: Node<'_>) -> bool {
    parent.child_by_field_name(name) == Some(node)
}

/// The positional and keyword arguments of a call (`[]` for a bare generator argument).
pub(super) fn arguments(call: Node<'_>) -> Vec<Node<'_>> {
    call.child_by_field_name("arguments")
        .filter(|list| list.kind() == "argument_list")
        .map(children)
        .unwrap_or_default()
}

/// The call whose callee is the attribute `attr`, with the method's name.
fn method_call<'a>(parsed: &'a ParsedFile, attr: Node<'a>) -> Option<(Node<'a>, &'a str)> {
    let call = attr.parent().filter(|p| p.kind() == "call")?;
    let name = txt(parsed, attr.child_by_field_name("attribute"))?;
    is_field(call, "function", attr).then_some((call, name))
}

/// The first positional argument as the key expression of a keyed call.
fn key_argument(call: Node<'_>, index: usize) -> Option<Node<'_>> {
    let args = arguments(call);
    let plain = args.iter().take(index + 1).all(|a| {
        !matches!(
            a.kind(),
            "keyword_argument" | "list_splat" | "dictionary_splat"
        )
    });
    args.get(index).copied().filter(|_| plain)
}

/// How the bare occurrence `ident` is used: a keyed expression with its key, or a direct form.
enum Form<'a> {
    Keyed(Node<'a>, Node<'a>),
    Direct(Read, Event),
}

fn form<'a>(parsed: &'a ParsedFile, ident: Node<'a>, flows: &Flows) -> Form<'a> {
    let direct = |read, event| Form::Direct(read, event);
    let neutral = || Form::Direct(Read::Whole, Event::None);
    let escape = || Form::Direct(Read::Whole, Event::Escape);
    let mut node = ident;
    loop {
        let Some(parent) = node.parent() else {
            return escape();
        };
        match parent.kind() {
            "parenthesized_expression" | "boolean_operator" => node = parent,
            "conditional_expression" => {
                if children(parent).get(1) == Some(&node) {
                    return neutral();
                }
                node = parent;
            }
            "subscript" if is_field(parent, "value", node) => {
                let mut cursor = parent.walk();
                let keys: Vec<_> = parent
                    .children_by_field_name("subscript", &mut cursor)
                    .collect();
                return match keys.as_slice() {
                    [key] if key.kind() != "slice" => Form::Keyed(parent, *key),
                    _ => escape(),
                };
            }
            "attribute" if is_field(parent, "object", node) => {
                let Some((call, name)) = method_call(parsed, parent) else {
                    return escape();
                };
                if KEYED.contains(&name) {
                    if let Some(key) = key_argument(call, 0) {
                        return Form::Keyed(call, key);
                    }
                }
                return match name {
                    "keys" => direct(Read::Labels, Event::None),
                    _ if READ_ONLY.contains(&name) => neutral(),
                    _ => escape(),
                };
            }
            "argument_list" => {
                let Some(call) = parent.parent() else {
                    return escape();
                };
                // `dict.get(p, k)`.
                let unbound = call.child_by_field_name("function").filter(|f| {
                    f.kind() == "attribute"
                        && txt(parsed, f.child_by_field_name("object")) == Some("dict")
                        && txt(parsed, f.child_by_field_name("attribute"))
                            .is_some_and(|name| KEYED.contains(&name))
                });
                if unbound.is_some() && arguments(call).first() == Some(&node) {
                    if let Some(key) = key_argument(call, 1) {
                        return Form::Keyed(call, key);
                    }
                }
                return direct(
                    Read::Whole,
                    Event::Call {
                        site: span(call),
                        arg: span(node),
                    },
                );
            }
            "keyword_argument" if is_field(parent, "value", node) => {
                let Some(call) = parent.parent().and_then(|list| list.parent()) else {
                    return escape();
                };
                return direct(
                    Read::Whole,
                    Event::Call {
                        site: span(call),
                        arg: span(parent),
                    },
                );
            }
            "comparison_operator" => {
                let mut cursor = parent.walk();
                let operators: Vec<_> = parent
                    .children_by_field_name("operators", &mut cursor)
                    .map(|op| op.kind())
                    .collect();
                return match (operators.as_slice(), children(parent).as_slice()) {
                    (["in" | "not in"], [key, object]) if *object == node => {
                        Form::Keyed(parent, *key)
                    }
                    _ => neutral(),
                };
            }
            "for_statement" | "for_in_clause" if is_field(parent, "right", node) => {
                return direct(Read::Labels, Event::None);
            }
            "not_operator"
            | "if_statement"
            | "elif_clause"
            | "while_statement"
            | "assert_statement"
            | "expression_statement"
            | "interpolation"
            | "delete_statement"
            | "list_splat"
            | "dictionary_splat"
            | "binary_operator" => return neutral(),
            "return_statement" => return direct(Read::Whole, Event::Returned),
            "assignment" if is_field(parent, "left", node) => {
                let derives = parent
                    .child_by_field_name("right")
                    .is_some_and(|value| mentions(parsed, value, &flows.derived));
                return direct(
                    Read::Bind,
                    if derives { Event::Rebound } else { Event::None },
                );
            }
            _ => return escape(),
        }
    }
}

/// What happens to the member a keyed expression names: a store target, a write through the
/// member, or a plain read.
fn keyed(parsed: &ParsedFile, expression: Node<'_>, key: Node<'_>, flows: &Flows) -> (Read, Event) {
    let dynamic = literal_key(parsed, key).is_none();
    let key_text = literal_key(parsed, key);
    let dep = |node: Node<'_>| mentions(parsed, node, &flows.derived);
    let key_dep = dynamic && dep(key);
    let read = Read::Key(key_text.clone());
    let store = |value: Option<Node<'_>>| Event::Store {
        key: key_text.clone(),
        dep: key_dep || value.is_none_or(dep),
    };
    let through = |others: Vec<Node<'_>>| {
        if others.into_iter().any(dep) {
            Event::Member(key_text.clone())
        } else {
            Event::None
        }
    };
    let mut top = expression;
    while let Some(parent) = top.parent() {
        match parent.kind() {
            "parenthesized_expression" => top = parent,
            "subscript" if is_field(parent, "value", top) => top = parent,
            "attribute" if is_field(parent, "object", top) => match method_call(parsed, parent) {
                Some((call, name)) if READ_ONLY.contains(&name) => top = call,
                Some((call, _)) => return (read, through(arguments(call))),
                None => top = parent,
            },
            "assignment" if is_field(parent, "left", top) => {
                // `p["b"]: T` alone stores nothing.
                return match parent.child_by_field_name("right") {
                    None => (Read::Target, Event::None),
                    value => (Read::Target, store(value)),
                };
            }
            "assignment" | "named_expression" => {
                let name = lhs_rhs(parent).0.filter(|left| left.kind() == "identifier");
                let written = name.is_none_or(|left| flows.written_into(parsed.node_text(&left)));
                let alias = if written {
                    Event::MemberAlias(key_text.clone())
                } else {
                    Event::None
                };
                return (read, alias);
            }
            "boolean_operator" => top = parent,
            "augmented_assignment" if is_field(parent, "left", top) => {
                return (read, store(parent.child_by_field_name("right")));
            }
            "delete_statement" => return (Read::Target, Event::None),
            "expression_list" if parent.parent().map(|p| p.kind()) == Some("delete_statement") => {
                return (Read::Target, Event::None);
            }
            // A target of an unpacking, a loop or a `with`: the stored value is not at hand.
            "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern"
            | "as_pattern_target" => return (Read::Whole, store(None)),
            "for_statement" | "for_in_clause" if is_field(parent, "left", top) => {
                return (Read::Whole, store(None));
            }
            "argument_list" | "keyword_argument" => {
                let arg = top;
                let call = ancestors(Some(parent)).find(|n| n.kind() == "call");
                let Some(call) = call else {
                    return (read, Event::None);
                };
                let pure = txt(parsed, call.child_by_field_name("function"))
                    .is_some_and(|name| PURE.contains(&name));
                let others = arguments(call)
                    .into_iter()
                    .filter(|a| !pure && !covers(*a, span(arg)))
                    .collect();
                return (read, through(others));
            }
            _ => break,
        }
    }
    (read, Event::None)
}

/// Every identifier read or bound under `node`.
fn identifiers<'a>(node: Node<'a>, visit: &mut impl FnMut(Node<'a>)) {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            visit(node);
        }
        stack.extend(children(node).into_iter().rev());
    }
}

fn mentions(parsed: &ParsedFile, node: Node<'_>, names: &BTreeSet<String>) -> bool {
    let mut found = false;
    identifiers(node, &mut |id| {
        found |= names.contains(parsed.node_text(&id));
    });
    found
}

/// Where the value of an object may go inside one function, whatever the order.
struct Flows {
    /// The names whose value may derive from it.
    derived: BTreeSet<String>,
    /// Writes into an object by name: the names written into and those the value comes from.
    writes: Vec<(BTreeSet<String>, BTreeSet<String>)>,
}

impl Flows {
    /// Whether something derived from the object, other than `name` itself, is written into the
    /// object `name` denotes.
    fn written_into(&self, name: &str) -> bool {
        self.writes.iter().any(|(into, from)| {
            into.contains(name) && from.iter().any(|n| n != name && self.derived.contains(n))
        })
    }
}

/// [`Flows`] of the object `name` denotes: a closure over assignments, loops, `with` targets and
/// calls (a call that is handed a derived value may put it into its receiver and its bare
/// arguments).
fn flows_of(parsed: &ParsedFile, function: Node<'_>, name: &str) -> Flows {
    let mut flows: Vec<(BTreeSet<String>, BTreeSet<String>)> = Vec::new();
    let mut writes = Vec::new();
    let names = |node: Option<Node<'_>>| {
        let mut out = BTreeSet::new();
        if let Some(node) = node {
            identifiers(node, &mut |id| {
                out.insert(parsed.node_text(&id).to_owned());
            });
        }
        out
    };
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        stack.extend(children(node));
        let (into, from) = match node.kind() {
            "assignment" | "augmented_assignment" | "named_expression" => lhs_rhs(node),
            "for_statement" | "for_in_clause" => (
                node.child_by_field_name("left"),
                node.child_by_field_name("right"),
            ),
            "as_pattern" => (node.child_by_field_name("alias"), Some(node)),
            // A listed builtin writes into no argument.
            "call"
                if node.child_by_field_name("function").is_some_and(|f| {
                    f.kind() == "identifier" && PURE.contains(&parsed.node_text(&f))
                }) =>
            {
                continue;
            }
            "call" => {
                let list = node.child_by_field_name("arguments");
                let mut into = names(
                    node.child_by_field_name("function")
                        .and_then(|f| f.child_by_field_name("object")),
                );
                for arg in arguments(node) {
                    if arg.kind() == "identifier" {
                        into.extend(names(Some(arg)));
                    }
                }
                flows.push((into.clone(), names(list)));
                writes.push((into, names(list)));
                continue;
            }
            _ => continue,
        };
        if let (Some(target), Some(_)) = (into, from) {
            flows.push((names(into), names(from)));
            if target.kind() != "identifier" {
                writes.push((names(into), names(from)));
            }
        }
    }
    let mut derived = BTreeSet::from([name.to_owned()]);
    loop {
        let before = derived.len();
        for (into, from) in &flows {
            if !from.is_disjoint(&derived) {
                derived.extend(into.iter().cloned());
            }
        }
        if derived.len() == before {
            return Flows { derived, writes };
        }
    }
}

/// Whether `ident` is a reference by name (not an attribute, keyword or parameter spelling).
fn is_reference(ident: Node<'_>) -> bool {
    ident.parent().is_none_or(|parent| match parent.kind() {
        "attribute" => !is_field(parent, "attribute", ident),
        "keyword_argument" => !is_field(parent, "name", ident),
        _ => true,
    })
}

/// Whether the nested callable `inner` has its own formal of that name.
fn rebinds(parsed: &ParsedFile, inner: Node<'_>, name: &str) -> bool {
    super::formals::formals(inner)
        .unwrap_or_default()
        .iter()
        .any(|formal| txt(parsed, formal.binding) == Some(name))
}

/// Every occurrence of `name` in `function` and the callables nested in it.
pub(super) fn facts(parsed: &ParsedFile, function: Node<'_>, name: &str) -> Vec<Fact> {
    let flows = flows_of(parsed, function, name);
    let mut found = Vec::new();
    let body = function.child_by_field_name("body");
    let mut idents = Vec::new();
    if let Some(body) = body {
        identifiers(body, &mut |id| idents.push(id));
    }
    for ident in idents {
        if parsed.node_text(&ident) != name || !is_reference(ident) {
            continue;
        }
        let inner = owner(Some(ident)).filter(|inner| *inner != function);
        if inner.is_some_and(|inner| rebinds(parsed, inner, name)) {
            continue;
        }
        let (mut read, mut event) = match form(parsed, ident, &flows) {
            Form::Keyed(expression, key) => keyed(parsed, expression, key, &flows),
            Form::Direct(read, event) => (read, event),
        };
        let mut at = ident.start_byte();
        // The outermost callable inside `function` that holds the occurrence.
        if let Some(outer) = ancestors(Some(ident))
            .take_while(|node| *node != function)
            .filter(|node| FUNCTIONS.contains(&node.kind()))
            .last()
        {
            // It may run at any time after its definition; a plain read there writes nothing.
            read = Read::Whole;
            if event != Event::None {
                event = Event::Escape;
            }
            at = outer.start_byte();
        }
        if ancestors(Some(ident))
            .any(|node| matches!(node.kind(), "global_statement" | "nonlocal_statement"))
        {
            event = Event::Escape;
            at = 0;
        }
        let within = || ancestors(Some(ident)).take_while(|node| *node != function);
        let stmt = within().find(|node| {
            node.kind().ends_with("_statement") || node.kind() == "decorated_definition"
        });
        found.push(Fact {
            at,
            line: ident.start_position().row + 1,
            read,
            event,
            stmt: stmt.map_or(span(ident), span),
            simple: stmt.is_some_and(|node| node.kind() == "expression_statement"),
            loops: within()
                .filter(|node| LOOPS.contains(&node.kind()))
                .map(span)
                .collect(),
        });
    }
    found
}

/// Whether `function` itself binds `name` (a formal, an assignment, a loop or `with` target).
pub(super) fn binds_locally(parsed: &ParsedFile, function: Node<'_>, name: &str) -> bool {
    if rebinds(parsed, function, name) {
        return true;
    }
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        let target = match node.kind() {
            "assignment" | "augmented_assignment" | "named_expression" => lhs_rhs(node).0,
            "for_statement" | "for_in_clause" => node.child_by_field_name("left"),
            "as_pattern_target" => children(node).first().copied(),
            _ => None,
        };
        if binding_leaves(target)
            .into_iter()
            .any(|leaf| txt(parsed, Some(leaf)) == Some(name))
        {
            return true;
        }
        stack.extend(children(node));
    }
    false
}

/// The literal top-level key of the store whose target `name[..]` spans the Def bytes `def`.
pub(super) fn stored_key(parsed: &ParsedFile, def: Span, name: &str) -> Option<String> {
    let mut node = super::syntax::at(parsed, def)?;
    let target = node;
    // Down to the innermost subscript, whose value is the name.
    let first = loop {
        if node.kind() != "subscript" {
            return None;
        }
        let value = node.child_by_field_name("value")?;
        if value.kind() == "identifier" {
            break (txt(parsed, Some(value)) == Some(name)).then_some(node)?;
        }
        node = value;
    };
    let assignment = target.parent()?;
    let stores = matches!(assignment.kind(), "assignment" | "augmented_assignment")
        && is_field(assignment, "left", target);
    let mut cursor = first.walk();
    let keys: Vec<_> = first
        .children_by_field_name("subscript", &mut cursor)
        .collect();
    match keys.as_slice() {
        [key] if stores => literal_key(parsed, *key),
        _ => None,
    }
}
