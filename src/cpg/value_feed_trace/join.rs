//! Joining the FEEDS relation of a file to the graph's Variable nodes (brief 7.1 to 7.3, DESIGN
//! 4.2(b)). Python and Go nodes are keyed by (owner, line, path), so a node stands for every
//! occurrence of its path's base on its line inside its owner (pin C1); a JS-family node with a
//! non-empty span stands for the occurrences inside it.
use super::nodes::{spells, unknown_key, vars, verdict_key, LineKey, Var};
use super::{FileSummary, PairRecord};
use crate::ast::value_feed::FileFeeds;
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgNode};
use crate::languages::write_sites::{
    self, FeedRole, FeedVerdict, KindClass, NotFeedsReason, RoleSet, UNKNOWN_CALLBACK,
};
use petgraph::graph::NodeIndex;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

pub(super) struct FileJoin<'a> {
    pub summary: FileSummary,
    pub pairs: Vec<PairRecord>,
    pub across: Vec<(NodeIndex, NodeIndex, FeedRole)>,
    pub same_line: Vec<(NodeIndex, NodeIndex)>,
    parsed: &'a ParsedFile,
}

fn bump(summary: &mut FileSummary, block: &str, key: impl Into<String>, by: u64) {
    if by == 0 {
        return;
    }
    *summary
        .blocks
        .entry(block.to_string())
        .or_default()
        .entry(key.into())
        .or_default() += by;
}

impl<'a> FileJoin<'a> {
    pub(super) fn run(
        cpg: &CodePropertyGraph,
        file: &str,
        parsed: &'a ParsedFile,
        feeds: &FileFeeds,
    ) -> Self {
        let mut join = FileJoin {
            summary: FileSummary {
                language: format!("{:?}", parsed.language).to_lowercase(),
                blocks: BTreeMap::new(),
            },
            pairs: Vec::new(),
            across: Vec::new(),
            same_line: Vec::new(),
            parsed,
        };
        let (uses, defs) = vars(cpg, file);
        let ctx = Ctx::new(cpg, file, parsed, feeds, &uses, &defs);
        join.classify_pairs(&ctx);
        join.feeds_by_site(&ctx);
        for (key, counts) in feeds.occurrence_counts(parsed) {
            for (stat, n) in counts {
                bump(&mut join.summary, "occurrences", format!("{key}.{stat}"), n);
            }
        }
        join
    }

    fn text(&self, span: &Range<usize>) -> &'a str {
        self.parsed.source.get(span.clone()).unwrap_or("")
    }
}

