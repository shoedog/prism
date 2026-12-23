//! Relation-level rows, Python: every Python row of the stmt-span matrix (`py/m.py`), the
//! addendum rows (class Z) and the pins of brief 8.1 (DESIGN 4.1 and 4.4 win where they differ:
//! a lambda handed to a call is a callback position, a `yield` operand a discarded slot).
use super::census::Fixture;
use super::FeedRole::{Argument, Copy, Element, Key, Member, Operand, Receiver};
use super::FeedVerdict::{self, Feeds, NotFeeds, Unknown};
use super::NotFeedsReason::{
    ClosureValue, ControlTest, DiscardedSlot, NoValue, NotARead, Outside, OwnReceiver,
    PairedElsewhere, SiteSlot,
};
use crate::languages::Language;

const M_PY: &str = include_str!("../../../tests/fixtures/value_feed/matrix/py/m.py");
const CALLBACK: FeedVerdict = Unknown(super::UNKNOWN_CALLBACK);
const PROJECTION: FeedVerdict = Unknown(super::UNKNOWN_PROJECTION);
const CROSS_OWNER: FeedVerdict = Unknown(super::UNKNOWN_CROSS_OWNER);

fn m() -> Fixture {
    Fixture::new("m.py", M_PY, Language::Python)
}

fn inline(src: &str) -> Fixture {
    Fixture::new("t.py", src, Language::Python)
}

/// `row!(id: (read, read line, target, target line, verdict [, callee]) ...)`.
macro_rules! rows {
    ($($id:ident: [$(($read:literal, $rl:literal, $t:literal, $tl:literal, $v:expr $(, $callee:ident)?)),* $(,)?]),* $(,)?) => {
        $(
            #[test]
            fn $id() {
                let f = m();
                $(
                    assert_eq!(f.verdict($read, $rl, $t, $tl), $v, "{} {}@{} -> {}@{}", stringify!($id), $read, $rl, $t, $tl);
                    $( let _ = stringify!($callee); assert!(f.callee($read, $rl, $t, $tl), "{}: {} is the direct callee", stringify!($id), $read); )?
                )*
            }
        )*
    };
}

