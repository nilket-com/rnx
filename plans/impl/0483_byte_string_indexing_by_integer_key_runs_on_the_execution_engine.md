# Implementation plan 0483: Byte-string indexing by integer key runs on the execution engine

Plan: plans/adr/0483_byte_string_indexing_by_integer_key_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 89149301, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the receiver, the index and the key are proved, why no
     admitted key can reach the receiver, and how a literal receiver
     is materialized, read and released on success and on each error;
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

   Both stack headroom tests pass before the suite. A compile-only sweep
   of every configuration the final builds for a touched package, with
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

Outcome: accepted. Wherever 0482's ends run on the execution engine,
`x[k]` now reads one byte there too, on the same receivers under the
same proof: a proven byte local, its named clones and a proven
conversion of a `String`, and an immediate byte-string literal, grouped
or not, which becomes one fresh charged leaf released before evaluation
continues. The key is admitted only when it is built from integer
literals, proven integer locals, groups, negation and integer arithmetic
alone, and the scalar proof types it as a signed or unsigned 64-bit
integer. Each read gives the legacy result: a fault in the key at the
key, the conversion error for a negative key even on empty bytes,
`Panicked: missing bytes slice` for a converted key at or past the live
length, and otherwise the byte as an unsigned 64-bit integer. No opcode
is added, and the error enum gains one public variant. The first two
candidates stopped under Decision 6, at the screen and at the gate, and
each was replaced after a source fix; the third passed. No core example
moves: 36 of the 51 still select the legacy VM in each native request.
Every case of the differential gives the forced legacy result, and the
record's one complete final passed all 115 checks.

### Map, supplements and change

The map (Step 1) has the ID 92764b33, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 05c147d1. Claude and Gemini (seq 55886) accepted it. It
confined the change to ten files, seven of them production, and froze
267 file cases per native request on 89149301: 173 that move to
execution, 170 from `ByteStr` and three from `Method`, 55 of which fail
at run time as legacy does; 12 that already run on execution and keep
their route and result; and 82 that keep the legacy VM. Four of the 82
shift their first refusal from `ByteStr` at the read to `FormatSpec` at
the `255` in a function `f` that refuses on its own, as in 0481 and
0482. In generic compilation two more programs keep `ByteStr` but move
it from the read to a literal that generic compilation does not seal,
and both run on execution as files. The map pinned every first refusal,
span and kind, and every run-time error by message and location, and
accepted no other shift.

The map proves the key twice, independently. A recursive form check,
with an explicit work stack and a closed list, admits only signed and
unsigned literals, locals, groups, negation and the five arithmetic
operators, at any depth; every other form refuses, so a block with an
integer tail, a numeric method whose argument pushes to the receiver, a
constant, a range, an index, an assignment and an await all keep the
legacy VM. The existing scalar proof then types the whole key. A local
in the key qualifies when its initializer and every direct write, dead
branches included, keep one integer type; a parameter, a pattern binding
and the variable of a `for` loop over a range do not. Because a local in
the key may be declared after the byte initializer, the proof looks
ahead over the plain `let` statements of the block, restores the binding
list on every return and checks the real bindings again at emission,
where a disagreement refuses at compile time.

The read extends 0482's private call again. With one slot, the call
keeps its existing forms; with two, a receiver and a key slot, it is an
index read, followed by a third tag word one below 0482's two, again
above the largest code size by a static assertion. The seal accepts the
two-slot form only for this call, and one decoder serves both sealing
and execution. The cold handler converts the key with the existing
`index_value` before it reads the store, reads the live bytes once and
raises the new `Detail::MissingBytesSlice` on a miss, the counterpart of
`MissingStringSlice`. That variant is appended to the public `Detail`
enum, which is not marked non-exhaustive, so code outside this
repository that matches it exhaustively needs a new arm; nothing in this
repository does. `Detail` keeps its size and alignment of 32 and 8
bytes, and `Error` its 88 and 8.

