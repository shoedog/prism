//! Part 1 rows: the stable-local identity of a plain formal or initialised declarator.

use super::census_support::{audit_run, census_of, AUDIT, AUDIT_AFTER_G};
use super::js_proof_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::Refusal;

#[test]
fn ri02_both_orders_and_representatives() {
    let orders = [
        "const cp=require('child_process'); function f(x){ el.innerHTML=x; cp.exec(x); }",
        "const cp=require('child_process'); function f(x){ cp.exec(x); el.innerHTML=x; }",
    ];
    for source in orders {
        let parsed = parse(source, Language::JavaScript);
        let xs = identifiers(&parsed, "x");
        assert_eq!(xs.len(), 3, "{source}");
        for anchor in [xs[1], xs[2]] {
            let path = path_to(&parsed, xs[0], anchor);
            let mut seen = Vec::new();
            for &read in &xs[1..] {
                let witness = prove_read(&parsed, 1, read, &path)
                    .unwrap_or_else(|refusal| panic!("{source}: {refusal:?}"));
                let site = witness.site();
                assert_eq!(witness.reached(), read);
                assert_eq!(site.operand(), read);
                seen.push((
                    parsed.node_text(&site.target()).to_string(),
                    site.role(),
                    nominal(&parsed, site.target()),
                ));
                assert!(accepted(&parsed, 1, witness), "{source}");
            }
            seen.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(
                seen,
                [
                    (
                        "exec".to_string(),
                        Role::Argument(0),
                        Some(("js-child-process", "CWE-78".to_string()))
                    ),
                    (
                        "innerHTML".to_string(),
                        Role::AssignmentValue,
                        Some(("js-dom-html", "CWE-79".to_string()))
                    ),
                ],
                "{source}"
            );
        }
    }
}

