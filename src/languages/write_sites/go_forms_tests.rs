//! Go forms the matrix (`go/m.go`) does not spell: parenthesized and chained store targets,
//! targets rooted at no name, header forms that bind nothing, a range over a string literal or a
//! commented call, an explicitly instantiated generic call and a missing right side. Each row pins
//! the verdict the relation gives today (track stmt-span S0a).
use super::census::{z5_totality, Fixture};
use super::FeedRole::Copy;
use super::FeedVerdict::{self, Feeds, NotFeeds, Unknown};
use super::NotFeedsReason::{NotARead, OwnReceiver};
use super::{table, UNKNOWN_ERROR, UNKNOWN_PROJECTION};
use crate::languages::Language;

const FORMS: &str = "package p

func f(a A, ch chan int, x int) {
\t(x) = 1
\ta.b.c = x
\tg().y = a
\t(a).y = 1
\t[]int{1}[0] = x
\tg() = a
\tfor range ch {
\t}
\tswitch a.(type) {
\t}
\tfor i := range (\"abc\") {
\t}
\tfor i := range h(x /* c */) {
\t}
\tt := k[int, string]()
}
";

fn forms() -> Fixture {
    Fixture::new("f.go", FORMS, Language::Go)
}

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

fn sole_target_verdict(f: &Fixture, read: &str, line: usize) -> FeedVerdict {
    let targets = f.feeds.targets_on_line(line);
    assert_eq!(targets.len(), 1, "one target on line {line}: {targets:?}");
    let (s, t) = targets[0];
    f.feeds.verdict(s, t, &f.token(read, line, 0))
}

#[test]
fn parenthesized_and_chained_store_targets() {
    let f = forms();
    assert_eq!(
        bases(&f, 4),
        vec![Some("x".to_string())],
        "`(x) = 1` writes x"
    );
    assert_eq!(f.verdict("a", 5, "a", 5), NotFeeds(OwnReceiver));
    assert_eq!(f.verdict("x", 5, "a", 5), Feeds(Copy));
    assert_eq!(bases(&f, 6), vec![Some("g".to_string())], "a call root");
    assert_eq!(f.verdict("a", 6, "g", 6), Feeds(Copy));
    assert_eq!(
        bases(&f, 7),
        vec![Some("a".to_string())],
        "a parenthesized root"
    );
}

#[test]
fn targets_rooted_at_no_name() {
    let f = forms();
    assert_eq!(
        bases(&f, 8),
        vec![None],
        "an index into a composite literal"
    );
    assert_eq!(sole_target_verdict(&f, "x", 8), Feeds(Copy));
    assert_eq!(bases(&f, 9), vec![None], "a call target");
    assert_eq!(sole_target_verdict(&f, "a", 9), Feeds(Copy));
}

#[test]
fn header_forms_without_a_name_bind_nothing() {
    let f = forms();
    assert!(f.no_target_on(10..=10), "`for range ch` has no left side");
    assert!(f.no_target_on(12..=12), "a type switch without alias");
}

#[test]
fn range_over_a_literal_or_a_commented_call() {
    let f = forms();
    assert!(
        !f.no_value("i", 14),
        "the index of a string literal has a value slot"
    );
    let (s, _) = f.target("i", 14);
    assert!(
        f.feeds.sites[s as usize].groups.iter().all(Vec::is_empty),
        "a string literal holds no name token"
    );
    assert_eq!(
        f.verdict("x", 16, "i", 16),
        Unknown(UNKNOWN_PROJECTION),
        "the index of a call's result is a projection, a comment inside changes nothing"
    );
}

/// `k` is declared nowhere in the file: a generic function or a generic type (certificate rebuild).
#[test]
fn explicit_type_arguments_are_not_reads() {
    let f = forms();
    assert_eq!(f.verdict("k", 18, "t", 18), Unknown("ident"));
    assert!(f.callee("k", 18, "t", 18));
    assert_eq!(f.verdict("int", 18, "t", 18), NotFeeds(NotARead));
    assert_eq!(f.verdict("string", 18, "t", 18), NotFeeds(NotARead));
}

#[test]
fn missing_right_side_makes_the_site_unknown() {
    let f = Fixture::new("m.go", "package p\n\nfunc f() {\n\ty :=\n}\n", Language::Go);
    let (s, _) = f.target("y", 4);
    assert_eq!(f.feeds.sites[s as usize].unknown, Some(UNKNOWN_ERROR));
}

#[test]
fn z5_totality_on_the_extra_forms() {
    let table = table(Language::Go).expect("go table");
    let f = forms();
    let errors = z5_totality(table, f.parsed.tree.root_node(), FORMS.as_bytes());
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
