//! K0 (design KEYED-REACH 6 and 8.2): the shapes of the seven TRUE rows of the blind-40 read
//! of M1-added items (b40-02, 04, 08, 14, 15, 25, 39), rebuilt as small synthetic Python
//! fixtures that run without raising, so a member-path cut (slice K1 and later) is shown NOT
//! to remove them. Seed `@S`, sink `@K` (`@L` for a second sink). Every truth is "reaches".
//! Where the real sink is a single variable (a formal's declaration, a slice operand, a call
//! argument) the row pins that operand's variable path, so another operand of the line cannot
//! stand in for it. The sibling-key rows that the cut removes are in `keyed_py_test`, and the
//! native-filter must-stay rows of 3a are `k21_*` there.
//!
//! A shape that main already misses is pinned as a `known_limit_keyed_*` test (a recall gap,
//! not part of what K1 changes): the member-only formals (only `.get`/`.pop` read them) that
//! M1's hidden-read binding adds, and the return after an attribute store.

use super::keyed_common::{row, row_op, Verdict::*};

row_op!(
    /// b40-02 shape: a whole-object use. The seed stores one key, the callee copies the
    /// container, pops only other keys in a loop and passes the whole dict on. The sink operand
    /// is the whole container `config`. Truth: reaches.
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
    "@K",
    "config",
    Reached
);

row!(
    /// b40-04 shape: the callee reads the SAME key through `dict.get(form_data, "ranges")` and
    /// uses the result (single operand `ranges`). Truth: reaches.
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

row_op!(
    /// b40-08 shape (weak: the item is the formal's own Def): the container is passed as
    /// argument 1 and binds to a later formal. The sink is the formal `form_data` on its
    /// declaration line. Truth: reaches.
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
    "@K",
    "form_data",
    Reached
);

row_op!(
    /// b40-14 shape (weak: the formal's own Def): a nested key of an initialised dict is stored
    /// and the dict is passed in slot 0. The sink is the formal `config` on its declaration
    /// line. Truth: reaches.
    true_b40_14_formal_def_nested_key,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):  # @K
    return config
"#,
    "@K",
    "config",
    Reached
);

row_op!(
    /// b40-15 shape: a NON-literal key store in a loop (no tag), the container goes in slot 6,
    /// and the read is `.get(row, 0)` in a function nested in the callee, which `render` calls with a
    /// stored key; the sink operand is
    /// `row_depth` of the slice. Truth: reaches. Main misses it: the formal is member-only (only
    /// `.get` reads it), so it has no Def to bind the argument to; the true row of the sample is
    /// reached only through M1's hidden-read binding. The variant with a Def, below, is the
    /// must-stay row today.
    known_limit_keyed_true_b40_15_member_only_formal,
    "m.py",
    r#"
def render(subtotals, level):
    row_prefix_depth = {}
    for subtotal in subtotals:
        row_prefix_depth[subtotal.name] = level  # @S
    lookup = _apply_rollup_totals(1, 2, 3, 4, 5, 6, row_prefix_depth)
    return lookup(subtotals[0].name)

def _apply_rollup_totals(a, b, c, d, e, f, row_prefix_depth):
    rows = list(range(10))
    def lookup(row):
        row_depth = row_prefix_depth.get(row, 0)
        return rows[:row_depth]  # @K
    return lookup
"#,
    "@K",
    "row_depth",
    NotReached
);

row_op!(
    /// b40-25 shape: the callee pops the SAME key (`config.pop("ssh_tunnel")`) from the
    /// initialised nested dict and hands the popped value whole to another importer. The sink
    /// operand is the popped value `ssh_tunnel_config`. Truth: reaches. Main misses it (the
    /// formal is member-only, reached only through M1's hidden-read binding); see the variant
    /// with a Def.
    known_limit_keyed_true_b40_25_member_only_formal,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):
    ssh_tunnel_config = config.pop("ssh_tunnel")
    database = Database()
    database.ssh_tunnel = SSHTunnel.import_from_dict(ssh_tunnel_config)  # @K
    return database
"#,
    "@K",
    "ssh_tunnel_config",
    NotReached
);

