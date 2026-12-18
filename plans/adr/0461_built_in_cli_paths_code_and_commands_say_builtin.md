# ADR 0461: Built-in CLI paths, code and commands say builtin

Status: Proposed

Base: published f933fd75 (ADR 0460).

## Problem

1. STYLE names the rnx executable without extensions the built-in
   CLI and says not to call it "stock". It also keeps VM-bound
   names, `stock` included, until that code retires, and keeps
   public spellings until their own transition. 0458 Decision 12
   and 0460 Decision 11 place this record as the built-in CLI's
   transition. On f933fd75, "stock" appears on 19,852 lines in 594
   tracked files outside `plans/`. Most of them are VM-bound: the
   legacy VM and its fallback routes, `Cause::Stock`, the legacy
   file oracles, the census and corpus data, and the naming
   baseline. The built-in CLI's share is in `src/`, `engine/`,
   `tools/project`, `tools/final`, `tools/identity`, `tests/`,
   `build.rs`, `Cargo.toml`, the README and one Rune method:
   - three paths: `engine/image/src/stock.rs` (`mod stock`), the
     CLI's entry points into the engine image, and its witness
     `engine/image/tests/stock.c` with its driver `stock-file.sh`,
     which `engine/image/tests/controls.sh:25` runs;
   - the Cargo feature `stock-management` (`Cargo.toml:36-38`), on
     by default. It turns on what only the built-in CLI has, the
     project commands and the installed file bundle; generated and
     embedding applications disable it;
   - the commands `rnx-project image stock` and `rnx project image
     stock` (`tools/project/src/workflow/image_package.rs:461`,
     help at `workflow.rs:821`);
   - the public functions `rnx_project::dispatch_stock`,
     `mark_stock_runner` and `is_stock_runner`
     (`tools/project/src/entry.rs:13-29`) and Rune's doc-hidden
     `Context::image_stock_surface`
     (`rune/crates/rune/src/compile/context.rs:1049`), which
     `src/image_file.rs:185-186` calls;
   - private names such as `stock_bundle::Stock`, `STOCK_STREAM`,
     `stock_dense`, `stock_command` and `inputs::stock`, with
     tests, diagnostics and prose.
2. Some of the built-in CLI's bytes have readers that must not
   move:
   - the ABI: the exported `rnx_engine_stock_file_v4` and
     `rnx_engine_stock_cli_v5` and `struct rnx_stock_request`, which
     `rnx_engine_provider_file_v4` shares
     (`engine/image/engine_image.h:86-105`). The launchers name
     them (`engine/launcher/main.c:11,61`,
     `engine/launcher/installed/main.c:19`), and
     `engine/image/tests/controls.sh:34` checks the exact exported
     set;
   - the helper `stock-file`, which the installed launcher builds,
     with its `.sha256`, dependency and descriptor files, the
     `OUT_DIR` includes (`src/main.rs:11-15`), the helper's
     producer rule (`tools/identity/inputs.rs:171`) and the export
     coverage (`tools/final/src/export_coverage.rs:174-472`). It is
     the helper identity's build protocol;
   - persisted values: `recipe.kind` and the `provider` of
     `file-bundle.json` hold "stock" in installed bundles
     (`image_package.rs:58,270,642`);
   - the frozen fixture `tools/final/tests/fixtures/0452/inputs.tsv`,
     whose row 4 names `engine/image/src/stock.rs` and whose digest
     `tools/final/tests/export_identity.rs:74` pins;
   - the paired-installer oracle
     `demos/candle/file-provider/stock_inventory.rs`, with
     `stock_file_inventory`, `--inventory-extra-stock` and the
     file-adapter parity keys. It installs Polars and Candle through
     the execution engine's `Installer`, not the legacy VM.
3. `stock_dense` (`src/lib.rs:124`) is inside the `install_core`
   slice that `tools/verify/fixtures/census_manifest.json` pins
   (`registration_policy.install_core`, 2e41c5e1).
   `tools/refresh_census.py:36-43` refuses any drift there. ADR
   0322 last changed the pin, in review.
