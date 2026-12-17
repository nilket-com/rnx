# Implementation plan 0457: Engine test modules say what they test

Plan: plans/adr/0457_engine_test_modules_say_what_they_test.md.

## Steps

1. Rename map on the published base 6d8878c6, read-only, handed
   over for review before any edit. It lists every move with its
   old and new module path and its declaration site, and every
   declaration site and use by file and line, with owner, kind, old
   name and new name, and a per-site replacement where one name has
   several sites. The map also lists:
   - every formatted worker prefix with each assembled worker name,
     old and new, per configuration, the external `read_three`
     worker included;
   - every `include_str!` in a moved file with its target path and
     the target's hash on the base and, as predicted, on the
     candidate;
   - the two `session_collection_miri.json` entries;
   - every short code kept in the boundary files, with its Decision
     5 reason;
   - the touched-file STYLE fixes, by file and line;
   - the expected surviving baseline keys with their counts, by
     component;
   - the RE files whose contents change;
   - the predicted target and test names that change, per test
     binary and configuration.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the moves as Git renames, the STYLE fixes in touched files and
   the baseline recount. On nano: formatting, Clippy, the guard's
   and the tools' tests, the preflight,
   `ci/commit_subjects.py --development`, the final's controls and
   `python-list`, the affected library tests and the measurement
   cases pass. A compile-only sweep of every configuration the
   final builds for a touched package, with dependency info, covers
   every touched Rust file (Control 5).
3. Controls 1 to 6 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output hashes
   kept for the Results. Control 6 compares the actual listings on
   both sides with the map's predictions and resolves each of the
   113 changed ignored workers, as its parent assembles it or by
   its full path, in its own binary and configuration on both
   sides.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, and the attribution of every per-record
   gate difference.
5. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. The fifteen engine test modules named after
record codes, two inline modules beside them, and the names of
Problems 3 and 4 now say what they test. One commit moves 43 files
and edits 16 in place, with 466 replacements. The baseline fell
from 4,162 keys and 4,301 occurrences in 420,003 bytes to 4,155
keys and 4,294 occurrences in 419,515 bytes. As Decision 7
expected, the identities changed: nine RE files changed contents,
so all four identities changed, and the installed `rnx` and the
engine changed bytes. The bare helper stayed byte-identical.
Nothing else in the product changed: the gate counted every
per-record row the same, in every phase and in dispatch.

The rename map (Step 1) has the ID 9f97e17b, the SHA-256 of its
`SHA256SUMS`. Gemini and Claude accepted it before any edit, and
the candidate applies it unchanged. It lists 466 replacements in
31 files, 225 declarations and 241 uses:
- The seventeen modules of Decision 2, each with its starting
  name. In `native_backend`, `b1_tests` became `range_loop_tests`,
  `p2_tests` `production_tests`, `p2b_tests` `copy_release_tests`,
  `p3a_tests` `resource_bound_tests`, `r1_tests`
  `iterator_exit_tests` and `w13_tests`
  `cold_exit_and_branch_edge_tests`. In `execution::region`,
  `b1_tests` became `range_loop_tests`, `n1_tests`
  `numeric_live_in_tests`, `n2_tests` `snapshot_transaction_tests`,
  `n3_tests` `vector_iteration_tests`, `n4_tests`
  `vector_append_tests` and `p2b_tests` `copy_release_tests`. In
  `execution::region::commit`, `b1_tests` became
  `validate_apply_tests` and `r1_tests` `canonical_entry_tests`.
  `execution::execute::d1c_controls` became
  `malformed_call_controls`. Two inline modules stay in their
  files: `d1e_frame_tests` in `execution/execute.rs` became
  `logical_frame_tests`, and `n3_tests` in
  `execution/heap/native.rs` became `vector_snapshot_tests`.
- 43 file moves: the fifteen module files and the 28 files under
  `p2_tests/`, which keep their file names under
  `production_tests/`. 27 move with no content change and 16 with
  edits. Three blank lines in `execution/region/mod.rs` keep its
  module declarations in their order under rustfmt.
