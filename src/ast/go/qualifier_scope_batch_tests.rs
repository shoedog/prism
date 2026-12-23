//! `GoFileBindings` with one `Descent` answers what `binding_at` answers for each byte alone,
//! in any order of the bytes (#1088 PR 1b).

use super::qualifier_scope::{binding_at, Descent, GoFileBindings};
use crate::ast::ParsedFile;
use crate::languages::Language;
use tree_sitter::Node;

const SOURCE: &str = r#"package app

import (
	"example.test/m/lib"
	al "example.test/m/other"
)

type top struct{}

func (al top) M(lib int) (x int) {
	lib.F()
	{
		lib := al
		lib.F()
		lib, y := al, lib
		_ = y
		lib.G()
	}
	if al := lib; al != nil {
		al.F()
	} else if lib := al; lib != nil {
		lib.F(al.G(), func(al int) { al.H(lib.I()) })
	}
	for i, al := range lib.F() {
		al.F(i)
	}
	switch lib := al.(type) {
	case int:
		al := lib
		al.F()
	default:
		lib.F()
	}
	select {
	case al := <-lib.C():
		al.F()
	}
	return lib.F().G(al.H()).I
}

func N() { lib.F(); al.F(); top.F(); x.F() }

/* c */ var al2, lib2 = al.F(), lib.F() // tail
"#;

fn identifiers<'t>(node: Node<'t>, out: &mut Vec<Node<'t>>) {
    if node.kind() == "identifier" {
        out.push(node);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        identifiers(child, out);
    }
}

#[test]
fn one_pass_over_a_file_answers_like_a_query_for_each_byte() {
    let file = ParsedFile::parse("app/x.go", SOURCE, Language::Go).unwrap();
    let mut nodes = Vec::new();
    identifiers(file.tree.root_node(), &mut nodes);
    // Not vacuous: the file is answered, and by many kinds of declaration.
    let kinds: std::collections::BTreeSet<String> = nodes
        .iter()
        .map(|n| {
            format!(
                "{:?}",
                binding_at(&file, file.node_text(n), n.start_byte()).kind
            )
        })
        .collect();
    assert!(!kinds.iter().any(|k| k.starts_with("Unknown")), "{kinds:?}");
    assert!(kinds.len() >= 8, "{kinds:?}");
    let backwards: Vec<Node<'_>> = nodes.iter().rev().copied().collect();
    let odd_first: Vec<Node<'_>> = (nodes.iter().skip(1).step_by(2))
        .chain(nodes.iter().step_by(2))
        .copied()
        .collect();
    for order in [&nodes, &backwards, &odd_first] {
        let mut descent = Descent::new(&file);
        let mut bindings = GoFileBindings::new(&file);
        for node in order {
            let byte = node.start_byte();
            let name = file.node_text(node);
            assert_eq!(
                bindings.binding(name, byte, descent.path(byte)),
                binding_at(&file, name, byte),
                "{name} at {}",
                node.start_position()
            );
        }
    }
}

#[test]
fn a_descent_holds_the_nodes_of_every_byte() {
    let file = ParsedFile::parse("app/x.go", SOURCE, Language::Go).unwrap();
    let mut descent = Descent::new(&file);
    for byte in 0..SOURCE.len() {
        // The same nodes as a walk from the root that takes the child holding the byte.
        let mut expected = vec![file.tree.root_node()];
        loop {
            let node = *expected.last().unwrap();
            let mut cursor = node.walk();
            let child = node
                .children(&mut cursor)
                .find(|c| c.start_byte() <= byte && byte < c.end_byte());
            match child {
                Some(child) => expected.push(child),
                None => break,
            }
        }
        assert_eq!(descent.path(byte), expected, "byte {byte}");
    }
}
