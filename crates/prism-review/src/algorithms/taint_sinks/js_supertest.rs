//! supertest request builders as a proven non-sink for `send` / `write` (#1014).
//!
//! Positive evidence only. A receiver is a builder when it is a chain `ROOT(..).m1(..)...` whose
//! every method is in `SUPERTEST_BUILDER` and whose root callee is an identifier or a call that
//! `is_module` proves to be `supertest`, or an identifier with exactly one never-written binding
//! (one hop) whose initializer is such a chain. `request.agent(app)` and helper returns are not
//! covered; every unproven receiver keeps the name-based outcome.

use super::callee::{peel, Src};
use super::js_modules::{is_module, one_hop};
use tree_sitter::Node;

const SUPERTEST: &[&str] = &["supertest"];
const SUPERTEST_BUILDER: &[&str] = &[
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "del",
    "head",
    "options",
    "set",
    "type",
    "accept",
    "query",
    "auth",
    "field",
    "attach",
    "expect",
    "timeout",
    "redirects",
    "buffer",
    "parse",
    "serialize",
    "responseType",
    "send",
    "write",
];

pub(super) fn is_builder<'t>(p: Src<'t>, receiver: Node<'t>) -> bool {
    let r = peel(receiver);
    if r.kind() == "identifier" {
        return one_hop(p, r, p.node_text(&r)).is_some_and(|init| chain(p, init));
    }
    chain(p, r)
}

fn chain<'t>(p: Src<'t>, node: Node<'t>) -> bool {
    let mut n = peel(node);
    loop {
        if n.kind() != "call_expression" {
            return false;
        }
        let Some(f) = n.child_by_field_name("function").map(peel) else {
            return false;
        };
        match f.kind() {
            "member_expression" => {
                let named = f
                    .child_by_field_name("property")
                    .is_some_and(|m| SUPERTEST_BUILDER.contains(&p.node_text(&m)));
                let Some(obj) = f.child_by_field_name("object").filter(|_| named) else {
                    return false;
                };
                n = peel(obj);
            }
            "identifier" | "call_expression" => return is_module(p, f, SUPERTEST, 0),
            _ => return false,
        }
    }
}
