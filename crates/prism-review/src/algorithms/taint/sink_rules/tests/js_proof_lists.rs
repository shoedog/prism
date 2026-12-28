//! The closed lists the census fixed (`ANCHOR_POSITIONS`, `FORMAL_DEF_POSITIONS`,
//! `DECLARATOR_DEF_POSITIONS`), the census agreement and the whole-operand receipt (S2-JS-proof
//! fold of design round 2). The keys below are copied from `table2-anchor-key.tsv` and
//! `table3-def-key.tsv` of the lane's `js-census/` evidence.

use super::js_proof_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::js_proof::{
    field_of, FormalShape, ProofRefusal as R, StableWitness, ANCHOR_POSITIONS,
    DECLARATOR_DEF_POSITIONS, FORMAL_DEF_POSITIONS,
};
use std::collections::BTreeSet;

const JS: Language = Language::JavaScript;
const TS: Language = Language::TypeScript;

/// Anchor `xs[1]` (an edge from the formal `xs[0]`) proves the read `xs[2]`, or is refused.
fn anchored(language: Language, source: &str) -> (ParsedFile, Option<R>) {
    let parsed = parse(source, language);
    let refusal = {
        let xs = identifiers(&parsed, "x");
        assert_eq!(xs.len(), 3, "{source}");
        let path = path_to(&parsed, xs[0], xs[1]);
        let read = xs[2];
        match prove_read(&parsed, line_of(read), read, &path) {
            Ok(witness) => {
                assert!(accepted(&parsed, line_of(read), witness), "{source}");
                None
            }
            Err(refusal) => Some(refusal),
        }
    };
    (parsed, refusal)
}

#[test]
fn js_anchor_positions_match_census() {
    // (field, parent kind, language, source): the anchor is the middle `x`.
    let positives: [(Option<&str>, &str, Language, &str); 19] = [
        (None, "arguments", JS, "function f(x){ g(x); audit(x); }"),
        (
            Some("right"),
            "assignment_expression",
            JS,
            "function f(x){ y = x; audit(x); }",
        ),
        (
            Some("object"),
            "member_expression",
            JS,
            "function f(x){ x.p; audit(x); }",
        ),
        (
            Some("left"),
            "binary_expression",
            JS,
            "function f(x){ x + 1; audit(x); }",
        ),
        (
            None,
            "parenthesized_expression",
            JS,
            "function f(x){ if (x) { } audit(x); }",
        ),
        (
            Some("condition"),
            "ternary_expression",
            JS,
            "function f(x){ x ? 1 : 2; audit(x); }",
        ),
        (
            Some("argument"),
            "unary_expression",
            JS,
            "function f(x){ !x; audit(x); }",
        ),
        (
            None,
            "template_substitution",
            JS,
            "function f(x){ `${x}`; audit(x); }",
        ),
        (
            Some("right"),
            "binary_expression",
            JS,
            "function f(x){ 1 + x; audit(x); }",
        ),
        (None, "array", JS, "function f(x){ [x]; audit(x); }"),
        (
            Some("value"),
            "pair",
            JS,
            "function f(x){ ({a: x}); audit(x); }",
        ),
        (
            Some("object"),
            "subscript_expression",
            JS,
            "function f(x){ x[0]; audit(x); }",
        ),
        (
            Some("consequence"),
            "ternary_expression",
            JS,
            "function f(x){ c ? x : 2; audit(x); }",
        ),
        (
            None,
            "spread_element",
            JS,
            "function f(x){ [...x]; audit(x); }",
        ),
        (
            Some("index"),
            "subscript_expression",
            JS,
            "function f(x){ o[x]; audit(x); }",
        ),
        (
            None,
            "as_expression",
            TS,
            "function f(x: any){ x as any; audit(x); }",
        ),
        (
            Some("function"),
            "call_expression",
            JS,
            "function f(x){ x(); audit(x); }",
        ),
        (
            None,
            "non_null_expression",
            TS,
            "function f(x: any){ x!; audit(x); }",
        ),
        (
            None,
            "jsx_expression",
            JS,
            "function f(x){ <div a={x}/>; audit(x); }",
        ),
    ];
    let listed: BTreeSet<_> = ANCHOR_POSITIONS.iter().copied().collect();
    assert_eq!(listed.len(), 19);
    let expected: BTreeSet<_> = positives.iter().map(|&(f, p, _, _)| (f, p)).collect();
    assert_eq!(listed, expected);
    for (field, parent, language, source) in positives {
        let (parsed, refusal) = anchored(language, source);
        let anchor = identifiers(&parsed, "x")[1];
        let key = (field_of(anchor), anchor.parent().unwrap().kind());
        assert_eq!(key, (field, parent), "{source}");
        assert_eq!(refusal, None, "{source}");
    }
    anchor_controls();
}

