# Implementation plan 0456: Test names say what they test

Plan: plans/adr/0456_test_names_say_what_they_test.md.

## Steps

1. Rename map on the published base 0e359b8a, read-only, handed
   over for review before any edit. It lists every declaration site
   and use by file and line, with owner, kind, old name and new
   name, and a per-site replacement where one name has several
   sites. The map also lists:
   - the five moves, with their old and new paths, module
     declarations and Cargo target names;
   - the five selector entries of Decision 3, with their files and
     lines;
   - every record-numbered name that stays, with its Decision 2 or
     Decision 4 reason;
   - the touched-file STYLE fixes, by file and line, including
     STYLE-only test renames such as the one at
     `tests/repl.rs:305`;
   - the expected surviving baseline keys with their counts, by
     component;
   - the predicted target and test names that change, per test
     binary and configuration, including the REPL tests with
     `test-support`.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the five moves as Git renames, the STYLE fixes in touched files
   and the baseline recount. On nano: formatting, Clippy, the
   guard's and the tools' tests, the preflight,
   `ci/commit_subjects.py --development`, the final's controls and
   `python-list`, the affected library tests and the measurement
   cases pass. A compile-only sweep of every configuration the
   final builds for a touched package, with dependency info, covers
   every touched Rust file, and the REPL tests compile with
   `test-support` (Control 5).
3. Controls 1 to 6 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output
   hashes kept for the Results. Control 6 compares the actual
   listings on both sides, the REPL's with `test-support`
   included, with the map's predictions, and resolves each changed
   selector in its own binary and configuration on both sides.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check.
5. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. Test files, modules and tests named after records
now say what they test. One commit makes 129 substitutions in 30
files and moves five files, three of them with no content change.
The baseline fell from 4,167 keys and 4,306 occurrences in 420,495
bytes to 4,162 keys and 4,301 occurrences in 420,003 bytes. No
identity input, `stock` or `legacy` name, frozen witness or Miri
fixture changed. The product did not change: the four identities
equal 0e359b8a's, the gate pair's engine and installed `rnx` are
byte-identical to 0e359b8a's, and the gate counted every row the
same.

The rename map (Step 1) has the ID 86230b1c, the SHA-256 of its
`SHA256SUMS`. Both reviewers accepted its only version before any
edit. It lists 129 substitutions:
- 84 declarations: 77 functions, two module declarations and the
  five variants of a local `Layout` enum, which now name the
  layout, not the record (`Single0406` became `SingleStage`).
- 15 direct uses, 18 selector entries, 11 ignore descriptions and
  one comment. The two `plants_0451` functions are different
  functions and have separate replacements.
- The five moves of Decision 1. Three Cargo test targets change:
  `adr_0407_controls` became `direct_test_execution`,
  `adr_0409_controls` became `two_phase_scheduling` and
  `schedule_0334` became `schedule_replay`. Two Rune modules
  change and keep their library target: `matrix::filtered_0451`
  became `matrix::sum_if`, and `iterator::tests::terminal_0451`
  became `iterator::tests::sum_if_terminal`. The `stock_values`
  test in that file keeps its name, and its key moves with the
  file and keeps its owner.
- The five Decision 3 names, with their selectors: three
  `tools/final/CONTROLS.txt` rows and the two `tools/column`
  inventory entries. Their five baseline keys, two `fresh` and
  three `new`, left.
- Two STYLE.md section 1 fixes in `tests/repl.rs`, to the American
  spellings "canceled" at line 305, which renames a test, and
  "behavior" at line 581. The REPL's `gate_00NN_` test prefixes
  were dropped.

The touched files are the 30 with substitutions, three files that
only move (`adr_0409_controls.rs`, `schedule_0334.rs` and
`terminal_0451.rs`) and the baseline. The map's README counted
them differently; the hand-off corrected the count, and the map
itself was not changed. Of the 92 record-numbered Rust test paths
the final lists, 78 change and 14 stay: the five RE tests, one
`stock` test and eight retired-list tests, which are data-keyed.
The six RE declarations, data-keyed numbers, case and witness
names, decision references and scratch labels stay under
Decisions 2 and 4.

One review suggestion was not taken. Claude noted that
`callback_result_struct_is_registered_before_the_next_entry` drops
the setup "from an earlier member" that the old name carried, and
left it to Codex and Gemini, since taking it would change the
accepted map. Codex kept the name as reviewed.

Controls on the candidate, unsigned 7638a848:
- Control 1. The candidate's delta from the plan c2d3e427 changes
  34 files: the 33 of the map and the baseline. Gemini and Claude
  each replayed `sites.tsv`, `moves.tsv` and the expected
  baseline on the base blobs. All 34 files equal the candidate
  byte for byte, and every site matched at its recorded line and
  column.
