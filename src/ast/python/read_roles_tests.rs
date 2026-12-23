//! The positive read certificate (Refs #1085): closed over tree-sitter-python's grammar, and its
//! answer for every identifier of a sample that holds each listed position.
use super::{evaluated, Role, When, SLOTS};
use crate::ast::ParsedFile;
use crate::languages::Language;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn node_types() -> Vec<Value> {
    serde_json::from_str(tree_sitter_python::NODE_TYPES).unwrap()
}

fn named_types(spec: &Value) -> Vec<String> {
    spec["types"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["named"].as_bool() == Some(true))
        .filter_map(|t| t["type"].as_str().map(str::to_owned))
        .collect()
}

/// Every slot of the grammar that can hold an identifier, directly, through a supertype, or
/// through a node the certificate climbs (`Up`, `MemberType`, `Constrained`, `TypeParam`), has a
/// row: the table is closed.
#[test]
fn every_grammar_slot_that_can_hold_an_identifier_has_a_row() {
    let types = node_types();
    let supertypes: BTreeMap<String, Vec<String>> = types
        .iter()
        .filter(|t| t.get("subtypes").is_some())
        .map(|t| {
            let name = t["type"].as_str().unwrap().to_owned();
            (
                name,
                named_types(&serde_json::json!({ "types": t["subtypes"] })),
            )
        })
        .collect();
    let mut reach: BTreeSet<String> = SLOTS
        .iter()
        .filter(|row| {
            matches!(
                row.2,
                Role::Up | Role::MemberType | Role::Constrained | Role::TypeParam
            )
        })
        .map(|row| row.0.to_owned())
        .collect();
    reach.insert("identifier".to_owned());
    loop {
        let more: Vec<String> = supertypes
            .iter()
            .filter(|(name, subs)| !reach.contains(*name) && subs.iter().any(|s| reach.contains(s)))
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        reach.extend(more);
    }
    let rows: BTreeSet<(&str, &str)> = SLOTS.iter().map(|row| (row.0, row.1)).collect();
    let mut missing = Vec::new();
    for t in types.iter().filter(|t| t.get("subtypes").is_none()) {
        let kind = t["type"].as_str().unwrap();
        let mut slots: Vec<(&str, &Value)> = t["fields"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(field, spec)| (field.as_str(), spec))
            .collect();
        if let Some(children) = t.get("children") {
            slots.push(("", children));
        }
        for (field, spec) in slots {
            if named_types(spec).iter().any(|n| reach.contains(n)) && !rows.contains(&(kind, field))
            {
                missing.push(format!("{kind}.{field}"));
            }
        }
    }
    assert!(missing.is_empty(), "slots without a row: {missing:?}");
}

