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

struct MacroFile<'a> {
    source: &'a str,
    language: Option<Language>,
    includes: OnceCell<Option<(Vec<&'a str>, bool)>>,
    facts: OnceCell<FileFacts>,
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
    source_scopes: BTreeMap<(&'a str, bool), Arc<ArityMacros>>,
    shared: BTreeMap<Vec<&'a str>, Arc<ArityMacros>>,
    whole_repo: OnceCell<Arc<ArityMacros>>,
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
            incomplete,
        }
    }

    pub(crate) fn for_file(&mut self, path: &'a str) -> Arc<ArityMacros> {
        self.scope(path, false)
    }

    pub(crate) fn for_member(&mut self, path: &'a str) -> Arc<ArityMacros> {
        self.scope(path, true)
    }

    fn scope(&mut self, path: &'a str, member: bool) -> Arc<ArityMacros> {
        if self.incomplete || (!member && !Self::is_source(path)) {
            return self.whole_repo();
        }
        if let Some(scope) = self.source_scopes.get(&(path, member)) {
            return Arc::clone(scope);
        }
        let scope = if let Some(reached) = self.reachable_from(path, member) {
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
        self.source_scopes
            .insert((path, member), Arc::clone(&scope));
        scope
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

    /// The files among `reached`, or among all, that define or undefine the macro `name`.
    pub(crate) fn names(&self, reached: Option<&BTreeSet<&str>>, name: &str) -> Vec<&'a str> {
        let files = self.files.iter();
        files
            .filter(|(path, _)| reached.is_none_or(|reached| reached.contains(*path)))
            .filter(|(_, file)| file.facts().definitions.contains_key(name))
            .map(|(path, _)| *path)
            .collect()
    }

    /// `root` and the files that it includes; `None` if one of the includes is computed.
    pub(crate) fn reachable(&self, root: &'a str) -> Option<BTreeSet<&'a str>> {
        self.reachable_from(root, false)
    }

    fn reachable_from(&self, root: &'a str, member: bool) -> Option<BTreeSet<&'a str>> {
        let mut reached = BTreeSet::new();
        let mut pending = vec![root];
        while let Some(path) = pending.pop() {
            if !reached.insert(path) {
                continue;
            }
            let file = &self.files[path];
            let includes = file.includes.get_or_init(|| self.includes(path, file));
            let (targets, computed) = includes.as_ref()?;
            if member && *computed {
                return None;
            }
            pending.extend(targets.iter().copied());
        }
        Some(reached)
    }

    fn includes(&self, including: &str, file: &MacroFile<'_>) -> Option<(Vec<&'a str>, bool)> {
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
        Some((includes, !computed.is_empty()))
    }

    fn merge<'facts>(files: impl Iterator<Item = &'facts FileFacts>) -> ArityMacros {
        let mut incomplete = false;
        let mut replacements = BTreeMap::new();
        let mut forwarding = BTreeMap::<_, BTreeSet<_>>::new();
        let mut literals = Vec::new();
        for facts in files {
            incomplete |= facts.incomplete;
            for (name, def) in &facts.definitions {
                forwarding
                    .entry(name.clone())
                    .or_default()
                    .extend(def.forwarding.iter().cloned());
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
            forwarding,
            incomplete,
        }
    }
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