struct Ctx<'c, 'g> {
    parsed: &'c ParsedFile,
    feeds: &'c FileFeeds,
    uses: &'c [Var<'g>],
    defs: &'c [Var<'g>],
    owner_ranges: BTreeMap<(&'g str, usize), Range<usize>>,
    exact: bool,
    /// Uses and Defs by (line, base).
    use_at: BTreeMap<(usize, &'g str), Vec<usize>>,
    def_at: BTreeMap<(usize, &'g str), Vec<usize>>,
    /// Defs with a non-empty span, by span; targets by their base span. A Python formal's Def sits on
    /// the function's first line with the formal's own bytes, which a multi-line signature puts on a
    /// later line, so a Def also maps to the target whose base has exactly its bytes.
    def_by_span: BTreeMap<(usize, usize), Vec<usize>>,
    target_by_base: BTreeMap<(usize, usize), Vec<(u32, u32)>>,
    /// alias name -> names it may alias (a site `a = b` with one name target and a bare-name value).
    aliases: BTreeMap<&'c str, BTreeSet<&'c str>>,
}

impl<'c, 'g> Ctx<'c, 'g> {
    fn new(
        cpg: &'g CodePropertyGraph,
        file: &str,
        parsed: &'c ParsedFile,
        feeds: &'c FileFeeds,
        uses: &'c [Var<'g>],
        defs: &'c [Var<'g>],
    ) -> Self {
        let whole = 0..parsed.source.len();
        let mut owner_ranges = BTreeMap::new();
        for v in uses.iter().chain(defs) {
            owner_ranges.entry(v.owner).or_insert_with(|| {
                let key = crate::anon_owner::owner_key(file, v.owner.0, v.owner.1);
                match cpg
                    .func_index
                    .get(&key)
                    .and_then(|i| cpg.graph.node_weight(*i))
                {
                    Some(CpgNode::Function {
                        start_byte,
                        end_byte,
                        ..
                    }) if *end_byte > 0 => *start_byte..*end_byte,
                    _ => whole.clone(),
                }
            });
        }
        let mut use_at: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, u) in uses.iter().enumerate() {
            use_at.entry((u.line, u.base)).or_default().push(i);
        }
        let mut def_at: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, d) in defs.iter().enumerate() {
            def_at.entry((d.line, d.base)).or_default().push(i);
        }
        let mut def_by_span: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, d) in defs.iter().enumerate() {
            if !d.span.is_empty() {
                def_by_span
                    .entry((d.span.start, d.span.end))
                    .or_default()
                    .push(i);
            }
        }
        let mut target_by_base: BTreeMap<_, Vec<(u32, u32)>> = BTreeMap::new();
        for (si, site) in feeds.sites.iter().enumerate() {
            for (ti, target) in site.targets.iter().enumerate() {
                if let Some(b) = &target.base {
                    target_by_base
                        .entry((b.start, b.end))
                        .or_default()
                        .push((si as u32, ti as u32));
                }
            }
        }
        let text = |s: &Range<usize>| parsed.source.get(s.clone()).unwrap_or("");
        let mut aliases: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for site in &feeds.sites {
            if site.targets.len() != 1 {
                continue;
            }
            let (Some(base), Some(g)) = (&site.targets[0].base, site.targets[0].group) else {
                continue;
            };
            let Some(reads) = site.groups.get(g as usize) else {
                continue;
            };
            let feeding: Vec<_> = reads
                .iter()
                .filter(|r| matches!(r.verdict, FeedVerdict::Feeds(_)))
                .collect();
            if let [only] = feeding.as_slice() {
                if only.verdict == FeedVerdict::Feeds(FeedRole::Copy)
                    && site.targets[0].span == *base
                {
                    aliases
                        .entry(text(base))
                        .or_default()
                        .insert(text(&only.span));
                }
            }
        }
        Self {
            parsed,
            feeds,
            uses,
            defs,
            owner_ranges,
            exact: parsed.language.is_js_family(),
            use_at,
            def_at,
            def_by_span,
            target_by_base,
            aliases,
        }
    }

    fn text(&self, span: &Range<usize>) -> &'c str {
        self.parsed.source.get(span.clone()).unwrap_or("")
    }

    fn owner_range(&self, v: &Var<'_>) -> Range<usize> {
        self.owner_ranges
            .get(&v.owner)
            .cloned()
            .unwrap_or(0..self.parsed.source.len())
    }

    /// Tokens(U): the name tokens on U's line inside its owner whose text is U's base.
    fn tokens(&self, u: &Var<'_>) -> Vec<Range<usize>> {
        let range = self.owner_range(u);
        self.feeds
            .tokens_on_line(u.line)
            .iter()
            .filter(|t| range.start <= t.start && t.end <= range.end)
            .filter(|t| self.text(t) == u.base)
            .filter(|t| {
                !self.exact || u.span.is_empty() || (u.span.start <= t.start && t.end <= u.span.end)
            })
            .cloned()
            .collect()
    }

    /// Targets(D): (site, target) starting on D's line inside its owner whose base text is D's, and
    /// the target whose base has exactly D's bytes (a formal of a multi-line signature).
    fn targets(&self, d: &Var<'_>) -> Vec<(u32, u32)> {
        let range = self.owner_range(d);
        let mut out: Vec<(u32, u32)> = self
            .feeds
            .targets_on_line(d.line)
            .iter()
            .copied()
            .filter(|&(s, t)| {
                let Some(target) = self.feeds.site(s).and_then(|w| w.targets.get(t as usize))
                else {
                    return false;
                };
                let Some(base) = &target.base else {
                    return false;
                };
                let inside = range.start <= target.span.start && target.span.start <= range.end;
                let exact_ok = !self.exact
                    || d.span.is_empty()
                    || [&target.span, base]
                        .iter()
                        .any(|s| s.start <= d.span.start && d.span.end <= s.end);
                inside && exact_ok && self.text(base) == d.base
            })
            .collect();
        if !d.span.is_empty() && self.text(&d.span) == d.base {
            for &st in self
                .target_by_base
                .get(&(d.span.start, d.span.end))
                .into_iter()
                .flatten()
            {
                if range.start <= d.span.start && d.span.end <= range.end && !out.contains(&st) {
                    out.push(st);
                }
            }
        }
        out
    }

    /// `<origin>` of a Def no site explains (brief 7.2, pin A10).
    fn origin(&self, d: &Var<'_>) -> String {
        if d.span.is_empty() {
            return "zero_width".into();
        }
        if !spells(self.text(&d.span), d.base) {
            return "text_mismatch".into();
        }
        let root = self.parsed.tree.root_node();
        let table = write_sites::table(self.parsed.language);
        let mut node = root.descendant_for_byte_range(d.span.start, d.span.end);
        while let Some(n) = node {
            let class = table.and_then(|t| t.class_of(n.kind()));
            if matches!(
                class,
                Some(KindClass::Site | KindClass::BindingUnmodelled | KindClass::Statement)
            ) {
                return n.kind().to_string();
            }
            node = n.parent();
        }
        "none".into()
    }

    /// An explained Def that an alias twin may share (design review round 2): its line also holds a
    /// target spelled as a name that some site of the file copies from the Def's base (`t = src`), and
    /// the producer mints a twin `Def(src)` at such a target. A heuristic upper bound, trace only.
    fn ambiguous(&self, d: &Var<'_>) -> bool {
        if self.targets(d).is_empty() {
            return false; // unexplained already: no genuine write to share with
        }
        let range = self.owner_range(d);
        self.feeds.targets_on_line(d.line).iter().any(|&(s, t)| {
            let Some(target) = self.feeds.site(s).and_then(|w| w.targets.get(t as usize)) else {
                return false;
            };
            let Some(base) = &target.base else {
                return false;
            };
            let name = self.text(base);
            range.start <= base.start
                && base.end <= range.end
                && name != d.base
                && self.aliases.get(name).is_some_and(|a| a.contains(d.base))
        })
    }
}

