pub(super) fn compose_warnings(
    parse: &[String],
    ordinary: &[String],
    messages: impl IntoIterator<Item = String>,
) -> Vec<String> {
    parse
        .iter()
        .chain(ordinary)
        .cloned()
        .chain(messages)
        .collect()
}

pub(super) fn write_messages(
    writer: &mut impl std::io::Write,
    messages: &[String],
) -> std::io::Result<()> {
    for message in messages {
        writeln!(writer, "WARNING: {message}")?;
    }
    Ok(())
}

pub(super) fn targets_exit_code(strict: bool, errors: &[prism::slice::AlgorithmError]) -> i32 {
    if strict && !errors.is_empty() {
        3
    } else {
        0
    }
}

pub(super) fn emit_warnings_to_stderr(warnings: &[prism::slice::DiagramWarning]) {
    use std::io::Write;
    let mut err = std::io::stderr().lock();
    for w in warnings {
        let title = w.graph_title.as_deref().unwrap_or("(no title)");
        let _ = writeln!(
            err,
            "prism: diagram warning: {}/{} - {:?}: {}",
            w.algorithm, title, w.kind, w.detail
        );
    }
}

/// Why a review that loaded no file has nothing to look at. After the `--files` filter a review
/// loads the supported files a unified diff adds lines to, or every supported file a JSON spec
/// lists, also one it selects no line in. The note speaks of the lines: a listed file without any
/// that `--files` leaves out would have given nothing to review.
pub(super) fn empty_review_note(
    diff_text: &str,
    inputs: &prism::api::ReviewInputs,
) -> anyhow::Result<&'static str> {
    use prism::diff::DiffInput;
    let spec = diff_text.trim_start().starts_with('{');
    let unfiltered = if spec {
        DiffInput::from_json(diff_text)?
    } else {
        DiffInput::parse_unified_diff(diff_text)
    };
    let left_out = unfiltered.files.iter().any(|info| {
        !info.diff_lines.is_empty()
            && prism::languages::Language::from_path(&info.file_path).is_some()
    });
    Ok(match (spec, left_out) {
        (true, true) => "--files selects no supported file that the diff spec selects lines in.",
        (true, false) => "the diff spec selects no lines in supported files.",
        (false, true) => "--files selects no supported file that the diff adds lines to.",
        (false, false) if inputs.deletion_anchors.is_empty() => {
            "the diff adds no lines in supported files."
        }
        (false, false) => {
            "the diff adds no lines in supported files; deleted lines alone are not reviewed."
        }
    })
}

pub(super) fn determine_exit_code(strict: bool, warnings: &[prism::slice::DiagramWarning]) -> i32 {
    if !strict {
        return 0;
    }
    if warnings.iter().any(|w| w.kind.is_bug()) {
        return 2;
    }
    0
}

#[cfg(test)]
mod exit_tests {
    use super::*;
    use prism::slice::{DiagramWarning, DiagramWarningKind};

    fn warn(kind: DiagramWarningKind) -> DiagramWarning {
        DiagramWarning {
            algorithm: "Taint".to_string(),
            graph_title: None,
            kind,
            detail: "x".to_string(),
        }
    }

    #[test]
    fn determine_exit_code_strict_with_bug_warning() {
        let warns = vec![warn(DiagramWarningKind::DanglingEdge)];
        assert_eq!(determine_exit_code(true, &warns), 2);
    }

    #[test]
    fn determine_exit_code_strict_with_only_informational() {
        let warns = vec![warn(DiagramWarningKind::NodeCapExceeded)];
        assert_eq!(determine_exit_code(true, &warns), 0);
    }

    #[test]
    fn determine_exit_code_strict_off() {
        let warns = vec![warn(DiagramWarningKind::DanglingEdge)];
        assert_eq!(determine_exit_code(false, &warns), 0);
    }

    #[test]
    fn determine_exit_code_strict_no_warnings() {
        let warns: Vec<DiagramWarning> = vec![];
        assert_eq!(determine_exit_code(true, &warns), 0);
    }

    #[test]
    fn targets_strict_exit_code_tracks_algorithm_errors() {
        let errors = vec![prism::slice::AlgorithmError {
            algorithm: "DeltaSlice".to_string(),
            error: "fixture error".to_string(),
        }];
        assert_eq!(targets_exit_code(true, &errors), 3);
        assert_eq!(targets_exit_code(false, &errors), 0);
        assert_eq!(targets_exit_code(true, &[]), 0);
    }
}