fn anchor_controls() {
    let cases: [(Language, &str, R); 12] = [
        // An unlisted field of a listed parent.
        (
            JS,
            "function f(x){ c ? 1 : x; audit(x); }",
            R::UnclassifiedOccurrence,
        ),
        (
            JS,
            "function f(x){ z = (y, x); audit(x); }",
            R::UnclassifiedOccurrence,
        ),
        // Unlisted parents: statements and declarations.
        (
            JS,
            "function f(x){ return x; audit(x); }",
            R::UnclassifiedOccurrence,
        ),
        (
            JS,
            "function f(x){ const y = x; audit(x); }",
            R::UnclassifiedOccurrence,
        ),
        (
            JS,
            "async function f(x){ await x; audit(x); }",
            R::UnclassifiedOccurrence,
        ),
        // Declaration positions: a declarator name.
        (
            JS,
            "function f(x){ { const x = 1; } audit(x); }",
            R::UnclassifiedOccurrence,
        ),
        // Type and closing-tag positions.
        (
            TS,
            "function f(x: {n: string}){ type T = typeof x.n; audit(x); }",
            R::ErasedContext,
        ),
        (
            TS,
            "function f(x: any){ let y: typeof x; audit(x); }",
            R::ErasedContext,
        ),
        (
            JS,
            "function f(x){ audit(x); return <x.A></x.A>; }",
            R::ErasedContext,
        ),
        // The wrong physical line, and a point that is no token.
        (JS, "function f(x){\n g(x);\n audit(x);\n}", R::EdgeMismatch),
        (JS, "function f(x){ g(x); audit(x); }", R::EdgeMismatch),
        (JS, "function f(x){ g(x); audit(x); }", R::EdgeMismatch),
    ];
    for (index, (language, source, expected)) in cases.into_iter().enumerate() {
        let parsed = parse(source, language);
        let xs = identifiers(&parsed, "x");
        // The closing tag is the last `x`; every other case anchors the first read.
        let (anchor, read) = if source.contains("</x.A>") {
            (xs[3], xs[1])
        } else if source.contains("{ const x") {
            (xs[1], xs[2])
        } else if expected == R::UnclassifiedOccurrence && source.contains("(y, x)") {
            (xs[1], xs[2])
        } else {
            (xs[1], *xs.last().unwrap())
        };
        let mut path = path_to(&parsed, xs[0], anchor);
        if index == 9 {
            // Bytes on line 2, metadata (and key) on line 3.
            std::sync::Arc::make_mut(&mut path.edges[0].to).line = 3;
        }
        if index == 10 {
            // A zero-width point on `(`: no identifier there.
            let at = parsed.source.find("audit(").unwrap() + "audit".len();
            std::sync::Arc::make_mut(&mut path.edges[0].to).start_byte = at;
            std::sync::Arc::make_mut(&mut path.edges[0].to).end_byte = at;
        }
        if index == 11 {
            // A point inside no identifier at all (the space after `{`).
            let at = parsed.source.find("{ g").unwrap() + 1;
            std::sync::Arc::make_mut(&mut path.edges[0].to).start_byte = at;
            std::sync::Arc::make_mut(&mut path.edges[0].to).end_byte = at;
        }
        let key_line = if index == 9 { 3 } else { line_of(anchor) };
        let got = prove_read(&parsed, key_line, read, &path).err();
        assert_eq!(got, Some(expected), "{source}");
    }
}

