# Implementation plan 0471: Indexed number vectors receive shared number methods on the execution engine

Plan: plans/adr/0471_indexed_number_vectors_receive_shared_number_methods_on_the_execution_engine.md.

## Steps

1. Map on the published base b20333d8, read-only, handed over for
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

Outcome: accepted. A direct index of a local vector now proves the
receiver of a shared number method when the vector starts as a
nonempty array literal of one numeric kind and every use of the
binding is a direct index with an integer key, so the call lowers on
the execution engine. The proof runs only after the existing local
and conditional proofs miss, for the same shared names as 0470's.
`method-indexed-partial-cmp` moves from the legacy VM to execution
and still prints `Some(<::std::cmp::Ordering>)`, so 46 of the 51 core
examples select the legacy VM in each native request, down from 47.
Every case of the differential gives the forced legacy result. Three
programs keep their legacy route and output but report a different
first refusal, as the map predicted. The record's one complete final
passed all 115 checks.

The map (Step 1) has the ID 922d2f2a, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 5671bf89. Claude (seq 54616) and Gemini
(seq 54622) accepted it. It confined the change to four files, one
of them production, and froze 74 sources with their forced legacy
results on b20333d8 in both native requests. It predicted the three
changes of first refusal, that all four identities change, no change
to the defined dynamic symbols, the naming keys or the Miri pins,
two more root tests in each configuration and one more async test
under test support.

The change, unsigned 63216e31 (tree d60ff37b), touches exactly the
map's four files, with 704 lines added and 7 removed:
- `rune/crates/rune/src/execution/lower/number_methods.rs` (+76):
  `indexed_number_receiver` peels groups to an `Index` whose target
  is a `Variable` with a recorded array-literal initializer, and
  proves its elements one kind other than `Char`. One pass over the
  function's shared expression store then records each occurrence
  of the binding and lets only an `Index` that targets that exact
  node consume it, with a key proven `I64` or `U64`. A call through
  the binding, a closure or async block that captures it, a grouped
  element write, a compound write other than arithmetic, or a
  written value not proven of the element kind gives no proof, as
  does any occurrence left unconsumed. `number_ungroup` bounds the
  group peel and passes its depth on to the scalar proofs.
  `call_number_method` tries the proof after the conditional one.
- `rune/crates/rune/src/execution/frontend/number_method_tests.rs`
  (+40, -1): the existing test now admits line 49's source and three
  more, refuses five more forms with `Method`, and checks four more
  sources in an empty context, the precedence changes and the
  `Assignment` refusal of a grouped element write on its own.
- `tests/routing_paths.rs` (+544, -6): the differential at ample
  work, the key chain at depths 126, 127 and 128 among its cases,
  and the bounded-work prefix test; the `indexed` refusal case moves
  to the positives.
- `tests/async_execution.rs` (+44): the pending-request interrupt.

On b20333d8 the outer call's `Method` refusal masked any later one.
Once the outer call is admitted, lowering reaches its key, argument
and any function body, so three programs that still select the
legacy VM now report a different first refusal. Their exit, stdout
and stderr are unchanged:
- `let v=[1];v[0].max(1.max())` reports `Arity` and still fails at
  1:35 with the wrong number of arguments;
- the same call in an unused function reports `Arity`, and the
  program still prints 7;
- `let _=b"B";` in an untaken branch of the key reports `ByteStr`,
  and the program still prints 2.

### Controls

Controls on the unsigned 63216e31 (hand-off `SHA256SUMS` 8e4655d8,
`HANDOFF.md` 562ba8e3, `controls.json` 372af478, `scope.json`
edbae178, `differential.json` e8daa999):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 74 cases
  give the frozen forced legacy exit, stdout and located stderr on
  the candidate's automatic route. The 26 admissions and the 0470
  conditional control each print one execution selection; the 44
  unchanged negatives keep their refusal and route, 43 `Method` and
  one `Arity`. `less` compares `Ordering` by value, and `nan` gives
  `None`. The effects case prints i, a and 3 once each, in that
  order. `v[{v[0]=2;0}].max({v[0]=4;0})` returns 2 and leaves 4:
  the element is read after the key and before the argument. An
  index past the end fails before its argument prints, and a
  negative index fails integer conversion, each located at the
  start of `v[i]`. With work 12, 80, 200 and 2,000, the legacy
  lines at N prefix the candidate's at N, which prefix the legacy
  lines at 64N.
  The legacy VM halts at the first three budgets and the candidate
  at 12, each with the exact halt line, and at 2,000 both complete
  with equal output. In both requests, a SIGINT sent once the
  program's pending request reaches the test server ends both
  engines with exit 130, one `ready` line and `interrupted`.
