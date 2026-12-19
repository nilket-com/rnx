# Implementation plan 0472: Adapters over a held iterator reach their terminal on the execution engine

Plan: plans/adr/0472_adapters_over_a_held_iterator_reach_their_terminal_on_the_execution_engine.md.

## Steps

1. Map on the published base a7930a89, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch;
   - the proof's grammar, with each accepted and refused form, the
     HIR node and line that decides it, and the walk's budget;
   - how the legacy VM consumes and leaves a held cursor under each
     admitted adapter and terminal;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. A consumer whose target is one or more adapters
over a local that holds an `iter()` or `std::iter::range` cursor now
lowers on the execution engine and consumes that cursor. The proof
runs only at terminal sites, after the direct chain and the bare
held check miss. It excludes `rev`, `next` and text sources, and it
admits at most 64 adapters, or 63 under `sum` and `product`, the
depth at which the legacy VM fails.
`qualified-iterator-source` moves from the legacy VM to execution
and still prints 2, so 45 of the 51 core examples select the legacy
VM in each native request, down from 46. Every case of the
differential gives the forced legacy result. Four programs keep
their legacy route and output but report a different first refusal,
as the map predicted. The record's one complete final passed all
115 checks.

The map (Step 1) has the ID fc75c84d, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 59d6fd6a. Claude (seq 54736) and Gemini
(seq 54741) accepted it. It confined the change to six files, one of
them production, and froze 174 sources with their forced legacy
results on a7930a89 in both native requests.

While mapping, Codex found that the legacy VM limits value nesting to 64
levels (`rune/crates/rune/src/runtime/env.rs:224-245`). On a7930a89,
`count` and `collect` over 64 held `take(1)` layers succeed and over 65
fail with the error that the value is nested too deeply to walk, limit
64; `sum` and `product`, which enter one more level, pass at 63 and fail
at 64. The direct chain on execution succeeds at those depths, so the
128-node walk bound alone would have turned errors into successes. Both
reviewers accepted capping the new proof at that depth as a narrowing of
Decision 1. Claude asked for the cap to be pinned for every consumer
before the change, and a supplement (`SHA256SUMS` a6d2f9ab) showed all
16 consumer forms succeed at the cap and fail one layer above with the
exact legacy diagnostic. Its 24 programs joined the differential, 198
per request.

The change, unsigned 68b5fe88 (tree 8737a82d), touches exactly the
map's six files, with 1,111 lines added and 27 removed:
- `rune/crates/rune/src/execution/lower/iter_terminals.rs` (+155,
  -21): `held_terminal_site` declines `next`, a wrong arity and a
  script-resolved terminal, then asks `held_chain`, which peels
  groups and the eight admitted adapters, counts them against the
  cap, and needs a local that `held_source` proves without a text
  pipeline. A new `Site::HeldAdapted` rebuilds that chain under the
  same bounds, and `call_terminal` now takes the chain from its
  site. Before a held `Vec`, tuple or object collection,
  `read_hint` reads the cursors the legacy size hint reads: from
  the outer layer inward, skipping below a `take` whose count is
  zero, stopping at `filter_map`, and reading a `chain`'s left side
  and then its right iterator. A bare held cursor keeps its single
  read.
- `rune/crates/rune/src/execution/frontend/iter_adapter_tests.rs`
  (+50): missing providers refuse `Method` before callback arity or
  operand lowering, and the spine and origin bounds at 126, 127 and
  128.
- the gap-hunt contracts of `iter_terminals` (+32) and
  `iter_adapters` (+55) in `rune/crates/rune/src/execution/tests/`:
  one admission overlay each for the three stored-source rows that
  now run on execution, with frozen cases and dispositions unchanged.
- `tests/routing_paths.rs` (+775, -6): the differential at ample
  work and the bounded-work prefix test; the `held-iter` refusal
  case moves to the positives.
- `tests/async_execution.rs` (+44): the pending-request interrupt.

On a7930a89 the held consumer's `Method` refusal masked any later
one. Once the site is admitted, lowering reaches each adapter's
operands and callbacks, so four programs that still select the
legacy VM now report a different first refusal. Their exit, stdout
and stderr are unchanged:
- `n.take(1).fold(0,|x|x)` and `n.map(|x,y|x).count()` report
  `Arity` and still fail at 1:45 with the wrong number of arguments;
- `n.take(1.max()).count()` reports `Arity` and still fails at 1:52;
- `let _=b"x";` in an untaken branch of a `take` count reports
  `ByteStr`, and the program still prints 1.

### Controls

Controls on the unsigned 68b5fe88 (hand-off `SHA256SUMS` 06ef9753,
`HANDOFF.md` df56f4f0, `controls.json` 32c65e3d, `scope.json`
53ad7cb0, `differential.json` aac2068c):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 198 cases give
  the frozen forced legacy exit, stdout and located stderr on the
  candidate's automatic route. The 139 admissions and the two execution
  controls, the direct chain and the bare held terminal, each print one
  execution selection; the 53 unchanged negatives keep their refusal and
  route. Every admitted adapter and consumer runs over a held `iter()`
  and a held range. A cursor advanced by `next` before `take(1)` gives
  `[2]`, then `Some(3)` through an alias and `None` through the binding;
  a binding reassigned inside the `take` count gives `[1]`, `Some(2)`
  and `Some(7)`. A cursor or `chain` operand moved through an alias
  fails or succeeds under each adapter and collection as the legacy size
  hint decides: `take(0)` gives `[]`, and in
  `n.chain(b1).take(0).chain(b2)` moving `b1` gives `[9]` while moving
  `b2` fails `Cannot read` before yielding. The effects cases print s,
  a, c and 1, and s, t, i, m, f and 2, once each in that order. With
  work 12, 40, 80 and 2,000, the legacy lines at N prefix the
  candidate's at N, which prefix the legacy lines at 64N, with the exact
  halt lines, and both complete at 2,000 with equal output. In both
  requests, a SIGINT sent once the program's pending request reaches the
  test server ends both engines with exit 130, one `ready` line and
  `interrupted`.
