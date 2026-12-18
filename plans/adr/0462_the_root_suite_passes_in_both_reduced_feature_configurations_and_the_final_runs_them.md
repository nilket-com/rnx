# ADR 0462: The root suite passes in both reduced feature configurations, and the final runs them

Status: Proposed

Base: published edfba288 (ADR 0461).

## Problem

1. The final runs the root suite in one feature configuration:
   `root-tests` runs the default set (`count-allocations`,
   `builtin-cli` and `http-server`, `Cargo.toml`) with
   `project-sources`. 0461 Control 6 also ran it with
   `--no-default-features --features builtin-cli` and with
   `--no-default-features`, the two reduced configurations of this
   record. The same 11 tests failed in each, on f933fd75 and on the
   candidate alike (0461 Results, failure lists fe1a4b33):
   - `session::tests::over_the_ceiling_refuses_evaluation_but_not_inspection`
     (`src/session.rs:1559`);
   - `inspect::tests::both_commands_answer_when_the_session_is_over_its_ceiling`
     (`src/inspect.rs:664`);
   - `module_is_read_only_and_ceiling_still_applies`
     (`tests/env.rs:166`);
   - six in `tests/repl.rs`, which time out at its line 111 waiting
     for a tracked figure or a ceiling refusal:
     `a_failed_input_that_grew_shared_state_still_charges`,
     `a_self_referential_value_is_not_reclaimed_by_a_reset`,
     `an_input_past_the_ceiling_is_not_interrupted`,
     `live_bytes_track_payload_size_against_a_control`,
     `memory_describes_what_live_bytes_measure` and
     `the_ceiling_latches_and_a_reset_that_cannot_recover_says_so`;
   - `worker_protocol_and_lifecycle` (`tests/worker.rs:22`) and
     `worker_engine_comparison_table`
     (`tests/worker_execution.rs:36`), whose Python fixtures
     `tests/worker_checks.py:197` and `tests/worker_execution.py:154`
     read the failure of a reply that has none.
2. All 11 assume allocation accounting. Both reduced configurations
   compile it out, and `src/memory.rs:103-110` documents the
   result: "A build without it enforces no ceiling and reports no
   figure"; `memory::live()` returns `None`. The tests expect a
   sample, a latch, a refusal at the ceiling, a tracked figure or an
   `over_ceiling` failure. `worker_checks.py` stops at the first
   such failure, so its later controls did not run in the 0461 runs.
   Other accounting tests are compiled only with
   accounting, such as `a_ceiling_refusal_spends_no_number`
   (`tests/repl.rs:1068`), the ceiling arm of
   `tests/process_module.rs:501` and `tests/http.rs:642`. Codex's
   static reading of edfba288 found no other unguarded assumption
   in the two configurations. Most of the 11 also check behavior
   that does not depend on accounting: inspection, the read-only
   module, and the worker's protocol, persistence, refusals, reset
   and barriers.

   The worker fixtures carry two other readers.
   `tests/worker_execution.py` holds `TABLE`, which
   `src/session/parity.rs:1094-1102` reads from its syntax tree.
   `tests/fixtures/session_parity.json:246` pins three evaluation
   sites in the session's ceiling test
   (`src/session/parity.rs:181-220`). Neither script prints a
   marker that only a complete, passing run reaches:
   `worker_checks.py` prints a pass line after each check, and
   `worker_execution.py` prints nothing after its checks. Both
   drivers capture output with `.output()`.
3. The final runs neither full suite. `root-tests` runs the default
   set with `project-sources`, `column-host` runs only
   `--no-default-features --lib column::`, and nothing builds
   `builtin-cli` alone (`tools/final/src/catalog.rs:597-643`). Its
   113 stages and their edges are pinned:
   - `scheduler::FROZEN_ADMISSION_ORDER`
     (`tools/final/src/scheduler.rs:374`), the admission order that
     ADR 0409 Decision 5 froze, and its digest
     `FROZEN_ADMISSION_ORDER_SHA256` (`scheduler.rs:491`);
   - the witnesses `catalogue.json`, `required.json`,
     `scheduling.json` and `selection.json` in
     `tools/final/tests/witness/`, which change only through a
     reviewed successor (`tools/final/tests/common/witness.rs`);
   - `tools/final/tests/selection.rs:125`, which compares the
     complete selection with the published witness
     `witness/selection-0425.txt`;
   - `tools/final/tests/selection_policy.rs:284-306`, which asserts
     the exact stage set that a change to `src/` selects;
   - `tools/final/tests/two_phase_scheduling.rs:1060,1071`;
   - `compare.rs:1324-1325`, which requires 113 stages of both
     complete finals that its host mode compares.
