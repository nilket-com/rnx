# ADR 0454: The engine modules take the names execution, native backend and column primitives

Status: Proposed

Base: published 24ff947d (ADR 0453).

## Problem

1. The names ADR 0453 decided are not applied. Rune's execution
   engine is still `rune::experimental_core`, its native backend
   the `experimental_native` directory, and its precompiled column
   kernels the file `experimental_column_primitives.rs`. The 0453
   inventory `tools/final/module-matrix/move.tsv` lists the 821
   tracked paths under them (746, 74, 1; 546 code, 275 payload).
   Codex rechecked all 821 paths and hashes and all 62
   frozen-record hashes in `data.tsv` against 24ff947d, and Gemini
   the counts.
2. The readers are ready, but the rehearsal was not a product
   commit. ADR 0453 taught 63 readers both roots and listed 22 as
   live inputs the move edits. Its rehearsal be77f15a passed all
   7,195 required cells, but it was the driver's mechanical output
   only, and some live inputs fall outside it:
   - the measurement harness, which the final builds and lints
     directly from `rune/tools/xtask/measure/harness/Cargo.toml`
     (`tools/final/src/catalogue.rs:169`), imports
     `rune::experimental_core` in `src/main.rs:31-34`. Reader R13
     is dual only for the rendered export.
     `test_control_proof.py:86-97` asserts the old import block is
     present literally in the file.
   - `ci/execute_guard/src/naming.rs:324` names the VM-bound owner
     `legacy_encode` by its old path, so the exception rule would
     not recognize it after the move;
   - one baseline key's owner contains the old module name: the
     `tmp` binding in `handoff_fixture`, inside the test module
     `experimental_core` of `tools/final/tests/contracts.rs`
     (lines 1558-1567). Renaming the module changes the owner, so
     the driver retires the old key and writes a `storage`
     exception for the new one (`module_rehearsal.rs:286`);
   - rustfmt reflows the lines whose length the rename changes,
     including generated match arms in `tests/gap_hunt.rs`.
3. The move changes measured artifacts. On the rehearsal:
   - the strict Miri manifest check failed with 75 stale hashes,
     against 48 on main. The 27 extra are `fixture_sha256` fields
     of seven previously matching files the move rewrites
     (`rune/tools/xtask/manifests/miri.json`). The driver rewrites
     the `selector` and `fixture_source` text of 77 of the 98
     helpers, including 45 of the 48 already stale;
   - the four role identities (engine, file helper, runner and
     worker) changed on the rehearsal and on no other build;
   - the fixed-route accounting changed only outside rnx's own
     code. Dispatch fell by 2,002 dynamic and 6 other
     instructions in each mode, because `/proc/self/maps` under
     Valgrind had one line fewer. Fourteen native-on setup tables
     charged 8 fewer instructions to `memcmp`, whose operand
     addresses no longer took the page-boundary path. Four
     `awfy_permute` rows named a shared body by its other alias.
4. The fixed-route recipe binds the approved tooling digests,
   including `callgrind.py`, the column gate scripts and the map
   (`tools/final/nano-recipe-approval.json`). A change to any of
   them needs a new anchor capture.
5. After the move, the rehearsal driver and the module matrix have
   no reader in the tree. `module_rehearsal.rs` is their only
   consumer, apart from five entries in `ci/data_consumers.json`.
   The publication check that refuses the rehearsal's evidence
   (`tools/final/tests/selection.rs:203-204`) does not read them.

## Decision

1. One commit applies the names of ADR 0453 Decision 2 with no
   alias. It is the rehearsal driver's output from `move.tsv` on
   24ff947d, formatted, plus the live fixes the design note lists,
   the recounts of Decisions 3 and 4 and the deletions of Decision
   7. Frozen records keep their bytes, including the two that move
   with their directory (`gap_corpus.tsv` and
   `d1d_intentional_diagnostics.json`). The map
   `ci/execute_guard/module-map.tsv`, the dual readers and the 0453
   approval stay, because baseline readers resolve old revisions
   through them.
2. The driver rewrites what the 0453 matrix marks live, including
   module declarations, visibility paths, the live consumers,
   selectors and pins, and both STYLE guides. Live fixes cover what
   it does not. The design note names each with its file and
   reason, and anything outside that list is a stop. Known so far:
   - the measurement harness's four imports move to
     `rune::execution`. `build_recipe.py` checks that the
     checked-in import block is complete, unique and matches the
     controller checkout's layout, and canonicalizes it in memory
     only, for the pinned `callgrind.render`. It refuses a mixed,
     missing or duplicate block and the wrong complete layout for
     the checkout. The output is chosen by the verified export, not
     by the block. `callgrind.py` stays unchanged;
   - `test_control_proof.py`, to assert the block by layout rather
     than by literal old text;
   - the VM-bound owner path in `naming.rs`;
   - the `tmp` binding in `handoff_fixture`, renamed to a name with
     no banned component. The debt retires instead of moving to an
     exception, and `naming.exceptions.tsv` stays empty;
   - the declared test counts in
     `rune/tools/xtask/src/measure_checks.rs`, if a measurement test
     file gains cases rather than extending existing ones.
