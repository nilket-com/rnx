# ADR 0455: Private test names follow the naming rules

Status: Proposed

Base: published 2268e3ea (ADR 0454).

## Problem

1. Test code holds a third of the naming debt. The naming baseline
   `ci/execute_guard/naming.baseline.tsv` holds 4,606 keys at
   2268e3ea. Codex's read-only inventory (chatd 52238) classifies
   1,503 of them, in 403 files, as test code: test crates, test
   support, `#[test]` functions and `#[cfg(test)]` modules. Of the
   full 1,503, by component: `stock` 406, `new` 335, `legacy` 260,
   `old` 237, `fresh` 133, `tmp` 58, `temp` 28, version components
   25, `temporary` 9, `shim` 7 and `compat` 5. The largest kinds are
   789 local bindings, 459 functions and 83 parameters. Two keys are
   in historical probes (one `v2`, one `shim`), which leaves 1,501
   keys in 401 files.
2. Many of these names describe when a value was made, not what it
   is: `old` and `new` for the two sides of a comparison, `tmp` for
   a scratch directory, `fresh` for a value built inside the test.
   0453 refuses such names when they are new. The baseline keeps
   the existing ones until a record renames them.
3. Many test names are pinned outside their file (chatd 52242):
   - Miri hashes whole fixture files. 26 keys in nine fixture
     files affect 46 of the 98 helper rows of
     `rune/tools/xtask/manifests/miri.json`. 29 of those rows are
     already stale.
   - `tools/final/CONTROLS.txt` names three test keys, and
     `rune/tools/xtask/src/measure_checks.rs` names eight Python
     test files with their case counts.
   - The gap-hunt subtree (`execution/tests/gap_hunt` and its
     driver) holds 407 keys next to case IDs, JSON fields, child
     selectors and wire values such as `stock`.
   - 41 files with test keys are identity inputs in
     `tools/identity/inputs.tsv`, and their bytes enter identities
     with their test code. 30 are RE Rust files (120 keys), which
     enter the engine, helper, runner and worker identities. 11 are
     R-only files (18 keys), which enter the runner's alone.
   - `tools/verify/fixtures/census_manifest.json` binds
     `src/json.rs`, and generated Polars sources come from
     `tools/polars-gen`.
4. `stock` and `legacy` are VM and built-in CLI names. 0453
   Decision 9 gives them their own records: the CLI transition and
   the VM's retirement.
5. Files named after records, and the spelling `catalogue`, need
   path moves. Some of those paths are identity inputs
   (`tools/project/src/catalogue.rs`, `execution/d1_message.rs`),
   and the export check compares their manifest byte for byte
   (`tools/final/src/export.rs`). Others are read by frozen
   witnesses or by test selectors (chatd 52240, 52244).

## Decision

1. One commit renames private names in test code whose bytes
   nothing outside the file pins: local bindings, parameters, and
   private functions, types and modules in test crates, test
   support, `#[test]` functions and `#[cfg(test)]` modules, in Rust,
   Python and shell. Each new name says what the value is, for
   example `before` and `after`, `scratch` or `built`. The starting
   set is Codex's shortlist of 329 keys in 102 files (chatd 52238).
   A private function or type joins only with a reviewed new name
   that every use takes, including aliases, test filters and child
   command strings.
   An owner (module, type, impl, function or method) is renamed
   only if every key inside it is renamed too, so no key moves to
   a new owner. If any key inside is excluded, the owner keeps its
   name. The naming check compares surviving key counts per owner,
   not single declarations, so this rule cannot be left to it.
   Pinned names and excluded owners stay unchanged. Other private
   names in the same file stay eligible unless Decision 2 excludes
   the whole file.
