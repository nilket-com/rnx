# Implementation plan 0476: Main returning the length of a forwarded byte clone runs on the execution engine

Plan: plans/adr/0476_main_returning_the_length_of_a_forwarded_byte_clone_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 9ab8d0fc, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how `main`'s terminal consumer is proved and bound to its
     site, and which entry `main` uses;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, both first refusals of each mixed case, and the charges
     and releases the execution-only tests of Decision 5 expect;
   - the differential's cases with their forced legacy results on the
     base, or for frontend negatives their first diagnostics, expected
     candidate routes and reasons, and the budget and interrupt cases
     with their pass rules;
   - every pinned test and fixture whose route changes;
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
3. On the exact unsigned candidate, on nano: Controls 1 to 4, the
   identities, then the screen of Decision 6 on the exact exports,
   and only if it passes, the gate and the corpus. Commands and
   output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. A synchronous file whose resolved `main` ends in
one unconditional `.len()` of a sealed byte return chain now runs on
the execution engine. The frontend records the terminal length of the
resolved `main`, and lowering captures that exact call's operation.
Once every body is known, sealing proves the chain from `main` through
its forwarders to the one producer, under all of the sealed return's
existing conditions, and only then turns that one length operation into
the byte local's length call. The forwarders and the producer become
internal; `main` keeps the ordinary entry and returns the length as an
unsigned integer, and the byte-file entry is not selected. Without a
proof the program is unchanged. `byte-return-checked-use` moves from
the legacy VM to execution with the same stdout and exit, so 38 of the
51 core examples select the legacy VM in each native request, down
from 39. Every case of the differential gives the forced legacy result,
and no first refusal shifts. The record's one complete final passed all
115 checks.

### Map and change

The map (Step 1) has the ID 60ca2b32, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 124c2653. Claude (seq 55184) and Gemini (seq
55179) accepted it. It confined the change to nine files, five of them
production, and froze 78 file cases per native request on 9ab8d0fc: 25
that the change admits, six controls that already run on execution and
keep their route and result, and 47 negatives that keep their route
and first refusal, 40 `ByteStr`, six `Method` and one `Yield`. Every
negative is a runnable program, so no frontend-only negative was
needed. Three negatives would expose an unrelated `Arity` error once
the producer's refusal no longer applied; the map pinned them, and
they keep `ByteStr` at 16..21.

The change, unsigned a65c9f9e (tree 51ccd44a), touches exactly the
map's nine files, with 1,204 lines added and 32 removed:
- `rune/crates/rune/src/execution/frontend/byte_returns.rs` (+209,
  -19): the length site of the resolved `main`, with the receiver
  call, its capture and the format records; sealing that starts the
  chain at the site's callee, keeps `main` in the chain and the
  source-use proof, makes only the other members internal, refuses
  with the producer's refusal where an arity obligation remains, and
  patches the captured operation.
- `rune/crates/rune/src/execution/frontend.rs` (+6, -3),
  `rune/crates/rune/src/execution/lower.rs` (+11, -2) and
  `rune/crates/rune/src/execution/lower/host_callables.rs` (+1): the
  site passed through lowering, and the capture at the `len` arm.
- `rune/crates/rune/src/execution/heap/literal_bytes.rs` (+2): a
  test-only observation of a byte read.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+27,
  -5) and `.../tests/returns.rs` (+256, -1): the execution-only tests
  and the entries; the direct form's file check moves to success and
  its generic refusal stays.
- `tests/routing_paths.rs` (+651, -2) and `tests/async_execution.rs`
  (+41): the two pinned routes now select execution; the
  differential, the work boundary and the interrupt.

The patch checks that the captured operation is still the original
length of the same slots and that the template records form the
function's suffix. It appends the one argument word, moves it before
those records and moves each record's offset by one. Any mismatch
gives the producer's located refusal before any effect; only an
allocation failure is an error. A test forces an invalid capture and
requires `ByteStr` at the literal. The patched `main` passes the same
code validation as every function, and two template cases print
`0007` before the length. No opcode is added, and the client, the
generic length operation, the byte-file entry, execution and the store
are unchanged.

Before hand-off, the dependency reader stopped because the list of
changed paths had not been written; it was written from the commit,
compared with the map's paths, and the reader resumed and passed. No
source changed and no export was repeated.

### Controls

