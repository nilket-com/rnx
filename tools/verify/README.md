# Cross-repository correctness verification

The launcher, `rnx-final stage cross` (`tools/final/src/cross.rs`), builds a dev-only Rust controller against rnx's locked Rune source
without changing the production pin or active lock. Rust performs live stock
and execution observations, classifications, comparisons and source/binary checks.

```
cargo run --locked -p rnx-final -- stage cross --suite all
```

Before launching, the runner checks every live product Cargo.lock, fork-Git
manifest pin, and both RUNE_VERSION constants against the root Rune revision.
It records the checked paths in `PIN-CONSISTENCY.json`. Historical `probes/`
graphs keep their independent source pins; generated `target/` files are excluded.
Run the guard's live-tree and drift controls, and the launcher's, with:

```
cargo test --locked -p rnx-final --test cross
```

By default the canonical monorepo engine under `rune/` is bound, checked-in
fixtures are used, and output goes to a new directory under `target/rnx-verify`.
The historical engine overrides (`--rune-rev`, `--rune-repo`, a `--rune-path`
other than `rune/`) are refused: they need a standalone historical checkout.
`--fixtures-root` and `--out` override the defaults; an `--out` inside the
checkout must be under the ignored `target/rnx-verify`, and none may be inside
the Rune tree. Inside a final, the output is the assigned payload directory. Every output directory must be new. Failed attempts retain their
raw files. The default eight build jobs are an allocation, not a scheduler:
callers must keep concurrent allocations within the correctness host's budget.

The default compiles the current repository's real registration. An explicit
`--registration-fixture /absolute/rnx-control-checkout` compiles that complete
control checkout and labels its receipts as a registration control. It must
contain the same checked-in verifier sources as this checkout. Registration
pins still apply; a changed registration cannot pass as equivalent. There is
no automatic copied-harness fallback.

This runner requires Linux, bubblewrap (`bwrap`), GNU `timeout`, `sha256sum`,
`readelf`, Git, the pinned Rust toolchain, and already available offline
Cargo dependencies. The runner records the bubblewrap version and fails if it
cannot create the required private namespace. Enrollment gives every child a
private filesystem tree at the historical logical path using a bind mount.
It never falls back to the host's historical tree.

The checked-in `tools/verify/fixtures` tree contains the census and enrollment
inputs and policy data; no external stock-observation archive is required. The
controller compares full compile-warning multisets for every admitted census
program, preserving source identity, spans, messages, auxiliary context and
multiplicity. It runs stock and execution children for each enrollment row. It generates
large repeat-byte stdin and filesystem content from checked-in specifications and
verifies their digests.

The controller and observer roles use the same dev executable and report that
identity explicitly. Its source is the actual `src/lib.rs`, compiled with
`cfg(test)` through a harness-free target defined only in the private manifest.
The normal Cargo manifest and lock remain unchanged. No observer API is added
to production rnx. The correctness runner does not measure performance; V1c
owns end-to-end timing acceptance and scheduling.

Cargo metadata and compilation run inside the private build namespace. The Rust
controller runs outside it and validates Cargo's complete artifact stream before
observing anything. Each enrollment child then uses one bubblewrap namespace;
the runner does not require nested user namespaces. Final acceptance is the
Rust-written `COMPLETE.json`, after suite, source, binary and host-file checks.

`--suite all` also runs the R1b embedding inventory and writes
`R1B-INVENTORY.json`. It enumerates production Rust syntax, live host handlers,
closed host argument/output policies, the 20 entry policies (including the explicit project-run boundary and the two legacy-only column preparation/fallback boundaries) and VM
construction boundaries. It asserts the session mutation-before-failure witness,
HTTP Bytes and async/runtime blockers, and the synchronous executor API.
Record 0197 routes one-shot paths through typed compile/prepare selection,
with whole-program pre-effect fallback. Runtime failure is terminal. Eval,
sessions, Jupyter, servers and retained-Unit selfchecks remain on legacy. The
source-wiring inventory asserts the owned routing edges and consumes Rune
types directly; Rune owns its exhaustive executor API invariant.

Source weights are computed from the checked-in L1 and census inputs, demos and
notebook cells. Compiler-resolved context references and ambiguous lexical method
names are reported separately. Raw notebook cells use the base context; their
counts do not claim admission of an assembled notebook with earlier cell bindings
or adapter modules. Function/method admission is conditional on the recorded
source forms, including inline versus stored iterator chains.

The Rune `native` suite runs the registry inventory with typed crate-private
metadata under its doc/execution profile. To run only the rnx controls:

```
cargo test --locked --lib routing_inventory
RNX_VERIFY_RUNE_ROOT=/absolute/rune cargo test --locked --lib routing_inventory -- --include-ignored
```

The second command needs the Rune checkout used to build the test. Fresh-clone
acceptance uses the bound cross-repository controller instead of that standalone
convenience test. R1b remains the live inventory and adds no engine certificates. E1 already
closed M8; the routing record does not reopen it. Record 0197 additionally runs
`cargo test --locked --test routing_cli` through the actual CLI for the full
census, demos and L1 corpus, with native off and on. Its raw per-case streams
and terminal RESULT.json live under target/routing-cli. The two approved clock
rows are reported separately as nondeterministic-clock, never byte-identical.
The approved L1 rows01903/01966/02213 have the named unit-clone difference:
legacy prints an owned empty Tuple as `()`, execution preserves Unit and prints
nothing. Exact streams/status plus a separate live typed Unit-root witness
must qualify each row; row and observation counts are separate. The policy
never applies to census or demos. Execution and compile-control class totals
are reported separately so compile agreement is not execution coverage.
`cargo test --locked --features project-sources --test routing_paths` covers
module fallback and explicit source-map admission. The explicit fresh gate
`cargo test --locked --features project-sources --test routing_projects -- --ignored`
builds a real generated assembly and compares it with an executable override
through `rnx project run`; changing engine flags must preserve lock/receipt
identity. Each adapter graph runs its own `execution_routing` integration test
against its actual binary, proving admitted pure code, pre-effect fallback for
uncertified adapter calls and no retry after a terminal script effect.

After a reviewed source change invalidates a live census registration pin, use
`python3 -B tools/refresh_census.py --before OLD --after NEW --path src/FILE.rs`.
The default validates without writing; add `--write` to apply the refresh.
Every named old pin must match OLD, every current pinned file must match NEW,
and unnamed drift is refused. Historical provenance and frozen cases are not
updated. Run cross after applying the reviewed refresh.

For the reviewed ADR 0224 registry repair, pass `--registry-before FILE` and
`--registry-after FILE` with the same explicit revision pair. The helper binds
the registry arrays, source hashes, exact added item and documentation delta
to `fixtures/0224_registry_refresh.json`; it updates only `registry_rows`.
