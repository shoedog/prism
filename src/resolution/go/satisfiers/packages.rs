//! Package membership of the files needed by a forwarding witness.
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PathPackages {
    // True when this clause is needed only by test files.
    clauses: BTreeMap<(String, String), bool>,
    entry: CommandEntry,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
enum CommandEntry {
    #[default]
    None,
    File(String),
    Conflict,
}

impl CommandEntry {
    fn join(&mut self, other: &Self) {
        if *self == Self::None {
            *self = other.clone();
        } else if *other != Self::None && *self != *other {
            *self = Self::Conflict;
        }
    }
}

impl PathPackages {
    pub(super) fn include<'a>(
        &mut self,
        graph: &CallGraph,
        files: impl IntoIterator<Item = &'a str>,
    ) {
        for file in files {
            let profile = &graph.go_file_profiles[file];
            self.insert(dir_of(file), &profile.package_clause, profile.is_test_file);
            if profile.package_clause == "main"
                && graph
                    .functions
                    .get("main")
                    .into_iter()
                    .flatten()
                    .any(|id| id.file == file && !graph.method_owners.contains_key(id))
            {
                self.entry.join(&CommandEntry::File(file.to_owned()));
            }
        }
    }

    fn insert(&mut self, dir: &str, clause: &str, test_only: bool) {
        self.clauses
            .entry((dir.to_owned(), clause.to_owned()))
            .and_modify(|only| *only &= test_only)
            .or_insert(test_only);
    }

    pub(super) fn join(&self, other: &Self) -> Self {
        let mut combined = self.clone();
        for ((dir, clause), test_only) in &other.clauses {
            combined.insert(dir, clause, *test_only);
        }
        combined.entry.join(&other.entry);
        combined
    }

    /// One program can have only one command, and its files can include only one declaration
    /// file for the package-level `main` function.
    pub(super) fn coexist(&self, graph: &CallGraph, caller: &str) -> bool {
        if self.entry == CommandEntry::Conflict {
            return false;
        }
        let profile = &graph.go_file_profiles[caller];
        let mut command = None;
        let mut previous = None;
        for ((dir, clause), test_only) in &self.clauses {
            if clause == "main" && command.replace(dir).is_some() {
                return false;
            }
            if let Some((last_dir, last_clause)) = previous {
                if dir == last_dir
                    && !(*test_only
                        && profile.is_test_file
                        && dir == dir_of(caller)
                        && *clause == profile.package_clause
                        && clause.strip_suffix("_test") == Some(last_clause))
                {
                    return false;
                }
            }
            previous = Some((dir, clause.as_str()));
        }
        true
    }
}
