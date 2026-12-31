//! Small programs for `overload_stubs` (#1087), in the format of `name_reads_tests`.

#[test]
fn a_call_runs_the_implementation_and_no_stub() {
    super::name_reads_tests::check(include_str!("name_reads_tests/overloads.json"));
}