#[test]
fn stable_three_statements() {
    let source = "function f(x){ one(x); two(x,x); audit(x); } function g(x){ audit(x); }";
    let parsed = parse(source, Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    // f's formal, its four reads, then g's formal and g's read on the same line.
    assert_eq!(xs.len(), 7);
    let (formal, f_reads, g_read) = (xs[0], &xs[1..5], xs[6]);
    for &anchor in f_reads {
        let path = path_to(&parsed, formal, anchor);
        let mut got = Vec::new();
        for &read in f_reads {
            let witness = prove_read(&parsed, 1, read, &path).unwrap();
            let site = witness.site();
            got.push((
                parsed.node_text(&site.target()).to_string(),
                site.role(),
                witness.reached().byte_range(),
            ));
            assert!(accepted(&parsed, 1, witness));
        }
        let shape: Vec<_> = got.iter().map(|(t, r, _)| (t.as_str(), *r)).collect();
        assert_eq!(
            shape,
            [
                ("one", Role::Argument(0)),
                ("two", Role::Argument(0)),
                ("two", Role::Argument(1)),
                ("audit", Role::Argument(0)),
            ]
        );
        // Four distinct operands, each its own read span.
        let spans: Vec<_> = got.iter().map(|(_, _, span)| span.clone()).collect();
        assert!(spans.windows(2).all(|pair| pair[0].end < pair[1].start));
        // The read in `g` shares the line and the spelling but not the binding.
        assert_eq!(
            reason(prove_read(&parsed, 1, g_read, &path)),
            Refusal::UnresolvedBinding
        );
    }
    // An edge that lands in `g` on the same line proves nothing about the reads of `f`.
    let foreign = path_to(&parsed, formal, g_read);
    assert_eq!(
        prove_read(&parsed, 1, f_reads[0], &foreign).err(),
        Some(crate::algorithms::taint::sink_rules::js_proof::ProofRefusal::WrongOwner)
    );
}

#[test]
fn formal_origins_across_callable_forms() {
    let proved = [
        (Language::JavaScript, "const f = function(x){ audit(x); };"),
        (Language::JavaScript, "const f = x => audit(x);"),
        (Language::JavaScript, "const f = (x) => { audit(x); };"),
        (
            Language::TypeScript,
            "class K { m(x: string){ audit(x); } }",
        ),
        (Language::TypeScript, "function* f(x: string){ audit(x); }"),
        (
            Language::JavaScript,
            "async function f(x){ audit(await x); audit(x); }",
        ),
        (Language::TypeScript, "function f(x: string){ audit(x); }"),
        (
            Language::TypeScript,
            "const f = (x: string): void => audit(x);",
        ),
        (
            Language::Tsx,
            "const f = (x: string) => { audit(x); return <div/>; };",
        ),
    ];
    for (language, source) in proved {
        let parsed = parse(source, language);
        let xs = identifiers(&parsed, "x");
        let read = *xs.last().unwrap();
        assert_proved(&parsed, xs[0], read);
    }
    // A bare JS formal of a method or generator has no census row (`FORMAL_DEF_POSITIONS`).
    let refused = [
        (Language::JavaScript, "class K { m(x){ audit(x); } }"),
        (Language::JavaScript, "function* f(x){ audit(x); }"),
        (Language::TypeScript, "function* f(x){ audit(x); }"),
        (Language::TypeScript, "function f(x?: string){ audit(x); }"),
        (
            Language::TypeScript,
            "class K { constructor(private x: string){ audit(x); } }",
        ),
        (
            Language::TypeScript,
            "function f(x: string = 'd'){ audit(x); }",
        ),
    ];
    for (language, source) in refused {
        let parsed = parse(source, language);
        let xs = identifiers(&parsed, "x");
        let from = tokens_named(&parsed, "x")[0];
        let read = *xs.last().unwrap();
        assert_eq!(
            refusal_from(&parsed, from, read),
            Some(crate::algorithms::taint::sink_rules::js_proof::ProofRefusal::UnsupportedOrigin),
            "{source}"
        );
    }
}

#[test]
fn stable_bare_continuation() {
    let source = "function f(x){ audit(\n x\n); }";
    let parsed = parse(source, Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    let path = path_to(&parsed, xs[0], xs[1]);
    assert_eq!(path.edges[0].to.line, 2);
    let witness = prove_read(&parsed, 2, xs[1], &path).unwrap();
    assert_eq!(witness.reached(), xs[1]);
    // The receipt takes it only at the continuation line, and only when that key is admitted.
    let again = prove_read(&parsed, 2, xs[1], &path).unwrap();
    assert!(accepted(&parsed, 2, again));
    let rows = collect_rules(&parsed, 2, &admitted(&parsed, &[1]), [witness], select_eval);
    assert!(rows.is_empty());
    // No identity at the opening line under an ordinary destination edge.
    assert_eq!(
        reason(prove_read(&parsed, 1, xs[1], &path)),
        Refusal::UnresolvedBinding
    );
}

#[test]
fn stable_same_statement_order() {
    let ok = parse(
        "function f(){ const x=source(), y=audit(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&ok, "x");
    let path = path_to(&ok, xs[0], xs[1]);
    let witness = prove_read(&ok, 1, xs[1], &path).unwrap();
    assert!(accepted(&ok, 1, witness));

    let before = parse(
        "function f(){ const y=audit(x), x=source(); }",
        Language::JavaScript,
    );
    let xs = identifiers(&before, "x");
    let path = path_to(&before, xs[1], xs[0]);
    assert_eq!(
        reason(prove_read(&before, 1, xs[0], &path)),
        Refusal::UnresolvedBinding
    );
    assert_eq!(
        prove_read(&before, 1, xs[0], &path).err(),
        Some(crate::algorithms::taint::sink_rules::js_proof::ProofRefusal::BeforeInitialization)
    );
}

#[test]
fn immutable_js_ts_tsx() {
    let cases = [
        (
            Language::JavaScript,
            "function f(i,res){ const x=i.v; res.send(x); }",
        ),
        (
            Language::JavaScript,
            "function f(i,res){ var x=i.v; res.send(x); }",
        ),
        (
            Language::TypeScript,
            "function f(i:{v:string},res:any){ const x:string=i.v; res.send(x); }",
        ),
        (
            Language::Tsx,
            "function f(i:{v:string},res:any){ const x:string=i.v; const view=<div/>; res.send(x); }",
        ),
    ];
    for (language, source) in cases {
        let parsed = parse(source, language);
        let xs = identifiers(&parsed, "x");
        assert_eq!(xs.len(), 2, "{source}");
        let path = path_to(&parsed, xs[0], xs[1]);
        let witness = prove_read(&parsed, 1, xs[1], &path)
            .unwrap_or_else(|refusal| panic!("{source}: {refusal:?}"));
        let site = witness.site();
        assert_eq!(site.role(), Role::Argument(0), "{source}");
        assert_eq!(
            nominal(&parsed, site.target()),
            Some(("js-response", "CWE-79".to_string())),
            "{source}"
        );
        assert!(accepted(&parsed, 1, witness), "{source}");
    }
    // No witnessed store: a declaration without an initialiser proves nothing.
    let parsed = parse(
        "function f(i,res){ var x; res.send(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&parsed, "x");
    let path = path_to(&parsed, xs[0], xs[1]);
    assert_eq!(
        reason(prove_read(&parsed, 1, xs[1], &path)),
        Refusal::UnresolvedBinding
    );
}

#[test]
fn nominal_send_inert_backslashes() {
    for literal in ["const s='\\n';", "const s=/\\d/;", "const s=`\\u0078`;"] {
        let source = format!("function f(i,res){{ const x=i.v; {literal} res.send(x); }}");
        let parsed = parse(&source, Language::JavaScript);
        let xs = identifiers(&parsed, "x");
        let path = path_to(&parsed, xs[0], xs[1]);
        let witness = prove_read(&parsed, 1, xs[1], &path)
            .unwrap_or_else(|refusal| panic!("{source}: {refusal:?}"));
        let site = witness.site();
        assert_eq!(witness.reached(), xs[1]);
        assert_eq!(
            nominal(&parsed, site.target()),
            Some(("js-response", "CWE-79".to_string())),
            "{source}"
        );
        assert!(accepted(&parsed, 1, witness), "{source}");
    }
}

#[test]
fn wc_audit_formal_live() {
    let (run, config) = audit_run(AUDIT, 2, 2, false);
    let children = js_children(&run, "a.js", &config);
    let census = census_of(&run, &children);
    assert_eq!(census.count("admission.keys.taint_sink"), 1);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("visits.raw"), 2);
    assert_eq!(census.count("visits.missing_operand"), 2);
    assert_eq!(census.count("children.total"), 1);
    assert_eq!(census.count("children.proved"), 1);
    assert_eq!(census.rules("a.js", 2), ["configured-sink"]);
    assert_eq!(census.count("publication.admitted_empty"), 0);
    assert!(census.unmatched().is_empty());
    // Both children rest on observed edges, not on injected ones.
    assert_eq!(children.len(), 2);
    let edges: Vec<_> = children.iter().filter_map(|child| child.edge).collect();
    assert_eq!(edges.len(), 2);
    assert_ne!(edges[0].1, edges[1].1);
}

#[test]
fn wc_audit_other_formal_refused() {
    let (run, config) = audit_run(AUDIT_AFTER_G, 2, 2, true);
    let children = js_children(&run, "a.js", &config);
    let census = census_of(&run, &children);
    assert_eq!(census.count("admission.keys.taint_sink"), 1);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("visits.raw"), 2);
    assert_eq!(census.count("visits.missing_operand"), 2);
    assert_eq!(census.count("children.proved"), 0);
    assert_eq!(census.count("children.refused.unresolved_binding"), 1);
    assert_eq!(census.count("publication.admitted_empty"), 1);
    assert!(census.rules("a.js", 5).is_empty());
}
