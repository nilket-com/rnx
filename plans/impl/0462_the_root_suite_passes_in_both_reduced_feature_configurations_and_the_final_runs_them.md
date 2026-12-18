# Implementation plan 0462: The root suite passes in both reduced feature configurations, and the final runs them

Plan: plans/adr/0462_the_root_suite_passes_in_both_reduced_feature_configurations_and_the_final_runs_them.md.

## Steps

1. Map on the published base edfba288, read-only, handed over for
   review before any edit. It lists:
   - each of the 11 tests with each of its assertions and the
     accounting-off counterpart, and the session parity ledger's
     sites;
   - each Python fixture's checks after its old stopping point, how
     the driver passes the accounting mode, and the marker and
     driver check;
   - the two stages' names, lane, positions, prerequisites and
     selection rule, with the lane estimate, every pinned site and
     its planned change, and the witness successors;
   - the predicted identity changes, the naming delta and the Miri
     pins.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the final's controls and `python-list`, the three root
     commands of Control 2, `cross`, and the measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 6, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. The root package's tests pass with default
features, with `builtin-cli` alone and with no default features.
Each of the 11 tests that failed without allocation accounting in
0461 now branches at run time on whether accounting is compiled in.
With accounting, each keeps every assertion it made. Without it,
the tests assert the documented contract where it applies: no
figure is reported, no ceiling is enforced, and inputs are admitted
and answered. Each keeps its other checks. No test gained a
`#[cfg]`, an `#[ignore]` or a feature, and no product code changed.
The final runs the two reduced configurations as
`root-tests-builtin-only` and `root-tests-no-defaults`, after
`root-tests` on the root lane, and has 115 stages. As Decision 5
expected, all four identities changed, and the gate counted every
per-record row the same.

The map (Step 1) has the ID d7b2940b, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is bb5e8640. Claude and Gemini accepted it
before any edit. The candidate applies it with one added path,
which the preflight found and Claude and Gemini approved during
Step 2. `ci/data_consumers.json` sets the maximum size of three
witnesses to their exact size, so each of the three pins rises to
the witness's size at the candidate: `catalogue.json` from 31,327
to 31,956 bytes, `scheduling.json` from 36,604 to 37,355 and
`selection.json` from 89,231 to 90,578. Each entry's reason gains
one sentence naming this record. `required.json` has no entry; at
13,472 bytes it stays within the 16 KiB that `ci/data_hygiene.py`
allows without one. No reader, exemption or policy changed. The
commit changes 23 files, none under `plans/`.

Controls on the candidate, unsigned c9e21426:
- Control 1. The candidate's delta from its plan is the map's 22
  paths and `ci/data_consumers.json`. The failure lists of 0461's
  candidate (fe1a4b33) stand for the base.
- Control 2. The three root commands pass:

  | Command | Features | Passed | Failed | Ignored |
  |---|---|---:|---:|---:|
  | `root-tests` | default, `project-sources` | 784 | 0 | 11 |
  | `root-tests-builtin-only` | `builtin-cli` | 724 | 0 | 8 |
  | `root-tests-no-defaults` | none | 713 | 0 | 8 |

  For each command, base and candidate list the same tests and the
  same ignored tests in each of the 62 test targets and in the
  doctests, and the 11 earlier failures pass in both reduced
  commands (`discovery/RESULT.json` ca8ff432).
- Control 3. In the eight files whose tests changed, every assertion
  of the base remains, on the accounting branch where it depends on
  accounting (`scope.json` 01a4b18f). Without accounting, a sample is
  `None`, `:memory` says accounting is disabled, the latch stays
  clear, an input the ceiling would refuse is evaluated, and the
  checks of inspection, the read-only module and source and map
  storage still run. The session's ceiling test keeps the three
  evaluation sites of the parity ledger, because both branches share
  one `session.eval("a")`; `tests/fixtures/session_parity.json` is
  unchanged. Each worker driver passes `--accounting=on` or
  `--accounting=off` from `cfg!(feature = "count-allocations")`,
  independently of `test-support`. Each script refuses any other
  accounting argument and refuses to run with assertions disabled.
  Without accounting, each engine answers `42` under a one-byte
  ceiling with no failure, input 1, and the messages armed and then
  settled. `worker_checks.py` prints "worker checks complete" and
  `worker_execution.py` "worker execution complete" only after their
  last check, and each driver requires that line as the last line of
  output, with exit status zero. Both did so in all three
  configurations. A separate command, with default features and
  `test-support`, ran the three worker tests and passed them. Each
  check past 0461's stopping point passed wherever it is enabled.
  `phase_deaths` runs only with `test-support`, so only that command,
  with accounting, ran it. `TABLE` is unchanged.
- Control 4. The catalog has 115 stages. The two added commands
  are exactly those of Decision 4, and both declare
  `file-oracle-stock-build` and map through
  `legacy_file_oracle::producer`. The commands of the 113 existing
  stages are unchanged. The two stages take the zero-based catalog
  positions 61 and 62 and the frozen admission positions 43 and 44,
  and `FROZEN_ADMISSION_ORDER_SHA256` moved from 5e601b93 to
  6bc40b6c. The scheduler admits `fixed-route` right after
  `rune-suite`, so they are admitted at positions 44 and 45.
  `witness/selection-0425.txt` is byte-identical (2c09324c). Each
  of the four witnesses carries a successor naming this record and,
  with the two stages taken out, equals its base. Of the 30
  cases in the `required.json` witness, 29 return stage lists, and
  in each list a test in `catalog.rs` checks that each reduced
  stage is selected exactly when `root-tests` is. The remaining case
  checks that an unregistered adapter is refused.
  `selection_policy.rs` shows the required selection picking all
  three root stages, and each still selectable alone with its
  oracle prerequisite. `compare::check_host_stage_counts` admits 113
  stages against 113 and 115 against 115, and its tests show it
  refusing 113 against 115 with an error that names both counts.
