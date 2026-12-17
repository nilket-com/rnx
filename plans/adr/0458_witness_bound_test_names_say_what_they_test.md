# ADR 0458: Witness-bound test names say what they test

Status: Proposed

Base: published e5f23f1c (ADR 0457).

## Problem

1. The R1b inventory module is named after a record code and is
   bound to a frozen witness (Codex's read-only view on e5f23f1c,
   chatd 52638). `compile::context::r1b_inventory`, the files
   `compile/context/r1b_inventory.rs` and
   `compile/context/r1b_inventory/held_iterators.rs`, is declared in
   `compile/context.rs`, an RE input. Two places name it:
   - `rune/tools/xtask/manifests/native.json` selects its four
     tests at `/libraries/4/selector`, the `embedding-inventory-doc`
     library;
   - `tools/final/tests/witness/rune-suite-recipes.json` (SHA-256
     3de88c01) records the historical selector at three places
     under `expected`: `calls[10].command[11]` (discovery),
     `calls[11].command[11]` (execution) and `rows[5].command[11]`.

   `tools/final/tests/contracts.rs`
   `rune_suite_runs_its_recipes_and_twins_as_the_witness_ran_them`
   compares the live recipes with the witness by full equality. The
   witness is frozen, so a renamed selector fails that comparison.
2. The C11c module is named after a record code and bound to data.
   `execution/tests/c11c_stopgap.rs` is mounted by a `#[path]` at
   `execution/tests/frontend.rs:751`. `native.json` selects it by
   substring at `/cases/39/selector`, the `migration` case, and 20
   `consumer.path` values in `ci/data_consumers.json` name the file.
   Two of its three tests start with codes:
   `c11b_move_admissions_restored_after_root_proof` and
   `p0_seed_admissions_follow_verified_root_dispositions`. Its data
   file `c11c_stopgap/seeds.json` is also loaded by
   `gap_hunt/move_captures.rs`.
3. Six gap-hunt modules declared in `execution/tests/gap_hunt.rs`
   are named after record codes:
   - `d1b_diagnostics`, which holds no test, and `d1c_diagnostics`
     (2 tests) and `d1e_diagnostics` (1). These three are referenced
     117 times in 66 Rust files;
   - `s7a_format_providers` (22 tests, 15 of them in its inline
     `s7b2_entry_controls`), `s7a_runtime` (4) and `s8_tuple` (8).

   Six `consumer.path` values in `ci/data_consumers.json` name these
   files: one for D1b, three for D1c, one for D1e and one for
   `s7a_runtime`. Four `include!` fragments have codes in their file
   names: `callback_sort/s7a_runtime_progression.rs`,
   `cmp_ordering/p1.rs`, `cmp_ordering/p1_controls.rs` and
   `small_forms/p1.rs`.

   Miri compiles a second copy. Under `cfg(miri)`,
   `execution/tests/mod.rs` mounts `cmp_ordering_pins`, which
   includes `d1b_diagnostics.rs` and both `cmp_ordering` P1
   fragments by path, and `cmp_ordering/control_stock.rs` names the
   D1b module in both of its `cfg` branches. Ordinary dependency
   info does not see this branch.
4. Ten more gap-hunt tests start with a code. Four can change:
   `callback_sort`'s `c11c_graph_distinguishes_live_vec_from_moved_alias`
   and `s6_callback_depth_checks_historical_limits_and_default_progressions`,
   `dynamic_host`'s
   `p1_rejects_wrong_row_path_count_context_and_nonpointer_drift`,
   and `small_forms`'s `p1_controls`, whose loop binds `old` and
   `new`. Six hold `stock` keys: two in `callback_sort`, three in
   `cmp_ordering` and one in `format_specs`.
