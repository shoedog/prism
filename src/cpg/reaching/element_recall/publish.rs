//! I2 publication (lane 10, #847, DESIGN sections 4 and 5): the survivors of one owner's
//! [`OwnerPreview`] become `Def(W) -> Use(R)` DataFlow edges labelled
//! `nameonly/cfg_incomplete`.
//!
//! The previews are computed once per file, from the edges, labels and supplemental exact keys as
//! they stand before this pass; a survivor is never an occupied pair (`preview::Occupied`), so the
//! pass only adds. Endpoints are the existing rows the endpoint join certified in the file's final
//! buckets: nothing here creates a Use, a Def or a label for another key. The output is a function
//! of the preview, which is a function of the file's bytes.
use super::join::{operand_path, write_path, Buckets};
use super::preview::OwnerPreview;
use super::{OwnerScan, Span};
use crate::access_path::AccessPath;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::{FlowEdge, VarAccessKind, VarLocation};
use std::collections::BTreeMap;

/// The one label the pass publishes, on straight-line code too (DESIGN section 4).
pub(crate) const LABEL: FlowConfidence = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);

/// Test-only seam: run `f` with element recall off on this thread (no judgment, no edges, no
/// counters), so a differential against a frozen producer isolates what recall does not touch.
#[cfg(test)]
pub(crate) fn without_publication<R>(f: impl FnOnce() -> R) -> R {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            OFF.with(|c| c.set(self.0));
        }
    }
    let _reset = Reset(OFF.with(|c| c.replace(true)));
    f()
}

#[cfg(test)]
thread_local! { static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Whether the pass is switched off for this thread (never in production).
pub(super) fn off() -> bool {
    #[cfg(test)]
    return OFF.with(|c| c.get());
    #[cfg(not(test))]
    false
}

/// The unique row of `(file, owner, path)` at exactly this line and byte span.
fn row<'a>(
    buckets: &'a Buckets,
    file: &str,
    scan: &OwnerScan,
    path: Option<AccessPath>,
    kind: VarAccessKind,
    at: Span,
) -> Option<&'a VarLocation> {
    let key = (file.into(), scan.name.clone(), scan.span.line, path?);
    let same = |l: &&VarLocation| {
        (l.kind, l.line, l.start_byte, l.end_byte) == (kind, at.line, at.start, at.end)
    };
    buckets.get(&key)?.iter().find(same)
}

/// Publish the distinct surviving pairs of one owner, in span order. Returns the number published.
pub(crate) fn emit(
    file: &str,
    scan: &OwnerScan,
    pv: &OwnerPreview,
    defs: &Buckets,
    uses: &Buckets,
    edges: &mut Vec<FlowEdge>,
    labels: &mut BTreeMap<(VarLocation, VarLocation), FlowConfidence>,
) -> u64 {
    let mut keys: BTreeMap<(Span, Span), (usize, usize)> = BTreeMap::new();
    for p in pv.pairs.iter().filter(|p| p.outcome.is_ok()) {
        let key = (scan.writes[p.w].span, scan.operands[p.r].span);
        keys.entry(key).or_insert((p.w, p.r));
    }
    let mut published = 0;
    for ((w, r), (wi, ri)) in keys {
        let (ws, os) = (&scan.writes[wi], &scan.operands[ri]);
        let from = row(
            defs,
            file,
            scan,
            write_path(&ws.path),
            VarAccessKind::Def,
            w,
        );
        let to = row(
            uses,
            file,
            scan,
            operand_path(&os.path),
            VarAccessKind::Use,
            r,
        );
        let (Some(from), Some(to)) = (from, to) else {
            continue;
        };
        labels.entry((from.clone(), to.clone())).or_insert(LABEL);
        edges.push(FlowEdge {
            from: from.clone(),
            to: to.clone(),
        });
        published += 1;
    }
    published
}
