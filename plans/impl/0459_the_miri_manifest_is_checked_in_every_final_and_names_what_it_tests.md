# Implementation plan 0459: The Miri manifest is checked in every final and names what it tests

Plan: plans/adr/0459_the_miri_manifest_is_checked_in_every_final_and_names_what_it_tests.md.

## Steps

1. Map on the published base c1a803ac, read-only, handed over for
   review before any edit. It lists:
   - each of the 98 row names and 78 group keys, old and new, with
     the selector and the test documentation or implementation each
     new name comes from;
   - the declaration and ten caller sites of
     `c13_insert_raw_fixture`, by file and line;
   - every pin to refresh. For the 48 stale rows, the source's diff
     from `3930b1cb4:rune/<fixture_source>`, with `execution/` read
     as `experimental_core/` where the path has it, to the
     predicted candidate (stat and hash), and whether each row's
     selected test changed; for rows that `miri_rows!` generates,
     the row's mapping, its case helper and its data separately;
   - the predicted manifest and its size against the 56,530 byte
     cap;
   - the sorted task order on the base and as predicted, by
     estimate and ID, with every change marked and each group's
     rows adjacent;
   - the changed RE files and the expected naming baseline.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the new manifest test and the refreshed pins. On nano:
   formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, the affected library tests and the
   measurement cases pass. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file, and the pinned
   Miri configuration compiles and lists.
3. Controls 1 to 5 on the exact unsigned candidate, with the
   manifest checks, then the identities, the gate and the corpus on
   nano, with commands and output hashes kept for the Results.
   Control 3 overlays the new test on the base's manifest and
   sources, and runs its four faults in a scratch copy.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of every per-record
   gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. Control 6 on the signed implementation, once, on an idle nano:
   `xtask verify --suite miri` into a new output directory with
   HEAD unchanged, and the hashed table of group times.
7. One complete final on nano, then Results.

## Results

Outcome: accepted. The Miri suite runs again: all 98 rows in 78
groups passed on the signed implementation. Every final now checks
the manifest's pins, because `package-xtask` runs a new ordinary
test that validates the committed manifest against the real
sources. The 48 stale pins took the candidate's bytes, after a
review of each source's diff from the bytes it was pinned at. Every
row name and group key lost its record code, and 35 rows took a
name that says what they test. `c13_insert_raw_fixture` became
`insert_native_fn_by_hash_for_test`. As Decision 8 expected, the
identities changed and the installed `rnx` changed bytes; the
engine and the bare helper stayed byte-identical, and the gate
counted every per-record row the same.

The map (Step 1) has the ID cd1feff5, the SHA-256 of its
`SHA256SUMS`. Gemini and Claude accepted it before any edit, and
the candidate applies it unchanged:
- The 20 record codes left all 98 row names and 78 group keys. For
  63 rows and 44 groups, the name without its code already said
  what it tests, and stays. The other 35 rows, in 34 groups, take
  names from their selectors, or for four rows their tests'
  implementation, such as `o1-object-0` to
  `rust-object-iteration-order`, `c17b-arguments` to
  `object-argument-types-leases`,
  `c17e-filter-3` to `filter-map-into-iter-types` and
  `c18b1-missing-2` to `missing-method-preflight`. Three rows that
  compare with the legacy VM say `legacy`:
  `c18b3a-callable_split_remains_a_compile_time_refusal` became
  `legacy_accepts_callable_split_engine_refuses`, and the two rows
  of `native_string_function_argument_errors_match_stock` became
  `native_string_function_argument_errors_match_legacy`. No name
  carries `stock` or equals a runner label.
- The manifest grew from 55,298 to 55,494 bytes, 1,036 under its
  56,530 byte cap, which did not rise.
- In the sorted task order, 93 of the 98 rows change rank and five
  keep it. Each group's rows stay adjacent, in member order
  (`order.tsv` 3c9dedf3).