row_op!(
    /// b40-39 shape, whole-object use: the initialised container is handed whole to a helper;
    /// the sink operand is the whole `config` at that call. Truth: reaches. Main reaches it.
    true_b40_39_whole_object_handed_to_helper,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["password"] = src()  # @S
    import_database(moved)

def import_database(config):
    _refuse_stored_secret_reuse(config)  # @K

def _refuse_stored_secret_reuse(config):
    tunnel = config.get("ssh_tunnel")
    return tunnel
"#,
    "@K",
    "config",
    Reached
);

row_op!(
    /// b40-39 shape, the lookup: the helper reads the SAME top-level key with
    /// `config.get("ssh_tunnel")` and returns it; the sink operand is the returned `tunnel`.
    /// Truth: reaches. Main misses it (member-only formal; M1's hidden-read binding adds it);
    /// see the variant with a Def.
    known_limit_keyed_true_b40_39_lookup_member_only_formal,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["password"] = src()  # @S
    import_database(moved)

def import_database(config):
    _refuse_stored_secret_reuse(config)

def _refuse_stored_secret_reuse(config):
    tunnel = config.get("ssh_tunnel")
    return tunnel  # @K
"#,
    "@K",
    "tunnel",
    NotReached
);

// ---- the same shapes with a formal that has a Def (what M1 adds), the must-stay rows ----

row_op!(
    /// b40-15 shape, formal with a Def (the callee also reads the container bare). Truth:
    /// reaches. Main reaches it; the cut must keep it (the store key is not a literal: no tag).
    true_b40_15_dynamic_key_store_nested_function_read_formal_with_def,
    "m.py",
    r#"
def render(subtotals, level):
    row_prefix_depth = {}
    for subtotal in subtotals:
        row_prefix_depth[subtotal.name] = level  # @S
    lookup = _apply_rollup_totals(1, 2, 3, 4, 5, 6, row_prefix_depth)
    return lookup(subtotals[0].name)

def _apply_rollup_totals(a, b, c, d, e, f, row_prefix_depth):
    rows = list(range(10))
    log(row_prefix_depth)
    def lookup(row):
        row_depth = row_prefix_depth.get(row, 0)
        return rows[:row_depth]  # @K
    return lookup
"#,
    "@K",
    "row_depth",
    Reached
);

row_op!(
    /// b40-25 shape, formal with a Def, sink on the popped value handed on whole. Truth:
    /// reaches. Main reaches it; the read `pop` names the stored top-level key, so the cut must
    /// keep it.
    true_b40_25_pop_same_key_whole_value_passed_on_formal_with_def,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):
    log(config)
    ssh_tunnel_config = config.pop("ssh_tunnel")
    database = Database()
    database.ssh_tunnel = SSHTunnel.import_from_dict(ssh_tunnel_config)  # @K
    return database
"#,
    "@K",
    "ssh_tunnel_config",
    Reached
);

row_op!(
    /// b40-25 shape, formal with a Def, sink on the returned whole object (the item of the
    /// sample). Truth: reaches. Main misses it: the value is stored in an attribute of
    /// `database` and no attribute-to-whole edge exists for Python (2b, F-rows).
    known_limit_keyed_true_b40_25_return_after_attribute_store,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["server_address"] = src()  # @S
    import_database(moved)

def import_database(config):
    log(config)
    ssh_tunnel_config = config.pop("ssh_tunnel")
    database = Database()
    database.ssh_tunnel = SSHTunnel.import_from_dict(ssh_tunnel_config)
    return database  # @K
"#,
    "@K",
    "database",
    NotReached
);

row_op!(
    /// b40-39 shape, the lookup with a formal that has a Def. Truth: reaches. Main reaches it;
    /// the read names the stored top-level key, so the cut must keep it.
    true_b40_39_lookup_same_top_level_key_formal_with_def,
    "m.py",
    r#"
def test_import():
    moved = {"ssh_tunnel": {}}
    moved["ssh_tunnel"]["password"] = src()  # @S
    import_database(moved)

def import_database(config):
    _refuse_stored_secret_reuse(config)

def _refuse_stored_secret_reuse(config):
    log(config)
    tunnel = config.get("ssh_tunnel")
    return tunnel  # @K
"#,
    "@K",
    "tunnel",
    Reached
);
