//! `x.prop(..)` never calls the accessor: Python evaluates the getter as a read and then calls
//! what it returned. One table: accessor spellings against resolution routes (#1133).
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use crate::cpg::CpgContext;
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::BTreeMap;

const HEAD: &str = "\
import abc, builtins, functools
from functools import cached_property
from lib import cache_readonly, classproperty, hybrid_property, doc, registry, Other
class caches:
    @staticmethod
    def cached_property(ttl):
        return property
    @staticmethod
    def memoized(ttl):
        return lambda fn: fn
";

/// Class bodies defining the accessor `ex`.
const ACCESSORS: &[(&str, &str)] = &[
    ("property", "    @property\n    def ex(self):\n        return real\n"),
    ("builtins.property", "    @builtins.property\n    def ex(self):\n        return real\n"),
    ("cached_property", "    @cached_property\n    def ex(self):\n        return real\n"),
    ("functools.cached_property", "    @functools.cached_property\n    def ex(self):\n        return real\n"),
    ("cache_readonly", "    @cache_readonly\n    def ex(self):\n        return real\n"),
    ("abstractproperty", "    @abc.abstractproperty\n    def ex(self):\n        return real\n"),
    ("classproperty", "    @classproperty\n    def ex(cls):\n        return real\n"),
    ("hybrid_property", "    @hybrid_property\n    def ex(self):\n        return real\n"),
    (
        "configured",
        "    @caches.cached_property(ttl=60)\n    def ex(self):\n        return real\n",
    ),
    ("commented", "    @property  # cheap\n    def ex(self):\n        return real\n"),
    ("decorator below", "    @property\n    @doc('x')\n    def ex(self):\n        return real\n"),
    ("decorator above", "    @doc('x')\n    @property\n    def ex(self):\n        return real\n"),
    ("inherited getter", "    @Other.ex.getter\n    def ex(self):\n        return real\n"),
    ("parenthesized", "    @(property)\n    def ex(self):\n        return real\n"),
    ("setter only", "    @Other.ex.setter\n    def ex(self, v):\n        self._v = v\n"),
    ("deleter only", "    @Other.ex.deleter\n    def ex(self):\n        self._v = 0\n"),
    ("expression only", "    @Other.ex.expression\n    def ex(cls):\n        return real\n"),
    ("comparator only", "    @Other.ex.comparator\n    def ex(cls):\n        return real\n"),
    (
        "update_expression only",
        "    @Other.ex.update_expression\n    def ex(cls, v):\n        return []\n",
    ),
    (
        "getter, setter, deleter",
        "    @property\n    def ex(self):\n        return real\n    @ex.setter\n    def ex(self, v):\n        self._v = v\n    @ex.deleter\n    def ex(self):\n        self._v = 0\n",
    ),
];

/// Class bodies whose `ex` is an ordinary callable: every route keeps main's edge.
const METHODS: &[(&str, &str)] = &[
    ("plain", "    def ex(self, x):\n        return x\n"),
    (
        "staticmethod",
        "    @staticmethod\n    def ex(x):\n        return x\n",
    ),
    (
        "classmethod",
        "    @classmethod\n    def ex(cls, x):\n        return x\n",
    ),
    (
        "other decorator",
        "    @doc('property')\n    def ex(self, x):\n        return x\n",
    ),
    (
        "other attribute",
        "    @doc.setters\n    def ex(self, x):\n        return x\n",
    ),
    (
        "called registry",
        "    @registry.getter('ex')\n    def ex(self, x):\n        return x\n",
    ),
    (
        "registry of another name",
        "    @registry.getter\n    def ex(self, x):\n        return x\n",
    ),
    (
        "setter of another name",
        "    @registry.items.setter\n    def ex(self, x):\n        return x\n",
    ),
    (
        "configured cache of a method",
        "    @caches.memoized(ttl=60)\n    def ex(self, x):\n        return x\n",
    ),
    (
        "called factory",
        "    @properties(3)\n    def ex(self, x):\n        return x\n",
    ),
];

