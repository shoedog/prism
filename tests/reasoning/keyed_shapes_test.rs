//! K0 (design KEYED-REACH 6 and 8.2): the shapes of the seven TRUE rows of the blind-40 read
//! of M1-added items (b40-02, 04, 08, 14, 15, 25, 39), rebuilt as small synthetic Python
//! fixtures, so a member-path cut (slice K1 and later) is shown NOT to remove them. Seed `@S`,
//! sink `@K`. Every truth is "reaches". These are the must-stay rows; the sibling-key rows that
//! the cut removes are in `keyed_py_test`, and the native-filter must-stay row of 3a is
//! `k21_native_filter_*` there.
//!
//! A shape that main already misses is pinned as a `known_limit_keyed_*` test (a recall gap,
//! not part of what K1 changes).

use super::keyed_common::{row, Verdict::*};

row!(
    /// b40-02 shape: a whole-object use. The seed stores one key, the callee copies the
    /// container, pops only other keys in a loop and passes the whole dict on. Truth: reaches.
    true_b40_02_whole_object_after_copy_and_pops,
    "m.py",
    r#"
JSON_KEYS = ("position", "metadata")

def test_import():
    config = {}
    config["external_url"] = src()  # @S
    import_dashboard(config)

def import_dashboard(config):
    config = config.copy()
    for key in JSON_KEYS:
        config.pop(key, None)
    Dashboard.import_from_dict(config)  # @K
"#,
    Reached
);

row!(
    /// b40-04 shape: the callee reads the SAME key through `dict.get(form_data, "ranges")` and
    /// uses the result. Truth: reaches (the value is a function of the stored one).
    true_b40_04_same_key_dict_get,
    "m.py",
    r#"
def test_bullet():
    form_data = {}
    form_data["ranges"] = "100"  # @S
    generate(form_data)

def generate(form_data):
    ranges = dict.get(form_data, "ranges")
    if not ranges:
        ranges = [0]
    use(ranges)  # @K
"#,
    Reached
);

row!(
    /// b40-08 shape (weak: the item is the formal's own Def): the container is passed as
    /// argument 1 and binds to a later formal. The sink is the formal's declaration line.
    /// Truth: reaches.
    true_b40_08_formal_def_slot_one,
    "m.py",
    r#"
def test_bullet():
    form_data = {}
    form_data["ranges"] = "100"  # @S
    generate([], form_data)

def generate(data, form_data):  # @K
    return form_data
"#,
    Reached
);

row!(
    /// b40-14 shape (weak: the formal's own Def): a nested key of a dict is stored and the
    /// dict is passed in slot 0. The sink is the formal's declaration line. Truth: reaches.
    true_b40_14_formal_def_nested_key,
    "m.py",
    r#"
def test_import():
    moved = {}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):  # @K
    return config
"#,
    Reached
);

row!(
    /// b40-15 shape: a NON-literal key store in a loop (no tag), the container goes in slot 6,
    /// and the read is `.get(row, 0)` in a function nested in the callee. Truth: reaches.
    known_limit_keyed_true_b40_15_member_only_formal,
    "m.py",
    r#"
def render(subtotals, level):
    row_prefix_depth = {}
    for subtotal in subtotals:
        row_prefix_depth[subtotal.name] = level  # @S
    _apply_rollup_totals(1, 2, 3, 4, 5, 6, row_prefix_depth)

def _apply_rollup_totals(a, b, c, d, e, f, row_prefix_depth):
    def lookup(row):
        row_depth = row_prefix_depth.get(row, 0)
        return rows[:row_depth]  # @K
    return lookup
"#,
    NotReached
);