- Control 5. Outside `tools/final`, every changed line is in a
  test, a test helper, a fixture or the three pins above. In
  `src/`, the changes are in test functions of the `#[cfg(test)]`
  modules of `src/session.rs` and `src/inspect.rs`.
  `tools/python-files.txt` is unchanged. The engine's seven, the
  helper's one and the installed client's zero defined dynamic
  symbols equal edfba288's (`exports.json` 87adcaa3).
- Control 6. No file under `plans/` changed. `ci/hygiene.py` passed
  on the candidate and with `--revision edfba288`.

Checks before hand-off, on nano: development subjects, formatting,
Clippy, the preflight, the naming guard, the guard's 15, the final's
449 tests and controls (4 ignored), `python-list`, `cross` and all 155
measurement cases passed (`binding.json` 44d4d386). A compile-only
build of 15 configurations covered all 16 changed Rust files, each
root suite covered the six changed root files, and the compiler's
dependency files list them (`coverage/RESULT.json` c98f6c6d).
`miri.json` is unchanged, and its check against the fixture sources
passed. One early check failed because of how it was run: Codex
exported `CARGO_TARGET_DIR` for the tools build, the scheduler placed
`python-list`'s release directory there, and the scheduling witness
test expects it under the checkout's `target`. With Cargo's
`--target-dir` instead, it passed. The results of that first tree are
excluded; every check cited here ran on the candidate.

Naming. The recount equals the committed baseline (2ef648b7), which
this record does not change, and `naming.exceptions.tsv` stays
empty.

Identities (`identity/manifest.json` 0568f1c6). `src/inspect.rs`
and `src/session.rs` are the only changed identity inputs. The
engine, helper, runner and worker identities reproduce
independently (`projected.json` c6ede9b7), match every interface
that exposes them, and all four differ from edfba288's. In bytes
(`identity/components.json` c115d591), the engine went from
06be6152 to 1b6b2c68, the installed `rnx` from ffb50b0f to 715b4c32
and the worker's ready ID from 96ad1545 to 15826834. The bare
helper stayed 7fff618d; its identity changed through the engine's.

The gate, on nano. The first capture stopped before scoring
(`GATE/RESULT.json` 4ebe3d0e): Codex's scratch checkout had no
copy of the pinned loader cache. Codex verified 0461's retained copy
(fc9c9600) against the policy and installed it under that
checkout's target only. The gate then passed all 32 per-record rows
against edfba288 and all 32 cumulative rows against the anchor with
the ordinary bands, with the anchor from cache, no recapture and no
timing (RESULT c8e02606). Every per-record row is equal in W and T
in every phase and in dispatch, and no function count changed
(`gate-review.json` d0f93774). The corpus passed all 118 programs
in each mode against that gate (CORPUS 1c357965).

Claude and Gemini accepted the candidate. The signed 613cd6df has
the tree of c9e21426 (80e72df6) and the plan 07a7f951 as its
parent; Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed 613cd6df,
passed all 115 checks in 3,754.7 s (RESULT 1185ab73). Its three
root stages passed 784, 724 and 713 tests, with 11, 8 and 8
ignored, as on the candidate. Its export coverage (bc2cad9d,
byte-identical to the coverage of Codex's export of the candidate)
reproduced all four candidate identities, and its
`candidate-EXPORT.json` (035b7076) matched the three identities it
exposes. Its fixed-route gate (RESULT a6053732) ran with the same
pinned loader cache, fc9c9600, and needed no restore. It passed all
32 per-record rows against edfba288 and all 32 cumulative rows
against the anchor 48fe3b15, with its capture 3871a447 from cache,
and every per-record count equal, dispatch included. Its
`final-controls` check (449 passed, 4 ignored) ran
`compare::tests::host_comparison_requires_matching_supported_stage_counts`
and `root_suites_share_required_selection_but_can_run_individually`.

The final's time (Decision 6), against 0461's FINAL-v1. The totals
come from each final's `RESULT.json`, and the stage and lane times
from its `SCHEDULE.json`:

| | 0461 | 0462 |
|---|---:|---:|
| Complete final | 3,661.6 s | 3,754.7 s |
| `root-tests-builtin-only` | — | 450.0 s |
| `root-tests-no-defaults` | — | 199.4 s |
| Root lane's last stage ends | 3,365.0 s | 3,613.0 s |
| Last stage ends | 3,624.9 s | 3,706.0 s |

The final took 93.1 s longer. The two stages ran for 649.4 s on the
root lane, whose idle time fell from 703.8 s to 533.1 s, and the
lane's last stage, `clippy-engine-image`, ended 248.0 s later. The
root lane now ends 93.0 s before the last stage, against 259.9 s in
0461. The map had chosen the shared lane on an estimate of 3,851 s,
against 3,909 to 3,982 s for a lane of its own. It took each
stage's cost from `root-tests`' 178.3 s; `root-tests-builtin-only`
took 450.0 s. The lane still ended earlier than the map projected:
its idle time fell by 170.7 s, and its last three stages
(`jupyter-kernel`, `engine-image-controls`, `clippy-engine-image`)
took 143.7 s, against 426.1 s in 0461.

Follow-ups, unnumbered:
- Next record: legacy VM retirement.
- Not placed: the ignored allocation-peak control in
  `src/http_server/routes.rs:652-687`, feature sets beyond the
  three root commands, and folding `column-host` into
  `root-tests-no-defaults`.
- The follow-ups of 0453, 0454, 0459 and 0460, and those 0461 did
  not place, stay open.
