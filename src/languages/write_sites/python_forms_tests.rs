//! Python forms the matrix (`py/m.py`) does not spell: store targets rooted through a chain, the
//! Python 2 and `except*` clauses, an `as` expression outside a clause, a callee chain, an
//! f-string's format specifier, a parenthesized value against a pattern and a comprehension with
//! several iterables. Each row pins the verdict the relation gives today (track stmt-span S0a).
use super::census::{z5_totality, Fixture};
use super::FeedRole::{Argument, Copy, Element, Key, Operand, Receiver};
use super::FeedVerdict::{Feeds, NotFeeds, Unknown};
use super::NotFeedsReason::{OwnReceiver, PairedElsewhere};
use super::{table, FeedVerdict};
use crate::languages::Language;

fn inline(src: &str) -> Fixture {
    Fixture::new("t.py", src, Language::Python)
}

/// The base name of every target starting on `line` (`None`: the target is not rooted at a name).
fn bases(f: &Fixture, line: usize) -> Vec<Option<String>> {
    f.feeds
        .targets_on_line(line)
        .iter()
        .map(|&(s, t)| {
            let target = &f.feeds.sites[s as usize].targets[t as usize];
            target
                .base
                .as_ref()
                .map(|b| f.parsed.source[b.clone()].to_string())
        })
        .collect()
}

/// The verdict of the `nth` token `read` on `line` for the only target starting on `line`.
fn sole_target_verdict(f: &Fixture, read: &str, line: usize, nth: usize) -> FeedVerdict {
    let targets = f.feeds.targets_on_line(line);
    assert_eq!(targets.len(), 1, "one target on line {line}: {targets:?}");
    let (s, t) = targets[0];
    f.feeds.verdict(s, t, &f.token(read, line, nth))
}

#[test]
fn store_targets_rooted_through_a_chain() {
    let f = inline(
        "def g(x, a, i, j):\n    a.b.c = x\n    a[i][j] = x\n    h(x).y = x\n    (a).b = x\n    [a][0] = x\n    \"s\".y = x\n",
    );
    assert_eq!(f.verdict("a", 2, "a", 2), NotFeeds(OwnReceiver));
    assert_eq!(f.verdict("x", 2, "a", 2), Feeds(Copy));
    assert_eq!(
        f.verdict("i", 3, "a", 3),
        NotFeeds(OwnReceiver),
        "an inner index belongs to the receiver"
    );
    assert_eq!(f.verdict("j", 3, "a", 3), Feeds(Key), "the stored index");
    assert_eq!(bases(&f, 4), vec![Some("h".to_string())], "a call root");
    assert_eq!(f.verdict_nth("x", 4, 0, "h", 4), NotFeeds(OwnReceiver));
    assert_eq!(f.verdict_nth("x", 4, 1, "h", 4), Feeds(Copy));
    assert_eq!(
        bases(&f, 5),
        vec![Some("a".to_string())],
        "a parenthesized root"
    );
    assert_eq!(f.verdict("a", 5, "a", 5), NotFeeds(OwnReceiver));
    assert_eq!(bases(&f, 6), vec![None], "a list literal is no name root");
    assert_eq!(sole_target_verdict(&f, "a", 6, 0), NotFeeds(OwnReceiver));
    assert_eq!(sole_target_verdict(&f, "x", 6, 0), Feeds(Copy));
    assert_eq!(bases(&f, 7), vec![None], "a string literal is no name root");
    assert_eq!(sole_target_verdict(&f, "x", 7, 0), Feeds(Copy));
}

#[test]
fn augmented_store_reads_its_receiver() {
    let f = inline("def g(o, x):\n    o.n += x\n    \"s\".n += x\n");
    assert_eq!(
        f.verdict("o", 2, "o", 2),
        Feeds(Operand),
        "the receiver is read once"
    );
    assert_eq!(f.verdict("x", 2, "o", 2), Feeds(Operand));
    assert_eq!(bases(&f, 3), vec![None]);
    assert_eq!(sole_target_verdict(&f, "x", 3, 0), Feeds(Operand));
}

