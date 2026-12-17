# ADR 0459: The Miri manifest is checked in every final and names what it tests

Status: Proposed

Base: published c1a803ac (ADR 0458).

## Problem

1. The Miri suite cannot start. `rune/tools/xtask/manifests/miri.json`
   pins each of its 98 rows to the SHA-256 of a whole fixture
   source file. On c1a803ac, 48 rows over 13 of the 26 source files
   have a stale pin:
   - `execution/frontend/native_dispatch_tests.rs`, 18 rows;
   - `execution/heap/vec_resize.rs`, 5;
   - `execution/heap/iter_adapter_tests.rs`,
     `execution/heap/admission.rs` and
     `execution/tests/embedding_boundary.rs`, 4 each;
   - `execution/frontend/missing_method_tests.rs`, 3;
   - `execution/heap/vec_constructors.rs`,
     `execution/frontend/self_receiver_tests.rs` and
     `execution/execute/entry_authority_tests.rs`, 2 each;
   - `function/object.rs`, `function/iter_terminal.rs`,
     `execution/receiver_domain.rs` and
     `compile/warnings/tests.rs`, 1 each.

   No source is missing. `validate_manifest` in
   `rune/tools/xtask/src/miri.rs` refuses any stale pin with
   "fixture changed", and every entry point calls it: the manifest
   check, the task list and the preparation. So
   `xtask verify --suite miri` and the manifest checks, `--suite all`
   included, stop before running anything. All 98 selectors still
   resolve to exactly one test, and the six ignored bits agree with
   the Miri listings of the 0458 candidate (Codex, chatd 52756).
2. Nothing in the final notices. None of the 113 checks of 0458's
   complete final runs Miri. The `package-xtask` check runs xtask's
   own tests in every final, and they read the committed manifest
   and validate its coverage, but no check validates its file
   hashes: the retired-path test substitutes synthetic fixture
   paths and hashes. The same
   48 pins were already stale before 0453 (4971151f), and 0454
   Decision 4 deliberately kept them. All 48 old digests reproduce
   at 3930b1cb4 with the sources under their `experimental_core`
   paths, so every stale file has a reviewable diff from the bytes
   it was pinned at. The record's `baseline` field, f0baf933, is
   historical metadata and does not reproduce all the pins.
3. Every row name and every coverage group key starts with one of
   20 record codes: `s1-object_field_into_own_slot-row-0`,
   `c18b3a-native_provider_is_revalidated_before_execution`,
   `o1-object-0`. Without the code, the 98 row names and the 78
   group keys stay unique, but some no longer say what they test,
   such as `object-0`, `arguments` and `filter-3`. No tracked file
   outside the manifest names them, but they become task IDs,
   trace and result file names and receipt groups. Tasks run in
   descending estimate order and then by ID, and a group's clock
   starts when its first row is admitted, so renaming can reorder
   rows with equal estimates.
4. `Context::c13_insert_raw_fixture`, a test-only helper in
   `compile/context.rs`, an RE input, is named after a record code.
   It has ten callers in seven files. Four of the callers are in
   `missing_method_tests.rs` and `self_receiver_tests.rs`, which
   five stale rows pin whole. 0458 Decision 1 left it, and those
   pins, to this record.
5. The two `retired` keys are spelled under `experimental_core`
   and mapped through row 0 of the module paths, so the check
   refuses a retired fixture under either module name.
   `ci/data_consumers.json` caps `miri.json` at 56,530 bytes; it
   has 55,298.
6. The full Miri suite needs a signed HEAD. `xtask verify` always
   runs formatting and Clippy first, Clippy runs
   `tools/xtask/column/records.py`, which calls the preflight
   without `--development`, and the runner clears
   `RNX_FINAL_DEVELOPMENT`; the subject check requires a signature.
   The manifest checks alone run on an unsigned candidate.

The other xtask manifests are current: the AWFY references
resolve, `measure-checks` records current digests and pins its
counts, and `native.json`'s export pin and its 65 nested file
hashes match.
The supplemental manifest still selects stable 1.98.1 in its
`run.py`; that is outside this record.

## Decision

1. One record. One commit makes the changes of Decisions 2 to 6.
   It changes `compile/context.rs`, so the identities change once.
2. Whole-file pins stay. A pin on the whole file makes a reviewer
   look at the shared helpers, imports and `cfg`s around a row's
   test, which a hash of the test item alone would miss; the
   listing proves only that the selector resolves.
3. Every final checks the real manifest. An ordinary, non-ignored
   test in `rune/tools/xtask/src/miri.rs` validates the committed
   manifest against the real Rune root, so `package-xtask`, which
   every final already runs without the nightly toolchain, fails on
   a stale pin, a broken coverage group or a resurrected retired
   fixture. The synthetic tests stay, with their historical and
   mapped retired-path refusals and the stale-byte fault.
4. The 48 stale pins take the SHA-256 of the candidate's formatted
   bytes, as do the pins of any other source the change touches.
   The other pins stay. Each stale row's source is reviewed as its
   diff from `3930b1cb4:rune/<fixture_source>`, with `execution/`
   read as `experimental_core/` where the path has it, to the
   candidate; that historical source is claimed for the 48 stale
   rows only. Where `miri_rows!` generates a row's test, as for 14
   of the 18 rows of `native_dispatch_tests.rs`, the review records
   the row's mapping, its shared case helper and its data
   separately: a row's wrapper can be unchanged while its case
   helper changed.