- The 225 declarations are 197 functions, the seventeen modules,
  five constants, four `let` bindings, one struct and one loop
  binding. Inside the moved modules, `B1Case` became `LoopCase`,
  the four `W13_*` constants became `BRANCH_*`, and
  `w13_exit_blocks_are_cold` became `exit_blocks_are_cold`.
- The 113 ignored workers in each of the native and optimized
  configurations: 108 that five formatted prefixes assemble, four
  that `native_backend/exec_tests.rs` names directly, and the
  external `production_tests::packed::read_three::child_three_read_crumble`.
  The five other workers in `exec_tests.rs` keep their names.
- Problem 3's six RE names: `filtered_fixture_0451` became
  `sum_if_fixture`, `metadata_0451`
  `sum_if_rejects_inconsistent_metadata`, `offsets_0447`
  `count_kernel_slice_offsets`, `fill_slices_0449`
  `fill_kernel_slices`, `pair_offsets_0449`
  `paired_fill_slice_offsets` and `pair_unwind_0449`
  `paired_fill_unwind_preserves_second_slice`.
- The seven naming-debt keys that left: in
  `native_backend/exec_tests.rs`, `new_cases` became
  `alias_and_control_flow_cases`,
  `child_new_cases` `child_alias_and_control_flow` and
  `p1_native_differential_new_cases`
  `native_differential_alias_and_control_flow_cases`; in
  `execution/domain.rs`,
  `context_epochs_fail_closed_but_old_snapshot_stays_compatible`
  became
  `context_epoch_change_rejects_compilation_but_preserves_snapshot`
  and `domain_brand_and_recycled_generation_reject_old_handles`
  `domain_brand_and_recycled_generation_reject_stale_handles`, its
  nested `fresh` binding `replacement`; and in
  `execution/region/commit.rs`,
  `p2b_validate_is_pure_and_rechecks_old_values` became
  `validate_is_pure_and_rechecks_entry_values`. The two
  `domain.rs` tests' entries in
  `tools/column/session_collection_miri.json` and the two `DOMAIN`
  lines of `tools/column/cross_program_miri.py` changed name only.
- Five STYLE.md section 1 fixes: "analysed" to "analyzed" twice in
  comments of the native range-loop tests, the local `cancelled`
  binding of `read_three.rs` and its use to `canceled`, and
  "initialise" to "initialize" in the iterator-exit tests' module
  documentation.

The touched files are the 43 moves, 13 Rust files edited in place,
the two `tools/column` files and the baseline. Decision 5 kept 403
short codes in those files, each with its reason in the map's
`retained.tsv`: 108 prose references, 81 literal case IDs, 53
literal data, diagnostics or interpolated positions, 47 report tags
or keys, 37 kernel IDs or labels, 22 positions, counters or values
outside the record-code set, 15 environment keys, 12 mutation or
validation steps, nine record references, data or paths, six
`stock` or `legacy` spellings, five names outside Problems 1 to 4,
three synthetic report programs and positions, three fixture or
tool paths and two pinned machine bytes.

Short codes remain outside the boundary. Of the 2,736 test paths in
the Rune library's native listing, 158 still start a module or
test name with a record code:
- 50 are in the following record's area: the gap-hunt tree (47),
  `d1c_diagnostics` among it, and `c11c_stopgap` (3).
- 12 are N5 or snapshot-audit tests: the nine N5 tests in
  `execution::region::recursion::tests` and, in
  `native_backend::tests`,
  `n2_snapshot_audit_rejects_unchecked_addresses`,
  `n3_snapshot_audit_rejects_unchecked_addresses_and_writes` and
  `n5_snapshot_audit_matches_only_duplicate_pure_index_adds`. The
  supplemental manifest records the N5 names; it does not record
  the n2 and n3 audits, which are outside Problem 4.
