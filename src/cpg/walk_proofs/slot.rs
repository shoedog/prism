//! Rule (iv), the slot proof (lane 8, I-walk PR 3; DESIGN 5.2 (iv)). The existing DataFlow edge
//! from the reached actual to a formal Def is certified only when the call's argument at the
//! actual's position binds exactly that formal: ordinary positional arguments, a one-to-one
//! mapping through the receiver offset of a Python method, the fixed prefix of a known-length
//! array spread, JS/TS rest membership (a dense literal, or a spread operand the producer proves
//! non-empty, `rest_yield::at_spread`), and an object literal into a destructured formal
//! (`destructure.rs`). Everything else the syntax view cannot map refuses `unproven_slot`:
//! unproved keyword arguments, Python `*args`/`**kwargs` and expansion at or before the slot, Go variadic
//! slots and method expressions, the call/apply/bind adapters (a callee itself named so is an
//! ordinary method), a JS default fed `undefined`, a non-built-in
//! decorator, a wrong ordinal after the receiver offset, a later spread that provably throws.
//! The verdict's `family` names the shape (the measurement groups real crossings by it).
//!
//! A hop with no site (a JSX attribute) is not asked: rule (iv) is `Unknown` there and passes.

use tree_sitter::Node;

use super::formals::{formals, Formal};
use super::python_binding::{self, Binding};
use super::spread::{expansion, is_spread, is_undefined, later_spread_aborts};
use super::syntax::{actual_covered_by, args, at, call_at, covers, field, owned_by, owner, txt};
use super::{destructure, SiteCert, Verdict};
use crate::ast::ParsedFile;
use crate::cpg::build::rest_params::rest_yield::{at_spread, Yield};
use crate::cpg::{CodePropertyGraph, CpgNode, LossReason, SameLineOrderView};
use crate::languages::Language;
use petgraph::graph::NodeIndex;

/// Why the call does not prove the slot.
#[derive(Clone, Copy)]
pub(super) enum Reject {
    Refused(&'static str),
    Unknown(&'static str),
}

/// The family of a proved slot, or why not.
pub(super) type Decision = Result<&'static str, Reject>;

/// The call, its selected argument and the destination formal, with both parsed files.
pub(super) struct Slot<'a> {
    pub caller: &'a ParsedFile,
    pub target: &'a ParsedFile,
    pub call: Node<'a>,
    pub args: Vec<Node<'a>>,
    pub idx: usize,
    /// The reached bytes inside the selected argument.
    pub actual: (usize, usize),
    pub function: Node<'a>,
    pub formals: Vec<Formal<'a>>,
    /// The destination formal's ordinal (TS `this` excluded, unbound formals counted).
    pub ordinal: usize,
    /// The destination Def's bytes.
    pub to: (usize, usize),
    /// The resolved callee's own name (the function the Def belongs to).
    pub target_name: &'a str,
}

impl<'a> Slot<'a> {
    pub(super) fn formal(&self) -> &Formal<'a> {
        &self.formals[self.ordinal]
    }

    pub(super) fn actual_arg(&self) -> Node<'a> {
        self.args[self.idx]
    }

    fn spread_at_or_before(&self) -> bool {
        self.args[..=self.idx].iter().any(|arg| is_spread(*arg))
    }
}

pub(in crate::cpg) fn prove_slot(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cert: &SiteCert,
    to: NodeIndex,
) -> Verdict {
    match decide(cpg, view, cert, to) {
        Ok(family) => Verdict::Proved(SiteCert {
            family,
            ..cert.clone()
        }),
        Err(Reject::Refused(family)) => {
            super::tripwire::tripwire(family);
            Verdict::Refused(LossReason::UnprovenSlot, family)
        }
        Err(Reject::Unknown(family)) => Verdict::Unknown(family),
    }
}

