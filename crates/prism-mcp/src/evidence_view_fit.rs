//! Fit the most visible items, then the most canonical items. Try the whole view
//! first because a cut can add text. For partial views, use the size without next
//! queries as a lower bound, then walk down to the first complete view that fits.

use super::*;
use crate::cut_recovery::{advise_structured, result_advice, StructuredRetry};
use crate::input::MAX_RESULTS_CAP;
use crate::view_fit::ViewBudget;

#[derive(Clone, Copy)]
pub(super) struct ViewRequest<'a> {
    pub session: &'a NavigationSession,
    /// The query result before applying max_results.
    pub full: &'a Evidence,
    /// The query result after applying max_results.
    pub canonical: &'a Evidence,
    pub total: usize,
    pub total_edges: usize,
    pub max_results_clipped: bool,
    pub verbosity: Verbosity,
    pub cap: usize,
    pub view: ViewOptions,
    pub kind: &'a NavigationViewKind,
    pub mode: StructuredContentMode,
    pub view_text_reserve: usize,
    pub details: ViewDetails<'a>,
}

impl ViewRequest<'_> {
    pub(super) fn shape(self) -> McpToolResult {
        let mut fit = ViewFit::new(self);
        fit.structured_retry = self.structured_retry();
        if let Some((shown, carried)) = fit.best() {
            let mut view = fit.view(shown, carried);
            if !view.summary.truncated {
                return fit.compose(&view, carried);
            }
            let advice = self.advice((shown, fit.detail_limit));
            let without_advice = fit.compose(&view, carried);
            view.cut_advice = Some(advice.clone());
            let mut result = fit.compose(&view, carried);
            if !fit.limits.fits(&result) && self.view.format == ViewFormat::AgentMarkdown {
                result.content_text = render_markdown(&view, true);
            }
            if fit.limits.fits(&result) {
                return result;
            }
            if self.view.format == ViewFormat::AgentJson && fit.limits.fits(&without_advice) {
                return without_advice;
            }
            // The recovery line itself needs space. Refit with the line in the budget.
            fit.detail_limit = usize::MAX;
            fit.forced_advice = Some(advice);
            if let Some((shown, carried)) = fit.best() {
                let view = fit.view(shown, carried);
                if shown > 0 {
                    return fit.compose(&view, carried);
                }
            }
        }

        fit.notice(&self.advice((0, 0)))
    }

    fn partial_module_rows(&self) -> bool {
        matches!(self.details, ViewDetails::Module(_))
            && self.view.format == ViewFormat::AgentMarkdown
    }

    fn carrier_input(&self) -> (&Evidence, usize, bool) {
        match self.details {
            ViewDetails::Calls {
                wire: Some((_, (evidence, total, clipped))),
                ..
            } => (evidence, *total, *clipped),
            _ => (self.canonical, self.total, self.max_results_clipped),
        }
    }

    fn advice(self, shown: (usize, usize)) -> String {
        if self.view.max_view_bytes < MAX_VIEW_BYTES_CAP {
            let mut retry = self;
            retry.view.max_view_bytes = MAX_VIEW_BYTES_CAP;
            if ViewFit::new(retry).shows_more_than(shown) {
                return format!("Set max_view_bytes={MAX_VIEW_BYTES_CAP}.");
            }
        }
        if self.max_results_clipped {
            if let Some(advice) =
                result_advice(view_count(self.canonical), self.total, |limit, _| {
                    self.with_retry(limit, |retry| ViewFit::new(retry).shows_more_than(shown))
                })
            {
                return advice;
            }
        }
        details::narrow(self.kind).into()
    }

    fn structured_retry(self) -> Option<StructuredRetry> {
        let (evidence, total, clipped) = self.carrier_input();
        let limit = total.min(MAX_RESULTS_CAP);
        if self.mode != StructuredContentMode::Always || !clipped || limit <= view_count(evidence) {
            return None;
        }
        self.with_retry(limit, |retry| {
            let mut fit = ViewFit::new(retry);
            let narrow = details::narrow(self.kind);
            fit.forced_advice = Some(narrow.into());
            let shown = fit
                .best()
                .map_or_else(|| structured_count(&fit.notice(narrow)), |(_, shown)| shown);
            Some(StructuredRetry { limit, shown })
        })
    }

    fn with_retry<T>(self, limit: usize, f: impl FnOnce(ViewRequest<'_>) -> T) -> T {
        let (canonical, _, max_results_clipped) = details::clip(self.full, limit);
        let raw_retry = match self.details {
            ViewDetails::Calls {
                wire: Some((raw, _)),
                ..
            } => Some(details::clip(raw, limit)),
            _ => None,
        };
        let details = match (self.details, raw_retry.as_ref()) {
            (
                ViewDetails::Calls {
                    sites,
                    filtered,
                    wire: Some((raw, _)),
                },
                Some(retry),
            ) => ViewDetails::Calls {
                sites,
                filtered,
                wire: Some((raw, retry)),
            },
            _ => self.details,
        };
        f(ViewRequest {
            canonical: &canonical,
            max_results_clipped,
            details,
            ..self
        })
    }
}

