//! The relation's API edges (track stmt-span S0a): `WriteSite::verdict` on a site-wide Unknown and
//! on a missing target, the reason names, the tables of the JavaScript family (none until S0b),
//! a slot the table does not hold, and `FileFeeds`' error, missing-site and occurrence-count arms.
use super::census::Fixture;
use super::FeedVerdict::{Feeds, Unknown};
use super::{
    table, FeedRole, NotFeedsReason, SlotClass, WriteSite, UNKNOWN_CROSS_OWNER, UNKNOWN_ERROR,
    UNKNOWN_PROJECTION,
};
use crate::languages::Language;
use std::collections::BTreeSet;

fn site(unknown: Option<&'static str>) -> WriteSite {
    WriteSite {
        kind: "assignment",
        span: 10..20,
        node_span: 10..20,
        targets: Vec::new(),
        groups: Vec::new(),
        unknown,
        remote: Vec::new(),
        candidates: Vec::new(),
        region: None,
    }
}

#[test]
fn site_wide_unknown_inside_and_outside() {
    let as_pattern = site(Some("as_pattern"));
    assert_eq!(as_pattern.verdict(0, &(12..13)), Unknown("as_pattern"));
    assert_eq!(
        as_pattern.verdict(0, &(30..31)),
        Unknown("no_target"),
        "outside the site a non-ERROR tag does not apply"
    );
    let error = site(Some(UNKNOWN_ERROR));
    assert_eq!(
        error.verdict(0, &(30..31)),
        Unknown(UNKNOWN_ERROR),
        "an ERROR site is Unknown for every token of the file"
    );
    assert_eq!(site(None).verdict(3, &(12..13)), Unknown("no_target"));
}

#[test]
fn not_feeds_reason_names_are_distinct() {
    use NotFeedsReason::*;
    let all = [
        Outside,
        PairedElsewhere,
        SiteSlot,
        OwnReceiver,
        ClosureValue,
        ControlTest,
        DiscardedSlot,
        NotARead,
        NoValue,
    ];
    let names: BTreeSet<&str> = all.iter().map(|r| r.name()).collect();
    assert_eq!(names.len(), all.len(), "{names:?}");
    assert_eq!(Outside.name(), "outside");
    assert_eq!(ControlTest.name(), "test_only");
}

#[test]
fn javascript_family_has_no_table_until_s0b() {
    for language in [Language::JavaScript, Language::TypeScript, Language::Tsx] {
        assert!(table(language).is_none(), "{language:?}");
        let parsed = crate::ast::ParsedFile::parse("a.js", "let t = x;\n", language).unwrap();
        assert!(parsed.value_feeds().is_none(), "{language:?}");
    }
}

#[test]
fn slot_lookup_prefers_the_child_row_then_the_wildcard() {
    let py = table(Language::Python).unwrap();
    assert_eq!(
        py.slot("lambda_parameters", "*", "identifier"),
        Some(SlotClass::Declared)
    );
    assert_eq!(
        py.slot("lambda_parameters", "*", "default_parameter"),
        Some(SlotClass::Structural)
    );
    assert_eq!(py.slot("no_such_kind", "*", "identifier"), None);
}

/// A slot without a row (a runtime shape the grammar does not list) makes the tokens below it
/// Unknown, tagged by the parent kind.
#[test]
fn a_slot_without_a_row_abstains() {
    let mut s = site(None);
    s.candidates = vec![(12..13, "call_argument"), (14..16, "exception_transfer")];
    s.region = Some(10..20);
    s.targets.push(super::SiteTarget {
        span: 10..11,
        base: Some(10..11),
        group: None,
        own: Vec::new(),
        unknown: None,
    });
    assert_eq!(s.verdict(0, &(12..13)), Unknown("call_argument"));
    assert_eq!(s.verdict(0, &(15..16)), Unknown("exception_transfer"));
    assert_eq!(s.verdict(0, &(30..31)), Unknown(UNKNOWN_CROSS_OWNER));
    assert_eq!(
        s.verdict(0, &(17..18)),
        super::FeedVerdict::NotFeeds(NotFeedsReason::NoValue)
    );
}

