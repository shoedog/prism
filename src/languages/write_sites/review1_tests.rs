//! Review round 1 of PR #1100 (track stmt-span S0a): read-modify-write receivers, projections fed
//! from outside their site, and literals called in place. Rule: never `Feeds` for a token that is
//! not a read, never `NotFeeds` where a value can flow; `Unknown` when unsure.
use super::census::Fixture;
use super::FeedRole::{Key, Operand};
use super::FeedVerdict::{Feeds, NotFeeds, Unknown};
use super::NotFeedsReason::{NoValue, NotARead, Outside, OwnReceiver, SiteSlot};
use super::UNKNOWN_PROJECTION;
use crate::languages::Language;

fn py(src: &str) -> Fixture {
    Fixture::new("t.py", src, Language::Python)
}

fn go(src: &str) -> Fixture {
    Fixture::new("t.go", src, Language::Go)
}

/// The verdict of the first token `read` on `line` for the only target starting there.
fn sole(f: &Fixture, read: &str, line: usize) -> super::FeedVerdict {
    let targets = f.feeds.targets_on_line(line);
    assert_eq!(targets.len(), 1, "one target on line {line}: {targets:?}");
    let (s, t) = targets[0];
    f.feeds.verdict(s, t, &f.token(read, line, 0))
}