struct ViewFit<'a> {
    request: ViewRequest<'a>,
    carrier_error: bool,
    largest_count: usize,
    all: usize,
    detail_limit: usize,
    forced_advice: Option<String>,
    structured_retry: Option<StructuredRetry>,
    max_text: usize,
    budget: usize,
    limits: ViewBudget,
    /// Wire bytes of measured carriers with view metadata and empty text.
    wire: BTreeMap<usize, usize>,
}

impl<'a> ViewFit<'a> {
    fn new(request: ViewRequest<'a>) -> Self {
        let (evidence, total, clipped) = request.carrier_input();
        let largest = shape_agent_carrier(
            evidence,
            total,
            clipped,
            request.verbosity,
            request.cap,
            request.mode,
        );
        let budget = crate::transport::payload_budget(request.cap);
        let carrier_error = largest.is_error
            && !(request.partial_module_rows()
                && build_agent_carrier_with_count(
                    evidence,
                    0,
                    total,
                    clipped,
                    request.verbosity,
                    request.cap,
                )
                .wire_len(request.mode)
                    <= budget);
        let max_text = request
            .view
            .max_view_bytes
            .saturating_sub(request.view_text_reserve);
        Self {
            request,
            largest_count: structured_count(&largest),
            carrier_error,
            all: view_count(request.canonical),
            detail_limit: usize::MAX,
            forced_advice: None,
            structured_retry: None,
            max_text,
            budget,
            limits: ViewBudget::new(request.cap, max_text, request.mode),
            wire: BTreeMap::new(),
        }
    }

    fn shows_more_than(&mut self, shown: (usize, usize)) -> bool {
        self.best()
            .is_some_and(|(retry_shown, _)| (retry_shown, self.detail_limit) > shown)
    }

    fn best(&mut self) -> Option<(usize, usize)> {
        let whole = self.best_whole();
        let shown = whole.map_or(0, |(shown, _)| shown);
        if self.carrier_error || !self.request.partial_module_rows() {
            return whole;
        }
        let Some(item) = self.request.canonical.items.get(shown) else {
            return whole;
        };
        let facts = self.request.details.module_facts(item).len();
        if facts == 0 {
            return whole;
        }
        let partial = crate::view_fit::fitted_prefix(facts, |limit| {
            self.detail_limit = if limit == facts { usize::MAX } else { limit };
            let next = shown + 1;
            let minimum = next.min(self.largest_count);
            let mut view = self.view(next, minimum);
            self.most_carried(minimum, |fit, carried| {
                view.summary.canonical_items = fit.canonical_items(carried);
                fit.limits.fits(&fit.compose(&view, carried))
            })
            .map(|carried| (next, carried, self.detail_limit))
        });
        if let Some((shown, carried, limit)) = partial {
            self.detail_limit = limit;
            Some((shown, carried))
        } else {
            self.detail_limit = usize::MAX;
            whole
        }
    }

