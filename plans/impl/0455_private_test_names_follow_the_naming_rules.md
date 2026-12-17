# Implementation plan 0455: Private test names follow the naming rules

Plan:
plans/adr/0455_private_test_names_follow_the_naming_rules.md.

## Steps

1. Rename map on the published base 2268e3ea, read-only, handed
   over for review before any edit. It lists every declaration site
   and use by file and line, with owner, kind, old name and new
   name, and a per-site replacement where one name has several
   sites. A key can stand for several declarations: the 329
   shortlisted keys are 360 declarations. The map also lists:
   - each excluded file and owner with its reason (Decisions 1
     and 2);
   - the touched-file STYLE fixes, by file and line, including
     STYLE-only renames and diagnostics;
   - the expected surviving baseline keys with their counts, by
     component;
   - the predicted test names that change, per test binary,
     configuration and Python suite.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the STYLE fixes in touched files and the baseline recount. On
   nano: formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, and the measurement cases pass.
3. Controls 1 to 4 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output
   hashes kept for the Results. Control 4 compares the actual
   listings with the map's predictions.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check.
5. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. Private names in test code that nothing outside
their file pins now follow the naming rules. One commit renamed
439 naming-debt keys and edits 163 files. The baseline fell from
4,606 keys in 453,536 bytes to 4,167 keys in 420,495 bytes. No
`stock` or `legacy` name changed, and no path moved. The product
did not change: the four identities equal 2268e3ea's, and against
2268e3ea the gate counted every row the same. The first signed
candidate failed its final on code the rename map had missed; a
replacement fixed it.

The rename map (Step 1) in its final version has the ID 0106163f,
the SHA-256 of its `SHA256SUMS`. Of its three versions, both
reviewers accepted the second and the third before each was
applied. It lists 2,078 replacements in 163 files:
- 439 keys leave the baseline: 473 occurrences at 471 declaration
  sites. 327 of the 329 shortlisted keys joined, with 358 of their
  360 declarations. The other two are locals in `rune-alloc`'s
  `btree` tests, which Decision 2 excludes as vendored code. The
  full inventory added 112 keys, among them three in the
  handwritten test driver `adapters/polars/tests/generated.rs`.
  The generator's output stays excluded.
- By component: `old` 162, `new` 125, `tmp` 58, `fresh` 49,
  `temp` 22, `temporary` 8, `v2` 6, `shim` 4, `v1` 3 and `v3` 2.
  No test-code `tmp` key remains.
- 51 STYLE.md section 1 fixes in the touched files: 12
  declarations, five of them test names, 11 uses, two format
  captures, 19 comments and seven diagnostics. Public names such as
  `rnx_final::catalogue` and `ErrorKind::Cancelled`, data keys and
  wire labels keep their spelling.
- 90 functions and types were renamed. Seven of them held naming
  debt, and all of it left. An owner that holds a `stock` or
  `legacy` key keeps its name.
- Candle's `adapters/candle/src/text/generate.rs` waits for a later
  record. Its required STYLE fix is a British spelling in a
  production diagnostic, which Decision 5 rules out here. The test
  names selected by `tools/column/constant_data_miri.json` and
  `tools/column/entry_admission_miri.json` keep their names.

Review changed two names before any edit. In
`tools/final/tests/pylist.rs` the loop binding `new` became
`planted_text`, not `replacement`, which the closure inside the
loop already declares. The test at `predecode.rs:904` became
`cache_preparation_refuses_the_finish_scratch_budget`, which says
which scratch the budget covers.

The first signed candidate, 3324f1c9 from map version a5f48401,
failed FINAL-v1 at the `cross` stage after 2,430 s (RESULT
3970c6ec). The map renamed the private helper `write_new` to
`write_exclusive` where `src/verification/mod.rs` and
`src/verification/census.rs` declare it. It missed the imports
and five calls in the child modules `host_paths.rs` and
`census/module_trees.rs`, because it searched for uses only in
files that held a key of their own to rename; each of those two
holds only a `stock` key. All eleven touched files under
`src/verification/` compile only in the root crate's
cross-verification test target, which the `cross` stage builds
from a private manifest. No check
before the final built that target, and it has no test listing,
so Control 4 could not see it either. The last map version added
the seven sites, and the replacement differs from 3324f1c9 in
exactly those seven lines. Two checks were added before signing:
- A compile-only build of every configuration the final builds
  for each package with a touched file: 55 builds derived from the
  final's 129 commands, including the `cross` manifest, with no
  test run. The compiler's dependency files list every touched
  Rust file in at least one build, 139 of 139, and the eleven
  under `src/verification/` in the cross-verification target
  (`coverage/RESULT.json` f9ecbbf2).