/// Every row names a slot of the grammar (`as_pattern_target` is an alias of an expression and
/// keeps that expression's fields, so the grammar lists no slot of its own for it).
#[test]
fn every_row_names_a_grammar_slot() {
    let types = node_types();
    let slots: BTreeSet<(String, String)> = types
        .iter()
        .flat_map(|t| {
            let kind = t["type"].as_str().unwrap().to_owned();
            let mut out: Vec<(String, String)> = t["fields"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(field, _)| (kind.clone(), field.clone()))
                .collect();
            if t.get("children").is_some() {
                out.push((kind, String::new()));
            }
            out
        })
        .collect();
    let unknown: Vec<_> = SLOTS
        .iter()
        .filter(|row| row.0 != "as_pattern_target")
        .filter(|row| !slots.contains(&(row.0.to_owned(), row.1.to_owned())))
        .collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

/// The certificate's answer (`R` read, `N` no read) for each identifier of a sample, in order.
#[test]
fn sample_identifiers_take_their_listed_role() {
    let rows: &[(&str, &str)] = &[
        (
            "def f(a, b: int, c=1, *args, d: int = 2, **kw):\n    pass\n",
            "f N a N b N int R c N args N d N int R kw N",
        ),
        (
            "import os.path as op, json as js\nfrom superset.models.sql_lab import Query as Q, R\nfrom . import e\nfrom .x.y import z\n",
            "os N path N op N json N js N superset N models N sql_lab N Query N Q N R N e N x N y N z N",
        ),
        (
            "with open(p) as fh, g() as (u, v.w):\n    pass\n",
            "open R p R fh N g R u N v R w N",
        ),
        (
            "try:\n    pass\nexcept E as err:\n    pass\ntry:\n    pass\nexcept* EG as eg:\n    pass\n",
            "E R err N EG R eg N",
        ),
        (
            "x = y = 1\nt: int = 3\nb: int\n(n := 4)\nacc += k\ndel dd, ee[0]\no.attr = i[j]\n",
            "x R y R t R int R b N int R n N acc R k R dd N ee R o R attr N i R j R",
        ),
        (
            "def f():\n    global gg\n    nonlocal nn\n",
            "f N gg N nn N",
        ),
        (
            "match s:\n    case Point(x=xx, y=Color.RED) as whole:\n        pass\n    case [cap, *rest]:\n        pass\n    case {\"k\": mod.V, **more}:\n        pass\n    case cls() if guard:\n        pass\n",
            "s R Point R x N xx N y N Color R RED N whole N cap N rest N mod R V N more N cls R guard R",
        ),
        (
            "lam = lambda la, lb=lc: la\n[q for q in qs if q]\nfor a.b, c in d:\n    pass\n",
            "lam R la N lb N lc R la R q R q N qs R q R a R b N c N d R",
        ),
        (
            "@dec\ndef g[T](h: mod.Cls[T]) -> T:\n    return f\"{fs}\", (yield ys), await aw\ntype Al[U] = list[U]\n",
            "dec R g N T N h N mod R Cls N T R T R fs R ys R aw R Al N U N list R U R",
        ),
        (
            // PEP 695: a bound, a constraint and a default are reads of the enclosing scope; the
            // parameter names are not (review 1 finding 3; the grammar parses a default as an
            // ERROR, so `W` keeps main's answer).
            "def f[T: Bound, *Ts, **P](): pass\nclass C[U: (A, B)]: pass\ntype X[V: Bd] = int\ntype Y[W = D] = int\n",
            "f N T N Bound R Ts N P N C N U N A R B R X N V N Bd R int R Y N W R D R int R",
        ),
        (
            // PR #1111 review 2 finding 1: a grammar extra (`line_continuation`) between the
            // default's ERROR and its type keeps the default a read, for functions, classes,
            // ParamSpecs, TypeVarTuples and a generic default.
            "def f[T = \\\n    D](): pass\nclass C[U = \\\n    E]: pass\ndef g[**P = \\\n    F](): pass\nclass K[*Ts = \\\n    G]: pass\ndef h[V = \\\n    list[H]](): pass\n",
            "f N T R D R C N U R E R g N P R F R K N Ts R G R h N V R list R H R",
        ),
        (
            // Controls: a comment after `=` sits inside the ERROR, and an extra between two plain
            // parameters is no default.
            "def f[T = # c\n    D](): pass\n",
            "f N T R D R",
        ),
        ("def f[T, \\\n    U](): pass\n", "f N T N U N"),
        (
            "class C(Base, metaclass=M):\n    pass\nassert ok, msg\nraise X from Y\nwhile w:\n    pass\nif c1:\n    pass\nelif c2:\n    pass\n",
            "C N Base R metaclass N M R ok R msg R X R Y R w R c1 R c2 R",
        ),
    ];
    for (src, expected) in rows {
        let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
        let mut got = Vec::new();
        let mut stack = vec![parsed.tree.root_node()];
        let mut idents = Vec::new();
        while let Some(node) = stack.pop() {
            if node.kind() == "identifier" {
                idents.push(node);
            }
            let mut cursor = node.walk();
            let children: Vec<_> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
        for ident in idents {
            let role = if parsed.is_python_non_read_name(ident) {
                "N"
            } else {
                "R"
            };
            got.push(format!("{} {role}", parsed.node_text(&ident)));
        }
        assert_eq!(got.join(" "), *expected, "{src}");
    }
}

/// The evaluation time of a position: the outermost deferral, with a lambda and a nested body above it.
#[test]
fn times_combine_from_the_outside_in() {
    use When::*;
    for (outer, inner, expected) in [
        (Eager, Eager, Eager),
        (Eager, Genexp, Genexp),
        (Genexp, Eager, Genexp),
        (Genexp, Annotation, Genexp),
        (Annotation, Genexp, Annotation),
        (Genexp, Lambda, Lambda),
        (Lambda, TypeParam, Lambda),
        (Lambda, Nested, Nested),
        (Nested, Lambda, Nested),
    ] {
        assert_eq!(inner.within(outer), expected, "{inner:?} in {outer:?}");
    }
}

/// Every slot that does not run in place, so that a new row is ruled on here too.
#[test]
fn the_deferred_slots() {
    let rows = SLOTS.iter().filter(|row| row.3 != When::Eager);
    let mut rows: Vec<_> = rows
        .map(|row| format!("{} {}.{}", row.3.name(), row.0, row.1))
        .collect();
    rows.sort();
    let expected = "annotation assignment.type\nannotation function_definition.return_type\n\
        annotation typed_default_parameter.type\nannotation typed_parameter.type\n\
        genexp for_in_clause.left\ngenexp for_in_clause.right\ngenexp generator_expression.body\n\
        genexp if_clause.\nlambda lambda.body\nnested class_definition.body\n\
        nested default_parameter.name\nnested function_definition.body\n\
        nested typed_default_parameter.name\nnested typed_parameter.\n\
        typeparam class_definition.type_parameters\n\
        typeparam function_definition.type_parameters\ntypeparam type_alias_statement.left\n\
        typeparam type_alias_statement.right";
    assert_eq!(rows.join("\n"), expected);
    assert_eq!(evaluated("lambda", "body"), When::Lambda);
    assert_eq!(evaluated("lambda", "parameters"), When::Eager);
    assert_eq!(evaluated("if_statement", "consequence"), When::Eager);
}
