//! K0 (design KEYED-REACH 2a): Python literal-key rows. The caller stores one literal key of a
//! container and passes the container; the callee reads some member of it. Seed `@S`, sink `@K`.
//!
//! On main a subscript store taints the whole container, so every read of the bound formal is
//! reached whatever key it names. The `known_limit_keyed_*` tests pin that (or the missed flow)
//! and turn red when the member path is tracked (slice K1 and later).

use super::keyed_common::{row, Verdict::*};

// ---- K01-K04: the direct rows ----------------------------------------------------------------

row!(
    /// K01: the same literal key is read. Truth: reaches.
    k01_same_key_reached,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    v = p["a"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K02: a sibling literal key is read. Truth: NOT reached. Main reaches it (whole container).
    known_limit_keyed_k02_sibling_key,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    f(d)

def f(p):
    v = p["b"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K03: the stored key is not a literal, the read is `p["b"]`. Truth: may reach (tag `*`).
    k03_dynamic_store_key_may_reach,
    "m.py",
    r#"
def t(k):
    d = {"b": "clean"}
    d[k] = src()  # @S
    f(d)

def f(p):
    v = p["b"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K04: the read key is not a literal. Truth: may reach.
    k04_dynamic_read_key_may_reach,
    "m.py",
    r#"
def t(k):
    d = {}
    d["a"] = src()  # @S
    f(d, k)

def f(p, k):
    v = p[k]
    sink(v)  # @K
"#,
    Reached
);

// ---- K05, K06: method reads ------------------------------------------------------------------

row!(
    /// K05: `p.get("a")` on a formal that has a Def (it is also read bare). Truth: reaches.
    k05_get_same_key_formal_with_def_reached,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    log(p)
    v = p.get("a")
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K05: `p.get("a")` on a member-only formal (no bare read, so no Def). Truth: reaches.
    /// Main misses it (a recall gap; the formal has no Def to bind the argument to).
    known_limit_keyed_k05_get_same_key_member_only_formal,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    v = p.get("a")
    sink(v)  # @K
"#,
    NotReached
);

row!(
    /// K06: `p.get("b")` on a formal with a Def. Truth: NOT reached. Main reaches it.
    known_limit_keyed_k06_get_sibling_key,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    log(p)
    v = p.get("b")
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K06: `p.get("b")` on a member-only formal. Truth: NOT reached. Main agrees today because
    /// the formal has no Def; it becomes wrong once such a formal gets one (M1, py-dfg D3b), so
    /// this is an ordinary assertion that must keep holding with the tag.
    k06_get_sibling_key_member_only_formal_not_reached,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    v = p.get("b")
    sink(v)  # @K
"#,
    NotReached
);

row!(
    /// K06: `p.pop("b")` on a formal with a Def. Truth: NOT reached. Main reaches it.
    known_limit_keyed_k06_pop_sibling_key,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    f(d)

def f(p):
    log(p)
    v = p.pop("b")
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K06: `dict.get(p, "b")`. Truth: NOT reached. Main reaches it.
    known_limit_keyed_k06_dict_get_sibling_key,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    v = dict.get(p, "b")
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K06: `"b" in p` (membership of another key). Truth: NOT reached. Main reaches it.
    known_limit_keyed_k06_membership_sibling_key,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    v = "b" in p
    sink(v)  # @K
"#,
    Reached
);

// ---- K07-K11: iteration, whole reads, keyword binding, update --------------------------------

row!(
    /// K07: `for k, v in p.items(): sink(v)`. Truth: reaches. Main misses it (loop targets have
    /// no Def); unchanged by K1.
    known_limit_keyed_k07_items_loop_value,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    for k, v in p.items():
        sink(v)  # @K
"#,
    NotReached
);

row!(
    /// K08: `for k in p: sink(k)` reads the keys. Truth: NOT reached (labels, not values). Python
    /// loop targets have a Def since #1111, so the whole container's taint now reaches the key.
    known_limit_keyed_k08_key_loop,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    for k in p:
        sink(k)  # @K
"#,
    Reached
);

row!(
    /// K09: the whole container is passed on. Truth: reaches.
    k09_whole_read_reached,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    sink(p)  # @K
"#,
    Reached
);

row!(
    /// K10: `f(**d)` with `def f(a, b="clean")`: formal `a` takes the stored key (`b` keeps its
    /// default, so the call is valid). Truth: reaches. Main misses it (keyword binding is not
    /// modelled; lane M3).
    known_limit_keyed_k10_double_star_formal_a,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(**d)

def f(a, b="clean"):
    sink(a)  # @K
    sink(b)  # @L
"#,
    NotReached
);

row!(
    /// K10: `f(**d)`: formal `b` (default) is not stored. Truth: NOT reached.
    k10_double_star_formal_b_not_reached,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(**d)

def f(a, b="clean"):
    sink(a)  # @K
    sink(b)  # @L
"#,
    "@L",
    NotReached
);

row!(
    /// K11: the key is stored by `d.update({"a": s})` with `s = src()` seeded. Truth: reaches.
    /// Main misses it.
    known_limit_keyed_k11_update_store,
    "m.py",
    r#"
def t():
    d = {}
    s = src()  # @S
    d.update({"a": s})
    f(d)

def f(p):
    v = p["a"]
    sink(v)  # @K
"#,
    NotReached
);

// ---- K12-K14: copies, aliases, two calls -----------------------------------------------------

row!(
    /// K12: `q = dict(p); q["b"]`. Truth: NOT reached. Main reaches it.
    known_limit_keyed_k12_dict_copy_sibling_key,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    f(d)

def f(p):
    q = dict(p)
    v = q["b"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K12: `q = p.copy(); q["b"]`. Truth: NOT reached. Main already agrees (the receiver of
    /// `.copy()` is hidden), so this is an ordinary assertion.
    k12_copy_method_sibling_key_not_reached,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    f(d)

def f(p):
    q = p.copy()
    v = q["b"]
    sink(v)  # @K
"#,
    NotReached
);

row!(
    /// K13: `q = p; q["b"]`. Truth: NOT reached. Main reaches it.
    known_limit_keyed_k13_alias_sibling_key,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    f(d)

def f(p):
    q = p
    v = q["b"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K14: two calls, `f(d)` hands its formal to `g(p)`, which reads `q["b"]`. Truth: NOT
    /// reached. Main reaches it.
    known_limit_keyed_k14_two_calls_sibling_key,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    f(d)

def f(p):
    g(p)

def g(q):
    v = q["b"]
    sink(v)  # @K
"#,
    Reached
);

// ---- K15-K17: attribute, index, dataframe ----------------------------------------------------

row!(
    /// K15: store key `"b"`, read attribute `p.b` on a member-only formal (no bare read, so no
    /// Def). Truth: NOT reached (an attribute and a key are never compared). Main agrees only
    /// because the formal has no Def.
    k15_key_store_attribute_read_member_only_not_reached,
    "m.py",
    r#"
def t():
    d = Frame()
    d["b"] = src()  # @S
    f(d)

def f(p):
    v = p.b
    sink(v)  # @K
"#,
    NotReached
);

row!(
    /// K15: the same with a formal that has a Def (it is also read bare). Truth: NOT reached.
    /// Main reaches it (the whole container is tainted and the bare read is a Def use). The
    /// design table lists N for K15; that row is the member-only form above. With the tag an
    /// attribute against a key is never divergent (clause C2), so this stays reached after K1
    /// to K4: the known limit is the unchanged one.
    known_limit_keyed_k15_key_store_attribute_read_formal_with_def,
    "m.py",
    r#"
def t():
    d = Frame()
    d["b"] = src()  # @S
    f(d)

def f(p):
    log(p)
    v = p.b
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K16: list, `l[0] = s`, callee reads `p[1]`. Truth: NOT reached (unless shifted). Main
    /// reaches it. STAYS reached after K1 to K4: an integer index is the member `*` (decision
    /// 4), so this pin is expected to stay green.
    known_limit_keyed_k16_list_index,
    "m.py",
    r#"
def t():
    l = [0, 0]
    l[0] = src()  # @S
    f(l)

def f(p):
    v = p[1]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K17: dataframe, `df["c"] = s`, callee reads `p.columns` (labels) on a formal with a Def. Truth: NOT reached.
    /// Main reaches it. STAYS reached after K1 to K4 (decision 4): attribute reads of a
    /// container are never divergent from a key. Corpus rows: three of the blind-40 sample.
    known_limit_keyed_k17_dataframe_labels,
    "m.py",
    r#"
def t(df):
    df["c"] = src()  # @S
    f(df)

def f(p):
    log(p)
    v = p.columns
    sink(v)  # @K
"#,
    Reached
);

// ---- K18-K19: no call ------------------------------------------------------------------------

row!(
    /// K18: no call, `d["a"] = s; v = d["a"]`. Truth: reaches. Main misses it (no keyed read
    /// edge inside one owner). Unchanged by K1; K6 is the optional recall slice.
    known_limit_keyed_k18_no_call_same_key,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    v = d["a"]
    sink(v)  # @K
"#,
    NotReached
);

row!(
    /// K19: no call, `v = d["b"]`. Truth: NOT reached.
    k19_no_call_sibling_key_not_reached,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    v = d["b"]
    sink(v)  # @K
"#,
    NotReached
);

// ---- K20, K21: the callee moves or writes a key (the rows the writer clause protects) --------

row!(
    /// K20: the callee moves the key, `p["b"] = p.pop("a")`, then reads `p["b"]`. Truth:
    /// reaches. Main reaches it only because the whole container is tainted; with the tag it
    /// is clause W0 (a store into the same object whose key may equal the read's).
    k20_callee_moves_key_reached,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    f(d)

def f(p):
    p["b"] = p.pop("a")
    v = p["b"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K21, the corpus must-stay row of 3a (the native-filter shape): the seed stores one
    /// nested key of a config, a callee copies the container and a second callee writes
    /// `merged["defaultDataMask"] = ...` in place (computed from `merged`), the container is
    /// returned, and the caller reads that key afterwards. Truth: reaches (the written value is
    /// derived from the tainted container). Main reaches it because the whole container is
    /// tainted. A rule that cut a read of another literal key without the writer clause (W1)
    /// would LOSE this flow: the walk would read `merged["defaultDataMask"]` against the tag
    /// `targets`.
    k21_native_filter_callee_copies_and_writes_stays_reached,
    "m.py",
    r#"
def t():
    existing = {}
    existing["targets"] = [{}]
    existing["targets"][0]["column"] = "region"  # @S
    merged = build(existing)
    sink(merged["defaultDataMask"]["extraFormData"])  # @K

def build(cfg):
    merged = dict(cfg)
    apply_default_mask(merged)
    return merged

def apply_default_mask(merged):
    merged["defaultDataMask"] = default_data_mask(merged)

def default_data_mask(merged):
    return {"extraFormData": merged["targets"]}
"#,
    Reached
);

row!(
    /// K21, the same must-stay shape with the writer called from the owner that holds the read:
    /// a callee returns the copy, the writer then runs on it, and the read follows. Truth:
    /// reaches. Main reaches it.
    k21_native_filter_copy_return_then_writer_stays_reached,
    "m.py",
    r#"
def t():
    existing = {}
    existing["targets"] = [{}]
    existing["targets"][0]["column"] = "region"  # @S
    merged = copy_config(existing)
    apply_default_mask(merged)
    sink(merged["defaultDataMask"]["extraFormData"])  # @K

def copy_config(cfg):
    return dict(cfg)

def apply_default_mask(merged):
    merged["defaultDataMask"] = default_data_mask(merged)

def default_data_mask(merged):
    return {"extraFormData": merged["targets"]}
"#,
    Reached
);

row!(
    /// K21, direct form (the case that needs the writer clause at the sink): a one-key store
    /// (`targets`) is passed straight to a callee, which calls an in-place writer on its formal
    /// and then reads the one key the writer set (`defaultDataMask`) on the SAME formal. No
    /// copy and no return sit between the writer and the read, and store and read are one-key
    /// shapes, so only clause W1 keeps it: a cut that read `["defaultDataMask"]` against the
    /// tag `targets` without W1 would lose it. Truth: reaches (the written value derives from
    /// the tainted key). Main reaches it.
    k21_direct_formal_writer_then_sibling_read_stays_reached,
    "m.py",
    r#"
def t():
    existing = {}
    existing["targets"] = src()  # @S
    process(existing)

def process(cfg):
    apply_default_mask(cfg)
    sink(cfg["defaultDataMask"])  # @K

def apply_default_mask(merged):
    merged["defaultDataMask"] = derive(merged)

def derive(merged):
    return merged["targets"]
"#,
    Reached
);

row!(
    /// K21 control for the direct form: the callee called on the formal only READS it, and a
    /// clean `defaultDataMask` was set before the seed, so the sink argument lookup runs and
    /// nothing tainted wrote that key. Truth: NOT reached. Main reaches it (whole container).
    /// With the tag this is the row that distinguishes a read-only callee (cut) from the
    /// writer above (kept).
    known_limit_keyed_k21_direct_formal_read_only_callee_sibling_read,
    "m.py",
    r#"
def t():
    existing = {}
    existing["defaultDataMask"] = "clean"
    existing["targets"] = src()  # @S
    process(existing)

def process(cfg):
    peek_targets(cfg)
    sink(cfg["defaultDataMask"])  # @K

def peek_targets(merged):
    return merged["targets"]
"#,
    Reached
);

row!(
    /// K21, one owner with no call: copy, an in-place display store derived from the container,
    /// and the read. Truth: reaches. Main reaches it (the owner's own def-use flow). A cut must
    /// never fire inside one owner.
    k21_one_owner_inline_writer_stays_reached,
    "m.py",
    r#"
def t():
    existing = {}
    existing["targets"] = [{}]
    existing["targets"][0]["column"] = "region"  # @S
    merged = dict(existing)
    merged["defaultDataMask"] = {"extraFormData": merged["targets"]}
    sink(merged["defaultDataMask"]["extraFormData"])  # @K
"#,
    Reached
);

row!(
    /// K21, one-caller form of the design table: store, a call whose callee writes a new key
    /// from the container in place, and the read of that key, all in one caller. Truth:
    /// reaches. Main misses it (no mutation-return hop: a store into a formal the walk reaches
    /// does not re-enter the caller; K5 and recall item F09).
    known_limit_keyed_k21_one_caller_callee_writes_in_place,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = src()  # @S
    write_b(d)
    sink(d["b"])  # @K

def write_b(m):
    m["b"] = derive(m)

def derive(m):
    return m["a"]
"#,
    NotReached
);

// ---- K22-K24 ---------------------------------------------------------------------------------

row!(
    /// K22: `x = helper(d)`, the helper reads `p["b"]` only. Truth: NOT reached. Main reaches
    /// it (the call-result shortcut). STAYS reached after K1 to K4 (blind-40 row b40-01); it is
    /// removable only once a certified return refuses the shortcut (py-dfg D3).
    known_limit_keyed_k22_call_result_shortcut,
    "m.py",
    r#"
def t():
    d = {"b": "clean"}
    d["a"] = src()  # @S
    x = helper(d)
    sink(x)  # @K

def helper(p):
    return p["b"]
"#,
    Reached
);

row!(
    /// K23: a display store, `d = {"a": s}; f(d)`, read `p["b"]`. Truth: NOT reached. Main
    /// reaches it. STAYS reached after K1 to K4 (display stores are K6, later).
    known_limit_keyed_k23_display_store,
    "m.py",
    r#"
def t():
    d = {"a": src(), "b": "clean"}  # @S
    f(d)

def f(p):
    v = p["b"]
    sink(v)  # @K
"#,
    Reached
);

row!(
    /// K24: nested, `d["a"]["x"] = s`, read `p["a"]["y"]`. Truth: NOT reached. Main reaches it
    /// (cut by slice K4, paths of two components).
    known_limit_keyed_k24_nested_sibling,
    "m.py",
    r#"
def t():
    d = {}
    d["a"] = {"y": "clean"}
    d["a"]["x"] = src()  # @S
    f(d)

def f(p):
    v = p["a"]["y"]
    sink(v)  # @K
"#,
    Reached
);
