//! C4 of the alias certificate: everything a resolver could take for the target path `p`.
use super::super::{rule_f::PLATFORM_SUFFIXES, UnknownReason};
use std::collections::BTreeSet;

const SOURCES: [&str; 8] = [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"];
const DECLARATIONS: [&str; 3] = [".d.ts", ".d.mts", ".d.cts"];

/// What stands at a path: 0 a file, 1 a directory, 2 something that was not read; `None` only
/// when its absence is proved (`JsPathsSnapshot::occupancy`).
pub(in super::super) type Occupancy<'o> = &'o dyn Fn(&str) -> Option<u8>;

/// A target path: `directory` when it is spelled with a trailing `/` (or `/.`), so that only
/// the directory forms can answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Target {
    pub(in super::super) path: String,
    pub(in super::super) directory: bool,
}

impl Target {
    /// `spelled` below `base`; `None` when it leaves the repository.
    pub(in super::super) fn new(base: &str, spelled: &str) -> Option<Self> {
        let path = super::super::super::paths_syntax::norm(base, spelled)?;
        let directory = spelled.ends_with('/') || spelled.ends_with("/.") || spelled == ".";
        Some(Self { path, directory })
    }
}

fn declaration(p: &str) -> bool {
    DECLARATIONS.iter().any(|e| p.ends_with(e))
}

fn source(p: &str) -> bool {
    !declaration(p) && SOURCES.iter().any(|e| p.ends_with(e))
}

/// `p` without its source extension.
fn stem(p: &str) -> Option<&str> {
    SOURCES.iter().find_map(|e| p.strip_suffix(e))
}

/// Every path the forms of `p` name: `p` itself, `p` plus each source, declaration and `.json`
/// extension, the emitted and sibling names of a spelled source extension, a declaration of an
/// arbitrary extension, the same of `p/index`, and `p/package.json`.
fn names(p: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::from([p.to_owned(), format!("{p}/package.json")]);
    let extensions = || SOURCES.iter().chain(&DECLARATIONS);
    for base in [p.to_owned(), format!("{p}/index")] {
        out.extend(extensions().map(|e| format!("{base}{e}")));
        out.insert(format!("{base}.json"));
    }
    if let Some(stem) = stem(p) {
        out.extend(extensions().map(|e| format!("{stem}{e}")));
    } else if let Some((stem, suffix)) = p.rsplit_once('.') {
        if !suffix.contains('/') && !stem.is_empty() && !stem.ends_with('/') {
            out.insert(format!("{stem}.d.{suffix}.ts"));
        }
    }
    out
}

/// What stands at the forms of `p`; a directory at `p` itself is none of them.
fn occupants(p: &str, occupancy: Occupancy<'_>) -> BTreeSet<(String, u8)> {
    names(p)
        .into_iter()
        .filter_map(|n| Some((occupancy(&n)?, n)))
        .filter(|(kind, n)| !(*kind == 1 && n == p))
        .map(|(kind, n)| (n, kind))
        .collect()
}

/// The two neighbours that change nothing beside the answer: its own `.d.ts`, and a `.json`
/// that is not the path as spelled and that no resolver tries before the answer (Node and
/// webpack read `p.json` before the directory `p`).
fn harmless(p: &str, name: &str, answer: &str) -> bool {
    let twin = name.strip_suffix(".d.ts").is_some_and(|s| {
        (answer.ends_with(".ts") || answer.ends_with(".tsx")) && stem(answer) == Some(s)
    });
    let index = answer.strip_prefix(p).is_some_and(|r| r.starts_with('/'));
    let data = name.ends_with(".json") && !name.ends_with("/package.json");
    twin || (name != p && data && !(index && name.strip_suffix(".json") == Some(p)))
}

/// Whether `answer` is a form TypeScript gives the path `p` as spelled: the file itself, an
/// added extension, the directory index, or the source a `.js`/`.jsx` name is emitted from.
fn legal(p: &str, answer: &str) -> bool {
    let rest = answer.strip_prefix(p);
    rest.is_some_and(|r| matches!(r, "" | ".ts" | ".tsx" | "/index.ts" | "/index.tsx"))
        || p.strip_suffix(".js")
            .is_some_and(|s| matches!(answer.strip_prefix(s), Some(".ts" | ".tsx")))
        || p.strip_suffix(".jsx")
            .is_some_and(|s| answer.strip_prefix(s) == Some(".tsx"))
}

