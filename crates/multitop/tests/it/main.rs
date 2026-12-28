//! Every integration test of `multitop` in one test binary (MON.SPAWNTESTBINS): each
//! `tests/*.rs` is a binary of its own, so cargo links and starts one per file. A
//! test that mutates process state (env, signals to itself, a global allocator, a
//! re-exec of its own binary) stays a file of its own beside this one, named with
//! its reason in `tests/test_rust_test_binaries.py`.
#![cfg(test)]

mod agent_embed_test;
mod ansi_sgr_test;
mod app_messages_test;
mod app_test;
mod biometric_unlock_test;
mod bugfix_regression_e2e;
mod child_isolation_test;
mod chrome_contrast_test;
mod chrome_resize_test;
#[path = "../common/mod.rs"]
mod common;
mod config_e2e_test;
mod config_preserves_comments_test;
mod configuration_test;
mod control_socket_test;
mod coverage_e2e;
mod coverage_extra;
mod custom_panel_test;
mod draw_banner_test;
mod e2e_password_upgrade_test;
mod edge_cases_test;
mod exec_stop_client_test;
mod exec_window_test;
mod failure_paths_test;
mod fetch_render_test;
mod filter_e2e;
mod filter_scope_test;
mod filtered_dims_test;
mod graphs_test;
mod handle_key_modals_test;
mod headless_modes_test;
#[path = "../live_ssh/mod.rs"]
mod live_ssh;
mod local_agent_test;
mod local_server_seam_test;
mod narrow_and_failing_test;
mod no_real_process_action_test;
mod notices_test;
mod one_prompt_test;
mod ops_agent_hand_over_test;
mod ops_live_test;
mod ops_view_e2e;
mod panel_e2e_test;
mod panel_row0_test;
mod password_argv_live_e2e;
mod password_flows_test;
mod platform_policy_test;
mod repaint_test;
mod roadmap_regression_test;
mod rotate_master_password_test;
mod serve_tls_test;
mod server_settings_test;
mod server_test;
mod ssh_e2e_test;
mod ssh_import_test;
mod stale_frame_test;
mod state_atomic_write_test;
mod stream_packets_test;
mod support_paths_test;
mod tasks_e2e_test;
mod ui_resize_test;
mod ui_test;
mod upgrade_lock_remote_e2e;
mod upgrade_loop_e2e;
mod upgrade_outcomes_test;
mod upgrade_ux_test;
mod upgrade_view_live_e2e;
mod vault_biometric_bind_test;
mod vault_bootstrap_test;
mod vault_review_test;
mod vault_roundtrip_test;
mod vault_upgrade_e2e;
mod view_restore_test;
