# Implementation plan 0454: The engine modules take the names execution, native backend and column primitives

Plan:
plans/adr/0454_the_engine_modules_take_the_names_execution_native_backend_and_column_primitives.md.

## Steps

1. Inventory on the published base 24ff947d, read-only, handed
   over for review before any edit:
   - `move.tsv` and the 62 frozen hashes rechecked against the
     tree;
   - every live input outside the driver's reach, starting with
     the measurement harness imports, each with file, line and
     reason;
   - the recipe inputs the move would touch (expected: none);
   - old-name occurrences by class, with counts.
2. Design note before any edit, for review. It covers:
   - the live-fix list of Decision 2 and the `build_recipe.py`
     block rule;
   - the classes and counts of old-name occurrences Control 1
     allows after the move;
   - the Miri refresh, and how the 48 stale helpers are matched by
     helper and translated path;
   - the identity procedure, the interface each identity is
     checked at, and where its receipts live;
   - how Controls 1, 2 and 5 run from a 24ff947d checkout against
     the candidate, with the 0453 rules they carry;
   - the expected per-record gate differences, from the
     rehearsal's attribution;
   - the tests of the Controls, with their files.
3. The change, one unsigned commit on the plan: the driver run,
   the live fixes, rustfmt, the naming baseline recount, the 27
   Miri fields and the deletions of Decision 7. On nano:
   formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, and the measurement cases pass.
4. Controls 1, 2 and 5 on the exact candidate, then the
   identities, the gate and the corpus on nano, with commands and
   output hashes kept for the Results.
5. Hand-off: the complete unsigned candidate with the command and
   result of every check.
6. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. Rune's execution engine is now
`rune::execution`, its native backend the `native_backend`
directory, and its precompiled column kernels the file
`column_primitives.rs`. One commit moved the 821 tracked paths
(746, 74 and 1) with no alias. No tracked path keeps an old name.
Against 24ff947d the gate counted rnx's own code the same on every
row. Its per-record differences are in C library calls and in one
alias name, as the 0453 rehearsal predicted.

The candidate follows the design note accepted by both reviewers
(DESIGN.md 9530005f). Its delta from the plan has 821 renames,
136 edited files and seven deletions, and adds no file:
- Move. The 0453 driver ran from 24ff947d with `move.tsv`.
  rustfmt reflowed the lines whose length changed, including five
  generated lookup arms in `tests/gap_hunt.rs`. Frozen records
  kept their bytes, including the two that move with their
  directory.
- Measurement harness. Its four imports name `rune::execution`.
  `build_recipe.py` requires exactly one contiguous import block
  that matches the controller checkout's layout, and refuses a
  mixed, missing, duplicate, split or aliased block and the other
  complete layout. It translates the block in memory only, for the
  unchanged `callgrind.render`. `test_build_recipe.py` crosses
  both controller layouts with both export layouts.
  `test_control_proof.py` checks both render targets and binds the
  template to the current checkout's layout. Neither file gained a
  case, so the declared counts in `measure_checks.rs` are
  unchanged.
- Naming check. The VM-bound owner `legacy_encode` is named at
  `execution/tests/differential.rs`, and a direct test checks that
  it accepts that owner and refuses a wrong owner or path. In
  `handoff_fixture` (`tools/final/tests/contracts.rs`) the binding
  `tmp` became `scratch`, so its debt retired instead of moving to
  an exception. `naming.exceptions.tsv` is empty, and the baseline
  fell from 5,432 keys in 542,952 bytes to 4,606 keys in 453,536
  bytes.
- Miri. Exactly 27 `fixture_sha256` fields changed, those of the
  seven rewritten files under `execution/`, each the hash of the
  formatted candidate bytes. The same 48 helpers stay stale with
  unchanged pins, and the other 23 match.
- Deletions. `tools/final/examples/module_rehearsal.rs`, the six
  `tools/final/module-matrix` tables and their five
  `ci/data_consumers.json` entries. The map, the dual readers and
  the 0453 approval stay, because the readers resolve older
  revisions, including the gate's baseline and anchor, through
  them.

The record found two live inputs that the plan did not list. Both
reviewers accepted each fix before the candidate was built:
- Retired Miri fixtures (Step 1). `rune/tools/xtask/src/miri.rs`
  checked the two retired fixture paths in `miri.json` only under
  their literal old names, so a file revived under `execution/`
  would have gone unnoticed. The check now derives both spellings
  from the map, validates them and requires both to be absent. The
  two JSON strings keep their bytes.
- Paired export (Step 2). The gate builds its baseline and
  candidate with one controller, the candidate's. Its export stage
  required the submitted `tools/identity/inputs.tsv` to equal the
  controller's embedded bytes. The baseline's manifest names the
  old paths, so the gate would have refused it as "unapproved
  roles". The 0453 rehearsal used one controller per side, which
  hid this. `tools/final/src/export.rs` now resolves the exported
  tree's layout through the map. A new-layout manifest must equal
  the embedded bytes exactly. An old-layout manifest is first
  checked in its own order, then each path is projected through
  the map and the sorted result must equal the embedded bytes.
  The projection refuses a mixed manifest, a path of the wrong
  kind and two paths that map to one. Because the loader requires
  strictly increasing paths, only one old-layout manifest can
  pass. The new manifest comparison pins no revision ID or
  digest. The projection moves 159 core rows, 33 backend rows and
  one file, and leaves 615 rows unchanged. It leaves
  `column_primitives.rs` and the 33 `native_backend/` rows out of
  sorted order, so the result is sorted before the comparison.

