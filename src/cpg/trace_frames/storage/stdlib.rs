//! Standard-library calls with no effect on shared storage.

use crate::call_graph::go::import_index::GoLookupKind;
use crate::call_graph::go::import_sites::{GoSiteBinding, GoStoredName};
use crate::call_graph::CallSite;

use super::CodePropertyGraph;

pub(super) fn standard_call(cpg: &CodePropertyGraph, site: &CallSite) -> bool {
    let facts = &cpg.call_graph.go_import_facts;
    let Some(file) = facts.files.get(&site.caller.file) else {
        return false;
    };
    let binding = facts.site_binding(site);
    let spec = match binding {
        Some(GoSiteBinding::Alias(index)) => file.specs.get(*index),
        // A default import name follows the provider's package clause. Prove it for
        // the selected standard packages, and decline competing unread default providers.
        Some(GoSiteBinding::Default(indices)) => {
            let Some(q) = site.qualifier.as_deref() else {
                return false;
            };
            let mut matching = indices
                .iter()
                .filter_map(|i| file.specs.get(*i))
                .filter(|spec| {
                    spec.name == GoStoredName::Default && spec.path.as_deref() == Some(q)
                });
            let candidate = matching.next();
            if matching.next().is_some() {
                return false;
            }
            candidate
        }
        _ => None,
    };
    let Some(path) = spec.and_then(|spec| spec.path.as_deref()) else {
        return false;
    };
    facts.index.lookup(path).kind == GoLookupKind::None
        && matches!(
            (path, site.callee_name.as_str()),
            (
                "strings",
                "Clone"
                    | "Contains"
                    | "EqualFold"
                    | "HasPrefix"
                    | "HasSuffix"
                    | "Index"
                    | "Join"
                    | "Repeat"
                    | "Replace"
                    | "ReplaceAll"
                    | "Split"
                    | "ToLower"
                    | "ToUpper"
                    | "Trim"
                    | "TrimSpace"
                    | "TrimPrefix"
                    | "TrimSuffix"
            ) | (
                "strconv",
                "Atoi"
                    | "Itoa"
                    | "FormatBool"
                    | "FormatInt"
                    | "FormatUint"
                    | "ParseBool"
                    | "ParseFloat"
                    | "ParseInt"
                    | "ParseUint"
                    | "Quote"
                    | "Unquote"
            ) | ("errors", "New")
                | (
                    "unicode",
                    "IsDigit" | "IsLetter" | "IsSpace" | "ToLower" | "ToUpper"
                )
                | (
                    "path",
                    "Base" | "Clean" | "Dir" | "Ext" | "Join" | "Match" | "Split"
                )
        )
}