- 88 are in `cfg(test)` child files, none of them an identity
  input: 64 in the nine `execution::execute` test modules for
  binary peeks, call values, growth, the i64 fast path, lazy call
  sites, the leave fast path, scalar release, templates and unit
  retain; 12 in `execution::heap`'s `retain_inline_tests`,
  `scalar_release_tests` and `native::tests`; four each in
  `execution::region::tests` and `execution::column::tests`; two
  in `execution::tests::diagnostics`; and one each in
  `compile::context::numeric_tests` and
  `modules::io::stdout_tests`.
- 8 are in RE files, where a rename changes the identities. Seven
  are test-only: the `c11_sort_certificates`,
  `c12_iter_certificates` and `c18b3c_vec_constructor_certificates`
  modules of `compile/context.rs`, a C5 test in
  `execution/code.rs`, and D1e tests in
  `execution/heap/formatting.rs`, `runtime/logical_frame.rs` and
  `runtime/vm_error.rs`. The eighth is the test of the production
  module `execution::d1_message`. `execution/error.rs` re-exports
  its public `d1_missing_method_message`, and xtask compiles the
  file through a `#[path]` in `rune/tools/xtask/src/main.rs`.

Names with a code inside them, such as
`fuel_unselected_regions_keep_r1_machine_bytes` and its `r1`
listing in `fuel_tests.rs`, are not in those counts. Neither are
non-test names such as `r1_disqualifies` in
`native_backend/lower.rs`.

Controls on the candidate, unsigned 3b8423c3:
- Control 1. The candidate's delta from the plan 0a14ba55 changes
  the 58 files of the map and the baseline. Every file's hash on
  0a14ba55 and on the candidate equals the map's, which Claude and
  Gemini each checked; Claude had reproduced the map's replay and
  its rustfmt output from the base at Step 1.
- Control 2. With `-M50%`, Git reports the 43 moves as renames,
  the lowest at 91% similarity, and the 16 other files as
  modifications. There is no add or delete.
- Control 3. `tools/identity/inputs.tsv` is unchanged. The changed
  RE files are exactly the map's nine:
  `execution/{array_iter,domain,execute}.rs`,
  `execution/heap/native.rs`, `execution/region/{commit,mod}.rs`,
  `native_backend/boundary/{count_kernel,fill_kernel}.rs` and
  `native_backend/mod.rs`. No moved file, on either side, is an
  input. No changed path is a recipe input, a 0453 frozen record, a
  Miri fixture, a census source or a generated file (`scope.json`
  21e23e78). `CONTROLS.txt`, `native.json`, the xtask Miri
  manifest `miri.json`, `ci/data_consumers.json`,
  `measure_checks.rs`, the frozen witness, the supplemental
  manifest and the fixed-route policy are unchanged.
- Control 4. The recount equals the committed baseline and the
  map's expected baseline byte for byte, and the guard passes
  against 6d8878c6 at 4,155 keys. Following the moves, the base
  and candidate baselines differ by exactly the seven keys above:
  no key was added and none changed owner. `naming.exceptions.tsv`
  is empty.
- Control 5. A compile-only build of every configuration the final
  builds for a touched package, 56 in all, passed. The compiler's
  dependency files list all 56 touched Rust files
  (`coverage/RESULT.json` e120deb6). All 25 `include_str!` sites in
  moved files keep their target paths. 23 read identical bytes, and
  the two source scans in the region `range_loop_tests.rs` read the
  bytes of `region/mod.rs` and `region/commit.rs` that the map
  predicted (`include.json` b0216480). The renamed
  `force_replay_absent_outside_test_cfg` passed in the native and
  optimized configurations.
