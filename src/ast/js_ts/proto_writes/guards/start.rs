//! Where a guarded walk's receiver starts. A guard proves nothing about a write that lands on a
//! shared built-in object, so a receiver counts as unshared only when every origin of it is a
//! formal parameter of the owner, or a slot of a literal or of an allocation whose arguments are
//! themselves proven by this walk, reached through plain steps. Only the members that a graded
//! `sufficient` matrix row uses are admitted (DESIGN 5.2.1): anything else is not fresh.
use super::names::RESERVED;
use super::*;
use std::collections::BTreeMap;

/// Own property names of the prototypes a value of a plain-data graph can read members from
/// (`Object`, `Array`, `Function`, `String`, `Number`, `Boolean`, `BigInt` and `Symbol`), read
/// from Node by `tests/proto_writes_matrix/starts/run.mjs names` (`builtin_names.json`;
/// `guard_binding_tests::builtin_names_equal_the_node_list` compares the two). A step named
/// like one of them can read an inherited shared built-in function from an ordinary object,
/// array, function or primitive. The list is complete only for those: a regular expression, a
/// date, a collection or a promise has prototype members of its own, so the walk takes none of
/// them as a plain value (a step below a regular expression literal is refused).
pub(super) const BUILTIN_NAMES: [&str; 101] = [
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "anchor",
    "apply",
    "arguments",
    "at",
    "big",
    "bind",
    "blink",
    "bold",
    "call",
    "caller",
    "charAt",
    "charCodeAt",
    "codePointAt",
    "concat",
    "constructor",
    "copyWithin",
    "description",
    "endsWith",
    "entries",
    "every",
    "fill",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "fixed",
    "flat",
    "flatMap",
    "fontcolor",
    "fontsize",
    "forEach",
    "hasOwnProperty",
    "includes",
    "indexOf",
    "isPrototypeOf",
    "isWellFormed",
    "italics",
    "join",
    "keys",
    "lastIndexOf",
    "length",
    "link",
    "localeCompare",
    "map",
    "match",
    "matchAll",
    "name",
    "normalize",
    "padEnd",
    "padStart",
    "pop",
    "propertyIsEnumerable",
    "push",
    "reduce",
    "reduceRight",
    "repeat",
    "replace",
    "replaceAll",
    "reverse",
    "search",
    "shift",
    "slice",
    "small",
    "some",
    "sort",
    "splice",
    "split",
    "startsWith",
    "strike",
    "sub",
    "substr",
    "substring",
    "sup",
    "toExponential",
    "toFixed",
    "toLocaleLowerCase",
    "toLocaleString",
    "toLocaleUpperCase",
    "toLowerCase",
    "toPrecision",
    "toReversed",
    "toSorted",
    "toSpliced",
    "toString",
    "toUpperCase",
    "toWellFormed",
    "trim",
    "trimEnd",
    "trimLeft",
    "trimRight",
    "trimStart",
    "unshift",
    "valueOf",
    "values",
    "with",
];

#[derive(Clone)]
enum Step {
    Name,
    Covered,
    /// The read of one slot of a literal or an allocating call, entered from below.
    Slot,
}

/// One origin of a receiver, and whether its form proves the receiver unshared.
pub(super) struct Leaf {
    pub(super) fresh: bool,
    /// Fresh only because a primitive is the slot the last step entered.
    slot: bool,
    /// The walk revisits a binding it is inside of: the receiver can be stepped without bound.
    cycle: bool,
}

/// Marks a binding whose writes are being walked, in the `visits` set.
const ACTIVE: usize = 1 << 63;

/// What one receiver-start walk has seen.
#[derive(Default)]
pub(super) struct Seen {
    /// `(binding, descended, ok)` of every visit; `ACTIVE` marks the ones in progress. `ok`
    /// is part of the key: the same binding reached by a non-plain step must be judged again.
    visits: BTreeSet<(usize, bool, bool)>,
    /// Bindings whose occurrences were classified: reached below the start, or a holder.
    classified: BTreeSet<usize>,
    /// Bindings that a value read from a classified binding flows into, by start byte. Each is
    /// classified in turn, or the flow reaches a holder whose stores nothing checks.
    pub(super) flows: BTreeMap<usize, (AstSpan, String)>,
}

