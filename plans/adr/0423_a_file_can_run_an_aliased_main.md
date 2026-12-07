# ADR 0423: A file can run an aliased main

Status: Proposed

Base: published d5727ddd (ADR 0422).

## Problem

1. A file whose entry is a public re-export, such as `mod inner
   { pub fn work(_) { 7 } } pub use inner::work as main;`, never
   runs on the new engine. After an otherwise admitted compile,
   `legacy_alias_entry_refusal` in `src/engine.rs` reparses the
   root text, finds a `use` whose alias or last segment is
   `main`, or any wildcard, and returns a locationless `Import`
   refusal (Codex, seq 43383). It checks syntax only, so it also
   refuses a private import or a wildcard that exposes no
   `main`. Bare stock, standalone adapters, current-runtime apps
   and the stock image fall back to the old engine before
   effects. The reviewed Polars and Candle pair stops with ADR
   0421's compile error, so there the file runs only through
   `--engine=legacy`.
2. On 2026-12-07 the user ruled that this gap is fixed before
   `--engine=legacy` is removed (ADR 0424), so that removing the
   flag loses no stock-language program.
3. Rune already resolves these exports. A public import queues
   `Build::ReExport`, and `Query::import` walks the chain with
   the ordinary rules for visibility, wildcard priority,
   ambiguity and cycles before the stock unit links the final
   item under the exported hash. The execution collector
   publishes only its own function hashes, so the resolved
   binding is lost on the new engine's path.

## Decision

1. File admission takes the root's public `main` binding from
   the compiler's existing re-export resolution, the same one
   that feeds the stock unit, and carries the target function's
   identity and calling convention into the file runner. There
   is no text scan, no second resolver, no generated forwarding
   function, no source rewrite and no extra call or charge. A
   root function named `main` is found as before.
   `legacy_alias_entry_refusal` leaves the production file
   paths, the file runner and
   `src/verification/host_paths/engines.rs`;
   `src/config/execution.rs` keeps its current helper in this
   record. The resolved binding is available before the checked
   proofs, the async-root marking and the Bytes-return seal run
   on the target.
2. An aliased entry runs exactly as a direct `main` would. It
   gets the same one-element argument tuple, `env::args()`,
   value and `Result` rendering, lifecycle, budget,
   cancellation, loader and source maps. The resolved
   declaration's convention picks the sync or async driver, so a
   sync alias stays sync even when an async helper comes first.
   The alias grants no authority that a direct `main` would
   lack. The checked Polars and Candle proofs, the async-root
   marking and the Bytes-return seal start from the resolved
   target and admit only what they admit for a direct `main`. If
   enabling a proof would widen its authority, the implementer
   reports that before widening.
3. Malformed entries report what the old engine reports. A
   missing, inaccessible, ambiguous or cyclic import keeps the
   compiler's diagnostic and location. An export of a constant,
   a constructor, a non-function item, or a function of the
   wrong arity matches the oracle's exit status and stderr. None
   of these becomes a generic `Import`, and no second engine
   runs after script effects. Admitted executions and ordinary
   terminal entry errors match the oracle byte for byte. In the
   pair, a compiler diagnostic keeps ADR 0421's envelope
   (`compile_refusal(FrontendDiagnostic)` with the `compile
   error` prefix and source metadata) and must carry the
   oracle's underlying compiler message and location, with zero
   effects. Before scoring, the census freezes the oracle's
   exact output for each kind. Any novel mismatch goes to Claude
   and Codex as a named decision on the diagnostic format.
4. A body that stays outside admission keeps its route's
   existing policy: fallback before effects on stock routes and
   ADR 0421's terminal compile error in the pair. Admitted
   aliases move to one `execution` route event on bare stock,
   standalone adapters, current-runtime apps, the stock image,
   the pair and current-code retained routes. Historical locked
   executables keep their compiled behavior. `--engine=legacy`,
   ADR 0421's refusal, the private resume and every
   `vm_boundaries` row are unchanged.
5. A census on published d5727ddd, frozen and run before any
   product edit, defines success. It freezes the full matrix,
   with each cell's exact argv, map, budget, expected
   observation, applicable product and matching oracle. Its
   cases:
   - the five re-export positives, direct control and missing
     control of `tests/routing_cli.rs`;
   - the paired alias and non-pair control of
     `engine/image/tests/project-scalar-methods.sh`, plus a
     separate stock form that still refuses, so the retained
     `legacy_refusal` witness keeps a case once the alias moves
     to `execution`;
   - a checked paired positive, an aliased form of the admitted
     `sort-options` or `model-prefix` witness, and an aliased
     body with an existing unenrolled operation, whose marker
     must stay untouched in the pair;
   - arguments and `env::args()` equality, a scalar, unit, `Ok`,
     `Err` and a supported Bytes return;
   - a named async alias that suspends and resumes:
     `rnx_test::test_pending` on the test-support product
     against the stock oracle, and a production
     `time::sleep(1).await?` target for the shipped mode, and a
     sync alias after an async helper;
   - a deterministic budget halt, and a runtime fault after one
     marker, including one inside a mapped target;
   - a public multi-hop chain, an alias into a separately loaded
     or mapped module, and a wildcard without `main`;
   - the malformed kinds of Decision 3;
   - every original runnable source with a root re-export in the
     shipped demos, the routing fixtures, the Rune corpus and
     the 0421 workload inputs, found by parsing and resolving,
     not by grep.

   Real cases are counted apart from deliberate controls, and
   unique sources apart from launch cells. Each case runs
   through ADR 0422's stock or Candle and Polars oracle with
   native code off and on. The census also records each case's
   published automatic outcome on bare stock, the stock image,
   the pair's verified manager and direct app, and the
   applicable retained routes. Every run records exit, exact
   stdout and stderr, effects, and the source, map, executable
   and provider digests. Route evidence is captured apart from
   user stderr: structured `RNX_FILE_ROUTE_FD` events on images
   and `--debug-engine` on runners that expose only that.
6. On the candidate the frozen matrix replays. An admitted entry
   matches the oracle's exit, stdout, stderr and effects in both
   native modes, with exactly one `execution` route and no
   legacy continuation. A refusable body and the other unchanged
   controls keep their published terminal or fallback policy,
   with full output. Malformed aliases that d5727ddd misreports
   as a locationless `Import` change to the report of Decision
   3. Any stock-language success that still depends on
   `--engine=legacy` is reported before ADR 0424 is planned.
7. No new engine value, payload variant, sealed entry or
   dependency. The fixed-route gate keeps all 32 plus 32 rows
   and their bands. There is no new per-record timing target;
   the complete final keeps its 5,100-second deadline in
   `plans/impl/0338-final-limits.json`. One candidate, one
   scored gate, one complete final.

## Controls

1. The frozen census of Decision 5, with its receipt.
2. The candidate replay of Decision 6, with its receipt.
3. The root routing, async-test-support, project and
   `file-adapter-parity` witnesses carry the permanent alias
   cases, including the pair's alias moving from
   `compile_refusal(Import)` to `execution`.
4. The source inventory shows `vm_boundaries` unchanged, and the
   cross inventory lists any admission change beyond the frozen
   aliases.
5. The Rune suite, the corpus in both native modes and the
   gate's rows are unchanged in outcome.
6. One complete final.