/// The verdicts of one node pair and their join (pin A5).
struct Joined {
    class: String,
    witness: Option<Range<usize>>,
    feeds_role: Option<FeedRole>,
    callee_only: bool,
    has_unknown: bool,
    has_notfeeds: bool,
}

impl<'a> FileJoin<'a> {
    fn join_pair(&self, ctx: &Ctx<'_, '_>, u: &Var<'_>, d: &Var<'_>) -> Joined {
        let mut j = Joined {
            class: String::new(),
            witness: None,
            feeds_role: None,
            callee_only: false,
            has_unknown: false,
            has_notfeeds: false,
        };
        let targets = ctx.targets(d);
        if targets.is_empty() {
            j.class = format!("kept:unexplained:{}", ctx.origin(d));
            return j;
        }
        let tokens = ctx.tokens(u);
        if tokens.is_empty() {
            let valued = targets.iter().any(|&(s, t)| {
                ctx.feeds
                    .site(s)
                    .and_then(|w| w.targets.get(t as usize))
                    .is_some_and(|t| t.group.is_some())
            });
            j.class = if valued {
                "kept:unmapped_use".into()
            } else {
                j.has_notfeeds = true;
                "notfeeds:no_value".into()
            };
            return j;
        }
        let mut verdicts: Vec<(Range<usize>, u32, FeedVerdict, bool)> = Vec::new();
        for &(s, t) in &targets {
            for tok in &tokens {
                let v = ctx.feeds.verdict(s, t, tok);
                // The callee flag of the occurrence the verdict reads (the target's own, else its
                // group's), never another target's or group's.
                let callee = ctx
                    .feeds
                    .site(s)
                    .and_then(|w| w.occurrence(t as usize, tok))
                    .is_some_and(|r| r.callee_name);
                verdicts.push((tok.clone(), s, v, callee));
            }
        }
        verdicts.sort_by_key(|(tok, s, _, _)| (tok.start, *s));
        j.has_unknown = verdicts
            .iter()
            .any(|(_, _, v, _)| matches!(v, FeedVerdict::Unknown(_)));
        j.has_notfeeds = verdicts
            .iter()
            .any(|(_, _, v, _)| matches!(v, FeedVerdict::NotFeeds(_)));
        let feeding: Vec<_> = verdicts
            .iter()
            .filter(|(_, _, v, _)| matches!(v, FeedVerdict::Feeds(_)))
            .collect();
        if let Some((tok, _, FeedVerdict::Feeds(role), _)) = feeding.first() {
            j.class = format!("feeds:{}", role.name());
            j.witness = Some(tok.clone());
            j.feeds_role = Some(*role);
            j.callee_only = feeding.iter().all(|(_, _, _, c)| *c);
        } else if let Some((_, _, FeedVerdict::Unknown(tag), _)) = verdicts
            .iter()
            .find(|(_, _, v, _)| matches!(v, FeedVerdict::Unknown(_)))
        {
            j.class = format!("kept:{}", unknown_key(tag));
        } else if let Some((tok, s, FeedVerdict::NotFeeds(r), _)) = verdicts.first() {
            j.class = match r {
                NotFeedsReason::Outside => {
                    format!(
                        "notfeeds:outside_{}",
                        ctx.feeds.outside_class(self.parsed, *s, tok)
                    )
                }
                _ => format!("notfeeds:{}", r.name()),
            };
        }
        j
    }

