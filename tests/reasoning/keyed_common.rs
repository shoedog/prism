//! Shared helpers for the K0 member-path rows (design KEYED-REACH, slice K0).
//!
//! A row is one synthetic source file. Its store line carries the marker `@S` (the seed), the
//! sink line the marker `@K`, and a second sink line, when a row has one, `@L`. The walk entry
//! is `reasoning::taint_reaches`, the function behind `nav taint-reaches` and the MCP tool, with
//! the default walk (no `PRISM_TAINT_*` switches), seeded at the store line and asked about the
//! sink line.
//!
//! Naming convention of the row tests: an ordinary name states today's verdict and it is also the
//! true answer ("main is right"). A `known_limit_keyed_<row>` test pins today's WRONG verdict
//! (a false edge, or a missed one), states the true answer in its doc comment, and is expected
//! to turn red when slice K1 to K4 (or a recall slice) changes it. A few rows stay wrong by
//! design after K1 to K4 (KEYED-REACH 2a: K16, K17, K22, K23); their comments say so.

use super::taint_reaches_test::fixture;
use prism::navigation::types::Reachability;
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;

/// What the walk says about the sink line, collapsed over its operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Some operand of the sink line is reached.
    Reached,
    /// Operands exist and none is reached or refused at a boundary.
    NotReached,
    /// No operand is reached and at least one is `BoundaryExited`.
    Boundary,
}

pub(super) fn line_of(source: &str, marker: &str) -> usize {
    let at = source
        .find(marker)
        .unwrap_or_else(|| panic!("row has no marker {marker}"));
    source[..at].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Verdict of the sink line `sink_marker` for the seed line `@S`.
pub(super) fn verdict_at(file: &str, source: &str, sink_marker: &str) -> Verdict {
    let fx = fixture(&[(file, source)]);
    let evidence = taint_reaches(
        &fx.session,
        &[SeedSpec::Loc {
            file: file.into(),
            line: line_of(source, "@S"),
        }],
        Some(&[SeedSpec::Loc {
            file: file.into(),
            line: line_of(source, sink_marker),
        }]),
    )
    .expect("taint_reaches");
    let per_sink = &evidence
        .reasoning
        .as_ref()
        .expect("reasoning summary")
        .per_sink;
    // A probe with no sink operand says nothing about reachability (it would read as NotReached).
    assert!(
        !per_sink.is_empty(),
        "{file}: the sink line {sink_marker} produced no operand; the row is vacuous"
    );
    let any = |r: Reachability| per_sink.iter().any(|s| s.reachability == r);
    if any(Reachability::Reached) {
        Verdict::Reached
    } else if any(Reachability::BoundaryExited) {
        Verdict::Boundary
    } else {
        Verdict::NotReached
    }
}

/// One row: `$name`, the file name, the source, and the verdict at `@K` (or at `$sink`).
/// Attributes, doc comments included, go on the generated test.
macro_rules! row {
    ($(#[$m:meta])* $name:ident, $file:expr, $source:expr, $want:expr) => {
        row!($(#[$m])* $name, $file, $source, "@K", $want);
    };
    ($(#[$m:meta])* $name:ident, $file:expr, $source:expr, $sink:expr, $want:expr) => {
        $(#[$m])*
        #[test]
        fn $name() {
            assert_eq!(
                $crate::keyed_common::verdict_at($file, $source, $sink),
                $want
            );
        }
    };
}
pub(super) use row;