#[test]
fn js_def_positions_match_census() {
    let wrapped = FormalShape::Wrapped;
    // (shape, owner, language, source)
    let formals: [(FormalShape, &str, Language, &str); 10] = [
        (
            wrapped,
            "function_declaration",
            TS,
            "function f(x: string){ audit(x); }",
        ),
        (
            wrapped,
            "arrow_function",
            TS,
            "const f = (x: string) => { audit(x); };",
        ),
        (
            wrapped,
            "method_definition",
            TS,
            "class K { m(x: string){ audit(x); } }",
        ),
        (
            FormalShape::ArrowParameter,
            "arrow_function",
            JS,
            "const f = x => audit(x);",
        ),
        (
            FormalShape::Bare,
            "function_expression",
            JS,
            "const f = function(x){ audit(x); };",
        ),
        (
            wrapped,
            "function_expression",
            TS,
            "const f = function(x: string){ audit(x); };",
        ),
        (
            FormalShape::Bare,
            "function_declaration",
            JS,
            "function f(x){ audit(x); }",
        ),
        (
            FormalShape::Bare,
            "arrow_function",
            JS,
            "const f = (x) => { audit(x); };",
        ),
        (
            wrapped,
            "generator_function",
            TS,
            "const f = function*(x: string){ audit(x); };",
        ),
        (
            wrapped,
            "generator_function_declaration",
            TS,
            "function* f(x: string){ audit(x); }",
        ),
    ];
    let listed: BTreeSet<_> = FORMAL_DEF_POSITIONS
        .iter()
        .map(|&(shape, owner)| (format!("{shape:?}"), owner))
        .collect();
    let expected: BTreeSet<_> = formals
        .iter()
        .map(|&(shape, owner, _, _)| (format!("{shape:?}"), owner))
        .collect();
    assert_eq!(listed, expected);
    let declarators: [(&str, &str, Language, &str); 7] = [
        (
            "const",
            "function_declaration",
            JS,
            "function f(){ const x=source(); audit(x); }",
        ),
        (
            "const",
            "arrow_function",
            JS,
            "const f = () => { const x=source(); audit(x); };",
        ),
        (
            "const",
            "method_definition",
            JS,
            "class K { m(){ const x=source(); audit(x); } }",
        ),
        (
            "const",
            "function_expression",
            JS,
            "const f = function(){ const x=source(); audit(x); };",
        ),
        (
            "var",
            "function_declaration",
            JS,
            "function f(){ var x=source(); audit(x); }",
        ),
        (
            "var",
            "function_expression",
            JS,
            "const f = function(){ var x=source(); audit(x); };",
        ),
        (
            "var",
            "arrow_function",
            JS,
            "const f = () => { { var x=source(); audit(x); } };",
        ),
    ];
    let listed: BTreeSet<_> = DECLARATOR_DEF_POSITIONS.iter().copied().collect();
    let expected: BTreeSet<_> = declarators.iter().map(|&(k, o, _, _)| (k, o)).collect();
    assert_eq!(listed, expected);
    let sources = formals
        .iter()
        .map(|&(_, _, l, s)| (l, s))
        .chain(declarators.iter().map(|&(_, _, l, s)| (l, s)));
    for (language, source) in sources {
        let parsed = parse(source, language);
        let from = tokens_named(&parsed, "x")[0];
        let read = *identifiers(&parsed, "x").last().unwrap();
        assert_proved(&parsed, from, read);
    }
    // A wrapped formal without an annotation is fine, outside a generator.
    let plain = parse("const f = (x) => { audit(x); };", TS);
    assert_proved(
        &plain,
        tokens_named(&plain, "x")[0],
        *identifiers(&plain, "x").last().unwrap(),
    );
    def_controls();
}

