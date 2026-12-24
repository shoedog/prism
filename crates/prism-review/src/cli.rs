//! Clap CLI grammar: the `Cli` derive tree.
//!
//! Moved here from `src/main.rs` (spec §2.5.8 / §6) as a pure move — bodies
//! unchanged, visibility raised to `pub` only where `main.rs` (a separate,
//! downstream binary crate) needs it — so that `tests/cli/readme_test.rs`
//! can call [`Cli::try_parse_from`] to parse (never execute) every `prism
//! ...` invocation quoted in README.md. `prism --help`/`--version` are
//! byte-identical before and after this move (`scripts/phase0-byte-control.sh`
//! plus a direct `--help`/`--version` `cmp`).

use crate::api::{
    TaintContextEdges, TaintContextMode, TaintContextOptions, DEFAULT_TAINT_CONTEXT_DEPTH,
    DEFAULT_TAINT_CONTEXT_MAX_FILES,
};
use clap::Parser;
use prism::finding_confidence::{MinConfidence, ResolutionMode};
use std::path::PathBuf;

/// Validate `--diagram-node-cap`: must be >= 4.
///
/// 4 is the smallest cap that meaningfully fits head + ghost + tail with at
/// least one node on each side of the elision point.  Values below 4 cause
/// `truncate_to_cap`'s arithmetic to produce more nodes than the cap allows
/// (the internal clamp handles it defensively, but we surface a clear error
/// at the CLI boundary so users understand why their cap was rejected).
pub fn parse_diagram_cap(s: &str) -> Result<usize, String> {
    let n: usize = s.parse().map_err(|e| format!("invalid integer: {}", e))?;
    if n < 4 {
        return Err(format!(
            "--diagram-node-cap must be >= 4 (got {}); \
             values below 4 cannot fit head + ghost + tail",
            n
        ));
    }
    Ok(n)
}

/// `<version> (<git sha>)`, the `--version` text (identity grammar: `build.rs`). The sha is the core
/// build script's, which `build.rs` makes rerun for edits under `crates/` too (#701 S5).
fn version_line() -> &'static str {
    static LINE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LINE.get_or_init(|| {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            prism::api::build_info().git_sha
        )
    })
}

#[derive(Parser, Debug)]
#[command(
    name = "slicing",
    version = version_line(),
    about = "Code slicing for defect-focused automated code review (arXiv:2505.17928)",
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true,
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    #[command(flatten)]
    pub review: ReviewArgs,
}

impl Cli {
    /// Reject an explicitly requested confidence floor on traversal-only
    /// formats before repository or diff loading begins.
    pub fn validate_min_confidence(
        &self,
        min_confidence_explicit: bool,
    ) -> Result<(), clap::Error> {
        if self.command.is_none()
            && min_confidence_explicit
            && matches!(
                self.review.format.as_str(),
                "text" | "paper" | "mermaid" | "callers"
            )
        {
            return Err(clap::Error::raw(
                clap::error::ErrorKind::ArgumentConflict,
                format!(
                    "--min-confidence cannot be used with --format {}: that format has no stable finding projection",
                    self.review.format
                ),
            ));
        }
        Ok(())
    }
}

fn parse_max_files(value: &str) -> Result<usize, String> {
    let count = value.parse::<usize>().map_err(|error| error.to_string())?;
    if count == 0 {
        return Err("expected at least one context file".into());
    }
    Ok(count)
}

#[derive(clap::Args, Debug, Clone)]
#[non_exhaustive]
pub struct TaintContextArgs {
    /// Load imported source for taint analysis within fixed 8 MiB and 20 s limits.
    #[arg(long = "taint-context", value_enum, default_value_t = TaintContextMode::Off)]
    pub mode: TaintContextMode,

    /// Follow exact edges only or also allow name-only edges, within fixed 8 MiB and 20 s limits.
    #[arg(long = "taint-context-edges", value_enum, default_value_t = TaintContextEdges::NameOnly)]
    pub edges: TaintContextEdges,

    /// Maximum import depth (1 to 4), within fixed 8 MiB and 20 s limits.
    #[arg(long = "taint-context-depth", default_value_t = DEFAULT_TAINT_CONTEXT_DEPTH, value_parser = clap::value_parser!(u8).range(1..=4))]
    pub depth: u8,

