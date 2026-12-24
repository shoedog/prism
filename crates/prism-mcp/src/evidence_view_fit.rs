//! Fit the most visible items, then the most canonical items. Try the whole view
//! first because a cut can add text. For partial views, use the size without next
//! queries as a lower bound, then walk down to the first complete view that fits.

use super::*;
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
}

impl ViewRequest<'_> {
    pub(super) fn shape(self) -> McpToolResult {
        let mut fit = ViewFit::new(self);
        if let Some((shown, carried)) = fit.best() {
            let mut view = fit.view(shown, carried);
            let mut result = fit.compose(&view, carried);
            if view.summary.truncated {
                view.cut_advice = Some(self.advice(shown));
                let mut with_advice = fit.compose(&view, carried);
                if !fit.limits.fits(&with_advice) {
                    with_advice.content_text = match self.view.format {
                        ViewFormat::AgentJson => {
                            serde_json::to_string(&view).unwrap_or_else(|_| "{}".into())
                        }
                        _ => render_markdown(&view, true),
                    };
                }
                if fit.limits.fits(&with_advice) {
                    result = with_advice;
                }
            }
            if fit.limits.fits(&result) {
                return result;
            }
        }

        fit.notice(&self.advice(0))
    }

    fn advice(self, shown: usize) -> String {
        if self.view.max_view_bytes < MAX_VIEW_BYTES_CAP {
            let mut retry = self;
            retry.view.max_view_bytes = MAX_VIEW_BYTES_CAP;
            if ViewFit::new(retry).shows_more_than(shown) {
                return format!("Set max_view_bytes={MAX_VIEW_BYTES_CAP}.");
            }
        }
        let retry_max = self.total.min(MAX_RESULTS_CAP);
        if self.max_results_clipped
            && retry_max > view_count(self.canonical)
            && retry_max <= view_count(self.full)
        {
            let (canonical, _, max_results_clipped) = if self.full.graph.is_some() {
                crate::tools::clip_graph(self.full.clone(), retry_max)
            } else {
                crate::tools::clip_flat(self.full.clone(), retry_max)
            };
            let retry = ViewRequest {
                canonical: &canonical,
                max_results_clipped,
                ..self
            };
            if ViewFit::new(retry).shows_more_than(shown) {
                return format!("Set max_results={retry_max}.");
            }
        }
        "Narrow the query.".into()
    }
}

struct ViewFit<'a> {
    request: ViewRequest<'a>,
    carrier_error: bool,
    largest_count: usize,
    all: usize,
    max_text: usize,
    budget: usize,
    limits: ViewBudget,
    /// Wire bytes of measured carriers with view metadata and empty text.
    wire: BTreeMap<usize, usize>,
}

impl<'a> ViewFit<'a> {
    fn new(request: ViewRequest<'a>) -> Self {
        let largest = shape_agent_carrier(
            request.canonical,
            request.total,
            request.max_results_clipped,
            request.verbosity,
            request.cap,
            request.mode,
        );
        let max_text = request
            .view
            .max_view_bytes
            .saturating_sub(request.view_text_reserve);
        Self {
            request,
            largest_count: structured_count(&largest),
            carrier_error: largest.is_error,
            all: view_count(request.canonical),
            max_text,
            budget: crate::transport::payload_budget(request.cap),
            limits: ViewBudget::new(request.cap, max_text, request.mode),
            wire: BTreeMap::new(),
        }
    }

    fn shows_more_than(&mut self, shown: usize) -> bool {
        self.best()
            .is_some_and(|(retry_shown, _)| retry_shown > shown)
    }

    fn best(&mut self) -> Option<(usize, usize)> {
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
        build_agent_carrier_with_count(
            self.request.canonical,
            carried,
            self.request.total,
            self.request.max_results_clipped,
            self.request.verbosity,
            self.request.cap,
        )
    }

    fn canonical_items(&self, carried: usize) -> Option<usize> {
        (self.request.mode == StructuredContentMode::Always).then_some(carried)
    }

    fn view(&self, shown: usize, carried: usize) -> EvidenceView {
        let request = &self.request;
        build_view(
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
        )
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
        let notices = [
            format!("0 of {total} shown. {advice}"),
            format!("0/{total} shown. {advice}"),
            format!("0 of {total} shown."),
            "Clipped.".into(),
            "Cut".into(),
            String::new(),
        ];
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
            .filter(|text| text.len() <= 98)
            .map(|text| with_notice(self, carried, text))
            .find(|result| budget.fits(result))
            .unwrap_or_else(terminal_over_cap_result)
    }
}
