//! Certificate rows (controller ruling 2026-12-22, after review round 2 of PR #1100): every example
//! of the three reviews, the members the slot enumeration added, and one row per table class.
//! `Feeds(role)` only when every step from the token up to the value root is a value slot of the
//! generated table and the token is a read; `NotFeeds` only for a named proof; `Unknown` otherwise.
use super::census::Fixture;
use super::FeedRole::{Argument, Copy, Element, Key, Member, Operand, Receiver};
use super::FeedVerdict::{self, Feeds, NotFeeds, Unknown};
use super::NotFeedsReason::{
    ClosureValue, ControlTest, DiscardedSlot, NoValue, NotARead, Outside, OwnReceiver,
    PairedElsewhere, SiteSlot,
};
use crate::languages::Language;

fn py(src: &str) -> Fixture {
    Fixture::new("t.py", src, Language::Python)
}

fn go(src: &str) -> Fixture {
    Fixture::new("t.go", src, Language::Go)
}

/// The verdict of the first token `read` on `line` for the only target starting there.
fn sole(f: &Fixture, read: &str, line: usize) -> FeedVerdict {
    let targets = f.feeds.targets_on_line(line);
    assert_eq!(targets.len(), 1, "one target on line {line}: {targets:?}");
    let (s, t) = targets[0];
    f.feeds.verdict(s, t, &f.token(read, line, 0))
}

/// How many targets on `line` have a base spelled `name`.
fn targets_named(f: &Fixture, name: &str, line: usize) -> usize {
    f.feeds
        .targets_on_line(line)
        .iter()
        .filter(|&&(s, t)| {
            let target = &f.feeds.sites[s as usize].targets[t as usize];
            target
                .base
                .as_ref()
                .is_some_and(|b| &f.parsed.source[b.clone()] == name)
        })
        .count()
}

/// How many name tokens spelled `name` start on `line`.
fn tokens_named(f: &Fixture, name: &str, line: usize) -> usize {
    f.feeds
        .tokens_on_line(line)
        .iter()
        .filter(|t| &f.parsed.source[(*t).clone()] == name)
        .count()
}

// ---- Review round 2, finding 1: Go non-reads certified as feeds ----

