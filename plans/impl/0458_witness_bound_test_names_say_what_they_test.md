# Implementation plan 0458: Witness-bound test names say what they test

Plan: plans/adr/0458_witness_bound_test_names_say_what_they_test.md.

## Steps

1. Rename map on the published base e5f23f1c, read-only, handed
   over for review before any edit, in 0457's format. It lists
   every move with its old and new module or file path, every
   declaration site and use by file and line, with owner, kind, old
   name and new name, and a per-site replacement where one name has
   several sites. The map also lists:
   - every `#[path]`, `include!` and `include_str!` path in or to a
     moved file, with its target's hash on the base and, as
     predicted, on the candidate;
   - the two `native.json` values and the 26 `ci/data_consumers.json`
     consumer paths, old and new;
   - the Miri includes in `execution/tests/mod.rs` and the
     `cfg`-dependent references in `cmp_ordering/control_stock.rs`;
   - the witness's three slots and the contract's translation, with
     each fault its tests show;
   - every code kept in a touched file, with its Decision 3 or 8
     reason, and the STYLE fixes in touched files;
   - the expected surviving baseline keys with their counts, by
     component;
   - the RE files whose contents change;
   - the predicted target and test names that change, per test
     binary and configuration, with the Miri listing and the
     `embedding-inventory-doc` library, and the exact sets the two
     `native.json` selectors choose.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the moves as Git renames, the contract change, the STYLE fixes
   in touched files and the baseline recount. On nano: formatting,
   Clippy, the guard's and the tools' tests, the preflight,
   `ci/commit_subjects.py --development`, the final's controls and
   `python-list`, the affected library tests and the measurement
   cases pass. A compile-only sweep of every configuration the
   final builds for a touched package, with dependency info, covers
   every touched Rust file, and the pinned Miri configuration
   compiles and lists (Control 5).
3. Controls 1 to 7 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output hashes
   kept for the Results. Control 6 compares the actual listings on
   both sides with the map's predictions, resolves the two
   `native.json` selections as exact sets on both sides, and lists
   the standalone ignored collector by its exact path without
   running it. Control 7 runs the contract with each of its seven
   faults inside the existing test.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, and the attribution of every per-record
   gate difference.
5. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. The modules, fragments and tests bound to the
R1b witness, the C11c stopgap and the six gap-hunt modules now say
what they test, and the witness contract checks the renamed
selector against the unchanged witness. One commit moves 13 files
and edits 80 in place, with 192 replacements. The baseline fell
from 4,155 keys and 4,294 occurrences in 419,515 bytes to 4,153
keys and 4,292 occurrences in 419,426 bytes. As Decision 10
expected, the identities changed: five RE files changed contents,
so all four identities changed, and the installed `rnx` changed
bytes. The engine and the bare helper stayed byte-identical.
Nothing else in the product changed: the gate counted every
per-record row the same, in every phase and in dispatch.

The rename map (Step 1) has the ID 8542af97, the SHA-256 of its
`SHA256SUMS`. Its first version, 800ed6df, also reformatted 25
`include!` fragments with rustfmt. `cargo fmt --all --check` does
not reach those fragments, and none of them was rustfmt-clean on
the base, so Claude held it. The accepted version changes only
the mapped sites in the 36 `include!` fragments in scope; rustfmt
reflows only `execution/code.rs`, `execution/tests/diagnostics.rs`
and `execution/tests/gap_hunt.rs`. Gemini and Claude accepted it
before any edit, and the candidate applies it unchanged. It lists
192 sites in 83 files, 29 declarations and 163 uses:
- The modules of Decision 2. In `compile::context`,
  `r1b_inventory` became `embedding_inventory`, whose child
  `held_iterators` keeps its name; `c11_sort_certificates` became
  `sort_certificates`, `c12_iter_certificates` `iter_certificates`
  and `c18b3c_vec_constructor_certificates`
  `vec_constructor_certificates`.
  `execution::tests::frontend::c11c_stopgap` became
  `closure_admissions`. In `execution::tests::gap_hunt`,
  `d1b_diagnostics` became `source_site_diagnostics`, with its Miri
  include in `execution/tests/mod.rs`; `d1c_diagnostics` became
  `display_record_diagnostics`, `d1e_diagnostics`
  `logical_frame_diagnostics`, `s7a_format_providers`
  `format_provider_admission`, whose inline `s7b2_entry_controls`
  became `effective_key_controls`, `s7a_runtime`
  `format_provider_runtime` and `s8_tuple` `tuple_and_unit`.