/// Finding 1, Python: the receiver of an augmented assignment is walked by the value rules, so a
/// field name or a keyword label in it is not a read.
#[test]
fn python_augmented_receiver_reads_only_evaluated_names() {
    let f = py("def g(a, v, k, lookup, i, d, x, f):
    a.b.c += v
    a[lookup(flag=v)].b += v
    a.b[k] += v
    f(kw=1).y += v
    a[i].b += v
    x += v
    d[k] += v
    a.b.c = v
");
    assert_eq!(f.verdict("a", 2, "a", 2), Feeds(Operand));
    assert_eq!(
        f.verdict("b", 2, "a", 2),
        NotFeeds(NotARead),
        "a field name"
    );
    assert_eq!(
        f.verdict("c", 2, "a", 2),
        NotFeeds(SiteSlot),
        "the stored field"
    );
    assert_eq!(
        f.verdict("flag", 3, "a", 3),
        NotFeeds(NotARead),
        "a keyword label"
    );
    assert_eq!(f.verdict("lookup", 3, "a", 3), Feeds(Operand));
    assert_eq!(f.verdict_nth("v", 3, 0, "a", 3), Feeds(Operand));
    assert_eq!(f.verdict("b", 4, "a", 4), NotFeeds(NotARead));
    assert_eq!(f.verdict("k", 4, "a", 4), Feeds(Key), "the stored index");
    assert_eq!(f.verdict("kw", 5, "f", 5), NotFeeds(NotARead));
    assert_eq!(f.verdict("f", 5, "f", 5), Feeds(Operand));
    assert_eq!(f.verdict("i", 6, "a", 6), Feeds(Operand), "an inner index");
    // Controls: a simple-name update, an outer store key, an ordinary store.
    assert_eq!(f.verdict("x", 7, "x", 7), Feeds(Operand));
    assert_eq!(f.verdict("d", 8, "d", 8), Feeds(Operand));
    assert_eq!(f.verdict("k", 8, "d", 8), Feeds(Key));
    assert_eq!(f.verdict("b", 9, "a", 9), NotFeeds(OwnReceiver));
}

/// Finding 1, Go: compound assignment, `++` and `--` on chained targets; type names in the
/// receiver are not reads.
#[test]
fn go_update_receiver_reads_only_evaluated_names() {
    let f = go("package p

func f(a S, v int, k int, x any, p *T, n int) {
\ta.B.C += v
\ta.B.C++
\ta.B.C--
\ta.B[k] += v
\tx.(*S).F += v
\t*p.Q += 1
\tn++
\ta.B.C = v
}
");
    for line in 4..=6 {
        assert_eq!(f.verdict("a", line, "a", line), Feeds(Operand), "{line}");
        assert_eq!(
            f.verdict("B", line, "a", line),
            NotFeeds(NotARead),
            "a field name, line {line}"
        );
    }
    assert_eq!(f.verdict("B", 7, "a", 7), NotFeeds(NotARead));
    assert_eq!(f.verdict("k", 7, "a", 7), Feeds(Key));
    assert_eq!(sole(&f, "x", 8), Feeds(Operand));
    assert_eq!(sole(&f, "S", 8), NotFeeds(NotARead), "a type name");
    assert_eq!(f.verdict("p", 9, "p", 9), Feeds(Operand));
    assert_eq!(f.verdict("Q", 9, "p", 9), NotFeeds(NotARead));
    assert_eq!(f.verdict("n", 10, "n", 10), Feeds(Operand), "control");
    assert_eq!(
        f.verdict("B", 11, "a", 11),
        NotFeeds(OwnReceiver),
        "control"
    );
}

/// Finding 2, Go: a const spec without a value repeats the nearest earlier explicit initializer of
/// its block; that initializer's reads are Unknown for it, every other statement stays Outside.
#[test]
fn go_const_repeat_abstains_on_the_repeated_initializer() {
    let f = go("package p

const (
\ta = src
\tb
\tc, d = one, two
\te, g
)

var z = q
");
    assert_eq!(f.verdict("src", 4, "b", 5), Unknown(UNKNOWN_PROJECTION));
    assert_eq!(f.verdict("one", 6, "e", 7), Unknown(UNKNOWN_PROJECTION));
    assert_eq!(f.verdict("two", 6, "g", 7), Unknown(UNKNOWN_PROJECTION));
    assert_eq!(
        f.verdict("src", 4, "e", 7),
        NotFeeds(Outside),
        "not the nearest explicit initializer"
    );
    assert_eq!(
        f.verdict("q", 10, "b", 5),
        NotFeeds(Outside),
        "another statement"
    );
}

/// Finding 2, Python: a `match` case's `as` alias takes (a part of) the subject.
#[test]
fn python_match_alias_abstains_on_the_subject() {
    let f = py("def g(src, h, other):
    match src:
        case [_] as t if h:
            use(t)
    other = 1
");
    assert_eq!(f.verdict("src", 2, "t", 3), Unknown(UNKNOWN_PROJECTION));
    assert_eq!(f.verdict("h", 3, "t", 3), NotFeeds(Outside), "the guard");
    assert_eq!(
        f.verdict("use", 4, "t", 3),
        NotFeeds(Outside),
        "the case body"
    );
    assert_eq!(f.verdict("other", 5, "t", 3), NotFeeds(Outside));
}

/// Sonnet's SMELL: the argument of an immediately invoked literal may feed its formal. Since the
/// certificate rebuild every call that may invoke the literal abstains, a callback's beside it
/// included (`run` may call its first argument with its second).
#[test]
fn literal_called_in_place_abstains_on_its_arguments() {
    let f = go("package p

func f(a int, run func(func(int), int)) {
\tvar y int
\tgo func(c int) { y = c }(a)
\tdefer (func(c int) { y = c })(a)
\trun(func(c int) { y = c }, a)
\t_ = y
}
");
    assert_eq!(f.verdict("a", 5, "c", 5), Unknown("call_argument"));
    assert_eq!(f.verdict("a", 6, "c", 6), Unknown("call_argument"));
    assert_eq!(
        f.verdict("a", 7, "c", 7),
        Unknown("call_argument"),
        "a callback's sibling argument"
    );
    let p = py("def g(a, k):
    (lambda c: c)(a)
    (lambda c=1: c)(c=a)
    k = lambda c: c
");
    assert_eq!(p.verdict("a", 2, "c", 2), Unknown("call_argument"));
    assert_eq!(p.verdict("a", 3, "c", 3), Unknown("call_argument"));
    assert_eq!(p.verdict("a", 2, "c", 4), NotFeeds(NoValue), "control");
}