    /// Maximum number of context files (at least 1), within fixed 8 MiB and 20 s limits.
    #[arg(long = "taint-context-max-files", default_value_t = DEFAULT_TAINT_CONTEXT_MAX_FILES, value_parser = parse_max_files)]
    pub max_files: usize,
}

impl TaintContextArgs {
    pub fn options(&self) -> TaintContextOptions {
        let mut options = TaintContextOptions::default();
        options.mode = self.mode;
        options.edges = self.edges;
        options.depth = self.depth;
        options.max_files = self.max_files;
        options
    }
}

#[derive(clap::Args, Debug)]
pub struct ReviewArgs {
    /// Path to the repository root
    #[arg(short, long, required_unless_present = "list_algorithms")]
    pub repo: Option<PathBuf>,

    /// Slicing algorithm (see --list-algorithms for all options)
    #[arg(short, long, default_value = "leftflow")]
    pub algorithm: String,

    /// Diff input: path to a unified diff file or JSON diff spec, or `-` for stdin
    #[arg(
        short,
        long,
        required_unless_present_any = ["list_algorithms", "git", "staged"]
    )]
    pub diff: Option<PathBuf>,

    /// Read unified diff directly from git (`git -C <repo> diff --relative [REV] --`, default `HEAD`; untracked files are excluded; historical ranges require matching working-tree files)
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "HEAD",
        value_name = "REV",
        conflicts_with = "diff"
    )]
    pub git: Option<String>,

    /// Read staged unified diff from git (`git -C <repo> diff --relative --cached [REV] --`; fails closed if staged files also have unstaged working-tree edits)
    #[arg(long, conflicts_with = "diff")]
    pub staged: bool,

    /// Output format: text, json, paper, review, callers, mermaid, sarif
    #[arg(
        short,
        long,
        default_value = "text",
        value_parser = ["text", "json", "paper", "review", "callers", "mermaid", "sarif"]
    )]
    pub format: String,

    /// Minimum confidence for finding-bearing output. `nameonly` retains Exact,
    /// NameOnly, and ungraded Unlabeled findings to preserve legacy output.
    #[arg(
        long,
        value_enum,
        default_value_t = prism::finding_confidence::DEFAULT_MIN_CONFIDENCE
    )]
    pub min_confidence: MinConfidence,

    /// Confidence projection: `nominal` reports CPG findings as unlabeled;
    /// `scoped` reports retained evidence labels. `precise` and `auto` are
    /// deferred to roadmap item 3 because they require an external index.
    #[arg(
        long,
        value_enum,
        default_value_t = prism::finding_confidence::DEFAULT_RESOLUTION
    )]
    pub resolution: ResolutionMode,

    /// Maximum number of nodes a single Mermaid diagram may render before truncation.
    /// Must be >= 4 (the minimum that fits head + ghost + tail).
    #[arg(long, default_value_t = 40, value_parser = parse_diagram_cap)]
    pub diagram_node_cap: usize,

    /// Exit non-zero if any bug-class diagram warning is produced.
    #[arg(long, default_value_t = false)]
    pub strict_diagrams: bool,

    /// Maximum branch lines to include fully (default: 5)
    #[arg(long, default_value = "5")]
    pub max_branch_lines: usize,

    /// Don't include return statements in LeftFlow/FullFlow
    #[arg(long)]
    pub no_returns: bool,

    /// Don't trace into called functions (FullFlow only)
    #[arg(long)]
    pub no_trace_callees: bool,

    /// List all available algorithms and exit
    #[arg(long)]
    pub list_algorithms: bool,

    // --- Algorithm-specific flags ---
    /// Barrier slice: max call depth (default: 2)
    #[arg(long, default_value_t = crate::api::DEFAULT_BARRIER_DEPTH)]
    pub barrier_depth: usize,

    /// Barrier slice: comma-separated function names to not trace into
    #[arg(long, default_value = "")]
    pub barrier_symbols: String,

    /// Chop: source location (file:line)
    #[arg(long)]
    pub chop_source: Option<String>,

    /// Chop: sink location (file:line)
    #[arg(long)]
    pub chop_sink: Option<String>,

    /// Taint: explicit source location (file:line), can be repeated
    #[arg(long)]
    pub taint_source: Vec<String>,

    /// Taint: follow singleton-Exact returns and certified Go interface returns (2–5 exact targets) to caller assignments.
    #[arg(long, default_value_t = false)]
    pub taint_return_flow: bool,

    #[command(flatten)]
    pub taint_context: TaintContextArgs,

    /// Conditioned slice: condition predicate (e.g., "x==5", "x!=null")
    #[arg(long)]
    pub condition: Option<String>,

    /// Delta slice: path to old version of the repository
    #[arg(long)]
    pub old_repo: Option<PathBuf>,

    /// Spiral slice: maximum ring level (1-6)
    #[arg(long, default_value_t = crate::api::DEFAULT_SPIRAL_MAX_RING)]
    pub spiral_max_ring: usize,

    /// Quantum slice: target variable name
    #[arg(long)]
    pub quantum_var: Option<String>,

    /// Horizontal slice: peer pattern (e.g., "decorator:@app.route", "name:test_*")
    #[arg(long)]
    pub peer_pattern: Option<String>,

    /// Vertical slice: comma-separated layer names (highest to lowest)
    #[arg(long)]
    pub layers: Option<String>,

    /// Angle slice: concern to trace (error_handling, logging, auth, caching, or custom keywords)
    #[arg(long)]
    pub concern: Option<String>,

    /// 3D slice: how many days back to look in git history
    #[arg(long, default_value_t = crate::api::DEFAULT_TEMPORAL_DAYS)]
    pub temporal_days: usize,

    /// Max caller-graph traversal depth for --format callers (default: 5)
    #[arg(long, default_value = "5")]
    pub caller_depth: usize,

    /// --format review only: minimum finding severity to include (findings
    /// below this floor are dropped, along with any block that then has no
    /// remaining finding on one of its lines). Does not affect --format
    /// json/text/paper.
    #[arg(long, default_value = "warning", value_parser = ["info", "suggestion", "warning", "concern"])]
    pub review_min_severity: String,

    /// --format review only: keep every block regardless of whether it has
    /// a retained finding. This restores block retention ONLY — it does not
    /// lower the severity floor (pair with --review-min-severity info to
    /// also see low-severity findings) and it does not restore slice_lines/
    /// diff_lines in review output; for the full pre-compaction shape use
    /// --format json. Does not affect --format json/text/paper.
    #[arg(long, default_value_t = false)]
    pub review_full_slices: bool,

    /// --format review only: omit diagram payloads (`diagrams` on each
    /// result and each finding, including the top-level `all_findings`
    /// aggregate in multi-algorithm runs) from the output. This is a
    /// payload-size reduction only: `finalize_diagrams` still runs, so
    /// `diagram_warnings` are unaffected and `--strict-diagrams` exit-code
    /// semantics are unchanged. Does not affect --format json/text/paper.
    #[arg(long, default_value_t = false)]
    pub review_no_diagrams: bool,

    /// Only process these files from the diff (comma-separated paths).
    /// If omitted, process all files in the diff.
    #[arg(long)]
    pub files: Option<String>,

    /// Build CPG from only diff-changed files + direct callers/callees.
    /// Reduces construction time for large repos with small diffs.
    #[arg(long)]
    pub scoped_cpg: bool,

    /// Path to compile_commands.json for C/C++ type enrichment.
    /// Enables precise whole-struct detection, typedef resolution,
    /// and virtual dispatch via class hierarchy analysis.
    #[arg(long)]
    pub compile_commands: Option<PathBuf>,

    /// Directory to cache the CPG for faster subsequent runs.
    /// On the first run, the CPG is serialized to this directory.
    /// On subsequent runs, the cache is loaded if all file hashes match.
    ///
    /// Note: the cache covers only the files referenced in the current diff,
    /// not the entire repository. This means it is per-MR: re-running the
    /// same diff is a cache hit, but a different diff touching different
    /// files will miss and trigger a full rebuild.
    #[arg(long)]
    pub cache_dir: Option<PathBuf>,

    /// Ignore any existing cache and force a full CPG rebuild.
    #[arg(long)]
    pub no_cache: bool,

    // --- Target language version flags (stored, informational in Phase 1) ---
    /// Target Python version (e.g., "3.8", "3.11"). Stored for future use.
    #[arg(long)]
    pub python_version: Option<String>,

    /// Target Go version (e.g., "1.21"). Stored for future use.
    #[arg(long)]
    pub go_version: Option<String>,

    /// Target Node.js version (e.g., "18", "20"). Stored for future use.
    #[arg(long)]
    pub node_version: Option<String>,

    /// Target TypeScript version (e.g., "5.0"). Stored for future use.
    #[arg(long)]
    pub typescript_version: Option<String>,

    /// Target Java version (e.g., "17", "21"). Stored for future use.
    #[arg(long)]
    pub java_version: Option<String>,

    /// Target Rust edition/version (e.g., "2021"). Stored for future use.
    #[arg(long)]
    pub rust_version: Option<String>,
}