- `c13_insert_raw_fixture` is renamed at its declaration and its
  ten callers, 11 sites in eight files. Its display label
  `"C13 raw fixture"` stays.

The pins. The 48 stale pins over 13 files take the SHA-256 of the
candidate's bytes; the other 50 pins stay. The five stale rows in
`missing_method_tests.rs` and `self_receiver_tests.rs` cover the
two pinned files that the rename edits, so no current pin had to
change. Each stale source was reviewed as its diff from
`3930b1cb4:rune/<fixture_source>`, with `execution/` read as
`experimental_core/` where the path has it, as 10 of the 13 do, to
the candidate. Of the 34 directly selected test items, 22 are
byte-identical to the pinned bytes and 12 changed. The 14 rows
that `miri_rows!` generates keep their mappings and data; nine
mixed-provider rows among them share a case helper that changed.
The line counts of these diffs are Git's (`diffstat.tsv`
dd09e24d). The map's `sources.tsv` used difflib, which counts one
more line on each side for `admission.rs` and `iter_terminal.rs`.

Controls on the candidate, unsigned 4906b081:
- Control 1. The candidate's delta from the plan 136205ad is the
  map applied, the new test and the refreshed pins: ten files.
  The eight Rust files and `miri.json` (9ff5ab7f) are
  byte-identical to the map's predictions, and `miri.rs` adds only
  the eight-line test
  `miri::tests::committed_manifest_matches_fixture_sources`
  (`test.diff` 3a36839f). Claude and Gemini each checked.
- Control 2. `tools/identity/inputs.tsv`, `native.json`, the other
  xtask manifests, the supplemental manifest, `CONTROLS.txt` and
  the witness are byte-identical. By JSON comparison, `miri.json`
  changes only the renamed names and keys and the 48 pins; every
  selector, ignored bit, label, membership, bound, the toolchain,
  the features and the two retired keys are equal; Claude repeated
  that comparison through the map. `compile/context.rs` is the
  only changed RE file (`scope.json` f25345a0).
- Control 3. The new test passes on the candidate. Overlaid on
  c1a803ac, it fails with "fixture changed:
  crates/rune/src/function/object.rs". In scratch copies, each
  rebuilding the focused test and running it alone, a one-byte
  comment edit in `object_slot_alias.rs` fails with "fixture
  changed" for that file, a member removed from the three-row
  `object_field_into_own_slot` group with "omitted witness row", a
  member replaced by an absent row with "missing witness row", and
  a resurrected `constructors/retained_sites.json` with "retired
  fixture resurrected" (`faults/RESULT.json` aa2709c3). Every
  complete final runs this test: `package-xtask` runs
  `cargo test --all-targets --all-features` on xtask.
- Control 4. The recount equals the committed baseline byte for
  byte, at 4,153 keys and 4,292 occurrences in 419,426 bytes, the
  same as c1a803ac's, and the guard passes against c1a803ac.
  `naming.exceptions.tsv` is empty.
- Control 5. A compile-only build of every configuration the final
  builds for a touched package, 56 in all with the extra REPL
  build, passed, and the compiler's dependency files list all nine
  touched Rust files (`coverage/RESULT.json` 0d6f0d10). Each side
  has 265 listings across 31 groups, with the extra REPL
  test-support listing; they went from 10,929 to 10,930 entries,
  816 ignored, and the one addition is the new test in
  `package-xtask`. All 68 filtered subsets and the seven default
  doctests are unchanged (`discovery/RESULT.json` 0a464845). The
  pinned Miri configuration (nightly-2026-09-01) compiled and
  listed 1,438 tests, 246 ignored, identically on both sides; each
  of the 98 selectors matches exactly one test, six of them
  ignored (`miri/RESULT.json` 9f43fd6b). The manifest checks,
  `--suite miri` and `--suite all` with `--check-manifests`, passed
  on the unsigned candidate (2416d5e6, 8d75d03c).
