mod algo_test;
mod alias_edges_cache_test;
mod alias_kill_trace_test;
mod api_defaults_test;
mod ast_fastpath_test;
mod build_profile_fold_test;
mod build_profile_round2_test;
mod build_profile_test;
mod call_stats_jsx_intrinsic_test;
mod call_stats_local_export_test;
mod call_stats_module_routes_test;
mod call_stats_test;
mod call_stats_wrapped_export_test;
mod callers_identity_test;
mod certain_route_review_test;
mod confidence_test;
mod cpp_template_header_test;
mod diagram_e2e_test;
mod diff_inputs_and_ast_fastpath_test;
mod diff_inputs_round2_test;
mod diff_inputs_round3_test;
mod edges_bytes_test;
mod element_recall_notes_test;
mod element_recall_stats_test;
mod empty_review_note_test;
mod free_single_grade_test;
mod go_element_context_test;
mod go_element_stage_test;
mod go_element_store_review_test;
mod go_package_value_review_test;
mod js_cfg_trace_test;
mod js_constant_loop_confidence_test;
mod js_order_test;
mod location_seed_test;
mod member_only_param_test;
mod min_confidence_admission_test;
mod min_confidence_test;
mod nav_closure_reads_test;
mod nav_compat_test;
mod nav_proto_writes_test;
mod nav_react_state_test;
mod nav_sidecar_cache_parity_test;
mod output_test;
mod owner_activation_test;
mod provenance_request_reads_test;
mod py_cfg_trace_test;
mod python_order_test;
mod readme_test;
mod review_compact_test;
mod review_no_diagrams_test;
mod routes_matrix_test;
mod sarif_shape_test;
mod sarif_test;
mod schema_support;
mod skills_test;
mod taint_alias_props_test;
mod taint_constructor_arguments_test;
mod taint_context_cli_test;
mod taint_context_output_test;
mod taint_deleted_file_test;
mod taint_module_bindings_test;
mod taint_parameter_property_test;
mod taint_preexisting_git_test;
mod taint_preexisting_view_test;
mod taint_reaches_free_single_test;
mod taint_reaches_test;
mod taint_sink_strength_view_test;
mod targets_inventory_constructors_test;
mod targets_inventory_field_forms_test;
mod targets_inventory_field_rows_test;
mod targets_inventory_fields_test;
mod targets_inventory_helpers_test;
mod targets_inventory_known_limits_test;
mod targets_inventory_receiver_guards_test;
mod targets_inventory_receiver_projection_test;
mod targets_inventory_s2b_fold_test;
mod targets_inventory_stdlib_amendment_test;
mod targets_inventory_stdlib_declarations_test;
mod targets_inventory_stdlib_fold_test;
mod targets_inventory_stdlib_receivers_test;
mod targets_inventory_stdlib_roots_test;
mod targets_inventory_test;
mod targets_test;
mod ts_wrapped_arguments_test;

mod targets_inventory_matrix_test;

mod validation_test;
mod version_test;

/// The `prism` binary with the repository root as its working directory: cargo runs this package's
/// tests from `crates/prism-review`, and these tests pass repository-relative paths (#701 S5).
pub fn prism_bin() -> Result<assert_cmd::Command, assert_cmd::cargo::CargoError> {
    assert_cmd::Command::cargo_bin("prism").map(|mut command| {
        command.current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        command
    })
}

/// `std::process::Command` form of [`prism_bin`].
pub fn prism_std() -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_prism"));
    command.current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    command
}