#[derive(clap::Args, Debug)]
pub struct TargetsArgs {
    /// Path to the repository root.
    #[arg(long)]
    pub repo: PathBuf,

    /// Diff input: path to a unified diff file or JSON diff spec, or `-` for stdin.
    #[arg(
        long,
        required_unless_present_any = ["inventory", "git", "staged"]
    )]
    pub diff: Option<PathBuf>,

    /// Read unified diff directly from git (`git -C <repo> diff [REV]`, default `HEAD`; combine with `--staged` for `--cached [REV]`).
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "HEAD",
        value_name = "REV",
        conflicts_with = "diff"
    )]
    pub git: Option<String>,

    /// Read staged unified diff from git (`git -C <repo> diff --cached [REV]`).
    #[arg(long, conflicts_with = "diff")]
    pub staged: bool,

    /// Add an AST inventory of Python dependency calls.
    #[arg(long, value_parser = ["python-deps"])]
    pub inventory: Option<String>,

    /// Inventory families to include (comma-separated).
    #[arg(long, requires = "inventory")]
    pub inventory_kinds: Option<String>,

    /// Finding-producing algorithms to project.
    #[arg(long, default_value = "echo,absence,contract,provenance,membrane")]
    pub algorithm: String,

    #[command(flatten)]
    pub taint_context: TaintContextArgs,

    /// Only process these files from the diff (comma-separated paths).
    #[arg(long)]
    pub files: Option<String>,

    /// Path to compile_commands.json for C/C++ type enrichment.
    #[arg(long)]
    pub compile_commands: Option<PathBuf>,

    /// Build CPG from only diff-changed files + direct callers/callees.
    #[arg(long)]
    pub scoped_cpg: bool,

    /// Directory to cache the CPG.
    #[arg(long, conflicts_with = "no_cache")]
    pub cache_dir: Option<PathBuf>,

    /// Ignore any existing cache and force a full CPG rebuild.
    #[arg(long)]
    pub no_cache: bool,

    /// Old repository tree used by contract/delta analysis.
    #[arg(long)]
    pub old_repo: Option<PathBuf>,

    /// Minimum finding severity to retain.
    #[arg(long, default_value = "info", value_parser = ["info", "suggestion", "warning", "concern"])]
    pub min_severity: String,

    /// Minimum evidence tier to retain.
    #[arg(long, default_value = "candidate", value_parser = ["asserted", "candidate"])]
    pub min_tier: String,

    /// Minimum confidence for emitted targets. `nameonly` also retains
    /// ungraded Unlabeled findings so the default preserves legacy output.
    #[arg(
        long,
        value_enum,
        default_value_t = prism::finding_confidence::DEFAULT_MIN_CONFIDENCE
    )]
    pub min_confidence: MinConfidence,

    /// Confidence projection. `precise` and `auto` are deferred to roadmap
    /// item 3 because they require an external index.
    #[arg(
        long,
        value_enum,
        default_value_t = prism::finding_confidence::DEFAULT_RESOLUTION
    )]
    pub resolution: ResolutionMode,

    /// Exit 3 when one or more requested algorithms fail.
    #[arg(long)]
    pub strict: bool,

    /// Write the JSON document to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,

    /// Targets contract output format.
    #[arg(long, default_value = "json", value_parser = ["json"])]
    pub format: String,
}

