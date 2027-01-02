//! Result lists of package functions. Unread positions still count toward arity.

use super::import_index::GoCoverage;
use super::import_sites::GoStoredName;
use super::receiver_declaration::typed;
use super::receiver_index::{
    declaration_is_admissible, screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts,
    GoReceiverPrereqOrigin,
};
use super::receiver_index_visibility::unique_visible_return_owner;
use crate::ast::go::declared_local::GoCallRhs;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::go::build_profile::{
    build_profile_implies, build_profile_implies_any, GoBuildImplication,
};
use crate::resolution::go::owner_partition::{
    exact_declaration_visibility, GoOwnerReferenceMode, GoPartitionEvidence,
};
use crate::resolution::go::type_name::{GoTypeNames, GoTypePackage};
use crate::resolution::{
    dir_of, resolve_go_receiver_owner_identity, GoOwnerIdentity, ReceiverRecovery,
};
use crate::type_providers::go::GoTypeProvider;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct GoFunctionResults {
    pub(super) defining_file: String,
    /// The original single-result or `(T, error)` lookup uses this spelling.
    pub(super) legacy_first: Option<String>,
    pub(super) positions: Vec<Option<String>>,
}

pub type GoReturnTypes = BTreeMap<GoOwnerIdentity, BTreeSet<GoFunctionResults>>;

pub fn extract_go_return_types(files: &BTreeMap<String, ParsedFile>) -> GoReturnTypes {
    let mut index = GoReturnTypes::new();
    for (path, parsed) in files {
        if parsed.language != Language::Go {
            continue;
        }
        let (profile, _) =
            crate::resolution::go::build_profile::extract_go_file_profile(path, parsed);
        if profile.package_clause.trim().is_empty() {
            continue;
        }
        let root = parsed.tree.root_node();
        let mut cursor = root.walk();
        for decl in root
            .children(&mut cursor)
            .filter(|n| n.kind() == "function_declaration")
        {
            let Some(name) = decl.child_by_field_name("name") else {
                continue;
            };
            let name = parsed.node_text(&name).trim();
            if name.is_empty() {
                continue;
            }
            let (legacy_first, positions) = function_results(decl, parsed);
            index
                .entry(GoOwnerIdentity {
                    package_dir: dir_of(path).to_string(),
                    package_clause: profile.package_clause.clone(),
                    name: name.to_string(),
                })
                .or_default()
                .insert(GoFunctionResults {
                    defining_file: path.clone(),
                    legacy_first,
                    positions,
                });
        }
    }
    index
}

pub(super) fn function_results(
    decl: Node<'_>,
    parsed: &ParsedFile,
) -> (Option<String>, Vec<Option<String>>) {
    let Some(result) = decl.child_by_field_name("result") else {
        return Default::default();
    };
    if GoTypeProvider::signature_has_generic_syntax(&decl) {
        return Default::default();
    }
    let parenthesized = result.kind() == "parameter_list";
    let types = if parenthesized {
        expand_go_result_list(result)
    } else {
        vec![result]
    };
    let legacy_first = match types.as_slice() {
        [ty] if !parenthesized => Some(*ty),
        [first, second]
            if parsed
                .node_text(second)
                .trim()
                .rsplit('.')
                .next()
                .map(str::trim)
                == Some("error") =>
        {
            Some(*first)
        }
        _ => None,
    }
    .map(|ty| parsed.node_text(&ty).trim())
    .filter(|ty| !ty.is_empty() && !ty.contains('['))
    .map(str::to_string);
    let positions = if result.has_error() {
        Vec::new()
    } else {
        types.into_iter().map(|ty| named_type(ty, parsed)).collect()
    };
    (legacy_first, positions)
}

