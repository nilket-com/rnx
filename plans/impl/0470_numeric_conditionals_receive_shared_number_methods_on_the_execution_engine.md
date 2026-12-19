# Implementation plan 0470: Numeric conditionals receive shared number methods on the execution engine

Plan: plans/adr/0470_numeric_conditionals_receive_shared_number_methods_on_the_execution_engine.md.

## Steps

1. Map on the published base 914484a2, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch;
   - the proof's grammar, with each accepted and refused form, the
     HIR node and line that decides it, and the walk's budget;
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

Outcome: accepted. A full `if`/`else` whose arms all end in numeric
literals of one HIR kind now proves the receiver of a shared number
method, so the call lowers on the execution engine. The proof runs
only after `number_receiver` misses, only for shared names whose
script method set is open, and it visits at most 63 nodes.
`method-conditional-max` moves from the legacy VM to execution and
still prints 1, so 47 of the 51 core examples select the legacy VM
in each native request, down from 48. Every case of the differential
gives the forced legacy result. Three programs keep their legacy
route and output but report a different first refusal, as the map
predicted. The record's one complete final passed all 115 checks.

The map (Step 1) has the ID f5b57270, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 692cfe87. Gemini (seq 54475) and Claude
(seq 54478) accepted it. It confined the change to four files, one
of them production, and froze 52 sources with their forced legacy
results on 914484a2 in both native requests. It predicted the three
changes of first refusal, that all four identities change, no change
to the defined dynamic symbols, the naming keys or the Miri pins,
two more root tests in each configuration and one more async test
under test support.

The change, unsigned 4e354914 (tree c202ed97), touches exactly the
map's four files, with 582 lines added and 1 removed:
- `rune/crates/rune/src/execution/lower/number_methods.rs` (+54):
  `conditional_number_receiver` peels groups to an `If` with a
  fallback. It requires `Condition::Expr` guards, unlabeled arms
  with value tails, and tails that peel to `Lit::Signed`,
  `Lit::Unsigned` or `Lit::Float` of one kind. One range of 63
  steps counts every expression it inspects, groups included, and
  every arm, the fallback included. `call_number_method` tries it
  only when `number_receiver` gives nothing and passes the result to
  `Pair::new` as before.
- `rune/crates/rune/src/execution/frontend/number_method_tests.rs`
  (+43, -1): the existing test now admits line 46's source and two
  more, refuses five more forms with `Method`, and checks an empty
  context, the precedence changes and the walk at 63, 64 and 65.
- `tests/routing_paths.rs` (+441): the differential at ample work
  and the bounded-work prefix test.
- `tests/async_execution.rs` (+44): the pending-request interrupt.

On 914484a2 the outer call's `Method` refusal masked any later one.
Once the outer call is admitted, lowering reaches its argument and
every arm, so three programs that still select the legacy VM now
report a different first refusal. Their exit, stdout and stderr are
unchanged:
- `(if true{1}else{2}).max(1.max())` reports `Arity` and still
  fails at 1:40 with the wrong number of arguments;
- the same call in an unused function reports `Arity`, and the
  program still prints 7;
- `let _=b"B";` in the untaken arm reports `ByteStr`, and the
  program still prints 1.

### Controls

Controls on the unsigned 4e354914 (hand-off `SHA256SUMS` 429b578b,
`HANDOFF.md` ba7a63b2, `controls.json` e8dc30d6, `scope.json`
b930d669, `differential.json` 1e626f92):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 52 cases
  give the frozen forced legacy exit, stdout and located stderr on
  the candidate's automatic route. The 24 admissions and the
  existing `sqrt` control each print one execution selection; the 24
  unchanged negatives keep their refusal and route, 23 `Method` and
  one `Arity`. The effects case prints g, b, r and 3 once each, in
  that order. With work 12, 80, 200 and 2,000, the legacy lines at N
  prefix the candidate's at N, which prefix the legacy lines at 64N.
  The legacy VM halts at the first three budgets and the candidate
  at 12, each with the exact halt line, and at 2,000 both complete
  with equal output. In both requests, a SIGINT sent once the
  program's pending request reaches the test server ends both
  engines with exit 130, one `ready` line and `interrupted`.