#[derive(clap::Subcommand, Debug)]
pub enum Command {
    /// Whole-repo navigation/architecture queries.
    Nav(NavArgs),
    /// Project review findings (schema 1.0) and optional Python inventory (schema 1.1).
    Targets(TargetsArgs),
}

/// Owner input selection; defined in core (`prism::api::OwnerArgs`) because `prism-mcp` uses it too.
pub use prism::api::OwnerArgs;

#[derive(clap::Args, Debug)]
pub struct NavArgs {
    #[command(flatten)]
    pub owner: OwnerArgs,
    /// Ignore the whole-repo navigation cache and force a full CPG rebuild.
    #[arg(long, conflicts_with = "cache_dir")]
    pub no_cache: bool,

    /// Directory to use for the whole-repo navigation cache.
    #[arg(long)]
    pub cache_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub query: NavQuery,
}

#[derive(clap::Subcommand, Debug)]
pub enum NavQuery {
    /// CPG nodes at a file:line (plus the enclosing function).
    NodesAt {
        #[arg(long)]
        repo: std::path::PathBuf,
        /// `file:line`
        #[arg(long)]
        location: String,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    /// Exact read-only coordinates for a uniquely resolved callable.
    #[command(group(clap::ArgGroup::new("symbol_spans_seed").required(true).args(["symbol", "location"])))]
    SymbolSpans {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long, conflicts_with = "location")]
        symbol: Option<String>,
        #[arg(long, requires = "symbol", conflicts_with = "location")]
        file: Option<String>,
        /// `file:line`
        #[arg(long, conflicts_with_all = ["symbol", "file"])]
        location: Option<String>,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    Callers {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long)]
        symbol: Option<String>,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        location: Option<String>,
        #[arg(long, default_value_t = 1)]
        depth: usize,
        #[arg(long, default_value = "all", value_parser = ["exact", "all"])]
        confidence: String,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    Callees {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long)]
        symbol: Option<String>,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        location: Option<String>,
        #[arg(long, default_value_t = 1)]
        depth: usize,
        #[arg(long, default_value = "all", value_parser = ["exact", "all"])]
        confidence: String,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    Ego {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long)]
        symbol: Option<String>,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        location: Option<String>,
        #[arg(long, default_value_t = 1)]
        hops: usize,
        #[arg(long, default_value = "Call,Return,DataFlow,Contains")]
        edges: String,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    /// Outbound module dependencies of a file (call-derived + labeled imports).
    ModuleDeps {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long)]
        file: String,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    /// Whole-repo file->file module dependency graph.
    RepoMap {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
    /// List source route registrations and optionally show mount edges.
    Routes(RoutesArgs),
    /// Compact deterministic project orientation over one cached nav build.
    Onboard {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long, default_value = "markdown", value_parser = ["markdown", "json"])]
        format: String,
        /// Create a new report file instead of writing to stdout; refuses overwrite.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    /// Whole-repo call-resolution telemetry.
    CallStats {
        #[arg(long)]
        repo: std::path::PathBuf,
        /// Emit deterministic JSONL custody for every raw call site.
        #[arg(long)]
        dump_sites: bool,
    },
    /// List prototype-capable JS/TS writes and their selector reads (unstable).
    ProtoWrites {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long, default_value = "text", value_parser = ["json", "text"])]
        format: String,
    },
    /// Whole-repo DataFlow confidence telemetry.
    DfgStats {
        #[arg(long)]
        repo: std::path::PathBuf,
        /// Emit deterministic JSONL custody for every labeled DataFlow edge.
        #[arg(long)]
        edges: bool,
    },
    /// Whole-repo interface-dispatch in-scope manifest (Phase-IP PR-2 §8a).
    InterfaceManifest {
        #[arg(long)]
        repo: std::path::PathBuf,
    },
    /// Whole-repo function inventory from the FunctionTable (Tier-A spec §2.3).
    Functions {
        #[arg(long)]
        repo: std::path::PathBuf,
        #[arg(long, default_value = "json", value_parser = ["text", "json"])]
        format: String,
    },
    /// Tier-2 forward taint reachability from source seeds, optionally to sink
    /// seeds. Omit `--sink` for frontier mode (no verdict, just the tainted
    /// frontier); pass one or more `--sink` for witness mode (per-sink
    /// Reached/NotReached/BoundaryExited/Sanitized verdicts + witness graph).
    /// Sanitized means a recognized sanitizer call is proven to sit ON the
    /// witness chain (not just present somewhere in the source function).
    TaintReaches {
        #[arg(long)]
        repo: std::path::PathBuf,
        /// `file:line` source seed, repeatable.
        #[arg(long = "source")]
        source: Vec<String>,
        /// `file:line` sink seed, repeatable. Omit for frontier mode.
        #[arg(long = "sink")]
        sink: Vec<String>,
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
}

