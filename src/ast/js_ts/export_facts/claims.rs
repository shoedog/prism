use super::{js_binding, ParsedFile};
use crate::ast::js_ts::exports::JsExportFacts;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClaimUse {
    UniqueValue,
    ExplicitValue,
    Barrel,
}

impl ParsedFile {
    pub(super) fn js_ts_export_statement_is_default(&self, node: Node<'_>) -> bool {
        let mut cursor = node.walk();
        let found = node
            .children(&mut cursor)
            .any(|child| child.kind() == "default");
        found
    }

    /// Count claims independently of callable extraction, which skips some value exports.
    pub(crate) fn js_ts_has_unique_value_export(&self, name: &str, check_cjs: bool) -> bool {
        let root = self.tree.root_node();
        if root.has_error() || (check_cjs && !self.js_ts_cjs_export_object_safe()) {
            return false;
        }
        let mut claims = 0;
        let mut cjs = JsExportFacts::default();
        let mut cursor = root.walk();
        for statement in root.named_children(&mut cursor) {
            match statement.kind() {
                "export_statement" => {
                    let Some(count) = self.js_ts_value_export_claims(statement, name, false) else {
                        return false;
                    };
                    claims += count;
                    if claims > 1 {
                        return false;
                    }
                }
                "expression_statement" if check_cjs => {
                    self.collect_js_ts_cjs_export_statement(statement, &mut cjs);
                    if !cjs.is_empty() {
                        return false;
                    }
                }
                _ => {}
            }
        }
        claims == 1
    }

    /// Whether the claims were readable, whether the name is explicit, and its class.
    pub(crate) fn js_ts_super_export(&self, name: &str) -> Option<(bool, bool, Option<Node<'_>>)> {
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let mut claim = false;
        let mut class = None;
        let mut readable = true;
        for statement in root.named_children(&mut cursor) {
            if statement.kind() != "export_statement" {
                if statement.has_error() {
                    let first = self
                        .node_text(&statement)
                        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                        .next();
                    readable &= !matches!(first, Some("export" | "declare"));
                }
                continue;
            }
            let Some(count) = self.js_ts_value_export_claims(statement, name, true) else {
                readable = false;
                continue;
            };
            match count {
                0 => continue,
                1 if !claim => {}
                _ => return None,
            }
            claim = true;
            class = statement
                .child_by_field_name("declaration")
                .or_else(|| statement.child_by_field_name("value"))
                .filter(|node| js_binding::is_class(node.kind()));
        }
        Some((readable, claim, class))
    }

