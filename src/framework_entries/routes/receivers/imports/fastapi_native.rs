use super::super::{certificate::Clause, writes::write_targets};
use super::binding_constructs::unclassified_binding;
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
        // A direct module or function-body import keeps `certify_import` unchanged.
        let block_import = block_local
            && !direct(path.statement, python_scope(path.statement))
            && block_import(path.statement, chain_root(ungroup(expression)));
        if block_import {
            // `certify_import` without clause (b): the import need not be a direct statement.
            // The module certificate does not see a wildcard from an external module or a
            // write of the selected member, so this relaxation refuses both itself.
            let scope =
                self.writes[file.path.as_str()].binding_scope_of_write(path.statement, &path.key);
            if path.private
                || !scope.is_some_and(|scope| {
                    matches!(
                        self.certify(file, scope, &path.key),
                        Ok(()) | Err(Clause::Kind)
                    )
                })
                || self.later_wildcard(file, path.statement)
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

    /// A wildcard import of the import's scope after it, from any source (an external or
    /// unresolved module is never indexed): on some route it can rebind the read name before
    /// the call, a loop included. A wildcard before the import is displaced by it, since the
    /// import's block encloses the call. (Outside a module a wildcard is a Python 3 error.)
    fn later_wildcard(&self, file: &'a ParsedFile, import: Node<'a>) -> bool {
        self.writes[file.path.as_str()]
            .wildcard(python_scope(import))
            .iter()
            .any(|star| star.start_byte() >= import.end_byte())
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
                block_local
                    && block_import(binding, expression)
                    && !unclassified_binding(
                        file,
                        &self.nodes[file.path.as_str()],
                        &normalized(file.node_text(&expression)),
                    )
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

/// An import statement of the read's own block or of an enclosing block of it, in the same
/// scope and earlier in source order. The caller still requires it to be the scope's only
/// binding of the name, so no other binding is visible at the read, and every binding
/// construct of the name in the file to be one the write scan classifies (`binding_constructs`).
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