/// Whether a platform bundler may load a variant (`p.native.ts`, `p/index.web.tsx`) for `p`
/// where the others load `answer`.
fn platform(p: &str, answer: &str, occupancy: Occupancy<'_>) -> bool {
    let variant = |stem: &str| {
        PLATFORM_SUFFIXES
            .iter()
            .flat_map(|s| SOURCES.iter().map(move |e| format!("{stem}{s}{e}")))
            .any(|n| occupancy(&n).is_some())
    };
    let index = answer.strip_prefix(p).is_some_and(|r| r.starts_with('/'));
    answer != p && (variant(p) || (index && variant(&format!("{p}/index"))))
}

/// The one certified source at `target`; `Ok(None)` when every form is proved absent.
pub(super) fn certify(
    target: &Target,
    occupancy: Occupancy<'_>,
    indexed: &BTreeSet<String>,
) -> Result<Option<String>, UnknownReason> {
    let p = target.path.as_str();
    if p.is_empty() {
        // The repository root: `<root>.ts` stands outside the captured tree.
        return Err(UnknownReason::AliasCandidateUncertifiable);
    }
    let found = occupants(p, occupancy);
    if found.is_empty() {
        return Ok(None);
    }
    if found.iter().any(|(_, kind)| *kind == 2) {
        return Err(UnknownReason::AliasCandidateUncertifiable);
    }
    if found.iter().any(|(n, _)| n.ends_with("/package.json")) {
        return Err(UnknownReason::AliasTargetDirManifest);
    }
    let mut sources = found
        .iter()
        .filter(|(n, kind)| *kind == 0 && source(n))
        .map(|(n, _)| n);
    let Some(answer) = sources.next() else {
        return Err(UnknownReason::AliasCandidateUncertifiable);
    };
    if sources.next().is_some() {
        return Err(UnknownReason::AliasCandidateAmbiguous);
    }
    let index = answer.strip_prefix(p).is_some_and(|r| r.starts_with('/'));
    if !(answer.ends_with(".ts") || answer.ends_with(".tsx"))
        || !indexed.contains(answer)
        || (target.directory && !index)
        || !legal(p, answer)
    {
        return Err(UnknownReason::AliasCandidateUncertifiable);
    }
    let other = |n: &String| n != answer && !harmless(p, n, answer);
    if found.iter().any(|(n, _)| other(n)) || platform(p, answer, occupancy) {
        return Err(UnknownReason::AliasCandidateAmbiguous);
    }
    Ok(Some(answer.clone()))
}

/// Whether a tool that reads the plain path `p`, not knowing `exports`, finds nothing or
/// `answer`: no other form of `p` stands there, `.json`, `.node` and platform variants
/// included, and only the answer's own `.d.ts` is harmless.
pub(in super::super) fn plain_route(p: &str, answer: &str, occupancy: Occupancy<'_>) -> bool {
    let index = format!("{p}/index");
    let mut forms = names(p);
    forms.extend([format!("{p}.node"), format!("{index}.node")]);
    for base in [stem(p).unwrap_or(p), &index] {
        for suffix in PLATFORM_SUFFIXES {
            forms.extend(SOURCES.iter().map(|e| format!("{base}{suffix}{e}")));
        }
    }
    let twin = |n: &str| n.strip_suffix(".d.ts") == stem(answer);
    forms.iter().all(|n| match occupancy(n) {
        None => true,
        // A directory at `p` itself is read through its index and manifest, asked here too.
        Some(kind) => n == answer || (kind == 1 && n == p) || (kind == 0 && twin(n)),
    })
}

/// How another route that names `p` stands to the certified answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Meets {
    /// Every form of the path is proved absent.
    Nothing,
    /// The answer stands there, with nothing but its harmless neighbours.
    Answer,
    /// Something else stands there, beside the answer or not.
    Other,
}

pub(in super::super) fn meets(p: &str, answer: &str, occupancy: Occupancy<'_>) -> Meets {
    if p.is_empty() {
        return Meets::Other;
    }
    let found = occupants(p, occupancy);
    if found
        .iter()
        .any(|(n, _)| n != answer && !harmless(p, n, answer))
    {
        Meets::Other
    } else if found.iter().any(|(n, _)| n == answer) {
        Meets::Answer
    } else if found.is_empty() {
        Meets::Nothing
    } else {
        Meets::Other // a `.json` or a declaration alone
    }
}

/// Whether `file` is all that stands at the forms of `p`, and nothing there was not read (C8:
/// the hop of a re-export).
pub(in super::super) fn sole(p: &str, file: &str, occupancy: Occupancy<'_>) -> bool {
    !names(p).iter().any(|n| occupancy(n) == Some(2))
        && meets(p, file, occupancy) == Meets::Answer
        && !platform(p, file, occupancy)
}