- The fragments: `callback_sort/s7a_runtime_progression.rs` became
  `runtime_refusal_progression.rs`, `cmp_ordering/p1.rs`
  `pointer_projection.rs`, `cmp_ordering/p1_controls.rs`
  `pointer_projection_controls.rs` and `small_forms/p1.rs`
  `pointer_projection.rs`.
- 13 moves: the eight module files, `held_iterators.rs` and the
  four fragments. Nine move with no content change.
  `format_provider_admission.rs` and `format_provider_runtime.rs`
  move at 99% similarity, `closure_admissions.rs` and
  `small_forms/pointer_projection.rs` at 95%.
- The test names and one test helper. In RE files,
  `c5_metadata_preserves_runtime_layouts` became
  `metadata_preserves_runtime_layouts`, and the `cfg(test)` helper
  `c11_depth_metadata`, which has two callers, became
  `sort_callback_depth_metadata`, both in `execution/code.rs`;
  `d1e_formatter_argument_requires_moved_native_debug_receiver`
  became `formatter_argument_requires_moved_native_debug_receiver`
  in `execution/heap/formatting.rs`;
  `d1e_renderer_bounds_unicode_and_unknown` became
  `renderer_bounds_unicode_and_unknown` in
  `runtime/logical_frame.rs`; and
  `d1e_unresolved_window_retains_each_frame` became
  `unresolved_window_retains_each_frame` in `runtime/vm_error.rs`.
  In `closure_admissions`,
  `p0_seed_admissions_follow_verified_root_dispositions` became
  `seed_admissions_follow_verified_root_dispositions` and
  `c11b_move_admissions_restored_after_root_proof`
  `move_admissions_restored_after_root_proof`. The four eligible
  gap leaves:
  `s6_callback_depth_checks_historical_limits_and_default_progressions`
  became
  `callback_depth_checks_historical_limits_and_default_progressions`,
  `c11c_graph_distinguishes_live_vec_from_moved_alias`
  `graph_distinguishes_live_vec_from_moved_alias`,
  `p1_rejects_wrong_row_path_count_context_and_nonpointer_drift`
  `pointer_projection_rejects_wrong_row_path_count_context_and_nonpointer_drift`,
  and `small_forms` `p1_controls`
  `pointer_projection_masks_addresses_keeps_hashes_and_rejects_invalid_fields`.
  That test's loop bindings `old` and `new` became `needle` and
  `replacement`; they are the two keys that left the baseline.
- In `tools/final/tests/contracts.rs`, eight STYLE.md section 1
  sites: the two private tests
  `the_manifest_and_catalogue_verdicts_match_the_witness` and
  `the_live_catalogue_binds_every_shadow_part_to_one_aggregate`
  now say `catalog`, and so do the local `catalogue`, its three
  uses and two comments. `rnx_final::catalogue`, `catalogue_check`,
  the fixtures and the JSON keys keep their spelling.
- The two `native.json` selectors,
  `compile::context::r1b_inventory` to
  `compile::context::embedding_inventory` and
  `execution::tests::frontend::c11c_stopgap` to
  `execution::tests::frontend::closure_admissions`, and 26
  `consumer.path` values in `ci/data_consumers.json`.

Decisions 3 and 8 kept codes in the touched files. The map's
`retained.tsv` records 903 entries by file, spelling and reason,
429 distinct spellings in all: 526 literals, protocol or case
keys, 116 historical references, 60 protocol, data path, receipt
or key spellings, 54 fixture paths, 123 identifiers outside
Decision 2's set, 10 protected names or owners, five shared Miri
controls, three protected owners, three shared projection helpers,
two names in moved modules whose module alone changed, and one
Miri fixture record. `c13_insert_raw_fixture` keeps its
declaration and all ten callers for the Miri record.