- Each touched Python file compiled and each touched shell script
  parsed under `sh -n` and `bash -n`, 12 of each.

Controls on the replacement, unsigned a115749c:
- Control 1. The candidate's delta from the plan modifies 164
  files: the 163 of the map and the baseline. Each reviewer
  replayed the map on the 2268e3ea blobs. 122 files equal the
  candidate byte for byte and 28 differ only in whitespace. The
  other 13 differ by 13 trailing commas and four brace pairs, which
  rustfmt adds when a renamed line wraps. No owner with an excluded
  key changed its name.
- Control 2. No path was added, moved or deleted. No changed file
  is an identity input, a recipe input, a 0453 frozen record, a
  Miri fixture, a census source or a generated file (`scope.json`
  6d763f07).
- Control 3. The recount at the candidate equals the committed
  baseline and the map's predicted survivors byte for byte, and it
  passes against 2268e3ea. Every surviving key keeps its owner and
  count. `naming.exceptions.tsv` is empty. Test-code keys fell
  from 1,503 to 1,064.
- Control 4. Both sides were listed in their own build
  directories: 10,902 names in 264 listings of test binaries,
  configurations and Python suites, 816 of them ignored. The 92
  changed entries are exactly the map's predictions, 58 distinct
  names (41 Rust, 17 Python). Every other name, count, filter and
  ignored status is equal, and so are the seven root doctests
  (`discovery/RESULT.json` dc0aea01). The six files the control
  names are unchanged.
- Control 5. The installed engine, helper, runner and worker
  identities equal 2268e3ea's, which 0454 published
  (`identity/manifest.json` 37b6a689). The engine, file helper and
  runner the gate built are byte-identical on both sides.
- Control 6. See the gate, below.
- Control 7. `ci/commit_subjects.py --development` passed on both
  unsigned candidates, and the ordinary check on the signed plan
  8b636858 and on both signed candidates. See the corpus and the
  finals, below.

Checks before hand-off, on nano. On the first candidate:
formatting, Clippy in all four Rune feature sets, the guard's and
the tools' tests, the final's controls, the preflight,
`python-list`, the Python controls, the Candle, Polars, project,
Jupyter and Hegel checks and the affected library tests passed.
The four Rune library configurations passed 649 legacy, 2,073
execution-serde, 2,431 native and 2,401 optimized tests, and the
root library 440. On the replacement, which changes only code in
the cross-verification target: the compile-only builds above,
including Clippy in the four Rune feature sets, formatting, the
preflight, the guard, the tab checks and `python-list`. On the
first candidate the `measure-checks` wrapper's preflight
recounted the baseline and passed the Python tests, then stopped
at `ci/commit_subjects.py`, which refuses an unsigned HEAD. As in
0454, both unsigned candidates instead ran all 155 measurement
cases in 47 files directly with the suite's own commands, timeout
and counts, and passed (`cases/RESULT.json` 007c682a and
1de3cb78).

The gate, on nano, for the replacement: all 32 per-record rows
against 2268e3ea and all 32 cumulative rows against the anchor
48fe3b15 pass under the 0453 approval, with the anchor capture
3871a447 from cache, no recapture and no timing (RESULT 8ea05dbe).
Every per-record row is equal in W and T, in every phase and in
dispatch, including the stack query (`gate-review.json`
1d14c7d0). The corpus passed all 118 programs in each mode against
that gate (CORPUS c88c997f).

One setup error stopped a step on the first candidate before any
measurement. Its first fixed-route stage ran without the pinned
loader cache fc9c9600 in its isolated checkout and stopped before
the first dispatch capture. The exact cache, checked at both ends,
was restored, and the stage ran once more into a new output
directory. Only that run measured.

The signed replacement 890ba676 has the tree of a115749c
(5ba356ac). The complete final on nano, FINAL-v2 on the signed
890ba676, passed all 113 checks in 3,522.2 s (RESULT 4f683759).

Follow-ups, unnumbered:
- Decision 7's records, in order: record-named live Rust test
  files and selector-bound helpers; identity-input paths and
  public spellings, with Candle's `generate.rs`; the built-in CLI's
  `stock` names; legacy VM retirement.
- The follow-ups of 0453 and 0454 stay open: isolated tests for
  the twelve uncovered column-primitives definitions, the reader
  inventory, the 48 stale Miri hashes, retiring dual-layout support
  and the map, and downstream import updates at the next pin bump.