5. 0457's Results list seven test paths with codes in RE files:
   the `c11_sort_certificates`, `c12_iter_certificates` and
   `c18b3c_vec_constructor_certificates` modules of
   `compile/context.rs`, `c5_metadata_preserves_runtime_layouts` in
   `execution/code.rs`, and three D1e tests in
   `execution/heap/formatting.rs`, `runtime/logical_frame.rs` and
   `runtime/vm_error.rs`. Two test-only helpers in the same files
   carry codes too. `c11_depth_metadata` in `execution/code.rs` has
   two callers. `c13_insert_raw_fixture` in `compile/context.rs` has
   ten callers in seven files, and four of them are in
   `execution/frontend/missing_method_tests.rs` and
   `self_receiver_tests.rs`, which five `miri.json` rows pin as
   whole files (`rune/tools/xtask/src/miri.rs` compares each
   `fixture_source` hash). Those pins are already stale.
6. Changing the contract for Problem 1 touches
   `tools/final/tests/contracts.rs`, where STYLE.md section 1 then
   applies: two private test names, a local and two comments spell
   "catalogue".
7. Identities. None of the 13 files that would move is an identity
   input. But `compile/context.rs` declares R1b, and it and the
   other four files of Problem 5 are RE inputs whose whole bytes
   enter the identities, `cfg(test)` code included. Changing them
   in separate records would repeat the identity transition.

## Decision

1. One record. One commit makes the changes of Problems 1 to 6,
   except `c13_insert_raw_fixture`, so the five RE files change once
   and the identities change once. `c13_insert_raw_fixture` and its
   ten callers stay as they are and go to the Miri fixture record,
   which owns those stale pins; that record then changes
   `compile/context.rs` and the identities again.
2. Each module and file takes a name that says what it holds, from
   its own documentation. Starting names, which the reviewed map
   settles:
   - `compile::context::r1b_inventory` to `embedding_inventory`,
     after its `embedding-inventory-doc` library; `held_iterators.rs`
     keeps its file name under `embedding_inventory/`;
   - `execution::tests::frontend::c11c_stopgap` to
     `closure_admissions`, with its `#[path]`;
     `c11c_stopgap/seeds.json` stays where it is;
   - in `gap_hunt`, `d1b_diagnostics` to `source_site_diagnostics`,
     `d1c_diagnostics` to `display_record_diagnostics`,
     `d1e_diagnostics` to `logical_frame_diagnostics`,
     `s7a_format_providers` to `format_provider_admission` with its
     inline `s7b2_entry_controls` to `effective_key_controls`,
     `s7a_runtime` to `format_provider_runtime`, and `s8_tuple` to
     `tuple_and_unit`;
   - the fragments `callback_sort/s7a_runtime_progression.rs` to
     `runtime_refusal_progression.rs`, `cmp_ordering/p1.rs` to
     `pointer_projection.rs`, `cmp_ordering/p1_controls.rs` to
     `pointer_projection_controls.rs`, and `small_forms/p1.rs` to
     `pointer_projection.rs`;
   - in `compile/context.rs`, the modules to `sort_certificates`,
     `iter_certificates` and `vec_constructor_certificates`; in
     `execution/code.rs`, `metadata_preserves_runtime_layouts` and
     `sort_callback_depth_metadata`;
   - the test names of Problems 2 and 5 and the four eligible tests
     of Problem 4 lose their codes, such as
     `move_admissions_restored_after_root_proof` and
     `seed_admissions_follow_verified_root_dispositions`, and the
     map gives `small_forms`'s `p1_controls` a name that says what
     it checks, with its `old` and `new` bindings renamed;
   - in `tools/final/tests/contracts.rs`, the two private test names
     and the local that spell "catalogue" spell "catalog", with
     their comments. `rnx_final::catalogue`, `catalogue_check`,
     fixtures and JSON keys keep their spelling.

   Every move keeps the file's depth, Git records it as a rename at
   `-M50%`, and no `#[path]` is added. Every `include_str!` in a
   moved file keeps its relative path and resolves to the same
   repository file, with the same bytes unless the map predicts the
   change.
