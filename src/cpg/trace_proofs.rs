//! Walk-proof switches: an env-driven measurement knob that makes the taint trace walk refuse the
//! crossing hops a candidate I-walk rule would refuse (lane 8, DESIGN 5.2 (i)-(v) plus the two
//! return rules), so the sink-level recall cost of each rule, alone and combined, can be read off
//! the real trace-review sink lines.
//!
//! With return flow enabled, an unset `PRISM_TAINT_WALK_PROOFS_REAL` selects the framed walk.
//! The framed-walk summary and diagnostic counters are printed only when this variable explicitly
//! selects `return_flow`. Explicit values take precedence. Set it to `off` or the empty string for
//! the node-keyed walk with no real rules. `off` must stand alone.
//! With all switches off, walk output and the ledger match the old node-keyed default.
//! The build provenance embedded in the CPG cache can differ between builds.
//!
//! - `PRISM_TAINT_WALK_PROOFS_FILE=<path>`: JSON
//!   `{"version":1,"rules":{"<rule>":[{"relation":"CallDescent|ReturnFlow|ReturnInput",
//!   "from":"<key>","to":"<key>","root":"<key>"?}, ..]}}`. A key is the crossing ledger's
//!   `from=`/`to=`/`root=` value with its Debug quotes and escapes removed (the ledger prints each
//!   identity with `{:?}`) and its `#<digits>` node index dropped (`CodePropertyGraph::trace_key`);
//!   an absent `root` means the exclusion applies under every root.
//! - `PRISM_TAINT_WALK_PROOFS=<comma list>`: the rules switched ON, from `i,ii,iii,iv,v,
//!   return_flow,return_input` or `all`; unset or empty enables no filed rules.
//!
//! A switched-on rule refuses a filed hop exactly as a refused gate would (boundary record, ledger
//! line) with the reason of that rule: i NoMatchingSite, ii AmbiguousSite, iii NotExact,
//! iv UnprovenSlot, v AmbiguousSite, return_flow ReturnNotEnteredSite. A filed ReturnInput hop
//! under return_input is a cut (UnprovenReturnInput). A rule only matches hops of its own
//! relation (i..v: CallDescent, return_flow: ReturnFlow, return_input: ReturnInput), the first
//! matching rule in that order supplies the reason, and the descent gate cache never sees any of
//! it. The configuration is read, and validated, once per process when a walk starts (not only
//! when a hop reaches the hook); a value that is not UTF-8 is an error. When a switch is on, one
//! stderr line `taint-walk-proofs rule=<r> kept=<n> dropped_relation_mismatch=<m>` per
//! switched-on rule reports the filed entries kept and those dropped for a relation other than
//! the rule's. A misconfiguration (switches without a file, an unreadable or malformed file, an unknown
//! rule, a switched-on rule the file lacks) panics naming the variable: a measurement that is
//! misconfigured must not look like a clean baseline.
//!
//! Real proofs (lane 8 I-walk, `walk_proofs/`): `PRISM_TAINT_WALK_PROOFS_REAL=<rules>` applies the
//! walk's own proof of each listed rule instead of a filed exclusion. Spellings mirror the offline
//! replay's arms: a comma list of `i`, `ii`, ..., `i-v` (i to v) or `all`; a trailing `+unknown`
//! also refuses a crossing the proof cannot decide (fail closed), otherwise only a proved
//! refusal refuses. The element fence (a local cut) runs only with `iv,fence`. A rule
//! named in both this variable and `PRISM_TAINT_WALK_PROOFS` is a misconfiguration. With a real
//! rule on, a crossing whose endpoint files the walk's view does not hold (a graph-only entry)
//! is refused `no_matching_site`; local flow is untouched.
//! `PRISM_TAINT_WALK_PROOFS_REAL=return_flow` (bare, or with `return_input` in either order)
//! selects the framed walk with the frame rule: a return is admitted only into the call the walk's
//! stack of descents entered (`trace_frames.rs`). It is no rule of the list (it refuses nothing
//! through the verdict hook and fences no self-call); every other combination with `return_flow`
//! (`i`..`v`, `i-v`, `fence`, `all`, `+unknown`, a repeat) keeps the not-implemented error. With
//! compare mode or an active filed `return_flow` rule it is a configuration error. When REAL is
//! unset, either conflict keeps the node-keyed walk and prints one stderr line with the reasons.
//! Other compatible filed rules still run. Rules i to v, `return_input`, `fence`, `+unknown`,
//! filed proofs and compare mode all require explicit switches.
//! `PRISM_TAINT_WALK_PROOFS_COMPARE=1` prints
//! for every crossing the base gate admitted one stderr line per compared rule (rules `i` to `v`;
//! `return_input` has no compare mode),
//! `taint-walk-proof-compare rule=<r> relation=<R> from=<key> to=<key> root=<key>
//! verdict=proved|refused|unknown|unsupported reason=<r> family=<f>` (keys as the crossing
//! ledger prints them). A ReturnFlow crossing prints `relation=ReturnFlow verdict=unsupported
//! family=return_proofs_pending` until the return proofs land. `+unknown` with no rule is a
//! misconfiguration (panics naming the variable). With a real rule on, a recursive Use binding
//! (an actual of a self-call bound straight to a read of the same owner) is refused
//! `self_param`, as the self-call descent it is.
//!
//! Scope: the primary and bypass walks (`taint_trace_from_root`, used by trace-review and
//! navigation). The legacy flat taint walk of the default review is intentionally NOT affected.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::OnceLock;

