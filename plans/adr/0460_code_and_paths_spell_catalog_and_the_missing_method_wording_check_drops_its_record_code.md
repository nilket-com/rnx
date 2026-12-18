# ADR 0460: Code and paths spell catalog and the missing-method wording check drops its record code

Status: Proposed

Base: published 5626ae96 (ADR 0459).

## Problem

1. Both STYLE guides spell "catalog", not "catalogue". Outside
   `plans/`, 91 tracked files on 5626ae96 spell "catalogue" on
   318 lines. Five of them carry it in their paths:
   - `adapters/polars/src/generated/catalogue.rs`, written by the
     Polars generator (`tools/polars-gen/src/emit/output.rs:139`);
   - `tools/final/src/catalogue.rs`, the final's stage list;
   - `tools/project/src/catalogue.rs`, the project tool's adapter
     list;
   - `tools/final/tests/witness/catalogue.json` and
     `native-catalogue.json`, two live test fixtures.

   Four public Rust paths carry it, all in crates with
   `publish = false`: `rnx_final::catalogue`,
   `selection::catalogue_check` (re-exported by `contracts`),
   `contracts::shared_catalogue_check` and
   `rnx_polars::generated::catalogue` with its `CATALOGUE`. Codex
   found no CLI flag or export field that carries it. The rest are
   private names, locals, tests, diagnostics and prose.
2. Some of those bytes have readers that must not move:
   - the receipt key `catalogue`, written by `contracts.rs` and
     `rune_suite.rs` and read back by `selection.rs:755`, including
     for 0406's single-stage receipts;
   - the witness payloads, whose method text quotes the published
     controller (`ci/hygiene.py:57-58`);
   - the witness file names. `ci/hygiene.py` checks other
     revisions with the current tree's list of witness names
     (lines 75-104 and 127-137). With `catalogue.json` renamed in
     that list, the toolchain check of 5626ae96 fails on the old
     file's literal stable Rust selector, as Codex showed;
   - the diagnostic "native contract catalogue differs"
     (`selection.rs:706`), which `tests/contracts.rs:700-755`
     compares literally with `native-catalogue.json` and
     `tests/selection_policy.rs:685` by substring;
   - the STYLE counterexamples, frozen evidence and `plans/`;
   - probes 0119, 0120 and 0125, which read the generated module
     from historical commits with `git show`.
3. `rune/crates/rune/src/execution/d1_message.rs` is named after
   record D1. Its one public function, `d1_missing_method_message`,
   re-exported from `execution::error`, accepts the VM's wording
   "Type `T` has no matching method" against the engine's "Type
   `T` has no method named `m`" for the same receiver. Its two
   callers both compare a VM child with an engine child:
   `rune/tools/xtask/src/preservation/live.rs:205`, in xtask, which
   includes the file through `#[path]` in
   `rune/tools/xtask/src/main.rs:5`, and
   `src/verification/census_execution.rs:755`. ADR 0455 Decision 7
   kept the public name "until an API decision". Its parameters
   `stock` and `fresh` are two naming baseline keys whose owner is
   the function (`ci/execute_guard/naming.baseline.tsv:829-830`).
   The baseline carries debt across a Git rename by path, not by
   owner (`ci/execute_guard/src/naming.rs:555-597`).
4. Two of the paths are identity inputs in
   `tools/identity/inputs.tsv`: `execution/d1_message.rs` (RE) and
   `tools/project/src/catalogue.rs` (R). `approve_roles`
   (`tools/final/src/export.rs:262`) accepts a source checkout's
   manifest only if it equals the controller's own, or if it does
   after the three 0454 root renames. A controller at the candidate
   would refuse the base, so moving either path needs a
   compatibility rule, as 0455 Decision 7 said. The 0454 rule
   holds today: the manifest of 4971151f (ADR 0452) projects onto
   5626ae96's byte for byte, as Codex and Claude each
   checked.
5. Codex found no file the record would touch in the fixed-route
   tooling, `nano-recipe-approval.json` or any other digest outside
   `plans/`, so no recipe recapture is expected.

## Decision

1. One commit renames the spelling in paths and code with no
   alias:
   - the three Rust files become `catalog.rs`, with their modules;
   - the public paths become `rnx_final::catalog`,
     `selection::catalog_check`, `contracts::shared_catalog_check`
     and `rnx_polars::generated::catalog` with `CATALOG`. The
     generated module changes through its generator and is
     regenerated; the stale file is removed;
   - private names, tests, diagnostics other than those Decision 3
     keeps, the package diagnostic path and live prose, including
     the three READMEs that use it (`tools/column`,
     `tools/polars-gen` and `tools/project`) and probe 0073, which
     compares the live generated path.
