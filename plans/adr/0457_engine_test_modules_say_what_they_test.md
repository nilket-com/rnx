# ADR 0457: Engine test modules say what they test

Status: Proposed

Base: published 6d8878c6 (ADR 0456).

## Problem

1. Fifteen test-only modules under RE identity inputs and in the
   native subtree are named after record codes, not after what
   they test (Codex's read-only view on 6d8878c6, chatd 52534):
   - `native_backend::{b1,p2,p2b,p3a,r1,w13}_tests`, declared in
     `native_backend/mod.rs`, with the 28 files under `p2_tests/`;
   - `execution::region::{b1,n1,n2,n3,n4,p2b}_tests`, declared in
     `execution/region/mod.rs`;
   - `execution::region::commit::{b1,r1}_tests`, declared in
     `execution/region/commit.rs`;
   - `execution::execute::d1c_controls`, declared in
     `execution/execute.rs`.

   They span 43 files and hold 322 listed tests. Inside them, test,
   helper, constant and type names repeat the code: Codex counts 85
   native and 79 region test names with a short code, and private
   items such as `B1Case`, four `W13_*` constants and four `w13`
   helpers.
2. The native modules run generated code in child processes. A
   parent re-invokes the test binary with `--exact` on an ignored
   worker whose name a format string assembles from the module
   path, such as `native_backend::p2_tests::{inner}`. Five such
   prefixes route 108 workers. `native_backend/exec_tests.rs` names
   four more directly: `child_new_cases`,
   `n2_collection_native_worker`, `n3_vector_native_worker` and
   `n4_append_native_worker`. A 113th ignored worker,
   `p2_tests::packed::read_three::child_three_read_crumble`, has no
   in-tree parent; an operator runs it with `RUNE_P2_NATIVE_CHILD`
   and `RNX_THREE_READ_SOURCE` set (ADR 0404). Five other workers
   in `exec_tests.rs` keep their names, though their ignore texts
   name renamed parents. A stale filter exits 0 with no test, so a
   missed prefix would not fail.
3. Eleven test-only function declarations in five files carry
   record numbers or naming debt:
   - the six RE names that 0456 left (Problem 2 there):
     `filtered_fixture_0451` and `metadata_0451` in
     `execution/array_iter.rs`, `offsets_0447` in
     `native_backend/boundary/count_kernel.rs`, and
     `fill_slices_0449`, `pair_offsets_0449` and
     `pair_unwind_0449` in `native_backend/boundary/fill_kernel.rs`;
   - the `new_cases` family in `native_backend/exec_tests.rs`
     (`p1_native_differential_new_cases`, `child_new_cases` and
     `new_cases`), which the B1, P2, P3a and W13 modules use;
   - two tests in `execution/domain.rs` that
     `tools/column/session_collection_miri.json` selects, one
     holding a nested `fresh` key.

   Six naming-debt keys among them would leave the baseline: three
   `new`, two `old` and one `fresh`.
4. Short codes also name tests next to these, in the same files or
   subtree: the inline `d1e_frame_tests` in `execution/execute.rs`,
   the inline `n3_tests` in `execution/heap/native.rs`,
   `p2b_validate_is_pure_and_rechecks_old_values` in
   `execution/region/commit.rs`, which also holds an `old` key, and
   13 more P1, P1c and N2 to N4 names in
   `native_backend/exec_tests.rs`. With Problem 3, seven
   naming-debt keys would leave the baseline: three `new`, three
   `old` and one `fresh`. Codex counts 350 changed listed test paths
   in each of the native and optimized configurations, 113 of them
   ignored, nine in execution-serde and none in legacy (chatd
   52546).
5. None of the moved files is an identity input, and neither is
   `native_backend/exec_tests.rs`, so `tools/identity/inputs.tsv`
   does not change. But the fifteen declarations sit in RE inputs,
   and an RE input's whole bytes enter the identities, `cfg(test)`
   code included. Renaming a module declaration in
   `native_backend/mod.rs`, for example, changes all four
   identities, as 0454 did. Splitting these edits across records
   would repeat that transition for each record that touches an RE
   parent.

## Decision

1. One record. One commit moves the fifteen modules and renames
   the names of Problems 3 and 4, so the native tests that import
   the region builders are rewritten once and the identities change
   once.
2. Each module takes a name that says what it tests, from its own
   module documentation. Starting names, which the reviewed map
   settles:
   - native: `b1_tests` to `range_loop_tests`, `p2_tests` and
     `p2_tests/` to `production_tests`, `p2b_tests` to
     `copy_release_tests`, `p3a_tests` to `resource_bound_tests`,
     `r1_tests` to `iterator_exit_tests`, `w13_tests` to
     `cold_exit_and_branch_edge_tests`;
   - region: `b1_tests` to `range_loop_tests`, `n1_tests` to
     `numeric_live_in_tests`, `n2_tests` to
     `snapshot_transaction_tests`, `n3_tests` to
     `vector_iteration_tests`, `n4_tests` to
     `vector_append_tests`, `p2b_tests` to `copy_release_tests`;
   - commit: `b1_tests` to `validate_apply_tests`, `r1_tests` to
     `canonical_entry_tests`;
   - execute: `d1c_controls` to `malformed_call_controls`;
   - inline modules, which do not move: `d1e_frame_tests` in
     `execution/execute.rs` to `logical_frame_tests`, and `n3_tests`
     in `execution/heap/native.rs` to `vector_snapshot_tests`.

   Every move keeps the module's depth, declaration order,
   attributes, visibility and `cfg`, and Git records it as a rename
   at `-M50%`. Files inside `p2_tests/` keep their file names and
   inner module declarations. Their paths change with the
   directory, and their contents only as Decisions 3 to 6 require,
   such as the region import in `float.rs`. No `#[path]` attribute
   is added. Moves keep depth, so every `include_str!` keeps its
   relative path and resolves to the same repository file.
3. Inside the moved modules and the names of Problem 4, a name
   loses its short code: tests, helpers, constants, types and
   inline modules, with every use, `super::` path, formatted
   worker prefix, `--exact` filter, ignore text, and the opt-in
   Miri command in the documentation of
   `execution/region/p2b_tests.rs`. Where dropping the code leaves
   a name that does not say what it checks, the map gives one that
   does. `p2b_validate_is_pure_and_rechecks_old_values` also loses
   `old`, so its key leaves the baseline. Comments and documentation
   change only where they name a renamed item, path or command, or
   need a STYLE.md section 1 fix. Report rows keep their schema;
   the child-process row's interpolated worker name follows the
   renamed worker.
4. The names of Problem 3 change, with their uses: the six RE names
   lose their record numbers, the `new_cases` family takes a name
   that says what the cases are, and the two `execution/domain.rs`
   tests take names that say what they check, with the nested
   `fresh` key renamed with its owner. The two
   `session_collection_miri.json` entries change name only; their
   other fields, `ignored` false and timeout 1800 among them, stay.
5. These stay:
   - environment keys such as `RUNE_P2_NATIVE_CHILD` and
     `RNX_THREE_READ_SOURCE`, machine-readable report rows such as
     the `P3A` lines and their keys, literal data, fixture IDs and
     file names, the `V2_*` kernel IDs, and the `fuel_tests.rs`
     `R1_BYTES` path and expression that `ci/data_consumers.json`
     pins;
   - step names: M1 and M2 are the commit's two mutation steps and
     V3 its iterator validation. They are not record codes, and
     they stay in identifiers and prose;
   - record codes used as references in prose, such as W1 and W3
     or "fails without R1";
   - identifiers that carry `stock` or `legacy`, whole: three such
     keys move with `p2_tests/packed/{index_fill,write_three}.rs`
     and keep their owners;
   - the N5 recursion and snapshot-audit names that
     `rune/tools/xtask/supplemental/manifest.json` records, and
     every name the following record owns: R1b, C11c, the gap-hunt
     files and `d1c_diagnostics`;
   - short codes outside the boundary of Problems 1 to 4. The
     Results list the ones that remain.
6. 0455's rules carry over. A private owner is renamed only if
   every key inside it is renamed, so no key changes owner. A
   moved file keeps its keys through the guard's rename detection.
   STYLE.md section 1 applies to each touched file, such as the
   local `cancelled` in `p2_tests/packed/read_three.rs`. Public
   names such as `ErrorKind::Cancelled`, names declared outside
   the touched files such as the `analysed_functions` field of
   `execution/region/cache.rs`, and machine-readable data keys keep
   their spelling. The committed baseline is the
   recount at the candidate and only falls.
   `naming.exceptions.tsv` stays empty.
7. Identities change; nothing else in the product does.
   `tools/identity/inputs.tsv` stays byte-identical. The RE files
   whose contents change are exactly the map's list: the eight of
   Codex's view (`execution/{array_iter,domain,execute}.rs`,
   `execution/region/{commit,mod}.rs`,
   `native_backend/boundary/{count_kernel,fill_kernel}.rs` and
   `native_backend/mod.rs`) and `execution/heap/native.rs` for
   Problem 4. No recipe input, frozen record, Miri fixture, census
   source or generated file changes. The installed `rnx` changes
   because it embeds the identities; the Results report which other
   components change bytes and promise none equal (0454's bare
   helper stayed byte-identical). Test counts are unchanged,
   and the listed test and target names map one to one onto the
   base's through the reviewed map.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing
   beyond the gate's counts. The docs successor runs before
   publication.
