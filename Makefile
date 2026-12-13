.PHONY: help build test test-all test-ignored test-live clippy clippy-host clippy-targets fmt fmt-check coverage clean audit

help: ## Show available commands
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-15s\033[0m %s\n", $$1, $$2}'

build: ## Build release binary
	./build.sh

build-debug: ## Build debug binary
	./build.sh --debug

test: ## Run all tests (excluding ignored)
	cargo test --workspace

# The live suites: the Python ones (tests/test_*_live.py, the pattern
# tests/live_select.py holds back from the gate's bare `pytest tests/`), then the
# Rust #[ignore] ones. Two targets, so neither suite's failure hides whether the
# other one passes (`make -k test-all` runs both and still fails).
test-all: test-live test-ignored ## Run all tests including ignored and the live SSH suites (~4 min of real hosts)

# The ignored half runs one test at a time: the live ones share the host's upgrade lock, so two at
# once contend for the thing under test (upgrade_lock_remote_e2e.rs). Doc tests stay out of it: an
# `ignore` doc block is one that does not compile, and --ignored would compile it (MON.IGNOREDTESTSRED).
test-ignored: ## Run the Rust tests including #[ignore] (needs MULTITOP_TEST_SSH_HOST)
	@test -n "$$MULTITOP_TEST_SSH_HOST" || { echo "make test-ignored: set MULTITOP_TEST_SSH_HOST to an ssh host to run the live tests against (an ~/.ssh/config alias works; loopback is refused)" >&2; exit 2; }
	cargo test --workspace
	cargo test --workspace --lib --bins --tests -- --ignored --test-threads=1

# The exec suite needs the cross-built agents where tests/test_exec_live.py's
# agent_for() reads them, so build.sh runs first; opted in, a missing agent or an
# unreachable host is an error. They are stdlib unittest classes, so they run on the
# interpreter alone (`-s`: no user-site plugins under them).
test-live: ## Build the cross agents, then run the Python live suites against real hosts
	./build.sh
	MULTITOP_LIVE=1 python3 -s -m unittest discover -t . -s tests -p 'test_*_live.py' -v

clippy: clippy-host clippy-targets ## Clippy with warnings as errors, every shipped target

clippy-host: ## Clippy for this machine's target (character for character what CI runs)
	cargo clippy --workspace --all-targets --all-features -- -D warnings

# THE AGENT IS HALF `cfg(target_os = ...)`, AND NO SINGLE HOST LINTS BOTH HALVES.
#
# `clippy-host` only ever checks the half that matches the machine it runs on.
# CI runs on ubuntu, so CI checks the Linux half; a developer on a Mac checks
# the macOS half. Between them the two halves look covered, but neither run
# fails on the other's code, and nothing compares them. Turning the workspace
# lints on for `crates/agent` (which had never opted in at all) found ten
# findings in the Linux half plus two `#[expect]`s that were unfulfilled there
# -- and an unfulfilled expectation under `-D warnings` is an error, so the
# Linux build was broken while every gate was green.
#
# So name the targets the code actually ships to and lint all of them from
# wherever this runs. A missing target is a hard failure with the command to
# fix it, never a skip: a gate that quietly inspects nothing passes exactly
# like a clean tree.
SHIPPED_TARGETS = x86_64-unknown-linux-musl aarch64-unknown-linux-musl aarch64-apple-darwin

clippy-targets: ## Clippy the agent for every target it is deployed to
	@installed="$$(rustup target list --installed)"; \
	for t in $(SHIPPED_TARGETS); do \
		if ! echo "$$installed" | grep -qx "$$t"; then \
			echo "  target $$t is not installed; this gate would inspect nothing."; \
			echo "  rustup target add $$t"; \
			exit 1; \
		fi; \
		echo "  clippy: $$t"; \
		cargo clippy -p multitop-agent --all-targets --all-features \
			--target "$$t" -- -D warnings || exit 1; \
	done

fmt: ## Format code with rustfmt
	cargo fmt --all

fmt-check: ## Check formatting without modifying
	cargo fmt --all -- --check

coverage: ## Generate coverage report (requires cargo-llvm-cov)
	cargo llvm-cov --workspace --html --open

coverage-check: ## Check coverage threshold (fails under 80%)
	cargo llvm-cov --workspace --fail-under-lines 80

audit: ## Run cargo audit for security advisories
	cargo audit

clean: ## Remove build artifacts
	cargo clean
	rm -rf target/
