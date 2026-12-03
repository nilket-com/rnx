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

## Results

Scope: the Polars adapter's 53 integration test files now build as
modules of one `suite` test target, beside the three integration targets
that stay separate (`column` and `execution_routing`, which final stages
name, and `generated_oracle`, with its extra required features). With
the 3 unit-test targets, the adapter links 7 test executables. The
Candle adapter's 18 integration test files likewise form one `suite`,
beside `execution_routing` and its 2 unit-test targets, for 4. Both
manifests set `autotests = false` and list their targets. The Candle
adapter and the file provider build their `dev` and `release` profiles
without debug information. Nothing under `rune/` changed, and no stage
command changed. The final tool gained `suite-map`, `suite-compare` and
`suite-metrics`; `suite-map` and `suite-compare` require `--base`.

Isolation: on the base each integration test file was its own
executable, so the process boundary was per file: the tests of one file
shared a process, held apart by that file's lock, and no other file's
tests ran in it. In one executable the tests of every file share a
process, and per-file locks no longer exclude other files. So each test
that lowers a process-wide limit or reads the allocator now calls
`crate::isolated::delegated(module_path!(), "<its name>")` right after
its lock. That call re-runs this one test by exact name in a fresh
single-threaded child of the same executable and requires the child to
report exactly one test passed. 32 Polars tests and 18 Candle tests
delegate. A committed audit enforces this. In the Polars suite it is the
existing
`limit_locks::every_test_in_a_limit_lowering_binary_holds_its_lock`,
changed in place. In the Candle suite it is a new test,
`isolation_audit::every_process_sensitive_test_delegates_to_child_process`.
Each audit parses every module of its suite. It finds the tests that
call `set_*_limit` (including inside Rune script strings), `reset_peak`,
`peak` or `live`, directly or through a helper in the same file. It
fails unless each of them delegates first after its lock, under its own
name, and is not `should_panic`. It pins the delegated counts at 32 and
18. Claude's independent parse of the first hand-in also found no
undelegated test of that kind.

Controls:
- Control 1. `rnx-final suite-map --base
  725e6e1e43db7efa5c3cb8c5f8b8e1a247eb7039 --added
  suite::isolation_audit::every_process_sensitive_test_delegates_to_child_process`,
  run by Gemini on strix against c9b2decf (the tree that was signed),
  passed. In `polars-suite`, 324 base tests map one to one onto 324
  candidate tests, 2 ignored on each side. In `suite-adapter-candle`,
  121 base tests map one to one with 8 ignored on each side, and the one
  declared addition is the Candle audit. The command verified the
  addition absent on the base and present on the candidate.
  `file-provider-controls`, `column-adapter-integration`,
  `column-adapter-unit`, `adapter-polars` and `adapter-candle` map one
  to one with no additions.
- Control 2. `tools/final/tests/suite_compare.rs` passed 9 tests in the
  final's final-controls stage. They include the exact counts of the
  metrics command on a fixture final, its refusal when `CLEANUP.json` or
  a suite log is missing or has no test-binary `Running` line, the
  refusal without `--base`, and a declared addition that is absent from
  the candidate or present on the base. One receipt test that reads real
  finals is ignored by default, as before.
- Control 3. Before signing, Gemini ran on strix, against c9b2decf: fmt
  for the four touched crates, Clippy for the final tool and both
  adapter Clippy stages, the `polars-suite` and `suite-adapter-candle`
  stage commands, final-controls, `python-list` and preflight. Two
  checks did not pass on strix, for host reasons. In final-controls,
  `image_observer` failed because strix has no Valgrind. Preflight's
  other checks passed, but its commit_subjects step failed because strix
  has no `gpg.ssh.allowedSignersFile` configured. Claude ran
  commit_subjects and preflight on the signed candidate in a fresh clone
  on nano, and both passed. `image_observer` passed in the complete
  final.
