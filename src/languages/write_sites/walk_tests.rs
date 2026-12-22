//! The generic walk and `WriteSite::verdict` over a toy table (Python grammar, a few kinds).
use super::*;
use crate::ast::ParsedFile;

fn toy_site<'t>(node: Node<'t>, _src: &[u8]) -> Option<SiteShape<'t>> {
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
    })
}

fn toy_step<'t>(node: Node<'t>, _src: &[u8]) -> Step<'t> {
    match node.kind() {
        "identifier" => Step::Read,
        "call" => children_by(node, |f, _, _| match f {
            Some("function") => Slot::Callee,
            _ => Slot::Arguments,
        }),
        "argument_list" | "parenthesized_expression" => children_by(node, |_, _, _| Slot::Same),
        "lambda" => children_by(node, |_, _, _| Slot::Deferred),
        "attribute" => children_by(node, |f, _, _| match f {
            Some("object") => Slot::Object,
            _ => Slot::Stop(NotFeedsReason::NotARead),
        }),
        "integer" => Step::Opaque,
        _ => Step::Unknown,
    }
}

static TOY: Table = Table {
    kinds: &[],
    name_leaves: &["identifier"],
    non_write_pairs: &[],
    fields: &[],
    site: toy_site,
    step: toy_step,
};

fn sites(src: &str) -> (Vec<WriteSite>, String) {
    let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
    let out = walk::collect_sites(&TOY, parsed.tree.root_node(), src.as_bytes());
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
