use crate::ast::ParsedFile;
use crate::call_graph::ScopeGraphBuildInputs;
use crate::cpg::{CodePropertyGraph, CpgContext};
use crate::cpg_cache::{self, CacheResult};
use crate::diff::{DeletionAnchors, DiffInput};
use crate::finding_confidence::{
    MinConfidence, ResolutionMode, DEFAULT_MIN_CONFIDENCE, DEFAULT_RESOLUTION,
};
use crate::languages::Language;
use crate::slice::FileParseQuality;
use crate::type_db::TypeDatabase;
use crate::type_provider::LanguageVersion;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

#[non_exhaustive]
pub struct ReviewOptions {
    pub repo: PathBuf,
    pub files_filter: Option<HashSet<String>>,
    pub compile_commands: Option<PathBuf>,
    pub scoped_cpg: bool,
    pub cache_dir: Option<PathBuf>,
    pub no_cache: bool,
    pub language_versions: Vec<(Language, LanguageVersion)>,
    pub min_confidence: MinConfidence,
    pub resolution: ResolutionMode,
    /// Skip CPG construction, CPG cache I/O, and repo-wide scope-graph/C-macro/Go
    /// census walks when running only AST-based algorithms (`!a.needs_cpg()`).
    pub skip_cpg: bool,
}

impl ReviewOptions {
    pub fn new(repo: impl Into<PathBuf>) -> Self {
        Self {
            repo: repo.into(),
            files_filter: None,
            compile_commands: None,
            scoped_cpg: false,
            cache_dir: None,
            no_cache: false,
            language_versions: Vec::new(),
            min_confidence: DEFAULT_MIN_CONFIDENCE,
            resolution: DEFAULT_RESOLUTION,
            skip_cpg: false,
        }
    }
}

/// Owned inputs the CPG is built from.
#[non_exhaustive]
pub struct ReviewInputs {
    pub files: BTreeMap<String, ParsedFile>,
    pub sources: BTreeMap<String, String>,
    pub type_db: Option<TypeDatabase>,
    pub diff: DiffInput,
    /// Where the diff only deleted lines; empty for a JSON diff spec.
    pub deletion_anchors: DeletionAnchors,
    pub diff_text_sha256: String,
    pub parse_warnings: Vec<String>,
    pub load_warnings: Vec<String>,
    pub parse_quality: BTreeMap<String, FileParseQuality>,
    pub scope_graph_inputs: ScopeGraphBuildInputs,
    /// The repo source listing the inputs' Rust coverage check walked, kept for
    /// review-time import-target attribution (#602); never read by the CPG.
    #[allow(dead_code)]
    pub(crate) source_listing: crate::repo_loader::SourceListing,
    pub min_confidence: MinConfidence,
    pub resolution: ResolutionMode,
    build_warnings: Vec<String>,
    cpg_skipped: bool,
    /// The original root, listing and scope inputs for later context reads (#602 S4a).
    pub(super) context_capture: super::review_loading::ContextCapture,
    /// The request-read facts of this review, computed on first use (S3).
    pub(super) request_reads: std::sync::OnceLock<super::review_request_reads::RequestReadFacts>,
}

impl ReviewInputs {
    /// Whether CPG construction inputs were skipped via `ReviewOptions::skip_cpg = true`.
    pub fn is_cpg_skipped(&self) -> bool {
        self.cpg_skipped
    }
}

