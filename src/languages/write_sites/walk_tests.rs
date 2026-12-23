//! The generic walk and `WriteSite::verdict` over a toy table (Python grammar, a few kinds).
use super::*;
use crate::ast::ParsedFile;

fn toy_site<'t>(node: Node<'t>, _src: &[u8], _cx: &FileCx) -> Option<SiteShape<'t>> {
    if node.kind() != "assignment" {
        return None;
    }
    let left = node.child_by_field_name("left")?;
    let right = node.child_by_field_name("right")?;
    Some(SiteShape {
        node,
        pairs: vec![Pair {
            targets: vec![TargetShape::name(left)],
            value: ValueShape::Expr {
                root: right,
                imposed: None,
            },
        }],
        unknown: None,
        remote: Vec::new(),
        candidates: Vec::new(),
        region: None,
    })
}

fn toy_rule(
    name: &'static str,
    _: Node<'_>,
    _: Node<'_>,
    _: usize,
    _: &[u8],
    _: &FileCx,
) -> SlotClass {
    SlotClass::Undecided(name)
}

fn toy_leaf(_: Node<'_>, class: LeafClass, _: &[u8], _: &FileCx) -> LeafVerdict {
    match class {
        LeafClass::Read => LeafVerdict::Read,
        _ => LeafVerdict::Skip,
    }
}

static TOY: Table = Table {
    kinds: &[],
    slots: &[
        ("argument_list", "*", "*", SlotClass::Same),
        ("attribute", "attribute", "*", SlotClass::Label),
        ("attribute", "object", "*", SlotClass::Object),
        ("call", "arguments", "*", SlotClass::Arguments),
        ("call", "function", "*", SlotClass::Callee),
        ("lambda", "body", "*", SlotClass::Deferred),
        ("lambda", "parameters", "*", SlotClass::Deferred),
        ("parenthesized_expression", "*", "*", SlotClass::Same),
    ],
    leaves: &[
        ("identifier", LeafClass::Read),
        ("integer", LeafClass::Constant),
    ],
    non_write_pairs: &[],
    fields: &[],
    calls: &[],
    literals: &[],
    members: &[],
    implicit_calls: &[],
    cx: |_, _| None,
    site: toy_site,
    rule: toy_rule,
    leaf: toy_leaf,
};

fn sites(src: &str) -> (Vec<WriteSite>, String) {
    let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
    let cx = FileCx::default();
    let out = walk::collect_sites(&TOY, parsed.tree.root_node(), src.as_bytes(), &cx);
    (out, src.to_string())
}

fn verdict(sites: &[WriteSite], src: &str, site: usize, needle: &str, nth: usize) -> FeedVerdict {
    let at = src.match_indices(needle).nth(nth).unwrap().0;
    sites[site].verdict(0, &(at..at + needle.len()))
}

#[test]
fn callee_argument_and_callback_roles() {
    let (s, src) = sites("t = f(x, lambda: y)\n");
    assert_eq!(
        verdict(&s, &src, 0, "f", 0),
        FeedVerdict::Feeds(FeedRole::Receiver)
    );
    assert_eq!(
        verdict(&s, &src, 0, "x", 0),
        FeedVerdict::Feeds(FeedRole::Argument)
    );
    assert_eq!(
        verdict(&s, &src, 0, "y", 0),
        FeedVerdict::Unknown(UNKNOWN_CALLBACK)
    );
    let read = s[0].groups[0].iter().find(|r| r.span.start == 4).unwrap();
    assert!(read.callee_name);
}

#[test]
fn stored_closure_chain_and_outside() {
    let (s, src) = sites("t = lambda: yy\nu = aa.bb.cc(zz)\nw = 1; vv = qq\n");
    assert_eq!(
        verdict(&s, &src, 0, "yy", 0),
        FeedVerdict::NotFeeds(NotFeedsReason::ClosureValue)
    );
    assert_eq!(
        verdict(&s, &src, 1, "aa", 0),
        FeedVerdict::Feeds(FeedRole::Receiver)
    );
    assert_eq!(
        verdict(&s, &src, 1, "cc", 0),
        FeedVerdict::NotFeeds(NotFeedsReason::NotARead)
    );
    assert_eq!(
        verdict(&s, &src, 1, "zz", 0),
        FeedVerdict::Feeds(FeedRole::Argument)
    );
    assert_eq!(
        verdict(&s, &src, 2, "qq", 0),
        FeedVerdict::NotFeeds(NotFeedsReason::Outside)
    );
    assert_eq!(
        verdict(&s, &src, 3, "qq", 0),
        FeedVerdict::Feeds(FeedRole::Copy)
    );
    assert_eq!(
        verdict(&s, &src, 3, "vv", 0),
        FeedVerdict::NotFeeds(NotFeedsReason::SiteSlot)
    );
    // An immediately called lambda is in the callee chain: a callback position.
    let (s, src) = sites("t = (lambda: y)()\n");
    assert_eq!(
        verdict(&s, &src, 0, "y", 0),
        FeedVerdict::Unknown(UNKNOWN_CALLBACK)
    );
}

#[test]
fn unlisted_kind_is_unknown_and_error_site_is_unknown() {
    let (s, src) = sites("t = [k]\n");
    assert_eq!(verdict(&s, &src, 0, "k", 0), FeedVerdict::Unknown("list"));
    let (s, src) = sites("t = f(x,\n");
    assert!(
        s.iter().all(|w| w.unknown.is_some()) || s.is_empty(),
        "{src}"
    );
}
