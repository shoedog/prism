//! The native per-site option ruling of a FastAPI registration, evaluated outside the replay
//! (lane 6 port, S1b; Refs #845). The replay rules a registration's options only for a local
//! proven router and keeps no record of the outcome on the fact (`Replay::visit`, `snapshots.rs`),
//! so a site whose options the native rule refuses still lists with a proven receiver, a resolved
//! callback and no diagnostic at the site (`@r.get("/x", mystery=1)`). This seam asks the same
//! question the replay asks, per site and for every site: the family is not `legacy` and
//! `options(.., family_keys(family))` holds. Read only by the request-reads producer.
use super::{
    registration_call, sites,
    snapshots::{family_keys, options},
};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{python::site, receivers::index_fastapi, Site};
use std::collections::{BTreeMap, BTreeSet};

/// The registration sites of `files` whose options the native rule admits; every other site,
/// and every site that is no registration call, is refused. `unparsed` are the Python paths the
/// loader indexed without a tree, as the listing receives them.
pub(in crate::framework_entries::routes) fn admitted_sites<'a>(
    files: &'a BTreeMap<String, ParsedFile>,
    unparsed: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<Site> {
    let bindings = index_fastapi(files, unparsed, None);
    let mut admitted = BTreeSet::new();
    for &file in bindings.files.values() {
        for (origin, _) in sites(&bindings, file) {
            let decorated = origin.kind() == "decorator";
            let call = match decorated {
                true => origin.named_child(0),
                false => Some(origin),
            };
            let ruled = call.and_then(|call| {
                let (_, family, _) = registration_call(file, call, decorated)?;
                let keys = family_keys(family);
                Some(family != "legacy" && options(&bindings, file, call, &PLACES, keys))
            });
            if ruled == Some(true) {
                admitted.insert(site(file, origin));
            }
        }
    }
    admitted
}

/// The positional places the replay passes for every registration family.
const PLACES: [&str; 3] = ["path", "endpoint", "name"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Language;

    fn ruled(source: &str) -> Vec<(String, bool)> {
        let parsed = ParsedFile::parse("x.py", source, Language::Python).unwrap();
        let files = BTreeMap::from([("x.py".to_owned(), parsed)]);
        let admitted = admitted_sites(&files, []);
        let file = &files["x.py"];
        let bindings = index_fastapi(&files, [], None);
        sites(&bindings, file)
            .map(|(origin, _)| {
                let site = site(file, origin);
                let text = file.source[site.start_byte..site.end_byte].to_owned();
                (text, admitted.contains(&site))
            })
            .collect()
    }

    const HEAD: &str = "from fastapi import APIRouter\nr = APIRouter()\n";
    const DEF: &str = "def f(q: str):\n    return q\n";

    #[test]
    fn an_unknown_registration_keyword_is_refused() {
        let source = format!("{HEAD}@r.get(\"/p\", mystery=1)\n{DEF}");
        assert_eq!(
            ruled(&source),
            [("@r.get(\"/p\", mystery=1)".into(), false)]
        );
    }

    #[test]
    fn an_inert_name_under_tags_is_admitted() {
        let source = format!("{HEAD}TAG_LIST = [\"x\"]\n@r.get(\"/p\", tags=TAG_LIST)\n{DEF}");
        assert_eq!(
            ruled(&source),
            [("@r.get(\"/p\", tags=TAG_LIST)".into(), true)]
        );
    }

    #[test]
    fn docs_url_is_no_registration_keyword() {
        let source = format!("{HEAD}@r.get(\"/p\", docs_url=\"/{{item:bogus}}\")\n{DEF}");
        assert_eq!(
            ruled(&source),
            [("@r.get(\"/p\", docs_url=\"/{item:bogus}\")".into(), false)]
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
                ("@r.post(\"/b\", status_code=201)".into(), true),
                ("@r.get(\"/a\")".into(), true),
                ("r.add_api_route(\"/c\", f)".into(), true),
                ("@r.route(\"/d\")".into(), false),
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
                ("@r.get(\"/p\", **extra)".into(), false),
                ("@r.get(\"/a\", \"/b\")".into(), true),
            ]
        );
    }
}
