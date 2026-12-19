# Implementation plan 0473: Qualified Vec insert and remove reach a certified provider on the execution engine

Plan: plans/adr/0473_qualified_vec_insert_and_remove_reach_a_certified_provider_on_the_execution_engine.md.

## Steps

1. Map on the published base caf03ede, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch;
   - how the providers are certified, and what keeps a site on
     today's path when they are not;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and the store's invariants under each call;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
   - the report of Decision 4;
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

Outcome: accepted. `Vec::insert` and `Vec::remove`, called qualified
or held as a function value, now run on the execution engine through
certified providers, ready only when the `Vec` module installs them
as plain instance functions and no other registration touches the
names. The dot forms and the other `Vec` functions keep their route
and refusal. `qualified-vec-insert`, `qualified-vec-remove` and
`qualified-vec-token` move from the legacy VM to execution with the
same stdout and exit, so 42 of the 51 core examples select the legacy
VM in each native request, down from 45. This completes row 4 of the
early view. Every case of the differential gives the forced legacy
result. The first candidates stopped twice, at the gate's source check
and at Decision 6, and the reviewed redesign keeps both new IDs off
every function the scored programs execute. One provision of Decision
6 was bent for this record, for libc work in native-on setup, as set
out below. The record's one complete final passed all 115 checks.

### Map, stops and redesign

The map (Step 1) has the ID c1aaa1ed, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is aacbdde0. Claude (seq 54828) and Gemini
(seq 54834) accepted it. It confined the change to ten files, gave
the two operations their own readiness bits on the context, separate
from the `Object` method mask, and the IDs +0x99 and +0x9a with
arities 3 and 2. It froze 194 programs per native request, 176 cases
and 18 trait negatives, with their forced legacy results on caf03ede.

The map missed that the `fixed_intrinsic` selector would change at
source level. A first draft, 92427cbf, failed Clippy on redundant
guards. Its replacement, c20a93c0, passed Step 2, and the gate's
source check stopped it before measurement (`GATE/RESULT.json`
17cac25d). A supplement declaring the selector transition
(`SHA256SUMS` f51ef333; Claude seq 54847, Gemini seq 54852) gave
e38165c9, with the same Rust tree. Its gate passed all 32 per-record
and 32 cumulative rows (69b0d9be), but Decision 6 stopped it (`STOP.md`
c98ed1e8, `SHA256SUMS` 3bf9e382): execution W and T changed in two
scored programs, by +6 in `awfy_sieve` and -8 in `awfy_permute` per
iteration at size 1, inside `fixed_intrinsic`, `vec_constructor_call`
and `call_certificate`. Those are executed differences, which neither
the loader nor the inlining provision covers.

Claude (seq 54881) kept the stop and asked for a design that changes
no function the scored programs execute; Gemini (seq 54888) agreed,
and f51ef333 was withdrawn. Codex's supplement (`SHA256SUMS`
696381d3, `MAP.md` 28b4891d; Claude seq 54896, Gemini seq 54902)
keeps the 83-entry certificate table, its search bound and
`call_certificate` unchanged and certifies the two IDs only after
both numeric lookups miss, in the cold `number_intrinsic`. At run
time they reach `Executor::number_call` through `fixed_intrinsic`'s
existing default arm, which already sends unknown IDs there, and are
forwarded only on its numeric miss. Neither function appears in any
of the 52 retained profiles per side. The supplement added a strict
screen before any gate run: every profiled ELF body of the candidate
exports must match caf03ede's instruction bytes, masking only verified
external branch and RIP-relative displacements. The installed
launcher embeds the engine's byte size as four immediates in
`launch_bundle`, one of them executed once per request; Claude's
condition, accepted by Gemini, admits those four only when each
equals its own side's engine size, with opcode, register and width
unchanged.

The change, unsigned 01fc2abe (tree 0cb99462), touches exactly the
map's ten files, with 1,102 lines added and 10 removed:
- `rune/crates/rune/src/compile/context.rs` (+75): the separate
  readiness bits, closed by a repeated, non-plain, foreign or
  colliding registration and committed when the `Vec` module
  installs; `vec_mutation` also needs the function itself.
- `rune/crates/rune/src/execution/lower/host_callables.rs` (+11):
  a qualified `insert` or `remove` lowers to the intrinsic only for
  the exact associated hash of a ready provider. The call and the
  value share `host_value`.
