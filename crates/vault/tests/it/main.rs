//! Every integration test of `vault` in one test binary (MON.SPAWNTESTBINS): each
//! `tests/*.rs` is a binary of its own, so cargo links and starts one per file. A
//! test that mutates process state (env, signals to itself, a global allocator, a
//! re-exec of its own binary) stays a file of its own beside this one, named with
//! its reason in `tests/test_rust_test_binaries.py`.
#![cfg(test)]

mod atomic_write_test;
mod change_password_test;
mod default_path_test;
mod durability_test;
mod format_limits_test;
mod params_validation_test;
mod rebind_cure_doc_test;
mod secure_enclave_guard_test;