2. Out of scope, file by file:
   - every `stock` and `legacy` name;
   - the gap-hunt subtree and other protocol, case and wire names;
   - generated sources and vendored upstream code (the Polars
     generator's output, `rune-alloc`'s `btree` and `hashbrown`);
   - historical probes and frozen records;
   - files whose bytes are pinned: Miri fixture files, the census
     manifest's sources, every identity input and every input of
     the fixed-route recipe, including the column gate scripts;
   - test names that a selector, `CONTROLS.txt`, `native.json`,
     `miri.json`, `ci/data_consumers.json` or the fixed-route
     policy names;
   - Python file names, and every path.
3. Touched files. STYLE.md section 1 applies to each file the
   commit changes: its prose, comments, diagnostics and private
   identifiers come up to the policy in the same commit, including
   `catalog` for `catalogue`. Public identifiers and module paths
   (for example `rnx_final::catalogue`), data keys, file names and
   pinned bytes keep their spelling, with no alias. A STYLE rename
   of an owner follows Decision 1's owner rule. If a required STYLE
   fix would break an exclusion, the whole file waits for a later
   record.
4. Baseline. The committed baseline is the recount at the
   candidate, not an edit of its strings. It only falls.
   `naming.exceptions.tsv` stays empty.
5. No product change. The commit changes no identity input, recipe
   input, frozen record, generated file or path. The installed
   engine, helper, runner and worker identities equal those of
   2268e3ea, and the gate's per-record rows equal their base in W
   and T, in every phase and in dispatch. Test counts are
   unchanged. The listed test names map one to one onto the base's,
   through the reviewed rename map.
6. Hosts. Nano builds, gates, runs the corpus and runs one
   complete final, the record's only final. The record takes no
   timing. The docs successor runs before publication.
7. Following records, in order, numbered when planned:
   1. live Rust test files named after records, and selector-bound
      test helpers, as one coordinated move. Parent module edits in
      RE Rust identity inputs change all four identities, as in
      0454;
   2. identity-input paths and public spellings: the `catalog`
      spelling in paths and APIs, including the generated Polars
      module and `tools/project/src/catalogue.rs`, and the
      production path `execution/d1_message.rs`. Moving an
      identity-input path needs a compatibility rule in the export
      check like 0454's, proven on both layouts. The public
      `d1_missing_method_message` keeps its name until an API
      decision;
   3. the built-in CLI's `stock` names as a public transition;
   4. legacy VM retirement.

   Measurement names such as K1 and CK, and Python file names,
   stay. Data, contract and evidence files named after records
   stay at their paths.

## Controls

1. Rename map. Before any edit, Codex writes the map: every
   declaration site and use, by file and line, with its owner, kind,
   old name and new name, including STYLE-only renames that are not
   naming debt. Both reviewers accept it. The reviewed map stays in
   scratch, and the Results cite its hash. The candidate's delta
   from its plan equals the map applied, the touched-file STYLE
   fixes, the baseline and nothing else. No owner with an excluded
   key changes its name.
2. Exclusions. No changed path is an identity input, a recipe
   input, a 0453 frozen record, a Miri fixture, a census source or
   a generated file. No path is added, moved or deleted.
3. Naming. The recount equals the committed baseline, is smaller
   than 2268e3ea's, and passes against 2268e3ea.
   `naming.exceptions.tsv` is empty. No key changes owner.
4. Discovery. For every Cargo test binary, configuration and
   Python suite the final runs, the actual listed names before and
   after the change map one to one through the rename map, with
   equal counts, filters and ignored status.
   `CONTROLS.txt`, `measure_checks.rs`, `native.json`, `miri.json`,
   `ci/data_consumers.json` and the fixed-route policy are
   unchanged.
5. Identities. The installed engine, helper, runner and worker
   identities equal 2268e3ea's.
6. Gate. The per-record rows against 2268e3ea are equal in W and
   T, in every phase and in dispatch, and the cumulative rows pass
   against the anchor, under the 0453 approval, with no recapture.
7. Subjects and final. `ci/commit_subjects.py --development`
   passes on the unsigned candidate and the ordinary check on the
   signed history. The corpus passes in both modes. One complete
   final on nano passes, and the docs successor runs on the signed
   Results before the push.