fn def_controls() {
    let refused: [(Language, &str); 22] = [
        // Defaults, modifiers (named and anonymous), patterns, rest.
        (JS, "function f(x = 1){ audit(x); }"),
        (JS, "function f(clean, x = clean){ audit(x); }"),
        (TS, "function f(x: string = 'd'){ audit(x); }"),
        (
            TS,
            "function f(clean: string, x: string = clean){ audit(x); }",
        ),
        (TS, "function f(x?: string){ audit(x); }"),
        (
            TS,
            "class C { constructor(private x: string){ audit(x); } }",
        ),
        (
            TS,
            "class C { constructor(readonly x: string){ audit(x); } }",
        ),
        (JS, "function f({x}){ audit(x); }"),
        (JS, "function f(...x){ audit(x); }"),
        // An owner or shape the census never accepted.
        (TS, "function* f(x){ audit(x); }"),
        (JS, "class K { m(x){ audit(x); } }"),
        (JS, "function* f(x){ audit(x); }"),
        // Declarators: no initializer, a for head, `let`, a generator owner, a method `var`.
        (JS, "function f(){ var x; audit(x); }"),
        (
            JS,
            "function f(){ for (let x=source();;) { audit(x); break; } }",
        ),
        (JS, "function f(){ let x=source(); audit(x); }"),
        (JS, "function* f(){ const x=source(); audit(x); }"),
        (JS, "class K { m(){ var x=source(); audit(x); } }"),
        // Program and export level.
        (JS, "const x=source();\naudit(x);\n"),
        (JS, "var x=source();\naudit(x);\n"),
        (JS, "{ const x=source(); audit(x); }"),
        (JS, "export const x=source();\naudit(x);\n"),
        (JS, "class C { static { const x=source(); audit(x); } }"),
    ];
    for (language, source) in refused {
        let parsed = parse(source, language);
        let from = tokens_named(&parsed, "x")[0];
        let read = *identifiers(&parsed, "x").last().unwrap();
        assert_eq!(
            refusal_from(&parsed, from, read),
            Some(R::UnsupportedOrigin),
            "{source}"
        );
    }
}

#[test]
fn js_origin_agrees_with_write_census() {
    fn owner_of<'a>(parsed: &'a ParsedFile) -> Node<'a> {
        let token = tokens_named(parsed, "x")[0];
        successors(Some(token), Node::parent)
            .find(|n| n.kind().contains("function"))
            .unwrap()
    }
    let core = |source: &str, name: &str, range: Option<std::ops::Range<usize>>| {
        let parsed = parse_lenient(source);
        let owner = owner_of(&parsed);
        let range = range.unwrap_or_else(|| {
            let token = tokens_named(&parsed, name)[0];
            token.byte_range()
        });
        parsed.js_unique_def(&owner, name, range)
    };
    use prism::UniqueDefRefusal as U;
    assert_eq!(core("function f(x){ audit(x); }", "x", None), Ok(()));
    assert_eq!(
        core("function f(x){ { const x=1; } audit(x); }", "x", None),
        Err(U::Redeclared)
    );
    assert_eq!(
        core("function f(x){ g(()=>{ x = 1; }); audit(x); }", "x", None),
        Err(U::Rebound)
    );
    assert_eq!(
        core("function f(x){ x++; audit(x); }", "x", None),
        Err(U::Rebound)
    );
    assert_eq!(
        core("function f(x){ audit(x); y = ; }", "x", None),
        Err(U::OwnerRefused)
    );
    // The Def token must be the declaration's exact token.
    assert_eq!(
        core("function f(x){ audit(x); }", "x", Some(0..1)),
        Err(U::TokenMismatch)
    );
    assert_eq!(
        core("function f(x){ audit(x); }", "y", Some(11..12)),
        Err(U::Unresolved)
    );
    // The adapter takes the same accepts and refuses the same rows (its own checks on top).
    let rows: [(&str, R); 6] = [
        ("function f(x){ audit(x); }", R::ParseRecovery),
        (
            "function f(x){ { const x=1; } audit(x); }",
            R::AmbiguousDeclaration,
        ),
        ("function f(x){ g(()=>{ x = 1; }); audit(x); }", R::Written),
        ("function f(x){ x++; audit(x); }", R::Written),
        ("function f(x){ eval(c); audit(x); }", R::DynamicScope),
        (
            "function f(x){ const a=arguments; audit(x); }",
            R::MappedArguments,
        ),
    ];
    let ok = parse(rows[0].0, JS);
    assert_proved(
        &ok,
        identifiers(&ok, "x")[0],
        *identifiers(&ok, "x").last().unwrap(),
    );
    for (source, expected) in &rows[1..] {
        let parsed = parse(source, JS);
        let xs = identifiers(&parsed, "x");
        assert_eq!(
            refusal_from(&parsed, xs[0], *xs.last().unwrap()),
            Some(*expected),
            "{source}"
        );
    }
}

