//! Where a guarded walk's receiver starts. A guard proves nothing about a write that lands on a
//! shared built-in object, so a receiver counts as unshared only when every origin of it is a fresh
//! literal, an allocation or a formal parameter of the owner, reached through plain steps.
use super::names::RESERVED;
use super::*;

/// Own property names of `Object.prototype`, `Array.prototype` and `Function.prototype`, read
/// from Node by `tests/proto_writes_matrix/starts/run.mjs names` (`builtin_names.json`; a test
/// compares the two). A step named like one of them can read an inherited shared built-in
/// function from an ordinary object, array or function.
pub(super) const BUILTIN_NAMES: [&str; 55] = [
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "apply",
    "arguments",
    "at",
    "bind",
    "call",
    "caller",
    "concat",
    "constructor",
    "copyWithin",
    "entries",
    "every",
    "fill",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "flatMap",
    "forEach",
    "hasOwnProperty",
    "includes",
    "indexOf",
    "isPrototypeOf",
    "join",
    "keys",
    "lastIndexOf",
    "length",
    "map",
    "name",
    "pop",
    "propertyIsEnumerable",
    "push",
    "reduce",
    "reduceRight",
    "reverse",
    "shift",
    "slice",
    "some",
    "sort",
    "splice",
    "toLocaleString",
    "toReversed",
    "toSorted",
    "toSpliced",
    "toString",
    "unshift",
    "valueOf",
    "values",
    "with",
];

#[derive(Clone)]
enum Step {
    Name(String),
    Covered,
    /// The read of one slot of a literal or a copying call, entered from below.
    Slot,
}

/// One origin of a receiver: its form, and whether the form proves the receiver unshared.
pub(super) struct Leaf {
    pub(super) form: String,
    pub(super) fresh: bool,
    /// Fresh only because a primitive is the slot the last step entered.
    slot: bool,
    /// The walk revisits a binding it is inside of: the receiver can be stepped without bound.
    cycle: bool,
}

/// Marks a binding whose writes are being walked, in the `seen` set.
const ACTIVE: usize = 1 << 63;

const DEPTH: usize = 24;

