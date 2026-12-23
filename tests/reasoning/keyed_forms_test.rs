//! Member-tag rows by syntactic form (slice K1): each way an occurrence of the object can be read,
//! tested, handed on or rebound. `*_cut` rows are red before K1; `*_kept` rows are controls.

use super::keyed_common::row;
use super::keyed_common::Verdict::*;

/// The caller `d["a"] = s; f(d)` followed by the callee source.
macro_rules! callee {
    ($body:expr) => {
        concat!(
            "def t():\n    s = src()\n    d = {}\n    d[\"a\"] = s  # @S\n    f(d)\n",
            $body
        )
    };
}

row!(
    /// A test of the object writes nothing.
    condition_on_the_object_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    x = 1 if p else 2
    y = p == x
    sink(p["b"])  # @K
"#
    ),
    NotReached
);
row!(
    /// The object may be the value of a conditional expression.
    conditional_alias_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    q = p if c else {}
    q["b"] = q["a"]
    sink(p["b"])  # @K
"#
    ),
    Reached
);
row!(
    /// A slice is no literal key.
    slice_of_the_object_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    fix(p[1:])
    sink(p["b"])  # @K
"#
    ),
    Reached
);
row!(
    /// `p.keys()` reads the labels.
    keys_view_loop_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    print(p)
    for k in p.keys():
        sink(k)  # @K
"#
    ),
    NotReached
);
row!(
    /// Parentheses around the read.
    parenthesized_member_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    sink((p["b"]))  # @K
"#
    ),
    NotReached
);
row!(
    /// `or` with a constant.
    default_for_another_member_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    x = p["b"] or 1
    sink(p["b"])  # @K
"#
    ),
    NotReached
);
row!(
    /// `del` writes no value.
    deleted_members_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    del p["c"]
    del p["d"], p["e"]
    sink(p["b"])  # @K
"#
    ),
    NotReached
);
row!(
    /// A loop stores under the read key.
    loop_target_store_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    for p["b"] in p["a"]:
        pass
    sink(p["b"])  # @K
"#
    ),
    Reached
);
row!(
    /// A static method binds no implicit formal.
    static_method_reader_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    S.show(p)
    sink(p["b"])  # @K

class S:
    @staticmethod
    def show(q):
        print(q["a"])
"#
    ),
    NotReached
);
row!(
    /// The same with a writer.
    static_method_writer_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    S.fill(p)
    sink(p["b"])  # @K

class S:
    @staticmethod
    def fill(q):
        q["b"] = q["a"]
"#
    ),
    Reached
);
row!(
    /// A callee held by a local is unknown.
    local_callable_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    with maker() as g:
        g(p)
    sink(p["b"])  # @K
"#
    ),
    Reached
);
row!(
    /// The slot after a star is unknown.
    starred_argument_kept,
    "m.py",
    callee!(
        r#"
def f(p, xs):
    show(*xs, p)
    sink(p["b"])  # @K

def show(q, r):
    print(q)
"#
    ),
    Reached
);
row!(
    /// A callee that rebinds its formal to a copy writes nothing back.
    callee_rebinds_its_formal_cut,
    "m.py",
    callee!(
        r#"
def f(p):
    show(p)
    sink(p["b"])  # @K

def show(q):
    q = dict(q)
    print(q)
"#
    ),
    NotReached
);
row!(
    /// A nested function rebinds the name.
    nonlocal_rebinding_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    def swap():
        nonlocal p
        p = other(p)
    swap()
    sink(p["b"])  # @K
"#
    ),
    Reached
);
row!(
    /// Past eight keys the tag is the whole value.
    more_keys_than_the_cap_kept,
    "m.py",
    callee!(
        r#"
def f(p):
    p["k0"] = p["a"]
    p["k1"] = p["a"]
    p["k2"] = p["a"]
    p["k3"] = p["a"]
    p["k4"] = p["a"]
    p["k5"] = p["a"]
    p["k6"] = p["a"]
    p["k7"] = p["a"]
    sink(p["b"])  # @K
"#
    ),
    Reached
);