pub fn load_review_inputs(opts: &ReviewOptions, diff_text: &str) -> Result<ReviewInputs> {
    // Bind relative library inputs before any later advisory reads. Preserve
    // lexical/symlink behavior; canonicalization belongs to the CLI policy.
    let repo_root = std::path::absolute(&opts.repo).context("Failed to bind review repository")?;
    let observed_root = super::review_loading::observe_root(&repo_root);
    crate::build_pool::install(|| {
        let profile_load = crate::profile::Phase::serial("load_parse");
        let (mut diff_input, deletion_anchors) = if diff_text.trim_start().starts_with('{') {
            (DiffInput::from_json(diff_text)?, DeletionAnchors::new())
        } else {
            (
                DiffInput::parse_unified_diff(diff_text),
                crate::diff::deletion_anchors(diff_text),
            )
        };

        // Apply --files filter early so algorithms only see the selected files
        diff_input.filter_files(opts.files_filter.as_ref());

        // Parse all referenced source files
        let mut files: BTreeMap<String, ParsedFile> = BTreeMap::new();
        let mut sources: BTreeMap<String, String> = BTreeMap::new();
        // Files the loader skipped (design §2.3.2). Distinct from `parse_warnings`,
        // which grade files prism DID parse. Only `--format sarif` reads this
        // today; the stderr text above is unchanged. An unreadable file stays
        // fatal (the `?` on `read_regular_source_file` below).
        let mut load_warnings: Vec<String> = Vec::new();

        for diff_info in &diff_input.files {
            let language = match Language::from_path(&diff_info.file_path) {
                Some(l) => l,
                None => {
                    eprintln!(
                        "Warning: unsupported language for {}, skipping",
                        diff_info.file_path
                    );
                    load_warnings.push(format!(
                        "skipped unsupported file: {} (unsupported language)",
                        diff_info.file_path
                    ));
                    continue;
                }
            };

            let source = read_regular_source_file(&repo_root, &diff_info.file_path)?;

            let language = Language::detect(&diff_info.file_path, &source).unwrap_or(language);
            let parsed = ParsedFile::parse(&diff_info.file_path, &source, language)?;
            sources.insert(diff_info.file_path.clone(), source);
            files.insert(diff_info.file_path.clone(), parsed);
        }

        let mut build_warnings = Vec::new();

        // Load type database if compile_commands.json is provided. On the AST-only fast path,
        // still validate an explicit `--compile-commands` path so missing/corrupt databases emit
        // the expected build warning without spawning unused `clang` subprocesses.
        let type_db: Option<TypeDatabase> = if opts.skip_cpg {
            if let Some(cc_path) = &opts.compile_commands {
                if let Err(e) = TypeDatabase::validate_compile_commands(cc_path) {
                    eprintln!("Warning: failed to load type database: {}", e);
                    build_warnings.push(format!("Warning: failed to load type database: {}", e));
                }
            }
            None
        } else if let Some(cc_path) = &opts.compile_commands {
            let diff_files: Vec<&str> = diff_input
                .files
                .iter()
                .map(|f| f.file_path.as_str())
                .collect();
            match TypeDatabase::from_compile_commands(cc_path, Some(&diff_files)) {
                Ok(db) => {
                    eprintln!(
                        "Type enrichment: {} records, {} typedefs from {}",
                        db.records.len(),
                        db.typedefs.len(),
                        cc_path.display()
                    );
                    Some(db)
                }
                Err(e) => {
                    eprintln!("Warning: failed to load type database: {}", e);
                    build_warnings.push(format!("Warning: failed to load type database: {}", e));
                    None
                }
            }
        } else {
            // Auto-enable tree-sitter fallback for C/C++ files
            let has_c_cpp = files.values().any(|pf| {
                matches!(
                    pf.language,
                    crate::languages::Language::C | crate::languages::Language::Cpp
                )
            });
            if has_c_cpp {
                let db = TypeDatabase::from_parsed_files(&files);
                if !db.records.is_empty() || !db.typedefs.is_empty() {
                    eprintln!(
                        "Type enrichment (tree-sitter fallback): {} records, {} typedefs",
                        db.records.len(),
                        db.typedefs.len()
                    );
                    Some(db)
                } else {
                    None
                }
            } else {
                None
            }
        };

        // Check parse quality for all files and collect warnings + structured data.
        let (parse_warnings, parse_quality) =
            crate::ast::parse_quality::check_parse_quality(&files);
        drop(profile_load);
        let (scope_graph_inputs, source_listing) = if opts.skip_cpg {
            (
                ScopeGraphBuildInputs::from_files_convention(&files),
                Err(crate::repo_loader::ListingError {
                    dir: String::new(),
                    message: "skipped for AST-only review (skip_cpg)".to_string(),
                }),
            )
        } else {
            let (mut scope_graph_inputs, source_listing) =
                crate::repo_loader::scope_graph_build_inputs_with_listing(&repo_root, &files);
            // #630 slice 6a: review parses only the diff's files. When the repository holds C/C++
            // census inputs it did not read, the macro census fails closed (stamped on every
            // parsed C/C++ file) and the gap joins the review topology key.
            if let Some(gap) = crate::repo_loader::c_census::review_gap(
                &repo_root,
                &files,
                source_listing.as_ref().ok().map(|l| l.as_ref()),
            ) {
                for parsed in files.values_mut() {
                    if matches!(parsed.language, Language::C | Language::Cpp) {
                        parsed.mark_c_family_skipped_in_repo();
                    }
                }
                scope_graph_inputs
                    .manifest_hashes
                    .insert("c-census:review-incomplete".into(), gap);
            }
            // #1088: the Go files a review does not parse can hold a build alternative of an
            // imported function; their texts feed the Go import index and join the topology key.
            let go_siblings = crate::repo_loader::go_siblings::GoSiblings::capture(
                &repo_root,
                &scope_graph_inputs.manifest_snapshot,
                &files,
                scope_graph_inputs.go_siblings.as_ref(),
            );
            scope_graph_inputs
                .manifest_hashes
                .extend(go_siblings.identity());
            scope_graph_inputs.go_siblings = Some(go_siblings);
            (scope_graph_inputs, source_listing)
        };
        // Taken after the census block so the private manifest hashes equal the published ones.
        let context_capture = super::review_loading::capture(
            &repo_root,
            observed_root,
            &scope_graph_inputs,
            &source_listing,
        );
        let diff_text_sha256 = format!("{:x}", Sha256::digest(diff_text.as_bytes()));

        Ok(ReviewInputs {
            files,
            sources,
            type_db,
            diff: diff_input,
            deletion_anchors,
            diff_text_sha256,
            parse_warnings,
            load_warnings,
            parse_quality,
            scope_graph_inputs,
            source_listing,
            min_confidence: opts.min_confidence,
            resolution: opts.resolution,
            build_warnings,
            cpg_skipped: opts.skip_cpg,
            context_capture,
            request_reads: std::sync::OnceLock::new(),
        })
    })
}

