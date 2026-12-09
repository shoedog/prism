use super::*;

impl<'a> PythonBindings<'a> {
    /// Identify a terminal forwarding binding for the Flask receiver role.
    /// This does not make the forwarded value eligible for import proof.
    pub(crate) fn terminal_router_reexport(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        context: &SetupContext<'a>,
    ) -> bool {
        let Some(path) = self.trace_import_root(file, expression, context, 24, true) else {
            return false;
        };
        let (owner, forwarded) = match self.prove_import(file, &path, 24).selection() {
            Some(Selection::Forwarded(member, name)) => (
                member.file,
                self.import_path(member.file, member.node, &name),
            ),
            Some(Selection::Member(member, _)) => (
                member.file,
                assignment_alias(member.node).and_then(|rhs| {
                    self.trace_import(member.file, rhs, &SetupContext::default(), 23)
                }),
            ),
            _ => return false,
        };
        forwarded.is_some_and(|path| {
            let selection = self.prove_import(owner, &path, 23).selection();
            matches!(self.imported_value(selection, 23),
                PythonValue::Router(router) if router.identity.file != owner.path)
        })
    }
}

impl<'a> PythonBindings<'a> {
    /// The O-A child role admits one explicit from-import in a package initializer.
    pub(crate) fn fastapi_imported_child(
        &self,
        file: &'a ParsedFile,
        read: Node<'a>,
        context: &SetupContext<'a>,
    ) -> Option<PythonRouter<'a>> {
        let mut root = ungroup(read);
        while let Some((object, _)) = attribute(root) {
            root = ungroup(object);
        }
        let key = effective_name(file, python_scope(root), file.node_text(&root));
        let path = self.trace_import_root(file, read, context, 24, false)?;
        if self.import_binding(file, root, &key, context, false) != Some(path.statement)
            || !direct(path.statement, file.tree.root_node())
        {
            return None;
        }
        let selection = match self.prove_import(file, &path, 24).selection()? {
            Selection::Forwarded(member, name) if member.file.path.ends_with("/__init__.py") => {
                let forwarded = self.import_path(member.file, member.node, &name)?;
                match self.prove_import(member.file, &forwarded, 23).selection()? {
                    selection @ Selection::Member(..) => selection,
                    _ => return None,
                }
            }
            selection @ Selection::Member(..) => selection,
            _ => return None,
        };
        let Selection::Member(member, name) = &selection else {
            return None;
        };
        let assignment = member.node;
        let expected = assignment.child_by_field_name("right").map(ungroup)?;
        let name = name.clone();
        if let PythonValue::Router(router) = self.imported_value(Some(selection), 23) {
            if router.identity.binding == name
                && router.allocation.node == expected
                && !self.router_mutated(&router)
            {
                return Some(router);
            }
        }
        None
    }
}
