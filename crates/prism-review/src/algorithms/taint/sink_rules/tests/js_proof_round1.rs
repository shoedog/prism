//! Round 1 review folds for the Part 1 adapter: closed refusals and receipt hardening.

use super::js_proof_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::{stronger_cause, CAUSE_PRECEDENCE};
use crate::algorithms::taint::sink_rules::js_proof::{ProofRefusal as R, StableWitness};

fn refused(language: Language, source: &str, expected: R) {
    let parsed = parse(source, language);
    let from = tokens_named(&parsed, "x")[0];
    let read = *identifiers(&parsed, "x").last().unwrap();
    assert_eq!(
        refusal_from(&parsed, from, read),
        Some(expected),
        "{source}"
    );
}

fn proved(language: Language, source: &str) {
    let parsed = parse(source, language);
    let from = tokens_named(&parsed, "x")[0];
    let read = *identifiers(&parsed, "x").last().unwrap();
    assert_proved(&parsed, from, read);
}

#[test]
fn identifier_and_literal_defaults_are_not_plain_formals() {
    let ts = Language::TypeScript;
    refused(
        ts,
        "function f(clean: string, x: string | undefined = clean){ audit(x); }",
        R::UnsupportedOrigin,
    );
    refused(
        ts,
        "function f(x: string = 'd'){ audit(x); }",
        R::UnsupportedOrigin,
    );
    refused(
        ts,
        "function f(x: string = clean()){ audit(x); }",
        R::UnsupportedOrigin,
    );
    refused(
        Language::JavaScript,
        "function f(clean, x = clean){ audit(x); }",
        R::UnsupportedOrigin,
    );
    proved(
        ts,
        "function f(clean: string, x: string | undefined){ audit(x); }",
    );
}

#[test]
fn shorthand_arguments_is_a_mapped_arguments_mention() {
    let js = Language::JavaScript;
    refused(
        js,
        "function f(x){ const o={arguments}; o.arguments[0]='safe'; res.send(x); }",
        R::MappedArguments,
    );
    refused(
        js,
        "function f(x){ const g=()=>({arguments}); res.send(x); }",
        R::MappedArguments,
    );
    proved(js, "function f(x){ const o={args: 1}; res.send(x); }");
}

#[test]
fn program_level_declarators_are_not_credited_and_callable_var_is() {
    let js = Language::JavaScript;
    // `DECLARATOR_DEF_POSITIONS` has no program owner (round 2 credited program const/let; the
    // census-fixed list withdraws that, a price of zero accepted census rows).
    for source in [
        "var x=source();\naudit(x);\n",
        "const x=source();\naudit(x);\n",
        "let x=source();\naudit(x);\n",
    ] {
        refused(js, source, R::UnsupportedOrigin);
    }
    // A `var` inside a callable is function scoped: not a global property.
    proved(js, "function f(){ var x=source(); audit(x); }");
}

#[test]
fn enum_declarations_in_the_owner_refuse() {
    let ts = Language::TypeScript;
    for source in [
        "function f(x: string){ observe(x); enum E { x = 'clean', A = audit(x) } }",
        "function f(x: string){ observe(x); const enum E { x = 'clean', A = audit(x) } }",
        "const x = 'a'; observe(x); enum E { x = 'clean', A = audit(x) }",
        "const x = 'a'; observe(x); declare enum E { x }",
    ] {
        refused(ts, source, R::EnumScope);
    }
    proved(ts, "function f(x: string){ observe(x); audit(x); }");
}

#[test]
fn deferred_instance_initializers_and_looped_var_refuse() {
    let js = Language::JavaScript;
    refused(
        js,
        "function f(){ const x=source(); class C { v = audit(x); } new C; }",
        R::DeferredRegion,
    );
    refused(
        Language::TypeScript,
        "function f(){ const x=source(); class C { v: string = audit(x); } new C; }",
        R::DeferredRegion,
    );
    // A static field runs when the class is evaluated: after the store, in order.
    proved(
        js,
        "function f(){ const x=source(); class C { static v = audit(x); } }",
    );
    refused(
        js,
        "function f(xs){ for (const k of xs){ var x=source(); audit(x); } }",
        R::LoopCarried,
    );
    refused(
        js,
        "function f(c){ while (c){ var x=source(); audit(x); } }",
        R::LoopCarried,
    );
    proved(
        js,
        "function f(xs){ for (const k of xs){ const x=source(); audit(x); } }",
    );
    proved(
        js,
        "function f(xs){ var x=source(); for (const k of xs){ audit(x); } }",
    );
}