- Control 2. With `-M50%`, Git reports the five moves as renames,
  R098 for `filtered_0451.rs` (its module-local names changed),
  R099 for `adr_0407_controls.rs` and R100 for the other three,
  and no add or delete.
- Control 3. No changed path, on either side of a move, is an
  identity input, a recipe input, a 0453 frozen record, a Miri
  fixture, a census source or a generated file (`scope.json`
  9e0c3b6b). `tools/identity/inputs.tsv` is unchanged.
- Control 4. The recount equals the committed baseline and the
  map's predicted survivors byte for byte, and the guard passes
  against 0e359b8a at 4,162 keys. `naming.exceptions.tsv` is empty.
  No key changes owner.
- Control 5. A compile-only build of every configuration the final
  builds for a touched package, 56 in all with the private
  cross-verification target and the REPL tests with
  `--features project-sources,test-support`, passed. The
  compiler's dependency files list all 30 touched Rust files, the
  three session files among them in the cross-verification target
  (`coverage/RESULT.json` 9a4255e7). The two inventories and
  `CONTROLS.txt` parse.
- Control 6. Both sides were listed in their own build
  directories. Each side had 10,929 names in 265 listings in 31
  groups, including the 27 REPL tests with `test-support`, and 816
  of the names were ignored on each side. The changed rows are
  exactly the map's 212 predictions: 85 distinct test paths and 33
  rows where only the target changes. Every other name, count and
  ignored status is equal, and so are the 68 extra filtered
  subsets and the seven root doctests (`discovery/RESULT.json`
  a5ae1c58). All 34 selector pairs resolve to exactly one test on
  each side, with the same ignored status: the three
  `CONTROLS.txt` rows, the two inventory entries in each of three
  Rune configurations, the ignored direct-execution child helper
  and twelve ignored packed workers in the native and optimized
  configurations (`selectors.json` d649cf06). Claude re-ran all 68
  listings against the same binaries. The `cfg_attr(miri, ignore)`
  line of the constant-data test is unchanged. `native.json`, the
  xtask Miri manifest `miri.json`, `ci/data_consumers.json`,
  `measure_checks.rs` and the fixed-route policy are unchanged.
- Control 7. The installed engine, helper, runner and worker
  identities equal 0e359b8a's (`identity/manifest.json` bf925d60).
  See the gate, below.
- Control 8. `ci/commit_subjects.py --development` passed on the
  unsigned candidate, and the ordinary check on the signed plan
  c2d3e427 and the signed 3b3a5c23. See the corpus and the final,
  below.

Checks before hand-off, on nano: formatting, Clippy with no added
warnings, the guard's, xtask's and the final's tests and
controls, the preflight, `python-list` and the affected library
tests passed. The Rune library passed 649 legacy, 2,073
execution-serde, 2,431 native and 2,401 optimized tests, the root
library 440, the REPL 26 and the REPL with `test-support` 27. The
final's controls passed 447 tests. All 155 measurement cases in 47
files passed with the suite's own commands
(`cases/RESULT.json` dd6700f9). Two control launches stopped
first on setup errors in Codex's commands and ran again on the
same commit: an exported `CARGO_TARGET_DIR` changed the
scheduler's reported resource path for `python-list`, and the next
launch lacked `RNX_VALGRIND_ROOT`.

The gate, on nano: all 32 per-record rows against 0e359b8a and all
32 cumulative rows against the anchor 48fe3b15 pass under the 0453
approval, with the anchor capture 3871a447 from cache, no
recapture and no timing (RESULT 87b103e4). Every per-record row is
equal in W and T, in every phase and in dispatch
(`gate-review.json` 34fd025d). The corpus passed all 118 programs
in each mode against that gate (CORPUS 08744da4).

The signed 3b3a5c23 has the tree of 7638a848 (800551af). The
complete final on nano, FINAL-v1 on the signed 3b3a5c23, passed
all 113 checks in 3,547.3 s (RESULT 4093ba76).

Follow-ups, unnumbered:
- Decision 8's records, in order: record codes under RE parents
  and in the native subtree; names bound to frozen witnesses and
  contracts; the Miri fixture files; identity-input paths and
  public spellings; the built-in CLI's `stock` names; legacy VM
  retirement.
- The follow-ups of 0453 and 0454 stay open: isolated tests for
  the twelve uncovered column-primitives definitions, the reader
  inventory, the 48 stale Miri hashes, retiring dual-layout support
  and the map, and downstream import updates at the next pin bump.
