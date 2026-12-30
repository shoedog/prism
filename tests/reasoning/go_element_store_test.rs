//! Go: a store into a container (`m[k] = v`) reaches the reads of the whole container (#1259).
//!
//! `src/cpg/reaching/go_element_store.rs` says which stores and reads take part. Rows as in
//! `keyed_common.rs`: seed `@S`, sink `@K`, default walk. What Go itself does was checked by running
//! the programs; a `known_limit_` row states a wrong answer that is accepted, and its control.

use super::keyed_common::{row, verdict_at, Verdict::*};

const DECLS: &str = r#"type T struct {
	Name, Other string
	L           []string
	M           map[string]string
	X           any
}

func sink(v ...any) {}

func use(v ...any) {}

func f(s string) string { return s }

"#;

fn go(code: &str) -> String {
    format!("package main\n\n{DECLS}{code}\n")
}

/// The body of the caller, and what else the file holds.
fn c(body: &str, more: &str) -> String {
    let parameters = "v, w, k string, ok bool, z T, xs []string";
    go(&format!("func c({parameters}) {{\n{body}}}\n\n{more}"))
}

// ---- Lost on main, reached now. Main: NotReached for each row of this part ----

row!(
    map_argument,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m["a"] = s
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    map_variable_key,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    slice_argument,
    "m.go",
    &c(
        r#"	s := v // @S
	m := make([]string, 3)
	m[0] = s
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    array_argument,
    "m.go",
    &c(
        r#"	s := v // @S
	var m [3]string
	m[0] = s
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    container_is_a_parameter,
    "m.go",
    &c(
        r#"	s := v // @S
	xs[0] = s
	sink(xs) // @K
"#,
        ""
    ),
    Reached
);
row!(
    returned,
    "m.go",
    &go(r#"func mk(v string) map[string]string {
	m := map[string]string{}
	m["a"] = v
	return m
}

func g(v string) {
	s := v // @S
	r := mk(s)
	sink(r) // @K
}"#),
    Reached
);
row!(
    callee_whole,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	get(m)
"#,
        r#"func get(p map[string]string) {
	sink(p) // @K
}"#
    ),
    Reached
);
row!(
    callee_ranges,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	get(m)
"#,
        r#"func get(p map[string]string) {
	for _, x := range p {
		sink(x) // @K
	}
}"#
    ),
    Reached
);
row!(
    callee_reads_the_key,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m["a"] = s
	get(m)
"#,
        r#"func get(p map[string]string) {
	x := p["a"]
	sink(x) // @K
}"#
    ),
    Reached
);
row!(
    result_of_a_callee,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	a := first(m)
	sink(a) // @K
"#,
        r#"func first(p map[string]string) string {
	return p["a"]
}"#
    ),
    Reached
);
row!(
    /// Another key ends nothing.
    two_stores_first,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m["a"] = s
	m["b"] = w
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    two_stores_in_a_loop,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	for range xs {
		m["a"] = s
		m["b"] = w
	}
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    store_in_a_branch,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	if ok {
		m[k] = s
	}
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    /// The read stands above the store and runs again.
    next_round_of_a_loop,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	for range xs {
		sink(m) // @K
		m[k] = s
	}
"#,
        ""
    ),
    Reached
);
row!(
    replaced_in_one_arm,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	if ok {
		m = nil
	}
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    stored_in_a_field,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	z.X = m
	sink(z.X) // @K
"#,
        ""
    ),
    Reached
);
row!(
    in_a_literal,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	sink([]any{m}) // @K
"#,
        ""
    ),
    Reached
);
row!(
    sent,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	ch := make(chan any, 1)
	m[k] = s
	ch <- m // @K
"#,
        ""
    ),
    Reached
);
row!(
    copied,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	n := m
	sink(n) // @K
"#,
        ""
    ),
    Reached
);
row!(
    appended,
    "m.go",
    &c(
        r#"	s := v // @S
	m := make([]string, 3)
	m[0] = s
	n := append(m, w)
	sink(n) // @K
"#,
        ""
    ),
    Reached
);
row!(
    key_enters_the_map,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[s] = w
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    added_to,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] += s
	sink(m) // @K
"#,
        ""
    ),
    Reached
);

// ---- Never reached: true, and main says so too ----

