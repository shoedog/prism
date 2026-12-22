//! Relation-level rows, Go: every Go row of the stmt-span matrix (`go/m.go`), the addendum rows
//! (class Z) and the pins of brief 8.1 (DESIGN 4.4 wins where they differ: a function literal
//! handed to a call is a callback position, `range` is read by slot, a type-switch alias is Unknown
//! until its pairing is specified).
use super::census::Fixture;
use super::FeedRole::{Argument, Copy, Element, Key, Member, Operand, Receiver};
use super::FeedVerdict::{self, Feeds, NotFeeds, Unknown};
use super::NotFeedsReason::{
    ClosureValue, DiscardedSlot, NotARead, Outside, OwnReceiver, PairedElsewhere,
};
use crate::languages::Language;

const M_GO: &str = include_str!("../../../tests/fixtures/value_feed/matrix/go/m.go");
const CALLBACK: FeedVerdict = Unknown(super::UNKNOWN_CALLBACK);
const PROJECTION: FeedVerdict = Unknown(super::UNKNOWN_PROJECTION);

fn m() -> Fixture {
    Fixture::new("m.go", M_GO, Language::Go)
}

fn inline(src: &str) -> Fixture {
    Fixture::new("t.go", src, Language::Go)
}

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
    row_g01: [("src", 5, "t", 5, Feeds(Argument))],
    row_g02: [("src", 12, "t", 11, Feeds(Argument))],
    row_g03: [("src", 20, "t", 20, Feeds(Argument))],
    row_g04a: [("src", 27, "t", 27, Feeds(Operand))],
    row_g04b: [("src", 35, "t", 34, Feeds(Operand))],
    row_g05: [
        ("src", 42, "t", 41, Feeds(Argument)),
        ("b", 41, "t", 41, Feeds(Receiver)),
        ("With", 42, "t", 41, NotFeeds(NotARead)),
    ],
    row_g05x: [("src", 49, "t", 49, Feeds(Argument)), ("b", 49, "t", 49, Feeds(Receiver))],
    // The matrix file imports nothing: `fmt` is not a proved package (certificate rebuild).
    row_g06: [("src", 57, "t", 55, Feeds(Argument)), ("fmt", 55, "t", 55, Unknown("ident"))],
    row_g07a: [("src", 64, "u", 64, NotFeeds(PairedElsewhere)), ("src", 64, "t", 64, Feeds(Copy))],
    row_g07b: [("src", 72, "u", 71, Feeds(Argument)), ("src", 72, "t", 71, Feeds(Argument))],
    row_g08: [
        ("src", 81, "t", 80, Feeds(Argument)),
        ("src", 81, "err", 80, Feeds(Argument)),
        ("err", 82, "t", 80, NotFeeds(Outside)),
    ],
    row_g09: [("src", 89, "t", 89, Feeds(Argument))],
    row_g10: [("src", 102, "t", 102, Feeds(Argument))],
    row_g10x: [("src", 112, "t", 112, Feeds(Argument))],
    row_g11b: [("src", 135, "t", 134, Feeds(Argument))],
    row_g12a: [("src", 143, "t", 143, NotFeeds(ClosureValue))],
    row_g12b: [("src", 150, "t", 149, CALLBACK), ("run", 149, "t", 149, Unknown("ident"), callee)],
    row_g13: [("src", 157, "a", 157, Feeds(Argument)), ("src", 157, "t", 157, NotFeeds(Outside))],
    row_g14: [("src", 165, "t", 164, Feeds(Element)), ("T", 164, "t", 164, NotFeeds(NotARead))],
    row_g15: [("src", 173, "t", 172, Feeds(Argument))],
    row_g16: [("src", 182, "t", 181, Feeds(Operand)), ("t", 181, "t", 181, Feeds(Operand))],
    row_g17: [("src", 190, "t", 189, Feeds(Element))],
    row_g17x: [("src", 198, "t", 198, Feeds(Element))],
    row_g20: [("src", 206, "t", 206, NotFeeds(Outside))],
    row_g22: [("src", 212, "t", 212, NotFeeds(PairedElsewhere)), ("src", 212, "a", 212, Feeds(Argument))],
    row_g23: [("src", 220, "o", 219, Feeds(Copy)), ("o", 219, "o", 219, NotFeeds(OwnReceiver))],
    row_g40: [("src", 230, "t", 230, Feeds(Argument))],
    row_g41: [("src", 241, "t", 240, Feeds(Argument))],
    // Addendum rows and round-2 controls (class Z).
    row_ga01: [("src", 248, "i", 248, NotFeeds(DiscardedSlot))],
    row_ga01v: [("xs", 256, "i", 256, PROJECTION)],
    row_ga03: [("src", 263, "k", 263, Feeds(Key))],
    row_ga04: [("src", 270, "v", 270, Feeds(Element)), ("src", 270, "k", 270, NotFeeds(PairedElsewhere))],
    row_ga05: [("src", 280, "r", 280, Feeds(Operand))],
    row_ga06: [("src", 288, "r", 288, Feeds(Operand))],
    row_ga07: [("src", 296, "v", 296, Feeds(Element))],
    row_ga08: [("src", 303, "t", 303, Feeds(Operand))],
    row_ga09: [("keep", 309, "t", 309, Feeds(Operand)), ("src", 309, "t", 309, Feeds(Operand))],
    row_ga10: [("src", 315, "t", 315, CALLBACK)],
    row_ga12: [("src", 321, "t", 321, Feeds(Argument)), ("t", 322, "t", 322, Feeds(Operand))],
    row_ga13: [("c1", 330, "c1", 330, PROJECTION)],
    row_ga14: [("src", 337, "ok", 337, Feeds(Key)), ("m", 337, "v", 337, Feeds(Member))],
    row_ga15: [
        ("src", 344, "t", 344, CALLBACK),
        ("x", 344, "t", 344, CALLBACK),
        ("apply", 344, "t", 344, Unknown("ident"), callee),
    ],
    row_ga16: [("d", 351, "d", 351, NotFeeds(OwnReceiver))],
    row_ga17: [("src", 357, "z", 357, Unknown("type_switch_alias"))],
    row_ga18: [("src", 365, "ok", 365, Feeds(Operand)), ("src", 365, "v", 365, Feeds(Operand))],
}

