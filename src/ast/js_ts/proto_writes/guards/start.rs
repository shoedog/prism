//! Where a guarded walk's receiver starts. A guard proves nothing about a write that lands on a
//! shared built-in object, so a receiver counts as unshared only when every origin of it is a fresh
//! literal, an allocation or a formal parameter of the owner, reached through plain steps.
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
    /// The read of one slot of a literal or a copying call, entered from below.
    Slot,
}

/// One origin of a receiver, and whether its form proves the receiver unshared.
struct Leaf {
    fresh: bool,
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
            let Some(writes) = self.bindings.proof_writes(&binding).cloned() else {
                self.leaf(out, false);
                continue;
            };
            if !self.spend(writes.len()) {
                self.leaf(out, false);
                continue;
            }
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

    /// The selection is one the guard itself proves: same object and key text as a guarded step.
    fn covered_key(&self, input: &GuardInput<'a>, object: Node<'a>, index: Node<'a>) -> bool {
        input.steps.iter().any(|step| {
            self.text(peel(step.object)) == self.text(peel(object))
                && self.text(peel(step.key)) == self.text(peel(index))
        })
    }

    /// Some literal of the file spells a name that a plain object, array or function inherits,
    /// so a guard that names keys by literals may admit a built-in member. A literal is read
    /// the way the file may split it: at every character that is not part of an identifier, at
    /// `_` and `$` as well, and at each string the file passes to `split`, so a path
    /// (`"a toString"`, `"a_toString"`, `"a0toString"`) spells the names it is split into. The
    /// three reserved names are the guard forms' own business (an allow-list that holds one is
    /// refused there).
    fn spells_builtin_name(&self) -> bool {
        let mut literals = Vec::new();
        let mut delimiters: Vec<String> = Vec::new();
        let mut stack = vec![self.file.tree.root_node()];
        while let Some(node) = stack.pop() {
            match node.kind() {
                "string" | "template_string" | "regex" => {
                    literals.push(self.text(node));
                    continue;
                }
                "call_expression" => {
                    let split = field(node, "function")
                        .map(peel)
                        .filter(|callee| callee.kind() == "member_expression")
                        .and_then(|callee| field(callee, "property"))
                        .is_some_and(|property| self.text(property) == "split");
                    let delimiter = field(node, "arguments")
                        .and_then(|list| children(list).next())
                        .map(peel)
                        .filter(|arg| arg.kind() == "string")
                        .and_then(|arg| self.string(arg));
                    if let (true, Some(delimiter)) = (split, delimiter) {
                        if !delimiter.is_empty() {
                            delimiters.push(delimiter.to_owned());
                        }
                    }
                }
                _ => {}
            }
            stack.extend(children_all(node));
        }
        let names = |token: &&str| BUILTIN_NAMES.contains(token) && !RESERVED.contains(token);
        literals.iter().any(|text| {
            let splits: [&dyn Fn(char) -> bool; 2] = [
                &|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')),
                &|c: char| !c.is_alphanumeric(),
            ];
            splits.iter().any(|split| {
                let mut pieces: Vec<&str> = text.split(|c: char| split(c)).collect();
                if pieces.iter().any(|token| names(token)) {
                    return true;
                }
                for delimiter in &delimiters {
                    pieces = pieces
                        .into_iter()
                        .flat_map(|piece| piece.split(delimiter.as_str()))
                        .collect();
                }
                pieces.iter().any(|token| names(token))
            })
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
            "object" | "array" => {
                if !descended {
                    self.leaf(out, ok && self.plain_literal(node));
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
                        None => self.leaf(out, false),
                    }
                }
                if values == 0 {
                    self.leaf(out, ok);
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
                    self.leaf(out, false);
                }
            }
            "ternary_expression" => {
                // The condition runs before either arm, and may store into the receiver.
                if !field(node, "condition").is_some_and(|c| self.pure(c)) {
                    self.leaf(out, false);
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
                    _ => self.leaf(out, false),
                }
            }
            "new_expression" => {
                let fresh = ok && !descended && self.fresh_constructor(node);
                self.leaf(out, fresh);
            }
            "call_expression" => {
                self.start_call(input, node, ok, descended, steps, depth, seen, out)
            }
            "function_expression" | "arrow_function" | "generator_function" => {
                self.leaf(out, ok && !descended);
            }
            // A step below a primitive reads a member of its shared prototype, unless the
            // primitive is the slot the last step entered.
            "string" | "template_string" | "number" | "true" | "false" => {
                let slot = descended && matches!(steps.last(), Some(Step::Slot));
                self.leaf(out, ok && (!descended || slot));
                if slot {
                    if let Some(leaf) = out.last_mut() {
                        leaf.slot = true;
                    }
                }
            }
            // A regular expression literal is an object with prototype members of its own, so
            // only the literal itself is fresh, never a slot entered by a step.
            "regex" => self.leaf(out, ok && !descended),
            "null" | "undefined" => self.leaf(out, ok),
            _ => self.leaf(out, false),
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
        if field(call, "optional_chain").is_some()
            || args.iter().any(|arg| arg.kind() == "spread_element")
        {
            self.leaf(out, false);
            return;
        }
        let walked: &[Node<'a>] = match path.join(".").as_str() {
            // The call returns its first argument: that argument is the origin.
            "Object.assign" => {
                match args.first() {
                    Some(first) if !descended => {
                        self.start_walk(input, *first, ok, false, steps, depth + 1, seen, out)
                    }
                    Some(_) => {
                        for arg in &args {
                            self.start_walk(input, *arg, ok, true, steps, depth + 1, seen, out);
                        }
                    }
                    None => self.leaf(out, false),
                }
                return;
            }
            "structuredClone" => &[],
            // A reviver can return any object.
            "JSON.parse" if args.len() == 1 => &[],
            // A write to the new object runs a setter of its prototype chain: the prototype
            // must be as fresh as the receiver.
            "Object.create" if args.len() == 1 && !descended => {
                self.start_walk(input, args[0], ok, false, steps, depth + 1, seen, out);
                return;
            }
            "Object.create" if args.len() == 1 => &args[..1],
            "Object.fromEntries" | "Array.from" | "Array.of" => &args,
            _ => {
                self.leaf(out, false);
                return;
            }
        };
        if walked.is_empty() || !descended {
            self.leaf(out, ok);
            return;
        }
        for arg in walked {
            self.start_walk(input, *arg, ok, true, steps, depth + 1, seen, out);
        }
    }

    /// A `new` of an unshadowed, unwritten native constructor that always allocates a new
    /// ordinary object: `Object` with no argument, or a collection, date, expression or error
    /// whose arguments are all scalar literals. `new Object(x)` returns `x`, a user constructor
    /// can return any object and an aliased `Proxy` forwards to its target, so none is fresh.
    fn fresh_constructor(&mut self, construction: Node<'a>) -> bool {
        let Some(path) = field(construction, "constructor").and_then(|c| self.native_path(c))
        else {
            return false;
        };
        let args: Vec<_> = field(construction, "arguments")
            .map(|list| children(list).map(peel).collect())
            .unwrap_or_default();
        let scalar =
            |arg: &Node<'a>| matches!(arg.kind(), "string" | "number" | "true" | "false" | "null");
        match path.as_slice() {
            ["Object"] => args.is_empty(),
            ["Array" | "Map" | "Set" | "WeakMap" | "WeakSet" | "Date" | "RegExp" | "Error"] => {
                args.iter().all(scalar)
            }
            _ => false,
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
                self.leaf(out, ok);
                if let Some(leaf) = out.last_mut() {
                    leaf.cycle = true;
                }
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
                    let form = self.formal_form(input, &site, Some(&binding));
                    let fresh = matches!(form.as_str(), "formal" | "declaration:no-value") && ok;
                    self.leaf(out, fresh);
                }
                Some(Origin::Element(_)) => self.leaf(out, false),
                Some(Origin::Child(..)) => self.leaf(out, false),
            }
        }
        seen.visits
            .remove(&(binding.start_byte | ACTIVE, descended, ok));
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
            // An ambient declaration (`declare const x: any`) names what the host provides.
            if std::iter::successors(node.parent(), Node::parent)
                .any(|ancestor| ancestor.kind() == "ambient_declaration")
            {
                return "declaration:ambient".to_owned();
            }
            return "declaration:no-value".to_owned();
        }
        // A TypeScript formal with a default is the function's own choice of start.
        if node.parent().is_some_and(|p| {
            matches!(p.kind(), "required_parameter" | "optional_parameter")
                && field(p, "value").is_some()
        }) {
            return "origin:default".to_owned();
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