- Control 3. Scope. Product changes stay within the map's four
  files. Of the 51 core examples (`routes/RESULT.json` 598fe9c0), 50
  keep their engine, stdout and exit in both native requests, and
  `method-conditional-max` moves to execution, exiting 0 with 1. The
  corpus passed all 118 programs in each mode (CORPUS e671e66c). The
  engine's seven, the helper's one and the installed client's zero
  defined dynamic symbols equal 914484a2's (`exports.json`
  5aa73a30).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 914484a2`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on 4e354914: development subjects,
formatting, Clippy, the preflight, the guard's 15, the final's 449
controls (4 ignored), `cross`, the 155 measurement cases and the
compile sweep passed. The Rune library passed 650 tests in its legacy
configuration, 2,074 with execution and serde, 2,432 native and 2,402
optimized, the same counts as 0469: the frontend cases extend an
existing test. The root suites passed 793, 732 and 721 tests (11, 8
and 8 ignored), two more each than 0469, and the async suite with
the REPL under test support passed 75, one more. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and the Miri manifest is unchanged. The compiler's dependency
files list all four touched Rust files across 37 recipes
(`coverage/RESULT.json` c910ee03).

Identities (`identity/manifest.json` b7f5163a). All four change, as
the map predicted, and reproduce independently: the engine fe274293
to a3b2232b, the helper 43447b7e to cddf8e0a, the runner e823f8ec to
e1bb6386 and the worker d6c9a5d3 to 2780dfe4. The bare helper's
bytes (7fff618d) are unchanged; its ID follows the engine's.

The gate, on nano, passed all 32 per-record rows against 914484a2
and all 32 cumulative rows against the anchor 48fe3b15 (RESULT
6b7d0ee6), with the anchor's capture 3871a447 from cache. No row has
`ordinary_pass_all=false`. W, execution T at both sizes, growth and
the native-off inner counts are unchanged. Native-on setup T rises
by 12 in every program at both sizes.

Decision 7 reports it as loader work (`D7.json` 0484df97), with zero Ir
unattributed. The installed binary has one more relative relocation,
27,354 against 27,353, and `_dl_relocate_object_no_relro` runs 12 more
instructions in both modes. The gate's relocation phase attributes all
12 to the loader with zero residual. For `shared_rows`, whose frozen
setup level allows 11, that attribution decides the level check at both
sizes. In the matched dispatch profiles, gross dispatch T rises by 4,360
and the stack query by 4,348. Pairing `frame_dummy` by symbol, `.init`
by ELF section and the other anonymous addresses by their one-page
shift, every row but the loader's cancels between the two. Dispatch W
rises by 12 in both and nets to zero. No inlining exception was needed.

A scratch attribution reader assumed that every raw dispatch delta
belonged to the loader. It failed before addresses were aligned and
the query subtracted, and a corrected reader passed on the same
retained profiles, with no product change, rebuild or gate rerun.

### Signing and final

Claude (seq 54505) and Gemini (seq 54503) accepted 4e354914. The
signed 29f856ab has its tree (c202ed97), the plan ae16cd12 as its
parent and the same message bytes; Claude checked all three before
the final.

The complete final on nano, FINAL-v1 on the signed 29f856ab, passed all
115 checks in 3,822.6 s (RESULT 79e18ee3). Its export coverage
(3aaecdb6) is byte-identical to the coverage of Codex's export of
4e354914. Its `candidate-EXPORT.json` (af442163) differs from Codex's
(a0affaf9) only in provenance: the commit, archive and proof. Every
other field is equal, the engine a3b2232b, the helper cddf8e0a and the
runner e1bb6386 among them. Its fixed-route gate (RESULT 8d785d93)
passed all 32 per-record rows against 914484a2 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache.
Every W and T total, per record and cumulative, equals the candidate's
gate, and all 16 native-on per-record rows have
`ordinary_pass_all=true`.

### Follow-ups, unnumbered

- Next, by Decision 9: row 4's next cut, indexed numeric receivers
  (`method-indexed-partial-cmp`). Held iterator adapters
  (`qualified-iterator-source`) and the qualified `Vec` path and
  token work follow as separate cuts.
- 0466's open decisions and 0468's follow-ups stay open. Compensated
  summation and the 16-CPU kernel gaps stay parked.