#[derive(clap::Args, Debug)]
pub struct RoutesArgs {
    #[arg(long)]
    pub repo: PathBuf,
    /// Select a statically evidenced application or dispatcher instance.
    /// Use --entry=-app.js for a selector that starts with a hyphen.
    #[arg(long)]
    pub entry: Option<String>,
    #[arg(long)]
    pub mounts: bool,
    #[arg(long, value_enum, default_value = "text")]
    pub format: prism::navigation::routes::RouteFormat,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taint_context_options_map_every_field() {
        use crate::api::{TaintContextEdges, TaintContextMode, TaintContextOptions};

        let default = Cli::try_parse_from(["prism", "--list-algorithms"]).unwrap();
        assert_eq!(
            default.review.taint_context.options(),
            TaintContextOptions::default()
        );
        for command in [None, Some("targets")] {
            let cli = Cli::try_parse_from(["prism"].into_iter().chain(command).chain([
                "--repo",
                ".",
                "--diff",
                "example.diff",
                "--taint-context",
                "imports",
                "--taint-context-edges",
                "exact",
                "--taint-context-depth",
                "3",
                "--taint-context-max-files",
                "17",
            ]))
            .unwrap();
            let options = match cli.command {
                Some(Command::Targets(args)) => args.taint_context.options(),
                None => cli.review.taint_context.options(),
                _ => unreachable!(),
            };
            assert_eq!(options.mode, TaintContextMode::Imports);
            assert_eq!(options.edges, TaintContextEdges::Exact);
            assert_eq!(options.depth, 3);
            assert_eq!(options.max_files, 17);
        }
    }

