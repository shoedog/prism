//! S3 entry points that need no repository: the slow-load line and the opt-out spelling.
use super::review_request_reads::{opted_out, slow_line};
use std::time::Duration;

#[test]
fn the_slow_line_is_silent_at_two_seconds_or_less() {
    assert_eq!(slow_line(Duration::from_secs(2), 1493, 3), None);
    assert_eq!(slow_line(Duration::from_millis(1999), 10, 1), None);
    assert_eq!(slow_line(Duration::ZERO, 0, 0), None);
}

#[test]
fn the_slow_line_names_the_load_the_candidates_and_the_opt_out() {
    assert_eq!(
        slow_line(Duration::from_millis(2100), 1493, 3).as_deref(),
        Some("prism: request reads: loaded 1493 Python files in 2.1 s for 3 candidate read(s); PRISM_REQUEST_READS=off skips this load")
    );
    assert_eq!(
        slow_line(Duration::from_millis(2001), 1, 1).as_deref(),
        Some("prism: request reads: loaded 1 Python files in 2.0 s for 1 candidate read(s); PRISM_REQUEST_READS=off skips this load")
    );
}

#[test]
fn only_the_exact_spelling_off_opts_out() {
    assert!(opted_out(Some("off")));
    for other in [
        None,
        Some(""),
        Some("OFF"),
        Some("Off"),
        Some("0"),
        Some("on"),
        Some(" off"),
    ] {
        assert!(!opted_out(other), "{other:?}");
    }
}