9. Following records, in order, numbered when planned: 0456
   Decision 8's items 2 to 6.

## Controls

1. Rename map. Before any edit, Codex writes the map on 6d8878c6:
   every move with its old and new module path, every declaration
   site and use by file and line with its owner, kind, old name and
   new name, every formatted worker prefix and assembled worker
   name, every selector entry, the STYLE fixes in touched files,
   every short code kept in the boundary files with its Decision 5
   reason, the expected surviving baseline keys, the changed RE
   files, and the predicted listed names per test binary and
   configuration. Both reviewers accept it, and the Results cite
   its hash. The candidate's delta from its plan equals the map
   applied, the STYLE fixes, the baseline and nothing else.
2. Moves. Git, with the guard's settings (`-M50%`), reports every
   move of the map as a rename and no other add, delete or move.
3. Exclusions. `tools/identity/inputs.tsv` is byte-identical. The
   changed RE files are exactly the map's list. No changed path is
   a recipe input, a 0453 frozen record, a Miri fixture, a census
   source or a generated file. `CONTROLS.txt`, `native.json`,
   `miri.json`, `ci/data_consumers.json`, `measure_checks.rs`, the
   frozen witness, `rune/tools/xtask/supplemental/manifest.json`
   and the fixed-route policy are unchanged.
