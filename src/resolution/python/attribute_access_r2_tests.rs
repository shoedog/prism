//! Rows from the second review of the attribute rule: a base name that cannot be followed to its
//! class, second names of an accessor, slots that are not literal, a walrus in the statement.
use super::attribute_access_r1_tests::check_files;
use super::attribute_access_tests::{check, GET, HEAD, OTHER, SET};

const RUN: &str = "def run(o: K, v):\n    return o.x\n";
const K_READS: &str = "run: o.x reads K @property";
const B_READS: &str = "run: o.x reads B @property";
const K_MAY: &str = "run: o.x may read K @property";
const B_MAY: &str = "run: o.x may read B @property";
const Z_MAY: &str = "run: o.x may read Z @property";
const SUB_MAY: &str = "run: o.x may read Sub @property";

#[test]
fn a_protocol_behind_a_module_of_the_same_name_is_a_protocol() {
    let k = format!("from typing import Protocol\nclass K(Protocol):\n    x = 1\n{RUN}");
    let shim = "from typing import Protocol\n";
    let own = "class Protocol:\n    pass\n";
    check_files(&[
        ("no shim", &[("a.py", &k), ("z.py", OTHER)], &[Z_MAY]),
        (
            "a shim that imports it from its namesake",
            &[("a.py", &k), ("p/typing.py", shim), ("z.py", OTHER)],
            &[Z_MAY],
        ),
        (
            "a stub that defines it",
            &[("a.py", &k), ("p/typing.py", own), ("z.py", OTHER)],
            &[Z_MAY],
        ),
    ]);
}

#[test]
fn a_base_that_cannot_be_followed_to_its_class_keeps_the_getter() {
    let empty = format!("class K:\n    pass\n{RUN}");
    let sub = |head: &str, base: &str| format!("{head}class Sub({base}):\n{GET}");
    let public = "from .a import K as Public\n";
    let rows: &[(&str, &str, String, &str, &[&str])] = &[
        (
            "from the package itself",
            "p/b.py",
            sub("from . import Public\n", "Public"),
            public,
            &[SUB_MAY],
        ),
        (
            "from the package above",
            "p/q/b.py",
            sub("from .. import Public\n", "Public"),
            public,
            &[SUB_MAY],
        ),
        (
            "through the alias of a package",
            "c.py",
            sub("import p as r\n", "r.a.K"),
            public,
            &[SUB_MAY],
        ),
        (
            "through the alias of a package, renamed",
            "c.py",
            sub("import p.a as r\nimport p\n", "p.Public"),
            public,
            &[SUB_MAY],
        ),
        (
            "a module of the package",
            "p/b.py",
            sub("from . import hub\n", "hub.Public"),
            "",
            &[SUB_MAY],
        ),
        (
            "behind a star",
            "p/b.py",
            sub("from . import *\n", "Public"),
            public,
            &[SUB_MAY],
        ),
        (
            "a relative module that is not there",
            "p/b.py",
            sub("from .gone import Public\n", "Public"),
            "",
            &[SUB_MAY],
        ),
        (
            "a name the module does not bind",
            "p/b.py",
            sub("from p import Lazy\n", "Lazy"),
            "def __getattr__(name):\n    return 1\n",
            &[SUB_MAY],
        ),
        (
            "an object that is a value",
            "p/b.py",
            sub("m = load()\n", "m.Public"),
            "",
            &[SUB_MAY],
        ),
        (
            "a star of a module that renames",
            "c.py",
            sub("from p import *\n", "Public"),
            public,
            &[SUB_MAY],
        ),
        (
            "a second name inside a class",
            "p/b.py",
            sub("from .a import K\nclass NS:\n    Alias = K\n", "NS.Alias"),
            "",
            &[SUB_MAY],
        ),
        (
            "a second name inside an imported class",
            "c.py",
            sub("from p import NS\n", "NS.Alias"),
            "from .a import K\nclass NS:\n    Alias = K\n",
            &[SUB_MAY],
        ),
        (
            "an attribute of a call",
            "c.py",
            sub("", "load().Public"),
            "",
            &[SUB_MAY],
        ),
        (
            "an outside package",
            "p/b.py",
            sub("from facade import Public\n", "Public"),
            "",
            &[],
        ),
        (
            "a class of a module with a namesake in another folder",
            "p/b.py",
            sub("from .far import Far\n", "Far"),
            "",
            &[],
        ),
        (
            "a builtin beside a star",
            "p/b.py",
            sub("from . import *\n", "Exception"),
            public,
            &[],
        ),
    ];
    let hub = "from .a import K as Public\n";
    let far = "class Far:\n    pass\n";
    for (row, path, source, init, expected) in rows {
        check_files(&[(
            row,
            &[
                ("p/__init__.py", init),
                ("p/a.py", &empty),
                ("p/far.py", far),
                ("p/hub.py", hub),
                ("p/q/__init__.py", ""),
                ("p/q/far.py", public),
                (path, source),
            ],
            expected,
        )]);
    }
}