row!(
    replaced_after,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	m = map[string]string{}
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    replaced_in_both_arms,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	if ok {
		m = nil
	} else {
		m = map[string]string{}
	}
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    renewed_in_the_loop,
    "m.go",
    &c(
        r#"	s := v // @S
	var m map[string]string
	for range xs {
		m = map[string]string{}
		sink(m) // @K
		m[k] = s
	}
"#,
        ""
    ),
    NotReached
);
row!(
    renewed_by_a_range_header,
    "m.go",
    &c(
        r#"	s := v // @S
	var m map[string]string
	var ms []map[string]string
	for _, m = range ms {
		sink(m) // @K
		m[k] = s
	}
"#,
        ""
    ),
    NotReached
);
row!(
    read_before,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	sink(m) // @K
	m[k] = s
"#,
        ""
    ),
    NotReached
);
row!(
    other_arm,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	if ok {
		m[k] = s
	} else {
		sink(m) // @K
	}
"#,
        ""
    ),
    NotReached
);
row!(
    shadowed,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	if ok {
		m := map[string]string{}
		m[k] = s
	}
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    replaced_by_a_function_literal,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	renew := func() { m = map[string]string{} }
	m[k] = s
	renew()
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    replaced_through_a_pointer,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	p := &m
	m[k] = s
	*p = map[string]string{}
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    length,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	n := len(m)
	sink(n) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    constant_result,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	a := count(m)
	sink(a) // @K
"#,
        r#"func count(p map[string]string) int {
	use(p)
	return 7
}"#
    ),
    NotReached
);
row!(
    sibling_of_the_container,
    "m.go",
    &c(
        r#"	s := v // @S
	z.M[k] = s
	sink(z.L) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    other_field_in_the_callee,
    "m.go",
    &c(
        r#"	s := v // @S
	d := z
	d.M[k] = s
	get(d)
"#,
        r#"func get(p T) {
	use(p)
	sink(p.Name) // @K
}"#
    ),
    NotReached
);

// ---- Reached before and after: a store into a container refuses no argument (#1301) ----

row!(
    field_only_formal_keeps_the_argument,
    "m.go",
    &c(
        r#"	d := z // @S
	d.M[k] = w
	get(d)
"#,
        r#"func get(p T) {
	sink(p.Name) // @K
}"#
    ),
    Reached
);
row!(
    element_copied_out,
    "m.go",
    &c(
        r#"	ys := []T{z} // @S
	ys[0] = z
	d := ys[0]
	get(d)
"#,
        r#"func get(p T) {
	sink(p.Name) // @K
}"#
    ),
    Reached
);
row!(
    returned_field_beside_a_map,
    "m.go",
    &c(
        r#"	d := z // @S
	m := map[string]string{}
	m[k] = w
	a := name(d, m)
	sink(a) // @K
"#,
        r#"func name(p T, q map[string]string) string {
	return p.Name
}"#
    ),
    Reached
);
row!(
    /// Main: Boundary too. NotReached when a store into `m` counts as a field.
    computed_from_the_map,
    "m.go",
    &c(
        r#"	m := map[string]T{"a": z} // @S
	m[k] = T{}
	d := build(m)
	get(d)
"#,
        r#"func build(m map[string]T) T { return m["a"] }

func get(p T) {
	sink(p.Name) // @K
}"#
    ),
    Boundary
);
row!(
    /// The callee reads the container only through a selector; a store to a field would refuse the call. Main: Reached too.
    method_value_of_the_container,
    "m.go",
    &c(
        r#"	m := made(v) // @S
	m["k"] = "w"
	get(m)
"#,
        r#"type L map[string]string

func (l L) Keys() string { return l["a"] }

func made(x string) L { return L{"a": x} }

func get(p L) {
	f := p.Keys
	sink(f) // @K
}"#
    ),
    Reached
);

// ---- Store inputs on a shared line and flow through map keys ----