/// A struct literal's key under an inline struct type, or a struct type this file declares, is a
/// field label; under a type the file cannot see it may be a map key: Unknown.
#[test]
fn r2_1_go_struct_literal_keys_are_labels_only_under_a_proven_struct() {
    let f = go("package p

type S struct{ F int }
type M map[string]int

func f(src, k int) {
\tt := struct{ F int }{F: src}
\tu := S{F: src}
\tw := pkg.T{F: src}
\tm := map[int]int{k: src}
\tn := M{\"a\": src}
\tl := []S{{F: src}}
\to := &S{F: src}
}
");
    assert_eq!(f.verdict("F", 7, "t", 7), NotFeeds(NotARead));
    assert_eq!(f.verdict("src", 7, "t", 7), Feeds(Element));
    assert_eq!(f.verdict("F", 8, "u", 8), NotFeeds(NotARead));
    assert_eq!(f.verdict("F", 9, "w", 9), Unknown("literal_key"));
    assert_eq!(f.verdict("src", 9, "w", 9), Feeds(Element));
    assert_eq!(
        f.verdict("k", 10, "m", 10),
        Feeds(Element),
        "a real map key"
    );
    assert_eq!(f.verdict("src", 11, "n", 11), Feeds(Element));
    assert_eq!(f.verdict("F", 12, "l", 12), NotFeeds(NotARead), "elided S");
    assert_eq!(f.verdict("F", 13, "o", 13), NotFeeds(NotARead));
}

/// A conversion's type name is not a read: `int(src)` with the predeclared `int` in scope.
#[test]
fn r2_1_go_conversion_type_name_is_not_a_read() {
    let f = go("package p

type T int

func f(a []int, src, v int, g func(int) int) {
\ta[int(src)] += v
\tx := T(src)
\ty := g(src)
}
");
    assert_eq!(f.verdict("int", 6, "a", 6), NotFeeds(NotARead));
    assert_eq!(f.verdict("src", 6, "a", 6), Feeds(Key));
    assert_eq!(f.verdict("T", 7, "x", 7), NotFeeds(NotARead));
    assert_eq!(
        f.verdict("g", 8, "y", 8),
        Feeds(Receiver),
        "a function value"
    );
}

/// A package qualifier proved by an import is not a read; a local that shadows it is.
#[test]
fn r2_1_go_import_qualifier_is_not_a_read() {
    let f = go("package p

import (
\t\"fmt\"
\ty \"gopkg.in/yaml.v2\"
\t\"github.com/x/go-thing\"
)

func f(src int, obj O) {
\tt := fmt.Sprint(src)
\tu := y.Marshal(src)
\tv := obj.M(src)
\tw := thing.Do(src)
\tfmt := obj
\tz := fmt.N(src)
}
");
    assert_eq!(f.verdict("fmt", 10, "t", 10), NotFeeds(NotARead));
    assert_eq!(f.verdict("Sprint", 10, "t", 10), NotFeeds(NotARead));
    assert_eq!(f.verdict("src", 10, "t", 10), Feeds(Argument));
    assert_eq!(f.verdict("y", 11, "u", 11), NotFeeds(NotARead), "alias");
    assert_eq!(
        f.verdict("obj", 12, "v", 12),
        Feeds(Receiver),
        "object receiver"
    );
    assert_eq!(
        f.verdict("thing", 13, "w", 13),
        Unknown("ident"),
        "`go-thing` names no package"
    );
    assert_eq!(f.verdict("fmt", 15, "z", 15), Feeds(Receiver), "shadowed");
}

// ---- Review round 2, finding 2: Go reads dropped ----

/// `true`, `false`, `nil`, `iota` declared by the file are reads; unshadowed they are constants
/// (no token).
#[test]
fn r2_2_go_shadowed_predeclared_constants_are_reads() {
    let f = go("package p

func f(a []int, true, false, nil, iota int) {
\ta[true] += false
\ta[nil]++
\ta[iota]--
}
");
    assert_eq!(f.verdict("true", 4, "a", 4), Feeds(Key));
    assert_eq!(f.verdict("false", 4, "a", 4), Feeds(Operand));
    assert_eq!(f.verdict("nil", 5, "a", 5), Feeds(Key));
    assert_eq!(f.verdict("iota", 6, "a", 6), Feeds(Key));
    let g = go("package p

func f(a []bool, x *int) {
\ta[0] = true
\tx = nil
}
");
    assert_eq!(tokens_named(&g, "true", 4), 0, "a constant, no token");
    assert_eq!(tokens_named(&g, "nil", 5), 0);
}

/// An array length determines the value; the slot is Unknown, never a non-read.
#[test]
fn r2_2_go_array_length_is_unknown() {
    let f = go("package p

const N = 4

func f(s string) {
\tn := len([N]int{})
\tb := [N]byte(s)
\tvar arr [N]int
\tvar ok [4]int
\t_, _, _, _ = n, b, arr, ok
}
");
    assert_eq!(f.verdict("N", 6, "n", 6), Unknown("array_length"));
    assert_eq!(f.verdict("int", 6, "n", 6), NotFeeds(NotARead), "a type");
    assert_eq!(f.verdict("N", 7, "b", 7), Unknown("array_length"));
    assert_eq!(f.verdict("s", 7, "b", 7), Feeds(Copy));
    assert_eq!(f.verdict("N", 8, "arr", 8), Unknown("array_length"));
    assert_eq!(
        f.verdict("int", 9, "ok", 9),
        NotFeeds(NoValue),
        "control: no length name"
    );
}

// ---- Review round 2, finding 3: parenthesized Go blanks ----

#[test]
fn r2_3_go_parenthesized_blank_is_no_target() {
    let f = go("package p

func f(src int, xs []int, ch chan int) {
\tvar a, v int
\t(_) = src
\ta, (_) = src, src
\tfor (_), v = range xs {
\t}
\tselect {
\tcase (_) = <-ch:
\t}
\t_, _ = a, v
}
");
    assert!(f.no_target_on(5..=5), "`(_) = src` writes nothing");
    assert_eq!(targets_named(&f, "_", 6), 0);
    assert_eq!(targets_named(&f, "a", 6), 1);
    assert_eq!(targets_named(&f, "_", 7), 0);
    assert_eq!(targets_named(&f, "v", 7), 1);
    assert!(f.no_target_on(10..=10));
}

// ---- Review round 2, finding 4 (and Sonnet finding 1): calls that may bind a formal ----

/// A literal selected inside the callee expression is called with the arguments.
#[test]
fn r2_4_literal_selected_by_the_callee_abstains() {
    let p = py("def g(flag, src):
    x = ((lambda x: x) if flag else (lambda y: 0))(src)
    z = (lambda w: w,)[0](src)
");
    assert_eq!(p.verdict("src", 2, "x", 2), Feeds(Argument), "control");
    let lambda_x = (p.feeds.targets_on_line(2))
        .iter()
        .copied()
        .filter(|&(s, _)| p.feeds.sites[s as usize].kind == "lambda_parameters")
        .collect::<Vec<_>>();
    assert_eq!(lambda_x.len(), 2, "two lambda formals on line 2");
    for (s, t) in lambda_x {
        assert_eq!(
            p.feeds.verdict(s, t, &p.token("src", 2, 0)),
            Unknown("call_argument")
        );
    }
    assert_eq!(p.verdict("src", 3, "w", 3), Unknown("call_argument"));
    let g = go("package p

func f(src int) {
\tx := ([]func(int) int{func(x int) int { return x }}[0])(src)
\t_ = x
}
");
    assert_eq!(g.verdict("src", 4, "x", 4), Feeds(Argument), "control");
    let formal = g
        .feeds
        .targets_on_line(4)
        .iter()
        .copied()
        .find(|&(s, _)| g.feeds.sites[s as usize].kind == "parameter_declaration")
        .expect("the literal's formal");
    assert_eq!(
        g.feeds.verdict(formal.0, formal.1, &g.token("src", 4, 0)),
        Unknown("call_argument")
    );
}

/// Every call that may invoke the callable: in place, through a stored name, or as a callback
/// beside its other arguments. A call whose callee is another literal cannot.
#[test]
fn r2_4_go_literal_formal_abstains_on_every_possible_call() {
    let f = go("package p

func f(a int, run func(func(int), int)) {
\tvar y int
\tgo func(c int) { y = c }(a)
\tdefer (func(c int) { y = c })(a)
\trun(func(c int) { y = c }, a)
\th := func(c int) { y = c }; h(a)
\tfunc(d int) { y = d }(a); func(c int) { y = c }(0)
\t_ = y
}
");
    for line in 5..=8 {
        assert_eq!(
            f.verdict("a", line, "c", line),
            Unknown("call_argument"),
            "line {line}"
        );
        assert_eq!(f.verdict("y", line, "c", line), NotFeeds(NoValue), "body");
    }
    assert_eq!(
        f.verdict("a", 9, "c", 9),
        NotFeeds(NoValue),
        "the call of another literal cannot invoke `c`'s literal"
    );
    assert_eq!(f.verdict("a", 9, "d", 9), Unknown("call_argument"));
}

#[test]
fn r2_4_python_formals_abstain_on_possible_calls() {
    let p = py("def g(a, k):
    (lambda c: c)(a)
    (lambda c=1: c)(c=a)
    k = lambda c: c
def f(x): return f(x - 1) if x else x
def h(x): return x
class K:
    def m(self): return self.n
");
    assert_eq!(p.verdict("a", 2, "c", 2), Unknown("call_argument"));
    assert_eq!(p.verdict("a", 3, "c", 3), Unknown("call_argument"));
    assert_eq!(
        p.verdict("a", 2, "c", 4),
        NotFeeds(NoValue),
        "control: line 2 calls its own literal"
    );
    assert_eq!(
        p.verdict_nth("x", 5, 1, "x", 5),
        Unknown("call_argument"),
        "recursion"
    );
    assert_eq!(p.verdict_nth("x", 5, 2, "x", 5), NotFeeds(NoValue));
    assert_eq!(p.verdict_nth("x", 6, 1, "x", 6), NotFeeds(NoValue));
    assert_eq!(
        p.verdict_nth("self", 8, 1, "self", 8),
        Unknown("call_argument"),
        "an attribute read may bind `self` (a bound method, a property)"
    );
}

/// A receiver formal is bound by a method value (`r.M` without a call) as well.
#[test]
fn go_receiver_formal_abstains_on_method_values() {
    let f = go("package p

type T struct{ n int }

func (r *T) M() int { h := r.M; return h() + r.n }
");
    assert_eq!(f.verdict_nth("r", 5, 1, "r", 5), Unknown("call_argument"));
}

/// A named result's entry value is the zero value; no call binds it.
#[test]
fn go_named_result_has_no_value() {
    let f = go("package p

func f(a int) (r int) { return f(a) }
");
    assert_eq!(f.verdict_nth("a", 3, 1, "r", 3), NotFeeds(NoValue));
}

/// An `except` alias takes the exception the `try` body raises.
#[test]
fn python_except_alias_abstains_on_the_try_body() {
    let p = py("def g(src, d, k):
    try:
        raise E(src)
        d[k]
    except E as e:
        pass
    other = src
");
    assert_eq!(p.verdict("src", 3, "e", 5), Unknown("exception_transfer"));
    assert_eq!(p.verdict("k", 4, "e", 5), Unknown("exception_transfer"));
    assert_eq!(p.verdict("E", 5, "e", 5), NotFeeds(NoValue), "the clause");
    assert_eq!(p.verdict("src", 7, "e", 5), NotFeeds(NoValue));
}

// ---- Members the slot enumeration added ----

/// tree-sitter-go parses `xs[i](y)` and `s.fs[i](y)` as type conversions: their names are still
/// reads when the file proves them values, never non-reads.
#[test]
fn go_misparsed_conversions_keep_their_reads() {
    let f = go("package p

type L[T any] []T

func f(xs []func(int) int, s S, i, y int) {
\ta := xs[i](y)
\tc := s.fs[i](y)
\td := L[int](nil)
\te := undeclared[i](y)
}
");
    assert_eq!(f.verdict("xs", 6, "a", 6), Feeds(Receiver));
    assert_eq!(f.verdict("i", 6, "a", 6), Feeds(Key));
    assert_eq!(f.verdict("y", 6, "a", 6), Feeds(Argument));
    assert_eq!(f.verdict("s", 7, "c", 7), Feeds(Receiver));
    assert_eq!(f.verdict("fs", 7, "c", 7), NotFeeds(NotARead));
    assert_eq!(f.verdict("i", 7, "c", 7), Feeds(Key));
    assert_eq!(f.verdict("L", 8, "d", 8), NotFeeds(NotARead));
    assert_eq!(f.verdict("int", 8, "d", 8), NotFeeds(NotARead));
    assert_eq!(f.verdict("undeclared", 9, "e", 9), Unknown("ident"));
}

/// `new(x)` takes a type or (Go 1.26) an expression: the spelling's identity decides.
#[test]
fn go_new_and_make_arguments_by_identity() {
    let f = go("package p

type T struct{}

func f(v int, n int) {
\ta := new(v)
\tb := new(int)
\tc := new(T)
\td := make([]T, n)
\t_, _, _, _ = a, b, c, d
}
");
    assert_eq!(f.verdict("v", 6, "a", 6), Feeds(Argument));
    assert_eq!(f.verdict("int", 7, "b", 7), NotFeeds(NotARead));
    assert_eq!(f.verdict("T", 8, "c", 8), NotFeeds(NotARead));
    assert_eq!(f.verdict("T", 9, "d", 9), NotFeeds(NotARead));
    assert_eq!(f.verdict("n", 9, "d", 9), Feeds(Argument));
    let g = go("package p

func f(n int) {
	a := make(Undeclared, n, N)
	make := func(x, y int) int { return x }
	b := make(n, 1)
	_, _ = a, b
}
");
    assert_eq!(
        g.verdict("Undeclared", 4, "a", 4),
        NotFeeds(NotARead),
        "`make` takes a type first"
    );
    assert_eq!(
        g.verdict("N", 4, "a", 4),
        Feeds(Argument),
        "then values, wherever they are declared"
    );
    assert_eq!(
        g.verdict("n", 6, "b", 6),
        Feeds(Argument),
        "a shadowed `make` is a call of a value"
    );
    assert_eq!(f.verdict("new", 6, "a", 6), Unknown("predeclared"));
}

/// Callee and operand names in a position a type may occupy: the file decides, else Unknown.
#[test]
fn go_type_ambiguous_positions_by_identity() {
    let f = go("package p

type T struct{}

func (T) M(int) int { return 0 }
func g(x int) int { return x }

func f(r T, p *T, x int, cache map[int]int, k int) {
\ta := T.M(r, x)
\tb := (*T)(p)
\tc := g(x)
\td := helper(x)
\te := cache[k]
\th := len(cache)
\t_, _, _, _, _, _ = a, b, c, d, e, h
}
");
    assert_eq!(
        f.verdict("T", 9, "a", 9),
        NotFeeds(NotARead),
        "method expression"
    );
    assert_eq!(f.verdict("T", 10, "b", 10), NotFeeds(NotARead));
    assert_eq!(f.verdict("p", 10, "b", 10), Feeds(Argument));
    assert_eq!(
        f.verdict("g", 11, "c", 11),
        Feeds(Receiver),
        "a file function"
    );
    assert_eq!(f.verdict("helper", 12, "d", 12), Unknown("ident"));
    assert_eq!(f.verdict("cache", 13, "e", 13), Feeds(Member));
    assert_eq!(f.verdict("len", 14, "h", 14), Unknown("predeclared"));
    assert_eq!(f.verdict("cache", 14, "h", 14), Feeds(Argument));
}

/// `yield from` evaluates to the subgenerator's return value: its operand is not discarded.
#[test]
fn python_yield_from_operand_is_unknown() {
    let p = py("def g(a, b):
    t = yield from inner(a)
    u = yield b
");
    assert_eq!(p.verdict("a", 2, "t", 2), Unknown("yield_from"));
    assert_eq!(p.verdict("b", 3, "u", 3), NotFeeds(DiscardedSlot));
}

/// The index of a Go `range` over a literal takes positions, not values: a key or a length name
/// determines them.
#[test]
fn go_range_index_over_a_keyed_or_sized_literal_is_unknown() {
    let f = go("package p

const K, N = 3, 4

func f(x int) {
\tfor i := range []int{K: x} {
\t\t_ = i
\t}
\tfor j := range [N]int{} {
\t\t_ = j
\t}
\tfor k := range []int{x} {
\t\t_ = k
\t}
}
");
    assert_eq!(f.verdict("K", 6, "i", 6), Unknown("projection"));
    assert_eq!(f.verdict("N", 9, "j", 9), Unknown("projection"));
    assert_eq!(f.verdict("x", 12, "k", 12), NotFeeds(DiscardedSlot));
}

// ---- One row per table class ----

#[test]
fn class_rows_python() {
    let p = py("def g(a, b, c, d, f, o, xs, k, flag, src, v):
    t1 = (a)
    t2 = a + b
    t3 = [a]
    t4 = d[k]
    t5 = f(a)
    t6 = o.attr
    t7 = f(kw=a)
    t8 = a if flag else b
    t9 = lambda q: q + src
    t10 = (u := a)
    t11 = [x for x in xs if flag]
    t12 = lambda q=src: q
    t13 = f(lambda: src)
    o.f = v
    t14, t15 = a, b
");
    assert_eq!(p.verdict("a", 2, "t1", 2), Feeds(Copy), "Same");
    assert_eq!(p.verdict("b", 3, "t2", 3), Feeds(Operand), "Role(Operand)");
    assert_eq!(p.verdict("a", 4, "t3", 4), Feeds(Element), "Role(Element)");
    assert_eq!(p.verdict("k", 5, "t4", 5), Feeds(Key), "Role(Key)");
    assert_eq!(p.verdict("d", 5, "t4", 5), Feeds(Member), "Object");
    assert_eq!(p.verdict("a", 6, "t5", 6), Feeds(Argument), "Arguments");
    assert_eq!(p.verdict("f", 6, "t5", 6), Feeds(Receiver), "Callee");
    assert_eq!(p.verdict("attr", 7, "t6", 7), NotFeeds(NotARead), "Label");
    assert_eq!(p.verdict("kw", 8, "t7", 8), NotFeeds(NotARead), "Label");
    assert_eq!(p.verdict("flag", 9, "t8", 9), NotFeeds(ControlTest), "Rule");
    assert_eq!(p.verdict("b", 9, "t8", 9), Feeds(Operand), "Rule");
    assert_eq!(p.verdict("src", 10, "t9", 10), NotFeeds(ClosureValue));
    assert_eq!(p.verdict("q", 10, "t9", 10), NotFeeds(NotARead), "Declared");
    assert_eq!(
        p.verdict("u", 11, "t10", 11),
        NotFeeds(SiteSlot),
        "NestedTarget"
    );
    assert_eq!(p.verdict("a", 11, "t10", 11), Feeds(Copy));
    assert_eq!(
        p.verdict("flag", 12, "t11", 12),
        NotFeeds(ControlTest),
        "Test"
    );
    assert_eq!(p.verdict("xs", 12, "t11", 12), Feeds(Element));
    assert_eq!(p.verdict("src", 13, "t12", 13), Unknown("lambda_default"));
    assert_eq!(
        p.verdict("src", 14, "t13", 14),
        Unknown("callback_position")
    );
    assert_eq!(p.verdict("o", 15, "o", 15), NotFeeds(OwnReceiver));
    assert_eq!(p.verdict("v", 15, "t1", 2), NotFeeds(Outside));
    assert_eq!(p.verdict("b", 16, "t14", 16), NotFeeds(PairedElsewhere));
    assert_eq!(p.verdict("t15", 16, "t14", 16), NotFeeds(SiteSlot));
}

#[test]
fn class_rows_go() {
    let f = go("package p

type S struct{ F int }

func f(a, b int, s S, p *S, c chan int, xs []int, src int, x any) {
\tt1 := S{}
\tt2 := -a
\tt3 := &s
\tt4 := <-c
\tt5 := s.F
\tt6 := xs[a:b]
\tt7 := x.(int)
\tt8 := func() int { return src }
\tt9 := []func() int{func() int { return src }}
\t*p = S{F: a}
\tp.F = b
}
");
    assert_eq!(
        f.verdict("S", 6, "t1", 6),
        NotFeeds(NotARead),
        "TypeName leaf"
    );
    assert_eq!(f.verdict("a", 7, "t2", 7), Feeds(Operand), "Rule(unary)");
    assert_eq!(f.verdict("s", 8, "t3", 8), Feeds(Copy), "Rule(unary &)");
    assert_eq!(f.verdict("c", 9, "t4", 9), Feeds(Operand), "Rule(unary <-)");
    assert_eq!(f.verdict("F", 10, "t5", 10), NotFeeds(NotARead), "Label");
    assert_eq!(f.verdict("s", 10, "t5", 10), Feeds(Member), "Object");
    assert_eq!(f.verdict("b", 11, "t6", 11), Feeds(Key), "slice bound");
    assert_eq!(
        f.verdict("int", 12, "t7", 12),
        NotFeeds(NotARead),
        "Structural"
    );
    assert_eq!(f.verdict("x", 12, "t7", 12), Feeds(Copy));
    assert_eq!(
        f.verdict("src", 13, "t8", 13),
        NotFeeds(ClosureValue),
        "Deferred"
    );
    assert_eq!(f.verdict("src", 14, "t9", 14), NotFeeds(ClosureValue));
    assert_eq!(sole(&f, "p", 15), Unknown("deref_store"));
    assert_eq!(f.verdict("p", 16, "p", 16), NotFeeds(OwnReceiver));
}

// ---- Branch rows of the certificate's helpers (Go identity, literal elision, Python sites) ----

/// Scope forms of the identity: type parameters, local types, a blank formal, a dot import, a
/// constant spelling declared elsewhere in the file.
#[test]
fn go_identity_scope_forms() {
    let f = go("package p

import . \"strings\"
import _ \"embed\"

func g[T any](x T, _ int) {
\tv := T(x)
\ttype L struct{ F int }
\tl := L{F: 1}
\tu := ToUpper(s)
\tvar p *int
\tp = nil
\t_, _, _, _ = v, l, u, p
}

func h(a []int) {
\tnil := 1
\ttrue, false := 2, 3
\ta[nil] = true + false
}
");
    assert_eq!(
        f.verdict("T", 7, "v", 7),
        NotFeeds(NotARead),
        "a type parameter"
    );
    assert_eq!(
        f.verdict("F", 9, "l", 9),
        NotFeeds(NotARead),
        "a local struct type"
    );
    assert_eq!(
        f.verdict("ToUpper", 10, "u", 10),
        Unknown("ident"),
        "an exported name a dot import may supply"
    );
    assert_eq!(
        f.verdict("nil", 12, "p", 12),
        NotFeeds(NotARead),
        "`nil` outside the scope that declares it is the constant"
    );
    assert_eq!(
        f.verdict("nil", 19, "a", 19),
        Feeds(Key),
        "a constant spelling declared by `:=` is a read in its scope"
    );
    assert_eq!(f.verdict("true", 19, "a", 19), Feeds(Operand));
    assert_eq!(f.verdict("false", 19, "a", 19), Feeds(Operand));
}

/// Elided literals take the element type of the enclosing one: through a pointer, a map value and
/// a generic struct.
#[test]
fn go_literal_keys_through_elision() {
    let f = go("package p

type S struct{ F int }
type G[T any] struct{ F T }
type N []int

func f(src int) {
\ta := []*S{{F: src}}
\tb := map[string]S{\"k\": {F: src}}
\tc := G[int]{F: src}
\td := []int{int(src)}
\tfor i := range (N{src}) {
\t\t_ = i
\t}
\t_, _, _, _ = a, b, c, d
}
");
    assert_eq!(f.verdict("F", 8, "a", 8), NotFeeds(NotARead));
    assert_eq!(f.verdict("F", 9, "b", 9), NotFeeds(NotARead));
    assert_eq!(f.verdict("F", 10, "c", 10), NotFeeds(NotARead));
    assert_eq!(f.verdict("src", 10, "c", 10), Feeds(Element));
    assert_eq!(
        f.verdict("src", 12, "i", 12),
        Unknown("projection"),
        "the index of a literal of a named type"
    );
}

/// Method expressions, parenthesized callees and conversions, `new` of a parenthesized name,
/// explicit type arguments of a call.
#[test]
fn go_ambiguous_callee_forms() {
    let f = go("package p

type T struct{}

func (*T) M() {}

func f(x int, s string, k func() int, i int) {
\ta := (*T).M
\tb := (T)(x)
\tc := ([]byte)(s)
\td := new((x))
\te := k[i, i]()
\t_, _, _, _, _ = a, b, c, d, e
}
");
    assert_eq!(f.verdict("T", 8, "a", 8), NotFeeds(NotARead));
    assert_eq!(f.verdict("T", 9, "b", 9), NotFeeds(NotARead));
    assert_eq!(
        f.verdict("s", 10, "c", 10),
        Feeds(Copy),
        "a conversion to a type literal"
    );
    assert_eq!(f.verdict("x", 11, "d", 11), Feeds(Argument));
    assert_eq!(
        f.verdict("i", 12, "e", 12),
        Unknown("structural"),
        "a value in a call's type arguments"
    );
}

/// A decorated method's formals are bound by member reads too; `except*` aliases abstain on the
/// try body like `except`.
#[test]
fn python_decorated_method_and_except_group() {
    let p = py("class K:
    @staticmethod
    def m(x): return x.n
def g(src):
    try:
        raise E(src)
    except* E as e:
        pass
");
    assert_eq!(p.verdict_nth("x", 3, 1, "x", 3), Unknown("call_argument"));
    assert_eq!(p.verdict("src", 6, "e", 7), Unknown("exception_transfer"));
}