5. Rows and groups say what they test. Each row name and each
   group key loses its record code and takes a name, through a
   reviewed one-to-one map, that says what the row tests, from its
   selector and its test's documentation, or its implementation
   where it has none; where the name without its code already says
   that, it stays. The form stays: ASCII letters, digits, `-` and
   `_`, and a row of a multi-row group keeps its `-row-N` suffix.
   No new name equals a runner label such as `prepare`,
   `rustc-identity` or `miri-identity`, and none carries `stock`:
   where a row compares with the legacy VM, its name says
   `legacy`. Terse names such as `object-0` or `filter-3` take
   short descriptive names, not their full selectors, so the
   manifest stays under its cap. Selectors, ignored bits,
   labels, group membership, bounds, the toolchain and the features
   do not change. The rows of a group stay adjacent in the sorted
   task list, and the Results compare that order before and after;
   worker starts can still interleave. Receipts already
   written keep their names. The manifest stays under its 56,530
   byte cap; the cap does not rise.
6. `c13_insert_raw_fixture` becomes
   `insert_native_fn_by_hash_for_test`, at its declaration and its
   ten callers. Its display label `"C13 raw fixture"`, which the
   diagnostic for a conflicting function shows, stays, as a literal
   under 0458 Decision 8.
7. The two retired keys and their row 0 mapping stay exactly.
8. Identities change; nothing else in the product does.
   `tools/identity/inputs.tsv` stays byte-identical, and
   `compile/context.rs` is the only RE file whose contents change.
   The installed `rnx` changes because it embeds the identities;
   the Results report which other components change bytes. Every
   listing keeps its names and counts, except that each listing
   that includes xtask's tests gains exactly the new test of
   Decision 3.
9. The record runs the whole Miri suite once, on an idle nano, on
   the signed implementation, because of Problem 6: after review
   and signing, and after checking that the signed commit has the
   reviewed tree and parent, `xtask verify --suite miri` runs with
   its default workers, seven at 28 CPUs, into a new output
   directory, with HEAD unchanged, before the final. All 98 rows
   in the 78 groups must pass. The rows' estimates, a quarter of
   each first bound, sum to 48,150 worker-seconds, about 115
   minutes, plus formatting, Clippy and preparation. Seven workers
   at the supplemental 5 GiB allowance plan for 35 GiB; that is an
   allowance, not a measured peak, and nano has about 61 GiB and
   no swap. The run is not part of the final. If it fails, the
   candidate does not go to the final.
10. Hosts. Nano builds, gates, runs the corpus, the Miri suite and
    one complete final, the record's only final. No timing beyond
    the gate's counts. The docs successor runs before publication.
11. Following records stay as 0458 Decision 12 set them, numbered
    when planned: identity-input paths and public spellings, with
    `execution::d1_message`; the built-in CLI's `stock` names;
    legacy VM retirement.

## Controls

1. Map. Before any edit, Codex writes, on c1a803ac, the map of the
   98 row names and 78 group keys with each new name's source, the
   ten caller sites, every pin to refresh with its source's diff
   from 3930b1cb4 (stat and hash) and, per stale row, whether its
   selected test changed, with generated rows' mapping, case helper
   and data reviewed separately, the predicted manifest size, and
   the old and new sorted task order. Both reviewers accept it, and the Results cite
   its hash. The candidate's delta from its plan is the map
   applied, the new test and the refreshed pins.
2. Exclusions. `tools/identity/inputs.tsv`, `native.json`, the
   other xtask manifests, the supplemental manifest,
   `CONTROLS.txt` and the witness are byte-identical. A JSON
   comparison of `miri.json` shows only the renamed names and keys
   and the refreshed pins; every selector, ignored bit, label,
   membership, bound, the toolchain, the features and the retired
   keys are equal. `compile/context.rs` is the only changed RE
   file.
3. Manifest check. The new test passes on the candidate.
   Overlaid on c1a803ac, it fails with "fixture changed". In a
   scratch copy of the candidate, rebuilding the focused test after
   each change to the embedded manifest, a stale byte in a pinned
   source, one member removed from a multi-row group, a group with
   an unknown row and a resurrected retired fixture each make it
   fail with its own reason.
4. Naming. The recount equals the committed baseline, is no larger
   than c1a803ac's, and passes against c1a803ac.
   `naming.exceptions.tsv` is empty.
5. Compilation and discovery. Every configuration the final builds
   for a touched package compiles, and so does the pinned Miri
   configuration, with dependency info covering every touched Rust
   file. Every listing the final runs, and the ordinary and ignored
   Rune Miri listings, are identical on both sides in names, counts
   and ignored status, except that each listing that includes
   xtask's tests gains exactly the new test, by its exact name.
   The manifest checks pass on the unsigned candidate.
6. Miri. Decision 9's run passes all 98 rows in 78 groups on the
   signed implementation. The Results give the command and cite a
   hashed table of each group's elapsed time, from its rows'
   earliest start to their latest end in the process receipts;
   task timestamps include the shared preparation.
7. Identities. The installed engine, helper, runner and worker
   identities reproduce independently, match every interface that
   exposes them, and all four differ from c1a803ac's.
8. Gate. Per-record rows against c1a803ac and cumulative rows
   against the anchor are scored with the ordinary bands under the
   0453 approval, with the anchor capture from cache. Each
   per-record difference is attributed by phase and dispatch in
   the Results. No band is widened.
9. Subjects and final. `ci/commit_subjects.py --development`
   passes on the unsigned candidate, and the ordinary check on the
   signed history. The corpus passes in both modes. One complete
   final on nano passes, and the docs successor runs on the signed
   Results before the push.
