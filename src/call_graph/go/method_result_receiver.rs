//! Declaration proofs for the value that starts a method-result chain.

use super::import_index::{base_of, go_reads, GoLookupKind};
use super::import_sites::GoStoredName;
use super::receiver_declaration::typed;
use super::receiver_index::{
    declaration_is_admissible, screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts,
    GoReceiverPrereqOrigin,
};
use super::receiver_index_visibility::{
    resolve_go_struct_field_owner, unique_visible_package_var_type,
};
use crate::resolution::go::build_profile::{
    build_profile_implies, build_profile_implies_any, go_same_package_visible, GoBuildImplication,
};
use crate::resolution::{dir_of, GoOwnerIdentity, ReceiverRecovery};
use tree_sitter::Node;

pub(super) fn written_owner(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    at: usize,
    var_local: bool,
) -> Option<GoOwnerIdentity> {
    let declared = ctx.parsed.go_declared_local(at);
    // A literal carries a type. A constructor spelling needs its signature,
    // and a type-switch clause is only used for the direct call.
    if declared.call.is_some() || declared.clause {
        return None;
    }
    let (ty, recovery) = declared.written?;
    if recovery == ReceiverRecovery::VarDecl && !var_local {
        return None;
    }
    let declaration = GoReceiverCtx {
        fn_node: declaration_root(ctx.parsed.tree.root_node(), at)?,
        call_start_byte: at,
        ..*ctx
    };
    let origin = if declared.assertion {
        GoReceiverPrereqOrigin::AssertionDeclaration(at)
    } else {
        GoReceiverPrereqOrigin::CallerFile
    };
    screen_go_receiver_prerequisites(&declaration, typed(ty, None, recovery), origin, facts)
        .0
        .recovered?
        .owner_identity
}

/// The outermost callable containing the declaration. Its type parameters
/// enclose literals, and the local-type check filters its walk by the byte
/// of the declaration and the blocks that contain it.
pub(super) fn declaration_root(root: Node<'_>, at: usize) -> Option<Node<'_>> {
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if matches!(
            node.kind(),
            "function_declaration" | "method_declaration" | "func_literal"
        ) {
            return Some(node);
        }
        cursor.goto_first_child_for_byte(at)?;
    }
}

pub(super) fn package_var_owner(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    var_local: bool,
) -> Option<GoOwnerIdentity> {
    if !var_local {
        return None;
    }
    let file = ctx.caller_file;
    let entries = facts
        .package_vars
        .get(&(dir_of(file).to_owned(), ctx.qualifier.to_owned()))?;
    let caller = facts.names.profiles.get(file)?;
    if !complete_package(facts, file)
        || entries
            .iter()
            .any(|entry| !go_reads(base_of(&entry.defining_file)))
        || import_may_bind(facts, file, ctx.qualifier)
    {
        return None;
    }
    let resolved = unique_visible_package_var_type(file, entries, facts.names)
        .value
        .filter(|resolved| resolved.usable_for_receiver(facts))?;
    let profiles: Vec<_> = entries
        .iter()
        .filter_map(|entry| facts.names.profiles.get(&entry.defining_file))
        .filter(|profile| go_same_package_visible(caller, profile))
        .collect();
    // The explicit declarations must cover the caller. Inferred alternatives
    // are absent from the old index and cannot fill a gap in that proof.
    (build_profile_implies_any(caller, &profiles) == GoBuildImplication::Proven)
        .then_some(resolved.owner)
}

/// Whether an import of `file` may be what `name` denotes in a package that declares `name`.
///
/// Go rejects a package that both declares a name and imports under it. So a plain import from
/// outside the repository, whose package name is not known, cannot be the receiver, when the
/// package is read completely, `name` is no local and its declarations cover every build of
/// the caller: `package_var_owner` answers only then. An import whose name is known, a dot
/// import, `import "C"` for `C` and import facts that were not read still refuse, as does an
/// import that may lead into the repository.
fn import_may_bind(facts: &GoReceiverFacts<'_>, file: &str, name: &str) -> bool {
    let index = &facts.names.import_facts.index;
    let Some(imports) = facts.names.import_facts.files.get(file) else {
        return true;
    };
    let defaults = imports.defaults(index, file);
    !defaults.binders(name).is_empty()
        || !defaults.plain
        || defaults.incomplete
        || defaults.damaged_for(name)
        || imports.specs.iter().any(|spec| match &spec.name {
            GoStoredName::Alias(alias) => alias == name,
            GoStoredName::Dot => true,
            GoStoredName::Default if spec.is_pseudo_c() => name == "C",
            GoStoredName::Default => spec.path.as_deref().is_none_or(|path| {
                let lookup = index.lookup(path);
                match lookup.kind {
                    // The clauses read there are among the `binders`.
                    GoLookupKind::Identity => {
                        lookup.dirs.iter().any(|dir| !index.directory_is_read(dir))
                    }
                    // From outside the repository, but for a `replace` into it.
                    GoLookupKind::None => facts.names.replaced(path),
                    // A directory without an import path may be the one.
                    GoLookupKind::Named => true,
                }
            }),
            _ => false,
        })
}

pub(super) fn field_owner(
    facts: &GoReceiverFacts<'_>,
    caller: &str,
    owner: &GoOwnerIdentity,
    name: &str,
    method_receiver: bool,
) -> Option<GoOwnerIdentity> {
    if !covered_owner(facts, caller, owner) {
        return None;
    }
    let mode = facts
        .satisfiers
        .graph()
        .go_owner_reference_mode(owner, caller);
    let field = resolve_go_struct_field_owner(
        owner,
        caller,
        mode,
        name,
        facts.field_types.get(owner)?,
        facts.names,
    )
    .value?;
    // The method receiver's declared-field route also admits embedded
    // interfaces. The general field route uses structural targets for
    // embedded pointers and qualified types.
    if method_receiver {
        return Some(field.owner);
    }
    let target = facts.field_targets.get(&(owner.clone(), name.to_owned()));
    let requires_target = field.embedded
        && (field.raw_type.trim_start().starts_with('*') || field.raw_type.contains('.'));
    if (requires_target && target.is_none())
        || target.is_some_and(|target| target.owner != field.owner)
    {
        return None;
    }
    Some(field.owner)
}

pub(super) fn covered_owner(
    facts: &GoReceiverFacts<'_>,
    caller: &str,
    owner: &GoOwnerIdentity,
) -> bool {
    let Some(file) = facts
        .declaration_kinds
        .get(owner)
        .and_then(|entry| entry.declaring_file.as_deref())
    else {
        return false;
    };
    let mode = facts
        .satisfiers
        .graph()
        .go_owner_reference_mode(owner, caller);
    declaration_is_admissible(owner, caller, mode, facts).0
        && complete_package(facts, file)
        && files_cover_caller(facts, caller, file)
}

fn files_cover_caller(facts: &GoReceiverFacts<'_>, caller: &str, supplier: &str) -> bool {
    facts
        .names
        .profiles
        .get(caller)
        .zip(facts.names.profiles.get(supplier))
        .is_some_and(|(caller, supplier)| {
            build_profile_implies(caller, supplier) == GoBuildImplication::Proven
        })
}

pub(super) fn complete_package(facts: &GoReceiverFacts<'_>, file: &str) -> bool {
    let index = &facts.names.import_facts.index;
    go_reads(base_of(file))
        && index.directory_is_read(dir_of(file))
        && !index.package_incomplete_for(file)
        && index
            .package_files(file)
            .all(|entry| entry.outside.is_none() && !entry.parse_error)
}
