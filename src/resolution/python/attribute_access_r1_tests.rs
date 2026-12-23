//! Rows from the first review of the attribute rule: bindings the reader of a class body or of a
//! receiver did not see, bases under another name, answers that depended on other files.
use super::attribute_access_tests::{accesses, check, GET, HEAD, OTHER, SET};

const K_READS: &str = "run: o.x reads K @property";
const K_MAY: &str = "run: o.x may read K @property";
const Z_MAY: &str = "run: o.x may read Z @property";
const SUB_MAY: &str = "run: o.x may read Sub @property";
const GUESS: &[&str] = &[K_MAY, Z_MAY];

fn classes() -> String {
    format!("{HEAD}{OTHER}class K:\n{GET}")
}

/// Files instead of one source.
pub(super) fn check_files(rows: &[(&str, &[(&str, &str)], &[&str])]) {
    let mut wrong = Vec::new();
    for (row, files, expected) in rows {
        let found = accesses(files);
        if found != *expected {
            wrong.push(format!(
                "{row}:\n  found    {found:?}\n  expected {expected:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_constructed_local_bound_again_is_unknown_whatever_the_form() {
    let after = |code: &str| {
        let classes = classes();
        format!("{classes}def run(v):\n    o = K()\n{code}    return o.x\n")
    };
    let case = |pattern: &str| {
        let code = format!("    match v:\n        case {pattern}:\n            pass\n");
        after(&code)
    };
    check(&[
        ("import", after("    import o\n"), GUESS),
        ("import of a submodule", after("    import o.sub\n"), GUESS),
        ("import as", after("    import other as o\n"), GUESS),
        ("from import", after("    from p import o\n"), GUESS),
        ("from import as", after("    from p import q as o\n"), GUESS),
        ("type", after("    type o = int\n"), GUESS),
        ("del", after("    del o\n"), GUESS),
        (
            "except as",
            after("    try:\n        v()\n    except E as o:\n        pass\n"),
            GUESS,
        ),
        (
            "except* as",
            after("    try:\n        v()\n    except* E as o:\n        pass\n"),
            GUESS,
        ),
        ("case o", case("o"), GUESS),
        ("case [*o]", case("[*o]"), GUESS),
        ("case {**o}", case("{**o}"), GUESS),
        ("case U(x=o)", case("U(x=o)"), GUESS),
        ("case U() as o", case("U() as o"), GUESS),
        ("case [o, _]", case("[o, _]"), GUESS),
        ("case {'a': o}", case("{'a': o}"), GUESS),
        ("nothing", after(""), &[K_READS]),
        ("another name", after("    import p\n    del v\n"), &[K_READS]),
        (
            "del below the access in a loop",
            format!(
                "{}def run(v):\n    for i in v:\n        o = K()\n        i(o.x)\n        del o\n",
                classes()
            ),
            GUESS,
        ),
        (
            "an import below the access",
            format!(
                "{}def run(v):\n    o = K()\n    y = o.x\n    import o\n    return y\n",
                classes()
            ),
            &[K_READS],
        ),
        (
            "a declared local bound by an exception",
            format!(
                "{}def run(v):\n    o: K\n    try:\n        v()\n    except E as o:\n        return o.x\n",
                classes()
            ),
            GUESS,
        ),
    ]);
}

#[test]
fn a_statement_that_binds_the_receiver_beside_the_access_is_refused() {
    let with = |code: &str| format!("{}def run(o: K, v):\n{code}", classes());
    let writes = |code: &str| format!("{HEAD}{OTHER}class K:\n{GET}{SET}def run(o: K, v):\n{code}");
    check(&[
        (
            "a target beside the write",
            writes("    o, o.x = K(), 3\n"),
            &[],
        ),
        (
            "a walrus in a default",
            with("    def g(a=(o := v())):\n        pass\n    return o.x\n"),
            GUESS,
        ),
        (
            "a walrus in a decorator",
            with("    @v(o := v())\n    def g():\n        pass\n    return o.x\n"),
            GUESS,
        ),
        (
            "a walrus in a class header",
            with("    class C(o := v()):\n        pass\n    return o.x\n"),
            GUESS,
        ),
        (
            "a walrus in a lambda default",
            with("    g = lambda a=(o := v()): a\n    return o.x\n"),
            GUESS,
        ),
        (
            "self beside the write",
            format!("{HEAD}{OTHER}class K:\n{GET}{SET}    def run(self, v):\n        self, self.x = K(), 3\n"),
            &[],
        ),
        (
            "self and a walrus in a default",
            format!("{HEAD}{OTHER}class K:\n{GET}    def run(self, v):\n        def g(a=(self := v())):\n            pass\n        return self.x\n"),
            &["run: self.x may read K @property"],
        ),
        (
            "self and a walrus in a lambda default",
            format!("{HEAD}{OTHER}class K:\n{GET}    def run(self, v):\n        g = lambda a=(self := v()): a\n        return self.x\n"),
            &["run: self.x may read K @property"],
        ),
        (
            "self and a walrus in the body of a lambda",
            format!("{HEAD}{OTHER}class K:\n{GET}    def run(self, v):\n        g = lambda: (self := v())\n        return self.x\n"),
            &["run: self.x reads K @property"],
        ),
        (
            "the value of the statement that binds it",
            with("    o = o.x\n    return o\n"),
            GUESS,
        ),
        (
            "the context of a with that binds it",
            with("    with o.x() as o:\n        pass\n"),
            &["run: o.x reads K @property"],
        ),
    ]);
}

#[test]
fn a_star_formal_and_a_class_of_the_enclosing_class_body_are_not_the_class() {
    let classes = classes();
    check(&[
        (
            "*o in an inner function",
            format!("{classes}def f(o: K):\n    def run(*o: object):\n        return o.x\n    return run\n"),
            GUESS,
        ),
        (
            "**o in an inner function",
            format!("{classes}def f(o: K):\n    def run(**o):\n        return o.x\n    return run\n"),
            GUESS,
        ),
        ("*o: K", format!("{classes}def run(*o: K):\n    return o.x\n"), GUESS),
        ("**o: K", format!("{classes}def run(**o: K):\n    return o.x\n"), GUESS),
        ("after a star", format!("{classes}def run(*a, o: K):\n    return o.x\n"), &[K_READS]),
        (
            "an annotation that names a nested class",
            format!("{classes}class H:\n    class K:\n        x = 2\n    def run(self, o: K):\n        return o.x\n"),
            GUESS,
        ),
        (
            "a constructor does not see the class body",
            format!("{classes}class H:\n    class K:\n        x = 2\n    def run(self):\n        o = K()\n        return o.x\n"),
            &[K_READS],
        ),
    ]);
}

#[test]
fn a_binding_the_reader_does_not_follow_leaves_the_slot_unknown() {
    let run = "def run(o: K, v):\n    return o.x\n";
    let body = |code: &str| format!("{HEAD}{OTHER}class K:\n{GET}{code}{run}");
    let below =
        |code: &str| format!("{HEAD}{OTHER}class B:\n{GET}class K(B):\n{code}    y = 1\n{run}");
    let guess_b: &[&str] = &["run: o.x may read B @property", Z_MAY];
    check(&[
        ("for", body("    for x in A:\n        pass\n"), GUESS),
        ("with", body("    with A as x:\n        pass\n"), GUESS),
        ("import", body("    import x\n"), GUESS),
        ("from import", body("    from p import q as x\n"), GUESS),
        ("del", body("    del x\n"), GUESS),
        ("augmented", body("    x += 1\n"), GUESS),
        ("walrus", body("    y = (x := 1)\n"), GUESS),
        ("type", body("    type x = int\n"), GUESS),
        ("global", body("    global x\n    x = 1\n"), GUESS),
        (
            "except as",
            body("    try:\n        y = 1\n    except E as x:\n        pass\n"),
            GUESS,
        ),
        (
            "a capture",
            body("    match A:\n        case x:\n            pass\n"),
            GUESS,
        ),
        (
            "over a base: capture",
            below("    match A:\n        case x:\n            pass\n"),
            guess_b,
        ),
        ("over a base: import", below("    import x\n"), guess_b),
        (
            "the else of a loop",
            body("    for i in A:\n        pass\n    else:\n        x = 5\n"),
            &[K_MAY],
        ),
        (
            "__slots__ of a tuple",
            below("    __slots__ = ('x', 'z')\n"),
            &[],
        ),
        ("__slots__ of a string", below("    __slots__ = 'x'\n"), &[]),
        (
            "__slots__ two bases up",
            format!(
                "{HEAD}{OTHER}class A:\n    __slots__ = ('x',)\n    def __init__(self):\n        self.x = 1\n\
                 class B(A):\n    pass\nclass K(B):\n    pass\n{run}"
            ),
            &[],
        ),
        (
            "__slots__ of other names",
            below("    __slots__ = ('z',)\n"),
            &["run: o.x reads B @property"],
        ),
        (
            "a comprehension binds its own name",
            body("    y = [x for x in A]\n"),
            &[K_READS],
        ),
        (
            "a method binds a local",
            body("    def m(self):\n        import x\n"),
            &[K_READS],
        ),
    ]);
}

#[test]
fn a_conditional_binding_keeps_the_answer_of_the_base() {
    let base = format!("{HEAD}{OTHER}class B:\n{GET}");
    let stub = "    if TYPE_CHECKING:\n        @property\n        def x(self): ...\n";
    let method = "    if TYPE_CHECKING:\n        def x(self): ...\n";
    let on_self = "    def run(self):\n        return self.x\n";
    let typed = "def run(o: K):\n    return o.x\n";
    let b: &str = "run: o.x may read B @property";
    let stub_row: &str = "run: o.x may read (conditional) @property";
    check(&[
        (
            "a stub, self",
            format!("{base}class K(B):\n{stub}{on_self}"),
            &[
                "run: self.x may read (conditional) @property",
                "run: self.x may read B @property",
            ],
        ),
        (
            "a stub method, self",
            format!("{base}class K(B):\n{method}{on_self}"),
            &["run: self.x may read B @property"],
        ),
        (
            "a stub, typed",
            format!("{base}class K(B):\n{stub}{typed}"),
            &[stub_row, b],
        ),
        (
            "both branches bind it",
            format!(
                "{base}class K(B):\n    if A:\n        x = 1\n    else:\n        x = 2\n{typed}"
            ),
            &[],
        ),
    ]);
}

#[test]
fn a_header_keyword_or_a_lookup_hook_leaves_the_access_open() {
    let run = "def run(o: K):\n    return o.x\n";
    let class = |header: &str, body: &str| format!("{HEAD}{OTHER}class K{header}:\n{body}{run}");
    let hook = "    def __getattr__(self, n):\n        return 1\n";
    let raw = "    def __getattribute__(self, n):\n        return 1\n";
    let store = "    def __init__(self):\n        self.x = 1\n";
    let based = |hook: &str, body: &str| {
        format!("{HEAD}{OTHER}class B:\n{hook}    y = 1\nclass K(B):\n{body}{run}")
    };
    let z: &[&str] = &[Z_MAY];
    check(&[
        ("no header", class("", "    y = 1\n"), &[]),
        ("empty header", class("()", "    y = 1\n"), &[]),
        ("metaclass", class("(metaclass=M)", "    y = 1\n"), z),
        ("**kw", class("(**kw)", "    y = 1\n"), z),
        ("metaclass and a store", class("(metaclass=M)", store), z),
        ("hook and nothing", class("", hook), z),
        (
            "hook and a value",
            class("", &format!("{hook}    x = 1\n")),
            &[],
        ),
        ("hook and a store", class("", &format!("{hook}{store}")), z),
        (
            "raw hook and a value",
            class("", &format!("{raw}    x = 1\n")),
            z,
        ),
        ("hook in the base and a store", based(hook, store), z),
        (
            "raw hook in the base and a value",
            based(raw, "    x = 1\n"),
            z,
        ),
        ("no hook in the base and a store", based("", store), &[]),
        (
            "hook and a property",
            class("", &format!("{hook}{GET}")),
            &[K_READS],
        ),
    ]);
}

#[test]
fn a_base_under_another_name_is_the_same_base() {
    let empty = "class K:\n    pass\ndef run(o: K):\n    return o.x\n";
    let sub = |head: &str, base: &str| format!("{head}class Sub({base}):\n{GET}");
    let import_as = sub("from a import K as Core\n", "Core");
    let module_as = sub("import a as m\n", "m.K");
    let assigned = sub("from a import K\nCore = K\n", "Core");
    let chosen = sub("from a import K\nCore = K if A else object\n", "Core");
    let built = sub("from a import K\nCore = make(K)\n", "Core");
    let called = sub("from a import make\n", "make()");
    let starred = sub("bases = ()\n", "*bases");
    let reexport = "from a import K as Public\n";
    let factory = format!(
        "def make(base):\n    class Sub(base):\n    {}\n    return Sub\n",
        GET.replace("\n", "\n    ")
    );
    let through = sub("from c import Public\n", "Public");
    let unrelated = sub("from a import K\n", "Far");
    let property = format!("class B:\n{GET}");
    let annotated =
        "from a import B as _B\nclass K(_B):\n    x: int\ndef run(o: K):\n    return o.x\n";
    let protocol = |head: &str, base: &str| {
        format!("{head}class K({base}):\n    x = 1\ndef run(o: K):\n    return o.x\n")
    };
    let p_as = protocol("from typing import Protocol as P\n", "P");
    let p_sub = protocol(
        "from typing import Protocol\nclass Q(Protocol):\n    z: int\n",
        "Q, Protocol",
    );
    let implements = p_sub.replace("(Q, Protocol)", "(Q)");
    let property_k = format!("class K:\n{GET}");
    let derived_k =
        format!("from a import K as Core\nclass K(Core):\n{GET}def run(o: K):\n    return o.x\n");
    let namesake = "from p import make\nBase = make()\nclass Z(Base):\n    pass\n";
    check_files(&[
        (
            "import as",
            &[("a.py", empty), ("b.py", &import_as)],
            &[SUB_MAY],
        ),
        (
            "module as",
            &[("a.py", empty), ("b.py", &module_as)],
            &[SUB_MAY],
        ),
        (
            "assigned",
            &[("a.py", empty), ("b.py", &assigned)],
            &[SUB_MAY],
        ),
        (
            "a class factory",
            &[("a.py", empty), ("b.py", &factory)],
            &[SUB_MAY],
        ),
        ("chosen", &[("a.py", empty), ("b.py", &chosen)], &[SUB_MAY]),
        ("built", &[("a.py", empty), ("b.py", &built)], &[SUB_MAY]),
        ("called", &[("a.py", empty), ("b.py", &called)], &[SUB_MAY]),
        (
            "starred",
            &[("a.py", empty), ("b.py", &starred)],
            &[SUB_MAY],
        ),
        (
            "a renaming re-export",
            &[("a.py", empty), ("b.py", &through), ("c.py", reexport)],
            &[SUB_MAY],
        ),
        (
            "another base",
            &[("a.py", empty), ("b.py", &unrelated)],
            &[],
        ),
        (
            "an annotation under an aliased base",
            &[("a.py", &property), ("b.py", annotated)],
            &["run: o.x may read B @property"],
        ),
        ("Protocol as", &[("a.py", OTHER), ("b.py", &p_as)], &[Z_MAY]),
        (
            "a protocol of a protocol",
            &[("a.py", OTHER), ("b.py", &p_sub)],
            &[Z_MAY],
        ),
        (
            "a class that implements a protocol is none itself",
            &[("a.py", OTHER), ("b.py", &implements)],
            &[],
        ),
        (
            "a base called like the class itself",
            &[("a.py", &property_k), ("b.py", &derived_k)],
            &["run: o.x reads K @property"],
        ),
        (
            "a namesake with a computed base",
            &[("a.py", empty), ("b.py", OTHER), ("c.py", namesake)],
            &[],
        ),
    ]);
}

#[test]
fn an_answer_does_not_depend_on_unrelated_files() {
    let get = GET.replace("    ", "        ");
    let conditional =
        format!("class K:\n    if A:\n{get}    else:\n{get}def run(o: K):\n    return o.x\n");
    let reads: &[&str] = &[
        "run: o.x may read (conditional) @property",
        "run: o.x may read (conditional) @property",
    ];
    check_files(&[
        (
            "only a conditional accessor",
            &[("a.py", &conditional)],
            reads,
        ),
        (
            "with another class of the name",
            &[("a.py", &conditional), ("b.py", OTHER)],
            reads,
        ),
    ]);
}

/// A chain of `@C16.x.setter` longer than the budget: the answer at one class is the same
/// whichever access is read first.
#[test]
fn a_long_chain_of_copies_gives_one_answer_in_any_order() {
    let mut chain = format!("class C0:\n{GET}");
    for i in 1..24 {
        let below = i - 1;
        chain.push_str(&format!(
            "class C{i}(C{below}):\n    @C{below}.x.setter\n    def x(self, v):\n        pass\n"
        ));
    }
    let read = |name: &str, class: usize| {
        format!("from m import C{class}\ndef {name}(o: C{class}):\n    return o.x\n")
    };
    let (near, far) = (read("near", 12), read("far", 23));
    let rows = |first: &str, second: &str| {
        accesses(&[("a.py", first), ("b.py", second), ("m.py", &chain)])
    };
    let answer = rows(&near, &far);
    assert_eq!(answer, rows(&far, &near));
    assert!(answer.contains(&"near: o.x reads C0 @property".to_string()));
}

#[test]
fn a_starred_target_writes_the_attribute() {
    let write = |code: &str| {
        format!("{HEAD}{OTHER}class K:\n{GET}{SET}    def run(self, v):\n        {code}\n")
    };
    let writes: &[&str] = &["run: self.x writes K @x.setter"];
    // The grammar takes the star into the attribute.
    let starred: &[&str] = &["run: *self.x writes K @x.setter"];
    check(&[
        ("first", write("*self.x, b = v"), starred),
        ("last", write("b, *self.x = v"), writes),
    ]);
}

/// Every way a header can name a base: each `Sub` is below `K` or can be.
#[test]
fn every_spelling_of_a_base_is_followed() {
    let empty = "class K:\n    pass\ndef run(o: K):\n    return o.x\n";
    let sub = |head: &str, base: &str| format!("{head}class Sub({base}):\n{GET}");
    let kept = [
        ("subscript", sub("from a import K as Core\n", "Core[int]")),
        ("a module of a package", sub("from p import a\n", "a.K")),
        ("a dotted module", sub("import p.a\n", "p.a.K")),
        (
            "a tuple of names",
            sub("from a import K\nCore, D = K, int\n", "Core"),
        ),
        ("a chain", sub("from a import K\nCore = D = K\n", "Core")),
        (
            "a loop",
            sub("from a import K\nfor Core in (K,):\n    pass\n", "Core"),
        ),
        ("an attribute", sub("import a as m\nCore = m.K\n", "Core")),
        (
            "a name that gives itself",
            sub("from a import K as Core\nCore = Core\n", "Core"),
        ),
        (
            "or nothing",
            sub(
                "try:\n    from a import K as Core\nexcept E:\n    Core = None\n",
                "Core",
            ),
        ),
        ("behind a star", sub("from a import *\n", "K")),
        ("a call of an attribute", sub("import a\n", "a.make().K")),
    ];
    let mut wrong = Vec::new();
    for (row, source) in &kept {
        let found = accesses(&[("p/a.py", empty), ("p/b.py", source)]);
        if found != [SUB_MAY] {
            wrong.push(format!("{row}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let away = [
        ("a module as a base", sub("import a\n", "a")),
        ("a keyword", sub("", "object, metaclass=M")),
        ("no base", format!("class Sub:\n{GET}")),
        (
            "an alias of another class",
            sub("Far = Near = object\n", "Far"),
        ),
    ];
    for (row, source) in &away {
        let found = accesses(&[("p/a.py", empty), ("p/b.py", source)]);
        assert!(found.is_empty(), "{row}: {found:?}");
    }
}