fn decide(
    cpg: &CodePropertyGraph,
    view: &dyn SameLineOrderView,
    cert: &SiteCert,
    to: NodeIndex,
) -> Decision {
    let unknown = Reject::Unknown;
    let CpgNode::Variable {
        start_byte,
        end_byte,
        ..
    } = cpg.node(to)
    else {
        return Err(unknown("not_variable"));
    };
    let to = (*start_byte, *end_byte);
    let caller = view.ledger_file(&cert.file).ok_or(unknown("no_source"))?;
    let target = view
        .ledger_file(&cert.target.0)
        .ok_or(unknown("no_source"))?;
    if caller.language != target.language
        && !(caller.language.is_js_family() && target.language.is_js_family())
    {
        return Err(unknown("cross_language"));
    }
    let call = call_at(caller, cert.site).ok_or(unknown("no_call_site"))?;
    let args = args(call);
    let idx = cert.slot;
    if !args
        .get(idx)
        .is_some_and(|arg| actual_covered_by(*arg, cert.actual))
    {
        return Err(unknown("slot_unbound"));
    }
    let function = owner(at(target, to))
        .filter(|function| owned_by(target, Some(*function), &cert.target))
        .ok_or(unknown("target_unbound"))?;
    if caller.language == Language::Python && args[idx].kind() == "keyword_argument" {
        return if crate::cpg::python_keyword_arguments::proves_slot(
            caller,
            call,
            target,
            function,
            cert.actual,
            to,
            cpg.call_graph
                .python_class_method_offset_at(&cert.caller, cert.site, &cert.target),
        ) {
            Ok("python_keyword")
        } else {
            refuse("keyword")
        };
    }
    let formals = formals(function).ok_or(unknown("no_formal_list"))?;
    let mut matching = formals
        .iter()
        .enumerate()
        .filter(|(_, formal)| formal.binding.is_some_and(|binding| covers(binding, to)))
        .map(|(ordinal, _)| ordinal);
    let (Some(ordinal), None) = (matching.next(), matching.next()) else {
        return Err(unknown("no_formal_list"));
    };
    let slot = Slot {
        caller,
        target,
        call,
        args,
        idx,
        actual: cert.actual,
        function,
        formals,
        ordinal,
        to,
        target_name: &cert.target.1,
    };
    match caller.language {
        Language::Python => python(
            &slot,
            cpg.call_graph
                .python_super_offset_at(&cert.caller, cert.site, &cert.target),
        ),
        Language::Go => go(&slot),
        language if language.is_js_family() => js(&slot),
        _ => Err(unknown("unsupported_language")),
    }
}

fn refuse(family: &'static str) -> Decision {
    Err(Reject::Refused(family))
}

/// Python positional proof. The receiver offset and descriptor come from `python_binding`, or
/// from the resolver for a proved `super()` call, whose receiver shape says nothing.
fn python(slot: &Slot<'_>, proved_super: Option<usize>) -> Decision {
    let formal = slot.formal();
    if formal.keyword_only
        || slot.args[..=slot.idx]
            .iter()
            .any(|arg| arg.kind() == "keyword_argument")
    {
        return refuse("keyword");
    }
    let (family, offset) = match proved_super {
        Some(offset) => ("python_super_call", offset),
        None => match python_binding::binding(
            slot.caller,
            slot.call,
            slot.target,
            slot.function,
            &slot.formals,
        )? {
            Binding::Plain(family) => (family, 0),
            Binding::Offset(family) => (family, 1),
        },
    };
    if formal
        .binding
        .is_some_and(|binding| binding.kind() != "identifier")
    {
        return refuse("destructured_formal");
    }
    if slot.spread_at_or_before() || formal.rest {
        return refuse("expansion_or_rest");
    }
    if slot.idx + offset != slot.ordinal {
        return refuse("wrong_formal_ordinal");
    }
    if later_spread_aborts(&slot.args, slot.idx) {
        return refuse("later_spread_aborts");
    }
    Ok(family)
}

