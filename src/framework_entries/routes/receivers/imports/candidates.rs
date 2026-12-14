use super::super::refusals::Subjects;
use super::{super::certificate::Clause, *};
use std::collections::{BTreeSet, VecDeque};

impl<'a> PythonBindings<'a> {
    pub(in crate::framework_entries::routes::receivers) fn refused_factory(
        &self,
        file: &'a ParsedFile,
        call: Node<'a>,
        context: &SetupContext<'a>,
    ) -> bool {
        if call.kind() != "call" || call.has_error() || !arguments(call).nodes().is_empty() {
            return false;
        }
        let Some(callee) = call.child_by_field_name("function") else {
            return false;
        };
        let Some(path) = self.trace_import_root(file, callee, context, 24, true) else {
            return false;
        };
        let proof = self.prove_import(file, &path, 24);
        let reason = proof.reason;
        if proof.selection().is_some() {
            return false;
        }
        // A refused import can retain a registration only if a candidate has
        // the supported factory shape. The candidate cannot prove its receiver.
        let recognized = self
            .possible_imported_values(file, callee, context, false)
            .into_iter()
            .any(|value| match value {
                PythonValue::Definition(member) => self
                    .factory_at_call(file, call, member, context, 23)
                    .is_some(),
                _ => false,
            });
        if let (true, Some(reason)) = (recognized, reason) {
            self.record_import_refusal(file, call, reason, self.subjects_of(&path));
        }
        recognized
    }

    /// A receiver built by a native constructor whose import the certificate refuses
    /// stays a candidate (never proven); the refused import is reported once, keyed to the
    /// allocation call. An import under `if TYPE_CHECKING` is never bound at run time.
    pub(in crate::framework_entries::routes::receivers) fn refused_constructor(
        &self,
        file: &'a ParsedFile,
        callee: Node<'a>,
        call: Node<'a>,
        context: &SetupContext<'a>,
    ) -> bool {
        let Some(path) = self.trace_import_root(file, callee, context, 24, true) else {
            return false;
        };
        // Refusal tracing can intentionally look past competing writes to an import.
        // A direct local definition reaching the call has its own constructor provenance.
        if self.fastapi
            && self.read_root(file, callee).is_some_and(|(root, name)| {
                self.import_binding(file, root, &name, context, false)
                    .is_some_and(|binding| {
                        matches!(binding.kind(), "class_definition" | "function_definition")
                            && direct(binding, python_scope(binding))
                    })
            })
        {
            return false;
        }
        let mut ancestor = path.statement.parent();
        while let Some(node) = ancestor {
            let guard = node.kind() == "if_statement"
                && node
                    .child_by_field_name("condition")
                    .is_some_and(|condition| {
                        matches!(
                            file.node_text(&condition).trim(),
                            "TYPE_CHECKING" | "typing.TYPE_CHECKING"
                        )
                    })
                && node.child_by_field_name("consequence").is_some_and(|arm| {
                    arm.start_byte() <= path.statement.start_byte()
                        && path.statement.end_byte() <= arm.end_byte()
                });
            if guard || (self.fastapi && node.kind() == "if_statement") {
                return false;
            }
            ancestor = node.parent();
        }
        let proof = self.prove_import(file, &path, 24);
        let native = matches!(
            proof.target,
            Some(Selection::Constructor(
                PythonKind::FlaskApp | PythonKind::Blueprint | PythonKind::FastApiApp
            ))
        );
        let Some(reason) = proof.reason.filter(|_| native) else {
            return false;
        };
        // The diagnostic sits at the imported name, not at the use of `module.Name`.
        let mut root = ungroup(callee);
        while let Some((object, _)) = attribute(root) {
            root = ungroup(object);
        }
        let span = self
            .trace_import_root(file, root, context, 24, true)
            .map_or(path.span, |root| root.span);
        let subjects = Subjects::from([(file.path.clone(), call.id())]);
        self.candidates.borrow_mut().extend(subjects.clone());
        self.record_import_refusal(file, span, reason, subjects);
        true
    }

