use super::trace_frames_fallback_tests::framed_pass_falls_back;
use super::trace_frames_tests::{framed_proofs, Case};
use super::trace_proofs::with_walk_proofs;
use super::LossReason;
use crate::api::{nav_session, NavOptions};
use crate::reasoning::order::AstOrderView;
use crate::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches, types::Reachability};

const CAPTURE_CLEAN: &str = r#"
function identity(x) { return x; }
function shallow(x) { console.log(x); }
function entry(flag) {
  const src = "secret";
  let tmp;
  if (flag) { tmp = identity(src); } else { const a = src; const b = a; const c = b; const d = c; tmp = d; }
  const joined = tmp;
  let saved = "clean";
  const closure = () => {
    saved = joined;
  };
  closure();
  deep(saved);
  shallow(joined);
}
function deep(value) {
  console.log(value);
}
entry(true);
"#;

const NEON: &str = r#"
function id(v) { return v; }
function id2(v) { return v; }
function take(p) {
  const s = id2(p);
  return p;
}
function unknownCallee(z) { exec(z); }
function entry() {
  const t = acquire();
  const a = id(t);
  const b = id(t);
  const r = relay(t);
  const d1 = t;
  const d2 = d1;
  const d3 = d2;
  const d4 = d3;
  const d5 = d4;
  const d6 = d5;
  const join = r || d6;
  const h = () => {
    unknownCallee(join);
  };
  const result = take(join);
  exec(a);
  exec(b);
  exec(result);
  h();
}
function relay(q) {
  return q;
}
"#;

#[test]
fn first_arrival_boundaries_and_routes_remain_primary() {
    let captured = NEON
        .replace(
            "  const h = () => {\n    unknownCallee(join);",
            "  let saved = \"\";\n  const h = () => {\n    saved = join;",
        )
        .replace("  h();", "  h();\n  unknownCallee(saved);");
    for (source, start, argument, slot) in [
        (CAPTURE_CLEAN, "src = ", "deep(saved)", "deep(".len()),
        (
            captured.as_str(),
            "t = acquire()",
            "unknownCallee(saved)",
            "unknownCallee(".len(),
        ),
    ] {
        let case = Case::js(&[("a", source)]);
        let root = case.def(source, start, 0);
        let arg = case.use_(source, argument, slot);
        let view = AstOrderView::new(&case.cpg, &case.files);
        assert!(framed_pass_falls_back(
            &case.cpg,
            Some(&view),
            root,
            &Default::default()
        ));
        let base = case.walk(false, true, &[root]);
        let depth_cap = |edge: &&super::trace_cuts::BoundaryEdge| {
            edge.from == arg && edge.reason == LossReason::DepthCap
        };
        let boundary = base
            .boundary
            .iter()
            .find(depth_cap)
            .expect("base depth cap");
        let trace = case.walk(true, true, &[root]);
        assert!(trace.boundary.contains(boundary), "{argument}");
        assert!(!trace.added.contains(root, arg), "{argument} is primary");
        assert!(!trace.witness_hops(root, arg).is_empty());
        assert!(trace
            .cuts
            .iter()
            .all(|cut| cut.reason == LossReason::ShortcutSuppressed
                || !trace.frontier_by_root[&root].contains(&cut.to)));
    }
}

#[test]
fn sanitizer_bypass_preserves_the_unsanitized_boundary() {
    let source = CAPTURE_CLEAN.replace(
        "  shallow(joined);",
        "  shallow(joined);\n  const safe = escapeHtml(src);\n  deep(safe);",
    );
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(repo.path().join("app.js"), &source).unwrap();
    let mut options = NavOptions::default();
    options.no_cache = true;
    let session = nav_session(repo.path(), &options).unwrap();
    let seed = |text: &str| SeedSpec::Loc {
        file: "app.js".into(),
        line: source.lines().position(|line| line.contains(text)).unwrap() + 1,
    };
    let trace = with_walk_proofs(Some(framed_proofs()), || {
        taint_reaches(
            &session,
            &[seed("const src")],
            Some(&[seed("console.log(value)")]),
        )
        .unwrap()
    });
    assert_eq!(
        trace.reasoning.unwrap().reachability,
        Some(Reachability::BoundaryExited)
    );
}