const DEPTH: usize = 24;

impl<'a, F: FnMut(usize) -> bool> Proof<'a, '_, F> {
    pub(super) fn unshared_start(&mut self, input: &GuardInput<'a>) -> bool {
        if self.escaped_names() || self.aliases_by_arguments(input) {
            return false;
        }
        let leaves = self.start_leaves(input);
        // A step below a slot primitive reads its prototype; a walk that can repeat its step
        // may take one.
        let unbounded = leaves.iter().any(|leaf| leaf.cycle);
        !self.exhausted
            && !leaves.is_empty()
            && leaves
                .iter()
                .all(|leaf| leaf.fresh && !(unbounded && leaf.slot))
    }

    /// `arguments[i]` is the i-th formal's own object in every mode, `fn.arguments` and `.caller`
    /// reach it through a property, and a `with` body resolves names at run time: none is a name
    /// the occurrence rule looks up. A file whose owner (or an arrow in it) reads `arguments`, or
    /// that has a property key `arguments` or `caller`, or a `with` in the owner, is not graded
    /// `sufficient`. A best-effort belt over the listed spellings (identifier, shorthand, property
    /// name, shorthand pattern, string and template key); it does not close the class (#1025).
    /// Escaped spellings of any string or name are decided by `escaped_names`, not here.
    fn aliases_by_arguments(&mut self, input: &GuardInput<'a>) -> bool {
        if !["arguments", "caller", "with"]
            .iter()
            .any(|word| self.file.source.contains(word))
        {
            return false;
        }
        let within = |n: Node<'a>| {
            n.start_byte() >= input.owner.start_byte() && n.end_byte() <= input.owner.end_byte()
        };
        let mut stack = vec![self.file.tree.root_node()];
        while let Some(node) = stack.pop() {
            let hit = !self.spend(1)
                || match node.kind() {
                    "identifier" | "shorthand_property_identifier" => {
                        // A computed method key runs in the enclosing scope, so an ancestor
                        // whose `name` holds the identifier does not bind `arguments` for it.
                        let in_key = |a: &Node<'a>| {
                            a.child_by_field_name("name").is_some_and(|k| {
                                k.start_byte() <= node.start_byte()
                                    && node.end_byte() <= k.end_byte()
                            })
                        };
                        within(node)
                            && self.text(node) == "arguments"
                            && std::iter::successors(node.parent(), Node::parent)
                                .find(|a| {
                                    is_owner(*a) && a.kind() != "arrow_function" && !in_key(a)
                                })
                                .is_some_and(|a| a.id() == input.owner.id())
                    }
                    "property_identifier" | "shorthand_property_identifier_pattern" => {
                        matches!(self.text(node), "arguments" | "caller")
                    }
                    "string" => matches!(self.string(node), Some("arguments" | "caller")),
                    "template_string" => {
                        let t = self.text(node);
                        t.contains("arguments") || t.contains("caller")
                    }
                    "with_statement" => within(node),
                    _ => false,
                };
            if hit {
                return true;
            }
            stack.extend(children_all(node));
        }
        false
    }

    /// Any identifier, property name, string or template string spelled with a backslash escape
    /// is read by the proof (and by `aliases_by_arguments`) as raw text, so a spelling they do not
    /// recognise could hide a built-in name (`root.__proto__`, `Reflect.get(set, "\x61rguments")`):
    /// such a file is not graded `sufficient`. This function decides every escaped spelling.
    fn escaped_names(&mut self) -> bool {
        if !self.file.source.contains('\\') {
            return false;
        }
        let mut stack = vec![self.file.tree.root_node()];
        while let Some(node) = stack.pop() {
            if !self.spend(1) {
                return true;
            }
            let key_string = matches!(node.kind(), "string" | "template_string");
            let name = matches!(
                node.kind(),
                "identifier"
                    | "property_identifier"
                    | "shorthand_property_identifier"
                    | "shorthand_property_identifier_pattern"
                    | "private_property_identifier"
            );
            if (key_string || name) && self.text(node).contains('\\') {
                return true;
            }
            stack.extend(children_all(node));
        }
        false
    }

    fn start_leaves(&mut self, input: &GuardInput<'a>) -> Vec<Leaf> {
        let mut out = Vec::new();
        let mut seen = Seen::default();
        let mut steps = Vec::new();
        self.start_walk(
            input,
            input.receiver,
            true,
            false,
            &mut steps,
            0,
            &mut seen,
            &mut out,
        );
        self.classify_holders(input, &mut seen, &mut out);
        out
    }

    /// A holder that a value of the walk flows into is reached below the start whether or not the
    /// receiver's own walk descended through it: classify its occurrences, and walk the stores it
    /// yields, until no holder is new.
    fn classify_holders(&mut self, input: &GuardInput<'a>, seen: &mut Seen, out: &mut Vec<Leaf>) {
        loop {
            let Some((start, (binding, name))) = seen
                .flows
                .iter()
                .find(|(start, _)| !seen.classified.contains(*start))
                .map(|(start, holder)| (*start, holder.clone()))
            else {
                return;
            };
            seen.classified.insert(start);
            let writes = self.bindings.proof_writes(&binding).cloned();
            let Some(writes) = writes.filter(|writes| self.spend(writes.len())) else {
                self.leaf(out, false);
                continue;
            };
            let mut stores = Vec::new();
            if !self.uses_accounted(input, &binding, &name, &writes, seen, &mut stores) {
                self.leaf(out, false);
            }
            for value in stores {
                let mut steps = vec![Step::Slot];
                self.start_walk(input, value, true, true, &mut steps, 1, seen, out);
            }
        }
    }

    fn static_name(&self, node: Node<'a>) -> Option<String> {
        let node = peel(node);
        match node.kind() {
            "property_identifier" | "private_property_identifier" => {
                Some(self.text(node).to_owned())
            }
            "string" => self.string(node).map(str::to_owned),
            "number" => Some(self.text(node).to_owned()),
            _ => None,
        }
    }

    /// The walked selection is the guard's own: the very node of a guarded step, whose admitted
    /// keys are proven plain (`plain_steps`). Another selection of the same spelling is not.
    fn covered_key(&self, input: &GuardInput<'a>, node: Node<'a>) -> bool {
        input.steps.iter().any(|step| {
            peel(step.effect).id() == node.id() && self.plain_steps.contains(&step.effect.id())
        })
    }

    /// A write to the literal runs no setter of its own or of a prototype it names: it has no
    /// method, accessor or `__proto__` key.
    pub(super) fn plain_literal(&self, node: Node<'a>) -> bool {
        matches!(node.kind(), "object" | "array")
            && children(node).all(|item| {
                item.kind() != "method_definition"
                    && !(item.kind() == "pair"
                        && field(item, "key").is_some_and(|key| {
                            self.static_name(key).as_deref() == Some("__proto__")
                        }))
            })
    }

    fn leaf(&self, out: &mut Vec<Leaf>, fresh: bool) {
        out.push(Leaf {
            fresh,
            slot: false,
            cycle: false,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn start_walk(
        &mut self,
        input: &GuardInput<'a>,
        node: Node<'a>,
        ok: bool,
        descended: bool,
        steps: &mut Vec<Step>,
        depth: usize,
        seen: &mut Seen,
        out: &mut Vec<Leaf>,
    ) {
        let node = peel(node);
        if depth > DEPTH || !self.spend(1) {
            self.leaf(out, false);
            return;
        }
        match node.kind() {
            "member_expression" | "subscript_expression" => {
                let step = if node.kind() == "member_expression" {
                    field(node, "property").and_then(|p| self.static_name(p))
                } else {
                    field(node, "index").and_then(|i| self.static_name(i))
                };
                let (step, plain) = match step {
                    Some(name) => {
                        let plain = !RESERVED.contains(&name.as_str())
                            && !BUILTIN_NAMES.contains(&name.as_str());
                        (Step::Name, plain)
                    }
                    None => (Step::Covered, self.covered_key(input, node)),
                };
                let Some(base) = field(node, "object") else {
                    self.leaf(out, false);
                    return;
                };
                steps.push(step);
                self.start_walk(input, base, ok && plain, true, steps, depth + 1, seen, out);
                steps.pop();
            }
            "identifier" | "shorthand_property_identifier" => {
                self.start_identifier(input, node, ok, descended, steps, depth, seen, out)
            }
            // A step below a literal reads one of its slots, or an inherited one. The literal
            // itself, as the start, is not admitted: no graded row starts at one.
            "object" if descended => {
                let mut values = 0;
                for item in children(node) {
                    values += 1;
                    let value = match item.kind() {
                        "pair" => field(item, "value"),
                        "shorthand_property_identifier" => Some(item),
                        _ => None,
                    };
                    match value {
                        Some(value) => {
                            steps.push(Step::Slot);
                            self.start_walk(input, value, ok, true, steps, depth + 1, seen, out);
                            steps.pop();
                        }
                        None => self.leaf(out, false),
                    }
                }
                if values == 0 {
                    self.leaf(out, ok);
                }
            }
            "call_expression" => {
                self.start_call(input, node, ok, descended, steps, depth, seen, out)
            }
            // A step below a primitive reads a member of its shared prototype, unless the
            // primitive is the slot the last step entered.
            "true" | "false" | "number" | "string" => {
                let slot = descended && matches!(steps.last(), Some(Step::Slot));
                out.push(Leaf {
                    fresh: ok && slot,
                    slot,
                    cycle: false,
                });
            }
            "null" => self.leaf(out, ok),
            _ => self.leaf(out, false),
        }
    }

    /// A native call that allocates, read through a step: `Object.create(x)`, `Object.assign(..)`
    /// and `structuredClone(x)`. A step below it reads the slots of the arguments it copies from,
    /// so every argument is walked, as a slot, by this same walk; a call that is the start itself
    /// is not admitted.
    #[allow(clippy::too_many_arguments)]
    fn start_call(
        &mut self,
        input: &GuardInput<'a>,
        call: Node<'a>,
        ok: bool,
        descended: bool,
        steps: &mut Vec<Step>,
        depth: usize,
        seen: &mut Seen,
        out: &mut Vec<Leaf>,
    ) {
        let Some(path) = field(call, "function").and_then(|c| self.native_path(c)) else {
            self.leaf(out, false);
            return;
        };
        let args: Vec<_> = field(call, "arguments")
            .map(|list| children(list).map(peel).collect())
            .unwrap_or_default();
        if !descended
            || field(call, "optional_chain").is_some()
            || args.iter().any(|arg| arg.kind() == "spread_element")
        {
            self.leaf(out, false);
            return;
        }
        let walked: &[Node<'a>] = match path.join(".").as_str() {
            "Object.assign" if !args.is_empty() => &args,
            "Object.create" | "structuredClone" if args.len() == 1 => &args,
            _ => {
                self.leaf(out, false);
                return;
            }
        };
        for arg in walked {
            self.start_walk(input, *arg, ok, true, steps, depth + 1, seen, out);
        }
    }

    /// `["Object", "create"]` for an unshadowed, unwritten native member or global function.
    pub(super) fn native_path(&mut self, callee: Node<'a>) -> Option<Vec<&'a str>> {
        let callee = peel(callee);
        let (root, path): (Node<'a>, Vec<&'a str>) = if identifier(callee) {
            (callee, vec![self.text(callee)])
        } else if callee.kind() == "member_expression" {
            let object = peel(field(callee, "object")?);
            let property = field(callee, "property")?;
            if !identifier(object) {
                return None;
            }
            (object, vec![self.text(object), self.text(property)])
        } else {
            return None;
        };
        let name = self.bindings.canonical(path[0]);
        if name != path[0] || self.bindings.is_shadowed(root) || self.natives.written(&path) {
            return None;
        }
        Some(path)
    }

    #[allow(clippy::too_many_arguments)]
    fn start_identifier(
        &mut self,
        input: &GuardInput<'a>,
        node: Node<'a>,
        ok: bool,
        descended: bool,
        steps: &mut Vec<Step>,
        depth: usize,
        seen: &mut Seen,
        out: &mut Vec<Leaf>,
    ) {
        let name = self.bindings.canonical(self.text(node));
        let Some(read) = self.bindings.bare_read(node) else {
            self.leaf(out, false);
            return;
        };
        let Some(binding) = read.binding.clone() else {
            self.leaf(out, false);
            return;
        };
        // Every write of the binding, flow-insensitively: a complete list or no proof.
        let Some(writes) = self.bindings.proof_writes(&binding).cloned() else {
            self.leaf(out, false);
            return;
        };
        if !seen.visits.insert((binding.start_byte, descended, ok)) {
            if seen
                .visits
                .contains(&(binding.start_byte | ACTIVE, descended, ok))
            {
                out.push(Leaf {
                    fresh: ok,
                    slot: false,
                    cycle: true,
                });
            }
            return;
        }
        if writes.is_empty() || !self.spend(writes.len()) {
            self.leaf(out, false);
            return;
        }
        // Below the start, a slot of this binding is read: every other occurrence of it in the
        // file must be accounted for, and each store into it is one more origin to walk.
        if descended && seen.classified.insert(binding.start_byte) {
            let mut stores = Vec::new();
            if !self.uses_accounted(input, &binding, name, &writes, seen, &mut stores) {
                self.leaf(out, false);
            }
            for value in stores {
                steps.push(Step::Slot);
                self.start_walk(input, value, ok, true, steps, depth + 1, seen, out);
                steps.pop();
            }
        }
        seen.visits
            .insert((binding.start_byte | ACTIVE, descended, ok));
        for site in writes {
            match self.bindings.site_origin(&site) {
                Some(Origin::Value(value)) => {
                    self.start_walk(input, value, ok, descended, steps, depth + 1, seen, out)
                }
                Some(Origin::Unknown) | None => {
                    let fresh = ok && self.is_owner_formal(input, &site, &binding);
                    self.leaf(out, fresh);
                }
                Some(Origin::Element(_)) => self.leaf(out, false),
                Some(Origin::Child(..)) => self.leaf(out, false),
            }
        }
        seen.visits
            .remove(&(binding.start_byte | ACTIVE, descended, ok));
    }

    /// The write is a plain formal parameter of the owner (a TypeScript default is the
    /// function's own choice of start, so it is not one).
    fn is_owner_formal(&self, input: &GuardInput<'a>, site: &AstSpan, binding: &AstSpan) -> bool {
        let formal = || -> Option<bool> {
            let node = self
                .file
                .tree
                .root_node()
                .descendant_for_byte_range(site.start_byte, site.end_byte)?;
            let parent = node.parent()?;
            let defaulted = matches!(parent.kind(), "required_parameter" | "optional_parameter")
                && field(parent, "value").is_some();
            let owner = self.bindings.binding_owner(binding)?;
            Some(
                identifier(node)
                    && !defaulted
                    && matches!(
                        parent.kind(),
                        "formal_parameters" | "required_parameter" | "optional_parameter"
                    )
                    && *owner == AstSpan::from(input.owner),
            )
        };
        formal().unwrap_or(false)
    }
}

fn children_all(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..node.child_count()).filter_map(move |i| node.child(i))
}
