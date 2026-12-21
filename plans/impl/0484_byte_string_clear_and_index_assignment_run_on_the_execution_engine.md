# Implementation plan 0484: Byte-string clear and index assignment run on the execution engine

Plan: plans/adr/0484_byte_string_clear_and_index_assignment_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 3b51e394, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the receiver, the method, the assignment, the key and the
     value are proved, why no admitted key or value can reach the
     receiver, and how each error is raised in the legacy VM's order;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, both first
     refusals of each shifted case, and the charges and releases the
     execution-only tests of Decision 5 expect;
   - the differential's cases with their forced legacy results on the
     base, or for frontend negatives their first diagnostics, expected
     candidate routes and reasons, and the budget and interrupt cases
     with their pass rules;
   - every pinned test and fixture whose route changes, including
     programs that shell scripts, C tests and Python tools generate;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, the engine image's
     controls, `cross` and the measurement cases.

   Both stack headroom tests and the compile-time allocation comparison
   of Decision 6 pass before the suite. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file.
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

Outcome: accepted. On a proven byte local, its named clones and a proven
conversion of a `String`, `x.clear()` and `x[k] = v` now run on the
execution engine wherever 0483's read runs, when the key and the value
each pass 0483's key grammar and its scalar proof. Each mutates the
local's own bytes in place, once, and gives the unit value. `clear`
keeps the capacity, and the assignment gives the legacy result in the
legacy order: a fault in the key, then a fault in the value, each at its
own span; then the key's conversion to an index and the value's
conversion to a byte, each at the assignment; then the bounds check
against the live length, with the vector's out-of-bounds message; and
otherwise the written byte. No opcode is added and no error detail is
new. The first candidate passed every check, and no core example moves:
36 of the 51 still select the legacy VM in each native request. Every
case of the differential gives the forced legacy result, and the
record's one complete final passed all 115 checks.

### Map and change

The map (Step 1) has the ID 7c937d24, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 0272dcd9. Claude and Gemini (seq 56017) accepted it. It
confined the change to ten files, six of them production, and froze 563
file cases per native request on 3b51e394: 443 that move to execution,
297 from `ByteStr` and 146 from `Method`, 242 of which fail at run time
as legacy does; 30 that already run on execution and keep their route
and result; and 90 that keep the legacy VM. Four of the 90 shift their
first refusal from `ByteStr` at the byte initializer to `FormatSpec` at
the `255` in a function that refuses on its own, before or after `main`,
as in 0481 to 0483. The map pinned every first refusal, span and kind,
2,052 positions in all, and every run-time error by message and
location, and accepted no other shift.

The receiver is proved as in 0481. In the proof's walk, a mutation's
receiver is found by following the clone edges of the block back to
their root, without allocating, and the root must be a bound byte-string
literal or a proven conversion. Only a plain assignment whose left side
is an index qualifies: a group around the receiver, as in `(x)[0]=122`,
is admitted, while a grouped destination, `(x[0])=122`, remains the
frontend's `Cannot assign to expression`, and compound assignment keeps
the legacy VM. `clear` qualifies as the byte type's own associated
function with no arguments. Everything else in the proof stands, so a
move, a rebinding, a capture, a store and any other escape still veto
the local, and a mutation only adds an allowed use, which a veto
overrides. At emission the hook runs out of line and looks up the
receiver's live slot before either key proof; an ordinary vector or
object assignment misses there and takes its unchanged path, and a
disagreement on an admitted local refuses at compile time instead of
falling back to an ordinary store.

Both mutations extend 0482's private call again. `clear` is one slot
followed by a tag four below the maximum word, and the assignment three
slots, the receiver, the key and the value, followed by a tag five below
it, both above the largest code size by a static assertion. The seal
accepts three slots only for this call, one decoder serves sealing and
execution, and both reject an output slot that overlaps an input and a
scalar slot that overlaps the receiver. The cold handler converts the
key with the existing `index_value`, then the value with the existing
`u8` coercion, and only then writes through the store's new mutable byte
access, which checks the live length and raises the existing
out-of-bounds detail. The messages are the legacy VM's:
``Failed to convert value `256` to integer `u8` `` and
``Index out of bounds, the length is `3` but the index is `3` ``.

The change, unsigned d5c1a585 (tree a6d177d5), touches exactly the map's
ten files, with 2,623 lines added and 50 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+108, -13):
  the receiver's root, the walk's allowed uses for both mutations and
  their emission.
- `rune/crates/rune/src/execution/lower.rs` (+31, -23): the index
  assignment moved out of line, trying the byte hook before the
  unchanged ordinary body.
- `rune/crates/rune/src/execution/code/literal_bytes.rs` (+159, -1) and
  `rune/crates/rune/src/execution/code.rs` (+8, -4): the tags, the
  decoder, the overlap check, the seal's acceptance of three slots and
  their tests.
- `rune/crates/rune/src/execution/execute/literal_bytes.rs` (+27): the
  conversions in order in the cold handler.
- `rune/crates/rune/src/execution/heap/literal_bytes.rs` (+31): the
  store's clear and write, each with a test-only observation.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+510):
  the execution-only tests.
