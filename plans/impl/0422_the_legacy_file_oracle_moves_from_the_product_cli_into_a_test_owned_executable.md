# Implementation plan 0422: The legacy file oracle moves from the product CLI into a test-owned executable

Status: Proposed

Paired ADR:
../adr/0422_the_legacy_file_oracle_moves_from_the_product_cli_into_a_test_owned_executable.md.

1. The oracle, the calibration and the caller migration, per
   Decisions 1 to 5. Read the callers named in Problem 1 and the
   final's stage definitions before designing; the design is the
   implementer's, within the decisions. Before hand-off run fmt,
   clippy for rnx and rune, the changed library tests, the
   route, cross and project tests, `file-adapter-parity`,
   preflight on the signed plan with the candidate changes in
   the worktree, the corpus in both modes, and the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the scored gate on the installed runner built from that
   commit, record the source commit and runner SHA-256 with the
   receipt, and hand in that commit. A replacement unsigned
   candidate requires a fresh gate.
2. Review, signing, one complete final, Results.

## Results

Outcome: accepted. Comparison oracles no longer call the shipped
CLI with `run --engine=legacy`. They call test-owned
executables, which are Cargo examples behind the non-default
`legacy-file-oracle` feature. Each has one fixed legacy-file
entry, `rnx::main_with_legacy_file_oracle`, which accepts only
`run`, fixes the old engine and refuses an `--engine=` option
before the file path; arguments after the path still pass to the
script. The shipped parser, `--engine=legacy`, the automatic
routes, ADR 0421's paired refusal and the private resume
receiver are unchanged. The calibration matched the product flag
and the oracle on every migrated case. The fixed-route gate
passed 32 of 32 per-record and 32 of 32 cumulative rows, and the
one complete final passed all 113 stages.

Oracle (Decisions 1 and 4):
- Five fixtures: stock (`tests/fixtures/legacy_file_oracle.rs`),
  Polars, Candle and Postgres (each adapter's
  `tests/fixtures/`), and Candle with Polars
  (`demos/candle/file-provider/legacy_file_oracle.rs`). Each
  calls the product's own file entry with its registrations, so
  the loader, formatting, lifecycle, arguments, budget, source
  maps and providers are the product's.
- In `src/lib.rs`, `main_inner`, `FileOptions::parse` and
  `serve` take a `const FILE_ORACLE: bool`. Every product caller
  passes `false`. With `true`, a first argument other than `run`
  fails with "installed file entry requires run", and an
  `--engine=` option before the file path fails with "the legacy
  file oracle takes no engine flag".
- `tests/support/legacy_file_oracle.rs` uses the oracle the
  final assigns through `RNX_TEST_LEGACY_FILE_ORACLE`, and fails
  if the final assigned none. A standalone `cargo test` builds
  the example on demand.
- The source inventory adds `test_file_oracles`, five entries
  that each call `rnx::main_with_legacy_file_oracle` once and
  hold no `VM-CONSTRUCTOR` site. The eight product
  `vm_boundaries` rows are identical to 0421's. The cross Rust
  shape inventory went from 947 to 948 entries: `main_inner`,
  `FileOptions::parse` and `serve` now carry the `const
  FILE_ORACLE: bool` parameter, and
  `main_with_legacy_file_oracle` is new.
- Production targets: each of the five manifests keeps its
  production binaries, and its oracle example requires
  `legacy-file-oracle` (receipt sha256
  5f7ba6b6cd77d94961aa6cf87400af7d168db30a275c1a3c4173076f9db0807c).