use petgraph::graph::NodeIndex;
use serde::Deserialize;

use super::walk_proofs::{self, ProofCtx, Verdict};
use super::{CodePropertyGraph, LossReason, Relation, SameLineOrderView};

const SWITCHES: &str = "PRISM_TAINT_WALK_PROOFS";
const FILE: &str = "PRISM_TAINT_WALK_PROOFS_FILE";
const REAL: &str = "PRISM_TAINT_WALK_PROOFS_REAL";
const COMPARE: &str = "PRISM_TAINT_WALK_PROOFS_COMPARE";
const COMPARE_LINE: &str = "taint-walk-proof-compare ";
const SUMMARY: &str = "taint-walk-proofs ";

/// A variable's value; unset is `None`, a value that is not UTF-8 is an error naming it.
fn utf8(name: &str, value: Option<OsString>) -> Result<Option<String>, String> {
    value
        .map(|value| {
            value
                .into_string()
                .map_err(|_| format!("{name}: the value is not valid UTF-8"))
        })
        .transpose()
}

#[cfg(test)]
thread_local! {
    /// A test-installed configuration that stands in for the process-wide one on this thread.
    static OVERRIDE: std::cell::RefCell<Option<Option<std::rc::Rc<WalkProofs>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `f` with the test-installed configuration (`None` meaning every switch off) in place of
/// the process-wide one, then restores what was there.
#[cfg(test)]
pub(super) fn with_walk_proofs<R>(proofs: Option<WalkProofs>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Option<std::rc::Rc<WalkProofs>>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let _restore =
        Restore(OVERRIDE.with(|slot| slot.borrow_mut().replace(proofs.map(std::rc::Rc::new))));
    f()
}

/// The configuration in force: the process-wide one (or, in tests, the thread's override).
fn with_proofs<R>(f: impl FnOnce(Option<&WalkProofs>) -> R) -> R {
    #[cfg(test)]
    if let Some(installed) = OVERRIDE.with(|slot| slot.borrow().clone()) {
        return f(installed.as_deref());
    }
    f(WalkProofs::global())
}

/// Reads the configuration now (once per process) so a misconfiguration panics at walk entry
/// even if no hop ever reaches the hook; one `Option` test when off.
pub(super) fn check_walk_proofs() {
    with_proofs(|_| ());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rule {
    I,
    Ii,
    Iii,
    Iv,
    V,
    ReturnFlow,
    ReturnInput,
}

impl Rule {
    const ALL: [Rule; 7] = [
        Rule::I,
        Rule::Ii,
        Rule::Iii,
        Rule::Iv,
        Rule::V,
        Rule::ReturnFlow,
        Rule::ReturnInput,
    ];

    /// Whether the walk computes this rule's proof itself (`PRISM_TAINT_WALK_PROOFS_REAL`).
    fn implemented(self) -> bool {
        matches!(
            self,
            Rule::I | Rule::Ii | Rule::Iii | Rule::Iv | Rule::V | Rule::ReturnInput
        )
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Rule::I => "i",
            Rule::Ii => "ii",
            Rule::Iii => "iii",
            Rule::Iv => "iv",
            Rule::V => "v",
            Rule::ReturnFlow => "return_flow",
            Rule::ReturnInput => "return_input",
        }
    }

    fn reason(self) -> LossReason {
        match self {
            Rule::I => LossReason::NoMatchingSite,
            Rule::Ii | Rule::V => LossReason::AmbiguousSite,
            Rule::Iii => LossReason::NotExact,
            Rule::Iv => LossReason::UnprovenSlot,
            Rule::ReturnFlow => LossReason::ReturnNotEnteredSite,
            Rule::ReturnInput => LossReason::UnprovenReturnInput,
        }
    }

    /// The only hop relation this rule can match.
    fn relation(self) -> Relation {
        match self {
            Rule::ReturnFlow => Relation::ReturnFlow,
            Rule::ReturnInput => Relation::ReturnInput,
            _ => Relation::CallDescent,
        }
    }

    fn parse(name: &str) -> Option<Rule> {
        Rule::ALL.into_iter().find(|rule| rule.name() == name)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileModel {
    version: u32,
    rules: BTreeMap<String, Vec<EntryModel>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryModel {
    relation: RelationModel,
    from: String,
    to: String,
    root: Option<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
enum RelationModel {
    CallDescent,
    ReturnFlow,
    ReturnInput,
}

impl RelationModel {
    fn relation(self) -> Relation {
        match self {
            Self::CallDescent => Relation::CallDescent,
            Self::ReturnFlow => Relation::ReturnFlow,
            Self::ReturnInput => Relation::ReturnInput,
        }
    }
}

/// `(from, to, root)`; the relation is the rule's own.
type Exclusion = (String, String, Option<String>);

/// A switched-on rule, its filed exclusions, and how many filed entries of another relation
/// than the rule's were dropped at load.
#[derive(Debug)]
struct RuleSet {
    rule: Rule,
    entries: BTreeSet<Exclusion>,
    dropped: usize,
}

impl RuleSet {
    /// Does a filed exclusion name this hop, under this root or under every root?
    fn contains(&self, from: &str, to: &str, root: &str) -> bool {
        let hop = |root| (from.to_owned(), to.to_owned(), root);
        self.entries.contains(&hop(None)) || self.entries.contains(&hop(Some(root.to_owned())))
    }
}

/// The switched-on rules and their filed exclusions.
#[derive(Debug)]
pub(super) struct WalkProofs {
    rules: Vec<RuleSet>,
    pub(super) real: RealRules,
    compare: bool,
}

/// The rules whose proof the walk computes, and whether an undecided proof also refuses.
#[derive(Debug, Default)]
pub(super) struct RealRules {
    pub(super) rules: BTreeSet<Rule>,
    /// `return_flow` selects the framed walk separately from `rules`.
    frames: Option<FrameSelection>,
    unknown: bool,
    fence: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum FrameSelection {
    Default,
    Explicit,
}

/// `<rules>[,fence][+unknown]` of `PRISM_TAINT_WALK_PROOFS_REAL`; every rule must be implemented,
/// except that bare `return_flow` (alone or with `return_input`) selects the framed walk.
fn parse_real(value: Option<&str>) -> Result<RealRules, String> {
    let value = value.unwrap_or_default().trim();
    let (list, unknown) = value
        .strip_suffix("+unknown")
        .map_or((value, false), |list| (list, true));
    let items: Vec<&str> = list
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    match items.as_slice() {
        ["off"] if !unknown => return Ok(RealRules::default()),
        items if items.contains(&"off") => {
            return Err(format!("{REAL}: `off` must be used alone"));
        }
        _ => {}
    }
    let mut rules = BTreeSet::new();
    let mut fence = false;
    for &item in &items {
        match item {
            "fence" => fence = true,
            "all" => rules.extend(Rule::ALL),
            "i-v" => rules.extend(&Rule::ALL[..5]),
            _ => {
                rules.insert(Rule::parse(item).ok_or_else(|| {
                    format!("{REAL}: unknown rule `{item}` (expected i, ii, iii, iv, v, return_flow, return_input, i-v or all, optionally followed by +unknown)")
                })?);
            }
        }
    }
    // Bare `return_flow` selects the framed walk; it composes with `return_input` alone (either
    // order, each once). Any other list naming it keeps the not-implemented error below.
    let frames = !unknown
        && !fence
        && matches!(
            items.as_slice(),
            ["return_flow"] | ["return_flow", "return_input"] | ["return_input", "return_flow"]
        );
    if frames {
        rules.remove(&Rule::ReturnFlow);
    }
    if let Some(rule) = rules.iter().find(|rule| !rule.implemented()) {
        return Err(format!(
            "{REAL}: rule `{}` is not implemented in this binary",
            rule.name()
        ));
    }
    if unknown && rules.is_empty() {
        return Err(format!(
            "{REAL}: `+unknown` needs at least one rule before it (got `{value}`)"
        ));
    }
    if fence && !rules.contains(&Rule::Iv) {
        return Err(format!("{REAL}: `fence` needs `iv` (got `{value}`)"));
    }
    Ok(RealRules {
        unknown,
        rules,
        frames: frames.then_some(FrameSelection::Explicit),
        fence,
    })
}

/// `PRISM_TAINT_WALK_PROOFS_COMPARE`: `1` on, unset, empty or `0` off.
fn parse_compare(value: Option<&str>) -> Result<bool, String> {
    match value.map(str::trim) {
        None | Some("") | Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(other) => Err(format!("{COMPARE}: expected 1 or 0, got `{other}`")),
    }
}

/// The rules a switch list turns on; empty when it is unset, blank or only separators.
fn parse_switches(switches: Option<&str>) -> Result<BTreeSet<Rule>, String> {
    let mut on = BTreeSet::new();
    for item in switches
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        if item == "all" {
            on.extend(Rule::ALL);
        } else {
            on.insert(Rule::parse(item).ok_or_else(|| {
                format!("{SWITCHES}: unknown rule `{item}` (expected i, ii, iii, iv, v, return_flow, return_input or all)")
            })?);
        }
    }
    Ok(on)
}

impl WalkProofs {
    /// Configuration for filed proofs alone. Errors name the variable.
    pub(super) fn from_parts(
        file_text: Option<&str>,
        switches: Option<&str>,
    ) -> Result<Option<Self>, String> {
        Self::from_parts_real(file_text, switches, Some("off"), false)
    }

    /// Parse the filed and real rules and apply the return-flow default when compatible.
    pub(super) fn from_parts_real(
        file_text: Option<&str>,
        switches: Option<&str>,
        real: Option<&str>,
        compare: bool,
    ) -> Result<Option<Self>, String> {
        let on = parse_switches(switches)?;
        let use_default = real.is_none() && !compare && !on.contains(&Rule::ReturnFlow);
        let mut real = parse_real(real)?;
        if use_default {
            real.frames = Some(FrameSelection::Default);
        }
        let frames = real.frames.is_some();
        if frames && compare {
            return Err(format!(
                "{COMPARE} with {REAL} naming `return_flow`: the framed walk has no compare mode; unset one of them"
            ));
        }
        let framed = frames.then_some(Rule::ReturnFlow);
        let clash = on.intersection(&real.rules).next().copied();
        if let Some(rule) = clash.or(framed.filter(|rule| on.contains(rule))) {
            return Err(format!(
                "{REAL} and {SWITCHES} both switch rule `{}` on",
                rule.name()
            ));
        }
        if on.is_empty() && real.rules.is_empty() && !frames && !compare {
            return Ok(None);
        }
        if on.is_empty() {
            return Ok(Some(Self {
                rules: Vec::new(),
                real,
                compare,
            }));
        }
        let text = file_text.ok_or_else(|| {
            format!("{SWITCHES} is set but {FILE} is not: the walk proofs need their file")
        })?;
        let model: FileModel =
            serde_json::from_str(text).map_err(|error| format!("{FILE}: malformed: {error}"))?;
        if model.version != 1 {
            return Err(format!(
                "{FILE}: unsupported version {} (expected 1)",
                model.version
            ));
        }
        if let Some(name) = model.rules.keys().find(|name| Rule::parse(name).is_none()) {
            return Err(format!("{FILE}: unknown rule `{name}`"));
        }
        let mut rules = Vec::new();
        for rule in on {
            let entries = model.rules.get(rule.name()).ok_or_else(|| {
                format!(
                    "{SWITCHES} switches rule `{}` on but {FILE} has no such rule",
                    rule.name()
                )
            })?;
            // An entry of another relation than the rule's can never match a hop of it.
            let kept: BTreeSet<Exclusion> = entries
                .iter()
                .filter(|entry| entry.relation.relation() == rule.relation())
                .map(|e| (e.from.clone(), e.to.clone(), e.root.clone()))
                .collect();
            let dropped = entries
                .iter()
                .filter(|entry| entry.relation.relation() != rule.relation())
                .count();
            rules.push(RuleSet {
                rule,
                entries: kept,
                dropped,
            });
        }
        Ok(Some(Self {
            rules,
            real,
            compare,
        }))
    }

    /// Load filed proofs alone from the given environment values.
    pub(super) fn from_env_values(
        file: Option<OsString>,
        switches: Option<OsString>,
    ) -> Result<Option<Self>, String> {
        Self::from_env(file, switches, Some("off".into()), None)
    }

    /// Load proofs from the environment. The file is read only when a filed rule is active.
    /// A misconfiguration returns an error naming the variable.
    pub(super) fn from_env(
        file: Option<OsString>,
        switches: Option<OsString>,
        real: Option<OsString>,
        compare: Option<OsString>,
    ) -> Result<Option<Self>, String> {
        let switches = utf8(SWITCHES, switches)?;
        let real = utf8(REAL, real)?;
        let compare = parse_compare(utf8(COMPARE, compare)?.as_deref())?;
        let on = parse_switches(switches.as_deref())?;
        // The file path is decoded and read only when a rule is on, exactly as `from_parts`
        // decides: off, a stray FILE value (even a non-UTF-8 one) is inert.
        let text = match utf8(FILE, file.filter(|_| !on.is_empty()))? {
            Some(path) => Some(
                std::fs::read_to_string(&path)
                    .map_err(|error| format!("{FILE}: cannot read {path}: {error}"))?,
            ),
            None => None,
        };
        Self::from_parts_real(
            text.as_deref(),
            switches.as_deref(),
            real.as_deref(),
            compare,
        )
    }

    /// One line per switched-on rule: the filed entries kept, and those dropped because their
    /// relation is not the rule's.
    pub(super) fn summary(&self) -> String {
        let mut lines: String = self
            .rules
            .iter()
            .map(|set| {
                format!(
                    "{SUMMARY}rule={} kept={} dropped_relation_mismatch={}\n",
                    set.rule.name(),
                    set.entries.len(),
                    set.dropped
                )
            })
            .collect();
        let explicit_frames = self.real.frames == Some(FrameSelection::Explicit);
        if !self.real.rules.is_empty() || explicit_frames || self.compare {
            let mut rules: Vec<_> = self.real.rules.iter().map(|rule| rule.name()).collect();
            rules.extend(explicit_frames.then_some("return_flow"));
            lines.push_str(&format!(
                "{SUMMARY}real={} unknown={} compare={}{}\n",
                rules.join(","),
                self.real.unknown,
                self.compare,
                if self.real.fence { " fence=true" } else { "" }
            ));
        }
        lines
    }

    /// Load filed proofs alone and print their summary to stderr.
    pub(super) fn load(file: Option<OsString>, switches: Option<OsString>) -> Option<Self> {
        Self::load_env(file, switches, Some("off".into()), None)
    }

    /// Load the configuration and print its diagnostics. Panics on a misconfiguration.
    pub(super) fn load_env(
        file: Option<OsString>,
        switches: Option<OsString>,
        real: Option<OsString>,
        compare: Option<OsString>,
    ) -> Option<Self> {
        let use_default = real.is_none();
        let proofs = Self::from_env(file, switches, real, compare)
            .unwrap_or_else(|message| panic!("{message}"));
        if let Some(proofs) = &proofs {
            // A diagnostic only: it has no bearing on the walk.
            let mut stderr = std::io::stderr().lock();
            if use_default && proofs.real.frames.is_none() {
                let mut reasons = Vec::new();
                if proofs.compare {
                    reasons.push(format!("{COMPARE}=1"));
                }
                if proofs.rules.iter().any(|set| set.rule == Rule::ReturnFlow) {
                    reasons.push(format!("{SWITCHES} enables filed `return_flow`"));
                }
                let _ = writeln!(
                    stderr,
                    "{SUMMARY}default return_flow not applied: {}",
                    reasons.join(" and ")
                );
            }
            let _ = stderr.write_all(proofs.summary().as_bytes());
        }
        proofs
    }

    /// The process-wide proofs, read once; panics on a misconfiguration.
    pub(super) fn global() -> Option<&'static WalkProofs> {
        static PROOFS: OnceLock<Option<WalkProofs>> = OnceLock::new();
        PROOFS
            .get_or_init(|| {
                Self::load_env(
                    std::env::var_os(FILE),
                    std::env::var_os(SWITCHES),
                    std::env::var_os(REAL),
                    std::env::var_os(COMPARE),
                )
            })
            .as_ref()
    }

    /// The reason the first switched-on rule filing this hop refuses it with.
    pub(super) fn refusal_for_keys(
        &self,
        relation: Relation,
        from: &str,
        to: &str,
        root: &str,
    ) -> Option<LossReason> {
        self.rules
            .iter()
            .filter(|set| set.rule.relation() == relation)
            .find(|set| set.contains(from, to, root))
            .map(|set| set.rule.reason())
    }
}

impl WalkProofs {
    /// The reason the first switched-on rule, in rule order, refuses the hop: a filed rule by its
    /// exclusions, a real rule by its proof. Compare mode prints first and never refuses.
    fn verdicts(
        &self,
        cpg: &CodePropertyGraph,
        ctx: &mut ProofCtx<'_>,
        relation: Relation,
        (from, to, root): (NodeIndex, NodeIndex, NodeIndex),
    ) -> Option<LossReason> {
        if self.compare {
            match relation {
                Relation::CallDescent => self.print_compare(cpg, ctx, (from, to, root)),
                Relation::ReturnFlow => Self::print_compare_return(cpg, (from, to, root)),
                _ => {}
            }
        }
        let crossing = matches!(relation, Relation::CallDescent | Relation::ReturnFlow);
        for rule in Rule::ALL {
            if let Some(set) = self.rules.iter().find(|set| set.rule == rule) {
                if rule.relation() == relation
                    && set.contains(
                        &cpg.trace_key(from),
                        &cpg.trace_key(to),
                        &cpg.trace_key(root),
                    )
                {
                    return Some(rule.reason());
                }
            } else if self.real.rules.contains(&rule) && (crossing || rule == Rule::ReturnInput) {
                // A crossing no parsed file can vouch for is refused, whatever the rule. A
                // return hop is no crossing: with no file the proof is just Unknown.
                if crossing && rule != Rule::ReturnInput && ctx.evidence(cpg, from, to).is_none() {
                    return Some(LossReason::NoMatchingSite);
                }
                if rule.relation() != relation {
                    continue;
                }
                match walk_proofs::prove_for_root(rule, cpg, ctx, relation, (from, to, root)) {
                    Verdict::Proved(_) => {}
                    Verdict::VersionProved(_) => {}
                    Verdict::Refused(reason, _) => return Some(reason),
                    Verdict::Unknown(_) if self.real.unknown => {
                        return Some(if rule == Rule::ReturnInput {
                            rule.reason()
                        } else {
                            LossReason::NoMatchingSite
                        })
                    }
                    Verdict::Unknown(_) => {}
                }
            }
        }
        None
    }

    /// One stderr line per compared rule (every implemented rule but `return_input`, which has no
    /// compare mode) for an accepted return crossing. The walk has no
    /// proof for the return relation yet (it needs relation-aware records), so the verdict is
    /// an explicit `unsupported`, never a silent gap in the table.
    fn print_compare_return(
        cpg: &CodePropertyGraph,
        (from, to, root): (NodeIndex, NodeIndex, NodeIndex),
    ) {
        let keys = format!(
            "from={:?} to={:?} root={:?}",
            cpg.trace_key(from),
            cpg.trace_key(to),
            cpg.trace_key(root)
        );
        for rule in Rule::ALL
            .into_iter()
            .filter(|rule| rule.implemented() && *rule != Rule::ReturnInput)
        {
            let _ = writeln!(
                std::io::stderr().lock(),
                "{COMPARE_LINE}rule={} relation=ReturnFlow {keys} verdict=unsupported reason=- family=return_proofs_pending",
                rule.name()
            );
        }
    }

    /// One stderr line per compared rule (every implemented rule but `return_input`, which has no
    /// compare mode): its verdict for a crossing the base gate admitted.
    fn print_compare(
        &self,
        cpg: &CodePropertyGraph,
        ctx: &mut ProofCtx<'_>,
        (from, to, root): (NodeIndex, NodeIndex, NodeIndex),
    ) {
        let keys = format!(
            "from={:?} to={:?} root={:?}",
            cpg.trace_key(from),
            cpg.trace_key(to),
            cpg.trace_key(root)
        );
        for rule in Rule::ALL
            .into_iter()
            .filter(|rule| rule.implemented() && *rule != Rule::ReturnInput)
        {
            let verdict = walk_proofs::prove_for_root(
                rule,
                cpg,
                ctx,
                Relation::CallDescent,
                (from, to, root),
            );
            let (kind, reason, family) = verdict.describe();
            // A diagnostic only: it has no bearing on the walk, including when stderr is closed.
            let _ = writeln!(
                std::io::stderr().lock(),
                "{COMPARE_LINE}rule={} relation=CallDescent {keys} verdict={kind} reason={reason} family={family}",
                rule.name()
            );
        }
    }
}

impl CodePropertyGraph {
    pub(super) fn go_entry_needs_conservative_search(&self) -> bool {
        with_proofs(|proofs| {
            proofs.is_some_and(|p| {
                p.real.fence || p.real.rules.iter().any(|r| *r != Rule::ReturnInput)
            })
        })
    }

    /// With a real rule on, the crossing kind of a recursive Use binding the ordinary crossing
    /// test does not see (a graph-only guarantee DESIGN 5.2 needs: such a hop is a
    /// `self_param` exit, never local flow). `None` (one `Option` test) when no real rule is
    /// on, so the walk without one is exactly main's.
    pub(super) fn walk_proof_self_binding(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        relation: Relation,
    ) -> Option<super::BoundaryKind> {
        with_proofs(|proofs| {
            // `return_input` alone has no self-call fence: that is rule (i)'s business.
            proofs.filter(|proofs| {
                proofs
                    .real
                    .rules
                    .iter()
                    .any(|rule| *rule != Rule::ReturnInput)
            })?;
            self.is_recursive_use_binding(from, to, relation)
                .then_some(super::BoundaryKind::SelfFunctionParam)
        })
    }

    /// Whether the walk uses the framed state: `return_flow` real with return flow on.
    pub(super) fn walk_proof_frames(mode: super::ReturnFlowMode) -> bool {
        mode == super::ReturnFlowMode::On
            && with_proofs(|proofs| proofs.is_some_and(|proofs| proofs.real.frames.is_some()))
    }

    /// Whether `return_flow` was explicitly selected and emits per-root diagnostics.
    pub(super) fn walk_proof_frame_diagnostics() -> bool {
        with_proofs(|proofs| {
            proofs.is_some_and(|proofs| proofs.real.frames == Some(FrameSelection::Explicit))
        })
    }

    /// Whether the depth-zero CFG test maps a `ReturnValue` target to its return line: only
    /// with `return_input` real.
    pub(super) fn walk_proof_maps_return_values(&self) -> bool {
        with_proofs(|proofs| {
            proofs.is_some_and(|proofs| proofs.real.rules.contains(&Rule::ReturnInput))
        })
    }

    /// With `iv,fence` real, the reason the element fence cuts the local hop `node -> next` out of
    /// a rest Def entered by `incoming` (a local cut, not a crossing). `None` (one test) when off.
    pub(super) fn walk_proof_element_fence(
        &self,
        view: Option<&dyn SameLineOrderView>,
        incoming: Option<(NodeIndex, Relation)>,
        (node, next): (NodeIndex, NodeIndex),
    ) -> Option<LossReason> {
        with_proofs(|proofs| {
            let proofs = proofs.filter(|p| p.real.fence && p.real.rules.contains(&Rule::Iv))?;
            match walk_proofs::element_fence(self, view?, incoming?, node, next)? {
                Verdict::Refused(reason, _) => Some(reason),
                Verdict::Unknown(_) if proofs.real.unknown => Some(LossReason::UnprovenSlot),
                _ => None,
            }
        })
    }

    /// The reason a switched-on walk-proof rule (filed or real) refuses the hop `from -> to`
    /// under `root`; `None` (one `Option` test) when no switch is on.
    pub(super) fn walk_proof_verdicts(
        &self,
        ctx: &mut ProofCtx<'_>,
        relation: Relation,
        from: NodeIndex,
        to: NodeIndex,
        root: NodeIndex,
    ) -> Option<LossReason> {
        with_proofs(|proofs| proofs?.verdicts(self, ctx, relation, (from, to, root)))
    }
}