- Control 6. See the Miri run, below.
- Control 7. The installed engine, helper, runner and worker
  identities reproduce independently, match every interface that
  exposes them, and all four differ from c1a803ac's
  (`identity/manifest.json` dba9acad). In bytes
  (`identity/components.json` 382a661e), the installed `rnx` went
  from 4cd74038 to daac6406. The engine stayed 13fb0150 and the
  bare helper 7fff618d; their identities changed because
  `compile/context.rs` changed. The worker's ready ID went from
  24f3077b to 60d0c308.
- Control 8. See the gate, below.
- Control 9. `ci/commit_subjects.py --development` passed on the
  unsigned candidate, and the ordinary check on the signed plan
  136205ad and the signed 75bf6db7. See the corpus and the final,
  below.

Checks before hand-off, on nano: formatting, Clippy, the guard's 15,
xtask's 56 and the final's 447 tests and controls, the preflight,
`python-list` and the affected library tests passed. The Rune
library passed 649 legacy, 2,073 execution-serde, 2,431 native and
2,401 optimized tests and the four `embedding-inventory-doc`
tests, the root library 440, the REPL 26 and the REPL with
`test-support` 27 (`binding.json` 2172777e). All 155 measurement
cases passed (`cases/RESULT.json` 2ffb5c0d).

The gate, on nano: all 32 per-record rows against c1a803ac and all
32 cumulative rows against the anchor 48fe3b15 pass with the
ordinary bands under the 0453 approval, with the anchor capture
3871a447 from cache, no recapture and no timing (RESULT 51094667).
No per-record difference needed attribution: every row is equal in
W and T at both sizes. The whole inner count, gross dispatch, the
stack query and net dispatch are equal in W and T for every case
in both modes, and with native on, so are setup and execution
(`phase-delta.tsv` 57eb1561). No inner function's self count
changed (`function-delta.tsv` 0746f223). The corpus passed all 118
programs in each mode against that gate (CORPUS 2cda9cf4).

The signed 75bf6db7 has the tree of 4906b081 (3db51689) and the
plan 136205ad as its parent; Claude checked both before the Miri
run.

The Miri run (Control 6), on an idle nano, from a fresh clone at
the signed 75bf6db7:
`cargo +1.100.1 run --offline --locked -p xtask -- verify --suite miri --out <new directory>`.
It passed formatting, Clippy and all 98 rows in 78 groups with the
default seven workers (RESULT 59ddc917). Its `SOURCE.json`
(d8406b74) records HEAD 75bf6db7 and a clean tree, and HEAD was
unchanged afterward. The run took 47 minutes, of which the Miri
suite took 2,687.6 s and its shared preparation 28.4 s. The 98
rows used 17,729 worker-seconds, 37% of the 48,150 that Decision 9
estimated from the first bounds. The whole run peaked at 23.4 GiB
of memory, under the 35 GiB allowance. In the table of group times
from the process receipts (`groups.tsv` ae90cb45), no group
exceeded its bound; the slowest, the nine rows of
`mixed_providers`, took 941.7 s of its 3,600.

The complete final on nano, FINAL-v1 on the signed 75bf6db7,
passed all 113 checks in 3,570.2 s (RESULT a24a776c). Its
`package-xtask` check ran
`miri::tests::committed_manifest_matches_fixture_sources`, which
passed.

Follow-ups, unnumbered:
- Decision 11's records, in order: identity-input paths and public
  spellings, with `execution::d1_message`; the built-in CLI's
  `stock` names; legacy VM retirement.
- The supplemental manifest's `run.py` still selects stable
  1.98.1. The `baseline` field of `miri.json`, f0baf933, is
  historical metadata and does not reproduce all its pins.
- The follow-ups of 0453 and 0454 stay open, except the 48 stale
  Miri pins, which this record refreshed: isolated tests for the
  twelve uncovered column-primitives definitions, the reader
  inventory, retiring dual-layout support and the map, and
  downstream import updates at the next pin bump.
