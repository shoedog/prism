//! S3 entry points: the slow-load line, the opt-out spelling and concurrent first use.
use super::{opted_out, request_read_facts, slow_line};
use crate::api::{load_review_inputs, ReviewOptions};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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

const CONTENTION: &str = "PRISM_TEST_REQUEST_FACTS_CONTENTION";

/// Review round 2: a worker of a one-thread build pool and a thread off the pool ask for the same
/// facts, and neither may wait for the other's computation. The pool is built once per process, so
/// the schedule runs in a child process of this test binary, under a time limit.
#[test]
fn a_pool_worker_and_an_outside_thread_can_ask_for_the_same_facts() {
    if std::env::var_os(CONTENTION).is_some() {
        return contend();
    }
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg("api::review_request_reads::tests::a_pool_worker_and_an_outside_thread_can_ask_for_the_same_facts")
        .env(CONTENTION, "1")
        .env("RAYON_NUM_THREADS", "1")
        .env_remove("PRISM_REQUEST_READS")
        .env_remove("PRISM_REQUEST_READS_TRACE")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the two callers are still waiting for each other after 60 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(
        stdout.contains("1 passed"),
        "the child ran nothing: {stdout}"
    );
}

fn contend() {
    let dir = tempfile::tempdir().unwrap();
    let app = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q\n";
    std::fs::write(dir.path().join("app.py"), app).unwrap();
    let diff = r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[5]}]}"#;
    let inputs = load_review_inputs(&ReviewOptions::new(dir.path()), diff).unwrap();
    assert_eq!(crate::build_pool::build_pool().current_num_threads(), 1);
    let inputs = &inputs;
    let (in_worker, worker_busy) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let outside = scope.spawn(move || {
            worker_busy.recv().unwrap();
            request_read_facts(inputs)
        });
        let inside = crate::build_pool::install(move || {
            in_worker.send(()).unwrap();
            // the outside thread asks first, while the only worker is here
            std::thread::sleep(Duration::from_secs(1));
            request_read_facts(inputs)
        });
        let outside = outside.join().unwrap();
        assert!(std::ptr::eq(inside, outside), "one value per review");
        assert!(!inside.is_empty());
    });
}