4. Naming. The recount equals the committed baseline, is smaller
   than 6d8878c6's, and passes against 6d8878c6.
   `naming.exceptions.tsv` is empty. No key changes owner.
5. Compilation. Every configuration the final builds for a touched
   package compiles on the candidate, and its dependency info
   covers every touched Rust file. Every `include_str!` in a moved
   file resolves to the same repository path as on the base, and 23
   of the 25 to the same bytes. The other two,
   `execution/region/b1_tests.rs` reading `region/mod.rs` and
   `region/commit.rs` for its source scan, resolve to the
   candidate's bytes that the map predicts. The renamed form of
   `b1_force_replay_absent_outside_test_cfg` passes.
6. Discovery and selectors. For every Cargo test binary,
   configuration and Python suite the final runs, the listed target
   and test names before and after map one to one through the map,
   with equal counts and ignored status. In the native and
   optimized configurations, each of the 112 workers with an
   in-tree parent, as its parent assembles the name, and the
   external `read_three` worker by its full path, resolves with
   `--list --exact --ignored` to exactly one test, under its old
   name on the base and its new name on the candidate. No old name
   appears in the candidate's full, unfiltered listings. The two
   `session_collection_miri.json` entries each match exactly one
   test in each of the execution-serde, native and optimized
   configurations, before and after, and their other fields are
   unchanged.
7. Identities. The installed engine, helper, runner and worker
   identities reproduce independently, match every interface that
   exposes them (export, coverage, installed probes and the
   worker's ready message), and all four differ from 6d8878c6's.
8. Gate. Per-record rows against 6d8878c6 and cumulative rows
   against the anchor are scored with the ordinary bands under the
   0453 approval, with the anchor capture from cache. Each
   per-record difference is attributed by phase and dispatch in
   the Results. No band is widened. A recipe drift stops the
   record.
9. Subjects and final. `ci/commit_subjects.py --development`
   passes on the unsigned candidate, and the ordinary check on the
   signed history. The corpus passes in both modes. One complete
   final on nano passes, and the docs successor runs on the signed
   Results before the push.
