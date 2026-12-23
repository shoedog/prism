//! Member-tag rows of slice K1 beyond the K0 matrix: the writer clauses W0 to W4, stores in
//! transit, the route test and callee selection. Every `*_kept` row is a control (reached before
//! K1 as well, and truly reached, or not decidable from the source); every `*_cut` row is red
//! before K1.

use super::keyed_common::Verdict::*;
use super::keyed_common::{row, row_op};

/// The caller `d["a"] = s; f(d)` followed by the callee source.
macro_rules! callee {
    ($body:expr) => {
        concat!(
            "def t():\n    s = src()\n    d = {}\n    d[\"a\"] = s  # @S\n    f(d)\n\n",
            $body
        )
    };
}

row!(
    /// W0: the callee stores the matching member under the key it then reads.
    w0_store_of_the_tainted_member_kept,
    "m.py",
    callee!("def f(p):\n    p[\"b\"] = p[\"a\"]\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W0: the store runs only after the read, so it cannot feed it.
    w0_store_after_the_read_cut,
    "m.py",
    callee!("def f(p):\n    sink(p[\"b\"])  # @K\n    p[\"b\"] = p[\"a\"]\n"),
    NotReached
);
row!(
    /// W0 route: one loop holds the later store and the read.
    w0_store_later_in_the_same_loop_kept,
    "m.py",
    callee!("def f(p):\n    for i in r:\n        sink(p[\"b\"])  # @K\n        p[\"b\"] = p[\"a\"]\n"),
    Reached
);
row!(
    /// W0: a store under a key that is no literal may be the read's.
    w0_dynamic_key_store_kept,
    "m.py",
    callee!("def f(p, k):\n    p[k] = p[\"a\"]\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// A store in transit: the caller copies the member to another key before the call. No edge
    /// models the keyed read inside one owner, so the tag itself must grow.
    transit_store_in_the_caller_kept,
    "m.py",
    r#"
def t():
    s = src()
    d = {}
    d["a"] = s  # @S
    d["b"] = g(d["a"])
    f(d)

def f(p):
    sink(p["b"])  # @K
"#,
    Reached
);
row!(
    /// The same through a local.
    transit_store_through_a_local_kept,
    "m.py",
    r#"
def t():
    s = src()
    d = {}
    d["a"] = s  # @S
    x = d["a"]
    y = clean(x)
    d["b"] = y
    f(d)

def f(p):
    sink(p["b"])  # @K
"#,
    Reached
);
row!(
    /// A store of an unrelated value under the read key is not a transfer of the member.
    transit_store_of_an_unrelated_value_cut,
    "m.py",
    r#"
def t(z):
    s = src()
    d = {}
    d["a"] = s  # @S
    d["b"] = z
    f(d)

def f(p):
    sink(p["b"])  # @K
"#,
    NotReached
);
row!(
    /// A write through a member: the list under `b` receives the tainted member.
    member_mutator_with_the_tainted_member_kept,
    "m.py",
    callee!("def f(p):\n    p[\"b\"].append(p[\"a\"])\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W1: a callee that writes its formal, called by name.
    w1_writing_callee_kept,
    "m.py",
    callee!("def f(p):\n    fill(p)\n    sink(p[\"b\"])  # @K\n\ndef fill(q):\n    q[\"b\"] = q[\"a\"]\n"),
    Reached
);
row!(
    /// W1 at depth two.
    w1_writing_callee_of_a_callee_kept,
    "m.py",
    callee!("def f(p):\n    g(p)\n    sink(p[\"b\"])  # @K\n\ndef g(q):\n    fill(q)\n\ndef fill(r):\n    r[\"b\"] = r[\"a\"]\n"),
    Reached
);
row!(
    /// W1: a method of that name writes its formal and the receiver is unknown (E4).
    w1_any_method_of_the_name_kept,
    "m.py",
    callee!("def f(p, svc):\n    svc.fill(p)\n    sink(p[\"b\"])  # @K\n\nclass S:\n    def fill(self, q):\n        q[\"b\"] = q[\"a\"]\n"),
    Reached
);
row!(
    /// W1: the slot is selected by keyword.
    w1_keyword_slot_kept,
    "m.py",
    callee!("def f(p):\n    fill(1, q=p)\n    sink(p[\"b\"])  # @K\n\ndef fill(n, q):\n    q[\"b\"] = q[\"a\"]\n"),
    Reached
);
row!(
    /// W1: a read-only callee and an external one.
    w1_read_only_and_external_callees_cut,
    "m.py",
    callee!("def f(p):\n    show(p)\n    ext.send(p)\n    sink(p[\"b\"])  # @K\n\ndef show(q):\n    print(q[\"a\"])\n"),
    NotReached
);
row!(
    /// W1: the callee is a local value, so nothing is known about it.
    w1_local_callable_kept,
    "m.py",
    callee!("def f(p, cb):\n    cb(p)\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W1: a class of the repository keeps the object.
    w1_class_construction_kept,
    "m.py",
    callee!("def f(p):\n    h = Holder(p)\n    h.fill()\n    sink(p[\"b\"])  # @K\n\nclass Holder:\n    def __init__(self, q):\n        self.q = q\n\n    def fill(self):\n        self.q[\"b\"] = self.q[\"a\"]\n"),
    Reached
);
row!(
    /// W1: the callee returns the same object and the result is bound (an alias).
    w1_returned_formal_kept,
    "m.py",
    callee!("def f(p):\n    e = same(p)\n    e[\"b\"] = p[\"a\"]\n    sink(p[\"b\"])  # @K\n\ndef same(q):\n    return q\n"),
    Reached
);
row!(
    /// W1 applies in transit too: a writer runs in the caller before the call.
    w1_writer_in_the_caller_kept,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    d[\"a\"] = s  # @S\n    fill(d)\n    f(d)\n\ndef fill(q):\n    q[\"b\"] = q[\"a\"]\n\ndef f(p):\n    sink(p[\"b\"])  # @K\n",
    Reached
);
row!(
    /// W1 route: the writer ran before the store.
    w1_writer_before_the_store_cut,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    fill(d)\n    d[\"a\"] = s  # @S\n    f(d)\n\ndef fill(q):\n    q[\"c\"] = 1\n\ndef f(p):\n    sink(p[\"b\"])  # @K\n",
    NotReached
);
row!(
    /// W2: `update` with the member.
    w2_update_kept,
    "m.py",
    callee!("def f(p):\n    p.update(b=p[\"a\"])\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W2: `setdefault` with the member.
    w2_setdefault_kept,
    "m.py",
    callee!("def f(p):\n    p.setdefault(\"b\", p[\"a\"])\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W3: an alias writes the member under the read key.
    w3_alias_kept,
    "m.py",
    callee!("def f(p):\n    q = p\n    q[\"b\"] = p[\"a\"]\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W3: the alias is older than the store.
    w3_alias_before_the_store_kept,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    e = d\n    d[\"a\"] = s  # @S\n    e[\"b\"] = d[\"a\"]\n    f(d)\n\ndef f(p):\n    sink(p[\"b\"])  # @K\n",
    Reached
);
row!(
    /// W3: stored into a field.
    w3_stored_in_a_field_kept,
    "m.py",
    callee!("def f(p):\n    ctx.q = p\n    ctx.fill()\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W4: a nested function writes the captured object.
    w4_nested_writer_kept,
    "m.py",
    callee!("def f(p):\n    def fill():\n        p[\"b\"] = p[\"a\"]\n    fill()\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// One occurrence on the line reads the tainted key: the line's single node stays.
    both_keys_on_one_line_kept,
    "m.py",
    callee!("def f(p):\n    sink(p[\"b\"], p[\"a\"])  # @K\n"),
    Reached
);
row!(
    /// An f-string key is not a plain literal.
    interpolated_store_key_kept,
    "m.py",
    "def t(n):\n    s = src()\n    d = {}\n    d[f\"{n}\"] = s  # @S\n    f(d)\n\ndef f(p):\n    sink(p[\"b\"])  # @K\n",
    Reached
);
row!(
    /// An escaped spelling of the same key is not proven different.
    escaped_key_spelling_kept,
    "m.py",
    callee!("def f(p):\n    sink(p[\"\\x61\"])  # @K\n"),
    Reached
);
row!(
    /// The object arrives inside `**kwargs`. No edge binds a collector today (truth: reached), so
    /// the row only pins that; the tag drops at a collector if one is ever bound.
    keyword_collector_is_not_bound,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    d[\"a\"] = s  # @S\n    f(b=d)\n\ndef f(**p):\n    sink(p[\"b\"])  # @K\n",
    NotReached
);
row!(
    /// Two stores, two tags: a read of either key stays.
    two_stores_second_key_kept,
    "m.py",
    "def t():\n    s = src()  # @S\n    d = {}\n    d[\"a\"] = s\n    d[\"b\"] = s\n    f(d)\n\ndef f(p):\n    sink(p[\"b\"])  # @K\n",
    Reached
);
row!(
    /// ... and a third key is cut for both.
    two_stores_third_key_cut,
    "m.py",
    "def t():\n    s = src()  # @S\n    d = {}\n    d[\"a\"] = s\n    d[\"b\"] = s\n    f(d)\n\ndef f(p):\n    sink(p[\"c\"])  # @K\n",
    NotReached
);
row!(
    /// A whole-value taint of the same object keeps every read.
    whole_value_taint_kept,
    "m.py",
    "def t():\n    d = src()  # @S\n    d[\"a\"] = 1\n    f(d)\n\ndef f(p):\n    sink(p[\"b\"])  # @K\n",
    Reached
);
row_op!(
    /// The augmented store reads its own key only.
    augmented_store_of_another_key_cut,
    "m.py",
    callee!("def f(p):\n    p[\"b\"] += 1  # @K\n"),
    "@K",
    "p",
    NotReached
);
row!(
    /// K08's twin: the member became a key, so the loop's labels hold it.
    loop_over_keys_after_the_member_became_a_key_kept,
    "m.py",
    callee!("def f(p):\n    p[p[\"a\"]] = 1\n    for k in p:\n        sink(k)  # @K\n"),
    Reached
);
row!(
    /// Iterating the values reads every member (`print(p)` gives the formal its Def).
    loop_over_values_kept,
    "m.py",
    callee!("def f(p):\n    print(p)\n    for v in p.values():\n        sink(v)  # @K\n"),
    Reached
);
row!(
    /// A bare and a keyed argument on one line: the first formal is the tainted member itself.
    keyed_and_bare_arguments_of_one_call_kept,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    d[\"a\"] = s  # @S\n    f(d)\n\ndef f(p):\n    g(p[\"a\"], p)\n\ndef g(v, q):\n    sink(v[\"b\"])  # @K\n",
    Reached
);
row!(
    /// ... and the second is the object, still tagged (a control: main misses this binding).
    bare_argument_beside_a_keyed_one_not_reached,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    d[\"a\"] = s  # @S\n    f(d)\n\ndef f(p):\n    g(p[\"a\"], p)\n\ndef g(v, q):\n    sink(q[\"b\"])  # @K\n",
    NotReached
);
row!(
    /// Header mappings ignore case.
    keys_differing_in_case_kept,
    "m.py",
    "def t():\n    s = src()\n    d = {}\n    d[\"X-Id\"] = s  # @S\n    f(d)\n\ndef f(p):\n    sink(p[\"x-id\"])  # @K\n",
    Reached
);
row!(
    /// A local names the member that receives the tainted one.
    member_alias_mutator_kept,
    "m.py",
    callee!("def f(p):\n    x = p[\"b\"]\n    x.append(p[\"a\"])\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// A local that is only read.
    member_alias_read_cut,
    "m.py",
    callee!("def f(p):\n    x = p[\"b\"]\n    x.append(1)\n    sink(p[\"b\"])  # @K\n"),
    NotReached
);
row!(
    /// A conditional rebinding to an object built from the old one, over several lines.
    conditional_rebinding_from_the_object_kept,
    "m.py",
    callee!("def f(p):\n    if c:\n        p = merge(\n            p,\n            p[\"a\"],\n        )\n    sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// W3: kept by a container.
    w3_appended_to_a_list_kept,
    "m.py",
    callee!("def f(p, xs):\n    xs.append(p)\n    fix(xs)\n    sink(p[\"b\"])  # @K\n\ndef fix(ys):\n    ys[0][\"b\"] = ys[0][\"a\"]\n"),
    Reached
);
row!(
    /// A `with` target store runs before the block.
    with_target_store_kept,
    "m.py",
    callee!("def f(p):\n    with ctx(p[\"a\"]) as p[\"b\"]:\n        sink(p[\"b\"])  # @K\n"),
    Reached
);
row!(
    /// A type test of a member's local writes nothing into it.
    member_alias_type_test_cut,
    "m.py",
    callee!("def f(p):\n    x = p[\"b\"]\n    y = p[\"a\"]\n    if isinstance(x, list) and isinstance(y, list):\n        sink(p[\"b\"])  # @K\n"),
    NotReached
);