/// Code after `class G:` + body, with one call of `ex`.
const ROUTES: &[(&str, &str, ResolutionKind)] = &[
    ("same class", "    def run(self, x):\n        self.ex(x)\n", ResolutionKind::SelfReceiver),
    ("cls", "    @classmethod\n    def run(cls, x):\n        cls.ex(x)\n", ResolutionKind::SelfReceiver),
    ("typed parameter", "def run(g: G, x):\n    g.ex(x)\n", ResolutionKind::TypedParam),
    ("constructed local", "def run(x):\n    g = G()\n    g.ex(x)\n", ResolutionKind::ConstructorLocal),
    ("class qualified", "def run(g, x):\n    G.ex(g, x)\n", ResolutionKind::QualifierOwner),
    ("single owner", "def run(g, x):\n    g.ex(x)\n", ResolutionKind::R6SingleOwner),
    (
        "nested function",
        "    def run(self, x):\n        def inner():\n            self.ex(x)\n        return inner\n",
        ResolutionKind::SelfReceiver,
    ),
];

fn files(sources: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, src)| {
            let parsed = ParsedFile::parse(path, src, Language::Python).unwrap();
            (path.to_string(), parsed)
        })
        .collect()
}

fn graph(sources: &[(&str, &str)]) -> CallGraph {
    CallGraph::build(&files(sources))
}

fn sites<'a>(cg: &'a CallGraph, name: &str) -> Vec<&'a CallSite> {
    let all = cg.calls.values().flatten();
    all.filter(|site| site.callee_name == name).collect()
}

/// Target, grade and kind of every resolved `ex` call.
fn targets(cg: &CallGraph) -> Vec<(FunctionId, ResolutionConfidence, ResolutionKind)> {
    let sites = sites(cg, "ex");
    assert!(!sites.is_empty(), "no call of ex");
    let resolved = sites
        .into_iter()
        .flat_map(|site| cg.resolve_call_site_full(site).resolved);
    resolved
        .map(|r| (r.target.clone(), r.confidence, r.kind))
        .collect()
}

/// Getters read at a call position, by their `def` name.
fn reads(cg: &CallGraph) -> Vec<(&str, usize)> {
    let mut out: Vec<_> = cg
        .property_accesses
        .iter()
        .map(|access| (access.getter.name.as_str(), access.getter.start_line))
        .collect();
    out.dedup();
    out
}

fn owner_of(cg: &CallGraph, target: &FunctionId) -> String {
    cg.method_owners[target].clone()
}

