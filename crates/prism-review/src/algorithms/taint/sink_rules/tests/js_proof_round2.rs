//! Round 2 review folds for the Part 1 adapter: closed classes, parse-bound witness, anchors.

use super::js_proof_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::js_proof::ProofRefusal as R;

fn origin_and_read<'a>(parsed: &'a ParsedFile) -> (Node<'a>, Node<'a>) {
    (
        tokens_named(parsed, "x")[0],
        *identifiers(parsed, "x").last().unwrap(),
    )
}

fn refused(language: Language, source: &str, expected: R) {
    let parsed = parse(source, language);
    let (from, read) = origin_and_read(&parsed);
    assert_eq!(
        refusal_from(&parsed, from, read),
        Some(expected),
        "{source}"
    );
}

fn proved(language: Language, source: &str) {
    let parsed = parse(source, language);
    let (from, read) = origin_and_read(&parsed);
    assert_proved(&parsed, from, read);
}

#[test]
fn a_var_scoped_to_the_program_is_refused_however_it_nests() {
    let js = Language::JavaScript;
    for source in [
        "{ var x=source(); globalThis.x='c'; audit(x); }",
        "if (c) { var x=source(); globalThis.x='c'; audit(x); }",
        "if (c) { } else { var x=source(); audit(x); }",
        "try { var x=source(); audit(x); } catch (e) { }",
        "try { } catch (e) { var x=source(); audit(x); }",
        "try { } finally { var x=source(); audit(x); }",
        "lbl: { var x=source(); audit(x); }",
        "switch (k) { default: { var x=source(); audit(x); } }",
    ] {
        refused(js, source, R::UnsupportedOrigin);
    }
    // A callable, or a static block, bounds the var scope: not a global property.
    proved(js, "function f(){ { var x=source(); audit(x); } }");
    proved(
        js,
        "const f = () => { if (c) { var x=source(); audit(x); } };",
    );
    // A static block's var is scoped to the block, but its owner is the program (no list entry).
    refused(
        js,
        "class C { static { var x=source(); audit(x); } }",
        R::UnsupportedOrigin,
    );
    // Block-scoped declarations of the program are not credited either.
    for kind in ["let", "const"] {
        refused(
            js,
            &format!("{{ {kind} x=source(); audit(x); }}"),
            R::UnsupportedOrigin,
        );
    }
}

#[test]
fn namespaces_and_modules_scope_their_names() {
    let ts = Language::TypeScript;
    // A dotted name segment spelled like the binding is a declaration of the namespace chain.
    refused(
        ts,
        "const x=source(); observe(x); namespace A.x { audit(x); }",
        R::NamespaceScope,
    );
    let parsed = parse(
        "const x=source(); observe(x); namespace A.x { audit(x); }",
        ts,
    );
    let xs = identifiers(&parsed, "x");
    assert_eq!(refusal_from(&parsed, xs[0], xs[1]), Some(R::NamespaceScope));
    // A read or an origin inside a namespace body.
    refused(
        ts,
        "function f(){ const x=source(); namespace N { exec(x); } }",
        R::NamespaceScope,
    );
    refused(
        ts,
        "function f(){ const x=source(); module N { exec(x); } }",
        R::NamespaceScope,
    );
    refused(
        ts,
        "namespace N { const x=source(); audit(x); }",
        R::NamespaceScope,
    );
    refused(
        ts,
        "namespace N { export namespace M { const x=source(); audit(x); } }",
        R::NamespaceScope,
    );
    // A namespace elsewhere with another spelling does not matter.
    proved(
        ts,
        "function f(){ const x=source(); audit(x); } namespace B { other(); }",
    );
}

#[test]
fn a_witness_cannot_be_replayed_on_another_parse() {
    let first = parse(
        "function f(x){ one(x);              two(x); }",
        Language::JavaScript,
    );
    let xs = identifiers(&first, "x");
    let path = path_to(&first, xs[0], xs[1]);
    let occurrence = prove_read(&first, 1, xs[2], &path).unwrap();
    let provenance = occurrence.provenance();
    assert!(accepted(&first, 1, occurrence));

    // The same file name, now with a store between the reads.
    let second = parse(
        "function f(x){ one(x); x = 'clean'; two(x); }",
        Language::JavaScript,
    );
    let ys = identifiers(&second, "x");
    let two = site(&second, "two(x)", "two", "x", Role::Argument(0));
    let replay = receipt(&second, 1, two, ys[3], FLAT, provenance);
    assert!(collect_rules(&second, 1, &admitted(&second, &[1]), [replay], select_eval).is_empty());
}