Both stops are part of this record. The first candidate, 0e52ac26,
stopped at the screen before any gate: `Executor::fixed_intrinsic`,
which the scored `awfy_sieve` executes, changed from 4,550 to 4,514
bytes, because its tail jump to the vector constructor became a call
once the cold handler read the function's slot count. The first
supplement (a97d143f, manifest 2ff3a7c7) kept the seal's checks and
bounded the slots at run time against the top frame's live length, which
both drivers keep equal to the frame's base plus its slot count; tests
corrupt each operand to exactly the frame's end above a live caller. The
second candidate, a2ade416, passed the screen and every check before the
gate, but the gate (RESULT ca4c1de3) showed `shared_rows` spending 158
more native-off T in the libc allocator at both sizes, and 242 more
native-on setup T, with equal malloc calls by caller. The cause was in
this record's lowering: on an ordinary index the key proof allocated its
work stack before the receiver was known to be bytes, one 16-byte
allocation and release per vector or object index, ten for
`shared_rows`. The second supplement (d3d6d046, manifest c7c18043)
checks for a byte literal without allocating before any key proof, and a
test of compilation itself now shows the replacement's allocation events
equal to the base's, event for event and size for size, where the
stopped build adds the extra pairs. Gemini (seq 55897 and 55935) and
Claude accepted both supplements, and no limit, selector or allowance
changed.

The change, unsigned 52bf9af8 (tree ef0344d2), touches exactly the map's
ten files, with 2,698 lines added and 37 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+149, -17):
  the receiver-first index hook, the proof-only lookahead, the receiver
  exception for an admitted read and the write veto.
- `rune/crates/rune/src/execution/lower/number_methods.rs` (+26): the
  key's form check beside the scalar proof.
- `rune/crates/rune/src/execution/lower.rs` (+8): the hook, with the
  unchanged ordinary index body moved out of line.
- `rune/crates/rune/src/execution/code/literal_bytes.rs` (+72) and
  `rune/crates/rune/src/execution/code.rs` (+3, -2): the tag, the
  decoder and the seal's acceptance of two slots.
- `rune/crates/rune/src/execution/execute/literal_bytes.rs` (+24, -9):
  the cold read.
- `rune/crates/rune/src/execution/detail.rs` (+3): the new variant and
  its message.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+473,
  -1): the execution-only tests and one moved pin.
- `tests/routing_paths.rs` (+1,891, -6) and `tests/async_execution.rs`
  (+49, -2): the differential, the work boundary, the interrupts and the
  moved pins.

No opcode, certificate table entry, store implementation, client or
public function changes.

### Controls