- Control 3. Scope. Product changes stay within the map's six files.
  Of the 51 core examples (`routes/RESULT.json` 2e4fa93f), 50 keep
  their engine, stdout and exit in both native requests, and
  `qualified-iterator-source` moves to execution, exiting 0 with 2.
  The corpus passed all 118 programs in each mode (CORPUS 1bf99bd5).
  The engine's seven, the helper's one and the installed client's
  zero defined dynamic symbols equal a7930a89's (`exports.json`
  ab631975).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision a7930a89`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on 68b5fe88: subjects, formatting,
Clippy, the preflight, the guard's 15, the tools, the final's 449
controls (4 ignored), `cross` and the 155 measurement cases passed. A
first draft, 8e3f4370, failed two formatting checks in
`tests/routing_paths.rs`; it was reformatted and replaced before any
gate ran. The Rune library passed 650 tests in its legacy configuration,
2,074 with execution and serde, 2,432 native and 2,402 optimized, the
same counts as 0471. The root suites passed 797, 736 and 725 tests (11,
8 and 8 ignored), two more each than 0471, and the async suite with the
REPL under test support passed 77, one more. The Polars suite passed 330
(2 ignored). The naming recount equals the committed 4,123 keys, and the
Miri manifest is unchanged. The compiler's dependency files list all six
touched Rust files across 37 recipes (`coverage/RESULT.json` 3c89dfe9).

Identities (`identity/manifest.json` 7052a523). All four change, as the
map predicted: the engine be9d4cb1 to cc03c410, the helper b718f778 to
5cbe04cd, the runner faa08c37 to e789aa3f and the worker 0e38f65f to
8615fe82. The bare helper's bytes (7fff618d) are unchanged; its ID
follows the engine's.

The gate, on nano, passed all 32 per-record rows against a7930a89
and all 32 cumulative rows against the anchor 48fe3b15 (RESULT
94e97d35), with the anchor's capture 3871a447 from cache. No row has
`ordinary_pass_all=false`. W, execution T at both sizes, growth and
the native-off inner counts are unchanged. Native-on setup T rises
by 12 in every program at both sizes.

Decision 7 reports it as loader work (`D7.json` b88bafb9), with zero
Ir unattributed. The installed binary has one more relative
relocation, 27,361 against 27,360, and `_dl_relocate_object_no_relro`
runs 12 more instructions. The gate's relocation phase attributes
all 12 to the loader with zero residual. For `shared_rows`, whose
frozen setup level allows 11, that attribution decides the level
check at both sizes, as in 0470. In the matched dispatch profiles,
gross dispatch T falls by 2,284 and the stack query by 2,296; with
`frame_dummy` paired by symbol, `.init` by ELF section and the other
anonymous addresses by their one-page shift, every row but the
loader's cancels. Dispatch W is unchanged. No inlining exception was
needed.

### Signing and final

Claude (seq 54758) and Gemini (seq 54764) accepted 68b5fe88.
The signed 347833ad has its tree (8737a82d), the plan 96f5e745
as its parent and the same message bytes; Claude checked all three
before the final.

The complete final on nano, FINAL-v1 on the signed 347833ad, passed all
115 checks in 3,729.8 s (RESULT 141484f0). Its export coverage
(4c88af03) is byte-identical to the coverage of Codex's export of
68b5fe88. Its `candidate-EXPORT.json` (6c11b264) differs from Codex's
(ff99ee88) only in provenance: the commit, archive and proof. Every
other field is equal, the engine cc03c410, the helper 5cbe04cd and the
runner e789aa3f among them. Its fixed-route gate (RESULT d2e0461c)
passed all 32 per-record rows against a7930a89 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache.
Every W and T total, per record and cumulative, equals the candidate's
gate, and all 16 native-on per-record rows have
`ordinary_pass_all=true`. Its native-on setup T rises by 12 at both
sizes, all of it loader work with zero residual.

### Follow-ups, unnumbered

- Next, by Decision 9: row 4's last cut, the qualified `Vec` path
  and token work (`qualified-vec-insert`, `qualified-vec-remove` and
  `qualified-vec-token`).
- Two direct chains that already run on execution differ from the
  legacy VM, and this record leaves them unchanged. A `chain` whose
  right operand was moved, or dropped by a later operand, yields
  `[1]` where the legacy VM fails to read, and can print before that
  failure point. A chain deeper than 64 adapters succeeds where the
  legacy VM fails on value depth. Each is a candidate for a record
  that makes the direct path match.
- Held text sources, `next` and `rev` over a held cursor, and
  adapters stored in a local stay outside the held proof.
- 0466's open decisions and 0468's follow-ups stay open. Compensated
  summation and the 16-CPU kernel gaps stay parked.