Controls on the candidate, unsigned 6f1452ce:
- Control 1. Rebuilt from the plan, the driver's output on
  24ff947d and the reviewed patches, the expected tree equals the
  candidate's Git tree (d0c2808f). A second checkout replayed the
  candidate to the same tree. 2,729 occurrences of the old names
  remain, against 9,712 on 24ff947d. Each matches the design
  note's ledger by file, class and spelling: 2,501 in frozen
  records, 88 in existing tests, 60 canonical role keys, 42 layout
  probes, 16 in the published 0453 documents, five in the signed
  0454 plan, five generated lookup arms, three case IDs, three
  dual paths, three in the map, two retired paths and one
  canonical probe template.
- Control 2. All 62 frozen records match their 0453 hashes at
  their candidate paths.
- Control 3. The recount equals the committed baseline, and the
  naming check passes on the candidate against 24ff947d.
- Control 4. Direct Cargo check and Clippy of the measurement
  harness pass, and both export roots render.
- Control 5. The 0453 matrix, read from a 24ff947d checkout by
  object ID, ran its CR column on the 24ff947d/candidate pair:
  2,395 required cells passed and 63 were not applicable, each
  with the rehearsal's multiplicity (`cr.json` 97f9fcb7). Seven
  planted ledger faults were refused: a dropped, a duplicated and
  an unknown cell, a wrong rule, empty inputs, a changed count
  and swapped artifacts. No new refusal appeared. The historical
  strict failures are unchanged on both sides: R4's isolated
  build, R39's refusal of unsupported binary content (all 1,137
  keys match), R48's six differences from the frozen 0223 pin and
  the 48 stale Miri hashes. The addresses of 19 instances under 16
  role keys shifted, with equal instruction streams, and all 48
  codegen-unit profiles agree on core instructions.
- Control 6. See Miri above.
- Control 7. A separate Python implementation of the identity
  framing derived the engine, file helper, runner and worker
  identities for 24ff947d and the candidate. The engine, file
  helper and runner match `candidate-EXPORT.json` and their
  installed artifacts. All four match `coverage.json`. The worker
  also matches the installed launcher and the `ready.rune`
  handshake. All four changed, and five planted
  faults were refused (`identity/manifest.json` 55dc7857). The
  identities stay in receipts.
- Control 8. See the gate, below.
- Control 9. `ci/commit_subjects.py --development` passed on the
  unsigned candidate and the ordinary check on the signed history.

Checks before hand-off, on nano (STEP3.md f79bdc92): formatting,
Clippy in all four Rune feature sets, the guard's tests, the xtask
tests (55), the final's controls (447), the preflight,
`python-list` and the direct harness build passed. The
`measure-checks` wrapper refuses an unsigned HEAD, because
`records.py` runs the signed preflight. All 155 measurement cases
were therefore run directly, with the suite's own commands, and
passed. The final's `python-list` stage checks the registered
routes and the discovered case counts. The 155 passes come from
the direct run.

The gate, on nano: all 32 per-record rows against 24ff947d and
all 32 cumulative rows against the anchor 48fe3b15 pass under the
ordinary bands and the 0453 approval (156a944a, slot 88ab499e,
capture 3871a447), with no recapture and no timing (RESULT
fb2b626c). Against 24ff947d execution counts are equal on every
row. The per-record differences, each checked against the
receipts (`gate-review.json` 75e85d92):
- Raw dispatch fell by 2,002 dynamic and 6 other instructions in
  both modes. `pthread_getattr_np`, called from the Rust startup
  code, reads `/proc/self/maps` up to the stack. Under Valgrind
  it made 52 calls each to `getline` and `sscanf` on 24ff947d and
  51 on the candidate. Native snapshots have 32 lines before
  `[stack]` on both. Subtracting this stack query leaves the
  scored dispatch contribution unchanged.
- Fourteen native-on setup tables, both sizes of the seven
  kernels other than `shared_rows`, charge 8 fewer instructions to
  `memcmp`. Cranelift compares the same five bytes, `speed`, on
  both builds. glibc's `__memcmp_avx2_movbe` tests
  `((a | b) & 0xfff) > 0xfe0` on the two addresses. On 24ff947d
  that value is 0xfef, which takes the page-boundary path (27
  instructions); on the candidate it is 0xaff, the short vector
  path (19).
- Four `awfy_permute` rows report the shared
  `RawVec::try_allocate_in` body under its other alias name
  (`Frame` or `ItemStorage`). Both names alias one 186-byte body
  at the same address within each image.

The corpus passed all 118 programs in each mode against that gate
(CORPUS 17a4eeb3).

Three setup errors stopped a step, none of them a measurement.
The driver refused an inherited `GIT_PAGER` before writing
anything. The first run of the final's controls lacked the
Valgrind root and failed in `image_observer`. The first gate shell
lacked it too and stopped before any build. Each ran once more
with the corrected environment, and the gate ran once.

The signed candidate ca26702a has the tree of 6f1452ce
(d0c2808f). The complete final on nano, FINAL-v1 on the signed
ca26702a, passed all 113 checks in 3,548.9 s (RESULT 77a4eb71).

Follow-ups, unnumbered:
- Retire dual-layout support once the anchor and every supported
  revision use the new names. Retire the map only after migrating
  the canonical role keys and the retired-path checks and renewing
  the recipe approval.
- Downstream repositories update their imports at their next pin
  bump.
- The three follow-ups of 0453 stay open: isolated tests for the
  twelve uncovered column-primitives definitions, an inventory of
  the readers a final runs on release binaries against those it
  tests on fixtures only, and the 48 stale Miri hashes.