/// Go closed list: a plain identifier callee, or a selector whose operand is a plain identifier
/// (a package qualifier for a function, a local or parameter VALUE for a method) or a field
/// chain (`h.svc.Run`) rooted at such an identifier; a chain's static type is the field's, so
/// the receiver-type comparison is skipped for it and only a method target is admitted. A
/// method expression or any other receiver shape (parenthesised, pointer type, qualified,
/// generic, alias, a type name, a chain rooted at a package or type) supplies the receiver as an
/// argument and is refused.
fn go(slot: &Slot<'_>) -> Decision {
    let formal = slot.formal();
    let mut family = "plain_positional";
    let callee = field(Some(slot.call), &["function"]);
    let operand = field(callee, &["operand"]);
    let mut root = operand;
    while let Some(chain) = root.filter(|r| r.kind() == "selector_expression") {
        root = field(Some(chain), &["operand"]);
    }
    let chain = root != operand;
    let is_method = slot.function.kind() == "method_declaration";
    if callee
        .is_none_or(|c| c.kind() != "identifier" && root.is_none_or(|o| o.kind() != "identifier"))
        || (chain && !is_method)
    {
        return refuse("callee_shape");
    }
    if is_method {
        family = "go_method_call";
        let receiver_type = slot
            .function
            .child_by_field_name("receiver")
            .and_then(|list| super::syntax::children(list).first().copied())
            .and_then(|declaration| declaration.child_by_field_name("type"))
            .map(|ty| match ty.kind() {
                "pointer_type" => super::syntax::children(ty).last().copied().unwrap_or(ty),
                _ => ty,
            });
        if root.is_none_or(|o| {
            (!chain && txt(slot.caller, Some(o)) == txt(slot.target, receiver_type))
                || !is_value_binding(slot.caller, slot.call, o)
        }) {
            return refuse("go_method_expression");
        }
    }
    if formal
        .binding
        .is_some_and(|binding| binding.kind() != "identifier")
    {
        return refuse("destructured_formal");
    }
    if slot.spread_at_or_before() || formal.rest {
        return refuse("variadic_or_spread");
    }
    if slot.idx != slot.ordinal {
        return refuse("wrong_formal_ordinal");
    }
    Ok(family)
}