4. Root tests use `tests/support/legacy_file_oracle.rs` in every
   configuration. Under the final, the oracle's stand-alone build is
   refused, so a stage that runs root tests must declare the
   `file-oracle-stock-build` prerequisite
   (`catalog::PREREQUISITES`) and map through
   `legacy_file_oracle::producer`, which supplies the oracle's path
   and hash (`build_targets.rs:400`).
5. `src/session.rs`, `src/inspect.rs` and `src/memory.rs` are RE
   identity inputs (`tools/identity/inputs.tsv:720,729,744`). RE Rust
   files also feed the worker identity
   (`tools/identity/inputs.rs:306-309`), and the engine identity
   feeds the helper's and the runner's
   (`tools/build_identity.rs:219-225`). Test edits in the first two
   change all four.

## Decision

1. Each of the 11 tests asserts the documented contract in every
   configuration it runs in. It branches at run time on whether
   accounting is compiled in: `memory::ACCOUNTED` in the library and
   `cfg!(feature = "count-allocations")` in integration tests, so
   both branches compile everywhere.
   - With accounting, every assertion the test makes today stays,
     unchanged apart from indentation.
   - Without accounting, it asserts the contract: no figure (a
     sample is `None`, and `:memory` says accounting is disabled),
     no ceiling (the latch stays clear, and an input that would be
     refused is evaluated), and every check of the test that does
     not depend on accounting, such as inspection, the read-only
     module and source and map storage.
   - The session parity ledger keeps its three evaluation sites for
     the session's ceiling test: the branches share them, or the map
     lists and justifies an exact delta of
     `tests/fixtures/session_parity.json`.

   No test gains a `#[cfg]`, an `#[ignore]` or a feature. Compiling
   them out, as the tests of Problem 2 are, would drop their other
   checks from the reduced configurations. In each configuration,
   the root package's test names, counts and ignored status equal
   the base's.
2. The Python fixtures receive the expected accounting mode from
   their Rust drivers, which take it from
   `cfg!(feature = "count-allocations")`, independently of
   `test-support`.
   - With accounting, they assert what they assert today, the
     ceiling checks included.
   - Without it, for each engine tested, an input under a ceiling of
     one byte gets an ordinary reply: no failure, `text_plain` "42",
     input 1, armed and then settled.
   - `TABLE` in `tests/worker_execution.py` does not change.
   - Each script prints a distinct marker only after all its checks
     pass. Its driver requires the marker and a zero exit status.
   - A check past the old stopping point that fails because of the
     accounting premise is in scope. Any other failure stops the
     record for a decision.
3. No product change. Outside `tools/final`, only tests, test
   support and fixtures change, and in `src/` only `#[cfg(test)]`
   modules. Python changes only in files already listed in
   `tools/python-files.txt`, which does not change.