- Control 3. Scope. Product changes stay within the map's four
  files. Of the 51 core examples (`routes/RESULT.json` 7055222c), 50
  keep their engine, stdout and exit in both native requests, and
  `method-indexed-partial-cmp` moves to execution, exiting 0 with
  the same line. The corpus passed all 118 programs in each mode
  (CORPUS 231acceb). The engine's seven, the helper's one and the
  installed client's zero defined dynamic symbols equal b20333d8's
  (`exports.json` dd6424ad).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision b20333d8`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on 63216e31: development subjects,
formatting, Clippy, the preflight, the guard's 15, the final's 449
controls (4 ignored), `cross`, the 155 measurement cases and the
compile sweep passed. The Rune library passed 650 tests in its legacy
configuration, 2,074 with execution and serde, 2,432 native and 2,402
optimized, the same counts as 0470: the frontend cases extend an
existing test. The root suites passed 795, 734 and 723 tests (11, 8
and 8 ignored), two more each than 0470, and the async suite with
the REPL under test support passed 76, one more. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and the Miri manifest is unchanged. The compiler's dependency
files list all four touched Rust files across 37 recipes
(`coverage/RESULT.json` ac9c25e5).

Identities (`identity/manifest.json` 1563008b). All four change, as
the map predicted, and reproduce independently: the engine a3b2232b
to be9d4cb1, the helper cddf8e0a to b718f778, the runner e1bb6386 to
faa08c37 and the worker 2780dfe4 to 0e38f65f. The bare helper's
bytes (7fff618d) are unchanged; its ID follows the engine's.

The gate, on nano, passed all 32 per-record rows against b20333d8
and all 32 cumulative rows against the anchor 48fe3b15 (RESULT
81055dcb), with the anchor's capture 3871a447 from cache. No row has
`ordinary_pass_all=false`. W, execution T at both sizes, growth and
the native-off inner counts are unchanged. Native-on setup T rises
by 72 in every program at both sizes.

Decision 7 reports it as loader work (`D7.json` 36aa700e), with zero
Ir unattributed. The installed binary has six more relative
relocations, 27,360 against 27,354, and `_dl_relocate_object_no_relro`
runs 72 more instructions, 12 for each. The gate's relocation phase
attributes all 72 to the loader with zero residual. For `shared_rows`,
whose frozen setup level allows 11, that attribution decides the
level check at both sizes, as in 0470. In the matched dispatch
profiles, gross dispatch T rises by 36 and the stack query falls by
36: `____strtoul_l_internal` runs 36 fewer instructions in both and
cancels. Pairing `frame_dummy` by symbol, `.init` by ELF section and
the other anonymous addresses by their one-page shift, every other
row cancels. Dispatch W is unchanged. No inlining exception was
needed.

### Signing and final

Claude (seq 54650) and Gemini (seq 54659) accepted 63216e31. The
signed 3c3c51de has its tree (d60ff37b), the plan 9bb741bc as its
parent and the same message bytes; Claude checked all three before
the final.

The complete final on nano, FINAL-v1 on the signed 3c3c51de, passed all
115 checks in 3,802.4 s (RESULT 28d3160b). Its export coverage
(52f4654c) is byte-identical to the coverage of Codex's export of
63216e31. Its `candidate-EXPORT.json` (08751ae0) differs from Codex's
(58981933) only in provenance: the commit, archive and proof. Every
other field is equal, the engine be9d4cb1, the helper b718f778 and the
runner faa08c37 among them. Its fixed-route gate (RESULT bed28a48)
passed all 32 per-record rows against b20333d8 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache.
Every W and T total, per record and cumulative, equals the candidate's
gate, and all 16 native-on per-record rows have
`ordinary_pass_all=true`. Its native-on setup T rises by 72 at both
sizes, all of it loader work with zero residual.

### Follow-ups, unnumbered

- Next, by Decision 9: row 4's next cut, held iterator adapters
  (`qualified-iterator-source`). The qualified `Vec` path and token
  work (`qualified-vec-insert`, `qualified-vec-remove` and
  `qualified-vec-token`) follows as a separate cut.
- Known read-only vector uses such as `len` or a `for` loop over the
  vector, and range reads, stay outside the proof; a later record
  can admit them.
- 0466's open decisions and 0468's follow-ups stay open. Compensated
  summation and the 16-CPU kernel gaps stay parked.
