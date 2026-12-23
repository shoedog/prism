//! Reads and writes of accessors: role by receiver, then the shape of the class (#1133 step 2).
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, PropertyAccessKind};
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeMap;

pub(super) const GET: &str = "    @property\n    def x(self):\n        return self._x\n";
pub(super) const SET: &str = "    @x.setter\n    def x(self, v):\n        self._x = v\n";
const DEL: &str = "    @x.deleter\n    def x(self):\n        self._x = 0\n";
/// An unrelated class whose getter the name alone would reach.
pub(super) const OTHER: &str = "class Z:\n    @property\n    def x(self):\n        return 0\n";
pub(super) const HEAD: &str = "from lib import Far, cache_readonly, classproperty\n";

fn graph(sources: &[(&str, &str)]) -> CallGraph {
    let files: BTreeMap<_, _> = sources
        .iter()
        .map(|(path, src)| {
            let parsed = ParsedFile::parse(path, src, Language::Python).unwrap();
            (path.to_string(), parsed)
        })
        .collect();
    CallGraph::build(&files)
}

/// `run: o.x reads K @property` for an Exact record, `may read` for NameOnly.
pub(super) fn accesses(sources: &[(&str, &str)]) -> Vec<String> {
    let cg = graph(sources);
    let text = |file: &str| sources.iter().find(|(path, _)| *path == file).unwrap().1;
    let mut rows: Vec<_> = cg
        .property_accesses
        .iter()
        .map(|access| {
            let site = &access.site;
            let verb = match (access.kind, access.confidence) {
                (PropertyAccessKind::Read, ResolutionConfidence::Exact) => "reads",
                (PropertyAccessKind::Read, ResolutionConfidence::NameOnly) => "may read",
                (PropertyAccessKind::Write, ResolutionConfidence::Exact) => "writes",
                (PropertyAccessKind::Write, ResolutionConfidence::NameOnly) => "may write",
            };
            let target = &access.accessor;
            let decorator = text(&target.file).lines().nth(target.start_line - 1);
            format!(
                "{}: {} {verb} {} {}",
                access.enclosing.name,
                &text(&site.file)[site.start_byte..site.end_byte],
                cg.method_owners
                    .get(target)
                    .map_or("(conditional)", String::as_str),
                decorator.unwrap().trim(),
            )
        })
        .filter(|row| !row.starts_with("x:"))
        .collect();
    rows.sort();
    rows
}