#[test]
fn js_stable_receipt_requires_whole_operand() {
    // The operand is `x.v`; a witness for the `x` inside it is a descendant, not the operand.
    let parsed = parse("function f(x){ audit(x.v); }", JS);
    let xs = identifiers(&parsed, "x");
    let operation = node(&parsed, parsed.tree.root_node(), "audit(x.v)");
    let target = node(&parsed, operation, "audit");
    let bound = crate::algorithms::taint::sink_rules::js_proof::bind(
        &parsed,
        operation,
        target,
        Role::Argument(0),
        FLAT,
    )
    .unwrap();
    assert_eq!(parsed.node_text(&bound.operand()), "x.v");
    let path = path_to(&parsed, xs[0], xs[1]);
    let descendant = receipt(
        &parsed,
        1,
        bound,
        xs[1],
        FLAT,
        stable(&parsed, &path, 0, xs[1]),
    );
    assert!(collect_rules(
        &parsed,
        1,
        &admitted(&parsed, &[1]),
        [descendant],
        select_eval
    )
    .is_empty());
    // The same shape with the operand being the read itself is accepted.
    let sibling = parse("function f(x){ one(x); two(x); }", JS);
    let sx = identifiers(&sibling, "x");
    let two = site(&sibling, "two(x)", "two", "x", Role::Argument(0));
    let path = path_to(&sibling, sx[0], sx[1]);
    let intact = receipt(
        &sibling,
        1,
        two,
        sx[2],
        FLAT,
        stable(&sibling, &path, 0, sx[2]),
    );
    assert_eq!(
        collect_rules(
            &sibling,
            1,
            &admitted(&sibling, &[1]),
            [intact],
            select_eval
        )
        .len(),
        1
    );
    // A witness minted for another range than the operand is refused too.
    let wrong = StableWitness::for_test(
        &sibling,
        owner(&sibling, sx[2]),
        &path.edges[0],
        (path.edges[0].from.start_byte, path.edges[0].from.end_byte),
        (sx[1].start_byte(), sx[1].end_byte()),
        (path.edges[0].to.start_byte, path.edges[0].to.end_byte),
    );
    let other = receipt(&sibling, 1, two, sx[2], FLAT, witnessed(&path, 0, wrong));
    assert!(collect_rules(&sibling, 1, &admitted(&sibling, &[1]), [other], select_eval).is_empty());
}

#[test]
fn known_limit_line_seed_selects_clean_declarator() {
    // One line, two declarators. The line-seeded Def can be the clean one: the receipt claims
    // binding identity only (the read is the Def's binding), never that the seed taints it.
    let parsed = parse(
        "function f(){ const a=clean(), b=source(); audit(a); audit(b); }",
        JS,
    );
    let (a, b) = (identifiers(&parsed, "a"), identifiers(&parsed, "b"));
    // Selected Def `a` (clean) with the read of `a`: identity holds, so it is accepted.
    assert_proved(&parsed, a[0], a[1]);
    // Control: the Def that actually stores the seeded value, with its own read.
    assert_proved(&parsed, b[0], b[1]);
    // Control: a Def of one binding never proves a read of another.
    let path = path_to(&parsed, a[0], b[1]);
    assert_eq!(
        prove_read(&parsed, 1, b[1], &path).err(),
        Some(R::EdgeMismatch)
    );
}