- `rune/crates/rune/src/hir/arena/tests/empty_literals.rs` (+1, -1): the
  arena's refusal, now `pop`.
- `tests/routing_paths.rs` (+1,698, -8) and `tests/async_execution.rs`
  (+50): the differential, the work boundary, the interrupts and the
  moved pins.

No opcode, certificate table entry, error detail, store implementation,
client or public function changes.

### Controls

Controls on the unsigned d5c1a585 (hand-off `SHA256SUMS` 5b649cef,
`HANDOFF.md` b001d5a3, `scope.json` 39f7c115, `routes/RESULT.json`
cf95ed10):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 563 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 443 admissions and the 30 controls each print one
  execution selection, the 90 negatives keep their route and, but for
  the pinned shifts, their first refusal, and all 2,052 positions match
  the map. The admissions cover empty and nonempty bound literals,
  clones, clone chains, conversions and their clones, each followed by
  `len`, `capacity`, `is_empty`, both ends, a read, a push and a clone;
  a push after `clear` that reuses the capacity of `b"abc"`, and a first
  push on `b""` that grows it from 0 to 8; a clone of cleared bytes;
  keys 0, the last index, the length and one past it, -1 and both
  integer maxima, and values 0, 127, 128, 255, 256, -1 and both integer
  maxima; every precedence pair, including `x[-1]=1/0`, where the
  division wins, `x[-1]=256`, where the key's conversion wins, and
  `x[0]=256` on empty bytes, where the value's conversion wins over the
  bounds; and mutations in a `while` loop over every index, in `main`
  and a helper, after output, beside a sibling, as the last expression,
  discarded, beside saved and sealed values, and in synchronous and
  asynchronous files and generic compilation. The negatives cover all
  ten compound operators, with overflow and underflow; a moved alias,
  through which legacy changes the original; keys and values that push
  to the receiver, `x[{x.push(100);3}]=1` and `x[0]={x.push(100);120}`;
  a read as an operand, `x[0]=x[1]`; float and string values;
  `clear(1)`; literal and computed receivers; `pop`, `extend` and the
  other byte methods; a grouped destination; sessions and a context
  without the default modules. At work 12 the candidate halts after 12
  lines, and at 60, 200 and 4,000 it finishes all 22; each run's lines
  extend the forced legacy run's at the same work and prefix it at 64
  times the work. Three live interrupt files exit 130 with one `ready`
  line in both requests. On fixed and sliced execution, neither mutation
  admits a store entry or changes the charge: a literal of length n
  stays at one entry and n bytes before and after, `b"abc"` cleared
  twice and pushed stays at 3 bytes, `b""` cleared and pushed grows from
  0 to 8 bytes as the push's own growth, and fails without change one
  byte short, and a clone keeps its own bytes. A test-only observation
  at the write and the clear records one event per successful mutation,
  a repeated clear and a write of the same byte included, and none for a
  failed assignment. A slice paused before the mutation performs it once
  on resuming, one paused after it does not perform it again, and fuel
  exhaustion, cancellation and drop at either pause release everything.
  A corrupted descriptor in `main` or a helper, at each word and with an
  overlapping slot, fails with `InvalidCode` before any mutation, and
  every exit leaves zero entries and bytes.
- Control 3. Scope. Product changes stay within the map's six production
  files. All 51 core examples keep their engine, stdout and exit in both
  native requests, 15 on execution and 36 on the legacy VM. The corpus
  passed all 118 programs in each mode (CORPUS 6ae66c26). The engine's
  seven, the helper's one and the installed client's zero defined
  dynamic symbols equal 3b51e394's.
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate and
  with `--revision 3b51e394`.
- Control 5. The final, below.

The map searched 6,527 tracked files for pinned routes, including the
programs that shell scripts, C sources and Python files generate. Eight
expected refusals in `tests/routing_paths.rs` move, six that clear a
proven local and two that assign through an index, keeping their output.
The arena's `execution_bytes_refused`, which used `clear` as its
refusal, keeps its name, selector and refusal with `pop` on `b""`. The
C16g stock oracle does not change; the equivalent files of its
`methods/clear`, `mutation/set`, `set-oob`, `set-negative` and `set-i64`
cases move to execution with the forced legacy output, and its
`mutation/alias-set`, `mutation/slice-copy` and `effects/set` cases keep
the legacy VM.

Claude also probed the candidate's development build against forced
legacy, outside the differential, with 47 programs in both native
requests. All gave the same stdout and exit, and the 13 that fail gave
byte-identical diagnostics. A `while` loop writing every index, a
grouped receiver, a clear and first push on `b""` giving `(1, 8, 65)`
and reads saved before and after a write ran on execution; compound
assignment, an alias, effects in the key or value, float and string
values, `clear(1)`, `pop`, `extend` and tuples holding the bytes, which
escape, kept the legacy VM.

### Checks, identities and gate

