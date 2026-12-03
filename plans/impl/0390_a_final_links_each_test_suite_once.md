# Implementation plan 0390: A final links each test suite once

Status: Proposed

Paired ADR: ../adr/0390_a_final_links_each_test_suite_once.md.

1. Rebase the design of withdrawn commit `57477b19` onto the signed
   0390 plan (which follows published ADR 0389):
   - `adapters/polars/Cargo.toml` and `adapters/polars/tests/`:
     consolidate 53 of the 56 integration test files into `tests/suite.rs`,
     retaining `tests/execution_routing.rs`, `tests/generated_oracle.rs`,
     and `tests/column.rs` (4 integration targets + 3 unit-test targets
     = 7 executables total), preserving process isolation for the 32
     process-sensitive tests via `adapters/polars/tests/isolated.rs`
     self-re-exec.
   - `adapters/candle/Cargo.toml` and `adapters/candle/tests/`:
     consolidate 18 of the 19 integration test files into `tests/suite.rs`,
     retaining `tests/execution_routing.rs` (2 integration targets + 2
     unit-test targets = 4 executables total), preserving process
     isolation for the 18 process-sensitive tests via
     `adapters/candle/tests/isolated.rs` self-re-exec, and set
     `debug = false` in `[profile.dev]` and `[profile.release]`.
   - `adapters/file-provider/Cargo.toml`: set `debug = false` in
     `[profile.dev]` and `[profile.release]`.
   - `tools/final/src/suite_compare.rs`, `tools/final/src/lib.rs`,
     `tools/final/src/main.rs`, and `tools/final/tests/suite_compare.rs`:
     add `rnx-final suite-map` (Control 1 bijection + ignored-set check),
     `rnx-final suite-compare` (Decision 5 / Control 4 reproducible
     off-host before/after target footprint — retained apparent and
     allocated bytes by unique inode after the build — plus CPU-s and
     wall comparison), and `rnx-final suite-metrics` (Decision 5 /
     Control 2 fail-closed reader of a final output directory printing
     `CLEANUP.json` `peak_bytes.build`, `Running` test executable counts
     from `polars-suite.log` and `suite-adapter-candle/0-test.log`, and
     `Compiling` / `Checking` counts across all `*.log` files, failing
     if a required log is missing, unreadable, or has zero test-binary
     `Running` lines, with both exact-count and missing/empty negative
     fixture controls).
2. Verify off `nano` (on `strix`) against the signed 0390 plan base:
   - `rnx-final suite-map` passes across all changed suites.
   - `rnx-final suite-compare` runs before/after and its figures are
     saved for the Results.
   - Each changed suite passes by its stage command (`polars-suite`,
     `suite-adapter-candle`, `file-provider-controls`), plus
     `final-controls` (including `suite_compare` and the `suite-metrics`
     fixture control), format, Clippy, `python-list`, and
     `ci/preflight.py`.
   - Commit unsigned on the signed plan.
3. Review, signing, one complete final on `nano` (coordinated with
   Codex), Results running `rnx-final suite-metrics` on both the base
   and candidate finals and checking all four Decision 6 bars.