rows! {
    row_p01: [("src", 3, "t", 3, Feeds(Argument)), ("wrap", 3, "t", 3, Feeds(Receiver), callee)],
    row_p02: [("src", 10, "t", 9, Feeds(Argument))],
    row_p03: [("src", 18, "t", 18, Feeds(Argument))],
    row_p04: [("src", 26, "t", 25, Feeds(Operand))],
    row_p05: [("src", 35, "t", 34, Feeds(Operand))],
    row_p06: [("src", 42, "t", 41, Feeds(Receiver)), ("strip", 43, "t", 41, NotFeeds(NotARead))],
    row_p06x: [("src", 51, "t", 51, Feeds(Receiver))],
    row_p07: [("src", 58, "t", 57, Feeds(Argument)), ("base", 57, "t", 57, Feeds(Receiver))],
    row_p08: [("src", 66, "t", 65, Feeds(Operand))],
    row_p09: [("src", 73, "t", 72, Feeds(Operand))],
    row_p10: [("src", 82, "t", 81, Feeds(Operand)), ("flag", 83, "t", 81, NotFeeds(ControlTest))],
    row_p11: [
        ("src", 92, "t", 91, Feeds(Argument)),
        ("src", 92, "u", 91, Feeds(Argument)),
        ("u", 91, "t", 91, NotFeeds(SiteSlot)),
    ],
    row_p12: [("src", 101, "t", 100, Feeds(Operand)), ("t", 100, "t", 100, Feeds(Operand))],
    row_p13a: [("src", 109, "t", 108, Feeds(Copy)), ("src", 109, "u", 108, NotFeeds(PairedElsewhere))],
    row_p13b: [("src", 118, "u", 117, NotFeeds(PairedElsewhere))],
    row_p14: [("src", 127, "u", 126, Feeds(Argument)), ("src", 127, "t", 126, Feeds(Argument))],
    row_p15: [("src", 134, "u", 134, NotFeeds(PairedElsewhere)), ("src", 134, "t", 134, Feeds(Copy))],
    row_p16: [("src", 141, "t", 142, Feeds(Argument))],
    row_p17: [("src", 149, "t", 148, Feeds(Element))],
    row_p17x: [("src", 156, "t", 156, Feeds(Element))],
    row_p18: [("src", 163, "t", 162, Feeds(Argument))],
    row_p19: [("src", 175, "t", 175, Feeds(Argument))],
    row_p19x: [("src", 184, "t", 184, Feeds(Argument))],
    row_p21b: [("src", 205, "t", 204, Feeds(Argument))],
    row_p22a: [("src", 213, "t", 213, NotFeeds(ClosureValue))],
    row_p22b: [("src", 220, "t", 219, CALLBACK)],
    row_p22c: [
        ("src", 229, "t", 228, Feeds(Argument)),
        // The first `v` is the lambda's formal: a declared name (certificate rebuild).
        ("v", 230, "t", 228, NotFeeds(NotARead)),
        ("key", 230, "t", 228, NotFeeds(NotARead)),
    ],
    row_p23a: [
        ("src", 239, "t", 237, Feeds(Element)),
        ("src", 239, "q", 239, Feeds(Element)),
        ("q", 238, "t", 237, Feeds(Element)),
    ],
    row_p23b: [("q", 247, "t", 247, Feeds(Element)), ("src", 246, "q", 246, Feeds(Copy))],
    row_p24: [("src", 253, "a", 253, Feeds(Argument)), ("src", 253, "t", 253, NotFeeds(Outside))],
    row_p25: [("src", 260, "t", 260, NotFeeds(Outside))],
    row_p27: [("src", 267, "t", 266, Feeds(Element))],
    row_p28: [("src", 275, "t", 274, Feeds(Argument)), ("a", 275, "t", 274, NotFeeds(NotARead))],
    row_p34: [("src", 283, "t", 282, Feeds(Operand))],
    row_p36: [("src", 291, "a", 290, Feeds(Argument)), ("src", 291, "t", 292, NotFeeds(Outside))],
    row_p37: [("src", 300, "d", 298, Feeds(Copy)), ("d", 298, "d", 298, NotFeeds(OwnReceiver))],
    row_p38: [("src", 307, "t", 306, Feeds(Argument)), ("str", 306, "t", 306, NotFeeds(SiteSlot))],
    row_p39: [("src", 315, "t", 314, Feeds(Argument))],
    row_p40: [("src", 325, "t", 325, Feeds(Argument))],
    row_p41: [("src", 335, "t", 334, Feeds(Argument))],
    row_p42: [("src", 343, "d", 343, Feeds(Key)), ("d", 343, "d", 343, NotFeeds(OwnReceiver))],
    row_p43: [
        ("src", 349, "a", 349, Feeds(Argument)),
        ("src", 349, "t", 349, NotFeeds(Outside)),
        ("clean", 349, "t", 349, Feeds(Argument), callee),
    ],
    row_p44: [("src", 353, "other", 353, NotFeeds(NoValue))],
    // Addendum rows and round-2 controls (class Z).
    row_pa01: [
        ("src", 360, "t", 360, Feeds(Copy)),
        ("src", 360, "u", 360, Feeds(Copy)),
        ("u", 360, "t", 360, NotFeeds(SiteSlot)),
    ],
    row_pa01u: [("src", 366, "u", 366, Feeds(Copy))],
    row_pa04: [("E", 389, "t", 389, NotFeeds(NoValue))],
    row_pa05: [("t", 396, "t", 396, Feeds(Operand))],
    row_pa06: [("src", 402, "i", 402, Feeds(Element)), ("src", 402, "v", 402, Feeds(Element))],
    row_pa08: [
        ("q", 408, "t", 408, NotFeeds(NotARead)),
        ("src", 408, "t", 408, CALLBACK),
        ("xs", 408, "t", 408, Feeds(Argument)),
        ("map", 408, "t", 408, Feeds(Argument), callee),
        ("list", 408, "t", 408, Feeds(Receiver), callee),
    ],
    row_pa09: [("src", 414, "t", 414, CALLBACK), ("xs", 414, "t", 414, Feeds(Argument))],
    row_pa10: [("src", 420, "t", 420, CALLBACK)],
    row_pa11: [("src", 426, "t", 426, NotFeeds(ClosureValue))],
    row_pa13: [("keep", 432, "t", 432, Feeds(Operand)), ("src", 432, "t", 432, Feeds(Operand))],
    row_pa14: [("src", 438, "t", 438, Feeds(Element))],
    row_pa15: [("src", 444, "a", 444, Feeds(Copy))],
    row_pa18: [("src", 463, "t", 463, CROSS_OWNER)],
    row_pa19: [("src", 468, "k", 468, Feeds(Element)), ("src", 468, "v", 468, Feeds(Element))],
    row_pa20: [("src", 474, "b", 474, Feeds(Element)), ("src", 474, "a", 474, Feeds(Element))],
    row_pa21: [("src", 483, "t", 483, Feeds(Argument)), ("keep", 483, "t", 483, Feeds(Argument))],
    row_pa23: [("d", 490, "d", 490, NotFeeds(OwnReceiver)), ("clean", 490, "d", 490, Feeds(Receiver), callee)],
    row_pa24: [("str", 496, "t", 496, NotFeeds(NoValue))],
    row_pa25: [("a", 504, "t", 504, PROJECTION)],
    row_pa27: [
        ("delta", 518, "src", 518, NotFeeds(Outside)),
        ("delta", 518, "t", 518, Feeds(Operand)),
        ("t", 518, "t", 518, Feeds(Operand)),
    ],
}

#[test]
fn row_p19_p21_calls_and_returns_have_no_site() {
    let f = m();
    assert!(f.no_target_on(169..=171), "`return` is no site");
    assert!(f.no_target_on(194..=197), "a call statement is no site");
    assert!(
        f.no_value("a", 188) && f.no_value("b", 188),
        "formals have no value"
    );
}

