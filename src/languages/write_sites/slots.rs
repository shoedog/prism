//! The slot certificate tables, GENERATED from each grammar's `node-types.json` by the stmt-span
//! cert script (`gen_slots.py`; output committed here, never edited by hand). Every
//! (parent kind, slot, child kind) an identifier-like leaf can occupy has a row; the census test
//! recomputes the slots from the grammar and fails on a missing or stale row.
pub(super) mod go_table;
pub(super) mod python_table;
