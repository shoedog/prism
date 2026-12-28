use super::*;

#[test]
fn constructor_import_resolution_and_argument_boundary_are_independent() {
    let sink_body = "os.system(p)\n        print(q)";
    for (call, body, has_finding, has_boundary) in [
        ("Alias(t)", sink_body, true, false),
        ("Alias(p=t)", sink_body, true, false),
        ("Alias(t, q=u)", sink_body, true, false),
        // The expansion still withholds the explicit keyword binding.
        ("Alias(p=t, **{})", sink_body, false, true),
        ("Alias(t)", "pass", false, false),
    ] {
        let app = format!("from model import C as Alias\ndef run(t, u):\n    {call}\n");
        let model = format!(
            "import os\nclass C:\n    def __init__(receiver, p, q=None):\n        {body}\n"
        );
        let fixture = Fixture::new(
            &[("app.py", &app), ("model.py", &model)],
            &["app.py", "model.py"],
            &[("app.py", 3)],
        );
        let ctx = fixture.context();
        let (result, trace) = fixture.trace(&ctx, &TaintConfig::default());
        assert_eq!(
            result
                .findings
                .iter()
                .any(|finding| finding.file == "model.py"
                    && finding.line == 4
                    && finding.category.as_deref() == Some("taint_sink")),
            has_finding,
            "{call}: {:?}",
            result.findings
        );
        let source_call = site(&ctx, "Alias");
        assert!(
            root_match(&ctx, &trace, &source_call),
            "{call}: reach the source argument"
        );
        let physical = PhysicalSite {
            caller: source_call.caller.clone(),
            start_byte: source_call.start_byte,
            end_byte: source_call.end_byte,
        };
        assert!(
            site_has_loaded_callable(&ctx, &physical),
            "{call}: the initializer is loaded"
        );
        let baseline = Fixture::new(
            &[("app.py", &app), ("model.py", &model)],
            &["app.py"],
            &[("app.py", 3)],
        );
        let hint = ReviewBoundaryHints::new(&baseline.inputs)
            .unwrap()
            .hint_for_call(&source_call)
            .unwrap();
        let mut hints = ReviewBoundaryHints::new(&fixture.inputs).unwrap();
        let (availability, records) = {
            let collection = collect_expanded_round(
                &mut hints,
                &ctx,
                &trace,
                &[CallProvenance {
                    site: physical.clone(),
                    line: source_call.line,
                    callee: "Alias".into(),
                    language: Language::Python,
                    hint,
                    first_round: 0,
                    constructor_only: false,
                }],
            );
            (collection.availability, collection.records)
        };
        assert_eq!(availability, Availability::Available);
        assert_eq!(
            records.iter().any(|record| record.site == physical
                && record.kind == BoundaryKind::ConstructorArgumentUnbound),
            has_boundary,
            "{call}: {records:?}"
        );
    }
}

/// `p` of the initializer is reached from the constructor call and, if its own line is changed, from
/// there without it. One such root is enough, also when the constructor's root comes last.
#[test]
fn a_boundary_is_constructor_only_when_no_root_reaches_it_without_one() {
    let files = [
        (
            "z.py",
            "from model import C as Alias\ndef run(t):\n    Alias(t)\n",
        ),
        (
            "model.py",
            "from transport import send\nclass C:\n    def __init__(receiver, p):\n        send(p)\n",
        ),
        ("transport.py", "def send(x):\n    pass\n"),
    ];
    for (seeds, constructor_only) in [
        (vec![("z.py", 3)], true),
        (vec![("z.py", 3), ("model.py", 3)], false),
    ] {
        let fixture = Fixture::new(&files, &["z.py", "model.py"], &seeds);
        let ctx = fixture.context();
        let (_, trace) = fixture.trace(&ctx, &TaintConfig::default());
        let last = trace.roots.last().unwrap();
        assert_eq!(last.location.file, "z.py");
        let records = checked(&fixture, &ctx, &trace).records;
        let send = records.iter().find(|record| record.callee == "send");
        let send = send.unwrap_or_else(|| panic!("{seeds:?}: {records:?}"));
        assert_eq!(send.constructor_only, constructor_only, "{seeds:?}");
    }
}