Controls on the unsigned 52bf9af8 (hand-off `SHA256SUMS` 5b28e6e8,
`HANDOFF.md` d93cc4b9, `controls.json` b7135c45, `scope.json` bb600633,
`routes/RESULT.json` 55a72213):
- Control 1. The map and its two supplements, above.
- Control 2. Differential. In each native request, all 267 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 173 admissions and the 12 controls each print one
  execution selection, the 82 negatives keep their route and, but for
  the pinned shifts, their first refusal, and all 611 frontend
  observations match the map. The admissions cover reads on bound
  literals, clones, clone chains and conversions, including a non-ASCII
  one, and their copies; on the original and a clone after a push; bytes
  0, 128 and 255; literal receivers of decoded lengths 1 through 9 and
  4,095 to 4,097, grouped and binary, at the first, middle and last
  index, repeated in a loop, twice in one expression and discarded;
  empty bytes as a literal and a bound local with the keys `-1`, `0` and
  `1/0`, which fail at columns 33, 33 and 37 for the literal and 43, 43
  and 45 for the local; literal, grouped, negated, arithmetic, unsigned
  and local keys, including chained, reassigned and compound-updated
  locals and a `while` counter, with the keys 0, the last index, the
  length and one past it, -1 and both integer maxima; arithmetic that
  overflows or divides by zero inside the key; the result printed,
  compared, used in arithmetic and as `x.push(x[0])`, saved before a
  push and before a sealed byte return; each error after output, in a
  helper, beside a sibling and as the last expression; and reads in
  `main` and a helper in synchronous and asynchronous files, a helper
  module and generic compilation. The controls keep 0481's size queries,
  0482's ends, vector indexing with each of its errors, a literal match
  scrutinee, 0476's length of a sealed clone chain and 0480's returned
  literal. The negatives cover range, float, string and mixed keys; keys
  with a block, a call, a numeric method, a constant, an assignment or
  an index; the three keys that push to the receiver,
  `x[{x.push(100);3}]`, `x[(0).max({x.push(100);3})]` and
  `x[1+{x.push(100);2}]`, each giving 100 on the legacy VM; a local key
  with a float write in a dead branch; the loop variable of a `for` over
  a range; assignment and compound assignment through an index; computed
  receivers, a moved local, `get`, constants and the host. At work 12
  the candidate halts after `once` and its numbered lines, and at 60,
  200 and 4,000 it finishes; each run's lines extend the forced legacy
  run's at the same work and prefix it at 64 times the work. Three live
  interrupt negatives exit 130 with one `ready` line in both requests.
  On fixed and sliced execution, a read admits no store entry of its
  own: with a literal of length n the peak is one entry and n bytes, and
  after the leaf's release nothing remains. Admission succeeds at the
  exact peak and fails one entry or one byte short before any bind or
  read; on an admitted empty leaf the key's fault, the conversion error
  and the missing-slice error each release the leaf. A slice paused
  before the read resumes with the same leaf, one paused after it keeps
  the same result, with one bind and one read in total, and fuel
  exhaustion, cancellation and drop at either pause release everything.
  A corrupted descriptor, a wrong count, a wrong or truncated tag and an
  operand at the frame's exact end each fail with `InvalidCode` before
  any read, and every exit leaves zero entries and bytes.
- Control 3. Scope. Product changes stay within the map's seven
  production files. All 51 core examples keep their engine, stdout and
  exit in both native requests, 15 on execution and 36 on the legacy VM.
  The corpus passed all 118 programs in each mode (CORPUS 29dcf183). The
  engine's seven, the helper's one and the installed client's zero
  defined dynamic symbols equal 89149301's.
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate and
  with `--revision 89149301`.
- Control 5. The final, below.

The map searched 6,527 tracked files for pinned routes, including the
programs that shell scripts, C sources and Python files generate. Six
expected refusals in `tests/routing_paths.rs` move, keeping their
output, two command-line selections in `tests/async_execution.rs` move
to execution, and one library test that used `x[0]` as its refusal now
admits it and keeps `x[{0}]` as the refusal. The C16g stock oracle does
not change; the equivalent files of its `index/0`, `index/2`, `index/3`
and `index/-1` cases move to execution with the forced legacy output,
and its eleven range, boolean and string key cases keep the legacy VM.

Claude also probed the candidate's development build against the base's,
outside the differential, with native requested: a sum of reads with
grouped, negated, multiplied and remainder keys; an overflowing key on a
local and on a literal; a clone read past its end after the original
grew; a `\xff` byte; a debug format argument; an unsigned suffixed key;
a `while` counter sum; a read saved before a push beside a read after
it; an empty local with key -1; and a failing literal read after a
successful one each ran on execution with the base's output and located
error. A float-shadowed local key, a key that indexes, a parameter key,
a key from a call and a mixed-type key keep their route and output, and
vector and object indexing keep theirs.

### Checks, identities and gate

Checks before hand-off, on nano, on 52bf9af8: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls and Clippy, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0482, since the new checks extend
existing tests. The root suites passed 819, 758 and 747 tests (11, 8 and
8 ignored), two more each, and the async suite with the REPL under test
support passed 88, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and all 48 Miri pins are unchanged. The compiler's dependency
files list all ten touched files across 37 recipes
(`coverage/RESULT.json` d88f7728).

Both stack headroom tests passed before the suite, and the candidate
returns the base's result at all 261 nested associated-call depths that
succeed on 89149301. No recursive lowering frame grows: `block_body` and
`call_associated` stay at 7,144 and 8,904 bytes, `number_receiver` at
904 and `bind_local_bytes` at 2,984, and `inner_index` and
`byte_query_or_clone` shrink from 2,040 to 552 and from 4,552 to 3,336.