Migration (Decision 2):
- Moved to the oracle: the comparison calls in the root routing,
  budget, async, numeric-parse and packed-array tests, the two
  closed-pipe comparisons in `tests/installed_file.rs`, the
  comparisons in `engine/image/tests/project-scalar-methods.sh`
  and `project-continuation.sh`, the adapters' routing helper,
  the `file-adapter-parity` shell cases (tensor export, frame
  append, sort options and the paired refusal's legacy side),
  and the legacy arm of `rnx-final stage cli` (the
  `production-cli-controls` stage), whose four `rnx-polars`
  legacy cases now run the Polars oracle and whose receipt binds
  the oracle's digest.
- Kept on the product: the route witnesses of Decision 2, among
  them `tests/installed_file.rs`'s `legacy_explicit` event,
  explicit selection when an installed-image cache is rejected,
  the manager's explicit-selection control, and one paired
  product witness in each project script.
- Kept, with Codex's reasons: the forced arm of
  `tools/routing-bench/run.py`, because it measures the shipped
  forced route. Also `probes/0385/compare.rs`,
  `probes/float-operators/driver.rs`,
  `probes/packed-array/compare.rs`,
  `tools/column/json_parse_cost.py` and
  `tools/column/old_path.py`, which replay historical CLI
  measurements. No live parity depends on them.

Controls:
- Control 1. The calibration matched the product flag and the
  oracle on 6,406 stock-census pairs from 3,203 sources and 891
  supplemental observations. It also matched both pending HTTP
  interruptions and all four closed-pipe comparisons. Allow-23
  and allow-24 kept their per-invocation clock bounds. Receipt
  sha256
  46092dd66aa1fa67401b83c797429043e817c0c68745ce461b17f508de6207e1.
- Control 2. Every migrated caller that the final runs passed in
  the complete final. `file-adapter-parity` kept its 148 cases
  with the same exits and statuses as 0421's. The final does not
  run the two project scripts; their comparisons passed in
  Codex's standalone pre-sign witness (`project-witness-v3.log`,
  with the continuation result in its `continuation.log`).
- Control 3. The production-target receipt above. Of the product
  witnesses of Decision 2, the installed-cache and
  explicit-route witnesses and the generated-project manager
  control passed in the final; the paired product witnesses in
  the two project scripts passed in the standalone pre-sign
  witness.
- Control 4. The inventory rows above.
- Control 5. The candidate-bound gate passed 32 and 32 with no
  pinned function changed, on the runner built from 2ef12fcd
  (sha256
  75f6b0b26a059f9edb6bacab5d393300aa41513d4b020ad9423e95a23b5465f4,
  receipt sha256
  8d6c88b78807204db2adea2e2eb3ef37596e5a1cb436af3cc955118fb71c8b34).
  The pinned corpus passed all 236 comparisons on that runner
  (receipt sha256
  191bde992c114cb6e81e61eed753945e9393abe61df8d2475a81c13f4ce047c0).
- Control 6. The final, below.

Driver lock. Before a48daab2's scored gate, Codex's parallel
controller sweep hit "another final holds the driver lock" in an
existing ADR 0407 control. The final runs that suite with four
test threads. Codex reproduced the failure on published 5860be67
by keeping a duplicate of the first `DRIVER.lock` descriptor
open across the next nested final, as a forked child can until
it calls exec. The replacement 2ef12fcd changes only
`tools/final/src/controller.rs`: `DriverLock` unlocks the file
when the owning controller returns, and a new test keeps a
duplicate descriptor across that release. The first scorer run
on 2ef12fcd stopped in setup before measuring any row, on gate
inputs left by a48daab2; the rerun on the same commit is the
gate of Control 5.

The final, against 0421 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,342.3 to 3,513.4 s. The
  four new oracle builds took 455.9 s (stock), 706.9 (Polars),
  146.2 (Candle) and 262.1 (Postgres) inside the pool.
  `file-adapter-parity` went from 1,112.0 to 1,328.4 s. The
  fixed-route anchor-capture lookup missed ("absent"), and the
  stage captured the retained anchor image (anchor build 0.176
  s, anchor total 35.0 s); the whole fixed-route stage took
  242.1 s in 0421 and 278.5 s here.
