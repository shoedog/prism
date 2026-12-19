use super::super::certificate::Clause;
use super::*;

impl<'a> PythonBindings<'a> {
    pub(in crate::framework_entries::routes) fn fastapi_app_terminal(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
    ) -> bool {
        self.native_terminal(file, expression, true, |module, member| {
            matches!(
                (module, member),
                ("uvicorn", "run" | "Config")
                    | ("fastapi.testclient" | "starlette.testclient", "TestClient")
                    | ("httpx", "ASGITransport")
            )
        })
    }

    pub(in crate::framework_entries::routes) fn async_context_manager(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
    ) -> bool {
        self.native_terminal(file, expression, false, |module, member| {
            (module, member) == ("contextlib", "asynccontextmanager")
        })
    }

    // These terminals never enter the regular import resolver or replay's import schedule.
    // With `block_local`, the import may also be a statement of the read's own block or an
    // enclosing block of it in the same scope, earlier in source order (`block_import`).
    fn native_terminal(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        block_local: bool,
        allowed: impl FnOnce(&str, &str) -> bool,
    ) -> bool {
        let context = SetupContext::default();
        if !self.single_import_chain(file, expression, &context, block_local, 24) {
            return false;
        }
        let Some(path) = self.trace_import_root(file, expression, &context, 24, false) else {
            return false;
        };
        let Some((terminal, parents)) = path.steps.split_last() else {
            return false;
        };
        if path
            .statement
            .child_by_field_name("module_name")
            .is_some_and(|module| source_path(file, module).starts_with('.'))
        {
            return false;
        }
        let block_import =
            block_local && block_import(path.statement, chain_root(ungroup(expression)));
        if block_import {
            // `certify_import` without clause (b): the import need not be a direct statement.
            let scope =
                self.writes[file.path.as_str()].binding_scope_of_write(path.statement, &path.key);
            if path.private
                || !scope.is_some_and(|scope| {
                    matches!(
                        self.certify(file, scope, &path.key),
                        Ok(()) | Err(Clause::Kind)
                    )
                })
            {
                return false;
            }
        } else {
            let mut proof = Proof::default();
            self.certify_import(file, &path, &mut proof);
            if proof.reason.is_some() {
                return false;
            }
        }
        let mut module = path.module.clone();
        for step in parents {
            module.push('.');
            module.push_str(&step.name);
            // A qualified submodule read must have an explicit import of that module.
            if step.read.is_some()
                && !import_items(path.statement).any(|(name, _)| source_path(file, name) == module)
            {
                return false;
            }
        }
        allowed(&module, &terminal.name)
            && self.unshadowed_external(file, &module)
            && module
                .split('.')
                .next()
                .is_some_and(|root| self.unshadowed_external(file, root))
    }

    /// The regular trace only verifies assignment aliases after mutation indexing.
    fn single_import_chain(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        context: &SetupContext<'a>,
        block_local: bool,
        depth: usize,
    ) -> bool {
        if depth == 0 {
            return false;
        }
        let expression = ungroup(expression);
        if let Some((object, _)) = attribute(expression) {
            return self.single_import_chain(file, object, context, block_local, depth - 1);
        }
        if expression.kind() != "identifier" {
            return false;
        }
        let local = python_scope(expression);
        let name = effective_name(file, local, file.node_text(&expression));
        let writes = &self.writes[file.path.as_str()];
        let Some(binding) = self.import_binding(file, expression, &name, context, false) else {
            return false;
        };
        let scope = python_scope(binding);
        let certified = match self.certify(file, scope, &name) {
            Ok(()) if direct(binding, scope) => true,
            Ok(()) | Err(Clause::Kind) => block_local && block_import(binding, expression),
            Err(_) => false,
        };
        if writes.binding_scope_of_write(binding, &name) != Some(scope)
            || !certified
            || writes.parameter(scope, &name)
            || writes.binding_sites(scope, &name).as_slice() != [binding]
            || (scope.kind() == "module"
                && scope != local
                && writes.named_before(scope, &name, local.start_byte()) != Some(binding))
        {
            return false;
        }
        match binding.kind() {
            "import_statement" | "import_from_statement" => {
                self.import_paths(file, binding, &name).count() == 1
            }
            _ => assignment_alias(binding).is_some_and(|value| {
                self.single_import_chain(file, value, context, block_local, depth - 1)
            }),
        }
    }

    pub(in crate::framework_entries::routes) fn lifespan_formal_unwritten(
        &self,
        def: PythonMember<'a>,
        formal: Node<'a>,
    ) -> bool {
        let name = effective_name(def.file, def.node, def.file.node_text(&formal));
        let writes = &self.writes[def.file.path.as_str()];
        writes.binding_sites(def.node, &name).is_empty()
            && writes.directive(def.node, &name).is_none()
    }

    pub(in crate::framework_entries::routes) fn lifespan_formal_use(
        &self,
        def: PythonMember<'a>,
        formal: Node<'a>,
        read: Node<'a>,
    ) -> bool {
        let scope = python_scope(read);
        let name = effective_name(def.file, scope, def.file.node_text(&read));
        name == effective_name(def.file, def.node, def.file.node_text(&formal))
            && self.writes[def.file.path.as_str()].read_binding_scope(
                scope,
                &name,
                read.start_byte(),
            ) == Some(def.node)
    }
}

/// An import statement of the read's own block or of an enclosing block of it, in the same
/// scope and earlier in source order. The caller still requires it to be the scope's only
/// binding of the name, so no other binding is visible at the read.
fn block_import(binding: Node<'_>, read: Node<'_>) -> bool {
    let scope = python_scope(binding);
    matches!(binding.kind(), "import_statement" | "import_from_statement")
        && scope.kind() != "class_definition"
        && python_scope(read) == scope
        && binding.end_byte() <= read.start_byte()
        && binding.parent().is_some_and(|block| {
            std::iter::successors(read.parent(), Node::parent).any(|node| node == block)
        })
}

/// The identifier an attribute chain is read from (`uvicorn` in `uvicorn.run`).
fn chain_root(expression: Node<'_>) -> Node<'_> {
    match attribute(expression) {
        Some((object, _)) => chain_root(ungroup(object)),
        None => expression,
    }
}