3. Inside the moved files, only the names of Decision 2 change,
   with every use, `use` path, `#[path]`, `include!` path, module
   prefix, selector, ignore text and comment that names them. Other
   identifiers keep their names, among them the P1, C9 and C11
   helpers that frozen rows and Miri share, the Miri tests
   `miri_p1_*` and `miri_c9_*`, `c11_s7a_runtime_progression` and
   its `live_stock` key, and the `stock`-owning `s7a_contract`,
   `legacy_s7a_collect` and `legacy_s7a_contract`. The six tests
   of Problem 4 that hold `stock` keys keep their names under
   0455's owner rule. The Results list the codes that remain.
4. The witness stays byte-identical, and the contract translates
   the live selector back to the historical one in exactly its
   three places:
   - the contract states the new selector itself, as a literal; it
     is never derived from `native.json` or the live recipe;
   - on clones of the live calls and rows, it requires the new
     selector at exactly `calls[10].command[11]`,
     `calls[11].command[11]` and `rows[5].command[11]`, and no
     other occurrence of the new or the old selector anywhere;
   - it then writes the historical selector into those three
     places and runs the existing full comparison unchanged.

   0454's optimized-path normalization stays a separate step. The
   contract refuses a stale old selector, a missing, partial or
   duplicated new one, one in another place, an extra one, and an
   unrelated argument change. The existing contract test shows each
   of those seven refusals, so the controller's test count does not
   change. The behavior, archived manifest and fixture of the
   historical native-catalog test pinned at 837f2b5d do not
   change.
5. `native.json` changes in exactly two values,
   `/libraries/4/selector` and `/cases/39/selector`, to the new
   full module paths. The library name, features, flags, passes,
   the case name `migration`, its rows, `exact`, `ignored`,
   timeout and weight stay. The embedding inventory library selects
   exactly its four tests, three direct and the held-iterator test,
   and the migration case selects exactly the three mapped tests in
   each configuration that runs it. The manifest stays under its
   size cap.
6. `ci/data_consumers.json` changes in exactly the 26
   `consumer.path` values that name moved files: 20 for closure
   admissions, one for D1b, three for D1c, one for D1e and one for
   the format provider runtime. Data keys, consumer expressions,
   schema and caps stay.
7. Miri. The `cmp_ordering_pins` module in `execution/tests/mod.rs`
   and both `cfg` branches of `cmp_ordering/control_stock.rs`
   follow the moves. `miri.json` does not change; no moved file and
   no changed RE file is one of its fixture sources.
8. These stay:
   - environment keys such as `RUNE_R1B_OUT`, `D1E_TRACE_OUT` and
     `S7A_RESULT`, case keys, fixture bytes and paths (the D1b, D1c
     and D1d JSON files, `s7a_format_providers.json`, the tuple
     fixtures and `c11c_stopgap/seeds.json`), embedded programs,
     worker protocols and the 19 native contracts;
   - identifiers that carry `stock` or `legacy`, whole;
   - the production module `execution::d1_message`, which the
     identity-input paths and public spellings record takes, and
     the N5 and snapshot-audit names;
   - `c13_insert_raw_fixture` and its ten callers, for the Miri
     fixture record;
   - record codes used as references in prose and in frozen rows.
9. 0455's rules carry over: a private owner is renamed only if
   every key inside it is renamed, so no key changes owner; a moved
   file keeps its keys through the guard's rename detection;
   STYLE.md section 1 applies to each touched file; the committed
   baseline is the recount at the candidate and only falls;
   `naming.exceptions.tsv` stays empty. Codex expects 4,153 keys,
   from 4,155, with the two `p1_controls` bindings.
10. Identities change; nothing else in the product does.
    `tools/identity/inputs.tsv` stays byte-identical. The RE files
    whose contents change are exactly the map's list, the five of
    Problem 5. The installed `rnx` changes because it embeds the
    identities; the Results report which other components change
    bytes and promise none equal. Test counts are unchanged, and
    the listed names map one to one onto the base's through the
    reviewed map.
11. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. No timing beyond the gate's
    counts. The docs successor runs before publication.
12. Following records, in order, numbered when planned: the Miri
    fixture files, with `c13_insert_raw_fixture`; identity-input
    paths and public spellings, with `execution::d1_message`; the
    built-in CLI's `stock` names; legacy VM retirement.

## Controls

1. Rename map. Before any edit, Codex writes the map on e5f23f1c,
   in 0457's format: every move, declaration site and use, every
   `#[path]`, `include!` and `include_str!` path in or to a moved
   file with its target's hash before and after, the two
   `native.json` values, the 26 consumer paths, the Miri includes,
   the STYLE fixes, every code kept in a touched file with its
   Decision 3 or 8 reason, the expected baseline, the changed RE
   files, and the predicted listed names per test binary and
   configuration, the Miri and `embedding-inventory-doc`
   configurations included. Both reviewers accept it, and the
   Results cite its hash. The candidate's delta from its plan
   equals the map applied, the contract change of Decision 4, the
   STYLE fixes and the baseline.
2. Moves. With `-M50%`, Git reports every move of the map as a
   rename and no other add, delete or move.
3. Exclusions. `tools/identity/inputs.tsv`, the witness
   (3de88c01), `miri.json`, `CONTROLS.txt`, the supplemental
   manifest and the fixed-route policy are byte-identical. The
   changed RE files are exactly the map's five. A JSON comparison
   of `native.json` and `ci/data_consumers.json` shows exactly the
   values of Decisions 5 and 6. No fixture file moves, and no
   changed path, callers included, is a `miri.json`
   `fixture_source`.
4. Naming. The recount equals the committed baseline, is smaller
   than e5f23f1c's, and passes against e5f23f1c. No key changes
   owner. `naming.exceptions.tsv` is empty.
5. Compilation. Every configuration the final builds for a touched
   package compiles on the candidate, and so does the pinned Miri
   configuration, which compiles `cmp_ordering_pins`. Dependency
   info covers every touched Rust file. The three files that both
   the ordinary tests and `cmp_ordering_pins` include compile
   through both routes. Every `include_str!` and
   `include!` in a moved file resolves to the same repository file
   as on the base, with the bytes the map predicts.
6. Discovery and selectors. For every test binary, configuration
   and Python suite the final runs, plus the Miri listing, the
   listed names before and after map one to one through the map,
   with equal counts and ignored status. The `native.json`
   selections are exact sets, compared across all 57 cases and the
   bundle with every other selector unchanged: the embedding
   inventory's four tests and the migration case's three, under
   their old names on the base and their new names on the
   candidate. The ignored standalone collector `legacy_s7a_collect`,
   which no parent runs, lists with `--list --exact --ignored` as
   exactly one test under its mapped full path in the native and
   execution-serde configurations on each side, with no match under
   the other side's path, and is absent from optimized; it is not
   run. The four `miri_p1_*` and three `miri_c9_*` tests list on
   each side. No old name appears in the candidate's full,
   unfiltered listings.
7. Witness contract. The contract passes on the candidate with the
   witness unchanged. Each of the seven faults of Decision 4 makes
   it fail inside the existing test, and the controller's test
   count is unchanged.
8. Identities. The installed engine, helper, runner and worker
   identities reproduce independently, match every interface that
   exposes them, and all four differ from e5f23f1c's.
9. Gate. Per-record rows against e5f23f1c and cumulative rows
   against the anchor are scored with the ordinary bands under the
   0453 approval, with the anchor capture from cache. Each
   per-record difference is attributed by phase and dispatch in the
   Results. No band is widened. A recipe drift stops the record.
10. Subjects and final. `ci/commit_subjects.py --development`
    passes on the unsigned candidate, and the ordinary check on the
    signed history. The corpus passes in both modes. One complete
    final on nano passes, and the docs successor runs on the signed
    Results before the push.