row!(
    /// b40-25 shape: the callee pops the SAME key (`config.pop("ssh_tunnel")`), hands the
    /// popped value whole to another importer, stores the result on an object, and returns the
    /// object. The sink is the returned whole object. Truth: reaches. Main misses it (the formal is
    /// member-only, reached only through M1's hidden-read binding); see the variant with a Def.
    known_limit_keyed_true_b40_25_member_only_formal,
    "m.py",
    r#"
def test_import():
    moved = {}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):
    ssh_tunnel_config = config.pop("ssh_tunnel")
    database = Database()
    database.ssh_tunnel = SSHTunnel.import_from_dict(ssh_tunnel_config)
    return database  # @K
"#,
    NotReached
);

row!(
    /// b40-39 shape: the container is handed whole to a helper two calls down, which reads the
    /// SAME top-level key with `config.get("ssh_tunnel")`. Truth: reaches.
    known_limit_keyed_true_b40_39_member_only_formal,
    "m.py",
    r#"
def test_import():
    moved = {}
    moved["ssh_tunnel"]["password"] = src()  # @S
    import_database(moved)

def import_database(config):
    _refuse_stored_secret_reuse(config)

def _refuse_stored_secret_reuse(config):
    tunnel = config.get("ssh_tunnel")  # @K
    return tunnel
"#,
    NotReached
);

// ---- the same three shapes with a formal that has a Def (what M1 adds), the must-stay rows ----

row!(
    /// b40-15 shape, formal with a Def (the callee also reads the container bare). Truth:
    /// reaches. Main reaches it; the cut must keep it (the store key is not a literal: no tag).
    true_b40_15_dynamic_key_store_nested_function_read_formal_with_def,
    "m.py",
    r#"
def render(subtotals, level):
    row_prefix_depth = {}
    for subtotal in subtotals:
        row_prefix_depth[subtotal.name] = level  # @S
    _apply_rollup_totals(1, 2, 3, 4, 5, 6, row_prefix_depth)

def _apply_rollup_totals(a, b, c, d, e, f, row_prefix_depth):
    log(row_prefix_depth)
    def lookup(row):
        row_depth = row_prefix_depth.get(row, 0)
        return rows[:row_depth]  # @K
    return lookup
"#,
    Reached
);

row!(
    /// b40-25 shape, formal with a Def, sink on the call that receives the popped value whole.
    /// Truth: reaches. Main reaches it; the read `pop` names the stored top-level key, so the
    /// cut must keep it.
    true_b40_25_pop_same_key_whole_value_passed_on_formal_with_def,
    "m.py",
    r#"
def test_import():
    moved = {}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):
    log(config)
    ssh_tunnel_config = config.pop("ssh_tunnel")
    database = Database()
    database.ssh_tunnel = SSHTunnel.import_from_dict(ssh_tunnel_config)  # @K
    return database
"#,
    Reached
);

row!(
    /// b40-25 shape, formal with a Def, sink on the returned whole object (the item of the
    /// sample). Truth: reaches. Main misses it: the value is stored in an attribute of
    /// `database` and no attribute-to-whole edge exists for Python (2b, F-rows).
    known_limit_keyed_true_b40_25_return_after_attribute_store,
    "m.py",
    r#"
def test_import():
    moved = {}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):
    log(config)
    ssh_tunnel_config = config.pop("ssh_tunnel")
    database = Database()
    database.ssh_tunnel = SSHTunnel.import_from_dict(ssh_tunnel_config)
    return database  # @K
"#,
    NotReached
);

row!(
    /// b40-39 shape, formal with a Def. Truth: reaches. Main reaches it; the read names the
    /// stored top-level key, so the cut must keep it.
    true_b40_39_same_top_level_key_get_two_calls_down_formal_with_def,
    "m.py",
    r#"
def test_import():
    moved = {}
    moved["ssh_tunnel"]["password"] = src()  # @S
    import_database(moved)

def import_database(config):
    _refuse_stored_secret_reuse(config)

def _refuse_stored_secret_reuse(config):
    log(config)
    tunnel = config.get("ssh_tunnel")  # @K
    return tunnel
"#,
    Reached
);