/// Read `raw_path` under `repo_root` while refusing symlinks and non-regular files.
fn read_regular_source_file(repo_root: &std::path::Path, raw_path: &str) -> Result<String> {
    use std::io::Read;
    use std::path::{Component, Path};

    let rel = Path::new(raw_path);
    let joined = repo_root.join(raw_path);
    let target_path = if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        let mut current = repo_root.to_path_buf();
        let mut comps = rel.components().peekable();
        while let Some(comp) = comps.next() {
            current.push(comp);
            let is_last = comps.peek().is_none();
            if !is_last && matches!(comp, Component::Normal(_)) {
                let dir_meta = fs::symlink_metadata(&current)
                    .with_context(|| format!("Failed to read source: {:?}", joined))?;
                if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
                    anyhow::bail!(
                        "Failed to read source: {:?} traverses a symlink or non-directory component {:?}",
                        joined,
                        current
                    );
                }
            }
        }
        current
    };

    let lstat = fs::symlink_metadata(&target_path)
        .with_context(|| format!("Failed to read source: {:?}", target_path))?;
    if lstat.file_type().is_symlink() || !lstat.file_type().is_file() {
        anyhow::bail!(
            "Failed to read source: {:?} is not a regular file",
            target_path
        );
    }

    let mut file = fs::File::open(&target_path)
        .with_context(|| format!("Failed to read source: {:?}", target_path))?;
    let fstat = file
        .metadata()
        .with_context(|| format!("Failed to read source: {:?}", target_path))?;
    if !fstat.file_type().is_file() {
        anyhow::bail!(
            "Failed to read source: {:?} is not a regular file",
            target_path
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (lstat.dev(), lstat.ino()) != (fstat.dev(), fstat.ino()) {
            anyhow::bail!(
                "Failed to read source: {:?} changed inode during open",
                target_path
            );
        }
    }

    let mut source = String::new();
    file.read_to_string(&mut source)
        .with_context(|| format!("Failed to read source: {:?}", target_path))?;
    Ok(source)
}