- `rune/crates/rune/src/execution/code.rs` (+32, -3): the two IDs,
  the secondary lookup in `number_intrinsic`, now also
  `inline(never)`, and tests that both IDs miss the table and every
  competing family and that +0x9b to +0x9f stay invalid.
- `rune/crates/rune/src/execution/code/escape.rs` (+6, -3): both
  calls cannot return a function token, asserted explicitly since
  the table loop no longer covers them.
- `rune/crates/rune/src/execution/execute/number_methods.rs` (+12,
  -3): on a numeric miss, the two IDs go to `vec_mutation_call`
  before the numeric slots are read; every other miss stays
  `InvalidCode`.
- `rune/crates/rune/src/execution/execute/vec_constructors.rs`
  (+43): the cold helper checks the ID and count pair, the
  destination and argument ranges, and snapshots three slots.
- `rune/crates/rune/src/execution/heap.rs` (+55): `vec_mutation`
  checks the `Vec` tag and the write access before converting the
  index, then the bounds with the legacy detail. An insert pushes,
  which reserves, accounts and retains, then rotates the tail; a
  remove hands the element and its reference to the caller.
- `rune/crates/rune/src/execution/frontend/vec_constructor_tests.rs`
  (+86): readiness, collisions and substituted providers.
- `tests/routing_paths.rs` (+738, -1) and `tests/async_execution.rs`
  (+44): the differential and the pending-request interrupt.

### Decision 6 ruling

On 01fc2abe the screen passed (`logs/screen.log` 27d1f6c8): all
1,860 profiled bodies match, and the launcher's four immediates
equal 29,313,168 and 29,322,272 bytes on their sides. The gate passed
all 32 per-record rows against caf03ede and all 32 cumulative rows
against the anchor 48fe3b15 (RESULT f635e17e), with the anchor's
capture 3871a447 from cache and all 40 fixed selectors unchanged.
W, execution T at both sizes, growth and the native-off inner counts
are unchanged, so both executed differences of e38165c9 are gone.

Native-on setup T still differs, identically at both sizes. Ten more
relative relocations, 27,371 against 27,361, add 120 instructions in
the loader in every program. The rest lies entirely in three libc
routines, from -75 in `fib` to +1,581 in `awfy_permute`:
- `fib` -75, `loops` +6, `numeric_calls` +18, `shared_rows` 0,
  `awfy_sieve` +24, `awfy_permute` +1,581, `vec_iter_i64` +39 and
  `vec_iter_bool` +24.

Calls match by caller and callee, 422,464 per side in 1,920 groups
after the anonymous addresses are paired (`libc-aligned.tsv`
be00b307). Every differing instruction is an alignment branch: a
`memcpy` destination-alignment loop backedge of 12 instructions, a
`memset` loop backedge of 7 and a `strncmp` page-crossing check of 9.
In `awfy_permute`, `recursion::methods::analyze` makes the same 207
`memset` calls of 1,024 bytes at the same stack offset, each one loop
iteration longer, for +1,449. Nothing is unattributed. The same setup
differences appeared on e38165c9, so they follow the new image's
layout, not the record's code. Decision 6 admits only the loader and
inlining provisions, so Codex stopped (`STOP.md` 1233b714,
`checks/STOP.json` 1e97b17a).

Claude ruled (seq 54924), and Gemini agreed (seq 54929), to extend
Decision 6 for this record only to native-on setup T that lies wholly
in libc string and memory routines, when W, execution W and T,
growth and the native-off inner counts are unchanged, the strict
screen passed, calls match by caller, nothing is unattributed and
every gate band passes on its committed limits. Execution rows are
not covered, and the ruling sets no precedent for them. The largest
setup rise, +1,701 in `awfy_permute`, is within that row's frozen
allowance of 213,276. For `shared_rows`, whose frozen setup level
allows 11, the gate's relocation phase attributes all 120 to the
loader with zero residual, as in 0470 and 0472. The ruling's check is
`checks/D6-ruling.json` (c93c54f3); only the corpus ran after it.

### Controls