#[test]
fn no_route_binds_a_call_to_an_accessor_and_a_known_receiver_reads_the_getter() {
    let mut wrong = Vec::new();
    for (spelling, body) in ACCESSORS {
        for (route, tail, _) in ROUTES {
            let src = format!("{HEAD}class G:\n{body}{tail}");
            let cg = graph(&[("m.py", &src)]);
            let called = targets(&cg);
            if !called.is_empty() {
                wrong.push(format!("{spelling} / {route}: called {called:?}"));
            }
            if reads(&cg).len() != usize::from(getter_runs(spelling, route)) {
                wrong.push(format!("{spelling} / {route}: reads {:?}", reads(&cg)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn an_ordinary_method_keeps_its_edge_on_every_route() {
    for (spelling, body) in METHODS {
        for (route, tail, kind) in ROUTES {
            let src = format!("{HEAD}class G:\n{body}{tail}");
            let cg = graph(&[("m.py", &src)]);
            let called = targets(&cg);
            assert!(!called.is_empty(), "{spelling} / {route}");
            assert!(called.iter().all(|c| c.2 == *kind), "{called:?}");
            assert!(reads(&cg).is_empty(), "{spelling} / {route}");
        }
    }
}

/// Whether the getter runs at the call. A receiver whose class is not known proves no read, and a
/// class receiver reads the descriptor object unless that is a `classproperty`.
fn getter_runs(spelling: &str, route: &str) -> bool {
    !spelling.ends_with(" only")
        && match route {
            "single owner" => false,
            "cls" | "class qualified" => spelling == "classproperty",
            // Known limit: this route wants one `def` of the name, which a getter with a setter
            // is not; the call falls to the pool, where the class is unknown.
            "typed parameter" | "constructed local" => spelling != "getter, setter, deleter",
            _ => true,
        }
}

const PROPERTY: &str = "    @property\n    def ex(self):\n        return real\n";
const METHOD: &str = "    def ex(self, x):\n        return x\n";

#[test]
fn an_inherited_and_an_imported_accessor_is_not_called() {
    let base =
        format!("class G:\n{PROPERTY}class H(G):\n    def run(self, x):\n        self.ex(x)\n");
    let cg = graph(&[("m.py", &base)]);
    assert_eq!(targets(&cg), vec![]);
    assert_eq!(reads(&cg), vec![("ex", 2)]);

    let lib = format!("class G:\n{PROPERTY}");
    let user = "from m import G\ndef run(g: G, x):\n    g.ex(x)\n";
    let cg = graph(&[("m.py", &lib), ("u.py", user)]);
    assert_eq!(targets(&cg), vec![]);
    assert_eq!(reads(&cg), vec![("ex", 2)]);
}

#[test]
fn a_method_overriding_a_property_keeps_its_call_and_the_reverse_drops() {
    let method_below = format!(
        "class G:\n{PROPERTY}class H(G):\n{METHOD}    def run(self, x):\n        self.ex(x)\n"
    );
    let cg = graph(&[("m.py", &method_below)]);
    let called = targets(&cg);
    assert_eq!(called.len(), 1);
    assert_eq!(owner_of(&cg, &called[0].0), "H");
    assert_eq!(called[0].1, ResolutionConfidence::Exact);
    assert_eq!(reads(&cg), vec![]);

    let property_below = format!(
        "class G:\n{METHOD}class H(G):\n{PROPERTY}    def run(self, x):\n        self.ex(x)\n"
    );
    let cg = graph(&[("m.py", &property_below)]);
    assert_eq!(
        targets(&cg),
        vec![],
        "the base method is hidden by the property"
    );
    assert_eq!(reads(&cg), vec![("ex", 5)]);
}

#[test]
fn a_pool_keeps_the_method_at_its_old_grade_and_never_promotes_it() {
    let src = format!("class G:\n{PROPERTY}class M:\n{METHOD}def run(g, x):\n    g.ex(x)\n");
    let cg = graph(&[("m.py", &src)]);
    let called = targets(&cg);
    assert_eq!(called.len(), 1, "{called:?}");
    assert_eq!(owner_of(&cg, &called[0].0), "M");
    assert_eq!(called[0].1, ResolutionConfidence::NameOnly);
    assert_eq!(called[0].2, ResolutionKind::R6MultiOwnerCandidate);
    assert_eq!(reads(&cg), vec![], "the name alone is no read");
}

#[test]
fn the_read_is_recorded_at_the_attribute_not_at_the_call() {
    let src = format!("class G:\n{PROPERTY}    def run(self, x):\n        self.ex(x)\n");
    let cg = graph(&[("m.py", &src)]);
    let access = cg.property_accesses.iter().next().expect("a read");
    assert_eq!(access.enclosing.name, "run");
    assert_eq!(access.site.line, 6);
    assert_eq!(
        &src[access.site.start_byte..access.site.end_byte],
        "self.ex"
    );
}

/// A call in a nested function is in the call inventory of the outer function too. The read
/// belongs to the innermost function that runs it, once; the outer one only lends its evidence
/// for a receiver name that nothing in between binds again.
#[test]
fn the_read_belongs_to_the_innermost_function_that_runs_it() {
    let method = |body: &str| format!("    def run(self, g: G, x):\n{body}");
    let rows: &[(&str, &str, &[&str])] = &[
        (
            "nested def",
            "        def inner():\n            self.ex(x)\n",
            &["inner"],
        ),
        (
            "nested twice",
            "        def mid():\n            def inner():\n                self.ex(x)\n",
            &["inner"],
        ),
        (
            "nested def stores a field",
            "        def inner():\n            self.y = 1\n            self.ex(x)\n",
            &["inner"],
        ),
        ("lambda", "        return lambda: self.ex(x)\n", &["run"]),
        (
            "lambda in a nested def",
            "        def inner():\n            return lambda: self.ex(x)\n",
            &["inner"],
        ),
        (
            "default value",
            "        def inner(y=self.ex(x)):\n            return y\n",
            &["run"],
        ),
        (
            "decorator",
            "        @self.ex(x)\n        def inner():\n            return 1\n",
            &["run"],
        ),
        (
            "body of a nested class",
            "        class K:\n            y = self.ex(x)\n",
            &["run"],
        ),
        (
            "captured typed formal",
            "        def inner():\n            g.ex(x)\n",
            &["inner"],
        ),
        (
            "own typed formal",
            "        def inner(g: G):\n            g.ex(x)\n",
            &["inner"],
        ),
        (
            "nested def rebinds self",
            "        def inner(self):\n            self.ex(x)\n",
            &[],
        ),
        (
            "nested def rebinds the formal",
            "        def inner(g):\n            g.ex(x)\n",
            &[],
        ),
        (
            "nested def assigns the name",
            "        def inner():\n            g = x()\n            g.ex(x)\n",
            &[],
        ),
        (
            "lambda rebinds self",
            "        return lambda self: self.ex(x)\n",
            &[],
        ),
        (
            "comprehension rebinds the formal",
            "        def inner():\n            return [g.ex(x) for g in x]\n",
            &[],
        ),
    ];
    let mut wrong = Vec::new();
    for (row, body, expected) in rows {
        let src = format!("class G:\n{PROPERTY}{}", method(body));
        let cg = graph(&[("m.py", &src)]);
        let found: Vec<_> = cg
            .property_accesses
            .iter()
            .map(|a| {
                (
                    a.enclosing.name.as_str(),
                    &src[a.site.start_byte..a.site.end_byte],
                )
            })
            .collect();
        let receiver = if body.contains("self.ex") {
            "self.ex"
        } else {
            "g.ex"
        };
        let expected: Vec<_> = expected.iter().map(|name| (*name, receiver)).collect();
        if found != expected {
            wrong.push(format!("{row}: {found:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn self_of_a_static_method_is_no_instance() {
    let src = format!(
        "class G:\n{PROPERTY}    @staticmethod\n    def run(self, x):\n        self.ex(x)\n"
    );
    assert_eq!(reads(&graph(&[("m.py", &src)])), vec![]);
}

/// The value passed at the call must not enter the setter's formal (or the getter's `self`).
#[test]
fn an_argument_of_the_call_does_not_reach_the_setter() {
    let src = "\
class G:
    @property
    def ex(self):
        return self._v
    @ex.setter
    def ex(self, value):
        self._v = value
    def run(self, item):
        self.ex(item)
";
    let files = files(&[("m.py", src)]);
    let context = CpgContext::build(&files, None);
    let graph = &context.cpg.graph;
    let into_setter: Vec<_> = graph
        .edge_indices()
        .filter_map(|edge| graph.edge_endpoints(edge))
        .map(|(from, to)| (graph[from].line(), graph[to].line()))
        .filter(|(from, to)| *from == 9 && (1..=7).contains(to))
        .collect();
    assert_eq!(into_setter, vec![], "edges out of the call line");
}

/// Known limits, pinned (#1133): `ex = property(_ex)` defines no `def ex`, so the class's
/// attribute is invisible and a base method of the name is still taken; a decorator defined in
/// the repository that wraps `property` reads as an ordinary decorator. In the nine measured
/// repositories django's `FileProxyMixin` has the first form for `read` and `seek`, called through
/// `self` in `files/base.py` and `files/uploadedfile.py`; no base method takes those calls.
#[test]
fn known_limits_assignment_form_and_in_repo_wrappers() {
    let assigned = format!(
        "class M:\n{METHOD}class G(M):\n    def _ex(self):\n        return real\n    ex = property(_ex)\n    def run(self, x):\n        self.ex(x)\n"
    );
    assert_eq!(targets(&graph(&[("m.py", &assigned)])).len(), 1);
    let wrapped = "\
def lazy(fn):
    return property(fn)
class G:
    @lazy
    def ex(self):
        return real
    def run(self, x):
        self.ex(x)
";
    assert_eq!(targets(&graph(&[("m.py", wrapped)])).len(), 1);
}