    pub(in crate::framework_entries::routes::receivers) fn subjects_of(
        &self,
        path: &ImportPath<'a>,
    ) -> Subjects {
        let members = self.possible_members(path);
        let id =
            |(member, _): &(PythonMember<'a>, String)| (member.file.path.clone(), member.node.id());
        members.iter().map(id).collect()
    }
    pub(in crate::framework_entries::routes::receivers) fn subjects_at(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        context: &SetupContext<'a>,
    ) -> Subjects {
        let root = self.trace_import_root(file, expression, context, 24, true);
        let paths = root
            .into_iter()
            .chain(self.import_candidates(file, expression, context));
        paths.flat_map(|path| self.subjects_of(&path)).collect()
    }
    /// Subjects handed to an opaque callee: its receiver and every argument value.
    pub(in crate::framework_entries::routes::receivers) fn handed_over(
        &self,
        file: &'a ParsedFile,
        call: Node<'a>,
        context: &SetupContext<'a>,
    ) -> Subjects {
        let receiver = call.child_by_field_name("function").and_then(attribute);
        let values = children(call.child_by_field_name("arguments").unwrap_or(call))
            .into_iter()
            .map(|arg| arg.child_by_field_name("value").unwrap_or(arg));
        let nodes = receiver.map(|(object, _)| object).into_iter().chain(values);
        nodes
            .flat_map(|node| self.subjects_at(file, node, context))
            .collect()
    }
    pub(crate) fn fastapi_route_object(&self, file: &'a ParsedFile, callee: Node<'a>) -> bool {
        self.fastapi
            && self
                .trace_import(file, callee, &SetupContext::default(), 24)
                .is_some_and(|path| {
                    matches!(
                        self.prove_import(file, &path, 24).selection(),
                        Some(Selection::RouteObject)
                    )
                })
    }

    /// Note that a candidate registration or mount uses what `expression` names.
    pub(crate) fn note_candidate(
        &self,
        file: &'a ParsedFile,
        expr: Node<'a>,
        cx: &SetupContext<'a>,
    ) {
        if self.fastapi {
            if let Some(path) = self.trace_import_root(file, expr, cx, 24, true) {
                self.candidates
                    .borrow_mut()
                    .insert((file.path.clone(), path.span.id()));
            }
            return;
        }
        let mut subjects = self.subjects_at(file, expr, cx);
        let call = ungroup(expr);
        if call.kind() == "call" {
            if let Some(callee) = call.child_by_field_name("function") {
                subjects.extend(self.subjects_at(file, callee, cx));
            }
            subjects.extend(self.handed_over(file, call, cx));
        }
        self.candidates.borrow_mut().extend(subjects);
    }

    pub(in crate::framework_entries::routes::receivers) fn possible_imported_values(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        context: &SetupContext<'a>,
        keep_routers: bool,
    ) -> Vec<PythonValue<'a>> {
        let mut pending: VecDeque<_> = self
            .trace_import_root(file, expression, context, 24, true)
            .into_iter()
            .flat_map(|path| self.possible_members(&path))
            .collect();
        for path in self.import_candidates(file, expression, context) {
            pending.extend(self.possible_members(&path));
        }
        let mut seen = BTreeSet::new();
        let mut values = Vec::new();
        while let Some((member, name)) = pending.pop_front() {
            if !seen.insert((member.file.path.as_str(), member.node.id(), name.clone())) {
                continue;
            }
            match member.node.kind() {
                "function_definition" => values.push(PythonValue::Definition(member)),
                "import_statement" | "import_from_statement" => {
                    for path in self.import_paths(member.file, member.node, &name) {
                        pending.extend(self.possible_members(&path));
                    }
                }
                "assignment" => {
                    if let Some(path) = assignment_alias(member.node)
                        .and_then(|rhs| self.trace_import(member.file, rhs, context, 24))
                    {
                        pending.extend(self.possible_members(&path));
                    }
                    match self.bound(member, &name, context, 23) {
                        value @ PythonValue::Definition(_) => values.push(value),
                        value @ PythonValue::Router(_) if keep_routers => values.push(value),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        values
    }

    /// The clause that refuses the root name of `expression`, if the certificate does.
    fn root_clause(&self, file: &'a ParsedFile, expression: Node<'a>) -> Option<Clause> {
        let (root, key) = self.read_root(file, expression)?;
        let local = python_scope(root);
        let scope =
            self.writes[file.path.as_str()].read_binding_scope(local, &key, root.start_byte())?;
        self.certify(file, scope, &key).err()
    }

    /// True when the root name of `expression` is not one static binding (the certificate
    /// refuses it): its other binding occurrences can supply other targets.
    pub(in crate::framework_entries::routes::receivers) fn uncertified_root(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
    ) -> bool {
        self.root_clause(file, expression).is_some()
    }

    fn read_root(&self, file: &ParsedFile, expression: Node<'a>) -> Option<(Node<'a>, String)> {
        let mut root = ungroup(expression);
        while let Some((object, _)) = attribute(root) {
            root = ungroup(object);
        }
        (root.kind() == "identifier").then(|| {
            let key = effective_name(file, python_scope(root), file.node_text(&root));
            (root, key.into_owned())
        })
    }

    // Every import or alias occurrence of the name read, in the scope it resolves to,
    // wherever it sits or runs: a loop back edge or a second call runs a later write before
    // the read, so position is no filter. Used when the certificate refuses the name.
    fn import_candidates(
        &self,
        file: &'a ParsedFile,
        expression: Node<'a>,
        context: &SetupContext<'a>,
    ) -> Vec<ImportPath<'a>> {
        let mut root = ungroup(expression);
        let mut suffix = Vec::new();
        while let Some((object, field)) = attribute(root) {
            suffix.push(Step {
                name: normalized(file.node_text(&field)).into_owned(),
                read: Some(root),
            });
            root = ungroup(object);
        }
        let Some((root, name)) = self.read_root(file, root) else {
            return Vec::new();
        };
        let writes = &self.writes[file.path.as_str()];
        let mut paths = Vec::new();
        let mut seen = BTreeSet::new();
        for write in writes.occurrences(python_scope(root), &name, root.start_byte()) {
            if !seen.insert(write.id()) {
                continue;
            }
            let aliases = assignment_alias(write)
                .and_then(|rhs| self.trace_import_root(file, rhs, context, 24, true));
            for mut path in self.import_paths(file, write, &name).chain(aliases) {
                path.steps.extend(suffix.iter().rev().cloned());
                paths.push(path);
            }
        }
        paths
    }

    // Keep candidate definitions and allocations for metadata checks even through a
    // refused hop or a re-export.
    pub(super) fn possible_members(
        &self,
        path: &ImportPath<'a>,
    ) -> Vec<(PythonMember<'a>, String)> {
        let mut modules = BTreeSet::from([path.module.clone()]);
        let mut members = Vec::new();
        for (index, step) in path.steps.iter().enumerate() {
            let terminal = index + 1 == path.steps.len();
            let mut children = BTreeSet::new();
            for module in modules {
                let child = format!("{module}.{}", step.name);
                if !terminal && self.source_module(Some(path.origin), &child) {
                    children.insert(child.clone());
                }
                if let Some(owner) = self.module_file(Some(path.origin), &module) {
                    for member in self.possible_writes(owner, &step.name) {
                        if terminal {
                            members.push((member, step.name.clone()));
                        } else if let Some(proof) = self.initializer_module(
                            member.file,
                            member.node,
                            &step.name,
                            &child,
                            24,
                        ) {
                            if let Some(Selection::Module(module)) = proof.target {
                                children.insert(module);
                            }
                        }
                    }
                }
            }
            modules = children;
        }
        members
    }

    fn possible_writes(&self, owner: &'a ParsedFile, name: &str) -> Vec<PythonMember<'a>> {
        let mut pending = vec![owner];
        let mut seen = BTreeSet::new();
        let mut members = Vec::new();
        while let Some(file) = pending.pop() {
            if !seen.insert(file.path.as_str()) {
                continue;
            }
            let writes = &self.writes[file.path.as_str()];
            members.extend(
                writes
                    .module_sites(name)
                    .iter()
                    .map(|&node| PythonMember { file, node }),
            );
            for &star in writes.wildcard(file.tree.root_node()) {
                if let Some(source) = self.star_source(file, star) {
                    if self.star_could_supply(file, star, name, &mut vec![file.path.as_str()], true)
                    {
                        pending.push(source);
                    }
                }
            }
        }
        members
    }
}