#[test]
fn known_limits_constructed_shapes_beside_controls() {
    // JSX closing tag: not evaluated. Controls: the opening-tag receiver, an ordinary member read.
    let tag = parse("function f(x){ audit(x); return <x.A></x.A>; }", JS);
    let xs = identifiers(&tag, "x");
    let prove_at = |anchor| {
        let path = path_to(&tag, xs[0], anchor);
        prove_read(&tag, 1, xs[1], &path).err()
    };
    assert_eq!(prove_at(xs[3]), Some(R::ErasedContext));
    assert_eq!(prove_at(xs[2]), None);
    let member = parse("function f(x){ audit(x.p); audit(x); }", JS);
    let mx = identifiers(&member, "x");
    let path = path_to(&member, mx[0], mx[1]);
    assert!(prove_read(&member, 1, mx[2], &path).is_ok());

    // Type-position `typeof`. Control: the value-level one.
    let typed = parse(
        "function f(x: {n: string}){ type T = typeof x.n; audit(x); }",
        TS,
    );
    let tx = identifiers(&typed, "x");
    let path = path_to(&typed, tx[0], tx[1]);
    assert_eq!(
        prove_read(&typed, 1, tx[2], &path).err(),
        Some(R::ErasedContext)
    );
    let value = parse("function f(x: string){ audit(typeof x); audit(x); }", TS);
    let vx = identifiers(&value, "x");
    let path = path_to(&value, vx[0], vx[1]);
    assert!(prove_read(&value, 1, vx[2], &path).is_ok());

    // `readonly` parameter property. Control: a plain constructor formal.
    let property = parse(
        "class C { constructor(readonly x: string){ audit(x); } }",
        TS,
    );
    let px = identifiers(&property, "x");
    assert_eq!(
        refusal_from(&property, px[0], px[1]),
        Some(R::UnsupportedOrigin)
    );
    let plain = parse("class C { constructor(x: string){ audit(x); } }", TS);
    let cx = identifiers(&plain, "x");
    assert_proved(&plain, cx[0], cx[1]);
}

#[test]
fn the_census_gate_refuses_an_owner_the_adapter_inventory_ignores() {
    // The census refuses an owner holding an assignment-form `using` declaration (walk.rs
    // `precondition`), and `r` shares nothing with `x`'s inventory: only the census call in
    // `prove` (`agree_with_census`) refuses this proof. The same owner with `const` is accepted.
    let using = parse(
        "function f(x: string) { using r = resource(); audit(x); }",
        TS,
    );
    let xs = identifiers(&using, "x");
    assert_eq!(
        refusal_from(&using, xs[0], xs[1]),
        Some(R::AmbiguousDeclaration)
    );
    let plain = parse(
        "function f(x: string) { const r = resource(); audit(x); }",
        TS,
    );
    let xs = identifiers(&plain, "x");
    assert_proved(&plain, xs[0], xs[1]);
}

#[test]
fn mint_time_key_line_has_its_own_refusal() {
    // The key line is not the read's line: KeyLine, not an edge or binding refusal.
    let parsed = parse("function f(x){\n g(x);\n audit(x);\n}", JS);
    let xs = identifiers(&parsed, "x");
    let path = path_to(&parsed, xs[0], xs[2]);
    assert!(prove_read(&parsed, line_of(xs[2]), xs[2], &path).is_ok());
    assert_eq!(
        prove_read(&parsed, line_of(xs[1]), xs[2], &path).err(),
        Some(R::KeyLine)
    );
}

#[test]
fn mint_time_destination_spelling_has_its_own_refusal() {
    // The edge paths name `x`, the destination bytes sit on `y` (same line, a listed anchor).
    let parsed = parse("function f(x) { g(y); audit(x); }", JS);
    let (xs, ys) = (identifiers(&parsed, "x"), identifiers(&parsed, "y"));
    let honest = path_to(&parsed, xs[0], xs[1]);
    assert!(prove_read(&parsed, 1, xs[1], &honest).is_ok());
    let mut path = path_to(&parsed, xs[0], ys[0]);
    std::sync::Arc::make_mut(&mut path.edges[0].to).path =
        prism::access_path::AccessPath::simple("x");
    assert_eq!(
        prove_read(&parsed, 1, xs[1], &path).err(),
        Some(R::EdgeMismatch)
    );
}

#[test]
fn a_property_spelled_like_the_name_does_not_move_the_census() {
    // The census scans NAME tokens for escapes only: a property spelled `x`, or any property, is
    // no census refusal, so this pair does not discriminate `agree_with_census` (probe result).
    for source in [
        "function f(x){ o.x; audit(x); }",
        "function f(x){ o.a; audit(x); }",
    ] {
        let parsed = parse(source, JS);
        let xs = identifiers(&parsed, "x");
        assert_proved(&parsed, xs[0], *xs.last().unwrap());
    }
}
