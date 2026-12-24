//! How many items an agent view shows: the most whose text fits `max_view_bytes` and whose wire
//! form fits the result cap.
//!
//! "Fits" is not monotone in that number. A cut view adds a hint and the line that says it was cut,
//! and one more item can replace a long next query with a short one, so a view of more items can be
//! shorter (#1165). The search therefore tries the whole view first. For a cut one it takes a bound
//! that is monotone, the view without its next queries, and goes down from the largest number that
//! meets the bound to the first view that fits. The length of that walk depends on the bytes of the
//! next queries, which the items left out have to make room for.
//!
//! The Markdown line that names the limits is no part of the search. It is added to the chosen view
//! when that still fits, so it never costs an item.

use super::*;

/// What [`compose_view_result`] needs besides the two counts.
pub(super) struct ViewRequest<'a> {
    pub session: &'a NavigationSession,
    /// The items the view shows.
    pub full: &'a Evidence,
    /// The items `structuredContent` carries.
    pub canonical: &'a Evidence,
    pub total: usize,
    pub total_edges: usize,
    pub max_results_clipped: bool,
    pub verbosity: Verbosity,
    pub cap: usize,
    pub view: ViewOptions,
    pub kind: &'a NavigationViewKind,
}

pub(super) struct ViewFit<'a> {
    request: ViewRequest<'a>,
    /// The carrier with the most canonical items that fits the cap by itself, and their number.
    largest: &'a McpToolResult,
    largest_count: usize,
    max_text: usize,
    budget: usize,
    /// Wire bytes of the carriers measured so far, by item count, with an empty text.
    wire: BTreeMap<usize, usize>,
}

impl<'a> ViewFit<'a> {
    pub(super) fn new(
        request: ViewRequest<'a>,
        largest: &'a McpToolResult,
        max_text: usize,
        budget: usize,
    ) -> Self {
        Self {
            request,
            largest,
            largest_count: structured_count(largest),
            max_text,
            budget,
            wire: BTreeMap::new(),
        }
    }

    /// The view with the most shown items that fits and, for that number, the most canonical
    /// items. A view never shows more items than its `structuredContent` carries.
    pub(super) fn best(mut self) -> Option<McpToolResult> {
        let all = view_count(self.request.full);
        if self.largest_count >= all {
            let whole = self.compose(all, self.largest_count);
            if whole.content_text.len() <= self.max_text
                && whole.wire_len(StructuredContentMode::Always) <= self.budget
            {
                return Some(whole);
            }
        }
        // Every number below `end` meets the bound, every number from `end` on does not.
        let mut start = 0;
        let mut end = all.min(self.largest_count + 1);
        while start < end {
            let shown = start + (end - start) / 2;
            if self.may_fit(shown) {
                start = shown + 1;
            } else {
                end = shown;
            }
        }
        (0..end).rev().find_map(|shown| {
            let carried = self.carried_with(shown)?;
            let mut result = self.compose(shown, carried);
            if let Some(text) = self.text_with_limits_named(shown, carried) {
                result.content_text = text;
            }
            Some(result)
        })
    }

    /// The Markdown of the cut view with the line that names the limits, if it fits both.
    fn text_with_limits_named(&mut self, shown: usize, carried: usize) -> Option<String> {
        if self.request.view.format != ViewFormat::AgentMarkdown {
            return None;
        }
        let mut view = self.cut_view(shown, carried);
        view.meta.limit_named = Some(self.request.view.max_view_bytes);
        let text = render_markdown(&view);
        (text.len() <= self.max_text && self.wire_fits(&text, carried)).then_some(text)
    }

    /// Whether the cut view of `shown` items fits when its next queries are left out. The rest of
    /// its text and its smallest carrier only grow with `shown`.
    fn may_fit(&mut self, shown: usize) -> bool {
        let mut view = self.cut_view(shown, shown);
        view.next_queries.clear();
        let text = render_view(&view, self.request.view.format);
        text.len() <= self.max_text
            && (self.wire_fits(&text, self.largest_count) || self.wire_fits(&text, shown))
    }

    /// The most canonical items with which the cut view of `shown` items fits. The largest carrier
    /// is tried by itself: when it holds everything it has no truncation warning, so it can be
    /// smaller than the one below it. The others grow with their number.
    fn carried_with(&mut self, shown: usize) -> Option<usize> {
        let mut view = self.cut_view(shown, shown);
        let mut fits = |fit: &mut Self, carried: usize| {
            view.summary.canonical_items = carried;
            let text = render_view(&view, fit.request.view.format);
            text.len() <= fit.max_text && fit.wire_fits(&text, carried)
        };
        if fits(self, self.largest_count) {
            return Some(self.largest_count);
        }
        if !fits(self, shown) {
            return None;
        }
        let (mut best, mut end) = (shown, self.largest_count);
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

    /// Whether `text` on the carrier of `carried` items fits the cap. The text is one JSON string
    /// of the payload, so its escaped length adds to the size of the carrier with an empty text.
    fn wire_fits(&mut self, text: &str, carried: usize) -> bool {
        let escaped = serde_json::to_string(text).map_or(usize::MAX, |json| json.len() - 2);
        let empty = match self.wire.get(&carried) {
            Some(bytes) => *bytes,
            None => {
                let mut carrier = self.carrier(carried);
                insert_view_meta(&mut carrier.meta, self.request.view, true);
                let bytes = carrier.wire_len(StructuredContentMode::Always);
                self.wire.insert(carried, bytes);
                bytes
            }
        };
        escaped.saturating_add(empty) <= self.budget
    }

    fn carrier(&self, carried: usize) -> McpToolResult {
        if carried == self.largest_count {
            return self.largest.clone_like();
        }
        build_agent_carrier_with_count(
            self.request.canonical,
            carried,
            self.request.total,
            self.request.max_results_clipped,
            self.request.verbosity,
            self.request.cap,
        )
    }

    fn cut_view(&self, shown: usize, carried: usize) -> EvidenceView {
        let request = &self.request;
        build_view(
            request.session,
            request.full,
            request.view,
            request.kind,
            shown,
            request.total,
            request.total_edges,
            request.max_results_clipped,
            carried,
            true,
        )
    }

    fn compose(&self, shown: usize, carried: usize) -> McpToolResult {
        let request = &self.request;
        compose_view_result(
            request.session,
            request.full,
            self.carrier(carried),
            request.view,
            request.kind,
            shown,
            request.total,
            request.total_edges,
            request.max_results_clipped,
            carried,
            shown < view_count(request.full),
        )
    }
}
