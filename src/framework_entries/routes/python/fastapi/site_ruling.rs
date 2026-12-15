//! The native per-site option ruling of a FastAPI registration, evaluated outside the replay
//! (lane 6 port, S1b; Refs #845). The replay rules a registration's options only for a local
//! proven router and keeps no record of the outcome on the fact (`Replay::visit`, `snapshots.rs`),
//! so a site whose options the native rule refuses still lists with a proven receiver, a resolved
//! callback and no diagnostic at the site (`@r.get("/x", mystery=1)`). This seam asks the same
//! question the replay asks, per site and for every site: the family is not `legacy` and
//! `options(.., family_keys(family))` holds. A refused site carries the keyword that refuses it.
//! Read only by the request-reads producer, which flags a row with it and does not veto it.
use super::{
    arguments, children, literal_string, normalized, registration_call, site, sites,
    snapshots::{family_keys, ignorable_value, options},
    ungroup,
};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{receivers::PythonBindings, Site};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// The ruling of every registration call site of `bindings`: `None` when the native rule admits
/// the site's options, else the keyword (normalized) that refuses them, or a parenthesized cause
/// that is no keyword: `(legacy)` for a legacy-family route, `(arguments)` for arguments the
/// family's places do not accept (a third positional, a repeated keyword, `self=`, a parse
/// error), `(unpacked)` for `*args`/`**kwargs`, `(keyword)` for a keyword argument without a name
/// or value and `(unattributed)` if no cause is found. A site that is no registration call is
/// absent. `bindings` is the listing's own index (`index_fastapi` with no entry selector).
pub(in crate::framework_entries::routes) fn site_rulings<'a>(
    bindings: &PythonBindings<'a>,
) -> BTreeMap<Site, Option<String>> {
    let mut rulings = BTreeMap::new();
    for &file in bindings.files.values() {
        for (origin, _) in sites(bindings, file) {
            let decorated = origin.kind() == "decorator";
            let call = match decorated {
                true => origin.named_child(0),
                false => Some(origin),
            };
            let ruling = call.and_then(|call| {
                let (_, family, _) = registration_call(file, call, decorated)?;
                let keys = family_keys(family);
                Some(if family == "legacy" {
                    Some("(legacy)".to_owned())
                } else if options(bindings, file, call, &PLACES, keys) {
                    None
                } else {
                    Some(refusing(bindings, file, call, keys))
                })
            });
            if let Some(ruling) = ruling {
                rulings.insert(site(file, origin), ruling);
            }
        }
    }
    rulings
}

/// The positional places the replay passes for every registration family.
const PLACES: [&str; 3] = ["path", "endpoint", "name"];

