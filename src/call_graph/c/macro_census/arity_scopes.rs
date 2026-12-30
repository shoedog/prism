use super::forwarding::{is_test_macro, Groups, MemberMacros};
use super::{
    collect, is_c_family, normalize_target, source_includes, text_includes, ArityMacros, Inc,
    MacroReplacement, RawDef,
};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use tree_sitter::Node;

struct MacroFile<'a> {
    source: &'a str,
    language: Option<Language>,
    includes: OnceCell<Option<Vec<&'a str>>>,
    facts: OnceCell<FileFacts>,
    groups: OnceCell<Groups>,
}

#[derive(Default)]
struct FileFacts {
    definitions: BTreeMap<String, RawDef>,
    incomplete: bool,
}

impl<'a> MacroFile<'a> {
    fn new(source: &'a str, language: Option<Language>) -> Self {
        Self {
            source,
            language,
            includes: OnceCell::new(),
            facts: OnceCell::new(),
            groups: OnceCell::new(),
        }
    }

    fn facts(&self) -> &FileFacts {
        self.facts.get_or_init(|| {
            let mut facts = FileFacts::default();
            let source = self.source;
            if self.language.is_none() && source.contains('\0') {
                facts.incomplete = true;
            } else if source.contains(['#', '%']) || source.contains("??=") {
                let mut incomplete = Inc::default();
                collect(
                    source,
                    self.language == Some(Language::Cpp),
                    &mut facts.definitions,
                    &mut incomplete,
                    true,
                );
                facts.incomplete = incomplete.on;
            }
            facts
        })
    }
}

pub(crate) struct ArityMacroScopes<'a> {
    files: BTreeMap<&'a str, MacroFile<'a>>,
    by_basename: BTreeMap<&'a str, Vec<&'a str>>,
    source_scopes: BTreeMap<&'a str, Arc<ArityMacros>>,
    shared: BTreeMap<Vec<&'a str>, Arc<ArityMacros>>,
    whole_repo: OnceCell<Arc<ArityMacros>>,
    member_macros: OnceCell<MemberMacros>,
    incomplete: bool,
}

impl<'a> ArityMacroScopes<'a> {
    pub(crate) fn is_source(path: &str) -> bool {
        path.rsplit_once('.')
            .is_some_and(|(_, ext)| matches!(ext, "c" | "cc" | "cpp" | "cxx"))
    }

    pub(crate) fn new(files: &'a BTreeMap<String, ParsedFile>) -> Self {
        let mut sources = BTreeMap::new();
        let mut seen_texts = BTreeSet::new();
        let mut incomplete = false;
        for (path, parsed) in files.iter().filter(|(_, parsed)| is_c_family(parsed)) {
            sources.insert(
                path.as_str(),
                MacroFile::new(&parsed.source, Some(parsed.language)),
            );
            incomplete |= parsed.c_family_skipped_in_repo();
            if let Some(texts) = parsed
                .c_census_texts()
                .filter(|texts| seen_texts.insert(Arc::as_ptr(texts)))
            {
                for (path, text) in texts.iter() {
                    sources
                        .entry(path.as_str())
                        .or_insert_with(|| MacroFile::new(text, None));
                }
            }
        }
        let mut by_basename = BTreeMap::<_, Vec<_>>::new();
        for &path in sources.keys() {
            let basename = path.rsplit('/').next().unwrap_or(path);
            by_basename.entry(basename).or_default().push(path);
        }
        Self {
            files: sources,
            by_basename,
            source_scopes: BTreeMap::new(),
            shared: BTreeMap::new(),
            whole_repo: OnceCell::new(),
            member_macros: OnceCell::new(),
            incomplete,
        }
    }

    pub(crate) fn for_file(&mut self, path: &'a str) -> Arc<ArityMacros> {
        if self.incomplete || !Self::is_source(path) {
            return self.whole_repo();
        }
        self.of_includes(path)
    }

    /// The macros of the file and of what it includes. A header can have more where it is included.
    pub(crate) fn of_includes(&mut self, path: &'a str) -> Arc<ArityMacros> {
        if self.incomplete {
            return self.whole_repo();
        }
        if let Some(scope) = self.source_scopes.get(path) {
            return Arc::clone(scope);
        }
        let scope = if let Some(reached) = self.reachable(path) {
            let key: Vec<_> = reached
                .into_iter()
                .filter(|path| {
                    let facts = self.files[path].facts();
                    facts.incomplete || !facts.definitions.is_empty()
                })
                .collect();
            if let Some(scope) = self.shared.get(&key) {
                Arc::clone(scope)
            } else {
                let scope = Arc::new(Self::merge(key.iter().map(|path| self.files[path].facts())));
                self.shared.insert(key, Arc::clone(&scope));
                scope
            }
        } else {
            self.whole_repo()
        };
        self.source_scopes.insert(path, Arc::clone(&scope));
        scope
    }

    fn member_macros(&self) -> &MemberMacros {
        self.member_macros.get_or_init(|| {
            let incomplete =
                self.incomplete || self.files.values().any(|file| file.facts().incomplete);
            let definitions = self
                .files
                .iter()
                .flat_map(|(path, file)| {
                    let trusted = trusted_test_header(path);
                    let definitions = file.facts().definitions.iter();
                    definitions.filter(move |(name, _)| !(trusted && is_test_macro(name)))
                })
                .filter(|(_, def)| def.arity.is_some())
                .map(|(name, def)| (name.as_str(), def));
            MemberMacros::new(definitions, incomplete)
        })
    }