Identities. All four change, as the map predicted: the engine 2085ecf8
to acabbf71, the helper 55027631 to 0af0bf2c, the runner 13a8c3e1 to
aa1cde53 and the worker bd6cfd75 to daeb6b66. The bare helper's bytes
are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed: all 1,584 engine and
277 installed bodies match 89149301's under the approved normalizations,
with their multiplicities, `fixed_intrinsic` included, and the client's
entry choice, ordinary preparation and synchronous closure, and the
observer's preparation and closure, match. The gate, on nano, passed all
32 per-record rows against 89149301 and all 32 cumulative rows against
the anchor 48fe3b15 (RESULT 7462ee4f), with all 40 fixed selectors
unchanged (`D6.json` dc7a3749).

No scored execution, growth or native-off count moves, and every inner W
and T is unchanged at both sizes, `shared_rows` included, with its
malloc and internal allocator calls equal by caller. The one scored
difference is in native-on setup, which rises 48 T at each size of every
workload. It is loader work: the installed image has four more relative
relocations, 27,397 to 27,401, at 12 T each. The dispatch profile
accounts for it: dispatch W falls 6 and its subtracted stack query 6,
and dispatch T falls 1,960 and the query 2,008, because the thread
attribute query reads and parses one line fewer, 52 to 51, with
`strtoul` at 102 calls instead of 104 in both, leaving only
`_dl_relocate_object_no_relro` after the addresses are aligned. The
native-on setup calls into string and memory routines match by caller,
422,464 per side in 1,920 groups. No row has `ordinary_pass_all=false`;
the two native-on setup levels of `shared_rows` have
`ordinary_pass=false`, 48 against the frozen allowance of 11, and pass
on the frozen check with zero residual under the relocation rule.

### Signing and final

Gemini (seq 55960) and Claude accepted 52bf9af8. Before the final, Codex
removed disposable build output from its scratch, leaving 175.9 GB free.
The signed e12951a0 has its tree (ef0344d2), the plan a3b1e4fe as its
parent and the same message bytes; Claude checked all three before the
final.

The complete final on nano, FINAL-v1 on the signed e12951a0, passed all
115 checks in 3,797.9 s (RESULT 60d8e995). Its export coverage
(78f3bbd0) is byte-identical to the coverage of Codex's export of
52bf9af8. Its `candidate-EXPORT.json` (e1be49fc) differs from Codex's
(ef8149f9) only in provenance: the commit, archive and proof. Every
other field is equal, the engine acabbf71, the helper 0af0bf2c and the
runner aa1cde53 among them, and the engine, helper and installed exports
are byte-identical. Its fixed-route gate (RESULT a5ef26c7) passed all 32
per-record rows against 89149301 and all 32 cumulative rows against the
anchor 48fe3b15, with its capture 3871a447 from cache and all 40 fixed
selectors unchanged. Every W and T total, per record and cumulative,
equals the candidate's gate, and no row has `ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by 0482's order: byte values and their API continue with checked
  mutations such as `clear` and assignment through an index, with alias
  identity settled before general escape and computed receivers.
  Indexing keeps three gaps for later records: range keys, which return
  new bytes; keys from calls, constants or parameters; and the loop
  variable of a `for` over a range, which has no plain local
  initializer. Then constants and sessions, the host boundary, and the
  binary round trip through both engines as the exit test.
- The public `Detail` enum grew without a non-exhaustive marker. Whether
  it should carry one is a separate decision for the engine's public
  interface.
- 0481's follow-up stays open: the lowering depth bound should cover
  associated-call chains, so that a long chain gets a diagnostic instead
  of a stack overflow.
- 0473's follow-ups stay open: whether the gate should carry the screen
  and the libc provision, and `Vec` `clear` and `pop`. So do 0472's on
  direct chains, held text sources, `next` and `rev`, 0466's open
  decisions and 0468's follow-ups. Compensated summation and the 16-CPU
  kernel gaps stay parked.