#[test]
fn recovery_anywhere_in_the_file_refuses() {
    let broken = parse_lenient("function f(x){ audit(x); } function g( {");
    assert!(broken.tree.root_node().has_error());
    let xs = identifiers(&broken, "x");
    assert_eq!(refusal_from(&broken, xs[0], xs[1]), Some(R::ParseRecovery));
}

#[test]
fn cause_precedence_is_total_and_unknown_causes_are_weakest() {
    let [strong, weak] = CAUSE_PRECEDENCE;
    assert_eq!(stronger_cause(Some(weak), strong), strong);
    assert_eq!(stronger_cause(Some(strong), weak), strong);
    assert_eq!(stronger_cause(None, weak), weak);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "unranked cause")]
fn an_unranked_cause_trips_the_debug_assertion() {
    stronger_cause(None, "unheard_of");
}

mod receipt {
    use super::*;

    fn count(parsed: &ParsedFile, line: usize, witness: Occurrence<'_, '_>) -> usize {
        collect_rules(
            parsed,
            line,
            &admitted(parsed, &[line]),
            [witness],
            select_eval,
        )
        .len()
    }

    #[test]
    fn the_witness_binds_reached_destination_and_declaration() {
        let parsed = parse("function f(x){ one(x); two(x); }", Language::JavaScript);
        let xs = identifiers(&parsed, "x");
        let two = site(&parsed, "two(x)", "two", "x", Role::Argument(0));
        let path = path_to(&parsed, xs[0], xs[1]);
        let span = |n: Node<'_>| (n.start_byte(), n.end_byte());
        let (decl, dest) = (span(xs[0]), span(xs[1]));
        let mint = |declaration, reached, destination| {
            StableWitness::for_test(
                &parsed,
                owner(&parsed, xs[2]),
                &path.edges[0],
                declaration,
                reached,
                destination,
            )
        };
        let with = |witness: StableWitness| {
            receipt(&parsed, 1, two, xs[2], FLAT, witnessed(&path, 0, witness))
        };
        assert_eq!(count(&parsed, 1, with(mint(decl, span(xs[2]), dest))), 1);
        // Minted for another read, another destination or another declaration.
        assert_eq!(count(&parsed, 1, with(mint(decl, span(xs[1]), dest))), 0);
        assert_eq!(
            count(&parsed, 1, with(mint(decl, span(xs[2]), span(xs[2])))),
            0
        );
        assert_eq!(
            count(&parsed, 1, with(mint(span(xs[2]), span(xs[2]), dest))),
            0
        );
        // The unit proof no longer carries the sibling exception.
        let plain = Provenance::Path {
            path: &path,
            edge_index: 0,
            route: PathRoute::Destination,
            proof: PathProof::StableLocal,
        };
        assert_eq!(
            count(&parsed, 1, receipt(&parsed, 1, two, xs[2], FLAT, plain)),
            0
        );
    }

    #[test]
    fn a_read_of_another_spelling_or_scope_is_refused_by_the_verifier() {
        // Another variable.
        let parsed = parse("function f(x,y){ one(x); two(y); }", Language::JavaScript);
        let (xs, ys) = (identifiers(&parsed, "x"), identifiers(&parsed, "y"));
        let two = site(&parsed, "two(y)", "two", "y", Role::Argument(0));
        let path = path_to(&parsed, xs[0], xs[1]);
        let witness = receipt(
            &parsed,
            1,
            two,
            ys[1],
            FLAT,
            stable(&parsed, &path, 0, ys[1]),
        );
        assert_eq!(count(&parsed, 1, witness), 0);

        // The inner `x` of a shadowing block, with a witness minted for the outer read.
        let parsed = parse(
            "function f(x){ one(x); { let x='s'; two(x); } }",
            Language::JavaScript,
        );
        let xs = identifiers(&parsed, "x");
        let two = site(&parsed, "two(x)", "two", "x", Role::Argument(0));
        let path = path_to(&parsed, xs[0], xs[1]);
        let outer = receipt(
            &parsed,
            1,
            two,
            xs[3],
            FLAT,
            stable(&parsed, &path, 0, xs[1]),
        );
        assert_eq!(count(&parsed, 1, outer), 0);

        // A nested arrow on the same line: its owner is not the destination's owner.
        let parsed = parse(
            "function f(x){ one(x); const g=()=>two(x); }",
            Language::JavaScript,
        );
        let xs = identifiers(&parsed, "x");
        let two = site(&parsed, "two(x)", "two", "x", Role::Argument(0));
        let path = path_to(&parsed, xs[0], xs[1]);
        let arrow = receipt(
            &parsed,
            1,
            two,
            xs[2],
            FLAT,
            stable(&parsed, &path, 0, xs[2]),
        );
        assert_eq!(count(&parsed, 1, arrow), 0);
    }
}