    pub(crate) fn admits_member(&self, path: &str, call: Node<'_>) -> bool {
        let macros = self.member_macros();
        if macros.incomplete {
            return false;
        }
        let Some(file) = self.files.get(path) else {
            return false;
        };
        let groups = file.groups.get_or_init(|| Groups::new(file.source, macros));
        groups.admits(call.byte_range(), macros)
    }

    pub(crate) fn admits_fixture(&self, path: &'a str) -> bool {
        let macros = self.member_macros();
        if macros.incomplete
            || ["TEST", "TEST_F", "TEST_P"]
                .iter()
                .any(|name| macros.defines(name))
        {
            return false;
        }
        let reached = self.reachable(path);
        !self.files.iter().any(|(path, file)| {
            !(*path == "gtest/gtest.h" || path.ends_with("/gtest/gtest.h"))
                && reached
                    .as_ref()
                    .is_none_or(|reached| reached.contains(*path))
                && file.source.contains("undef")
                && file.source.lines().any(|line| {
                    let Some(directive) = line.trim_start().strip_prefix('#') else {
                        return false;
                    };
                    directive
                        .trim_start()
                        .strip_prefix("undef")
                        .and_then(|rest| rest.split_whitespace().next())
                        == Some("TEST_F")
                })
        })
    }

    fn whole_repo(&self) -> Arc<ArityMacros> {
        Arc::clone(self.whole_repo.get_or_init(|| {
            Arc::new(if self.incomplete {
                ArityMacros {
                    incomplete: true,
                    ..ArityMacros::default()
                }
            } else {
                Self::merge(self.files.values().map(MacroFile::facts))
            })
        }))
    }

    /// `root` and the files that it includes; `None` if one of the includes is computed.
    fn reachable(&self, root: &'a str) -> Option<BTreeSet<&'a str>> {
        let mut reached = BTreeSet::new();
        let mut pending = vec![root];
        while let Some(path) = pending.pop() {
            if !reached.insert(path) {
                continue;
            }
            let file = &self.files[path];
            let includes = file.includes.get_or_init(|| self.includes(path, file));
            pending.extend(includes.as_ref()?.iter().copied());
        }
        Some(reached)
    }

    fn includes(&self, including: &str, file: &MacroFile<'_>) -> Option<Vec<&'a str>> {
        let (targets, computed) = if file.language.is_some() {
            source_includes(file.source)
        } else {
            text_includes(file.source)
        };
        // A name that the repository does not define comes from the command line.
        let undefined = |operand: &String| {
            operand.bytes().all(super::is_ident_byte) && {
                let macros = self.whole_repo();
                !macros.incomplete && !macros.replacements.contains_key(operand)
            }
        };
        if !computed.iter().all(undefined) {
            return None;
        }
        let mut includes = Vec::new();
        for (written, quoted) in targets {
            // `"x.h"` is looked for beside the file first.
            let absolute = Path::new(&written).is_absolute();
            let beside = (quoted && !absolute)
                .then(|| beside(including, &written))
                .flatten();
            if let Some((path, _)) = beside.and_then(|p| self.files.get_key_value(p.as_str())) {
                includes.push(*path);
                continue;
            }
            let Some(target) = normalize_target(&written) else {
                continue;
            };
            let basename = target.rsplit('/').next().unwrap_or(&target);
            let named = self
                .by_basename
                .get(basename)
                .into_iter()
                .flatten()
                .copied();
            let named = named.filter(|path| *path != including);
            let before = includes.len();
            includes.extend(named.clone().filter(|path| {
                Path::new(path).ends_with(&target)
                    || (absolute && Path::new(&target).ends_with(path))
            }));
            // A directory link can be on the way: then any file of the name can be meant.
            if includes.len() == before {
                includes.extend(named);
            }
        }
        Some(includes)
    }

    fn merge<'facts>(files: impl Iterator<Item = &'facts FileFacts>) -> ArityMacros {
        let mut incomplete = false;
        let mut replacements = BTreeMap::new();
        let mut literals = Vec::new();
        for facts in files {
            incomplete |= facts.incomplete;
            for (name, def) in &facts.definitions {
                let Some(replacement) = def.arity else {
                    continue;
                };
                replacements
                    .entry(name.clone())
                    .and_modify(|old| {
                        if *old != replacement {
                            *old = MacroReplacement::Unknown;
                        }
                    })
                    .or_insert(replacement);
                if replacement == MacroReplacement::Literal && !def.free.is_empty() {
                    literals.push((name, &def.free));
                }
            }
        }
        for (name, dependencies) in literals {
            if dependencies
                .iter()
                .any(|dependency| replacements.contains_key(dependency))
            {
                replacements.insert(name.clone(), MacroReplacement::Unknown);
            }
        }
        ArityMacros {
            replacements,
            incomplete,
        }
    }
}

fn trusted_test_header(path: &str) -> bool {
    let Some((directory, name)) = path.rsplit_once('/') else {
        return false;
    };
    name.ends_with(".h")
        && (name.starts_with("gtest") || name.starts_with("gmock"))
        && directory
            .split('/')
            .any(|part| matches!(part, "gtest" | "gmock"))
}

/// The path of `target` from the directory of `file`; `None` outside the repository.
fn beside(file: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