/// The type of the result at `position` of the `arity` that `decl` writes. A generic function or
/// method has none.
pub(super) fn written_result(decl: Node<'_>, slot: (usize, usize)) -> Option<Node<'_>> {
    (!GoTypeProvider::signature_has_generic_syntax(&decl)).then_some(())?;
    result_type(decl, slot)
}

/// The same, and the type can name type parameters of `decl`.
pub(super) fn result_type(decl: Node<'_>, (position, arity): (usize, usize)) -> Option<Node<'_>> {
    let result = decl.child_by_field_name("result")?;
    (!result.has_error()).then_some(())?;
    let types = result_list(result);
    (types.len() == arity).then(|| types[position])
}

/// The type of every result that the node `result` of a function type writes.
pub(super) fn result_list(result: Node<'_>) -> Vec<Node<'_>> {
    match result.kind() {
        "parameter_list" => expand_go_result_list(result),
        _ => vec![result],
    }
}

fn expand_go_result_list(list: Node<'_>) -> Vec<Node<'_>> {
    let mut out = Vec::new();
    let mut cursor = list.walk();
    for decl in list
        .named_children(&mut cursor)
        .filter(Language::is_positional_list_child)
    {
        if decl.kind() != "parameter_declaration" {
            return Vec::new();
        }
        let Some(ty) = decl.child_by_field_name("type") else {
            return Vec::new();
        };
        let mut names = decl.walk();
        let count = decl
            .children(&mut names)
            .filter(|n| n.kind() == "identifier")
            .count();
        out.extend(std::iter::repeat_n(ty, count.max(1)));
    }
    out
}

/// Keep a pointer marker for comparing signatures, but accept only a named base type.
fn named_type(ty: Node<'_>, parsed: &ParsedFile) -> Option<String> {
    let pointer = ty.kind() == "pointer_type";
    let base = if pointer {
        let mut cursor = ty.walk();
        let child = ty
            .named_children(&mut cursor)
            .find(Language::is_positional_list_child)?;
        child
    } else {
        ty
    };
    let name = match base.kind() {
        "type_identifier" => parsed.node_text(&base).to_string(),
        "qualified_type" => {
            let package = base.child_by_field_name("package")?;
            let name = base.child_by_field_name("name")?;
            format!("{}.{}", parsed.node_text(&package), parsed.node_text(&name))
        }
        _ => return None,
    };
    Some(if pointer { format!("*{name}") } else { name })
}

/// The binder supplies the byte of the original declaration, even for a reused name.
/// Read the position without scanning writes or other declarations of the same name.
pub(super) fn local_result_source(
    parsed: &ParsedFile,
    at: usize,
    var_local: bool,
) -> Option<(GoCallRhs, usize, usize)> {
    result_source_of(parsed, at, var_local, false)
}

/// The same, with only the names of a `var` counted: the commas between them are children of
/// its name field too.
pub(super) fn named_result_source(
    parsed: &ParsedFile,
    at: usize,
    var_local: bool,
) -> Option<(GoCallRhs, usize, usize)> {
    result_source_of(parsed, at, var_local, true)
}

fn result_source_of(
    parsed: &ParsedFile,
    at: usize,
    var_local: bool,
    named_only: bool,
) -> Option<(GoCallRhs, usize, usize)> {
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at)?;
    if name.kind() != "identifier" {
        return None;
    }
    let parent = name.parent()?;
    let (value, position, arity) = match parent.kind() {
        "expression_list" => {
            let decl = parent
                .parent()
                .filter(|n| n.kind() == "short_var_declaration")?;
            if decl.child_by_field_name("left") != Some(parent) {
                return None;
            }
            let mut cursor = parent.walk();
            let names = parent
                .named_children(&mut cursor)
                .filter(Language::is_positional_list_child);
            let (position, arity) = name_position(names, name)?;
            (decl.child_by_field_name("right")?, position, arity)
        }
        "var_spec" if var_local && parent.child_by_field_name("type").is_none() => {
            let mut cursor = parent.walk();
            let names = parent.children_by_field_name("name", &mut cursor);
            let (position, arity) =
                name_position(names.filter(|n| !named_only || n.is_named()), name)?;
            (parent.child_by_field_name("value")?, position, arity)
        }
        _ => return None,
    };
    Some((parsed.go_call_rhs(value)?, position, arity))
}

pub(super) fn name_position<'a>(
    names: impl Iterator<Item = Node<'a>>,
    name: Node<'a>,
) -> Option<(usize, usize)> {
    let mut position = None;
    let mut arity = 0;
    for lhs in names {
        if lhs == name {
            position = Some(arity);
        }
        arity += 1;
    }
    Some((position?, arity))
}

pub(super) fn resolve_positional_result(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    at: usize,
    var_local: bool,
    legacy_spelling: Option<&(String, ReceiverRecovery)>,
) -> Option<(GoOwnerIdentity, GoPartitionEvidence)> {
    let (rhs, position, arity) = local_result_source(ctx.parsed, at, var_local)?;
    if arity == 1
        && legacy_spelling.is_some_and(|(ty, recovery)| {
            screen_go_receiver_prerequisites(
                ctx,
                typed(ty.clone(), None, *recovery),
                GoReceiverPrereqOrigin::CallerFile,
                facts,
            )
            .0
            .recovered
            .is_some()
        })
    {
        return None;
    }
    let names = facts.names;
    let file = ctx.caller_file;
    let (callee, mode, declarations) = function_result_declarations(&rhs, file, facts)?;
    let legacy = unique_visible_return_owner(
        &callee,
        file,
        mode,
        declarations
            .iter()
            .filter_map(|decl| Some((decl.legacy_first.as_deref()?, decl.defining_file.as_str()))),
        names,
    );
    if legacy.evidence.conflict {
        return None;
    }

    select_result_position(
        ctx,
        facts,
        (position, arity),
        declarations.iter().map(|decl| {
            (
                &callee,
                mode,
                decl.defining_file.as_str(),
                decl.positions.as_slice(),
            )
        }),
        legacy.value,
    )
}

pub(super) fn function_result_declarations<'a>(
    rhs: &GoCallRhs,
    file: &str,
    facts: &GoReceiverFacts<'a>,
) -> Option<(
    GoOwnerIdentity,
    GoOwnerReferenceMode,
    &'a BTreeSet<GoFunctionResults>,
)> {
    let names = facts.names;
    if !names.callee_is_package_level(&rhs.callee, file, rhs.span) {
        return None;
    }
    let mut mode = GoOwnerReferenceMode::from_type_text(&rhs.callee);
    let mut callee = resolve_go_receiver_owner_identity(&rhs.callee, file, names)?;
    if mode == GoOwnerReferenceMode::Bare && !facts.return_types.contains_key(&callee) {
        callee = dot_imported_function(&rhs.callee, file, facts.return_types, names)?;
        mode = GoOwnerReferenceMode::Qualified;
    }
    let declarations = facts.return_types.get(&callee)?;
    Some((callee, mode, declarations))
}

pub(super) fn select_result_position<'a>(
    ctx: &GoReceiverCtx<'_>,
    facts: &GoReceiverFacts<'_>,
    (position, arity): (usize, usize),
    declarations: impl Iterator<
        Item = (
            &'a GoOwnerIdentity,
            GoOwnerReferenceMode,
            &'a str,
            &'a [Option<String>],
        ),
    >,
    legacy: Option<GoOwnerIdentity>,
) -> Option<(GoOwnerIdentity, GoPartitionEvidence)> {
    let names = facts.names;
    let file = ctx.caller_file;
    let caller_profile = names.profiles.get(file)?;
    let mut selected = None;
    let mut evidence = GoPartitionEvidence::default();
    let mut visible_profiles = Vec::new();
    for (callee, mode, defining_file, positions) in declarations {
        let (visible, exact) =
            exact_declaration_visibility(callee, file, mode, defining_file, names.profiles);
        if !visible {
            evidence.filtered_declarations += 1;
            continue;
        }
        if !exact || positions.len() != arity {
            return None;
        }
        evidence.visible_declarations += 1;
        visible_profiles.push(names.profiles.get(defining_file)?);
        if position == 0 && legacy.is_some() {
            continue;
        }
        let ty = positions[position].as_deref()?;
        let owner = resolve_go_receiver_owner_identity(ty, defining_file, names)?;
        let type_mode = GoOwnerReferenceMode::from_type_text(ty);
        if !declaration_is_admissible(&owner, defining_file, type_mode, facts).0 {
            return None;
        }
        let identity = (owner, ty.starts_with('*'));
        if selected.as_ref().is_some_and(|prior| prior != &identity) {
            return None;
        }
        selected = Some(identity);
    }
    let owner = if position == 0 {
        legacy.or_else(|| selected.map(|(owner, _)| owner))
    } else {
        selected.map(|(owner, _)| owner)
    }?;
    // The selected owner is shared by all visible signatures, so both the callee
    // set and that owner's declaration must cover every caller build.
    let type_file = facts
        .declaration_kinds
        .get(&owner)?
        .declaring_file
        .as_deref()?;
    let type_profile = names.profiles.get(type_file)?;
    if build_profile_implies_any(caller_profile, &visible_profiles) != GoBuildImplication::Proven
        || build_profile_implies(caller_profile, type_profile) != GoBuildImplication::Proven
    {
        return None;
    }
    let (admissible, screen, _) = screen_go_receiver_prerequisites(
        ctx,
        typed(
            owner.name.clone(),
            Some(owner.clone()),
            ReceiverRecovery::ReturnTyped,
        ),
        GoReceiverPrereqOrigin::CarriedOwner,
        facts,
    );
    admissible.recovered?;
    evidence.distinct_visible_values = 1;
    evidence.merge(screen);
    Some((owner, evidence))
}

/// A dot import can supply an exported bare call. Require a single indexed provider
/// in the file's dot imports, each of which must identify a readable package.
fn dot_imported_function(
    name: &str,
    file: &str,
    return_types: &GoReturnTypes,
    names: GoTypeNames<'_>,
) -> Option<GoOwnerIdentity> {
    let index = &names.import_facts.index;
    if !name.chars().next().is_some_and(char::is_uppercase)
        || index.coverage == GoCoverage::Partial
        || index.unread_go_mods > 0
        || index.lossy_paths > 0
    {
        return None;
    }
    let imports = names.import_facts.files.get(file)?;
    let mut provider = None;
    for spec in imports
        .specs
        .iter()
        .filter(|spec| spec.name == GoStoredName::Dot)
    {
        let GoTypePackage::Package { dir, clause } = names.package_for_spec(file, spec, None)
        else {
            return None;
        };
        let callee = GoOwnerIdentity {
            package_dir: dir,
            package_clause: clause,
            name: name.to_string(),
        };
        if return_types.contains_key(&callee) && provider.replace(callee).is_some() {
            return None;
        }
    }
    provider
}