4. `engine/image/src/stock.rs` is an E input
   (`tools/identity/inputs.tsv:13`). The feature name is in the
   controller's R feature list (`tools/identity/inputs.rs:221`).
   Export coverage requires the E read of `stock.rs`. It accepts
   `CARGO_FEATURE_STOCK_MANAGEMENT` as the only environment watcher,
   but does not require that watcher to appear
   (`export_coverage.rs:290,332-339,498`). `approve_roles` admits
   three layouts, each written out by hand (0460 Decision 4). Moving
   the path and the feature needs a fourth, and the three coverage
   expectations must follow the same layout as the manifest.
5. `Cargo.toml` is an REH recipe input of the identities
   (`tools/identity/inputs.tsv:2`), and the R feature string is part
   of the installed export recipe. Both change with the feature.
   Neither is the fixed-route measurement recipe that the 0453
   anchor approval covers.

## Decision

1. One commit renames the built-in CLI's "stock" with no alias.
   Prose says "built-in CLI"; identifiers say `builtin`:
   - the three paths become `engine/image/src/builtin.rs` (`mod
     builtin`), `engine/image/tests/builtin.c` and
     `engine/image/tests/builtin-file.sh`, with every reader;
   - the feature becomes `builtin-cli`, since it selects what only
     the built-in CLI has;
   - the commands become `rnx-project image builtin` and `rnx
     project image builtin`, in both help strings and the README;
   - the public functions become `dispatch_builtin`,
     `mark_builtin_runner`, `is_builtin_runner` and
     `Context::image_builtin_surface`;
   - private names, tests, diagnostics and live prose that mean the
     built-in CLI follow, including `stock_dense`, which becomes
     `include_dense`.

   This is a deliberate source and command break. All known live
   callers are in this repository, and Codex found none in the
   adjacent repositories it checked. This record is the transition
   STYLE defers public spellings to. An alias would keep a `stock`
   spelling with no retirement date, which is the debt this record
   removes, and 0460 cut its public paths the same way. A build
   that names `stock-management` gets Cargo's unknown-feature error.
   `image stock`, in either command, gets the usage line, which
   names `image builtin`.
2. These spellings, values and bytes stay; a file that holds them
   may still change elsewhere:
   - VM-bound names: the legacy VM and its fallback routes,
     `Cause::Stock`, the column fallback fixture `cli-stock.rn`, the
     legacy file oracles, and the verification witnesses and data.
     They go when the VM retires;
   - the paired-installer oracle of Problem 2 with its keys. It is
     out of scope, and this record makes no retirement claim for it;
   - the ABI names of Problem 2, with the Rust items that define or
     mirror them (`StockRequest`). They change only with a new ABI
     version. A Rust name that differs from its symbol would hide
     the symbol from its definition;
   - the `stock-file` helper protocol. Renaming it changes how older
     builds are checked, which needs versioned helper rules;
   - every persisted "stock" value, in installed bundles, receipts,
     lock files and any other stored data the map finds;
   - frozen evidence, the bytes of the 0452 fixture, `plans/`, and
     unrelated meanings of the word.
3. Historical literals. The candidate may add or move a literal
   that an older layout needs: the old R feature string, the old
   rerun line, the old E path, and row 4's old path where the 0452
   fixture's consumers map it. Each is listed in the map with its
   path, location, reason and consumer. None adds a naming key, an
   exception or an alias.
4. The pin. The pinned slice changes only by the renamed local, in
   its two places, and its digest becomes the candidate's, predicted
   as 02cb9a09. Substituting `stock_dense` back for `include_dense`
   in the candidate's slice must give 2e41c5e1 exactly. No other
   pin and no installer order changes.
5. Compatibility. `approve_roles` becomes one ordered list of layout
   steps, newest first:
   - this record: the path, the feature name and its watcher;
   - 0460: its two paths;
   - 0454: its three roots.

   A source checkout's layout is the number of steps undone, decided
   once from the disk and the submitted manifest. Each step's
   changes must agree, all undone or none, and steps undo in order.
   Anything else is refused. The same decision drives the manifest
   projection and every coverage expectation that depends on the
   layout: the R feature list, the E read, and exactly one matching
   feature watcher in each R and E build script. It admits exactly
   four layouts: those of the candidate, f933fd75, 5626ae96 and
   4971151f. The submitted manifest is never rewritten. The 0452
   fixture keeps its bytes; its consumers map row 4's path to the
   live layout where they use it.
