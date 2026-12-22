//! The write census of one path in a Python owner's own syntax (S4W-SPEC section 2.0 `write(p, X)`).
use super::named;
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// One write of the pair's base in the owner's own syntax; every write counts for the `clear` and
/// condition tests.
pub(super) struct Write {
    byte: usize,
    line: usize,
}

pub(super) struct Census {
    pub(super) writes: Vec<Write>,
}

impl Census {
    pub(super) fn any(&self, n: Node) -> bool {
        self.writes
            .iter()
            .any(|w| n.start_byte() <= w.byte && w.byte < n.end_byte())
    }

    /// The line of every write, in census order (test rows).
    #[cfg(test)]
    pub(super) fn rows(&self) -> Vec<usize> {
        self.writes.iter().map(|w| w.line).collect()
    }

    /// No write on a line strictly between `a` and `c`.
    pub(super) fn clear(&self, a: usize, c: usize) -> bool {
        !self.writes.iter().any(|w| a < w.line && w.line < c)
    }
}

const CONTAINERS: [&str; 9] = [
    "pattern_list",
    "tuple_pattern",
    "list_pattern",
    "list_splat_pattern",
    "expression_list",
    "tuple",
    "list",
    "parenthesized_expression",
    "pattern",
];

/// Whether `t` (an identifier, attribute or subscript) is a store target (`x: int` without a value
/// counts too).
fn store(t: Node) -> bool {
    let mut c = t;
    while let Some(p) = c.parent() {
        match p.kind() {
            k if CONTAINERS.contains(&k) => c = p,
            "assignment" | "augmented_assignment" | "for_statement" => {
                return p.child_by_field_name("left") == Some(c)
            }
            "delete_statement" | "as_pattern_target" => return true,
            _ => return false,
        }
    }
    false
}

fn root(mut n: Node) -> Node {
    loop {
        let next = match n.kind() {
            "attribute" => n.child_by_field_name("object"),
            "subscript" => n.child_by_field_name("value"),
            _ => None,
        };
        match next {
            Some(m) => n = m,
            None => return n,
        }
    }
}

/// The writes of `from`'s base in the owner's own syntax (section 2.0 `write(p, X)`).
pub(super) fn census(
    parsed: &ParsedFile,
    owner: Node,
    from: &AccessPath,
    to: &AccessPath,
) -> Census {
    struct W<'a> {
        src: &'a str,
        base: &'a str,
        fields: bool,
        out: Vec<Write>,
    }
    impl W<'_> {
        fn is(&self, n: Node) -> bool {
            n.kind() == "identifier" && n.utf8_text(self.src.as_bytes()) == Ok(self.base)
        }
        fn push(&mut self, n: Node) {
            self.out.push(Write {
                byte: n.start_byte(),
                line: n.start_position().row + 1,
            });
        }
        fn walrus_only(&mut self, n: Node) {
            for c in named(n) {
                match c.kind() {
                    "lambda" | "function_definition" | "class_definition" => {}
                    "named_expression" => {
                        if let Some(name) = c.child_by_field_name("name").filter(|x| self.is(*x)) {
                            self.push(name);
                        }
                        self.walrus_only(c);
                    }
                    _ => self.walrus_only(c),
                }
            }
        }
        fn walk(&mut self, n: Node) {
            match n.kind() {
                "function_definition" | "class_definition" => {
                    if let Some(name) = n.child_by_field_name("name").filter(|x| self.is(*x)) {
                        self.push(name);
                    }
                    return;
                }
                "decorated_definition" => {
                    if let Some(def) = n.child_by_field_name("definition") {
                        self.walk(def);
                    }
                    return;
                }
                "lambda" => return,
                "list_comprehension"
                | "set_comprehension"
                | "dictionary_comprehension"
                | "generator_expression" => return self.walrus_only(n),
                "identifier" if self.is(n) => {
                    if store(n) {
                        self.push(n);
                    }
                }
                "attribute" | "subscript" if self.fields => {
                    let outer = n.parent().is_none_or(|p| {
                        !(p.kind() == "attribute" && p.child_by_field_name("object") == Some(n)
                            || p.kind() == "subscript" && p.child_by_field_name("value") == Some(n))
                    });
                    if outer && self.is(root(n)) && store(n) {
                        self.push(n);
                    }
                }
                "named_expression" => {
                    if let Some(name) = n.child_by_field_name("name").filter(|x| self.is(*x)) {
                        self.push(name);
                    }
                }
                "except_clause" => {
                    if let Some(a) = n.child_by_field_name("alias").filter(|x| self.is(*x)) {
                        self.push(a);
                    }
                }
                "except_group_clause" => {
                    let exprs: Vec<Node> = named(n)
                        .into_iter()
                        .filter(|c| c.kind() != "block" && c.kind() != "comment")
                        .collect();
                    if let Some(a) = exprs.last().filter(|a| exprs.len() >= 2 && self.is(**a)) {
                        self.push(*a);
                    }
                }
                "global_statement" | "nonlocal_statement" => {
                    let hits: Vec<Node> = named(n).into_iter().filter(|c| self.is(*c)).collect();
                    for c in hits {
                        self.push(c);
                    }
                    return;
                }
                "import_statement" | "import_from_statement" => {
                    let mut c = n.walk();
                    let names: Vec<Node> = n.children_by_field_name("name", &mut c).collect();
                    for name in names {
                        let bound = match name.kind() {
                            "aliased_import" => name.child_by_field_name("alias"),
                            _ if n.kind() == "import_statement" => name.named_child(0),
                            _ => named(name).into_iter().last(),
                        };
                        if let Some(b) = bound.filter(|b| self.is(*b)) {
                            self.push(b);
                        }
                    }
                    return;
                }
                "case_pattern" => {
                    self.pattern(n);
                    return;
                }
                _ => {}
            }
            for c in named(n) {
                self.walk(c);
            }
        }
        /// Every identifier spelled like the base in a `case` pattern (over-inclusive: conservative).
        fn pattern(&mut self, n: Node) {
            if self.is(n) {
                self.push(n);
            }
            for c in named(n) {
                self.pattern(c);
            }
        }
    }
    let mut w = W {
        src: &parsed.source,
        base: &from.base,
        fields: !from.fields.is_empty() || !to.fields.is_empty(),
        out: Vec::new(),
    };
    if let Some(body) = owner.child_by_field_name("body") {
        w.walk(body);
    }
    Census { writes: w.out }
}
