//! External API contract. No fixture-name routing or semantic changes belong in S1p.
use prism::ast::{AssignmentSpanRoute as Route, DefSiteDispatch, LegacyMacroStatus, ParsedFile};
use prism::call_graph::c::macro_census::CMacroCensus;
use prism::cpg::CodePropertyGraph;
use prism::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn xread_s1p_repository_observation_and_header_edit() {
    let source = "int f(int x) {\n int a = HEADER(x);\n int b = unknown(x);\n return a+b;\n}\n";
    let mut files = BTreeMap::from([
        (
            "a.c".into(),
            ParsedFile::parse("a.c", source, Language::C).unwrap(),
        ),
        (
            "defs.h".into(),
            ParsedFile::parse("defs.h", "#define HEADER(x) ((x)+1)\n", Language::C).unwrap(),
        ),
    ]);
    for (header, status, incomplete) in [
        (
            "#define HEADER(x) ((x)+1)\n",
            LegacyMacroStatus::CertifiedPure,
            false,
        ),
        (
            "#define HEADER(x) x ## x\n",
            LegacyMacroStatus::PoisonedOpaque,
            false,
        ),
        (
            "#define HEADER(x) ((x)+1)\n#define\n",
            LegacyMacroStatus::KnownOpaque,
            true,
        ),
    ] {
        files.insert(
            "defs.h".into(),
            ParsedFile::parse("defs.h", header, Language::C).unwrap(),
        );
        let p = &files["a.c"];
        let repo = CMacroCensus::from_files(&files);
        let graph = CodePropertyGraph::build(&files);
        let local = CMacroCensus::of_file(p);
        assert_eq!(repo.incomplete(), incomplete);
        assert_ne!(
            repo.digest(),
            local.digest(),
            "file-local is a distinct input"
        );
        for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
            for lines in [
                (1..=6).collect(),
                BTreeSet::new(),
                BTreeSet::from([2]),
                BTreeSet::from([3]),
            ] {
                for route in [Route::Query, Route::Manual] {
                    let observed = p.observe_assignment_lvalue_spans(&owner, &lines, route, &repo);
                    let complete =
                        p.observe_assignment_lvalue_spans(&owner, &(1..=6).collect(), route, &repo);
                    assert_eq!(
                        observed.iter().map(|c| &c.baseline_id).collect::<Vec<_>>(),
                        complete
                            .iter()
                            .filter(|c| lines.contains(&c.span.line))
                            .map(|c| &c.baseline_id)
                            .collect::<Vec<_>>(),
                        "selection keeps contribution identity"
                    );
                    let standalone =
                        p.observe_assignment_lvalue_spans(&owner, &lines, route, &local);
                    // Only the complete pure header releases its argument.
                    let header_x = source.find("HEADER(x)").unwrap() + 7;
                    if lines.contains(&2) {
                        assert_eq!(
                            observed.iter().any(|c| c.span.start_byte == header_x),
                            status != LegacyMacroStatus::CertifiedPure
                        );
                        assert!(!standalone.iter().any(|c| c.span.start_byte == header_x));
                    }
                    let unknown_x = source.find("unknown(x)").unwrap() + 8;
                    assert!(!observed.iter().any(|c| c.span.start_byte == unknown_x));
                    assert!(observed.iter().all(|c| c.disposition == "legacy-retained"
                        && c.rule_id == "legacy"
                        && c.rule_version == 1));
                    if lines.contains(&2) {
                        assert!(observed
                            .iter()
                            .any(|c| c.macro_calls.contains(&("HEADER".into(), status))));
                        assert!(standalone.iter().any(|c| c.macro_calls.contains(&(
                            "HEADER".into(),
                            LegacyMacroStatus::UnknownFunctionModel
                        ))));
                    }
                    if lines.contains(&3) {
                        assert!(observed.iter().any(|c| c.macro_calls.contains(&(
                            "unknown".into(),
                            LegacyMacroStatus::UnknownFunctionModel
                        ))));
                    }
                    if route == Route::Query {
                        if owner.parent().is_some() && lines.contains(&2) && lines.contains(&3) {
                            // Compare the repository observation to actual production Defs,
                            // excluding the line-1 formal. No alias twins occur in this fixture.
                            let mut wanted: Vec<_> = observed
                                .iter()
                                .map(|c| {
                                    (
                                        c.span.start_byte,
                                        c.span.end_byte,
                                        c.span.line,
                                        c.span.path.to_string(),
                                    )
                                })
                                .collect();
                            let mut actual: Vec<_> = graph
                                .dfg
                                .defs()
                                .flat_map(|(_, locs)| locs.iter().cloned().collect::<Vec<_>>())
                                .filter(|s| s.file == "a.c" && s.function == "f" && s.line > 1)
                                .map(|s| (s.start_byte, s.end_byte, s.line, s.path.to_string()))
                                .collect();
                            wanted.sort();
                            actual.sort();
                            assert!(!wanted.is_empty());
                            assert_eq!(
                                wanted, actual,
                                "repository observation versus production Def multiset"
                            );
                        }
                        assert_eq!(
                            standalone.into_iter().map(|c| c.span).collect::<Vec<_>>(),
                            p.assignment_lvalue_spans_on_lines(&owner, &lines)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn xread_s1p_parser_mode_and_duplicate_identity() {
    for language in [Language::C, Language::Cpp, Language::Java] {
        let source = if language == Language::Java {
            "class T { int f(){ int a=1; a=2; return a; } }"
        } else {
            "int f(){ int a=1; a=2; return a; }"
        };
        // Deliberately misleading extension: dispatch must use the actual parser.
        let p = ParsedFile::parse("native.h", source, language).unwrap();
        let census = CMacroCensus::of_file(&p);
        for route in [Route::Query, Route::Manual] {
            let observed = p.observe_assignment_lvalue_spans(
                &p.tree.root_node(),
                &BTreeSet::from([1]),
                route,
                &census,
            );
            assert!(!observed.is_empty());
            let dispatch = match language {
                Language::C => DefSiteDispatch::C,
                Language::Cpp => DefSiteDispatch::Cpp,
                _ => DefSiteDispatch::Java,
            };
            assert!(observed.iter().all(|c| c.dispatch == dispatch));
            let ids: BTreeSet<_> = observed.iter().map(|c| &c.baseline_id).collect();
            assert_eq!(ids.len(), observed.len());
            assert_eq!(
                observed,
                p.observe_assignment_lvalue_spans(
                    &p.tree.root_node(),
                    &BTreeSet::from([1]),
                    route,
                    &census
                )
            );
        }
    }
}