#[test]
fn token_under_an_error_node_is_unknown_for_any_site() {
    let f = Fixture::new(
        "e.py",
        "def g(x):\n    u = x\n    t = x +\n",
        Language::Python,
    );
    let (s, t) = f.target("u", 2);
    assert_eq!(
        f.feeds.verdict(s, t, &f.token("x", 2, 0)),
        Feeds(FeedRole::Copy)
    );
    assert_eq!(
        f.feeds.verdict(s, t, &f.token("x", 3, 0)),
        Unknown(UNKNOWN_ERROR),
        "a token inside an ERROR node"
    );
}

#[test]
fn missing_site_index_answers_without_a_site() {
    let f = Fixture::new("e.py", "def g(x):\n    u = x\n", Language::Python);
    let tok = f.token("x", 2, 0);
    let missing = f.feeds.sites.len() as u32 + 5;
    assert!(f.feeds.site(missing).is_none());
    assert_eq!(f.feeds.verdict(missing, 0, &tok), Unknown("no_site"));
    assert_eq!(f.feeds.outside_class(&f.parsed, missing, &tok), "sibling");
}

#[test]
fn occurrence_counts_by_scope() {
    let f = Fixture::new("m.py", "y = 1\nx = y\n", Language::Python);
    let counts = f.feeds.occurrence_counts(&f.parsed);
    let row = &counts["module.assignment"];
    assert_eq!(row["sites"], 2, "{counts:?}");
    assert_eq!(row["reads"], 1, "{counts:?}");
}

#[test]
fn occurrence_counts_count_a_token_shared_by_two_groups_once() {
    let f = Fixture::new(
        "r.go",
        "package p\n\nfunc f(xs []int) {\n\tfor i, v := range xs {\n\t\t_ = i + v\n\t}\n}\n",
        Language::Go,
    );
    let (s, i) = f.target("i", 4);
    let (_, v) = f.target("v", 4);
    let xs = f.token("xs", 4, 0);
    assert_eq!(f.feeds.verdict(s, i, &xs), Unknown(UNKNOWN_PROJECTION));
    assert_eq!(f.feeds.verdict(s, v, &xs), Feeds(FeedRole::Element));
    let counts = f.feeds.occurrence_counts(&f.parsed);
    let row = &counts["function.range_clause"];
    assert_eq!(row["sites"], 1, "{counts:?}");
    assert_eq!(
        row.get("reads"),
        Some(&1),
        "xs counted once, as a read: it feeds v: {counts:?}"
    );
    assert_eq!(row.get("unknown_reads"), None, "{counts:?}");
}

/// Review round 1, finding 3: a token counts by its effective verdicts over every target. A read
/// that feeds one target and is a discarded slot of another is a read.
#[test]
fn occurrence_counts_count_a_literal_range_element_as_a_read() {
    let f = Fixture::new(
        "r.go",
        "package p\n\nfunc f(x int) {\n\tfor i, v := range []int{x} {\n\t\t_ = i + v\n\t}\n}\n",
        Language::Go,
    );
    let counts = f.feeds.occurrence_counts(&f.parsed);
    let row = &counts["function.range_clause"];
    assert_eq!(row.get("reads"), Some(&1), "{counts:?}");
}

/// Review round 1, finding 3: a malformed site's reads are Unknown, never counted as reads.
#[test]
fn occurrence_counts_do_not_count_reads_of_an_error_site() {
    let f = Fixture::new("e.py", "def g(x):\n    t = [x, ?]\n", Language::Python);
    let counts = f.feeds.occurrence_counts(&f.parsed);
    let row = counts.get("function.assignment");
    assert!(
        row.is_some_and(|r| r.get("sites") == Some(&1)),
        "{counts:?}"
    );
    assert_eq!(row.and_then(|r| r.get("reads")), None, "{counts:?}");
}