    fn classify_pairs(&mut self, ctx: &Ctx<'_, '_>) {
        let mut by_line: BTreeMap<LineKey<'_>, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for (i, u) in ctx.uses.iter().enumerate() {
            by_line.entry((u.owner, u.line)).or_default().0.push(i);
        }
        for (i, d) in ctx.defs.iter().enumerate() {
            by_line.entry((d.owner, d.line)).or_default().1.push(i);
        }
        let mut ambiguous: BTreeMap<usize, bool> = BTreeMap::new();
        for (us, ds) in by_line.values() {
            let n = (us.len() * ds.len()) as u64;
            if n > 0 {
                let bucket = match n {
                    1..=16 => "1-16",
                    17..=64 => "17-64",
                    65..=256 => "65-256",
                    257..=1024 => "257-1024",
                    _ => ">1024",
                };
                bump(&mut self.summary, "line_pairs", bucket, 1);
            }
            for &ui in us {
                for &di in ds {
                    let (u, d) = (&ctx.uses[ui], &ctx.defs[di]);
                    let j = self.join_pair(ctx, u, d);
                    self.record(ctx, u, d, j, &mut ambiguous, di);
                }
            }
        }
        bump(
            &mut self.summary,
            "provenance",
            "ambiguous_defs",
            ambiguous.values().filter(|a| **a).count() as u64,
        );
    }

    fn record(
        &mut self,
        ctx: &Ctx<'_, '_>,
        u: &Var<'_>,
        d: &Var<'_>,
        j: Joined,
        ambiguous: &mut BTreeMap<usize, bool>,
        di: usize,
    ) {
        let s = &mut self.summary;
        let amb = *ambiguous.entry(di).or_insert_with(|| ctx.ambiguous(d));
        if let Some(role) = j.feeds_role {
            bump(s, "pairs", "feeds_same_line", 1);
            bump(s, "feeds_by_role.same_line", role.name(), 1);
            if j.callee_only {
                bump(s, "callee_feeds", "same_line", 1);
            }
            if j.has_unknown {
                bump(s, "mixed", "feeds_with_unknown", 1);
            }
            if j.has_notfeeds {
                bump(s, "mixed", "feeds_with_notfeeds", 1);
            }
            if amb {
                bump(s, "provenance", "ambiguous_def_feeds", 1);
            }
        } else if let Some(reason) = j.class.strip_prefix("notfeeds:") {
            bump(s, "pairs", "notfeeds_line_pairs", 1);
            bump(s, "notfeeds", reason, 1);
            if amb {
                bump(s, "provenance", "ambiguous_def_notfeeds", 1);
            }
        } else if let Some(key) = j.class.strip_prefix("kept:") {
            bump(s, "pairs", "kept_line_pairs", 1);
            bump(s, "kept", key, 1);
        }
        self.pairs.push(PairRecord {
            use_node: u.idx,
            def_node: d.idx,
            class: j.class,
            witness: j.witness,
        });
    }

    /// 7.3: every feeding token mapped to its Use nodes and every target to its Def nodes.
    fn feeds_by_site(&mut self, ctx: &Ctx<'_, '_>) {
        let mut across: BTreeMap<(NodeIndex, NodeIndex), (usize, FeedRole, bool, RoleSet)> =
            BTreeMap::new();
        let mut same: BTreeSet<(NodeIndex, NodeIndex)> = BTreeSet::new();
        let mut unmapped_reads: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (s, site) in ctx.feeds.sites.iter().enumerate() {
            for (t, target) in site.targets.iter().enumerate() {
                let target_line = ctx.parsed.line_for_byte(target.span.start);
                let mut candidates: Vec<usize> = Vec::new();
                if let Some(b) = &target.base {
                    let on_line = ctx.def_at.get(&(target_line, self.text(b)));
                    let by_span = ctx.def_by_span.get(&(b.start, b.end));
                    for &i in on_line.into_iter().chain(by_span).flatten() {
                        if !candidates.contains(&i) {
                            candidates.push(i);
                        }
                    }
                }
                let ds: Vec<&Var<'_>> = candidates
                    .into_iter()
                    .map(|i| &ctx.defs[i])
                    .filter(|d| ctx.targets(d).contains(&(s as u32, t as u32)))
                    .collect();
                if ds.is_empty() {
                    bump(
                        &mut self.summary,
                        "unmapped",
                        format!("targets:{}", site.kind),
                        1,
                    );
                }
                let group = target.group.and_then(|g| site.groups.get(g as usize));
                // One occurrence per token for this target (a Go `a[k]++` holds `k` in the operand
                // group and in the target's own reads; a remote range may hold a group token too),
                // with the metadata of the occurrence the verdict reads. Remote producers (an
                // inherited const initializer, a `match` subject, the arguments of a call whose
                // callee holds the literal, an array length) count by their effective verdict.
                let remote = site
                    .remote
                    .iter()
                    .flat_map(|(r, _)| ctx.feeds.tokens_in(ctx.parsed, r));
                let spans: BTreeSet<(usize, usize)> = group
                    .into_iter()
                    .flatten()
                    .chain(&target.own)
                    .map(|r| (r.span.start, r.span.end))
                    .chain(remote.map(|r| (r.start, r.end)))
                    .collect();
                for (start, end) in spans {
                    let token = start..end;
                    let line = ctx.parsed.line_for_byte(start);
                    let v = ctx.feeds.verdict(s as u32, t as u32, &token);
                    if line != target_line {
                        let key = match v {
                            FeedVerdict::Unknown(UNKNOWN_CALLBACK) => {
                                "deferred:callback_position".into()
                            }
                            FeedVerdict::NotFeeds(NotFeedsReason::ClosureValue) => {
                                "deferred:closure_value".into()
                            }
                            other => verdict_key(other),
                        };
                        bump(&mut self.summary, "cross_line_occurrences", key, 1);
                    }
                    let FeedVerdict::Feeds(role) = v else {
                        continue;
                    };
                    // A feed is always a group or own occurrence (remote ranges are Unknown).
                    let Some(read) = site.occurrence(t, &token) else {
                        continue;
                    };
                    let name = self.text(&read.span);
                    let us: Vec<&Var<'_>> = ctx
                        .use_at
                        .get(&(line, name))
                        .into_iter()
                        .flatten()
                        .map(|&i| &ctx.uses[i])
                        .filter(|u| ctx.tokens(u).contains(&read.span))
                        .collect();
                    if us.is_empty() {
                        unmapped_reads.insert((read.span.start, read.span.end));
                    }
                    for u in &us {
                        for d in &ds {
                            if u.owner != d.owner {
                                continue;
                            }
                            if u.line == d.line {
                                same.insert((u.idx, d.idx));
                            } else {
                                let e = across.entry((u.idx, d.idx)).or_insert((
                                    read.span.start,
                                    role,
                                    true,
                                    read.path,
                                ));
                                if read.span.start < e.0 {
                                    e.0 = read.span.start;
                                    e.1 = role;
                                    e.3 = read.path;
                                }
                                e.2 &= read.callee_name;
                            }
                        }
                    }
                }
            }
        }
        bump(
            &mut self.summary,
            "unmapped",
            "reads",
            unmapped_reads.len() as u64,
        );
        bump(
            &mut self.summary,
            "pairs",
            "feeds_across_lines",
            across.len() as u64,
        );
        for ((u, d), (_, role, callee, path)) in across {
            bump(
                &mut self.summary,
                "feeds_by_role.across_lines",
                role.name(),
                1,
            );
            // Every role met on the witness's path (an S2 gate prints "path holds Element or Key").
            for met in path.iter() {
                bump(&mut self.summary, "path_roles.across_lines", met.name(), 1);
            }
            if callee {
                bump(&mut self.summary, "callee_feeds", "across_lines", 1);
            }
            self.across.push((u, d, role));
        }
        self.same_line = same.into_iter().collect();
    }
}
