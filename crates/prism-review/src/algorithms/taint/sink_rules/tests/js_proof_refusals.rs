//! Part 1 refusals: every construct the local identity proof does not model fails closed.
//!
//! Each group starts from a positive control. A refusal here is a closed-world default, not a
//! claim that the read is clean; Parts 2 to 4 turn some of these rows into proofs.

use super::js_proof_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::Refusal;
use crate::algorithms::taint::sink_rules::evidence::{InlineRoute, InlineVisit};
use crate::algorithms::taint::sink_rules::js_proof::{self, ProofRefusal as R};

/// The control source proves its last `x` read; each variant refuses it with `expected`.
fn grouped(control: &str, variants: &[String], expected: R) {
    let parsed = parse(control, Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    assert_proved(&parsed, xs[0], *xs.last().unwrap());
    for source in variants {
        let parsed = parse(source, Language::JavaScript);
        let xs = identifiers(&parsed, "x");
        let read = *xs.last().unwrap();
        assert_eq!(
            refusal_from(&parsed, xs[0], read),
            Some(expected),
            "{source}"
        );
    }
}

#[test]
fn writes_of_the_binding_anywhere_in_the_callable_refuse() {
    let writes = [
        "x = 'safe';",
        "x += 'a';",
        "x++;",
        "delete x;",
        "({x} = o);",
        "({x = d} = o);",
        "({a: x} = o);",
        "[x] = o;",
        "for (x of xs);",
        "for (x in o);",
        "var {x} = o;",
        "for (var {x} of xs);",
    ];
    let variants: Vec<String> = writes
        .iter()
        .map(|write| format!("function f(x){{ observe(x); {write} res.send(x); }}"))
        .collect();
    grouped(
        "function f(x){ observe(x); res.send(x); }",
        &variants,
        R::Written,
    );
    // An earlier read is refused too: the proof is about the binding's whole lifetime.
    let parsed = parse(&variants[0], Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    assert_eq!(refusal_from(&parsed, xs[0], xs[1]), Some(R::Written));
}

#[test]
fn closure_class_and_escape_writes_refuse() {
    let variants = [
        "function f(x){ const reset=()=>{x='safe'}; reset(); audit(x); }",
        "function f(x){ class C { field=(x='safe') } new C; audit(x); }",
        "function f(x){ class C { static { x='safe' } } audit(x); }",
        "function f(x){ register(()=>{x='safe'}); audit(x); }",
        "function f(x){ register(function(){ x++; }); audit(x); }",
    ]
    .map(String::from);
    grouped(
        "function f(x){ class C { field='safe' } new C; audit(x); }",
        &variants,
        R::Written,
    );
    // A value copy exposes no slot.
    let parsed = parse(
        "function f(x){ register(x); audit(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&parsed, "x");
    assert_proved(&parsed, xs[0], xs[2]);
}

#[test]
fn eval_with_and_mapped_arguments_refuse() {
    grouped(
        "function f(x){ evaluate(code); audit(x); }",
        &["function f(x){ eval(code); audit(x); }".into()],
        R::DynamicScope,
    );
    grouped(
        "function f(x){ audit(x); }",
        &["function f(x){ with(o){ audit(x); } }".into()],
        R::DynamicScope,
    );
    grouped(
        "function f(x){ audit(x); }",
        &["function f(x){ const a=arguments; a[0]='safe'; audit(x); }".into()],
        R::MappedArguments,
    );
    // A declarator is not a mapped slot.
    let parsed = parse(
        "function f(i){ const x=i.v; const a=arguments; audit(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&parsed, "x");
    assert_proved(&parsed, xs[0], xs[1]);
}

#[test]
fn escaped_identifier_spellings_refuse_anywhere_in_the_owner() {
    let ok = parse(
        "function f(i,res){ const x=i.v; res.send(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&ok, "x");
    assert_proved(&ok, xs[0], xs[1]);

    let read = parse(
        "function f(i,res){ const x=i.v; res.send(\\u0078); }",
        Language::JavaScript,
    );
    let (declared, escaped) = (identifiers(&read, "x")[0], identifiers(&read, "\\u0078")[0]);
    assert_eq!(
        refusal_from(&read, declared, escaped),
        Some(R::EscapedIdentifier)
    );

    let declaration = parse(
        "function f(i,res){ const \\u0078=i.v; res.send(x); }",
        Language::JavaScript,
    );
    let (escaped, ascii) = (
        identifiers(&declaration, "\\u0078")[0],
        identifiers(&declaration, "x")[0],
    );
    assert_eq!(
        refusal_from(&declaration, escaped, ascii),
        Some(R::EscapedIdentifier)
    );
}

#[test]
fn unsupported_origins_and_declarations_refuse() {
    let cases = [
        ("function f({x}){ audit(x); }", R::UnsupportedOrigin),
        ("function f([x]){ audit(x); }", R::UnsupportedOrigin),
        ("function f(x=1){ audit(x); }", R::UnsupportedOrigin),
        ("function f(...x){ audit(x); }", R::UnsupportedOrigin),
        (
            "function f(o){ const {x}=o; audit(x); }",
            R::UnsupportedOrigin,
        ),
        (
            "function f(o){ const [x]=o; audit(x); }",
            R::UnsupportedOrigin,
        ),
        (
            "function f(xs){ for (const x of xs) { audit(x); } }",
            R::UnsupportedOrigin,
        ),
        (
            "function f(){ try {} catch (x) { audit(x); } }",
            R::UnsupportedOrigin,
        ),
        (
            "function f(){ for (let x=source();;) { audit(x); break; } }",
            R::UnsupportedOrigin,
        ),
        (
            "function f(k){ switch (k) { case 1: const x=source(); audit(x); } }",
            R::UnsupportedOrigin,
        ),
        ("function f(){ var x; audit(x); }", R::UnsupportedOrigin),
        (
            "function f(c){ if (c) var x=source(); audit(x); }",
            R::UnsupportedOrigin,
        ),
    ];
    for (source, expected) in cases {
        let parsed = parse(source, Language::JavaScript);
        let from = tokens_named(&parsed, "x")[0];
        let read = *identifiers(&parsed, "x").last().unwrap();
        assert_eq!(
            refusal_from(&parsed, from, read),
            Some(expected),
            "{source}"
        );
    }
    let plain = parse("function f(x){ audit(x); }", Language::JavaScript);
    let xs = identifiers(&plain, "x");
    assert_proved(&plain, xs[0], xs[1]);
}

#[test]
fn another_declaration_of_the_spelling_in_the_owner_refuses() {
    let variants = [
        "function f(x){ { const x=source(); audit(x); } res.send(x); }",
        "function f(x){ try {} catch (x) { audit(x); } res.send(x); }",
        "function f(x,xs){ for (let x of xs) { audit(x); } res.send(x); }",
        "function f(x,xs){ xs.map(x => audit(x)); res.send(x); }",
        "function f(x){ function g(x){ audit(x); } res.send(x); }",
        "function f(x){ var x = 1; res.send(x); }",
    ]
    .map(String::from);
    grouped(
        "function f(x){ { const y=source(); audit(y); } res.send(x); }",
        &variants,
        R::AmbiguousDeclaration,
    );
    // Seen from the inner declaration, the outer formal is just as ambiguous.
    let parsed = parse(&variants[0], Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    assert_eq!(
        refusal_from(&parsed, xs[1], xs[2]),
        Some(R::AmbiguousDeclaration)
    );
}

#[test]
fn another_callable_or_a_position_before_the_store_refuses() {
    let two = parse(
        "function f(x){ audit(x); } function g(x){ audit(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&two, "x");
    assert_proved(&two, xs[0], xs[1]);
    assert_eq!(refusal_from(&two, xs[0], xs[3]), Some(R::WrongOwner));
    assert_eq!(refusal_from(&two, xs[2], xs[1]), Some(R::WrongOwner));
    let captured = parse(
        "function f(x){ const g=()=>audit(x); g(); }",
        Language::JavaScript,
    );
    let xs = identifiers(&captured, "x");
    assert_eq!(refusal_from(&captured, xs[0], xs[1]), Some(R::WrongOwner));

    let early = parse(
        "function f(){ audit(x); const x=source(); }",
        Language::JavaScript,
    );
    let xs = identifiers(&early, "x");
    assert_eq!(
        refusal_from(&early, xs[1], xs[0]),
        Some(R::BeforeInitialization)
    );
    let own = parse("function f(){ const x=audit(x); }", Language::JavaScript);
    let xs = identifiers(&own, "x");
    assert_eq!(
        refusal_from(&own, xs[0], xs[1]),
        Some(R::BeforeInitialization)
    );
    // Outside the statement list that holds the store: not dominated.
    let outside = parse(
        "function f(c){ if (c) { var x=source(); } audit(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&outside, "x");
    assert_eq!(refusal_from(&outside, xs[0], xs[1]), Some(R::OutOfScope));
    let inside = parse(
        "function f(c){ var x=source(); if (c) { audit(x); } }",
        Language::JavaScript,
    );
    let xs = identifiers(&inside, "x");
    assert_proved(&inside, xs[0], xs[1]);
}

#[test]
fn recovery_in_the_owner_refuses() {
    let broken = parse_lenient("function f(x){ audit(x); y = ; }");
    assert!(broken.tree.root_node().has_error());
    let xs = identifiers(&broken, "x");
    let refusal = refusal_from(&broken, xs[0], xs[1]);
    assert_eq!(refusal, Some(R::ParseRecovery));
    assert_eq!(refusal.unwrap().census_reason(), Refusal::UnmodeledRole);
}

#[test]
fn roles_slots_and_operands_are_derived_and_checked() {
    let parsed = parse(
        "function f(x,ys){ audit(x); audit(...ys, x); audit(x.v); }",
        Language::JavaScript,
    );
    fn bind<'a>(
        parsed: &'a ParsedFile,
        op: &str,
        target: &str,
        role: Role<'a>,
    ) -> Result<Bound<'a>, R> {
        let operation = node(parsed, parsed.tree.root_node(), op);
        js_proof::bind(
            parsed,
            operation,
            node(parsed, operation, target),
            role,
            FLAT,
        )
    }
    let bound = bind(&parsed, "audit(x)", "audit", Role::Argument(0)).unwrap();
    assert_eq!(parsed.node_text(&bound.operand()), "x");
    let assigned = parse("function f(x){ el.innerHTML = x; }", Language::JavaScript);
    let operation = node(&assigned, assigned.tree.root_node(), "el.innerHTML = x");
    let target = node(&assigned, operation, "innerHTML");
    let bound = js_proof::bind(&assigned, operation, target, Role::AssignmentValue, FLAT).unwrap();
    assert_eq!(assigned.node_text(&bound.operand()), "x");
    // A slot that is absent, or at or after a spread, is a wrong slot.
    for (op, role) in [
        ("audit(x)", Role::Argument(1)),
        ("audit(...ys, x)", Role::Argument(1)),
    ] {
        let refusal = bind(&parsed, op, "audit", role).err().unwrap();
        assert_eq!(refusal.census_reason(), Refusal::WrongSlot, "{op}");
    }
    // Roles outside Part 1.
    for role in [
        Role::ReceiverValue,
        Role::KeywordArgument("k"),
        Role::AttributeValue,
    ] {
        assert_eq!(
            bind(&parsed, "audit(x)", "audit", role).err(),
            Some(R::UnsupportedRole)
        );
    }
    // A member operand binds, but its read is not the operand itself.
    let member = bind(&parsed, "audit(x.v)", "audit", Role::Argument(0)).unwrap();
    let read = node(&parsed, member.operand(), "x");
    let path = path_to(&parsed, identifiers(&parsed, "x")[0], read);
    let input = js_proof::Input::Edge {
        path: &path,
        edge_index: 0,
    };
    let proved = js_proof::prove(
        &parsed,
        (&parsed.path, 1),
        member,
        read,
        input,
        &js_proof::SiteGuards::default(),
    );
    assert_eq!(proved.err(), Some(R::OperandNotIdentifier));
}

#[test]
fn edge_foreign_parse_inline_and_guards_refuse() {
    let source = "function f(x){ audit(x); }";
    let parsed = parse(source, Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    let path = path_to(&parsed, xs[0], xs[1]);
    assert!(prove_read(&parsed, 1, xs[1], &path).is_ok());

    let mut file = path.clone();
    std::sync::Arc::make_mut(&mut file.edges[0].to).file = "other.js".into();
    let mut owner_line = path.clone();
    std::sync::Arc::make_mut(&mut owner_line.edges[0].to).function_start_line += 1;
    let mut def_owner = path.clone();
    std::sync::Arc::make_mut(&mut def_owner.edges[0].from).function_start_line += 1;
    let mut spelling = path.clone();
    std::sync::Arc::make_mut(&mut spelling.edges[0].from).path =
        prism::access_path::AccessPath::simple("y");
    let mut kind = path.clone();
    std::sync::Arc::make_mut(&mut kind.edges[0].from).kind = prism::data_flow::VarAccessKind::Use;
    let mut stray = path.clone();
    std::sync::Arc::make_mut(&mut stray.edges[0].from).start_byte = 0;
    std::sync::Arc::make_mut(&mut stray.edges[0].from).end_byte = 3;
    for (label, bad, expected) in [
        ("file", &file, R::EdgeMismatch),
        ("use owner", &owner_line, R::EdgeMismatch),
        ("def owner", &def_owner, R::EdgeMismatch),
        ("path", &spelling, R::EdgeMismatch),
        ("kind", &kind, R::EdgeMismatch),
        ("source token", &stray, R::NoSourceToken),
    ] {
        assert_eq!(
            prove_read(&parsed, 1, xs[1], bad).err(),
            Some(expected),
            "{label}"
        );
    }
    let site = site_for(&parsed, xs[1]).unwrap();
    let key = (parsed.path.as_str(), 1);
    let past = js_proof::Input::Edge {
        path: &path,
        edge_index: 1,
    };
    let guards = js_proof::SiteGuards::default();
    assert_eq!(
        js_proof::prove(&parsed, key, site, xs[1], past, &guards).err(),
        Some(R::EdgeMismatch)
    );

    // Nodes of another parse of the same bytes prove nothing for this one.
    let other = parse(source, Language::JavaScript);
    let other_site = site_for(&other, identifiers(&other, "x")[1]).unwrap();
    let input = js_proof::Input::Edge {
        path: &path,
        edge_index: 0,
    };
    assert_eq!(
        js_proof::prove(&parsed, key, other_site, xs[1], input, &guards).err(),
        Some(R::ForeignParse)
    );

    // The inline route is Part 4.
    let visit = InlineVisit::from_visit(InlineRoute::JsYaml, site.operation(), key, key);
    assert_eq!(
        js_proof::prove(
            &parsed,
            key,
            site,
            xs[1],
            js_proof::Input::Inline { visit },
            &guards
        )
        .err(),
        Some(R::InlineRoute)
    );

    // Guards keep their own reasons, in F's order.
    let flat = js_proof::SiteGuards {
        framework_source_flat: true,
        cleansed_or_safe: true,
    };
    assert_eq!(
        prove_with(&parsed, 1, xs[1], &path, &flat).err(),
        Some(R::FrameworkSourceFlat)
    );
    let safe = js_proof::SiteGuards {
        framework_source_flat: false,
        cleansed_or_safe: true,
    };
    let refusal = prove_with(&parsed, 1, xs[1], &path, &safe).err();
    assert_eq!(refusal, Some(R::CleansedOrSafe));
    assert_eq!(refusal.unwrap().census_reason(), Refusal::CleansedOrSafe);
}

#[test]
fn stable_local_receipt_pins() {
    let source = "function f(x){ one(x); two(x); }";
    let parsed = parse(source, Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    let two = site(&parsed, "two(x)", "two", "x", Role::Argument(0));
    // The edge lands on the sibling read of the same line, not on this one.
    let path = path_to(&parsed, xs[0], xs[1]);
    let count = |line: usize, witness: Occurrence<'_, '_>| {
        collect_rules(
            &parsed,
            line,
            &admitted(&parsed, &[line]),
            [witness],
            select_eval,
        )
        .len()
    };
    fn sibling<'a, 'p>(
        parsed: &'a ParsedFile,
        two: Bound<'a>,
        read: Node<'a>,
        path: &'p FlowPath,
    ) -> Occurrence<'a, 'p> {
        receipt(parsed, 1, two, read, FLAT, stable(parsed, path, 0, read))
    }
    assert_eq!(count(1, sibling(&parsed, two, xs[2], &path)), 1);
    // The exact-point proof keeps the byte-touch rule.
    assert_eq!(
        count(1, receipt(&parsed, 1, two, xs[2], FLAT, destination(&path))),
        0
    );
    // A mismatched anchor line, file or callable is refused.
    let mut line = path.clone();
    std::sync::Arc::make_mut(&mut line.edges[0].to).line = 2;
    let mut file = path.clone();
    std::sync::Arc::make_mut(&mut file.edges[0].to).file = "other.js".into();
    let mut owner = path.clone();
    std::sync::Arc::make_mut(&mut owner.edges[0].to).function_start_line += 1;
    for bad in [&line, &file, &owner] {
        assert_eq!(count(1, sibling(&parsed, two, xs[2], bad)), 0);
    }
    let missing = receipt(
        &parsed,
        1,
        two,
        xs[2],
        FLAT,
        stable(&parsed, &path, 0, xs[2]),
    );
    let admitted_elsewhere =
        collect_rules(&parsed, 1, &admitted(&parsed, &[2]), [missing], select_eval);
    assert!(admitted_elsewhere.is_empty());

    // A foreign parse of the same bytes.
    let other = parse(source, Language::JavaScript);
    let oxs = identifiers(&other, "x");
    let other_two = site(&other, "two(x)", "two", "x", Role::Argument(0));
    let other_path = path_to(&other, oxs[0], oxs[1]);
    let foreign = receipt(
        &other,
        1,
        other_two,
        oxs[2],
        FLAT,
        stable(&other, &other_path, 0, oxs[2]),
    );
    assert!(collect_rules(&parsed, 1, &admitted(&parsed, &[1]), [foreign], select_eval).is_empty());

    // A continuation read with no admitted key at its own line.
    let spread = parse(
        "function f(x){ one(\n x\n ); two(x); }",
        Language::JavaScript,
    );
    let sx = identifiers(&spread, "x");
    let one = site(&spread, "one(\n x\n )", "one", "x", Role::Argument(0));
    let first_path = path_to(&spread, sx[0], sx[1]);
    let continued = receipt(
        &spread,
        2,
        one,
        sx[1],
        FLAT,
        stable(&spread, &first_path, 0, sx[1]),
    );
    assert!(collect_rules(
        &spread,
        2,
        &admitted(&spread, &[1]),
        [continued],
        select_eval
    )
    .is_empty());
    let continued = receipt(
        &spread,
        2,
        one,
        sx[1],
        FLAT,
        stable(&spread, &first_path, 0, sx[1]),
    );
    assert_eq!(
        collect_rules(
            &spread,
            2,
            &admitted(&spread, &[2]),
            [continued],
            select_eval
        )
        .len(),
        1
    );

    // The exception is JS-only: Python keeps the touch rule.
    let py =
        ParsedFile::parse("a.py", "def f(x):\n    one(x); two(x)\n", Language::Python).unwrap();
    let pxs = identifiers(&py, "x");
    let py_two = site(&py, "two(x)", "two", "x", Role::Argument(0));
    let py_path = path_to(&py, pxs[0], pxs[1]);
    let witness = receipt(
        &py,
        2,
        py_two,
        pxs[2],
        FLAT,
        stable(&py, &py_path, 0, pxs[2]),
    );
    assert!(collect_rules(&py, 2, &admitted(&py, &[2]), [witness], select_eval).is_empty());
    let touching = path_to(&py, pxs[0], pxs[2]);
    let witness = receipt(&py, 2, py_two, pxs[2], FLAT, destination(&touching));
    assert_eq!(
        collect_rules(&py, 2, &admitted(&py, &[2]), [witness], select_eval).len(),
        1
    );
}

#[test]
fn an_occurrence_no_table_classifies_refuses_the_whole_name() {
    // A JSX tag name is neither a listed read nor a declaration: the closed-world default.
    let control = parse("function f(x){ audit(x); return <div/>; }", Language::Tsx);
    let xs = identifiers(&control, "x");
    assert_proved(&control, xs[0], xs[1]);
    let tagged = parse("function f(x){ audit(x); return <x/>; }", Language::Tsx);
    let xs = identifiers(&tagged, "x");
    assert_eq!(
        refusal_from(&tagged, xs[0], xs[1]),
        Some(R::UnclassifiedOccurrence)
    );
}