#[test]
fn python2_except_alias_binds_without_a_value() {
    let f = inline("try:\n    pass\nexcept E, e:\n    pass\nexcept E, h():\n    pass\n");
    assert!(f.no_value("e", 3), "`except E, e` binds e from no value");
    assert_eq!(bases(&f, 5), vec![None], "a call alias is no name target");
    let (s, t) = f.feeds.targets_on_line(5)[0];
    assert!(f.feeds.sites[s as usize].targets[t as usize]
        .group
        .is_none());
    assert_eq!(
        f.feeds.verdict(s, t, &f.token("h", 5, 0)),
        NotFeeds(super::NotFeedsReason::NoValue)
    );
}

#[test]
fn except_star_alias_is_the_as_pattern_site_only() {
    let f = inline("try:\n    pass\nexcept* E as g:\n    pass\nexcept* (A, B):\n    pass\n");
    assert!(f.no_value("g", 3));
    assert_eq!(
        bases(&f, 3),
        vec![Some("g".to_string())],
        "the group clause adds no second target for the alias"
    );
    assert!(
        f.no_target_on(5..=5),
        "a group clause without alias binds nothing"
    );
}

#[test]
fn as_expression_outside_a_clause_is_unknown() {
    let f = inline("def g(x):\n    t = h(x as y)\n");
    assert_eq!(f.verdict("x", 2, "y", 2), Unknown("as_pattern"));
}

#[test]
fn callee_chain_operands_are_receivers() {
    let f = inline("def g(f, h, x):\n    t = (f or h)(x)\n");
    assert_eq!(f.verdict("f", 2, "t", 2), Feeds(Receiver));
    assert_eq!(f.verdict("h", 2, "t", 2), Feeds(Receiver));
    assert_eq!(f.verdict("x", 2, "t", 2), Feeds(Argument));
    assert!(
        !f.callee("f", 2, "t", 2),
        "f is inside the callee, not the callee"
    );
}

#[test]
fn f_string_format_specifier_feeds() {
    let f = inline("def g(x, w):\n    t = f\"{x!r:>{w}}\"\n");
    assert_eq!(f.verdict("x", 2, "t", 2), Feeds(Operand));
    assert_eq!(
        f.verdict("w", 2, "t", 2),
        Feeds(Operand),
        "a nested field of the specifier"
    );
}

#[test]
fn parenthesized_literal_pairs_element_wise() {
    let f = inline("def g(x, y):\n    a, b = ((x, y))\n");
    assert_eq!(f.verdict("x", 2, "a", 2), Feeds(Copy));
    assert_eq!(f.verdict("y", 2, "a", 2), NotFeeds(PairedElsewhere));
    assert_eq!(f.verdict("y", 2, "b", 2), Feeds(Copy));
}

#[test]
fn comprehension_over_several_iterables_takes_each() {
    let f = inline("def g(a, b):\n    t = [z for z in a, b]\n");
    assert_eq!(f.verdict("a", 2, "z", 2), Feeds(Element));
    assert_eq!(f.verdict("b", 2, "z", 2), Feeds(Element));
}

/// Census Z5 over these forms and a typed lambda default: every step is total.
#[test]
fn z5_totality_on_the_extra_forms() {
    let table = table(Language::Python).expect("python table");
    for src in [
        "def g(x, a, i, j):\n    a.b.c = x\n    a[i][j] = x\n    h(x).y = x\n    [a][0] = x\n",
        "try:\n    pass\nexcept E, e:\n    pass\nexcept E, h():\n    pass\n",
        "try:\n    pass\nexcept* E as g:\n    pass\n",
        "def g(o, x):\n    o.n += x\n    \"s\".n += x\n",
        "def g(f, h, x, w):\n    t = (f or h)(x)\n    t = f\"{x!r:>{w}}\"\n    a, b = ((x, w))\n",
        "def g(a, b, x):\n    t = [z for z in a, b]\n    t = lambda q: int = x: q\n",
    ] {
        let f = inline(src);
        let errors = z5_totality(table, f.parsed.tree.root_node(), src.as_bytes());
        assert!(errors.is_empty(), "{src}\n{}", errors.join("\n"));
    }
}