    #[test]
    fn parse_diagram_cap_rejects_too_small() {
        assert!(parse_diagram_cap("0").is_err(), "0 must be rejected");
        assert!(parse_diagram_cap("1").is_err(), "1 must be rejected");
        assert!(parse_diagram_cap("2").is_err(), "2 must be rejected");
        assert!(parse_diagram_cap("3").is_err(), "3 must be rejected");
        assert!(parse_diagram_cap("4").is_ok(), "4 must be accepted");
        assert!(parse_diagram_cap("100").is_ok(), "100 must be accepted");
    }

    #[test]
    fn parse_diagram_cap_rejects_non_integer() {
        assert!(parse_diagram_cap("abc").is_err());
        assert!(parse_diagram_cap("-1").is_err());
        assert!(parse_diagram_cap("").is_err());
    }

    #[test]
    fn owner_cli_requires_paired_inputs_and_explicit_cache_bypass() {
        use clap::Parser;
        let query = ["callees", "--repo", ".", "--symbol", "run"];
        for flags in [
            vec!["--owner-config", "tsconfig.json"],
            vec!["--owner-compiler", "/compiler.js"],
            vec![
                "--owner-compiler",
                "/compiler.js",
                "--owner-config",
                "tsconfig.json",
            ],
            vec![
                "--no-cache",
                "--cache-dir",
                "/cache",
                "--owner-compiler",
                "/compiler.js",
                "--owner-config",
                "tsconfig.json",
            ],
        ] {
            assert!(
                Cli::try_parse_from(["prism", "nav"].into_iter().chain(flags).chain(query))
                    .is_err()
            );
        }
        let cli = Cli::try_parse_from(
            [
                "prism",
                "nav",
                "--no-cache",
                "--owner-compiler",
                "/compiler.js",
                "--owner-config",
                "tsconfig.json",
            ]
            .into_iter()
            .chain(query),
        )
        .unwrap();
        let Some(Command::Nav(nav)) = cli.command else {
            panic!("nav");
        };
        assert!(nav.owner.options().unwrap().is_some());
        assert!(OwnerArgs::default().options().unwrap().is_none());
        // `OwnerArgs` is `#[non_exhaustive]` across the crate boundary: no struct-update syntax.
        let mut incomplete = OwnerArgs::default();
        incomplete.owner_config = Some("tsconfig.json".into());
        assert!(incomplete.options().is_err());
    }