    fn best_whole(&mut self) -> Option<(usize, usize)> {
        if self.carrier_error {
            return None;
        }
        let all = self.all;
        if self.largest_count >= all
            && self
                .limits
                .fits(&self.compose(&self.view(all, self.largest_count), self.largest_count))
        {
            return Some((all, self.largest_count));
        }
        let (mut start, mut end) = (0, all.min(self.largest_count + 1));
        while start < end {
            let shown = start + (end - start) / 2;
            if self.may_fit(shown) {
                start = shown + 1;
            } else {
                end = shown;
            }
        }
        (0..end).rev().find_map(|shown| {
            let mut view = self.view(shown, shown);
            let carried = self.most_carried(shown, |fit, carried| {
                view.summary.canonical_items = fit.canonical_items(carried);
                let text = render_view(&view, fit.request.view.format);
                text.len() <= fit.max_text && fit.wire_fits(&text, carried)
            })?;
            Some((shown, carried))
        })
    }

    fn may_fit(&mut self, shown: usize) -> bool {
        let mut view = self.view(shown, shown);
        view.next_queries.clear();
        let text = render_view(&view, self.request.view.format);
        text.len() <= self.max_text
            && (self.wire_fits(&text, self.largest_count) || self.wire_fits(&text, shown))
    }

    /// Try the full carrier first. Its lack of a truncation warning can make it
    /// smaller than a partial carrier with one fewer item.
    fn most_carried(
        &mut self,
        minimum: usize,
        mut fits: impl FnMut(&mut Self, usize) -> bool,
    ) -> Option<usize> {
        if fits(self, self.largest_count) {
            return Some(self.largest_count);
        }
        if minimum == self.largest_count || !fits(self, minimum) {
            return None;
        }
        let (mut best, mut end) = (minimum, self.largest_count);
        while best + 1 < end {
            let carried = best + (end - best) / 2;
            if fits(self, carried) {
                best = carried;
            } else {
                end = carried;
            }
        }
        Some(best)
    }

    fn wire_fits(&mut self, text: &str, carried: usize) -> bool {
        let escaped = serde_json::to_string(text).map_or(usize::MAX, |json| json.len() - 2);
        let key = self.canonical_items(carried).unwrap_or(0);
        let empty = match self.wire.get(&key) {
            Some(bytes) => *bytes,
            None => {
                let mut carrier = self.carrier(carried);
                insert_view_meta(&mut carrier.meta, self.request.view, true);
                let bytes = carrier.wire_len(self.request.mode);
                self.wire.insert(key, bytes);
                bytes
            }
        };
        escaped.saturating_add(empty) <= self.budget
    }

    fn carrier(&self, carried: usize) -> McpToolResult {
        let (evidence, total, clipped) = self.request.carrier_input();
        let mut result = build_agent_carrier_with_count(
            evidence,
            carried,
            total,
            clipped,
            self.request.verbosity,
            self.request.cap,
        );
        if self.request.mode == StructuredContentMode::Always {
            advise_structured(
                result.structured.as_mut(),
                self.structured_retry.as_ref(),
                details::narrow(self.request.kind),
            );
        }
        result
    }

    fn canonical_items(&self, carried: usize) -> Option<usize> {
        (self.request.mode == StructuredContentMode::Always).then_some(carried)
    }

