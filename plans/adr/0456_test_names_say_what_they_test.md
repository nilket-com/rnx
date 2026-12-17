# ADR 0456: Test names say what they test

Status: Proposed

Base: published 0e359b8a (ADR 0455).

## Problem

1. Five live Rust test files are named after records, not after
   what they test:
   - `tools/final/tests/adr_0407_controls.rs`;
   - `tools/final/tests/adr_0409_controls.rs`;
   - `tools/final/tests/schedule_0334.rs`;
   - `rune/crates/rune/src/execution/heap/packed_array/tests/matrix/filtered_0451.rs`;
   - `rune/crates/rune/src/modules/num/array/iterator/tests/terminal_0451.rs`.

   The first three are Cargo test targets named by their file
   stems, so the record number is in the target name. None of the
   five, and neither of the two
   parent modules that declare the Rune ones, is an identity input
   (Codex's read-only inventory, chatd 52420).
2. Inside live test code, record numbers also name tests, helpers
   and modules: the REPL's `gate_0003` to `gate_0068` tests in
   `tests/repl.rs`, the Rune `_0435` to `_0451` families, and
   `adr_0407_process_helper`, which a child process selects with
   `--exact`. Codex counts 92 distinct listed Rust test paths with
   a four-digit record number in the 0455 discovery listings, apart
   from upstream bug numbers: 64 in Rune, 19 in the REPL, eight in
   `tools/final/tests/deleted.rs` and one child-process helper.
   `gate_0068` in `tests/repl.rs` is not among them: it needs the
   `test-support` feature, and no configuration of the final builds
   the REPL tests with it. Six declarations in test code sit in RE
   identity inputs, five listed tests and one helper
   (`filtered_fixture_0451`, `metadata_0451`, `offsets_0447`,
   `fill_slices_0449`, `pair_offsets_0449` and `pair_unwind_0449`),
   in `execution/array_iter.rs` and
   `native_backend/boundary/{count_kernel,fill_kernel}.rs`.
3. 0455 left every test name that a selector names. Five of them
   carry `old`, `new` or `fresh` debt in files that are not
   identity inputs, and are selected only by the control ledger or
   by an inventory:
   - `tools/final/CONTROLS.txt` names three in its Rust column,
     in `tools/final/tests/evidence.rs` and
     `tools/final/tests/required.rs`;
   - `tools/column/constant_data_miri.json` names one in
     `execution/tests/frontend.rs`, and
     `tools/column/entry_admission_miri.json` one in
     `execution/domain/admission_tests.rs`. The final does not
     read these two inventories; `tools/column/miri_exact.py` runs
     them on request.
4. Short record codes (R1b, B1, P2, N1, D1c, C11c, S7a and others)
   name test modules and files under RE parents and in the gap-hunt
   subtree. Some are bound to the frozen witness
   `tools/final/tests/witness/rune-suite-recipes.json`, to
   `native.json` and to `ci/data_consumers.json` paths. The
   whole-file hashes of `rune/tools/xtask/manifests/miri.json` pin
   26 fixture files, nine of which hold test-name debt (0455
   Problem 3). Each of these needs its own controls.

## Decision

1. One commit moves the five files to names that say what they
   test, and changes their module declarations, their uses and the
   Cargo target names with them. The starting names (chatd 52420)
   are `direct_test_execution.rs`, `two_phase_scheduling.rs`,
   `schedule_replay.rs`, `matrix/sum_if.rs` and
   `iterator/tests/sum_if_terminal.rs`; the reviewed map settles
   them. The three `tools/final` files change their Cargo target
   names, and the two Rune files their module paths. Git records
   each move as a rename. Data and witness files
   that the moved files read, such as
   `tools/final/tests/witness/schedule-0334.tsv`, stay at their
   paths.
2. The same commit removes four-digit record numbers from the
   private names of live Rust test code: tests, helpers, modules
   and test-support items, with every use, module path,
   child-process selector, formatted worker name, `--exact` filter
   and ignore text. This includes four-digit names under the native
   and region short-code subtrees: the short-code prefix, such as
   `p2_tests::`, stays, and the four-digit part changes. A record
   number stays where it is data rather than a label:
   - where the test reads data keyed by that number, such as the
     retired lists in `tools/final/tests/deleted.rs` and the
     0293 fixture in `tools/final/tests/programs.rs`;
   - case IDs, data, contract and witness file names, frozen
     witness strings and historical `WITNESS_*` constants;
   - decision references such as the D3, D4 and D6 suffixes in
     `adr_0409_controls.rs`, and measurement names such as K1;
   - environment keys and scratch and data labels.
   An identifier that itself carries `stock` or `legacy` stays
   whole (0453 Decision 9). In a moved file only its module prefix
   changes, as for `terminal_0451::stock_values`.
3. The same commit renames the five selected names of Problem 3,
   with a name that says what each test checks, and changes their
   three `CONTROLS.txt` entries and two inventory entries with
   them, entry for entry. The other columns, the ignored flags and
   every other entry stay.
4. Out of scope, for the records in Decision 8:
   - every identity input, including the six names of Problem 2
     in RE files and the two `execution/domain.rs` names that
     `tools/column/session_collection_miri.json` selects;
   - short record codes themselves, and module and directory
     moves in the native, region and gap-hunt short-code subtrees.
     `native_backend/exec_tests.rs`'s
     `new_cases` family goes with the native subtree, so its P1
     name changes once;
   - names a frozen witness, `native.json`, `miri.json`,
     `ci/data_consumers.json`, `measure_checks.rs` or the
     fixed-route policy names; Miri fixture files; recipe inputs;
     generated, vendored and historical code; every `stock` and
     `legacy` name.

   The moved Rune file `matrix/sum_if.rs` keeps importing
   `filtered_fixture_0451` until that helper's own record.
5. 0455's rules carry over. A private owner is renamed only if
   every key inside it is renamed, so no key changes owner. A
   moved file keeps its keys through the guard's rename detection,
   with no key moving between files. STYLE.md section 1 applies to
   each touched file; if a required STYLE fix would break an
   exclusion, the whole file waits. The committed baseline is the
   recount at the candidate and only falls.
   `naming.exceptions.tsv` stays empty.
6. No product change. The commit changes no identity input, recipe
   input, frozen record, Miri fixture, census source or generated
   file, and moves no path but the five. The installed engine,
   helper, runner and worker identities equal 0e359b8a's, and the
   gate's per-record rows equal their base in W and T, in every
   phase and in dispatch. Test counts are unchanged, and the listed
   test and target names map one to one onto the base's through
   the reviewed map.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. Following records, in order, numbered when planned. They
   replace 0455 Decision 7's first item; its later items follow:
   1. record codes under RE parents and in the native subtree: the
      `native_backend` `{b1,p2,p2b,p3a,r1,w13}_tests` modules and
      `p2_tests/`, the `region` and `region/commit` short-code test
      modules, `execute/d1c_controls.rs`, the six RE names of
      Problem 2, the `new_cases` family and the two
      `execution/domain.rs` names. Their RE parents change all four
      identities, as in 0454;
   2. test names bound to frozen witnesses and contracts: R1b,
      through a narrow live-to-witness translation in the contract
      check with negative controls (the witness is never
      rewritten), whose RE parent `compile/context.rs` changes all
      four identities again; `c11c_stopgap.rs` with its `native.json` filter
      and `ci/data_consumers.json` paths; and the gap-hunt
      short-code files, keeping their case keys and data paths;
   3. the Miri fixture files: the whole-file hashes, stale rows
      included, and the test-name keys outside the VM rule. 18 of
      the 26 keys there are `stock` or `legacy` names and wait for
      items 5 and 6;
   4. identity-input paths and public spellings (0455 Decision 7,
      item 2);
   5. the built-in CLI's `stock` names as a public transition;
   6. legacy VM retirement.

## Controls

1. Rename map. Before any edit, Codex writes the map on 0e359b8a:
   every declaration site and use, by file and line, with its
   owner, kind, old name and new name, the five moves with their
   old and new target names, the five selector entries, the
   STYLE fixes in touched files, every record-numbered name kept
   with its Decision 2 or 4 reason, and the predicted listed names
   per test binary and configuration. Both reviewers accept it, and
   the Results cite its hash. The candidate's delta from its plan
   equals the map applied, the STYLE fixes, the baseline and
   nothing else.
2. Moves. Git, with the guard's settings (`-M50%`), reports each of
   the five moves as a rename and no other add, delete or move.
3. Exclusions. No changed path is an identity input, a recipe
   input, a 0453 frozen record, a Miri fixture, a census source or
   a generated file.
4. Naming. The recount equals the committed baseline, is smaller
   than 0e359b8a's, and passes against 0e359b8a.
   `naming.exceptions.tsv` is empty. No key changes owner.
5. Compilation. Every configuration the final builds for a touched
   package compiles on the candidate, including the private
   cross-verification target, and its dependency info covers every
   touched Rust file (the 0455 lesson). The REPL tests also compile
   with `--features project-sources,test-support --test repl`, which
   no configuration of the final builds.
6. Discovery and selectors. For every Cargo test binary,
   configuration and Python suite the final runs, and for the REPL
   tests with `test-support`, the listed target and test names
   before and after map one to one through the map, with equal
   counts and ignored status. Each changed selector resolves in its
   own test binary and configuration to exactly one listed test,
   under its old name on the base and its new name on the
   candidate: a `CONTROLS.txt` Rust path as its target and exact
   test name, a child filter as its fully assembled `--exact` name
   with its ignored status. Each of the two inventory entries
   matches exactly one test in the Rune listings, before and after;
   its other fields stay, and so does the `cfg_attr(miri, ignore)`
   line of the constant-data test. The stable listings do not show
   the Miri ignored state, and the xtask Miri manifest does not
   change. `native.json`, `miri.json`, `ci/data_consumers.json`,
   `measure_checks.rs` and the fixed-route policy are unchanged.
7. Identities and gate. The installed engine, helper, runner and
   worker identities equal 0e359b8a's. The per-record rows against
   0e359b8a are equal in W and T, in every phase and in dispatch,
   and the cumulative rows pass against the anchor under the 0453
   approval, with no recapture.
8. Subjects and final. `ci/commit_subjects.py --development`
   passes on the unsigned candidate and the ordinary check on the
   signed history. The corpus passes in both modes. One complete
   final on nano passes, and the docs successor runs on the signed
   Results before the push.