#[test]
fn the_edge_source_must_be_a_definition_in_the_keyed_file() {
    let parsed = parse("function f(x){ one(x); two(x); }", Language::JavaScript);
    let xs = identifiers(&parsed, "x");
    let two = site(&parsed, "two(x)", "two", "x", Role::Argument(0));
    let count = |path: &FlowPath| {
        let witness = receipt(
            &parsed,
            1,
            two,
            xs[2],
            FLAT,
            stable(&parsed, path, 0, xs[2]),
        );
        collect_rules(&parsed, 1, &admitted(&parsed, &[1]), [witness], select_eval).len()
    };
    let path = path_to(&parsed, xs[0], xs[1]);
    assert_eq!(count(&path), 1);
    let mut file = path.clone();
    std::sync::Arc::make_mut(&mut file.edges[0].from).file = "other.js".into();
    assert_eq!(count(&file), 0);
    let mut kind = path.clone();
    std::sync::Arc::make_mut(&mut kind.edges[0].from).kind = prism::data_flow::VarAccessKind::Use;
    assert_eq!(count(&kind), 0);
}

#[test]
fn the_destination_bytes_must_sit_on_the_nominated_line() {
    let parsed = parse(
        "function f(x){\n one(x);\n two(x);\n}",
        Language::JavaScript,
    );
    let xs = identifiers(&parsed, "x");
    for point in [false, true] {
        // The bytes name the line-2 read; the metadata (and the key) say line 3.
        let mut path = path_to(&parsed, xs[0], xs[1]);
        std::sync::Arc::make_mut(&mut path.edges[0].to).line = 3;
        if point {
            std::sync::Arc::make_mut(&mut path.edges[0].to).end_byte = path.edges[0].to.start_byte;
        }
        assert_eq!(
            prove_read(&parsed, 3, xs[2], &path).err(),
            Some(R::EdgeMismatch),
            "point={point}"
        );
        let two = site(&parsed, "two(x)", "two", "x", Role::Argument(0));
        let witness = receipt(
            &parsed,
            3,
            two,
            xs[2],
            FLAT,
            stable(&parsed, &path, 0, xs[2]),
        );
        assert!(
            collect_rules(&parsed, 3, &admitted(&parsed, &[3]), [witness], select_eval).is_empty()
        );
    }
    // The honest edge on line 3 proves it.
    let path = path_to(&parsed, xs[0], xs[2]);
    assert!(prove_read(&parsed, 3, xs[2], &path).is_ok());
}

fn anchored(language: Language, source: &str, expected: Option<R>) {
    let parsed = parse(source, language);
    let xs = identifiers(&parsed, "x");
    assert_eq!(xs.len(), 3, "{source}");
    let path = path_to(&parsed, xs[0], xs[1]);
    let read = xs[2];
    let got = prove_read(&parsed, line_of(read), read, &path);
    assert_eq!(got.as_ref().err().copied(), expected, "{source}");
    if let Ok(witness) = got {
        assert!(accepted(&parsed, line_of(read), witness), "{source}");
    }
}

#[test]
fn a_type_position_anchor_is_not_a_runtime_read() {
    let ts = Language::TypeScript;
    for source in [
        "function f(x:{n:string}){ type T = typeof x.n; audit(x); }",
        "function f(x:{n:string}){ type T = keyof typeof x; audit(x); }",
        "function f(x:{n:string}){ let y: typeof x; audit(x); }",
        "function f(x:{n:string}, w:any){ const z = w as typeof x; audit(x); }",
        "function f(x:{n:string}, w:any){ w<typeof x>(); audit(x); }",
        "function f(x:{n:string}){ interface I { p: typeof x } audit(x); }",
    ] {
        anchored(ts, source, Some(R::ErasedContext));
    }
    let tsx = "function f(x:{n:string}){ type T = typeof x.n; audit(x); return <div/>; }";
    anchored(Language::Tsx, tsx, Some(R::ErasedContext));
    // A value-level `typeof x` is a read, in JS and in TS.
    anchored(
        Language::JavaScript,
        "function f(x){ audit(typeof x); audit(x); }",
        None,
    );
    anchored(
        ts,
        "function f(x:string){ audit(typeof x); audit(x); }",
        None,
    );
}
