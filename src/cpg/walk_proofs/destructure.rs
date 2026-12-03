//! The destructure certificate of rule (iv) (RECOVERY.md `tr1-ts-destructure`, DESIGN 5.2 (iv)).
//! An OBJECT LITERAL actual passed to an OBJECT PATTERN formal is admitted when the destination
//! Def is the pattern leaf for key `K` and the literal supplies `K` by a plain (identifier or
//! string) key that no later spread element, computed key or non-plain key can override.
//!
//! Covered members: shorthand `{cmd}`, shorthand with a default `{cmd = 'x'}`, rename
//! `{cmd: c}` (also with a default) and TS annotations. Refused (`unproven_slot`): a rest member,
//! a nested pattern, a computed pattern key, a literal with a spread, computed or non-plain
//! (escaped, numeric) key AFTER the winning `K` (it can override `K` at run time; one written
//! BEFORE `K` cannot, as the lane's rows pin and #594 states), the key `__proto__` (the
//! prototype setter, not a data property), an argument that is not a literal (the object is
//! built elsewhere, so there is no key to read) and a supplied value proved `undefined` into a
//! defaulted member (the initializer wins, no witness). A duplicate key is won by the last
//! property. A value that merely CONTAINS the actual (a comma sequence, conditional,
//! `&&`/`||`/`??`, `void e`) is `Unknown`: only parentheses and TS wrappers around it deliver.
//!
//! A site-less crossing (a JSX attribute) never reaches this proof: the occurrence proof finds
//! no call site, so rule (iv) answers `Unknown` and the crossing passes as it does today.

use tree_sitter::Node;

use super::slot::{Decision, Reject, Slot};
use super::spread::{delivers, is_undefined};
use super::syntax::{children, covers, field, span, txt, unwrap_wrappers};
use crate::ast::ParsedFile;

fn refuse<T>(family: &'static str) -> Result<T, Reject> {
    Err(Reject::Refused(family))
}

/// A plain property key: an identifier or an escape-free string. `None` for a computed key and
/// for any other key kind (numbers and the like never name a pattern key).
fn plain_key<'a>(parsed: &'a ParsedFile, key: Option<Node<'_>>) -> Option<&'a str> {
    let key = key?;
    match key.kind() {
        "property_identifier" => txt(parsed, Some(key)).filter(|text| !text.contains('\\')),
        "string" => {
            let text = txt(parsed, Some(key))?;
            let inner = text.get(1..text.len().checked_sub(1)?)?;
            (!inner.contains('\\')).then_some(inner)
        }
        _ => None,
    }
}

/// The key the pattern leaf `to` takes from the argument, and whether the member has a default.
fn leaf_key<'a>(
    parsed: &'a ParsedFile,
    pattern: Node<'_>,
    to: (usize, usize),
) -> Result<(&'a str, bool), Reject> {
    for member in children(pattern) {
        match member.kind() {
            "shorthand_property_identifier_pattern" if span(member) == to => {
                return Ok((parsed.node_text(&member), false));
            }
            "object_assignment_pattern" => {
                let left = field(Some(member), &["left"]);
                if left.is_some_and(|left| span(left) == to) {
                    return Ok((txt(parsed, left).unwrap_or(""), true));
                }
            }
            "pair_pattern" => {
                let value = field(Some(member), &["value"]);
                let (leaf, defaulted) = match value {
                    Some(value) if value.kind() == "assignment_pattern" => {
                        (field(Some(value), &["left"]), true)
                    }
                    other => (other, false),
                };
                if leaf.is_some_and(|leaf| leaf.kind() == "identifier" && span(leaf) == to) {
                    return match plain_key(parsed, field(Some(member), &["key"])) {
                        Some(key) => Ok((key, defaulted)),
                        None => refuse("destructure_computed_key"),
                    };
                }
                if value.is_some_and(|value| covers(value, to)) {
                    return refuse("destructure_nested_pattern");
                }
            }
            "rest_pattern" if covers(member, to) => return refuse("destructure_rest"),
            _ => {}
        }
    }
    refuse("destructure_leaf_unbound")
}

/// The winning property of `key` in the literal, and whether a spread or computed key came
/// AFTER it (it can override the key at run time; one before it cannot): `(value node,
/// blocked)`.
fn winner<'a>(parsed: &ParsedFile, literal: Node<'a>, key: &str) -> Option<(Node<'a>, bool)> {
    let mut blocked = false;
    let mut won = None;
    for property in children(literal) {
        let (name, value) = match property.kind() {
            "spread_element" => {
                blocked = true;
                continue;
            }
            "pair" => (
                field(Some(property), &["key"]),
                field(Some(property), &["value"]),
            ),
            "method_definition" => (field(Some(property), &["name"]), Some(property)),
            "shorthand_property_identifier" => (Some(property), Some(property)),
            _ => continue,
        };
        if name.is_some_and(|name| name.kind() == "computed_property_name") {
            blocked = true;
        } else if name.is_some_and(|name| name.kind() == "shorthand_property_identifier") {
            let text = txt(parsed, name).unwrap_or("");
            if text.contains('\\') {
                // An escaped spelling can name any key.
                blocked = true;
            } else if text == key {
                won = value;
                blocked = false;
            }
        } else if plain_key(parsed, name) == Some(key) {
            won = value;
            blocked = false;
        } else if plain_key(parsed, name).is_none() {
            // A numeric, escaped or otherwise non-plain key can alias `key` at run time.
            blocked = true;
        }
    }
    won.map(|value| (value, blocked))
}

pub(super) fn prove(slot: &Slot<'_>) -> Decision {
    let formal = slot.formal();
    let Some(pattern) = formal.binding.filter(|_| !formal.rest) else {
        return refuse("destructured_formal");
    };
    let (key, defaulted) = leaf_key(slot.target, pattern, slot.to)?;
    // `__proto__: v` in a literal is the prototype setter, not a data property (a string or
    // number value is ignored), so no pair of that key witnesses a value.
    if key == "__proto__" {
        return refuse("destructure_proto_key");
    }
    let Some(literal) = unwrap_wrappers(Some(slot.actual_arg())).filter(|n| n.kind() == "object")
    else {
        return refuse("object_arg_not_literal");
    };
    let Some((value, blocked)) = winner(slot.caller, literal, key) else {
        return refuse("object_literal_lacks_key");
    };
    // A spread or computed key AFTER the winning key can override it (`{cmd: t, ...e}` with
    // `e.cmd`), so the slot is unproven; one before it cannot (the later explicit key wins,
    // #594: "a spread refuses the keys written before it"). Orchestrator ruling 2026-12-03:
    // the brief had this direction reversed.
    if blocked {
        return refuse("destructure_spread_or_computed_after_key");
    }
    if !covers(value, slot.actual) {
        return refuse("object_key_value_not_actual");
    }
    // Only a value-producing child certifies: `{cmd: (t, "x")}` and `{cmd: c ? t : "x"}` hold
    // the actual's bytes without delivering its value.
    if !delivers(value, slot.actual) {
        return Err(Reject::Unknown("value_not_delivered"));
    }
    if defaulted && is_undefined(Some(value)) {
        return refuse("initializer_instead_of_actual");
    }
    Ok("destructure_literal_key")
}