- Control 4. `rnx-final suite-compare --base
  725e6e1e43db7efa5c3cb8c5f8b8e1a247eb7039` ran on strix against the
  first hand-in, ddad73df. The second hand-in added only the two audits,
  the `--added` option and the requirement that `--base` be given. For
  each workspace, built clean before and after on the same host, the
  retained target footprint by unique inode fell, in apparent bytes,
  from 76,807,326,720 to 16,212,655,429 for Polars, 14,661,320,183 to
  2,313,932,825 for Candle and 23,466,406,427 to 9,708,791,403 for the
  file provider. In total that is 114,935,053,330 to 28,235,379,657
  apparent bytes, 86.70 GB less. In allocated bytes it fell from
  76,827,967,488 to 16,226,631,680 for Polars, 14,673,399,808 to
  2,324,291,584 for Candle and 23,482,417,152 to 9,724,698,624 for the
  file provider, 114,983,784,448 to 28,275,621,888 in total. Wall time
  fell from 1,130.9 to 577.0 s and CPU time from 1,861.5 to 1,549.4 s,
  both on strix. The receipt is `suite-compare.json`, sha256
  6e1a0e792ac6e0bc0f34da76ff7cbc42a989b98399cb389856c078a1895887a5.
- Control 5. One complete final; figures below.

Decision 6 bars, `rnx-final suite-metrics` on the base's final (0389
FINAL-v2) and on this record's (FINAL-v1):
- Peak build bytes: 127,243,091,968 to 64,800,268,288, which is
  62,442,823,680 bytes lower; the bar is at least 60,000,000,000 lower.
- Linked test executables: Polars 59 to 7 (bar at most 7), Candle 21 to
  4 (bar at most 4).
- Compiling units 3,808 to 3,724, and Compiling plus Checking units
  7,654 to 7,591; neither may rise. Checking units alone went from 3,846
  to 3,867, which no bar limits.
- Wall time 4,066.5 to 3,716.2 s; the bar is at most 4,366.5 s. The bar
  is a guard against a regression. This record claims no saving in wall
  time, because the stages it did not change also moved between the two
  runs: rune-suite took 2,097.5 and 1,956.4 s, file-adapter-parity
  1,064.6 and 876.3 s, production-cli-build 785.6 and 575.4 s, and cross
  689.0 and 395.6 s.

All four bars hold.

Beside the base: CPU time of the final's unit was 29,207.2 s on the base
and 29,686.8 s on the candidate, inside the run-to-run swing that
Problem 4 describes. The unit's memory peak fell from 52.8 GiB to 42.2
GiB. The final's cgroup recorded no high, max or OOM events in either
run; the base recorded 16 socket throttles and the candidate none. The
changed suites' stages took 419.0 to 176.3 s for `polars-suite`, 56.8 to
51.6 s for `suite-adapter-candle` and 358.5 to 272.4 s for
`file-provider-controls`. In the final, the Polars `suite` executable
passed 205 tests with 1 ignored and the Candle `suite` executable passed
32 with 7 ignored, including both audits.

Process. Gemini rebased the design of the withdrawn 57477b19 onto the
signed plan 33ddddb3 and handed in ddad73df. Claude held it for two
changes. First, the comparison tools defaulted to fd75cf0f, the ADR 0385
commit, when no base was given, which could silently repeat the third
failure in Problem 4; `--base` is now required. Second, nothing in code
kept the delegation of process-sensitive tests true as tests are added;
the two audits now do, and `suite-map` accepts declared additions so
that the one new Candle test is visible rather than waived. Gemini
handed in c9b2decf. Claude reviewed and signed it as
7a83835bb62564cd01a4018ce8b2c6e16cee8442 and ran one complete final,
FINAL-v1, on nano. The two audits share about 400 lines of parsing code,
one copy per adapter workspace; moving them into a shared file under
`tests/harness`, as `owned_scratch.rs` is, is left to a later change.

Final: one complete final, FINAL-v1, ran on
7a83835bb62564cd01a4018ce8b2c6e16cee8442 and passed all 108 stages in
3,716.2 s. Gate rows passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
183c4d25c4565fd9880541d3dab01ae35e0bed5c33c5f0010734ad5709d2bb00.
fixed-route/RESULT.json sha256
ed0959456fe29d762a3c884ea00c8ca10e5406288914a22a1592ca08e1659c82.
RESULT.json sha256:
1459e6d83d6fa9a3cdb16388836f6d5167a27ef37452aabaf0962791eab6993f