Checks before hand-off, on nano, on d5c1a585: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls and Clippy, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0483, since the new checks extend
existing tests. The root suites passed 821 tests with default features,
749 without them and 760 with the built-in modules only (11, 8 and 8
ignored), two more each, and the async suite with the REPL under test
support passed 89, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and all 48 Miri pins are unchanged. The compiler's dependency
files list all ten touched files across 37 recipes
(`coverage/RESULT.json` f5a8e108).

Before the suite, compilation itself allocated exactly as on 3b51e394:
on the map's 42 inputs, ten direct and grouped forms of ordinary vector
and object assignment and the 32 gate programs, the base's and the
candidate's allocation events both equal the map's trace (bee3bb81),
60,890 events in order, by operation and size. Both stack headroom tests
passed, and the candidate returns the base's result at all 261 nested
associated-call depths that succeed on 3b51e394. No recursive lowering
frame grows: `assign` shrinks from 4,264 to 2,408 bytes, and
`block_body` at 7,144, `call_associated` at 8,904, `inner_index` at 552,
`byte_index` at 3,512, `bind_local_bytes` at 2,984,
`byte_query_or_clone` at 3,336 and `number_receiver` at 904 are
unchanged.

Identities. All four change, as the map predicted: the engine acabbf71
to b18b40a2, the helper 0af0bf2c to 109079c2, the runner aa1cde53 to
65f1ff16 and the worker daeb6b66 to 6cf626a3. The bare helper's bytes
are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed: all 1,584 engine and
277 installed bodies match 3b51e394's under the approved normalizations,
with their multiplicities, and the client's entry choice, ordinary
preparation and synchronous closure, and the observer's preparation and
closure, match. The gate, on nano, passed all 32 per-record rows against
3b51e394 and all 32 cumulative rows against the anchor 48fe3b15 (RESULT
fc9e7608), with all 40 fixed selectors unchanged (`D6.json` d8e596d4).

No W, execution, growth or native-off count moves, and every inner count
is unchanged at both sizes. The one scored difference is in native-on
setup, which rises 12 T at each size of every workload. It is loader
work: the installed image has one more relative relocation, 27,401 to
27,402, and `_dl_relocate_object_no_relro` rises from 381,167 to
381,179. The dispatch profile accounts for it: dispatch T falls 12 and
its subtracted stack query 24, because the 102 `strtoul` calls of the
thread attribute query cost 24 less in both, leaving only the loader
after the addresses are aligned. The native-on setup calls into string
and memory routines match by caller, 422,464 per side in 1,920 groups.
No row has `ordinary_pass_all=false`; the two native-on setup levels of
`shared_rows` have `ordinary_pass=false`, 12 against the frozen
allowance of 11, and pass on the frozen check with zero residual under
the relocation rule.

### Signing and final

Gemini (seq 56040) and Claude accepted d5c1a585. Before the final, Codex
removed disposable build output, first this record's and then, in a
scope Claude named, the Cargo targets of the published 0473, 0476 and
0477 (receipt 252fb616), leaving 224.1 GB free. The signed d4a5773c has
its tree (a6d177d5), the plan 22d1f41b as its parent and the same
message bytes; Claude checked all three before the final.

The complete final on nano, FINAL-v1 on the signed d4a5773c, passed all
115 checks in 3,873.2 s (RESULT 0871bec6). Its export coverage
(39c2df22) is byte-identical to the coverage of Codex's export of
d5c1a585. Its `candidate-EXPORT.json` (8b53e753) differs from Codex's
(cbe633f4) only in provenance: the commit, archive and proof. Every
other field is equal, the engine b18b40a2, the helper 109079c2 and the
runner 65f1ff16 among them, and the engine, helper and installed exports
are byte-identical. Its fixed-route gate (RESULT caf70e66) passed all 32
per-record rows against 3b51e394 and all 32 cumulative rows against the
anchor 48fe3b15, with its capture 3871a447 from cache and all 40 fixed
selectors unchanged. Every W and T total, per record and cumulative,
equals the candidate's gate, and no row has `ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next: the rest of the byte family, planned jointly by Claude, Codex
  and Gemini before the next record. The plan starts from shared
  identity and aliasing, which mutation through a moved local, an
  argument or a computed receiver needs, and covers the remaining
  methods on a proven local, such as `pop`, `truncate` and `extend`, and
  compound assignment through an index, which reads the byte as an
  unsigned 64-bit integer before converting back. Indexing keeps its
  three gaps: range keys, keys from calls, constants or parameters, and
  the loop variable of a `for` over a range. After the byte family come
  constants and sessions, the host boundary, and the binary round trip
  through both engines as the exit test.
- 0483's question stays open: whether the public `Detail` enum should be
  marked non-exhaustive.
- 0481's follow-up stays open: the lowering depth bound should cover
  associated-call chains, so that a long chain gets a diagnostic instead
  of a stack overflow.
- 0473's follow-ups stay open: whether the gate should carry the screen
  and the libc provision, and `Vec` `clear` and `pop`. So do 0472's on
  direct chains, held text sources, `next` and `rev`, 0466's open
  decisions and 0468's follow-ups. Compensated summation and the 16-CPU
  kernel gaps stay parked.
