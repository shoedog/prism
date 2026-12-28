//! Text rendering of the reason lines of an item, and of variable paths (#1165).

use super::*;
use crate::access_path::AccessPath;
use crate::navigation::types::{EvidenceItem, Source};

fn function(name: &str, start_line: usize, end_line: usize) -> SymbolRef {
    SymbolRef::Function {
        file: "a.py".into(),
        name: name.into(),
        start_line,
        end_line,
        start_byte: 0,
        end_byte: 1,
        ordinal: 0,
    }
}

fn statement() -> SymbolRef {
    SymbolRef::Statement {
        file: "a.py".into(),
        line: 7,
        kind: "return".into(),
        start_byte: 0,
        end_byte: 1,
        ordinal: 0,
    }
}

fn tainted(path_proven: bool, sanitizers: &[&str]) -> Reason {
    Reason::Reasoning(ReasoningReason::TaintedBy {
        source: function("read", 1, 2),
        sanitizers_present_in_source_fn: sanitizers.iter().map(|s| s.to_string()).collect(),
        path_proven,
        through_state: false,
    })
}

/// The lines below the item line, for an item with these reasons.
fn lines(why: Vec<Reason>) -> String {
    let evidence = Evidence {
        query: "q".into(),
        items: vec![EvidenceItem {
            symbol: Some(statement()),
            location: Location {
                file: "a.py".into(),
                start_line: 7,
                end_line: 7,
                start_byte: 0,
                end_byte: 1,
            },
            score: 1.0,
            source: Source::PrismCpg,
            fallback: false,
            why,
            snippet: None,
            resolution_confidence: None,
        }],
        truncated: false,
        warnings: vec![],
        graph: None,
        reasoning: None,
    };
    let text = render(&evidence, "text");
    let head = "q\n  a.py:7-7  stmt return  score=1.00  PrismCpg\n";
    text.strip_prefix(head).expect(&text).to_string()
}

#[test]
fn every_reason_has_its_line() {
    let calls = |qualifier: Option<&str>| Reason::Calls {
        callee: "load".into(),
        call_site_line: 3,
        qualifier: qualifier.map(str::to_string),
    };
    let import = || "pkg.mod".to_string();
    let advisory = "      advisory sanitizers in source fn (not proven on path): clean, escape\n";
    let rows = [
        (
            calls(None),
            "    calls load @ call-site line 3\n".to_string(),
        ),
        (
            calls(Some("db")),
            "    calls db.load @ call-site line 3\n".into(),
        ),
        (
            Reason::CalledBy {
                caller: "main".into(),
                call_site_line: 4,
            },
            "    called by main @ line 4\n".into(),
        ),
        (
            Reason::EnclosingFunction {
                function: function("outer", 1, 9),
            },
            "    in a.py:1-9 (fn outer)\n".into(),
        ),
        (
            Reason::Containment {
                parent: function("one_line", 5, 5),
            },
            "    contained in a.py:5 (fn one_line)\n".into(),
        ),
        (
            Reason::Containment {
                parent: statement(),
            },
            "    contained in a.py:7 (stmt return)\n".into(),
        ),
        (
            Reason::Resolution {
                kind: "SameFile".into(),
                field: None,
            },
            "    resolution: SameFile\n".into(),
        ),
        (
            Reason::ResolvedImport {
                module: import(),
                target_file: "pkg/mod.py".into(),
            },
            "    import pkg.mod -> pkg/mod.py\n".into(),
        ),
        (
            Reason::UnresolvedImport { module: import() },
            "    unresolved import pkg.mod\n".into(),
        ),
        (
            tainted(true, &["clean", "escape"]),
            "    tainted by a.py:1-2 (fn read) (proven)\n".into(),
        ),
        (
            tainted(false, &["clean", "escape"]),
            format!("    tainted by a.py:1-2 (fn read)\n{advisory}"),
        ),
        (
            tainted(false, &[]),
            "    tainted by a.py:1-2 (fn read)\n".into(),
        ),
    ];
    for (reason, line) in rows {
        assert_eq!(lines(vec![reason]), line);
    }
}

/// A row whose kind is a registration claims no call. Each call line is read with the kind that
/// follows it, so a real call beside a registration keeps its verb.
#[test]
fn a_registration_is_not_shown_as_a_call() {
    let resolution = |kind: &str| Reason::Resolution {
        kind: kind.into(),
        field: None,
    };
    let called_by = |caller: &str| Reason::CalledBy {
        caller: caller.into(),
        call_site_line: 4,
    };
    let calls = || Reason::Calls {
        callee: "serve".into(),
        call_site_line: 4,
        qualifier: None,
    };
    for kind in ["callback_registration", "framework_entry"] {
        assert_eq!(
            lines(vec![called_by("build"), resolution(kind)]),
            format!("    registered by build @ line 4\n    resolution: {kind}\n")
        );
        assert_eq!(
            lines(vec![calls(), resolution(kind)]),
            format!("    registers serve @ line 4\n    resolution: {kind}\n")
        );
    }
    for kind in ["func_value_field", "SameFile"] {
        assert_eq!(
            lines(vec![called_by("build"), resolution(kind)]),
            format!("    called by build @ line 4\n    resolution: {kind}\n")
        );
        assert_eq!(
            lines(vec![calls(), resolution(kind)]),
            format!("    calls serve @ call-site line 4\n    resolution: {kind}\n")
        );
    }
    let field = || Reason::Resolution {
        kind: "callback_registration".into(),
        field: Some("Run".into()),
    };
    assert_eq!(
        lines(vec![called_by("build"), field(), calls(), field()]),
        "    registered by build @ line 4, field Run\n    resolution: callback_registration\n    \
         registers serve @ line 4, field Run\n    resolution: callback_registration\n"
    );
    let both = vec![
        called_by("run"),
        resolution("SameFile"),
        called_by("build"),
        resolution("callback_registration"),
    ];
    assert_eq!(
        lines(both),
        "    called by run @ line 4\n    resolution: SameFile\n    \
         registered by build @ line 4\n    resolution: callback_registration\n"
    );
}

/// A path in evidence is the debug form of an `AccessPath`; it is shown as `AccessPath` shows it.
#[test]
fn variable_paths_are_written_as_access_paths_are() {
    for (expr, shown) in [
        ("x", "x"),
        ("req.query", "req.query"),
        ("dev->config->timeout", "dev.config.timeout"),
        ("buf[i]", "buf[]"),
    ] {
        let path = AccessPath::from_expr(expr);
        assert_eq!(path.to_string(), shown);
        assert_eq!(clean_variable_path(&format!("{path:?}")), shown);
    }
    let path = AccessPath {
        base: "self".into(),
        fields: ["rows", "[]", "name"].map(String::from).to_vec(),
    };
    assert_eq!(clean_variable_path(&format!("{path:?}")), path.to_string());
    // Not such a form: left alone.
    for raw in [
        "x",
        "AccessPath { base: \"x",
        "AccessPath { base: \"x\", fields: [\"y\"]",
    ] {
        assert_eq!(clean_variable_path(raw), raw);
    }
}