6. Identities. `tools/identity/inputs.tsv` is edited in place and
   stays sorted. The engine E, helper H, runner R and worker W are
   reproduced independently on the candidate and checked where each
   is exposed. The map predicts which change, and the candidate
   shows it. Identities go in receipts, never back into inputs.
7. Naming baseline. Renamed keys retire. Retained keys under a moved
   path change path. No key or exception is added. The committed
   baseline is the recount at the candidate.
8. Miri. `miri.json` changes only where a fixture source's bytes
   change, each pin refreshed from the final formatted bytes.
9. No execution or ABI change beyond the naming transition of
   Decision 1, whose help and diagnostic text it covers. The gate's
   per-record rows equal their base in W and T, in every phase and
   in dispatch. Test counts are unchanged, and the listed test names
   map one to one onto the base's through the map. The engine
   image's and the installed client's exported symbol sets are
   unchanged. A differing gate row is a stop for attribution, not a
   band question.
10. Measurement recipe. The identity recipe changes of Problem 5 are
    expected. If an input of the fixed-route measurement recipe must
    change, or the 0453 anchor approval no longer accepts the
    candidate, the record stops for a recapture decision.
11. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The record takes no timing. The
    docs successor runs before publication.
12. Following records: legacy VM retirement is next. Not placed: the
    ABI's `stock` names at the next ABI version, the helper protocol
    with versioned rules, the persisted values with a format
    version, and retiring older export layouts.

## Controls

1. Map. Before any edit, Codex writes, on f933fd75:
   - every tracked file outside `plans/` that contains "stock" in
     any case. A file with no built-in CLI occurrence that stays
     whole gets one reason. Every occurrence in any other file,
     changed or not, is listed by line with its kind and its
     verdict: rename, or stay with the reason;
   - every historical literal of Decision 3 that the candidate adds
     or moves, with its path, location, reason and consumer;
   - every reader of each moved path (`mod`, `#[path]`,
     `include_*!`, strings and scripts), and whether it resolves the
     path in another revision;
   - every site and configuration of the feature, the commands and
     their callers, and the public functions and their callers;
   - the ABI sites, the identity-input diff, the pin proof, the
     naming baseline delta, the Miri pins, the test-name changes,
     and the design of the layout steps with their negative
     controls.

   Both reviewers accept it, and the Results cite its hash. The
   candidate's delta from its plan is the map.
2. Residue. On the candidate, `git grep -i stock` outside `plans/`
   finds only the map's whole-file stays, byte-identical, its line
   stay rows, and its historical literals.
3. ABI. The defined dynamic symbols of the engine image and the
   installed client equal f933fd75's. The header's declarations
   and layout assertions are unchanged.
4. Pin. An independent proof on the exact slices: the base slice
   hashes to 2e41c5e1, the candidate's to the committed digest, and
   the candidate's with the inverse substitution to 2e41c5e1. A
   read-only run of `refresh_census.refresh(manifest, [], read,
   read, read, registry_only=True)` on the candidate, with `read`
   returning the checkout's bytes, returns the manifest unchanged.
5. Compatibility. In
   `export::tests::manifest_approval_follows_export_layout`, the
   candidate's controller approves the four layouts and refuses, at
   least: a step partly undone; steps undone out of order; a mixed
   manifest; a path missing or present at both names; a symlink; a
   duplicate; a near name; wrong order; and a changed role, kind or
   mode. The live coverage predicates are tested with the same
   layout decision. They refuse a feature list, E read or watcher
   from the other side of this record's step, and a missing,
   duplicate or wrong feature watcher. The candidate's controller
   exports f933fd75, 5626ae96 and 4971151f. Each matches the
   identities its record's Results cite, or its own controller's
   export where they cite none.
6. Configurations and commands. The root package builds and passes
   its tests with default features, with `builtin-cli` alone and
   with no default features. Cargo refuses `--features
   stock-management`. With valid arguments and environment,
   `rnx-project image builtin` and `rnx project image builtin` each
   build an image, and `image stock` with the same arguments prints
   the usage line in both.
7. Exclusions. The spellings, values and bytes of Decision 2 are
   preserved against f933fd75, every whole-file stay is
   byte-identical, and the 0452 fixture's digest is unchanged. No
   file under `plans/` changes except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with `--revision
   f933fd75`.
8. Final. One complete final on nano passes, the record's only
   final. Its Miri manifest check, export identity checks and gate
   rows are cited in the Results.