Controls on the unsigned 01fc2abe (hand-off `SHA256SUMS` 20093949,
`HANDOFF.md` 11f14f86, `controls.json` fb10ccdb, `scope.json`
8b1def7e, `routes/RESULT.json` c9e3e034):
- Control 1. The map and its supplement, above.
- Control 2. Differential. In each native request, all 194 cases give
  the frozen forced legacy exit, stdout and located stderr on the
  candidate's automatic route. The 140 positives each print one
  execution selection, through the call, a held value and a value
  called inside a script function. The 42 negatives keep their base
  refusal and route, 14 on `Method` and 28 on `Native`: the dot
  forms, the same forms beside a script type's own `insert` or
  `remove`, and the qualified calls of Decision 4's functions. The
  12 execution controls keep their route and output. The cases
  cover both index bounds on empty and non-empty vectors, negative
  and non-integer indexes, five non-`Vec` receivers, argument effects
  in the legacy order, moved receivers and arguments, wrong arity, a
  live iterator across the call, which fails with
  `Cannot write the receiver: it is being read`, a vector inserted
  into itself and removed again, and heap elements changed through
  another handle. The budget checks passed
  at work 12, 60, 200 and 4,000, and in both requests a SIGINT sent
  once the program's pending request reaches the test server ends
  both engines with exit 130.
- Control 3. Scope. Product changes stay within the map's ten files.
  Of the 51 core examples, 48 keep their engine, stdout and exit in
  both native requests, and the three of Problem 1 move to execution
  with the same stdout and exit. The corpus passed all 118 programs
  in each mode (CORPUS 684eb391). The engine's seven, the helper's
  one and the installed client's zero defined dynamic symbols equal
  caf03ede's (`exports.json` 3d00544a).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision caf03ede`.
- Control 5. The final, below.

### Checks and identities

Checks before hand-off, on nano, on 01fc2abe: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the measurement cases passed. The Rune library
passed 650 tests in its legacy configuration, 2,074 with execution
and serde, 2,432 native and 2,402 optimized, the same counts as 0472.
The root suites passed 799, 738 and 727 tests (11, 8 and 8 ignored),
two more each, and the async suite with the REPL under test support
passed 78, one more, as the map predicted. The Polars suite passed
330 (2 ignored). The naming recount equals the committed 4,123 keys,
and the Miri manifest is unchanged. The compiler's dependency files
list all ten touched Rust files across 37 recipes
(`coverage/RESULT.json` c7e748ec).

Identities (`identity/manifest.json` f4b77d77). All four change, as
the map predicted: the engine cc03c410 to 7a60ebf4, the helper
5cbe04cd to 609ff782, the runner e789aa3f to d1a87d26 and the worker
8615fe82 to 2034159e. The bare helper's bytes are unchanged; its ID
follows the engine's.

### Signing and final

Gemini (seq 54939) accepted 01fc2abe. The signed 88b06310 has its
tree (0cb99462), the plan cecdc5de as its parent and the same message
bytes; Claude checked all three before the final.

The complete final on nano, FINAL-v1 on the signed 88b06310, passed all
115 checks in 3,858.9 s (RESULT 68bd904e). Its export coverage
(876d22a5) is byte-identical to the coverage of Codex's export of
01fc2abe. Its `candidate-EXPORT.json` (60f9efbc) differs from Codex's
(3b3a867a) only in provenance: the commit, archive and proof. Every
other field is equal, the engine 7a60ebf4, the helper 609ff782 and the
runner d1a87d26 among them. Its fixed-route gate (RESULT cf150148)
passed all 32 per-record rows against caf03ede and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and all 16 native-on
per-record rows have `ordinary_pass_all=true`. Its native-on setup T
differences equal the candidate's at both sizes: the loader's 120 in
every program and the libc work the ruling covers.

### Family report, Decision 4

Of the other `Vec` instance functions whose qualified call refuses
today, `clear` and `pop` fit the same provider mechanism as they
stand; a body must keep exclusive write access, release each edge
once and, for `pop`, the `Option` result and the last edge's
transfer. `capacity`, `extend` and `resize` fit it for identity but
need more first: capacity parity with the legacy reservation,
iterator conversion with callbacks and a committed prefix on error,
and the clone proof for arbitrary held calls. The comparison and
ordering protocol names need a protocol certificate instead. None of
them would move a core example or a corpus program.

### Follow-ups, unnumbered

- Next, by Decision 8: row 5 of the early view, bytes and byte APIs,
  whose deciding control is a cross-engine byte round trip. Five core
  examples refuse on `ByteStr` in each request.
- Unplaced: `clear` and `pop` through the same providers, from the
  family report.
- The screen against unchanged machine code, and the launcher's size
  immediates, are this record's procedure, not a committed gate rule.
  Whether the gate should carry them, and whether libc alignment in
  setup should become a standing provision, is not decided here.
- 0472's follow-ups on direct chains, held text sources, `next` and
  `rev` stay open, as do 0466's open decisions and 0468's follow-ups.
  Compensated summation and the 16-CPU kernel gaps stay parked.