impl<'a, F: FnMut(usize) -> bool> Proof<'a, '_, F> {
    pub(super) fn unshared_start(&mut self, input: &GuardInput<'a>) -> bool {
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

    pub(super) fn start_leaves(&mut self, input: &GuardInput<'a>) -> Vec<Leaf> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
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
        out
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

    /// The selection is one the guard itself proves: same object and key text as a guarded step.
    fn covered_key(&self, input: &GuardInput<'a>, object: Node<'a>, index: Node<'a>) -> bool {
        input.steps.iter().any(|step| {
            self.text(peel(step.object)) == self.text(peel(object))
                && self.text(peel(step.key)) == self.text(peel(index))
        })
    }

    /// Some literal of the file spells a name that a plain object, array or function inherits,
    /// so a guard that names keys by literals may admit a built-in member.
    fn spells_builtin_name(&self) -> bool {
        let mut stack = vec![self.file.tree.root_node()];
        while let Some(node) = stack.pop() {
            if matches!(node.kind(), "string" | "template_string" | "regex") {
                let text = self.text(node);
                if !text.contains(char::is_whitespace)
                    && text
                        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')))
                        .any(|token| RESERVED.contains(&token) || BUILTIN_NAMES.contains(&token))
                {
                    return true;
                }
                continue;
            }
            stack.extend(children_all(node));
        }
        false
    }

    /// An assignment, update or `delete` other than the classified write that stores through
    /// a member chain rooted at `name` in the owner.
    fn stored_into(&self, input: &GuardInput<'a>, name: &str) -> bool {
        let mut stack = vec![input.owner];
        while let Some(node) = stack.pop() {
            let left = match node.kind() {
                "assignment_expression" | "augmented_assignment_expression" => field(node, "left"),
                "update_expression" => field(node, "argument"),
                "unary_expression" if operator(node, self.file) == "delete" => {
                    field(node, "argument")
                }
                _ => None,
            };
            if let Some(left) = left {
                let mut chain = peel(left);
                let member = matches!(chain.kind(), "member_expression" | "subscript_expression");
                while matches!(chain.kind(), "member_expression" | "subscript_expression") {
                    match field(chain, "object") {
                        Some(object) => chain = peel(object),
                        None => break,
                    }
                }
                if member
                    && identifier(chain)
                    && self.text(chain) == name
                    && node.id() != input.store.id()
                    && left.id() != input.target.id()
                {
                    return true;
                }
            }
            stack.extend(children_all(node));
        }
        false
    }

    /// Evaluating the expression runs no user code: names, literals and strict comparisons.
    fn pure(&self, node: Node<'a>) -> bool {
        let node = peel(node);
        match node.kind() {
            "identifier" | "number" | "string" | "true" | "false" | "null" | "undefined" => true,
            "unary_expression" => {
                matches!(operator(node, self.file), "typeof" | "!" | "void")
                    && field(node, "argument").is_some_and(|a| self.pure(a))
            }
            "binary_expression" => {
                matches!(operator(node, self.file), "===" | "!==" | "&&" | "||")
                    && ["left", "right"]
                        .iter()
                        .all(|side| field(node, side).is_some_and(|n| self.pure(n)))
            }
            _ => false,
        }
    }

    fn leaf(&self, out: &mut Vec<Leaf>, steps: &[Step], form: &str, fresh: bool) {
        let mut text = format!("{form}@@");
        for step in steps.iter().rev() {
            match step {
                Step::Name(name) => text.push_str(&format!(".{name}")),
                Step::Covered => text.push_str("[guarded]"),
                Step::Slot => text.push_str("[slot]"),
            }
        }
        out.push(Leaf {
            form: text,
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
        seen: &mut BTreeSet<(usize, bool)>,
        out: &mut Vec<Leaf>,
    ) {
        let node = peel(node);
        if depth > DEPTH || !self.spend(1) {
            self.leaf(out, steps, "budget", false);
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
                        (Step::Name(name), plain)
                    }
                    None => {
                        // A guarded key names an own slot or an inherited member; the guard's
                        // names are plain only when no literal of the file spells a built-in name.
                        let covered = field(node, "index")
                            .zip(field(node, "object"))
                            .is_some_and(|(i, o)| self.covered_key(input, o, i))
                            && !self.spells_builtin_name();
                        (Step::Covered, covered)
                    }
                };
                let Some(base) = field(node, "object") else {
                    self.leaf(out, steps, "member-without-object", false);
                    return;
                };
                steps.push(step);
                self.start_walk(input, base, ok && plain, true, steps, depth + 1, seen, out);
                steps.pop();
            }
            "identifier" | "shorthand_property_identifier" => {
                self.start_identifier(input, node, ok, descended, steps, depth, seen, out)
            }
            "object" | "array" => {
                let form = if node.kind() == "object" {
                    "literal:object"
                } else {
                    "literal:array"
                };
                if !descended {
                    self.leaf(out, steps, form, ok);
                    return;
                }
                // A step below a literal reads one of its slots, or an inherited one.
                let mut values = 0;
                for item in children(node) {
                    values += 1;
                    let value = match item.kind() {
                        "pair" => field(item, "value"),
                        "shorthand_property_identifier" => Some(item),
                        "spread_element" | "method_definition" | "comment" => None,
                        _ if node.kind() == "array" => Some(item),
                        _ => None,
                    };
                    match value {
                        Some(value) => {
                            steps.push(Step::Slot);
                            self.start_walk(input, value, ok, true, steps, depth + 1, seen, out);
                            steps.pop();
                        }
                        None => self.leaf(out, steps, "literal:unnamed-slot", false),
                    }
                }
                if values == 0 {
                    self.leaf(out, steps, form, ok);
                }
            }
            "assignment_expression" | "augmented_assignment_expression" => {
                let op = if node.kind() == "assignment_expression" {
                    "="
                } else {
                    operator(node, self.file)
                };
                if matches!(op, "=" | "||=" | "??=" | "&&=") {
                    if op != "=" {
                        if let Some(left) = field(node, "left") {
                            self.start_walk(
                                input,
                                left,
                                ok,
                                descended,
                                steps,
                                depth + 1,
                                seen,
                                out,
                            );
                        }
                    }
                    if let Some(right) = field(node, "right") {
                        self.start_walk(input, right, ok, descended, steps, depth + 1, seen, out);
                    }
                } else {
                    self.leaf(out, steps, "assignment:other", false);
                }
            }
            "ternary_expression" => {
                // The condition runs before either arm, and may store into the receiver.
                if !field(node, "condition").is_some_and(|c| self.pure(c)) {
                    self.leaf(out, steps, "ternary:effects", false);
                    return;
                }
                for arm in ["consequence", "alternative"] {
                    if let Some(arm) = field(node, arm) {
                        self.start_walk(input, arm, ok, descended, steps, depth + 1, seen, out);
                    }
                }
            }
            "binary_expression" if matches!(operator(node, self.file), "||" | "??" | "&&") => {
                for side in ["left", "right"] {
                    if let Some(side) = field(node, side) {
                        self.start_walk(input, side, ok, descended, steps, depth + 1, seen, out);
                    }
                }
            }
            // The value is the last operand; the grammar names no field for it. The earlier
            // operands run first, and may store into the receiver.
            "sequence_expression" => {
                let operands: Vec<_> = children(node).collect();
                match operands.split_last() {
                    Some((last, earlier)) if earlier.iter().all(|n| self.pure(*n)) => {
                        self.start_walk(input, *last, ok, descended, steps, depth + 1, seen, out)
                    }
                    _ => self.leaf(out, steps, "sequence:effects", false),
                }
            }
            "new_expression" => {
                let callee = field(node, "constructor").map_or("?", |c| self.text(c));
                // A Proxy runs its handler's traps on every read and write.
                let proxy = callee == "Proxy";
                self.leaf(
                    out,
                    steps,
                    &format!("new:{callee}"),
                    ok && !descended && !proxy,
                );
            }
            "call_expression" => {
                self.start_call(input, node, ok, descended, steps, depth, seen, out)
            }
            "function_expression" | "arrow_function" | "generator_function" | "class" => {
                self.leaf(out, steps, node.kind(), ok && !descended);
            }
            // A step below a primitive reads a member of its shared prototype, unless the
            // primitive is the slot the last step entered.
            "string" | "template_string" | "number" | "true" | "false" | "regex" => {
                let slot = descended && matches!(steps.last(), Some(Step::Slot));
                self.leaf(out, steps, "literal:primitive", ok && (!descended || slot));
                if slot {
                    if let Some(leaf) = out.last_mut() {
                        leaf.slot = true;
                    }
                }
            }
            "null" | "undefined" => self.leaf(out, steps, "literal:nullish", ok),
            other => self.leaf(out, steps, &format!("other:{other}"), false),
        }
    }

    /// A native call that allocates: its result is fresh, and a step below it reads the slots
    /// of the arguments it copies from.
    #[allow(clippy::too_many_arguments)]
    fn start_call(
        &mut self,
        input: &GuardInput<'a>,
        call: Node<'a>,
        ok: bool,
        descended: bool,
        steps: &mut Vec<Step>,
        depth: usize,
        seen: &mut BTreeSet<(usize, bool)>,
        out: &mut Vec<Leaf>,
    ) {
        let callee = field(call, "function")
            .map_or("?", |c| self.text(c))
            .to_owned();
        let form = format!("call:{callee}");
        let Some(path) = field(call, "function").and_then(|c| self.native_path(c)) else {
            self.leaf(out, steps, &form, false);
            return;
        };
        let args: Vec<_> = field(call, "arguments")
            .map(|list| children(list).map(peel).collect())
            .unwrap_or_default();
        if field(call, "optional_chain").is_some()
            || args.iter().any(|arg| arg.kind() == "spread_element")
        {
            self.leaf(out, steps, &form, false);
            return;
        }
        let walked: &[Node<'a>] = match path.join(".").as_str() {
            "structuredClone" => &[],
            // A reviver can return any object.
            "JSON.parse" if args.len() == 1 => &[],
            "Object.create" if args.len() == 1 => &args[..1],
            "Object.assign" | "Object.fromEntries" | "Array.from" | "Array.of" => &args,
            _ => {
                self.leaf(out, steps, &form, false);
                return;
            }
        };
        if walked.is_empty() || !descended {
            self.leaf(out, steps, &form, ok);
            return;
        }
        for arg in walked {
            self.start_walk(input, *arg, ok, true, steps, depth + 1, seen, out);
        }
    }

    /// `["Object", "create"]` for an unshadowed, unwritten native member or global function.
    fn native_path(&mut self, callee: Node<'a>) -> Option<Vec<&'a str>> {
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
        seen: &mut BTreeSet<(usize, bool)>,
        out: &mut Vec<Leaf>,
    ) {
        let name = self.text(node);
        let Some(read) = self.bindings.bare_read(node) else {
            self.leaf(out, steps, &format!("global:{name}"), false);
            return;
        };
        let Some(binding) = read.binding.clone() else {
            self.leaf(out, steps, &format!("unresolved:{name}"), false);
            return;
        };
        // Every write of the binding, flow-insensitively: a complete list or no proof.
        let Some(writes) = self.bindings.proof_writes(&binding).cloned() else {
            self.leaf(out, steps, &format!("unproved-writes:{name}"), false);
            return;
        };
        if !seen.insert((binding.start_byte, descended)) {
            if seen.contains(&(binding.start_byte | ACTIVE, descended)) {
                self.leaf(out, steps, "cycle", true);
                if let Some(leaf) = out.last_mut() {
                    leaf.cycle = true;
                }
            }
            return;
        }
        if writes.is_empty() || !self.spend(writes.len()) {
            self.leaf(out, steps, "unresolved:no-writes", false);
            return;
        }
        seen.insert((binding.start_byte | ACTIVE, descended));
        for site in writes {
            match self.bindings.site_origin(&site) {
                Some(Origin::Value(value)) => {
                    // A literal or allocation held in a local, read below its start, may have
                    // had a slot filled by an earlier store through the name.
                    let held = matches!(
                        peel(value).kind(),
                        "object" | "array" | "new_expression" | "call_expression"
                    );
                    if descended && held && self.stored_into(input, name) {
                        self.leaf(out, steps, "stored-into", false);
                    } else {
                        self.start_walk(input, value, ok, descended, steps, depth + 1, seen, out)
                    }
                }
                Some(Origin::Unknown) | None => {
                    let form = self.formal_form(input, &site, Some(&binding));
                    let fresh = matches!(form.as_str(), "formal" | "declaration:no-value") && ok;
                    self.leaf(out, steps, &form, fresh);
                }
                Some(Origin::Element(_)) => self.leaf(out, steps, "origin:element", false),
                Some(Origin::Child(..)) => self.leaf(out, steps, "origin:child", false),
            }
        }
        seen.remove(&(binding.start_byte | ACTIVE, descended));
    }

    fn formal_form(
        &self,
        input: &GuardInput<'a>,
        site: &AstSpan,
        binding: Option<&AstSpan>,
    ) -> String {
        let Some(node) = self
            .file
            .tree
            .root_node()
            .descendant_for_byte_range(site.start_byte, site.end_byte)
        else {
            return "origin:unknown".to_owned();
        };
        let parent = node.parent().map_or("none", |p| p.kind());
        if node.parent().is_some_and(|p| {
            p.kind() == "variable_declarator"
                && field(p, "name") == Some(node)
                && field(p, "value").is_none()
        }) {
            return "declaration:no-value".to_owned();
        }
        let plain = identifier(node)
            && matches!(
                parent,
                "formal_parameters" | "required_parameter" | "optional_parameter"
            );
        if !plain {
            return format!("origin:{parent}");
        }
        let owner = AstSpan::from(input.owner);
        let in_owner = binding
            .and_then(|b| self.bindings.binding_owner(b))
            .is_some_and(|o| *o == owner);
        if in_owner {
            "formal".to_owned()
        } else {
            "formal:other-callable".to_owned()
        }
    }
}

fn children_all(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..node.child_count()).filter_map(move |i| node.child(i))
}