#[non_exhaustive]
pub struct BuiltContext<'a> {
    pub ctx: CpgContext<'a>,
    pub warnings: Vec<String>,
}

pub fn build_context<'a>(
    inputs: &'a ReviewInputs,
    opts: &ReviewOptions,
) -> Result<BuiltContext<'a>> {
    if !opts.skip_cpg && inputs.cpg_skipped {
        anyhow::bail!(
            "cannot build CPG from ReviewInputs loaded with ReviewOptions::skip_cpg = true"
        );
    }
    crate::build_pool::install(|| {
        let mut warnings = inputs.build_warnings.clone();
        if opts.skip_cpg {
            let mut ctx = CpgContext::ast_only(&inputs.files);
            for (language, version) in &opts.language_versions {
                ctx.types.set_target_version(*language, version.clone());
            }
            return Ok(BuiltContext { ctx, warnings });
        }
        // Build CPG once — shared across all algorithm runs.
        // With --cache-dir, attempt to load from cache first.
        // With --scoped-cpg, only process diff-changed files + direct callers/callees.
        let mut ctx = {
            let use_cache = opts.cache_dir.is_some() && !opts.no_cache && !opts.scoped_cpg;
            let file_hashes = if use_cache {
                Some(cpg_cache::compute_file_hashes(&inputs.sources))
            } else {
                None
            };
            let topology_key = file_hashes.as_ref().map(|hashes| {
                let mut key = cpg_cache::compute_topology_key(
                    hashes,
                    &inputs.scope_graph_inputs.manifest_hashes,
                );
                if let Some(type_db) = inputs.type_db.as_ref() {
                    key.insert(
                        "type_db:fingerprint".to_string(),
                        type_db.cache_fingerprint(),
                    );
                }
                key
            });

            // Try loading from cache.
            // Pass type_db availability so cache can detect virtual dispatch edge mismatches.
            let has_type_db = inputs.type_db.is_some();
            let cache_result = if use_cache {
                let cache_dir = opts.cache_dir.as_ref().unwrap();
                let hashes = file_hashes.as_ref().unwrap();
                cpg_cache::load_cache_with_topology(
                    hashes,
                    topology_key.as_ref().unwrap(),
                    has_type_db,
                    cache_dir,
                )
            } else {
                CacheResult::Miss
            };

            // Drops the stale graph before the rebuild.
            let cache_result = match cache_result {
                CacheResult::Hit(cpg)
                    if !cpg.call_graph.js_module_routes_current(
                        &inputs.files,
                        Some(&inputs.scope_graph_inputs),
                    ) =>
                {
                    CacheResult::Miss
                }
                loaded => loaded,
            };
            match cache_result {
                CacheResult::Hit(cpg) => {
                    let hashes = file_hashes.as_ref().unwrap();
                    eprintln!("CPG loaded from cache ({} files)", hashes.len());
                    CpgContext::build_with_cached_cpg(&inputs.files, cpg, inputs.type_db.as_ref())
                }
                CacheResult::PartialHit {
                    cached_call_graph,
                    cached_dfg,
                    changed_files,
                } => {
                    eprintln!(
                        "CPG cache partial hit: {} of {} files changed, rebuilding incrementally",
                        changed_files.len(),
                        file_hashes.as_ref().map_or(0, |h| h.len())
                    );
                    let cpg = CodePropertyGraph::build_incremental_with_scope_graph_inputs(
                        cached_call_graph,
                        cached_dfg,
                        &changed_files,
                        &inputs.files,
                        inputs.type_db.clone(),
                        Some(&inputs.scope_graph_inputs),
                    );
                    // P15a-fix2: this CPG was freshly rebuilt from the current
                    // `files`, so its stashed plain Go provider transfers into
                    // the registry (same provenance as a full build).
                    let ctx = CpgContext::build_with_fresh_cpg(
                        &inputs.files,
                        cpg,
                        inputs.type_db.as_ref(),
                    );

                    // Save updated cache.
                    if let (Some(cache_dir), Some(hashes)) = (&opts.cache_dir, &file_hashes) {
                        match cpg_cache::save_cache_with_topology(
                            &ctx.cpg,
                            hashes,
                            topology_key.as_ref().unwrap(),
                            has_type_db,
                            cache_dir,
                        ) {
                            Err(e) => {
                                eprintln!("Warning: failed to write CPG cache: {}", e);
                                warnings.push(format!("Warning: failed to write CPG cache: {}", e));
                            }
                            Ok(cpg_cache::SaveOutcome::Saved) => {
                                eprintln!("CPG cache updated to {}", cache_dir.display());
                            }
                            Ok(cpg_cache::SaveOutcome::Skipped) => {
                                eprintln!(
                                    "CPG cache not written to {}: another process holds its lock",
                                    cache_dir.display()
                                );
                            }
                        }
                    }
                    ctx
                }
                CacheResult::Miss => {
                    let ctx = if opts.scoped_cpg {
                        CpgContext::build_scoped_with_scope_inputs(
                            &inputs.files,
                            &inputs.diff,
                            inputs.type_db.as_ref(),
                            Some(&inputs.scope_graph_inputs),
                        )
                    } else {
                        CpgContext::build_with_scope_graph_inputs(
                            &inputs.files,
                            inputs.type_db.as_ref(),
                            Some(&inputs.scope_graph_inputs),
                        )
                    };

                    // Save cache after a full build (not for scoped builds).
                    if let (Some(cache_dir), Some(hashes)) = (&opts.cache_dir, &file_hashes) {
                        match cpg_cache::save_cache_with_topology(
                            &ctx.cpg,
                            hashes,
                            topology_key.as_ref().unwrap(),
                            has_type_db,
                            cache_dir,
                        ) {
                            Err(e) => {
                                eprintln!("Warning: failed to write CPG cache: {}", e);
                                warnings.push(format!("Warning: failed to write CPG cache: {}", e));
                            }
                            Ok(cpg_cache::SaveOutcome::Saved) => {
                                eprintln!("CPG cache written to {}", cache_dir.display());
                            }
                            Ok(cpg_cache::SaveOutcome::Skipped) => {
                                eprintln!(
                                    "CPG cache not written to {}: another process holds its lock",
                                    cache_dir.display()
                                );
                            }
                        }
                    }
                    ctx
                }
            }
        };

        // Store target language versions in the registry (informational in Phase 1).
        for (language, version) in &opts.language_versions {
            ctx.types.set_target_version(*language, version.clone());
        }

        Ok(BuiltContext { ctx, warnings })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn skip_cpg_skips_repo_walks_and_rejects_mismatched_cpg_build() {
        let dir = TempDir::new().unwrap();
        let cache = TempDir::new().unwrap();
        fs::write(dir.path().join("a.py"), "def f(x):\n    return x + 1\n").unwrap();
        fs::write(dir.path().join("package.json"), r#"{"name":"demo"}"#).unwrap();
        let diff = r#"{"files":[{"file_path":"a.py","modify_type":"Modified","diff_lines":[2]}]}"#;

        let mut skip_opts = ReviewOptions::new(dir.path());
        skip_opts.skip_cpg = true;
        skip_opts.cache_dir = Some(cache.path().to_path_buf());

        let inputs = load_review_inputs(&skip_opts, diff).unwrap();
        assert!(inputs.cpg_skipped);
        assert!(
            inputs.scope_graph_inputs.manifest_hashes.is_empty(),
            "skip_cpg must skip repo-wide manifest/JS-route census"
        );

        let built = build_context(&inputs, &skip_opts).unwrap();
        assert!(built.ctx.cpg.call_graph.functions.is_empty());
        assert!(
            fs::read_dir(cache.path()).unwrap().next().is_none(),
            "skip_cpg must not write an empty CPG to cache_dir"
        );

        // Attempting to build a full CPG from `skip_cpg` inputs must fail closed.
        let full_opts = ReviewOptions::new(dir.path());
        let err = build_context(&inputs, &full_opts)
            .err()
            .expect("mismatched build_context must fail");
        assert!(err.to_string().contains(
            "cannot build CPG from ReviewInputs loaded with ReviewOptions::skip_cpg = true"
        ));
    }

    #[test]
    fn review_input_errors_identify_the_source_and_invalid_parent() {
        let dir = TempDir::new().unwrap();
        let repo = std::path::absolute(dir.path()).unwrap();
        let opts = ReviewOptions::new(&repo);
        let patch = "--- a/pkg/a.py\n+++ b/pkg/a.py\n@@ -1 +1 @@\n-x = 1\n+x = 2\n";
        let parent = repo.join("pkg");
        let source = parent.join("a.py");

        let error = load_review_inputs(&opts, patch).err().unwrap();
        assert_eq!(
            error.to_string(),
            format!("Failed to read source: {source:?}")
        );
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
        fs::write(&parent, "not a directory").unwrap();
        let error = load_review_inputs(&opts, patch).err().unwrap();
        assert_eq!(
            error.to_string(),
            format!("Failed to read source: {source:?} traverses a symlink or non-directory component {parent:?}")
        );
    }

    #[test]
    fn review_input_rejects_a_regular_source_with_invalid_utf8() {
        let dir = TempDir::new().unwrap();
        let source = std::path::absolute(dir.path().join("a.py")).unwrap();
        fs::write(&source, [0xff]).unwrap();
        let patch = "--- a/a.py\n+++ b/a.py\n@@ -1 +1 @@\n-x = 1\n+x = 2\n";

        let error = load_review_inputs(&ReviewOptions::new(dir.path()), patch)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            format!("Failed to read source: {source:?}")
        );
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn ast_only_review_validates_compile_database_and_preserves_language_version() {
        let dir = TempDir::new().unwrap();
        let database = dir.path().join("compile_commands.json");
        fs::write(&database, "[]").unwrap();
        fs::write(dir.path().join("a.py"), "x = 2\n").unwrap();
        let patch = "--- a/a.py\n+++ b/a.py\n@@ -1 +1 @@\n-x = 1\n+x = 2\n";
        let mut opts = ReviewOptions::new(dir.path());
        opts.skip_cpg = true;
        opts.compile_commands = Some(database.clone());
        let version = LanguageVersion::parse("3.11").unwrap();
        opts.language_versions
            .push((Language::Python, version.clone()));

        let inputs = load_review_inputs(&opts, patch).unwrap();
        assert_eq!(inputs.sources["a.py"], "x = 2\n");
        assert!(inputs.type_db.is_none());
        let built = build_context(&inputs, &opts).unwrap();
        assert!(built.warnings.is_empty(), "{:?}", built.warnings);
        assert_eq!(
            built.ctx.types.target_version(Language::Python),
            Some(&version)
        );

        fs::write(&database, "{}").unwrap();
        let inputs = load_review_inputs(&opts, patch).unwrap();
        assert_eq!(
            build_context(&inputs, &opts).unwrap().warnings,
            ["Warning: failed to load type database: parsing compile_commands.json"]
        );
    }
}