3. Naming baseline. The move carries existing debt only through
   Git renames under 0453's pinned rule. The committed baseline is
   the recount at the candidate. It falls by the removed module and
   directory names and the retired `tmp` key, and no carried key
   changes owner.
4. Miri. In `miri.json`, the driver's `selector` and
   `fixture_source` rewrites apply, and exactly 27 `fixture_sha256`
   fields change, those of the seven previously matching files,
   each refreshed from the final formatted bytes. The same 48
   helpers stale on 24ff947d stay stale, identified by helper and
   translated path, with their pin bytes unchanged. No other hash
   changes, and no new failure appears. Refreshing the 48 is a
   separate decision.
5. Identities. `tools/identity/inputs.tsv` is edited in place and
   stays sorted. On the candidate, the engine E, the helper H(E),
   the runner R(E, H) and the worker W are reproduced
   independently. Each is checked where it is exposed:
   - E, H and R against `candidate-EXPORT.json` and the
     corresponding installed artifacts;
   - W against the installed worker identity and the `ready.rune`
     handshake.

   `tools/final/src/export.rs:134-148,321-323` and
   `jupyter/src/worker.rs:28-44` show why no one interface exposes
   all four. All four must differ from 24ff947d. The identities go
   in receipts and are never written back into inputs. The
   rehearsal is a comparison, not a pin.
6. Recipe. No recipe input changes, so the anchor check accepts
   the candidate through the 0453 approval. If a recipe input must
   change, the record stops for a recapture decision.
7. Bridges. After the driver runs, the commit deletes
   `module_rehearsal.rs`, `move.tsv`, `readers.tsv`, `data.tsv`,
   `consumers.tsv`, `selectors.tsv`, `pins.tsv` and their five
   `ci/data_consumers.json` entries. Their bytes stay in the
   published 0453 tree. The checks that need them run from a
   24ff947d checkout against the candidate, and the Results cite
   them.
8. Hosts. Nano builds, gates, runs the corpus and runs one
   complete final, the record's only final. The record takes no
   timing: it claims no speed change, and the gate's instruction
   counts are its performance check. The docs successor runs
   before publication.
9. Downstream repositories update their imports at their next pin
   bump.

## Controls

1. Move. The implementation's delta from its plan parent equals
   the driver's output from `move.tsv` on 24ff947d, formatted, plus
   the listed live fixes, the naming baseline, the 27 Miri fields
   and the deletions of Decision 7. The two plan files, absent from
   24ff947d, are accounted for separately. No tracked path is under
   an old name. An inventory of old-name occurrences at the
   candidate finds only the classes the design note lists, each
   with its count, for example the map, canonical role keys, frozen
   records and plans. An unlisted occurrence fails.
2. Frozen. All 62 frozen records match their hashes in the 0453
   `data.tsv`, read at their mapped candidate paths.
3. Naming. The baseline recount equals the committed file and is
   smaller than 24ff947d's, and the check passes on the candidate
   against 24ff947d. `naming.exceptions.tsv` is empty. The
   `legacy_encode` owner is recognized at its moved path.
4. Harness. Direct Cargo check and Clippy of the measurement
   harness pass, and both export roots render. `build_recipe.py`
   has tests for exact old and new layouts and for the mixed,
   missing, duplicate and wrong-layout refusals.
5. Readers. The 0453 matrix, read from 24ff947d, runs its CR
   column on the 24ff947d/candidate pair:
   - discovery is checked by class. Each exact positive resolves
     once in its declared revision, filters keep their inventories,
     and the required absence
     (`packed_selection_and_cancellation_bound`) resolves zero;
   - the 0453 refusal, supplemental and not-applicable rules carry
     over unchanged, including those for R4, R10, R39, R42, R45 and
     R48;
   - normalized roles and multiplicities equal the rehearsal's, and
     every location, alias, formatting and live-fix difference is
     attributed.

   Controls 1, 2 and 5 run on the exact candidate before the gate.
6. Miri. Exactly the 27 `fixture_sha256` fields change, each equal
   to the hash of the candidate's bytes. The stale set is the 48
   helpers stale on 24ff947d, with unchanged pin bytes.
7. Identities. All four reproduce independently, match each
   interface that exposes them, and differ from 24ff947d.
8. Gate. Per-record rows against 24ff947d and cumulative rows
   against the anchor are scored with the ordinary bands, under
   the 0453 approval. Each per-record difference is attributed in
   the Results. No band is widened.
9. Subjects and final. `ci/commit_subjects.py --development`
   passes on the unsigned candidate, and the ordinary check on the
   signed history. The corpus passes in both modes. One complete
   final on nano passes, and the docs successor runs on the signed
   Results before the push.