pub(super) fn check(rows: &[(&str, String, &[&str])]) {
    let mut wrong = Vec::new();
    for (row, src, expected) in rows {
        let found = accesses(&[("m.py", src)]);
        if found != *expected {
            wrong.push(format!(
                "{row}:\n  found    {found:?}\n  expected {expected:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// What a statement does to `x`: the roles it runs when the class is known, and whether the name
/// alone is enough for a guess (a plain read, as before).
const ROLES: &[(&str, &[&str], bool)] = &[
    ("return R.x", &["reads G @property"], true),
    ("return R.x.y", &["reads G @property"], true),
    ("R.x = v", &["writes G @x.setter"], false),
    ("z = R.x = v", &["writes G @x.setter"], false),
    (
        "R.x += v",
        &["reads G @property", "writes G @x.setter"],
        false,
    ),
    ("del R.x", &["writes G @x.deleter"], false),
    ("del R.x[0]", &["reads G @property"], false),
    ("R.x[0] = v", &["reads G @property"], false),
    ("R.x.y = v", &["reads G @property"], false),
    ("R.x[0] += v", &["reads G @property"], false),
    ("R.x, z = v", &["writes G @x.setter"], false),
    ("[z, (R.x, w)] = v", &["writes G @x.setter"], false),
    ("z, *R.x = v", &["writes G @x.setter"], false),
    ("v[R.x] = 1", &["reads G @property"], false),
    ("for R.x in v: pass", &["writes G @x.setter"], false),
    ("with v as R.x: pass", &["writes G @x.setter"], false),
    ("R.x(v)", &["reads G @property"], false),
    ("R.x: int", &[], false),
    ("R.x: int = v", &["writes G @x.setter"], false),
];

#[test]
fn a_known_receiver_binds_every_role_and_an_unknown_one_only_guesses_a_plain_read() {
    let class = format!("{HEAD}{OTHER}class G:\n{GET}{SET}{DEL}");
    let mut rows = Vec::new();
    let mut expected: Vec<Vec<String>> = Vec::new();
    for (statement, roles, guess) in ROLES {
        let known = [
            ("self", "    def run(self, v):\n", "self", "        "),
            ("typed", "def run(o: G, v):\n", "o", "    "),
            ("quoted", "def run(o: 'G', v):\n", "o", "    "),
            ("constructed", "def run(v):\n    o = G()\n", "o", "    "),
            ("unknown", "def run(o, v):\n", "o", "    "),
            ("rebound", "def run(o: G, v):\n    o = v()\n", "o", "    "),
            ("field", "def run(o, v):\n", "o.f", "    "),
            (
                "cls",
                "    @classmethod\n    def run(cls, v):\n",
                "cls",
                "        ",
            ),
            ("class", "def run(v):\n", "G", "    "),
        ];
        for (receiver, header, name, indent) in known {
            let body = statement.replace('R', name);
            let is_known = matches!(receiver, "self" | "typed" | "constructed");
            expected.push(if is_known {
                let access = format!("run: {name}.x");
                roles
                    .iter()
                    .map(|role| format!("{access} {role}"))
                    .collect()
            } else if *guess {
                let access = format!("run: {name}.x may read");
                vec![
                    format!("{access} G @property"),
                    format!("{access} Z @property"),
                ]
            } else {
                vec![]
            });
            rows.push((
                format!("{receiver}: {body}"),
                format!("{class}{header}{indent}{body}\n"),
            ));
        }
    }
    let mut wrong = Vec::new();
    for ((row, src), expected) in rows.iter().zip(&expected) {
        let found = accesses(&[("m.py", src)]);
        if found != *expected {
            wrong.push(format!("{row}: {found:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// `K` under test, read and written through an annotation, beside the unrelated `Z`.
fn typed(classes: &str) -> String {
    format!(
        "{HEAD}{OTHER}{classes}def run(o: K, v):\n    return o.x\ndef put(o: K, v):\n    o.x = v\n"
    )
}

const K_READS: &str = "run: o.x reads K @property";
const K_WRITES: &str = "put: o.x writes K @x.setter";
const B_READS: &str = "run: o.x reads B @property";
const B_WRITES: &str = "put: o.x writes B @x.setter";
const GUESS: &str = "run: o.x may read Z @property";

#[test]
fn the_nearest_class_that_binds_the_name_decides() {
    let base = format!("class B:\n{GET}{SET}");
    let init = "    def __init__(self, v):\n        self.x = v\n";
    check(&[
        (
            "own",
            typed(&format!("class K:\n{GET}{SET}")),
            &[K_WRITES, K_READS],
        ),
        (
            "getter without a setter",
            typed(&format!("class K:\n{GET}")),
            &[K_READS],
        ),
        (
            "inherited",
            typed(&format!("{base}class K(B):\n    pass\n")),
            &[B_WRITES, B_READS],
        ),
        (
            "override hides the setter of the base",
            typed(&format!("{base}class K(B):\n{GET}")),
            &[K_READS],
        ),
        (
            "a subclass overrides",
            typed(&format!("class K:\n{GET}class S(K):\n{GET}")),
            &["run: o.x may read S @property", K_READS],
        ),
        (
            "only a subclass has it",
            typed(&format!(
                "class K:\n    pass\nclass M(K):\n    pass\nclass S(M):\n{GET}"
            )),
            &["run: o.x may read S @property"],
        ),
        (
            "a method of the name",
            typed("class K:\n    def x(self):\n        return 1\n"),
            &[],
        ),
        (
            "a method over the base's accessor",
            typed(&format!(
                "{base}class K(B):\n    def x(self):\n        return 1\n"
            )),
            &[],
        ),
        ("a class value", typed("class K:\n    x = 1\n"), &[]),
        (
            "a class value, unresolved base",
            typed("class K(Far):\n    x = 1\n"),
            &[],
        ),
        (
            "a class value over the base's",
            typed(&format!("{base}class K(B):\n    x = 1\n")),
            &[],
        ),
        ("an annotation", typed("class K:\n    x: int\n"), &[]),
        (
            "an annotation, unresolved base",
            typed("class K(Far):\n    x: int\n"),
            &[],
        ),
        (
            "an annotation binds nothing",
            typed(&format!("{base}class K(B):\n    x: int\n")),
            &[B_WRITES, B_READS],
        ),
        ("no mention, no base", typed("class K:\n    pass\n"), &[]),
        (
            "no mention, but __getattr__",
            typed("class K:\n    def __getattr__(self, n):\n        return 1\n"),
            &[GUESS],
        ),
        (
            "no mention, unresolved base",
            typed("class K(Far):\n    pass\n"),
            &[GUESS],
        ),
        (
            "two bases",
            typed(&format!(
                "{base}class C:\n    pass\nclass K(B, C):\n    pass\n"
            )),
            &["run: o.x may read B @property", GUESS],
        ),
        ("stored, no base", typed(&format!("class K:\n{init}")), &[]),
        (
            "stored, unresolved base: may run its setter",
            typed(&format!("class K(Far):\n{init}")),
            &[GUESS],
        ),
        (
            "stored, whole chain known",
            typed(&format!(
                "class A:\n    pass\nclass B(A):\n    pass\nclass K(B):\n{init}"
            )),
            &[],
        ),
        (
            "stored, an accessor two bases up",
            typed(&format!(
                "class A:\n{GET}class B(A):\n    pass\nclass K(B):\n{init}"
            )),
            &["run: o.x may read A @property", GUESS],
        ),
        (
            "the store runs the base's setter",
            typed(&format!("{base}class K(B):\n{init}")),
            &["__init__: self.x writes B @x.setter", B_WRITES, B_READS],
        ),
        (
            "a protocol's implementers need not name it",
            typed(&format!("class K(Protocol):\n{GET}")),
            &[GUESS, K_READS],
        ),
        (
            "wider spellings",
            typed("class K:\n    @cache_readonly\n    def x(self):\n        return 1\n"),
            &["run: o.x reads K @cache_readonly"],
        ),
    ]);
}

#[test]
fn a_subclass_that_extends_a_property_keeps_its_other_roles() {
    let base = format!("class B:\n{GET}{SET}");
    let extend = |owner: &str, role: &str, body: &str| {
        format!("{base}class K(B):\n    @{owner}.x.{role}\n    def x(self{body}\n")
    };
    check(&[
        (
            "setter",
            typed(&extend("B", "setter", ", v):\n        self._x = 2")),
            &["put: o.x writes K @B.x.setter", B_READS],
        ),
        (
            "getter",
            typed(&extend("B", "getter", "):\n        return 2")),
            &[B_WRITES, "run: o.x reads K @B.x.getter"],
        ),
        (
            "deleter",
            typed(&extend("B", "deleter", "):\n        return 2")),
            &[B_WRITES, B_READS],
        ),
        (
            "unresolved owner",
            typed(&extend("Far", "setter", ", v):\n        self._x = 2")),
            &[
                "put: o.x writes K @Far.x.setter",
                "run: o.x may read B @property",
                GUESS,
            ],
        ),
    ]);
}

#[test]
fn the_last_binding_of_the_class_body_decides() {
    let nested = |text: &str| {
        text.replace("    ", "        ")
            .replace("        def", "        def")
    };
    let get = nested(GET);
    let cached = nested("    @cached_property\n    def x(self):\n        return 1\n");
    const COND: &str = "run: o.x may read (conditional) @property";
    check(&[
        (
            "value below",
            typed(&format!("class K:\n{GET}    x = 5\n")),
            &[],
        ),
        (
            "value above",
            typed(&format!("class K:\n    x = 5\n{GET}")),
            &[K_READS],
        ),
        (
            "annotation below",
            typed(&format!("class K:\n{GET}    x: int\n")),
            &[K_READS],
        ),
        (
            "a type-checking field",
            typed(&format!(
                "class K:\n    if TYPE_CHECKING:\n        x: int\n    else:\n{get}"
            )),
            &[COND],
        ),
        (
            "a type-checking value",
            typed(&format!(
                "class K:\n    if TYPE_CHECKING:\n        x = 1\n    else:\n{get}"
            )),
            &[COND],
        ),
        (
            "two branches",
            typed(&format!("class K:\n    if A:\n{get}    else:\n{cached}")),
            &["run: o.x may read (conditional) @cached_property", COND],
        ),
        (
            "one branch leaves it unbound",
            typed(&format!("class K:\n    if A:\n{get}")),
            &[COND, GUESS],
        ),
        (
            "try and except",
            typed(&format!(
                "class K:\n    try:\n{get}    except E:\n        x = 1\n"
            )),
            &[COND],
        ),
        (
            "an unconditional binding after the branches",
            typed(&format!("class K:\n    if A:\n{cached}{GET}{SET}")),
            &[K_WRITES, K_READS],
        ),
    ]);
}

#[test]
fn the_receiver_follows_the_classifier_of_method_calls() {
    let class = format!("{HEAD}{OTHER}class K:\n{GET}class S(K):\n    pass\n");
    let with = |code: &str| format!("{class}{code}");
    let both: &[&str] = &["run: o.x may read K @property", GUESS];
    check(&[
        (
            "isinstance does not narrow",
            with("def run(o: K):\n    if isinstance(o, S):\n        return o.x\n"),
            &[K_READS],
        ),
        ("rebound", with("def run(o: K):\n    o = far()\n    return o.x\n"), both),
        ("constructed twice", with("def run():\n    o = K()\n    o = Z()\n    return o.x\n"), both),
        (
            "captured by a nested function",
            with("def f(o: K):\n    def run():\n        return o.x\n    return run\n"),
            &[K_READS],
        ),
        (
            "bound again by the nested function",
            with("def f(o: K):\n    def run(o):\n        return o.x\n    return run\n"),
            both,
        ),
        (
            "self captured by a nested function",
            format!("{HEAD}{OTHER}class K:\n{GET}    def f(self):\n        def run():\n            return self.x\n        return run\n"),
            &["run: self.x reads K @property"],
        ),
        (
            "a body in a lambda has no owner of its own",
            with("def run(o: K):\n    return lambda: o.x\n"),
            &[],
        ),
    ]);
}

#[test]
fn only_a_classproperty_runs_on_the_class() {
    let class = format!(
        "{HEAD}{OTHER}class K:\n    @classproperty\n    def x(cls):\n        return 1\n    @classmethod\n    def make(cls):\n        return cls.x\n"
    );
    let src = format!("{class}def run():\n    return K.x\ndef get(o: K):\n    return o.x\n");
    let found = accesses(&[("m.py", &src)]);
    assert_eq!(
        found,
        [
            "get: o.x reads K @classproperty",
            "make: cls.x may read Z @property",
            "make: cls.x reads K @classproperty",
            "run: K.x may read Z @property",
            "run: K.x reads K @classproperty",
        ]
    );
}

#[test]
fn an_imported_class_binds_its_own_accessors_and_no_inherited_one() {
    let lib = format!("class B:\n{GET}class K(B):\n    pass\nclass L:\n{GET}{SET}");
    let user = "from lib import K, L\ndef run(o: K, p: L, v):\n    p.x = v\n    return o.x, p.x\n";
    assert_eq!(
        accesses(&[("lib.py", &lib), ("u.py", user)]),
        [
            "run: o.x may read B @property",
            "run: o.x may read L @property",
            "run: p.x reads L @property",
            "run: p.x writes L @x.setter",
        ]
    );
}

#[test]
fn a_known_class_is_not_cut_by_the_cap_and_a_settled_read_is_counted() {
    let more: String = ["C", "D", "E"]
        .map(|n| format!("class {n}:\n{GET}"))
        .concat();
    let src = format!("{OTHER}{more}class K:\n{GET}class P:\n    x = 1\ndef run(o: K, p: P, q):\n    p.x[0] = q\n    return o.x, p.x, q.x\n");
    assert_eq!(accesses(&[("m.py", &src)]), [K_READS]);
    let cg = graph(&[("m.py", &src)]);
    assert_eq!(cg.property_access_fanout_skips, 1);
    assert_eq!(cg.property_access_settled_without_accessor, 1);
}

/// `x: T` without a value binds nothing: the accessor of a base in another file still runs, so a
/// read keeps it. A value replaces it, and unrelated getters of the name go in both cases.
#[test]
fn an_annotation_keeps_the_accessor_of_a_base_in_another_file() {
    let lib = format!("class B:\n{GET}class M(B):\n    pass\n{OTHER}");
    let run = |head: &str, body: &str| {
        let user = format!("{head}{body}def run(o: K):\n    return o.x\n");
        accesses(&[("lib.py", &lib), ("u.py", &user)])
    };
    let inherited = ["run: o.x may read B @property"];
    let direct = "from lib import B\nclass K(B):\n";
    assert_eq!(run(direct, "    x: int\n"), inherited);
    assert_eq!(
        run("from lib import M\nclass K(M):\n", "    x: int\n"),
        inherited
    );
    assert_eq!(
        run("import lib\nclass K(lib.M):\n", "    x: int\n"),
        inherited
    );
    let none: [&str; 0] = [];
    assert_eq!(run(direct, "    x: int = 1\n"), none);
    assert_eq!(run(direct, "    x = 1\n"), none);
    assert_eq!(run("class K(Far):\n", "    x: int\n"), none);
}

/// The evidence is about one binding of the name. Where another one can reach the access, the
/// receiver is unknown: never an Exact edge to the class of the first.
#[test]
fn every_block_and_target_of_the_class_body_counts() {
    let inner = |text: &str| text.replace("    ", "        ");
    let get = inner(GET);
    let cached = inner("    @cached_property\n    def x(self):\n        return 1\n");
    let deep = inner(&get);
    const COND: &str = "run: o.x may read (conditional) @property";
    const COND_CACHED: &str = "run: o.x may read (conditional) @cached_property";
    let body = |body: String| typed(&format!("class K:\n{body}"));
    check(&[
        (
            "elif",
            body(format!(
                "    if A:\n{get}    elif B:\n        x = 1\n    else:\n{cached}"
            )),
            &[COND_CACHED, COND],
        ),
        (
            "a field in the other branch",
            body(format!("    if A:\n{get}    else:\n        x: int\n")),
            &[COND],
        ),
        (
            "try with else",
            body(format!(
                "    try:\n        pass\n    except E:\n        x = 1\n    else:\n{get}"
            )),
            &[COND],
        ),
        (
            "finally",
            body(format!("    try:\n{get}    finally:\n        x = 1\n")),
            &[],
        ),
        (
            "with",
            body(format!("    with A:\n{get}")),
            &["run: o.x reads (conditional) @property"],
        ),
        (
            "a loop",
            body(format!("    for i in A:\n{get}")),
            &[COND, GUESS],
        ),
        (
            "match",
            body(format!("    match A:\n        case 1:\n{deep}")),
            &[COND, GUESS],
        ),
        (
            "a tuple target",
            body(format!("{GET}    x, y = 1, 2\n")),
            &[],
        ),
        (
            "a chained target",
            body(format!("{GET}    y = x = 5\n")),
            &[],
        ),
        (
            "an attribute of another object",
            body(format!("{GET}    y.x = 5\n")),
            &[K_READS],
        ),
        (
            "a setter over a value",
            body("    x = 5\n    @x.setter\n    def x(self, v):\n        self._x = v\n".into()),
            &[K_WRITES, GUESS],
        ),
        (
            "a field stored in a tuple",
            typed("class K:\n    def m(self):\n        self.x, y = 1, 2\n"),
            &[],
        ),
        (
            "a subclass by a subscripted base",
            typed(&format!("class K:\n    pass\nclass S(K[int]):\n{GET}")),
            &["run: o.x may read S @property"],
        ),
        (
            "a subclass by a qualified base",
            typed(&format!("class K:\n    pass\nclass S(m.K):\n{GET}")),
            &["run: o.x may read S @property"],
        ),
    ]);
}

#[test]
fn every_statement_that_binds_the_receiver_counts() {
    let class = format!("{HEAD}{OTHER}class K:\n{GET}");
    let guess: &[&str] = &["run: o.x may read K @property", GUESS];
    // A decorated function: the classifier of method calls does not see its body.
    let after = |code: &str| format!("{class}@far\ndef run(o: K, v):\n{code}    return o.x\n");
    check(&[
        ("for", after("    for o in v:\n        pass\n"), guess),
        ("with", after("    with v as o:\n        pass\n"), guess),
        (
            "except",
            after("    try:\n        v()\n    except E as o:\n        pass\n"),
            guess,
        ),
        (
            "except group",
            after("    try:\n        v()\n    except* E as o:\n        pass\n"),
            guess,
        ),
        (
            "except of another name",
            after("    try:\n        v()\n    except E as e:\n        pass\n"),
            &[K_READS],
        ),
        ("def", after("    def o():\n        pass\n"), guess),
        ("class", after("    class o:\n        pass\n"), guess),
        ("import", after("    import o\n"), guess),
        ("import from", after("    from v import w as o\n"), guess),
        ("walrus", after("    v(o := 1)\n"), guess),
        ("augmented", after("    o += v\n"), guess),
        ("del", after("    del o\n"), guess),
        (
            "match",
            after("    match v:\n        case [o]:\n            pass\n"),
            guess,
        ),
        ("an annotation", after("    o: K\n"), &[K_READS]),
    ]);
}

#[test]
fn a_receiver_bound_again_is_never_exact() {
    let class = format!("{HEAD}{OTHER}class K:\n{GET}");
    let with = |code: &str| format!("{class}{code}");
    let method = |code: &str| {
        let code: String = code.lines().map(|l| format!("        {l}\n")).collect();
        format!("{class}    def run(self, v):\n{code}")
    };
    let guess: &[&str] = &["run: o.x may read K @property", GUESS];
    let of_self: &[&str] = &["run: self.x may read K @property"];
    let guess_self: &[&str] = &[
        "run: self.x may read K @property",
        "run: self.x may read Z @property",
    ];
    let reads_self: &[&str] = &["run: self.x reads K @property"];
    check(&[
        ("a comprehension", with("def run(o: K, v):\n    return [o.x for o in v]\n"), guess),
        ("its condition", with("def run(o: K, v):\n    return {1 for o in v if o.x}\n"), guess),
        ("a later clause", with("def run(o: K, v):\n    return [1 for o in v for w in o.x]\n"), guess),
        ("the first iterable is outside", with("def run(o: K):\n    return [o for o in o.x]\n"), &[K_READS]),
        ("a comprehension beside it", with("def run(o: K, v):\n    v = [o for o in v]\n    return o.x\n"), &[K_READS]),
        ("a comprehension over a constructed one", with("def run(v):\n    o = K()\n    return [o.x for o in v]\n"), guess),
        ("a class body", with("def run(o: K):\n    class C:\n        o = far()\n        y = o.x()\n"), &[]),
        ("a class body that does not bind it", with("def run(o: K):\n    class C:\n        y = o.x()\n"), &[K_READS]),
        ("a method does not see the class body", with("def f(o: K):\n    class C:\n        o = far()\n        def run(self):\n            return o.x\n"), &[K_READS]),
        ("a decorated function", with("@far\ndef run(o: K):\n    o = far()\n    return o.x\n"), guess),
        ("a tuple target", with("@far\ndef run(o: K):\n    o, p = far()\n    return o.x\n"), guess),
        ("after the access", with("def run(o: K):\n    y = o.x\n    o = far()\n    return y\n"), &[K_READS]),
        ("after the access in a loop", with("@far\ndef run(o: K, v):\n    for i in v:\n        i(o.x)\n        o = far()\n"), guess),
        ("global", with("def run():\n    global o\n    o = K()\n    return o.x\n"), guess),
        ("nonlocal below", with("def run():\n    o = K()\n    def g():\n        nonlocal o\n        o = far()\n    g()\n    return o.x\n"), guess),
        ("the outer function binds it later", with("def f():\n    o = K()\n    def run():\n        return o.x\n    o = far()\n    return run\n"), guess),
        ("self", method("self = far()\nreturn self.x"), of_self),
        ("self after the access", method("y = self.x\nself = far()\nreturn y"), reads_self),
        ("self in a tuple target", method("self, o = far()\nreturn self.x"), of_self),
        ("self in one branch", method("if v:\n    self = far()\nreturn self.x"), of_self),
        ("self in a loop", method("for i in v:\n    i(self.x)\n    self = far()"), of_self),
        ("self in a comprehension", method("return [self.x for self in v]"), guess_self),
        ("self in the first iterable", method("return [self for self in self.x]"), reads_self),
        ("a rebound self is not written", method("self = far()\nself.x = v"), &[]),
        ("self deleted attribute", method("del self.y\nreturn self.x"), reads_self),
        (
            "self in the first iterable of a nested function",
            format!("{class}    def f(self):\n        def run():\n            return [self for self in self.x]\n        return run\n"),
            reads_self,
        ),
        (
            "self bound later by the outer function",
            format!("{class}    def f(self):\n        def run():\n            return self.x\n        self = far()\n        return run\n"),
            of_self,
        ),
    ]);
}