#[test]
fn row_g10_g11_calls_and_returns_have_no_site() {
    let f = m();
    assert!(f.no_target_on(95..=97), "`return` is no site");
    assert!(f.no_target_on(122..=125), "a call statement is no site");
    assert!(
        f.no_value("a", 116) && f.no_value("b", 116),
        "formals have no value"
    );
}

#[test]
fn row_ga08_two_reads_one_line_both_feed() {
    let f = m();
    assert_eq!(f.verdict_nth("src", 303, 1, "t", 303), Feeds(Operand));
}

#[test]
fn pin_a9_c3_deref_store_and_increment() {
    let f = inline("package p\nfunc f(o *O, x int, i int) {\n\t*o = x\n\ti++\n}\n");
    assert_eq!(f.verdict("o", 3, "o", 3), Unknown("deref_store"));
    assert_eq!(f.verdict("x", 3, "o", 3), Feeds(Copy));
    assert_eq!(f.verdict("i", 4, "i", 4), Feeds(Operand));
}

#[test]
fn pin_go_header_forms() {
    let f = inline(
        "package p\nfunc f(x int, ch chan int, m map[string]int) {\n\tvar a, b int = x, 2\n\tswitch z := x.(type) {\n\t}\n\tselect {\n\tcase w := <-ch:\n\t}\n\tfor i := 0; i < x; i++ {\n\t}\n\tmm := map[string]int{x: 1}\n\tv, ok := m[x]\n\tt := func() string { return src }()\n}\n",
    );
    assert_eq!(f.verdict("x", 3, "a", 3), Feeds(Copy));
    assert_eq!(f.verdict("x", 3, "b", 3), NotFeeds(PairedElsewhere));
    assert_eq!(f.verdict("x", 4, "z", 4), Unknown("type_switch_alias"));
    assert_eq!(f.verdict("ch", 7, "w", 7), Feeds(Operand));
    assert_eq!(f.verdict("x", 9, "i", 9), NotFeeds(Outside));
    assert_eq!(f.verdict("x", 11, "mm", 11), Feeds(Element));
    assert_eq!(f.verdict("m", 12, "v", 12), Feeds(Member));
    assert_eq!(f.verdict("x", 12, "ok", 12), Feeds(Key));
    assert_eq!(f.verdict("src", 13, "t", 13), CALLBACK);
}

#[test]
fn pin_a12_formals_receiver_variadic_and_function_type() {
    let f = inline(
        "package p\nfunc (r *R) M(a ...int) (n int) { return }\ntype F func(q int) int\nvar g = func(k int) {}\n",
    );
    assert!(f.no_value("r", 2) && f.no_value("a", 2) && f.no_value("n", 2));
    assert!(
        f.no_target_on(3..=3),
        "a function_type parameter is no site"
    );
    assert!(f.no_value("k", 4), "a function literal's formal");
}

#[test]
fn pin_a11_site_with_a_parse_error_is_unknown() {
    let f = inline("package p\nfunc f(x int) {\n\tu := x\n\tt := wrap(x,\n}\n");
    assert!(
        f.feeds
            .sites
            .iter()
            .any(|s| s.unknown == Some(super::UNKNOWN_ERROR)),
        "the unclosed call makes its site Unknown"
    );
    assert_eq!(f.verdict("x", 3, "u", 3), Feeds(Copy));
}