Of the 2,736 test paths in the Rune library's native listing, 110
still start a module or test name with a record code, down from
158:
- 88 in `cfg(test)` child files and the 12 N5 and snapshot-audit
  tests, as 0457 reported them.
- `execution::d1_message`, for the record on identity-input paths
  and public spellings.
- Nine gap-hunt tests that Decision 3 kept:
  `callback_sort::p1_digest_and_semantic_drift_are_rejected` and
  `s7a_non_vector_progression_rejects_identity_effect_and_error_drift`;
  `cmp_ordering::c9_frozen_diagnostics_reject_unlisted_sites_frames_and_callers`,
  `c9_retained_borrow_pin_rejects_every_other_semantic_drift` and
  `p1_frozen_rows_and_adversarial_controls`;
  `format_provider_runtime::s7a_contract` and
  `s7a_sources_are_pinned`;
  `format_specs::d1e_moved_parent_chain_allowance_is_retired`; and
  `logical_frame_diagnostics::d1e_pins_reject_missing_repeated_frames_rendering_and_argument_drift`.

Controls on the candidate, unsigned 5615ca24:
- Control 1. The candidate's delta from the plan de49aef8 is the
  map applied, the contract change (`contract.diff` 608893bd), the
  STYLE fixes and the baseline. Each of the 92 other files' hashes
  on de49aef8 and on the candidate equals the map's, and
  `contracts.rs` equals the map's STYLE projection plus the
  contract change; Claude and Gemini each checked. At Step 1,
  Claude had replayed the map's 192 sites from the base and
  reproduced its three rustfmt reflows.
- Control 2. With `-M50%`, Git reports the 13 moves as renames and
  the 80 other files as modifications. There is no add or delete.
- Control 3. `tools/identity/inputs.tsv`, the witness (3de88c01),
  `miri.json`, `CONTROLS.txt`, the supplemental manifest and the
  fixed-route policy are unchanged. The changed RE files are
  exactly the map's five: `compile/context.rs`,
  `execution/code.rs`, `execution/heap/formatting.rs`,
  `runtime/logical_frame.rs` and `runtime/vm_error.rs`. By JSON
  pointer, `native.json` changes only `/libraries/4/selector` and
  `/cases/39/selector`, and `ci/data_consumers.json` only the 26
  consumer paths. No fixture file moves, and none of the 106 old
  and new changed paths is one of `miri.json`'s 26 fixture sources
  (`scope.json` d0d0feaf).
- Control 4. The recount equals the committed baseline and the
  map's expected baseline byte for byte, and the guard passes
  against e5f23f1c at 4,153 keys. Following the moves, the base
  and candidate baselines differ by exactly the two keys above: no
  key was added and none changed owner. `naming.exceptions.tsv` is
  empty.
- Control 5. A compile-only build of every configuration the final
  builds for a touched package, 56 in all with the extra REPL
  build, passed. The compiler's dependency files list all 90
  touched Rust files (`coverage/RESULT.json` 19cca2f2). The pinned
  Miri configuration (nightly-2026-09-01) compiled and listed on
  both revisions, and its dependency files and the ordinary ones
  show `source_site_diagnostics.rs` and the two `cmp_ordering`
  pointer fragments compiled through both routes. All 32
  `include_str!` sites, with 23 distinct targets, keep their paths
  and bytes, and the two `#[path]` and seven `include!` sites
  resolve to the mapped files (`include.json` 91b84e61).
- Control 6. Both sides were listed in their own build
  directories. Each has 10,929 entries in 265 listings across 31
  groups, 816 of them ignored, with the extra REPL test-support
  listing. The changed rows are exactly the map's 135 predictions
  over 57 distinct names: 51 each in the native and
  execution-serde configurations, 25 in optimized, two in legacy,
  four in `embedding-inventory-doc` and two in the controller.
  Every other name, count and ignored status is equal. All 68
  filtered subsets match through the map; only the migration
  subset changes, in its selector and its three member names. The
  seven default doctests are identical (`discovery/RESULT.json`
  f10101d7). The `embedding-inventory-doc` selector matches exactly
  four tests, and the migration selector exactly three in each of
  the native, execution-serde and optimized configurations; the
  opposite side's selector matches nothing in each check
  (`selectors.json` ab9e768f).
  `legacy_s7a_collect` lists with `--list --exact --ignored` as
  exactly one ignored test under its mapped path in the native and
  execution-serde configurations on each side, and is absent from
  optimized; it did not run. Both Miri listings have 1,438 tests,
  246 ignored; ten names changed as predicted, two of them
  ignored, and the four `miri_p1_*` and three `miri_c9_*` tests
  list on both sides (`miri/RESULT.json` 7d6ed9ae).