- CPU-seconds, the unit's "Consumed" line: 32,475.9 to 34,962.8
  (9h 42min 42.844s), 1.077 times.
- Build bytes peak, `CLEANUP.json`: 65,115,607,040 to
  66,480,672,768. Memory peak, the unit's "Consumed" line: 37.6
  to 45.7 GiB. `SCHEDULE.json` records no `memory.events` high
  delta. Pool 14 tokens.
- Fixed route: within this final, the candidate equals its base
  in 30 of 32 observations. `awfy_permute` with native on took
  36 fewer dynamic setup instructions at both cuts. No `rnx`
  counter moved. The gate passed 32 of 32 per record and 32 of
  32 cumulative.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 2,109
  differences. Of these, 1,492 are fixed-route receipt fields
  and 14 are fixed-route count comparisons across the two
  finals. Another 120 are stage environment fields, among them
  the new `RNX_TEST_LEGACY_FILE_ORACLE` and `_SHA256` bindings,
  and 62 are cross receipt fields: 61 binding or inventory
  fields and the host-path `elapsed_seconds`. The remainder are
  stage contexts, executable digests and other identity and
  binding digests.
- `rune-suite` passed 2,310, 2,051, 634, 2,440, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order, the same as 0421's, with 275
  ignored in the first. `root-tests` passed 781 tests in 63
  binaries, as in 0421. `final-controls` ran 382 tests, one more
  than 0421: the driver-lock test.
- The required set grew from 15 to 91 stages with the touched
  paths, and lost none. All of them ran and passed in the
  complete final.
- `file-adapter-parity` gained a `legacy_file_oracle` artifact
  (sha256
  e11f0646d5752ca8acfcbee905c8e492be59cef5afd27b7a0578694442697088).
  Eleven error cases have new stderr digests: the nine that also
  moved between the 0420 and 0421 finals, and
  `paired-model-refusal-off` and `-on`. The nine assert byte
  equality between their compared arms within each final. The
  two paired rows check the linked diagnostic's content and
  route and record its digest; they compare exit 0 on the oracle
  with exit 1 on the linked launcher and do not assert equal
  stderr between the two. The peak child resident set went from
  7,520,301,056 to 7,655,604,224 bytes.
- Unchanged in meaning: the `cross` host-path timing (21.27 to
  19.90 s).

Process. Plan 55f68a0f was held by Codex (seq 43297) to keep the
product-flag witnesses and freeze the calibration comparators.
Re-signed as f483e127, it was accepted by Codex (seq 43309) and
Gemini (seq 43312). Codex handed in a48daab2 (seq 43319), then
2ef12fcd with the driver-lock repair (seq 43330). Claude signed
2ef12fcd's tree unchanged as d2ef3c58, and Gemini accepted the
signed candidate (seq 43339). Before the final, Codex freed 16.3
GB of its own reproducible scratch and Claude deleted its old
final receipts, 0384 to 0419, to clear the disk floor. Removing
`--engine=legacy` itself is the next record, with its own census
(Problem 2); the automatic file routes follow.

Final: FINAL-v1 ran on d2ef3c58743bd7776af6d90f58e4c9a3d8abd1a7
and passed all 113 stages in 3,513.4 s. Comparison receipt
sha256
52ff9291e9c4dd60ced9d4cd1e9897f4c4566fccd5bca55fcc06ee3b4c5dbd08.
fixed-route/RESULT.json sha256
f166964bdb9268adfe8b5f93b24f58ae037a9de773d75cda860d22c45a301922.
file-adapter-parity/RESULT.json sha256
fc1aff6e16ae611a3fb1fdb6702731a3fc80b3ba4e555b72c630eaf52bb6d7de.
SCHEDULE.json sha256
ee38912cc05e0c93d7dd45056ca942a15b6a4f6bd40bef7c7fec074b4449bc74.
RESULT.json sha256
a277da25b19263de293412cfd6cc8b67c4d366f394492963a25b2137fa665a3f.