2. The missing-method module becomes
   `execution/missing_method_wording.rs`, and its function
   `is_missing_method_wording_change`. This record is the API
   decision 0455 deferred: the function is fork-only, and every
   caller is in this repository. The evidence token
   `d1-missing-method` stays, since receipts carry it. The
   parameters become `generic_message` and `named_message`: the
   new owner could not carry their keys, and the names say which
   wording each holds.
3. These stay byte-identical: the receipt key `catalogue`, the
   five witness payloads, the two witness file names and every
   reference to them, the diagnostic "native contract catalogue
   differs" and its expected text in tests, both STYLE guides'
   counterexamples, `ci/execute_guard/module-map.tsv`, frozen
   evidence, `plans/` and the probes that read historical commits.
4. Compatibility. After its strict load, `approve_roles` admits
   exactly three manifest layouts and no other:
   - the candidate's;
   - the pre-move layout of 5626ae96, both identity-input paths at
     their old names, derived by undoing both changes together;
   - the pre-0454 layout, derived from the pre-move one by the
     inverse 0454 roots.

   Each derived expectation is re-sorted; the submitted manifest is
   never rewritten. The rule binds the manifest to the layout on
   disk, and identities keep the real paths. The rule is proven on
   all three layouts, with negative controls.
5. Identities. `tools/identity/inputs.tsv` is edited in place and
   stays sorted. The engine E, helper H, runner R and worker W are
   reproduced independently on the candidate and checked where
   each is exposed, as in 0454 Decision 5. All four differ from
   5626ae96. Identities go in receipts, never back into inputs.
6. Naming baseline. Carried debt follows Git renames, so the keys
   under the moved paths change path. The two parameter keys of
   Problem 3 retire, and no key or exception is added. The
   committed baseline is the recount at the candidate.
7. Miri. `miri.json` changes only where a fixture source's bytes
   change, each pin refreshed from the final formatted bytes. The
   manifest check passes in the final.
8. No product change. The gate's per-record rows equal their base
   in W and T, in every phase and in dispatch. Test counts are
   unchanged: the compatibility proof extends
   `manifest_approval_follows_export_layout`. The listed test names
   map one to one onto the base's through the reviewed map. A
   differing gate row is a stop for attribution, not a band
   question.
9. Recipe. No recipe input changes, so the anchor check accepts the
   candidate through the 0453 approval. If a recipe input must
   change, the record stops for a recapture decision.
10. Hosts. Nano builds, gates, runs the corpus and runs one
    complete final, the record's only final. The record takes no
    timing. The docs successor runs before publication.
11. Following records stay as 0458 Decision 12 set them, numbered
    when planned: the built-in CLI's `stock` names; legacy VM
    retirement, which removes the wording check with its callers
    if nothing else uses it by then. A spelling check over the
    STYLE table in identifiers and paths is not placed.

## Controls

1. Map. Before any edit, Codex writes, on 5626ae96, every
   "catalogue" outside `plans/` by file and line, with its kind
   (path, module, public or private name, receipt or data key,
   diagnostic, prose) and its verdict, rename or stay with the
   reason. It adds every reader of each moved path (`mod`,
   `#[path]`, `include_*!`, strings and scripts) and whether it
   resolves the path in another revision; the RE and R files the
   record changes with the predicted `inputs.tsv` diff; the Miri
   pins that change; the naming baseline delta; and the
   missing-method sites. Both reviewers accept it, and the Results
   cite its hash. The candidate's delta from its plan is the map.
2. Residue. On the candidate, `git grep -i catalogue` outside
   `plans/` lists exactly the map's stay rows.
3. Generator. The committed generator reproduces the committed
   module, and every `CATALOG` and `CONSUMING` tuple equals the
   base's.
4. Compatibility. In
   `export::tests::manifest_approval_follows_export_layout`, the
   candidate's controller approves the layouts of the candidate,
   5626ae96 and 4971151f and refuses, at least: one path moved
   without the other; a mixed manifest; a path missing or present
   at both names; a symlink; a duplicate; a near name; wrong
   order; and a changed role, kind or mode.
5. Exclusions. The stay rows of Decision 3 are byte-identical
   against 5626ae96. No file under `plans/` changes except this
   record's two documents. The candidate's `ci/hygiene.py` passes
   on the candidate and with `--revision 5626ae96`.
6. Final. One complete final on nano passes, the record's only
   final. Its Miri manifest check, export identity checks and gate
   rows are cited in the Results.