    /// A type-only export can claim a name before the value reader follows stars.
    pub(crate) fn js_ts_has_type_export(&self, name: &str, facts: Option<&JsExportFacts>) -> bool {
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let named = |node: Node<'_>| {
            let text = self.js_ts_module_export_name(node)?;
            if node.kind() != "string" && text.contains('\\') {
                return Self::js_ts_decoded_identifier(&text);
            }
            Some(text)
        };
        let found = root.named_children(&mut cursor).any(|statement| {
            if statement.kind() != "export_statement" {
                return false;
            }
            let type_only = self.js_ts_import_statement_is_type_only(statement);
            let local = statement.child_by_field_name("source").is_none();
            let mut cursor = statement.walk();
            let found = statement
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "export_clause")
                .any(|clause| {
                    let mut cursor = clause.walk();
                    let found = clause.named_children(&mut cursor).any(|spec| {
                        let Some(original) = spec.child_by_field_name("name") else {
                            return false;
                        };
                        let exported = spec.child_by_field_name("alias").unwrap_or(original);
                        named(exported).as_deref() == Some(name)
                            && (type_only
                                || self.js_ts_import_specifier_is_type_only(spec)
                                || (local
                                    && named(original).is_some_and(|n| {
                                        facts.is_some_and(|f| f.type_only_imports.contains_key(&n))
                                    })))
                    });
                    found
                });
            found
        });
        found
    }

    fn js_ts_value_export_claims(
        &self,
        statement: Node<'_>,
        member: &str,
        explicit_only: bool,
    ) -> Option<usize> {
        if self.js_ts_type_only_star_marker(statement).is_some() {
            return Some(0);
        }
        let use_for = if explicit_only {
            ClaimUse::ExplicitValue
        } else {
            ClaimUse::UniqueValue
        };
        let mut count = 0;
        self.visit_js_ts_explicit_exports(statement, use_for, |name| {
            count += usize::from(name == member);
        })
        .or_else(|| {
            // A bare star can supply any value name except `default`.
            let mut cursor = statement.walk();
            let star = statement.child_by_field_name("source").is_some()
                && statement.children(&mut cursor).any(|n| n.kind() == "*");
            (star && (explicit_only || member == "default")).then_some(())
        })?;
        Some(count)
    }

    pub(super) fn collect_js_ts_reexport_claims(
        &self,
        statement: Node<'_>,
        out: &mut BTreeSet<String>,
    ) {
        self.visit_js_ts_explicit_exports(statement, ClaimUse::Barrel, |name| {
            out.insert(name);
        });
    }

    /// Names that two explicit exports claim as a value. A type of the same name is no claim.
    pub(super) fn js_ts_duplicate_value_exports(&self) -> BTreeSet<String> {
        let root = self.tree.root_node();
        let (mut seen, mut twice) = (BTreeSet::new(), BTreeSet::new());
        for statement in root
            .named_children(&mut root.walk())
            .filter(|n| n.kind() == "export_statement")
            .filter(|n| self.js_ts_type_only_star_marker(*n).is_none())
        {
            self.visit_js_ts_explicit_exports(statement, ClaimUse::ExplicitValue, |name| {
                if !seen.insert(name.clone()) {
                    twice.insert(name);
                }
            });
        }
        twice
    }

    pub(super) fn js_ts_type_only_star_marker<'a>(&self, statement: Node<'a>) -> Option<Node<'a>> {
        // The grammar recovers `type` before a star as an error node.
        statement.child_by_field_name("source")?;
        let mut cursor = statement.walk();
        let mut children = statement
            .children(&mut cursor)
            .filter(|n| !n.is_extra() || n.is_error())
            .skip_while(|n| n.kind() != "export")
            .skip(1);
        let marker = children.next().filter(|n| {
            !n.is_missing() && (n.kind() == "type" || (n.is_error() && self.node_text(n) == "type"))
        })?;
        matches!(children.next()?.kind(), "*" | "namespace_export").then_some(marker)
    }

    fn visit_js_ts_explicit_exports(
        &self,
        statement: Node<'_>,
        use_for: ClaimUse,
        mut visit: impl FnMut(String),
    ) -> Option<()> {
        let mut named = |mut node: Node<'_>| {
            // A dotted TS namespace exports its outermost name.
            while matches!(node.kind(), "nested_identifier" | "member_expression") {
                node = node.child_by_field_name("object")?;
            }
            let name = self.js_ts_module_export_name(node)?;
            let name = if node.kind() != "string" && name.contains('\\') {
                Self::js_ts_decoded_identifier(&name)?
            } else {
                name
            };
            visit(name);
            Some(())
        };
        if use_for != ClaimUse::Barrel && self.js_ts_import_statement_is_type_only(statement) {
            return Some(());
        }
        if self.js_ts_export_statement_is_default(statement) {
            visit("default".to_owned());
            return Some(());
        }
        if let Some(mut declaration) = statement.child_by_field_name("declaration") {
            while use_for != ClaimUse::UniqueValue && declaration.kind() == "ambient_declaration" {
                if declaration.has_error() {
                    return None;
                }
                let mut cursor = declaration.walk();
                let inner = declaration
                    .named_children(&mut cursor)
                    .find(|n| !n.is_extra());
                declaration = inner?;
            }
            return match declaration.kind() {
                "interface_declaration" | "type_alias_declaration"
                    if use_for != ClaimUse::Barrel =>
                {
                    Some(())
                }
                "lexical_declaration" | "variable_declaration" => {
                    let mut cursor = declaration.walk();
                    let mut names = BTreeSet::new();
                    for declarator in declaration
                        .named_children(&mut cursor)
                        .filter(|node| node.kind() == "variable_declarator")
                    {
                        self.collect_js_ts_write_names(
                            declarator.child_by_field_name("name")?,
                            &mut names,
                        );
                    }
                    names.into_iter().for_each(visit);
                    Some(())
                }
                "import_alias" if use_for == ClaimUse::Barrel => {
                    let mut cursor = declaration.walk();
                    let local = declaration
                        .named_children(&mut cursor)
                        .find(|n| !n.is_extra())?;
                    named(local)
                }
                _ => named(declaration.child_by_field_name("name")?),
            };
        }
        let mut cursor = statement.walk();
        let clause = statement
            .named_children(&mut cursor)
            .find(|node| matches!(node.kind(), "export_clause" | "namespace_export"))?;
        let mut cursor = clause.walk();
        if clause.kind() == "namespace_export" {
            return named(
                clause
                    .named_children(&mut cursor)
                    .find(|node| !node.is_extra())?,
            );
        }
        if use_for == ClaimUse::Barrel && clause.has_error() {
            return None;
        }
        for specifier in clause.named_children(&mut cursor).filter(|node| {
            node.kind() == "export_specifier"
                && (use_for == ClaimUse::Barrel || !self.js_ts_import_specifier_is_type_only(*node))
        }) {
            named(
                specifier
                    .child_by_field_name("alias")
                    .or_else(|| specifier.child_by_field_name("name"))?,
            )?;
        }
        Some(())
    }
}