/// JS/TS callee closed list: a plain identifier, or a dot member whose property is an unescaped
/// identifier other than `call`/`apply`/`bind`. Anything else (computed or subscript callee,
/// escaped spelling, parenthesised callee, call result) maps no argument position. A callee
/// that is itself NAMED `call`/`apply`/`bind` is an ordinary method: the property equal to the
/// resolved callee's own name takes the plain proof (`run.call(t)` into `run` stays an adapter).
fn callee_refusal(slot: &Slot<'_>) -> Option<&'static str> {
    let Some(callee) = field(Some(slot.call), &["function", "constructor"]) else {
        return Some("callee_shape");
    };
    let name = field(Some(callee), &["property"])
        .filter(|_| callee.kind() == "member_expression")
        .filter(|property| property.kind() == "property_identifier");
    match (callee.kind(), name.and_then(|p| txt(slot.caller, Some(p)))) {
        ("identifier", _) => None,
        (_, Some(name)) if name.contains('\\') => Some("callee_shape"),
        (_, Some(n @ ("call" | "apply" | "bind"))) if n != slot.target_name => {
            Some("call_apply_bind_adapter")
        }
        (_, Some(_)) => None,
        _ => Some("callee_shape"),
    }
}

/// JS/TS: the fixed slot after a known-length prefix, rest membership, defaults and the
/// destructure certificate.
fn js(slot: &Slot<'_>) -> Decision {
    let formal = slot.formal();
    if let Some(family) = callee_refusal(slot) {
        return refuse(family);
    }
    // A tagged template passes the strings array as formal 0: no argument position maps.
    if field(Some(slot.call), &["arguments"]).is_some_and(|list| list.kind() == "template_string") {
        return refuse("tagged_template");
    }
    let pattern = formal
        .binding
        .filter(|binding| binding.kind() == "object_pattern");
    if formal
        .binding
        .is_some_and(|binding| binding.kind() != "identifier" && pattern.is_none())
        || (pattern.is_some() && formal.rest)
    {
        return refuse("destructured_formal");
    }
    let mut family = if formal.default.is_some() {
        "plain_positional_default"
    } else {
        "plain_positional"
    };
    let mut contained = false;
    if slot.spread_at_or_before() || formal.rest {
        let position = expansion(&slot.args, slot.idx, slot.actual);
        contained = position.contained_only;
        let membership = !position.yielded
            && formal.rest
            && position.minimum >= slot.ordinal
            && opaque_spread_nonempty(slot);
        if !position.yielded && !membership {
            return refuse("opaque_spread");
        }
        if membership {
            family = "rest_membership_spread";
        } else if formal.rest {
            if position.minimum < slot.ordinal {
                return refuse("rest_before_start");
            }
            family = "rest_membership";
        } else if !position.exact {
            return refuse("unknown_prefix");
        } else if position.minimum != slot.ordinal {
            return refuse("wrong_formal_ordinal");
        } else {
            family = "dense_spread_prefix";
        }
    } else if slot.idx != slot.ordinal {
        return refuse("wrong_formal_ordinal");
    }
    if later_spread_aborts(&slot.args, slot.idx) {
        return refuse("later_spread_aborts");
    }
    if contained {
        return Err(Reject::Unknown("value_not_delivered"));
    }
    if pattern.is_some() {
        return destructure::prove(slot);
    }
    if formal.default.is_some()
        && !is_spread(slot.actual_arg())
        && is_undefined(Some(slot.actual_arg()))
    {
        return refuse("initializer_instead_of_actual");
    }
    Ok(family)
}

/// The producer's own proof that the selected non-literal spread operand yields at least one
/// element (`rest_yield::at_spread`, which also emits the edge this proof certifies).
fn opaque_spread_nonempty(slot: &Slot<'_>) -> bool {
    let spread = slot.actual_arg();
    let span = spread.byte_range();
    let arguments: Vec<_> = slot
        .args
        .iter()
        .map(|arg| (slot.caller.node_text(arg).to_string(), arg.byte_range()))
        .collect();
    slot.caller
        .spread_argument_operand(&span)
        .is_some_and(|operand| {
            at_spread(slot.caller, &arguments, &span, operand) == Yield::Nonempty
        })
}

/// Is `name` declared as a value (parameter, receiver, `var`, `:=`, range target) in the function
/// that holds the call? A type name or package qualifier is not.
fn is_value_binding(parsed: &ParsedFile, call: Node<'_>, name: Node<'_>) -> bool {
    let text = parsed.node_text(&name);
    let Some(function) = owner(Some(call)) else {
        return false;
    };
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        stack.extend(super::syntax::children(node));
        let declares = |parent: Node<'_>| match parent.kind() {
            "parameter_declaration" | "variadic_parameter_declaration" | "var_spec" => true,
            "expression_list" => parent.parent().is_some_and(|p| {
                matches!(p.kind(), "short_var_declaration" | "range_clause")
                    && p.child_by_field_name("left") == Some(parent)
            }),
            _ => false,
        };
        if node.kind() == "identifier"
            && parsed.node_text(&node) == text
            && node.parent().is_some_and(declares)
        {
            return true;
        }
    }
    package_var(parsed, function, text)
}

/// Is `text` declared by a top-level `var` spec of the file (also inside a grouped `var ( .. )`)?
fn package_var(parsed: &ParsedFile, function: Node<'_>, text: &str) -> bool {
    let mut root = function;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    let specs = super::syntax::children(root)
        .into_iter()
        .filter(|top| top.kind() == "var_declaration")
        .flat_map(super::syntax::children)
        .flat_map(|spec| match spec.kind() {
            "var_spec_list" => super::syntax::children(spec),
            _ => vec![spec],
        });
    specs.filter(|spec| spec.kind() == "var_spec").any(|spec| {
        let mut cursor = spec.walk();
        let names: Vec<_> = spec.children_by_field_name("name", &mut cursor).collect();
        names
            .iter()
            .any(|n| n.kind() == "identifier" && parsed.node_text(n) == text)
    })
}