#[test]
fn an_annotation_in_one_branch_uncovers_the_base() {
    let base = format!("{HEAD}{OTHER}class B:\n{GET}");
    let getter = GET.replace("    ", "        ");
    check(&[
        (
            "a method in the other branch",
            format!("{base}class K(B):\n    if A:\n        def x(self):\n            return 2\n    else:\n        x: int\n{RUN}"),
            &[B_MAY],
        ),
        (
            "a getter in the other branch and no base",
            format!("{HEAD}{OTHER}class K:\n    if A:\n        x: int\n    else:\n{getter}{RUN}"),
            &["run: o.x may read (conditional) @property"],
        ),
        (
            "an annotation before a getter in a branch",
            format!("{HEAD}{OTHER}class K:\n    x: int\n    if A:\n{getter}{RUN}"),
            &["run: o.x may read (conditional) @property"],
        ),
        (
            "an annotation after a getter in a branch",
            format!("{HEAD}{OTHER}class K:\n    if A:\n{getter}    x: int\n{RUN}"),
            &["run: o.x may read (conditional) @property"],
        ),
    ]);
}

#[test]
fn slots_are_read_as_literal_names_or_not_at_all() {
    let class = |slots: &str| {
        format!("{HEAD}{OTHER}class B:\n{GET}class K(B):\n    __slots__ = {slots}\n{RUN}")
    };
    let open: &[&str] = &[B_MAY, Z_MAY];
    check(&[
        ("a list", class("['x']"), &[]),
        ("a set", class("{'x'}"), &[]),
        ("in parentheses", class("('x')"), &[]),
        ("the key of a dictionary", class("{'x': 'y'}"), &[]),
        ("the value of a dictionary", class("{'y': 'x'}"), &[B_READS]),
        ("another name", class("('y',)"), &[B_READS]),
        ("nothing", class("()"), &[B_READS]),
        ("computed", class("tuple(s for s in A if s != 'x')"), open),
        ("a sum", class("('y',) + A"), open),
        ("a name among them", class("('y', A)"), open),
        ("computed names beside it", class("('x', *A)"), &[]),
        ("a dictionary that takes in another", class("{'y': 1, **A}"), open),
        ("assigned with another name", class("('y',)\n    a, __slots__ = A"), open),
        ("interpolated", class("(f'{A}',)"), open),
        ("two strings beside each other", class("('y' 'z',)"), open),
        ("an escape", class("('\\x78',)"), open),
        ("bound twice", class("('x',)\n    __slots__ = ('y',)"), open),
        ("extended", class("('y',)\n    __slots__ += A"), open),
        (
            "in a branch",
            format!("{HEAD}{OTHER}class B:\n{GET}class K(B):\n    if A:\n        __slots__ = ('x',)\n{RUN}"),
            &[B_MAY],
        ),
        (
            "computed, and an accessor of its own",
            format!("{HEAD}{OTHER}class K:\n    __slots__ = A\n{GET}{RUN}"),
            &[K_READS],
        ),
    ]);
}

#[test]
fn a_walrus_in_the_statement_of_the_access_refuses_it() {
    let head = format!("{HEAD}{OTHER}class K:\n{GET}");
    let guess: &[&str] = &[K_MAY, Z_MAY];
    let run = |code: &str| format!("{head}def run(o: K, v):\n{code}");
    check(&[
        (
            "a condition behind the access",
            run("    return o.x if (o := v()) else None\n"),
            guess,
        ),
        (
            "a comprehension",
            run("    return [o.x for i in v if (o := i)]\n"),
            guess,
        ),
        (
            "the statement before",
            run("    y = o.x\n    return (o := y)\n"),
            &[K_READS],
        ),
        (
            "self",
            format!(
                "{head}    def run(self, v):\n        return self.x if (self := v()) else None\n"
            ),
            &["run: self.x may read K @property"],
        ),
    ]);
}