    #[test]
    fn diff_git_and_staged_cli_grammar_matrix() {
        // `--diff -` (stdin) on review and targets.
        let stdin_review = Cli::try_parse_from(["prism", "--repo", ".", "--diff", "-"]).unwrap();
        assert_eq!(
            stdin_review.review.diff.as_deref(),
            Some(std::path::Path::new("-"))
        );
        assert!(stdin_review.review.git.is_none());
        assert!(!stdin_review.review.staged);

        let stdin_targets =
            Cli::try_parse_from(["prism", "targets", "--repo", ".", "--diff", "-"]).unwrap();
        let Some(Command::Targets(t)) = stdin_targets.command else {
            panic!("targets");
        };
        assert_eq!(t.diff.as_deref(), Some(std::path::Path::new("-")));

        // `--git` without explicit value defaults to "HEAD", even when followed by another flag.
        let git_default =
            Cli::try_parse_from(["prism", "--repo", ".", "--git", "--algorithm", "absence"])
                .unwrap();
        assert_eq!(git_default.review.git.as_deref(), Some("HEAD"));
        assert_eq!(git_default.review.algorithm, "absence");

        // `--git <REV>` and `--staged --git <REV>`.
        let git_rev = Cli::try_parse_from(["prism", "--repo", ".", "--git", "HEAD~1"]).unwrap();
        assert_eq!(git_rev.review.git.as_deref(), Some("HEAD~1"));
        assert!(!git_rev.review.staged);

        let staged_only = Cli::try_parse_from(["prism", "--repo", ".", "--staged"]).unwrap();
        assert!(staged_only.review.git.is_none());
        assert!(staged_only.review.staged);

        let staged_rev =
            Cli::try_parse_from(["prism", "--repo", ".", "--staged", "--git", "main"]).unwrap();
        assert_eq!(staged_rev.review.git.as_deref(), Some("main"));
        assert!(staged_rev.review.staged);

        // `targets` supports `--git`, `--staged`, and `--inventory` combinations.
        let targets_git =
            Cli::try_parse_from(["prism", "targets", "--repo", ".", "--git", "HEAD~1"]).unwrap();
        let Some(Command::Targets(tg)) = targets_git.command else {
            panic!("targets");
        };
        assert_eq!(tg.git.as_deref(), Some("HEAD~1"));

        let targets_inv_git = Cli::try_parse_from([
            "prism",
            "targets",
            "--repo",
            ".",
            "--inventory",
            "python-deps",
            "--git",
        ])
        .unwrap();
        let Some(Command::Targets(tig)) = targets_inv_git.command else {
            panic!("targets");
        };
        assert_eq!(tig.git.as_deref(), Some("HEAD"));
        assert_eq!(tig.inventory.as_deref(), Some("python-deps"));

        // Conflicts and missing diff source rejections.
        for bad in [
            vec!["prism", "--repo", "."],
            vec!["prism", "--repo", ".", "--diff", "a.patch", "--git"],
            vec!["prism", "--repo", ".", "--diff", "a.patch", "--staged"],
            vec!["prism", "targets", "--repo", "."],
            vec![
                "prism", "targets", "--repo", ".", "--diff", "a.patch", "--git",
            ],
            vec![
                "prism", "targets", "--repo", ".", "--diff", "a.patch", "--staged",
            ],
        ] {
            assert!(
                Cli::try_parse_from(bad.clone()).is_err(),
                "expected clap rejection for {bad:?}"
            );
        }
    }
}