    fn view(&self, shown: usize, carried: usize) -> EvidenceView {
        let request = &self.request;
        let mut view = build_view(
            request.session,
            request.canonical,
            request.view,
            request.kind,
            shown,
            request.total,
            request.total_edges,
            request.max_results_clipped,
            self.canonical_items(carried),
            shown < self.all,
            request.details,
        );
        if self.detail_limit != usize::MAX {
            let last = &request.canonical.items[shown - 1];
            let last_loc = view_location(&last.location).display;
            let last_is_call = matches!(last.why.first(), Some(Reason::Calls { .. }));
            if let Some(item) = view
                .items
                .iter_mut()
                .chain(view.groups.iter_mut().flat_map(|group| &mut group.items))
                .find(|item| {
                    item.loc == last_loc
                        && matches!(
                            item.module_facts.first(),
                            Some(details::ModuleFact::Call(_))
                        ) == last_is_call
                        && !item.module_facts.is_empty()
                })
            {
                item.detail_limit = self.detail_limit;
            }
            view.summary.truncated = true;
            view.meta.clipped_to_fit = true;
            view.cut_advice = Some(details::narrow(request.kind).into());
            view.next_queries.clear();
        }
        if view.summary.truncated {
            if let Some(advice) = &self.forced_advice {
                view.cut_advice = Some(advice.clone());
            }
        }
        view
    }

    fn compose(&self, view: &EvidenceView, carried: usize) -> McpToolResult {
        let mut result = self.carrier(carried);
        result.content_text = render_view(view, self.request.view.format);
        insert_view_meta(
            &mut result.meta,
            self.request.view,
            view.meta.clipped_to_fit,
        );
        result
    }

    fn notice(&mut self, advice: &str) -> McpToolResult {
        if self.carrier_error {
            return terminal_over_cap_result();
        }
        // Freshness adds no text to a notice. Use the caller's full text budget.
        let request = self.request;
        let budget = ViewBudget::new(request.cap, request.view.max_view_bytes, request.mode);
        let total = request.total;
        let unit = if crate::output::match_unit(&request.full.query) == "matches" {
            " matches"
        } else {
            ""
        };
        let module_sites = match request.details {
            ViewDetails::Module(calls) if request.view.format == ViewFormat::AgentMarkdown => {
                calls.values().map(Vec::len).sum::<usize>()
            }
            _ => 0,
        };
        let short_match_notice = (unit == " matches").then(|| {
            let short = advice
                .strip_prefix("Set ")
                .unwrap_or(advice)
                .trim_end_matches('.');
            format!("0/{total} matches. {short}")
        });
        let notices = [
            if module_sites > 0 {
                let site_unit = match request.details {
                    ViewDetails::Module(calls) => reasons::call_site_unit(
                        calls.values().flatten().map(|call| call.kind.as_str()),
                    ),
                    _ => unreachable!("only module evidence has module sites"),
                };
                format!("0/{total} items and 0/{module_sites} {site_unit} shown. {advice}")
            } else {
                String::new()
            },
            format!("0 of {total}{unit} shown. {advice}"),
            format!("0/{total}{unit} shown. {advice}"),
            short_match_notice.unwrap_or_default(),
            format!("0 of {total}{unit} shown."),
            "Clipped.".into(),
            "Cut".into(),
        ];
        let empty = String::new();
        let with_notice = |fit: &Self, carried, text: &str| {
            let mut result = fit.carrier(carried);
            result.content_text = text.into();
            insert_view_meta(&mut result.meta, request.view, true);
            result
                .meta
                .insert("prism/view_notice_only".into(), Value::Bool(true));
            result
        };
        // Pick the carrier with the shortest text first, then expand the notice.
        let Some(carried) = self.most_carried(0, |fit, carried| {
            budget.fits(&with_notice(fit, carried, ""))
        }) else {
            return terminal_over_cap_result();
        };
        notices
            .iter()
            .skip(usize::from(module_sites == 0))
            .filter(|text| !text.is_empty() && text.len() <= 98)
            .chain(std::iter::once(&empty))
            .map(|text| with_notice(self, carried, text))
            .find(|result| budget.fits(result))
            .unwrap_or_else(terminal_over_cap_result)
    }
}
