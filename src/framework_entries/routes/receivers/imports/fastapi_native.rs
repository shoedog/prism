use super::super::{certificate::Clause, writes::write_targets};
use super::main_guard::{main_guard_idiom, module_wildcard, Arguments};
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
    // With `block_local`, the import may also be one of the main-guard idiom (`main_guard`).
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
        // A direct module or function-body import keeps `certify_import` unchanged.
        let guarded = (block_local && !direct(path.statement, python_scope(path.statement)))
            .then(|| main_guard_idiom(file, path.statement, chain_root(ungroup(expression))));
        if let Some(arguments) = guarded {
            if !arguments.is_some_and(|arguments| self.handoff_arguments_proved(file, &arguments)) {
                return false;
            }
            // `certify_import` without clause (b): the import need not be a direct statement.
            // The module certificate does not see a wildcard from an external module or a
            // write of the selected member, so the idiom refuses both itself.
            let scope =
                self.writes[file.path.as_str()].binding_scope_of_write(path.statement, &path.key);
            if path.private
                || !scope.is_some_and(|scope| {
                    matches!(
                        self.certify(file, scope, &path.key),
                        Ok(()) | Err(Clause::Kind)
                    )
                })
                || module_wildcard(&self.nodes[file.path.as_str()])
                || self.member_chain_written(file, expression)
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

    /// The census half of the main-guard handoff's closed argument shapes: each environment
    /// read's `os.getenv` or `os.environ` is that member of the standard `os` module, by the
    /// terminal proof (one direct `import os` that nothing rebinds, no in-repo `os` module),
    /// with no write of its member chain in the file, and each `int`, `str` or `float` wrapper
    /// has no module binding (the idiom refuses a `global` naming it and a wildcard import).
    fn handoff_arguments_proved(&self, file: &'a ParsedFile, arguments: &Arguments<'a>) -> bool {
        let root = file.tree.root_node();
        let writes = &self.writes[file.path.as_str()];
        arguments.environment.iter().all(|&(member, name, chain)| {
            self.native_terminal(file, member, false, |module, terminal| {
                (module, terminal) == ("os", name)
            }) && !self.member_chain_written(file, chain)
        }) && arguments.wrappers.iter().all(|wrapper| {
            let key = self.effective_key(file, root, file.node_text(wrapper));
            writes.binding_sites(root, &key).is_empty()
        })
    }

    /// A write or deletion anywhere in the file whose target is the callee's member chain or
    /// a prefix of it with the same root spelling (`uvicorn.run = f`, `del uvicorn.run`,
    /// `for uvicorn.run in ..`, `starlette.testclient = m`), whatever binding the root
    /// resolves to there. A write through another holder of the module is out of model.
    fn member_chain_written(&self, file: &'a ParsedFile, callee: Node<'a>) -> bool {
        let Some((root, steps)) = member_chain(file, callee) else {
            return true;
        };
        !steps.is_empty()
            && self.nodes[file.path.as_str()].iter().any(|&node| {
                write_targets(node).into_iter().any(|target| {
                    member_chain(file, target).is_some_and(|(written, members)| {
                        written == root && !members.is_empty() && steps.starts_with(&members)
                    })
                })
            })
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
            Ok(()) | Err(Clause::Kind) => {
                block_local && main_guard_idiom(file, binding, expression).is_some()
            }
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

/// An attribute chain as its root spelling and member names (`uvicorn`, [`run`]), or `None`
/// when it is not rooted at an identifier.
fn member_chain(file: &ParsedFile, expression: Node<'_>) -> Option<(String, Vec<String>)> {
    let expression = ungroup(expression);
    if let Some((object, name)) = attribute(expression) {
        let (root, mut steps) = member_chain(file, object)?;
        steps.push(normalized(file.node_text(&name)).into_owned());
        return Some((root, steps));
    }
    (expression.kind() == "identifier").then(|| {
        (
            normalized(file.node_text(&expression)).into_owned(),
            Vec::new(),
        )
    })
}

/// The identifier an attribute chain is read from (`uvicorn` in `uvicorn.run`).
fn chain_root(expression: Node<'_>) -> Node<'_> {
    match attribute(expression) {
        Some((object, _)) => chain_root(ungroup(object)),
        None => expression,
    }
}