#[test]
fn a_second_name_of_an_accessor_is_not_followed() {
    let class = |code: &str| {
        format!("{HEAD}{OTHER}class K:\n{code}def run(o: K, v):\n    o.x = v\n    return o.x\n")
    };
    let y = GET.replace("def x", "def y");
    let set = SET.replace("def x", "def y").replace("@x", "@y");
    let branch = y.replace("    ", "        ");
    let again = |code: &str| class(&format!("{y}    x = y\n{code}"));
    let steps = "        x = 0\n        validate()\n        x = y\n";
    let leaves = |word: &str| {
        again(&format!(
            "    for i in A:\n        x = 0\n        if i:\n            {word}\n        x = y\n"
        ))
    };
    check(&[
        ("a getter", again(""), &[Z_MAY]),
        (
            "a setter too",
            class(&format!("{y}{set}    x = y\n")),
            &[Z_MAY],
        ),
        (
            "in parentheses",
            class(&format!("{y}    x = (y)\n")),
            &[Z_MAY],
        ),
        (
            "in a chain",
            class(&format!("{y}    x = z = y\n")),
            &[Z_MAY],
        ),
        (
            "of a second name",
            class(&format!("{y}    z = y\n    x = z\n")),
            &[Z_MAY],
        ),
        (
            "of a getter in a branch",
            class(&format!("    if A:\n{branch}    x = y\n")),
            &[Z_MAY],
        ),
        (
            "to itself",
            class(&format!("{GET}    x = x\n")),
            &[K_MAY, Z_MAY],
        ),
        (
            "over a property",
            class(&format!("{GET}{y}    x = y\n")),
            &[K_MAY, Z_MAY],
        ),
        ("under a property", again(GET), &[K_READS]),
        ("before the other name is finished", again(&set), &[Z_MAY]),
        (
            "in a branch",
            class(&format!("{GET}{y}    if A:\n        x = y\n")),
            &[K_MAY, Z_MAY],
        ),
        (
            "after a try that can stop between",
            again(&format!("    try:\n{steps}    except E:\n        pass\n")),
            &[Z_MAY],
        ),
        (
            "in a with that can stop between",
            again(&format!("    with A:\n{steps}")),
            &[Z_MAY],
        ),
        ("in a loop with break", leaves("break"), &[Z_MAY]),
        ("in a loop with continue", leaves("continue"), &[Z_MAY]),
        (
            "of a method",
            class("    def y(self):\n        return 1\n    x = y\n"),
            &[],
        ),
        ("a name from outside", class("    x = A\n"), &[]),
        ("a value", class("    x = 1\n"), &[]),
        (
            "there and back",
            class(&format!("{GET}    y = x\n    x = y\n")),
            &[K_MAY, Z_MAY],
        ),
        (
            "there and back, read through self",
            format!(
                "class K:\n{GET}    y = x\n    x = y\n    def run(self):\n        return self.x\n"
            ),
            &["run: self.x may read K @property"],
        ),
        (
            "a name no accessor has",
            format!("class K:\n{GET}    z = x\ndef run(o: K):\n    return o.z\n"),
            &[],
        ),
    ]);
}

#[test]
fn many_second_names_are_read_in_one_pass() {
    let y = GET.replace("def x", "def y");
    let again = "    x = y\n    y = x\n".repeat(200);
    let source = format!("{HEAD}{OTHER}class K:\n{y}{again}{RUN}");
    check(&[("each from the other", source, &[Z_MAY])]);
}

#[test]
fn a_keyword_in_the_header_does_not_hide_the_base() {
    let class = |base: &str, body: &str, run: &str| {
        format!("{HEAD}{OTHER}class B:\n{GET}{SET}{base}class K(B, metaclass=M):\n{body}{run}")
    };
    let hook = "    def __getattribute__(self, n):\n        return 1\n";
    let used = "    def run(self, v):\n        self.x = v\n        return self.x\n";
    check(&[
        (
            "self",
            class("", used, ""),
            &["run: self.x reads B @property", "run: self.x writes B @x.setter"],
        ),
        (
            "a formal",
            class("", "    y = 1\n", "def run(o: K, v):\n    o.x = v\n    return o.x\n"),
            &[B_READS, "run: o.x writes B @x.setter"],
        ),
        (
            "a lookup hook in the base",
            class(hook, "    y = 1\n", RUN),
            &[B_MAY, Z_MAY],
        ),
        (
            "a field and a base without the name",
            format!("{HEAD}{OTHER}class B:\n    y = 1\nclass K(B, metaclass=M):\n    def f(self):\n        self.x = 1\n{RUN}"),
            &[Z_MAY],
        ),
        (
            "a field and a base with a keyword",
            format!("{HEAD}{OTHER}class B(metaclass=M):\n    y = 1\nclass K(B):\n    def f(self):\n        self.x = 1\n{RUN}"),
            &[Z_MAY],
        ),
    ]);
}

#[test]
fn a_handler_can_follow_a_finished_definition() {
    let getter = GET.replace("    ", "        ");
    check(&[(
        "try",
        format!("{HEAD}{OTHER}class K:\n    try:\n{getter}        A()\n    except E:\n        pass\n{RUN}"),
        &["run: o.x may read (conditional) @property", Z_MAY],
    ),(
        "a handler that binds it again",
        format!("{HEAD}{OTHER}class K:\n    try:\n{getter}        A()\n    except E:\n        z = 1\n    else:\n        x = 1\n{RUN}"),
        &["run: o.x may read (conditional) @property", Z_MAY],
    )]);
}

#[test]
fn a_getattribute_beside_the_accessor_is_not_exact() {
    let hook = "    def __getattribute__(self, n):\n        return 1\n";
    check(&[
        (
            "in the class",
            format!("{HEAD}{OTHER}class K:\n{hook}{GET}{SET}def run(o: K, v):\n    o.x = v\n    return o.x\n"),
            &["run: o.x may read K @property", "run: o.x may read Z @property", "run: o.x writes K @x.setter"],
        ),
        (
            "a read through the class",
            format!("{HEAD}{OTHER}class K:\n{hook}    @classproperty\n    def x(cls):\n        return 1\ndef run():\n    return K.x\n"),
            &["run: K.x may read Z @property", "run: K.x reads K @classproperty"],
        ),
        (
            "in the base",
            format!("{HEAD}{OTHER}class B:\n{hook}    y = 1\nclass K(B):\n{GET}{RUN}"),
            &[K_MAY, Z_MAY],
        ),
    ]);
}