#[test]
fn row_pa02_pa16_pa17_bind_no_value_site() {
    let f = m();
    assert!(
        f.no_target_on(372..=373),
        "decorator and nested def: no site (seam py-defs)"
    );
    assert!(f.no_target_on(379..=381));
    assert!(f.no_target_on(450..=450), "import binding: not a site (C4)");
    assert!(f.no_target_on(457..=457), "`del` is not a site");
}

#[test]
fn row_pa26_mixed_occurrences_on_one_line() {
    let f = m();
    // `t = (max([0], key=lambda _: x), (x := ""), x)`: one node, three verdicts.
    assert_eq!(f.verdict_nth("x", 511, 0, "t", 511), CALLBACK);
    assert_eq!(f.verdict_nth("x", 511, 1, "t", 511), NotFeeds(SiteSlot));
    assert_eq!(f.verdict_nth("x", 511, 2, "t", 511), Feeds(Element));
}

#[test]
fn pin_conditional_test_and_arm() {
    let f = inline("def g(x):\n    t = x if x else 0\n");
    assert_eq!(f.verdict_nth("x", 2, 0, "t", 2), Feeds(Operand));
    assert_eq!(f.verdict_nth("x", 2, 1, "t", 2), NotFeeds(ControlTest));
}

#[test]
fn pin_nested_write_yields_its_value() {
    let f = inline("def g(x):\n    u = (w := x) + 1\n");
    assert_eq!(f.verdict("x", 2, "u", 2), Feeds(Operand));
    assert_eq!(f.verdict("x", 2, "w", 2), Feeds(Copy));
    assert_eq!(f.verdict("w", 2, "u", 2), NotFeeds(SiteSlot));
}

#[test]
fn pin_a3_subscript_read_is_member_and_key() {
    let f = inline("def g(d, k):\n    t = d[k]\n");
    assert_eq!(f.verdict("d", 2, "t", 2), Feeds(Member));
    assert_eq!(f.verdict("k", 2, "t", 2), Feeds(Key));
}

#[test]
fn pin_a7_a8_unlisted_python_forms() {
    let f = inline(
        "def g(xs, x):\n    t = [z for z in xs if c(y)]\n    t = (lambda: x)()\n    t = lambda q=x: q\n    t = yield x\n",
    );
    assert_eq!(f.verdict("y", 2, "t", 2), NotFeeds(ControlTest));
    assert_eq!(
        f.verdict("x", 3, "t", 3),
        CALLBACK,
        "an immediately called lambda"
    );
    assert_eq!(f.verdict("x", 4, "t", 4), Unknown("lambda_default"));
    assert_eq!(
        f.verdict("x", 4, "q", 4),
        CROSS_OWNER,
        "a default runs in the enclosing scope"
    );
    assert_eq!(
        f.verdict("x", 5, "t", 5),
        NotFeeds(DiscardedSlot),
        "DESIGN 4.1: yield operand"
    );
}

#[test]
fn pin_no_value_sites_and_comment_between_arms() {
    let f = inline(
        "def g(a, b, c):\n    y: int\n    try:\n        pass\n    except E as e:\n        pass\n    t = (  # c\n        a if b else c)\n",
    );
    assert!(f.no_value("y", 2), "annotation-only assignment");
    assert!(f.no_value("e", 5), "except alias");
    assert_eq!(f.verdict("a", 8, "t", 7), Feeds(Operand));
    assert_eq!(f.verdict("b", 8, "t", 7), NotFeeds(ControlTest));
    assert_eq!(f.verdict("c", 8, "t", 7), Feeds(Operand));
}

#[test]
fn pin_match_as_is_projection_with_alias_has_value() {
    let f = inline(
        "def g(s, x):\n    match s:\n        case [a, b] as t:\n            pass\n    with x as w:\n        pass\n    from __future__ import annotations\n",
    );
    assert_eq!(f.verdict("a", 3, "t", 3), PROJECTION);
    assert_eq!(f.verdict("x", 5, "w", 5), Feeds(Copy));
    assert!(
        f.no_target_on(7..=7),
        "`from __future__ import` is not a site"
    );
}

#[test]
fn pin_pattern_against_literal_and_call() {
    let f = inline("def g(x, y):\n    a, *b = x, y, 1\n    c, d = f(x)\n    e, h = 1, y, 3\n");
    assert_eq!(
        f.verdict("x", 2, "a", 2),
        PROJECTION,
        "a star against a literal"
    );
    assert_eq!(
        f.verdict("x", 3, "d", 3),
        Feeds(Argument),
        "a single value: all <- all"
    );
    assert_eq!(f.verdict("y", 4, "h", 4), PROJECTION, "unequal lengths");
}

#[test]
fn pin_a11_site_with_a_parse_error_is_unknown() {
    let f = inline("def g(x):\n    u = x\n    t = [x, ?]\n");
    assert!(
        f.feeds
            .sites
            .iter()
            .any(|s| s.unknown == Some(super::UNKNOWN_ERROR)),
        "an ERROR node inside the value makes its site Unknown"
    );
    assert_eq!(
        f.verdict("x", 2, "u", 2),
        Feeds(Copy),
        "a clean site keeps its verdicts"
    );
}
