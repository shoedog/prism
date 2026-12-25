use super::{fixture, linked, site_targets, BTreeMap, BTreeSet, CallGraph, CLASS};

#[test]
fn constructor_unloaded_descriptor_provider_blocks_calls_only() {
    for (module, body, expected) in [
        ("fields", "field = Field()", 0),
        ("fields", "field = Field", 1),
        ("fields", "field = alias", 1),
        ("p.fields", "field = (Field())", 0),
        ("p.fields", "@Field\n    def field(self): pass", 0),
        ("p.fields", "field = Field", 1),
    ] {
        let app = format!("from {module} import Field\nalias = Field()\nclass C:\n    {body}\n    def __init__(self): pass\ndef run(): C()\n");
        let files = fixture(&[("app.py", &app)]);
        let mut inputs = crate::call_graph::ScopeGraphBuildInputs::from_files_convention(&files);
        inputs.python_source_paths = Some(std::sync::Arc::new(BTreeSet::from([
            "app.py".into(),
            "fields.py".into(),
            "p/fields.py".into(),
            "p/__init__.py".into(),
        ])));
        let graph = CallGraph::build_with_scope_graph_inputs(&files, Some(&inputs));
        assert_eq!(
            graph.resolve_callers("__init__", "app.py").len(),
            expected,
            "{module}: {body}"
        );
    }
}

fn constructor_search_with_deadline(run: impl FnOnce()) {
    const CHILD: &str = "PRISM_CONSTRUCTOR_SEARCH_CHILD";
    if std::env::var_os(CHILD).is_some() {
        run();
        return;
    }
    let thread = std::thread::current();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", thread.name().unwrap(), "--nocapture"])
        .env(CHILD, "1")
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("30-name constructor search exceeded 10 seconds");
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

#[test]
fn constructor_descriptor_search_shared_aliases() {
    constructor_search_with_deadline(|| {
        use std::fmt::Write;
        let mut app = "def seq(a, b): return a\nx0 = seq(1, 2)\n".to_owned();
        for i in 1..=30 {
            writeln!(app, "x{i} = seq(x{}, x{})", i - 1, i - 1).unwrap();
        }
        app.push_str("class C:\n    g = x30\n    def __init__(self): pass\ndef run(): C()\n");
        assert_eq!(site_targets(&[("app.py", &app)], "C"), linked("app.py", 35));
    });
}

#[test]
fn constructor_write_search_cyclic_dotted_aliases() {
    constructor_search_with_deadline(|| {
        use std::fmt::Write;
        let mut app = format!("{CLASS}def write(v0):\n");
        for i in 0..30 {
            for k in 1..=3 {
                writeln!(app, "    v{i} = v{}.f{k}", (i + k) % 30).unwrap();
            }
        }
        app.push_str("    v0.color = 1\ndef run(): C()\n");
        assert_eq!(site_targets(&[("app.py", &app)], "C"), linked("app.py", 2));
    });
}

#[test]
fn constructor_reexport_search_shared_star_sources() {
    constructor_search_with_deadline(|| {
        let mut sources = BTreeMap::from([
            ("n0.py".to_owned(), String::new()),
            ("n1.py".to_owned(), String::new()),
        ]);
        for i in 2..=30 {
            sources.insert(
                format!("n{i}.py"),
                format!(
                    "from n{} import *\nfrom n{} import *\nfrom n{} import *\n",
                    i - 1,
                    i - 2,
                    i - 1
                ),
            );
        }
        sources
            .get_mut("n30.py")
            .unwrap()
            .push_str("class Base: pass\n");
        let app =
            "from n30 import Base\nclass C(Base):\n    def __init__(self): pass\ndef run(): C()\n";
        let mut files: Vec<_> = sources
            .iter()
            .map(|(p, s)| (p.as_str(), s.as_str()))
            .collect();
        files.push(("app.py", app));
        assert_eq!(site_targets(&files, "C"), linked("app.py", 3));
    });
}

#[test]
fn constructor_hook_search_shared_helpers() {
    constructor_search_with_deadline(|| {
        use std::fmt::Write;
        let mut app = "def h0(owner): owner.label = 'ready'\n".to_owned();
        for i in 1..=30 {
            writeln!(app, "def h{i}(owner): h{}(owner); h{}(owner)", i - 1, i - 1).unwrap();
        }
        app.push_str("class Base:\n    def __init_subclass__(cls): h30(cls)\nclass C(Base):\n    def __init__(self): pass\ndef run(): C()\n");
        assert_eq!(site_targets(&[("app.py", &app)], "C"), linked("app.py", 35));
    });
}

#[test]
fn constructor_abstract_method_search_shared_diamonds() {
    constructor_search_with_deadline(|| {
        use std::fmt::Write;
        let mut app = "from abc import ABC, abstractmethod\nclass A0(ABC):\n    @abstractmethod\n    def ready(self): pass\n".to_owned();
        for i in 1..=30 {
            writeln!(app, "class Left{i}(A{}): pass\nclass Right{i}(A{}): pass\nclass A{i}(Left{i}, Right{i}): pass", i-1, i-1).unwrap();
        }
        app.push_str("class C(A30):\n    def ready(self): pass\n    def __init__(self): pass\ndef run(): C()\n");
        assert_eq!(site_targets(&[("app.py", &app)], "C"), linked("app.py", 97));
    });
}