/// The first cause, in `options`' own order, of a site `options` refuses. The verdict is always
/// `options`'; this only names it (`a_refused_site_always_names_its_cause` pins the agreement).
fn refusing<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    call: Node<'a>,
    (handled, ignorable): (&[&str], &[&str]),
) -> String {
    let args = arguments(call);
    if !args.accepts(file, &PLACES, true) {
        return "(arguments)".to_owned();
    }
    if args.unpacked() {
        return "(unpacked)".to_owned();
    }
    let keywords = (args.nodes().into_iter()).skip_while(|node| node.kind() != "keyword_argument");
    for node in keywords {
        let name = node.child_by_field_name("name");
        let value = node.child_by_field_name("value").map(ungroup);
        let (Some(name), Some(value)) = (name, value) else {
            return "(keyword)".to_owned();
        };
        let key = normalized(file.node_text(&name));
        let admitted = if !handled.contains(&key.as_ref()) {
            ignorable.contains(&key.as_ref()) && ignorable_value(bindings, file, &key, value)
        } else {
            match key.as_ref() {
                "tags" => {
                    value.kind() == "list"
                        && (children(value).into_iter())
                            .all(|item| literal_string(file, item).is_some())
                }
                "name" | "operation_id" => {
                    value.kind() == "none" || literal_string(file, value).is_some()
                }
                _ => true,
            }
        };
        if !admitted {
            return key.into_owned();
        }
    }
    "(unattributed)".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework_entries::routes::receivers::index_fastapi;
    use crate::languages::Language;

    fn ruled(source: &str) -> Vec<(String, Option<String>)> {
        let parsed = ParsedFile::parse("x.py", source, Language::Python).unwrap();
        let files = BTreeMap::from([("x.py".to_owned(), parsed)]);
        let file = &files["x.py"];
        let bindings = index_fastapi(&files, [], None);
        let rulings = site_rulings(&bindings);
        sites(&bindings, file)
            .map(|(origin, _)| {
                let site = site(file, origin);
                let text = file.source[site.start_byte..site.end_byte].to_owned();
                (text, rulings.get(&site).cloned().flatten())
            })
            .collect()
    }

    fn refused(keyword: &str) -> Option<String> {
        Some(keyword.to_owned())
    }

    const HEAD: &str = "from fastapi import APIRouter\nr = APIRouter()\n";
    const DEF: &str = "def f(q: str):\n    return q\n";

    #[test]
    fn an_unknown_registration_keyword_is_refused() {
        let source = format!("{HEAD}@r.get(\"/p\", mystery=1)\n{DEF}");
        assert_eq!(
            ruled(&source),
            [("@r.get(\"/p\", mystery=1)".into(), refused("mystery"))]
        );
    }

    #[test]
    fn an_inert_name_under_tags_is_admitted() {
        let source = format!("{HEAD}TAG_LIST = [\"x\"]\n@r.get(\"/p\", tags=TAG_LIST)\n{DEF}");
        assert_eq!(
            ruled(&source),
            [("@r.get(\"/p\", tags=TAG_LIST)".into(), None)]
        );
    }

    #[test]
    fn docs_url_is_no_registration_keyword() {
        let source = format!("{HEAD}@r.get(\"/p\", docs_url=\"/{{item:bogus}}\")\n{DEF}");
        assert_eq!(
            ruled(&source),
            [(
                "@r.get(\"/p\", docs_url=\"/{item:bogus}\")".into(),
                refused("docs_url")
            )]
        );
    }

    #[test]
    fn plain_verbs_and_install_calls_are_admitted_and_legacy_routes_refused() {
        let source = format!(
            "{HEAD}@r.get(\"/a\")\n@r.post(\"/b\", status_code=201)\n{DEF}\
             r.add_api_route(\"/c\", f)\n@r.route(\"/d\")\ndef g():\n    return 1\n"
        );
        assert_eq!(
            ruled(&source),
            [
                ("@r.post(\"/b\", status_code=201)".into(), None),
                ("@r.get(\"/a\")".into(), None),
                ("r.add_api_route(\"/c\", f)".into(), None),
                ("@r.route(\"/d\")".into(), refused("(legacy)")),
            ]
        );
    }

    /// The replay passes the places `path`, `endpoint` and `name` to every family, so a second
    /// positional argument passes the ruling; the fact reports it as `unsupported_registration`.
    #[test]
    fn unpacked_keywords_are_refused_and_positional_places_are_the_replays() {
        let source = format!(
            "{HEAD}extra = {{}}\n@r.get(\"/p\", **extra)\n{DEF}@r.get(\"/a\", \"/b\")\ndef g():\n    return 1\n"
        );
        assert_eq!(
            ruled(&source),
            [
                ("@r.get(\"/p\", **extra)".into(), refused("(unpacked)")),
                ("@r.get(\"/a\", \"/b\")".into(), None),
            ]
        );
    }

    /// The common idiom behind 924 of the 929 ruled rows on the 50 pairs: a `Depends` whose
    /// argument is itself a call is not inert, so `dependencies` refuses; an inert one admits.
    #[test]
    fn a_dependency_on_a_call_result_is_refused_by_its_keyword() {
        let source = format!(
            "from fastapi import APIRouter, Depends\nr = APIRouter()\n\
             @r.get(\"/a\", dependencies=[Depends(require(\"x\"))])\n{DEF}\
             @r.get(\"/b\", dependencies=[Depends(check)])\ndef g():\n    return 1\n"
        );
        assert_eq!(
            ruled(&source),
            [
                (
                    "@r.get(\"/a\", dependencies=[Depends(require(\"x\"))])".into(),
                    refused("dependencies")
                ),
                ("@r.get(\"/b\", dependencies=[Depends(check)])".into(), None),
            ]
        );
    }

    /// The first refusing keyword names the site, in source order, after the argument checks;
    /// a handled keyword with an unproved value names itself; a repeated keyword is an argument
    /// error before any keyword is read.
    #[test]
    fn the_first_cause_names_the_site() {
        let source = format!(
            "{HEAD}@r.get(\"/a\", tags=[\"x\"], zeta=1, alpha=2)\n{DEF}\
             @r.get(\"/b\", name=compute())\ndef g():\n    return 1\n\
             @r.get(\"/c\", mystery=1, mystery=2)\ndef h():\n    return 1\n\
             @r.websocket(\"/d\", tags=[\"x\"])\ndef k():\n    return 1\n"
        );
        assert_eq!(
            ruled(&source),
            [
                (
                    "@r.get(\"/a\", tags=[\"x\"], zeta=1, alpha=2)".into(),
                    refused("zeta")
                ),
                ("@r.get(\"/b\", name=compute())".into(), refused("name")),
                (
                    "@r.get(\"/c\", mystery=1, mystery=2)".into(),
                    refused("(arguments)")
                ),
                ("@r.websocket(\"/d\", tags=[\"x\"])".into(), refused("tags")),
            ]
        );
    }

    /// `refusing` only names `options`' verdict: on every site of a mixed source, a refused site
    /// names a cause found in its arguments, never `(unattributed)`.
    #[test]
    fn a_refused_site_always_names_its_cause() {
        let source = format!(
            "from fastapi import APIRouter, Depends\nr = APIRouter()\nTAG_LIST = [\"x\"]\n\
             @r.get(\"/a\", tags=TAG_LIST, mystery=1)\n@r.post(\"/b\", tags=[x()])\n\
             @r.put(\"/c\", response_model=list[int], openapi_extra={{\"a\": {{\"b\": f()}}}})\n\
             @r.patch(\"/d\", dependencies=[Depends(f, scope=\"function\")], operation_id=None)\n\
             @r.api_route(\"/e\", methods=[\"GET\"], include_in_schema=False)\n{DEF}\
             r.add_api_route(\"/f\", f, responses={{200: {{\"x\": 1}}}}, form_limits=3)\n"
        );
        let rows = ruled(&source);
        assert_eq!(rows.len(), 6);
        assert!(rows
            .iter()
            .all(|(_, r)| r.as_deref() != Some("(unattributed)")));
        let mut refusing: Vec<_> = rows.iter().filter_map(|(_, r)| r.as_deref()).collect();
        refusing.sort_unstable();
        assert_eq!(
            refusing,
            [
                "dependencies",
                "form_limits",
                "mystery",
                "openapi_extra",
                "tags"
            ]
        );
    }
}