Controls on the unsigned a65c9f9e (hand-off `SHA256SUMS` 18e744be,
`HANDOFF.md` 9abf3279, `controls.json` b3e05e06, `scope.json`
e6a4f130, `routes/RESULT.json` 1c000b0b):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 78 cases give
  the forced legacy exit, stdout and located stderr on the
  candidate's automatic route: the 25 admissions and the six controls
  each print one execution selection, and the 47 negatives keep their
  route and first refusal. The admissions cover the example, the
  direct form, chains of two and three forwarders, a converted
  source, empty, NUL, high-byte and 4,097-byte literals, a push before
  the clone, an explicit grouped return, groups, a held copy, a
  reexported `main` across one and two modules, effects at every
  level in order, a panic in a forwarder, two template cases, a
  `Vec` length earlier in `main`, and names that collide with `len`
  or a member. The controls include `len` on a `Vec` and on another
  type. The negatives cover each consumer of Decision 2, a consumer in
  a helper, a second caller, function values of a member and of
  `main`, a second producer, an extra or non-final `return`, a label,
  `?`, `yield`, a cycle, an asynchronous entry, a parameter or arity
  mismatch and the mixed cases. At work 12 the candidate halts after
  11 complete lines, and at 60, 200 and 4,000 it finishes; each run's
  lines extend the forced legacy run's at the same work and prefix it
  at 64 times the work. A synchronous legacy run finishes rather than
  stopping on SIGINT, so the live interrupt uses an asynchronous
  negative: once the pending request reaches the test server, SIGINT
  ends it with one `ready` line, exit 130 and one interruption. On the
  admitted path a cancellation injected inside the leaf, on fixed and
  one-charge sliced execution, ends the run with no later work. On
  both drivers, the leaf's final clone fails with `StoreCapacity` one
  byte short of its threshold, six bytes for a three-byte literal or
  conversion, nine with a held copy and ten after a push, and
  succeeds at the threshold and one more; empty sources need two or
  three entries at zero bytes. The final copy is read once at its live
  length, its slot is released before the scalar returns, and no
  entry or byte survives any exit. Prepare and invoke refuse every
  member, the byte-file entry refuses every member and `main`, and
  `main` returns the length on each of repeated invocations.
- Control 3. Scope. Product changes stay within the map's five
  production files. Of the 51 core examples, 50 keep their engine,
  stdout and exit in both native requests, and
  `byte-return-checked-use` moves to execution, printing `once` and
  `2`. The corpus passed all 118 programs in each mode (CORPUS
  8ef0205a). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal 9ab8d0fc's
  (`exports.json` 073a30e3).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 9ab8d0fc`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on a65c9f9e: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0475. The root suites passed 805, 744 and 733 tests (11, 8 and 8
ignored), two more each, and the async suite with the REPL under test
support passed 81, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and the Miri manifest is unchanged. The compiler's dependency
files list all nine touched Rust files across 37 recipes
(`coverage/RESULT.json` b2274bac).

Identities. All four change, as the map predicted: the engine
28a411e8 to f42f758b, the helper a0ba1a96 to 18cf086e, the runner
69f759d4 to 61a1a50d and the worker c02acdc2 to 3543ac2b. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
3d0304a8). As the map required, it also covers the client's ordinary
file entry, which calls `PreparedInvocation::invoke`: all 1,584 engine
and 277 installed bodies match 9ab8d0fc's under the approved
normalizations, and the launcher's four engine-size immediates equal
29,332,720 and 29,339,736 bytes on their sides. The gate, on nano,
passed all 32 per-record rows against 9ab8d0fc and all 32 cumulative
rows against the anchor 48fe3b15 (RESULT 5597542f), with the anchor's
capture 3871a447 from cache and all 40 fixed selectors unchanged.
Scored W, execution T at both sizes, growth and the native-off inner
counts are unchanged.

Native-on setup T and native-off dispatch T rise by 72 in every
program at both sizes, all of it loader work (`D6.json` 07044910): the
installed binary has six more relative relocations, 27,380 against
27,374, and `_dl_relocate_object_no_relro` runs 72 more instructions.
The gate's relocation phase attributes all 72 to the loader with zero
residual. For `shared_rows`, whose frozen setup level allows 11, that
attribution decides the level check at both sizes, as in 0470 and
0472 to 0475. Outside the loader, the raw dispatch and query profiles
each gain the same 36 T in libc's `____strtoul_l_internal`, so it does
not reach the scored count. In native-on setup the libc routines show
no difference: calls match by caller, 422,464 per side in 1,920
groups, so Decision 6's libc provision was not needed. No row has
`ordinary_pass_all=false`, and nothing is unattributed.

### Signing and final

Gemini (seq 55197) accepted a65c9f9e. The signed c0b4252d has its tree
(51ccd44a), the plan 22b3d9fe as its parent and the same message
bytes; Claude checked all three before the final, and Gemini (seq
55207) confirmed the signed commit.

The complete final on nano, FINAL-v1 on the signed c0b4252d, passed all
115 checks in 3,760.8 s (RESULT e90839a1). Its export coverage
(955a26d1) is byte-identical to the coverage of Codex's export of
a65c9f9e. Its `candidate-EXPORT.json` (a358c7fb) differs from Codex's
(f16ea320) only in provenance: the commit, archive and proof. Every
other field is equal, the engine f42f758b, the helper 18cf086e and the
runner 61a1a50d among them. Its fixed-route gate (RESULT fb353527)
passed all 32 per-record rows against 9ab8d0fc and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`. Its native-on setup T and native-off
dispatch T rise by 72 in every program at both sizes, all of it
loader work with zero residual.

### Follow-ups, unnumbered

- Next, by Decision 8: row 5's next cut, `byte-push-alias`, a byte
  local pushed into itself in a branch that never runs, as in
  `if false {x.push(x)}`, followed by a legal push of an integer. The
  row 5 view finds that the self-push argument is today a forbidden
  second use, that the dead branch must not be folded away, and that
  a live self-push must give the located expected-number error.
  `byte-partial-match` follows, and with it row 5's six examples are
  done; the rest of row 5 is the byte API surface, constants and
  sessions, the host boundary and the round-trip exit test.
- The map found that a synchronous legacy run finishes rather than
  stopping on SIGINT, so live interrupt tests of synchronous programs
  compare nothing; later records use an asynchronous negative for the
  live signal and injected cancellation on the admitted path, as
  here.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
