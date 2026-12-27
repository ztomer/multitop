//! Every integration test of `agent` in one test binary (MON.SPAWNTESTBINS): each
//! `tests/*.rs` is a binary of its own, so cargo links and starts one per file. A
//! test that mutates process state (env, signals to itself, a global allocator, a
//! re-exec of its own binary) stays a file of its own beside this one, named with
//! its reason in `tests/test_rust_test_binaries.py`.
#![cfg(test)]

mod bare_home_seam_test;
mod binary_modes_test;
mod docker_test;
mod docker_transport_test;
mod exec_drain_test;
mod exec_heartbeat_test;
mod exec_lock_test;
mod exec_proto_test;
mod exec_rc_test;
mod exec_reap_test;
mod exec_run_test;
mod exec_serve_test;
mod exec_stop_test;
mod filter_names_test;
mod hwmon_test;
mod mcp_live_test;
mod mcp_stdio;
mod proc_files_test;
mod proc_name_test;
mod proc_test;
mod proto_hello_test;
mod proto_limits_test;
mod proto_test;
mod pure_paths_test;
mod render_layout_test;
mod render_test;
mod runtime_test;
mod sampling_test;
mod scan_macos_test;
mod sieve_test;
mod tty_reply_test;
mod unread_test;