- Control 6. Both sides were listed in their own build
  directories. Each side had 10,929 names in 265 listings in 31
  groups, with the REPL's `test-support` listing, and 816 of the
  names were ignored on each side. The changed rows are exactly
  the map's 709 predictions over 350 distinct test paths: 350 each
  in the native and optimized configurations, nine in
  execution-serde and none in legacy. Every other name, count and
  ignored status is equal, and so are the 68 extra filtered
  subsets and the seven default doctests (`discovery/RESULT.json`
  7c0f4ef7). All 238 selector pairs resolve to exactly one test on
  each side (`selectors.json` 6e2c6c7b): the 113 workers in each of
  the native and optimized configurations, as their parents
  assemble them or by full path for `read_three`, and the two
  `session_collection_miri.json` entries and their two
  `cross_program_miri.py` references in each of the
  execution-serde, native and optimized configurations. Claude
  re-ran the 113 worker listings in each configuration on both
  sides against the same binaries: each new name lists as one
  ignored test on the candidate and each old name on the base. No
  old name appears in a full candidate listing, and none of the
  327 tests under the seventeen old module paths remains.
- Control 7. The installed engine, helper, runner and worker
  identities reproduce independently, match the export, coverage,
  installed probes and the worker's ready message, and all four
  differ from 6d8878c6's (`identity/manifest.json` d5a6e188). In
  bytes (`identity/components.json` 2d7b8826), the installed `rnx`
  went from 76d00102 to 05df9cad and the engine from 72cea083 to
  13fb0150. The bare helper stayed 7fff618d; its identity changed
  because it includes the engine's. The worker is the installed
  `rnx` run with its worker subcommand, so it has no separate
  executable; its ready ID went from 915ae262 to 8c160f46.
- Control 8. See the gate, below.
- Control 9. `ci/commit_subjects.py --development` passed on the
  unsigned candidate, and the ordinary check on the signed plan
  0a14ba55 and the signed 6832982a. See the corpus and the final,
  below.

Checks before hand-off, on nano: formatting, Clippy with no added
warnings, the guard's 15, xtask's 55 and the final's 447 tests and
controls, the preflight, `python-list` and the affected library
tests passed. The Rune library passed 649 legacy, 2,073
execution-serde, 2,431 native and 2,401 optimized tests, the root
library 440, the REPL 26 and the REPL with `test-support` 27. All
155 measurement cases in 47 files passed with the suite's own
commands (`cases/RESULT.json` 050b0084). Codex's first scratch
replay looked for the base's include hashes in the candidate
checkout and failed; run in the base checkout, it passed. The
candidate did not change.

The gate, on nano: all 32 per-record rows against 6d8878c6 and all
32 cumulative rows against the anchor 48fe3b15 pass with the
ordinary bands under the 0453 approval, with the anchor capture
3871a447 from cache, no recapture and no timing (RESULT 9516dd41).
No per-record difference needed attribution: every row is equal
in W and T at both sizes. The whole inner count, gross dispatch,
the stack query and net dispatch are equal in W and T for every
case in both modes. With native on, so are setup, execution and
the scored setup, which native off does not have
(`phase-delta.tsv` 57eb1561). No inner function's self count changed
(`function-delta.tsv` 0746f223). The corpus passed all 118
programs in each mode against that gate (CORPUS 3e1c6151).

The signed 6832982a has the tree of 3b8423c3 (c436f33f). The
complete final on nano, FINAL-v1 on the signed 6832982a, passed
all 113 checks in 3,687.0 s (RESULT 8fe601ab).

Follow-ups, unnumbered:
- Decision 9's records, in order: names bound to frozen witnesses
  and contracts; the Miri fixture files; identity-input paths and
  public spellings; the built-in CLI's `stock` names; legacy VM
  retirement.
- The short codes above. The first of those records already
  changes `compile/context.rs`, an RE parent, for R1b; the seven
  test-only names in RE files could change with it, so that the
  identities change once. `execution::d1_message`, with its public
  re-export and its xtask consumer, fits the record for
  identity-input paths and public spellings. The 88 names in child
  files change no identity input.
- The follow-ups of 0453 and 0454 stay open: isolated tests for
  the twelve uncovered column-primitives definitions, the reader
  inventory, the 48 stale Miri hashes, retiring dual-layout support
  and the map, and downstream import updates at the next pin bump.