fn map_store(store: &str, reader: &str) -> String {
    c(
        &format!(
            r#"	s := v // @S
	m := map[string]string{{"k": "fixed"}}
	n := map[string]string{{}}
	var other string
	var ok bool
	seen := map[string]bool{{}}
	{store}
	get(m)
	_, _, _, _ = n, other, ok, seen
"#
        ),
        &format!(
            "func get(p map[string]string) {{\n{reader}\n}}\n\nfunc pair(s string) (string, bool) {{ return s, true }}\n\nfunc pair2(s string) (string, string) {{ return s, s }}\n\nfunc both(a, b string) (string, string) {{ return a + b, b }}\n\ntype box struct{{ f bool }}\n\nfunc at(s string) *box {{ return &box{{}} }}\n\nfunc with(f func(string) string, _ map[string]bool) (string, bool) {{ return f(\"\"), true }}\n\ntype named struct{{ s string }}\n\nfunc made(n named, _ map[string]bool, more ...string) (string, bool) {{ return n.s + more[0], true }}\n\nfunc nested(v any, _ map[string]bool) (string, bool) {{ x, _ := v.(string); return x, true }}"
        ),
    )
}

const READ_KEY: &str = r#"	sink(p["k"]) // @K"#;

row!(
    store_input_parallel_targets,
    "m.go",
    &map_store(r#"m["k"], n["k"] = "fixed", s"#, READ_KEY),
    NotReached
);
row!(
    /// Truth: Reached. The refusal applies even if the reaching value is in the right position.
    store_input_known_limit_parallel_values,
    "m.go",
    &map_store(r#"m["k"], other = s, "fixed""#, READ_KEY),
    NotReached
);
row!(
    store_input_two_stores_on_one_line,
    "m.go",
    &map_store(r#"m["k"] = "fixed"; n["k"] = s"#, READ_KEY),
    NotReached
);
row!(
    store_input_ordinary_assignment_on_same_line,
    "m.go",
    &map_store(r#"m["k"] = "fixed"; other = s"#, READ_KEY),
    NotReached
);
row!(
    store_input_one_value,
    "m.go",
    &map_store(r#"m["k"] = s"#, READ_KEY),
    Reached
);
row!(
    store_input_one_call_with_multiple_results,
    "m.go",
    &map_store(r#"m["k"], ok = pair(s)"#, READ_KEY),
    Reached
);
row!(
    store_input_index_of_another_target,
    "m.go",
    &map_store(r#"m["k"], seen[s] = pair("fixed")"#, READ_KEY),
    NotReached
);
row!(
    store_input_field_of_another_target,
    "m.go",
    &map_store(r#"m["k"], at(s).f = pair("fixed")"#, READ_KEY),
    NotReached
);
row!(
    store_input_index_of_another_target_with_comma_ok,
    "m.go",
    &map_store(r#"m["k"], seen[s] = n["k"]"#, READ_KEY),
    NotReached
);
row!(
    /// `n` holds the value, and it is not stored in `m`.
    store_input_container_of_another_target,
    "m.go",
    &map_store(
        "n = map[string]string{\"k\": s}\n\tm[\"k\"], n[\"k\"] = pair2(\"fixed\")",
        READ_KEY
    ),
    NotReached
);
row!(
    /// The parameter `s` of the literal is not the `s` that `seen` is indexed with.
    store_input_index_of_another_target_named_in_a_literal,
    "m.go",
    &map_store(
        r#"m["k"], seen[s] = with(func(s string) string { return "fixed" }, seen)"#,
        READ_KEY
    ),
    NotReached
);
row!(
    /// `s` before the colon is a field.
    store_input_index_of_another_target_named_as_a_field,
    "m.go",
    &map_store(
        r#"m["k"], seen[s] = made(named{s: "fixed"}, seen)"#,
        READ_KEY
    ),
    NotReached
);
row!(
    /// `s` names a parameter.
    store_input_index_of_another_target_in_a_signature_operand,
    "m.go",
    &map_store(
        r#"m["k"], seen[s] = nested([]func(s string){}, seen)"#,
        READ_KEY
    ),
    NotReached
);
row!(
    /// Go does not evaluate the operand of `len` here.
    store_input_index_of_another_target_in_a_constant_operand,
    "m.go",
    &map_store(
        r#"m["k"], seen[s] = nested(len([1]string{s}), seen)"#,
        READ_KEY
    ),
    NotReached
);
row!(
    /// Go does not evaluate the right side of `&&` here.
    store_input_index_of_another_target_in_a_skipped_operand,
    "m.go",
    &map_store(
        r#"m["k"], seen[s] = nested(false && s != "", seen)"#,
        READ_KEY
    ),
    NotReached
);
row!(
    /// Truth: Reached. Only an argument that is `x` or `x[i]` shows that `s` is read.
    store_input_known_limit_index_of_another_target_in_a_nested_operand,
    "m.go",
    &map_store(r#"m["k"], seen[s] = pair(s + "")"#, READ_KEY),
    NotReached
);
row!(
    store_input_index_of_another_target_that_is_an_argument,
    "m.go",
    &map_store(r#"m["k"], seen[s] = made(named{}, seen, (s))"#, READ_KEY),
    Reached
);
row!(
    /// Truth: Reached. `seen` could hold the value itself.
    store_input_known_limit_literal_index_of_another_target,
    "m.go",
    &map_store(r#"m["k"], seen["k"] = pair(s)"#, READ_KEY),
    NotReached
);
row!(
    store_input_targets_that_the_call_reads,
    "m.go",
    &map_store(
        "m[other], n[other] = both(s, n[other])",
        "\tsink(p[\"\"]) // @K"
    ),
    Reached
);
row!(
    store_input_index_beside_targets_that_the_call_reads,
    "m.go",
    &map_store(r#"m["k"], n[s] = both(m["k"], n["k"])"#, READ_KEY),
    NotReached
);
row!(
    store_input_key_beside_a_plain_target,
    "m.go",
    &map_store(
        r#"m[s], (ok) = pair("fixed")"#,
        "\tfor key := range p {\n\t\tsink(key) // @K\n\t}",
    ),
    Reached
);
row!(
    store_input_condition_reads_container,
    "m.go",
    &c(
        r#"	s := v // @S
	t := []bool{false}
	if t[0] = flag(s); !t[0] {
		get(t)
	}
"#,
        r#"func flag(s string) bool { return s != "" }
func get(t []bool) { sink(t[0]) } // @K"#
    ),
    Reached
);
row!(
    store_input_condition_reads_another_variable,
    "m.go",
    &map_store(
        "if m[\"k\"] = \"fixed\"; s != \"\" {\n\t\tuse()\n\t}",
        READ_KEY
    ),
    NotReached
);
row!(
    /// Truth: Reached. The separate read of `ok` on the assignment line makes it ambiguous.
    store_input_known_limit_condition_reads_other_result,
    "m.go",
    &map_store("if m[\"k\"], ok = pair(s); ok {\n\t\tuse()\n\t}", READ_KEY),
    NotReached
);
row!(
    store_input_map_key_reaches_range,
    "m.go",
    &map_store(
        r#"m[s] = "fixed""#,
        "\tfor key := range p {\n\t\tsink(key) // @K\n\t}",
    ),
    Reached
);
row!(
    /// Truth: NotReached. The key reaches the whole map and the walk cannot distinguish elements.
    store_input_known_limit_map_key_reaches_fixed_lookup,
    "m.go",
    &map_store(r#"m[s] = "fixed""#, READ_KEY),
    Reached
);

// ---- Known limits: reached, though the value is not there ----

row!(
    /// The container holds the value; no key is kept. Truth: NotReached.
    known_limit_callee_reads_another_key,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m["a"] = s
	get(m)
"#,
        r#"func get(p map[string]string) {
	x := p["b"]
	sink(x) // @K
}"#
    ),
    Reached
);
row!(
    /// Truth: NotReached. Control: `two_stores_first`.
    known_limit_same_key_again,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m["a"] = s
	m["a"] = w
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    /// Truth: NotReached. Control: `replaced_after`.
    known_limit_deleted,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	delete(m, k)
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    /// Truth: NotReached. Control: `replaced_after`.
    known_limit_cleared,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	clear(m)
	sink(m) // @K
"#,
        ""
    ),
    Reached
);
row!(
    /// The position is taken for a part of the slice, as for a Python list. Truth: NotReached.
    known_limit_index_of_a_slice,
    "m.go",
    &c(
        r#"	i := len(v) // @S
	m := make([]string, 3)
	m[i] = w
	sink(m) // @K
"#,
        ""
    ),
    Reached
);

row!(
    /// A call that replaces the container ends nothing. Truth: NotReached. A field store is the same
    /// on main, and `exact` there. Control: `replaced_after`.
    known_limit_replaced_by_a_method,
    "m.go",
    &c(
        r#"	s := v // @S
	m := R{}
	m[k] = s
	m.Reset()
	sink(m) // @K
"#,
        r#"type R map[string]string

func (r *R) Reset() { *r = R{} }"#
    ),
    Reached
);
row!(
    /// The control of the row above, with a field. Truth: NotReached. Main: Reached.
    known_limit_field_replaced_by_a_method,
    "m.go",
    &c(
        r#"	s := v // @S
	t := T{}
	t.Name = s
	t.Reset()
	sink(t) // @K
"#,
        r#"func (t *T) Reset() { *t = T{} }"#
    ),
    Reached
);
row!(
    /// The same for a container of the package. Truth: NotReached.
    known_limit_replaced_by_a_function,
    "m.go",
    &c(
        r#"	s := v // @S
	held[k] = s
	reset()
	sink(held) // @K
"#,
        r#"var held = map[string]string{}

func reset() { held = map[string]string{} }"#
    ),
    Reached
);

// ---- Known limits: not reached, though the value is there. Main: the same ----

row!(
    /// Control: `map_variable_key`.
    known_limit_container_in_a_field,
    "m.go",
    &c(
        r#"	s := v // @S
	z.M[k] = s
	sink(z.M) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_owner_of_the_container,
    "m.go",
    &c(
        r#"	s := v // @S
	z.M[k] = s
	sink(z) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_field_of_an_element,
    "m.go",
    &c(
        r#"	s := v // @S
	m := make([]T, 3)
	m[0].Name = s
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_nested_index,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]map[string]string{}
	m[k][w] = s
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_parentheses,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	(m)[k] = s
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_through_a_pointer,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	p := &m
	(*p)[k] = s
	sink(*p) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    /// The name stands twice on its line. Truth: Reached.
    known_limit_replaced_from_itself,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	m = clone(m)
	sink(m) // @K
"#,
        r#"func clone(p map[string]string) map[string]string {
	use(p)
	return p
}"#
    ),
    NotReached
);
row!(
    /// The value does not come to the store: `src/ast/go/wrapped_value.rs` takes no element. Control: `map_variable_key`.
    known_limit_value_over_lines,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = f(
		s,
	)
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_counted,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]int{}
	m[s]++
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    /// Refused: a pointer may replace the container. Control: `map_variable_key`.
    known_limit_address_taken,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	use(&m)
	m[k] = s
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    /// Refused: the literal may replace the container.
    known_limit_named_in_a_function_literal,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	show := func() { use(m) }
	m[k] = s
	show()
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_store_in_a_function_literal,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	fill := func() { m[k] = s }
	fill()
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_second_name,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	n := m
	n[k] = s
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    /// Control: `callee_ranges`.
    known_limit_ranged_here,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	for _, x := range m {
		sink(x) // @K
	}
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_part_of_the_slice,
    "m.go",
    &c(
        r#"	s := v // @S
	m := make([]string, 3)
	m[0] = s
	sink(m[:1]) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    known_limit_receiver,
    "m.go",
    &c(
        r#"	s := v // @S
	m := H{}
	m["a"] = s
	x := m.all()
	sink(x) // @K
"#,
        r#"type H map[string]string

func (h H) all() string {
	return h["a"]
}"#
    ),
    NotReached
);
row!(
    /// The graph has one node for both definitions.
    known_limit_two_stores_on_a_line,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m["a"], m["b"] = s, w
	sink(m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    /// The graph has one node for both reads. Control: `map_variable_key`.
    known_limit_two_reads_on_a_line,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	m[k] = s
	sink(m, m) // @K
"#,
        ""
    ),
    NotReached
);
row!(
    /// A function that hides `len`: only the spelling is read.
    known_limit_own_len,
    "m.go",
    &c(
        r#"	s := v // @S
	m := map[string]string{}
	len := func(p map[string]string) string { return p[k] }
	m[k] = s
	n := len(m)
	sink(n) // @K
"#,
        ""
    ),
    NotReached
);

/// A file with the standard header of generated code takes no part. Control: `map_argument`.
#[test]
fn known_limit_generated_file() {
    let code = "func c(v string) {\n\ts := v // @S\n\tm := map[string]string{}\n\tm[\"a\"] = s\n\tsink(m) // @K\n}\n";
    let verdict = |header: &str| verdict_at("m.go", &format!("{header}{}", go(code)), "@K", None);
    assert_eq!(verdict(""), Reached);
    assert_eq!(
        verdict("// Code generated by x. DO NOT EDIT.\n\n"),
        NotReached
    );
    assert_eq!(
        verdict("// Code generated by x. Edit at will.\n\n"),
        Reached
    );
}
