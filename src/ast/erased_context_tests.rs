use super::*;

const SOURCES: &[&str] = &[
    "type T = typeof import('./a').b; const x: Foo<typeof f> = g<Bar>(h as () => Baz, i);",
    "const a = (b /* c */ as /* d */ typeof e.f) satisfies G<H>; k(l!, <M>n);",
    "class C<T extends U> { m(p: Q = r()): s is V { return (this.w as X).y(z); } }",
    "function f(this: A, b?: typeof c) { return d<E>(g)(h as I[J]); }",
    // Recovery makes missing (empty) nodes and errors; the answers still have to agree.
    "const a = (b as ; c(d<, e as F); function ( { g(h: }",
    "f(a as",
    "",
];

fn nodes(parsed: &ParsedFile) -> Vec<Node<'_>> {
    let mut all = vec![parsed.tree.root_node()];
    let mut at = 0;
    while at < all.len() {
        let node = all[at];
        all.extend(node.children(&mut node.walk()));
        at += 1;
    }
    all
}

#[test]
fn one_descent_gives_the_answer_of_the_climb() {
    let (mut erased, mut value, mut empty) = (0, 0, 0);
    for language in [Language::TypeScript, Language::Tsx, Language::JavaScript] {
        for source in SOURCES {
            let parsed = ParsedFile::parse("a.ts", source, language).unwrap();
            for node in nodes(&parsed) {
                let climb = language.is_in_erased_type_context(node);
                let descent = parsed.is_in_erased_type_context(node);
                assert_eq!(descent, climb, "{language:?} {source} {node:?}");
                assert_eq!(
                    parsed.call_function_name(&node),
                    language.call_function_name(&node),
                    "{language:?} {source} {node:?}"
                );
                erased += usize::from(climb);
                value += usize::from(!climb);
                empty += usize::from(node.start_byte() == node.end_byte());
            }
        }
    }
    assert!(
        erased > 50 && value > 50 && empty > 0,
        "{erased} {value} {empty}"
    );
}

/// A node of another tree is not below this root: its own ancestors decide.
#[test]
fn a_node_of_another_tree_keeps_its_own_answer() {
    let here = ParsedFile::parse("a.ts", "type T = Aaaaaa<Bbbbbb>;", Language::TypeScript).unwrap();
    let there = ParsedFile::parse("b.ts", "f(aaaaaaaa, bbbbb, ccc)", Language::TypeScript).unwrap();
    for node in nodes(&there) {
        assert!(!here.is_in_erased_type_context(node), "{node:?}");
    }
}
