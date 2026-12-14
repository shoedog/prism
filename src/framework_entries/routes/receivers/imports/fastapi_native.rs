use super::*;

impl<'a> PythonBindings<'a> {
    pub(in crate::framework_entries::routes) fn fastapi_app_terminal(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
    ) -> bool {
        self.native_terminal(file, expression, |module, member| {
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
        self.native_terminal(file, expression, |module, member| {
            (module, member) == ("contextlib", "asynccontextmanager")
        })
    }

    // These terminals never enter the regular import resolver or replay's import schedule.
    fn native_terminal(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        allowed: impl FnOnce(&str, &str) -> bool,
    ) -> bool {
        let context = SetupContext::default();
        if !self.single_import_chain(file, expression, &context, 24) {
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
        let mut proof = Proof::default();
        self.certify_import(file, &path, &mut proof);
        if proof.reason.is_some() {
            return false;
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
        depth: usize,
    ) -> bool {
        if depth == 0 {
            return false;
        }
        let expression = ungroup(expression);
        if let Some((object, _)) = attribute(expression) {
            return self.single_import_chain(file, object, context, depth - 1);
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
        if writes.binding_scope_of_write(binding, &name) != Some(scope)
            || !direct(binding, scope)
            || self.certify(file, scope, &name).is_err()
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
            _ => assignment_alias(binding)
                .is_some_and(|value| self.single_import_chain(file, value, context, depth - 1)),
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