- Control 7. The contract passes on the candidate with the
  witness unchanged. Inside
  `rune_suite_runs_its_recipes_and_twins_as_the_witness_ran_them`,
  a stale, missing, partial or misplaced selector fails at its
  slot, a duplicate or extra one fails on occurrences, and
  unrelated drift fails the full comparison. The controller lists
  451 tests on each side, 22 of them in `contracts`
  (`contract.json` e9407102).
- Control 8. The installed engine, helper, runner and worker
  identities reproduce independently, match every interface that
  exposes them, and all four differ from e5f23f1c's
  (`identity/manifest.json` 1673209e). In bytes
  (`identity/components.json` ade02293), the installed `rnx` went
  from 05df9cad to 4cd74038. The engine stayed 13fb0150 and the
  bare helper 7fff618d; their identities changed because the RE
  files changed. The worker's ready ID went from 8c160f46 to
  24f3077b.
- Control 9. See the gate, below.
- Control 10. `ci/commit_subjects.py --development` passed on the
  unsigned candidate, and the ordinary check on the signed plan
  de49aef8 and the signed b8de4b97. See the corpus and the final,
  below.

Checks before hand-off, on nano: formatting, Clippy with no added
warnings (`clippy/RESULT.json` 0459e1fd), the guard's 15, xtask's
55 and the final's 447 tests and controls, the preflight,
`python-list` and the affected library tests passed. The Rune
library passed 649 legacy, 2,073 execution-serde, 2,431 native and
2,401 optimized tests and the four `embedding-inventory-doc`
tests, the root library 440, the REPL 26 and the REPL with
`test-support` 27. All 155 measurement cases in 47 files passed
with the suite's own commands (`cases/RESULT.json` 7d39dee1).
Codex's first dependency comparison stopped because the
configuration table calls the extra REPL build `repl-test-support`
and its listing file `repl-test-support_test`; the verifier now
pairs the two labels and still requires the exact command. The
candidate did not change.

The gate, on nano: all 32 per-record rows against e5f23f1c and all
32 cumulative rows against the anchor 48fe3b15 pass with the
ordinary bands under the 0453 approval, with the anchor capture
3871a447 from cache, no recapture and no timing (RESULT 3db062cb).
No per-record difference needed attribution: every row is equal
in W and T at both sizes. The whole inner count, gross dispatch,
the stack query and net dispatch are equal in W and T for every
case in both modes, and with native on, so are setup and execution
(`phase-delta.tsv` 57eb1561). No inner function's self count
changed (`function-delta.tsv` 0746f223). The corpus passed all 118
programs in each mode against that gate (CORPUS 617115f4).

The signed b8de4b97 has the tree of 5615ca24 (9da045e8). The
complete final on nano, FINAL-v1 on the signed b8de4b97, passed
all 113 checks in 3,514.6 s (RESULT 2268e56a).

Follow-ups, unnumbered:
- Decision 12's records, in order: the Miri fixture files, with
  `c13_insert_raw_fixture` and its ten callers; identity-input
  paths and public spellings, with `execution::d1_message`; the
  built-in CLI's `stock` names; legacy VM retirement.
- The short codes above: the nine gap-hunt tests that Decision 3
  kept; the 88 names in child files, which change no identity
  input; and the N5 and snapshot audits.
- The follow-ups of 0453 and 0454 stay open: isolated tests for
  the twelve uncovered column-primitives definitions, the reader
  inventory, the 48 stale Miri hashes, retiring dual-layout support
  and the map, and downstream import updates at the next pin bump.