4. The final runs both reduced suites as two stages. As for every
   stage, the catalog's `cargo` helper inserts the toolchain
   argument (`catalog.rs:101-105`):

   ```
   cargo <toolchain> test --no-fail-fast --locked --no-default-features --features builtin-cli -- --test-threads=4
   cargo <toolchain> test --no-fail-fast --locked --no-default-features -- --test-threads=4
   ```

   - The map names them; the names pass the naming guard.
   - The map chooses their target lane. The root lane reuses its
     dependency builds but is busy until 3,365 s of 0461's final,
     with 704 s idle. A separate lane builds from scratch alongside
     it. The map estimates both from 0461's schedule and picks the
     one that ends the final sooner.
   - Each declares the `file-oracle-stock-build` prerequisite and
     maps through `legacy_file_oracle::producer`.
   - Every existing stage and command stays as it is, `root-tests`
     and `column-host` included.
   - The stage set becomes 115. `FROZEN_ADMISSION_ORDER` gains the
     two stages at positions the map justifies by the 0409 rule,
     and its digest follows. The four witnesses of Problem 3 change
     through a successor that names this record and its change.
   - `witness/selection-0425.txt` keeps its bytes. The selection
     test asserts its 113 names plus exactly the two additions in
     their places.
   - A change that selects `root-tests` selects the two stages, and
     no other change does. `selection_policy.rs` asserts this. An
     explicit selection of stages by a developer works as before.
   - Host mode compares two finals of the same shape as before,
     with the same candidate and measured-path requirements. It
     refuses a 113-stage final against a 115-stage one with an
     error that names both counts.
5. Identities. All four identities change (Problem 5). The candidate
   reproduces them independently and shows them where each is
   exposed. The per-record gate rows equal their base in W and T,
   in every phase and in dispatch. The fixed-route measurement
   recipe does not change.
6. The final's time. The Results report the complete final's
   seconds, the two stages' durations and their lane's last end,
   against 0461's FINAL-v1: 3,661.6 s in all, with the root lane's
   last stage ending at 3,365 s and the last stage of all at
   3,625 s. No band applies.
7. Naming. No key and no exception is added. The committed baseline
   is the recount at the candidate.
8. Miri. `miri.json` changes only where a fixture source's bytes
   change, each pin refreshed from the final formatted bytes.
9. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
10. Following records: legacy VM retirement is next. Not placed:
    - the ignored allocation-peak control in
      `src/http_server/routes.rs:652-687`. It runs only with
      `http-server` and `allocation-peak`, and it assumes accounting
      (`memory::live().unwrap()` at line 687);
    - feature sets beyond the three root commands of Control 2;
    - folding `column-host` into the no-default stage.

## Controls

1. Map. Before any edit, Codex writes, on edfba288:
   - each of the 11 tests with each of its assertions and the
     accounting-off counterpart, and the session parity ledger's
     sites;
   - each Python fixture's checks after its old stopping point,
     with the mode each depends on, and the marker and driver
     check;
   - the two stages' names, lane, positions, prerequisites and
     selection rule, with the lane estimate, every pinned site of
     Problem 3 and its planned change, and the witness successors;
   - the predicted identity changes, the naming delta and the Miri
     pins.

   Both reviewers accept it, and the Results cite its hash. The
   candidate's delta from its plan is the map. The failure lists of
   0461's candidate stand for the base, whose tree differs from
   edfba288's only in `plans/`.
2. Suites. On the candidate, the three root commands pass:
   `root-tests`' command and the two of Decision 4. For each
   command, on base and candidate, with that command's own
   features, every root test target's listing of all tests and of
   ignored tests, doctests included, is equal. New tests in
   `tools/final` are allowed.
3. Contract. In each of the 11 tests, the accounting branch's
   assertions equal the base's. The accounting-off branch asserts
   every element of Decision 1 that applies to the test. In all
   three configurations, each worker driver sees its script's
   marker and a zero exit status.
4. Final shape. The catalog has 115 stages. The two commands are
   exactly those of Decision 4. Both declare the prerequisite and
   map through the producer. The commands of the 113 existing
   stages are unchanged. `witness/selection-0425.txt` is
   byte-identical, and each changed witness carries a valid
   successor. `selection_policy.rs` shows that the two stages are
   picked exactly when `root-tests` is. A test shows host mode
   refusing finals of 113 and of 115 stages with the error of
   Decision 4.
5. Scope. Outside `tools/final`, every changed line is in a test, a
   test helper or a fixture. In `src/`, every change is inside a
   `#[cfg(test)]` module. `tools/python-files.txt` is unchanged. The
   engine image's and the installed client's defined dynamic
   symbols equal edfba288's.
6. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision edfba288`.
7. Final. One complete final on nano passes, the record's only
   final. Both stages run and pass in it. Its stage durations,
   export identity checks and gate rows are cited in the Results.
