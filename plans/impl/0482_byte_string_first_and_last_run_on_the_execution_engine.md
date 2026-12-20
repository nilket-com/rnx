# Implementation plan 0482: Byte-string first and last run on the execution engine

Plan: plans/adr/0482_byte_string_first_and_last_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 5bd09ae1, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the receiver and the method are proved, and how a literal
     receiver is materialized, read and released;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, both first refusals of each shifted case, and the
     charges and releases the execution-only tests of Decision 5
     expect;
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

Outcome: accepted. Wherever 0481's size queries run on the execution
engine, `first()` and `last()` now run there too, on the same receivers
under the same proof: a proven byte local, its named clones and a proven
conversion of a `String`, and an immediate byte-string literal, grouped
or not, which becomes one fresh charged leaf released before evaluation
continues. Each read gives the legacy result, `Some` of the end byte as
an unsigned integer or `None` for empty bytes, as an ordinary `Option`
charged as the store charges one, with no reference to the receiver. No
opcode is added: the read reuses the private literal-bytes call, whose
word after the slot now carries either a pattern length or one of two
tags that no valid length can equal. No core example moves, as Decision
3 predicted: 36 of the 51 still select the legacy VM in each native
request. Every case of the differential gives the forced legacy result,
and the record's one complete final passed all 115 checks.

### Map and change

The map (Step 1) has the ID fa1aa553, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is e0ca281f. Claude (seq 55788) and Gemini (seq 55792) accepted
it. It confined the change to eight files, four of them production, and
froze 132 file cases per native request on 5bd09ae1: 86 that move to
execution, 82 from `ByteStr` and four from `Method`, five of which fail
at run time as legacy does; nine that already run on execution and keep
their route and result; and 37 that keep the legacy VM. Four of the 37
shift their first refusal from `ByteStr` at the read to `FormatSpec` at
the `255` in a function `f` that refuses on its own, as in 0481. In
generic compilation two more programs keep `ByteStr` but move it from
the read to a literal that generic compilation does not seal: a returned
literal, and the literal behind 0476's length of a helper's clone. Both
run on execution as files. The map pinned every first refusal, span and
kind, and accepted no other shift.

The map searched 6,527 tracked files for pinned routes, including the
programs that 148 shell scripts, 23 C sources and 297 Python files
generate. Five expected refusals in `tests/routing_paths.rs` move, and
so does the arena test `execution_bytes_refused`, which keeps its name,
its Miri selector and its length case, now requires
`b"".first().is_none()` to succeed, and takes `clear` on a byte local
as its refusal. No shell, C or Python fixture moves. The C16g stock
oracle does not change; its `methods/ends` body, probed as a file,
moves to execution with the forced legacy output.

The map chose to extend an existing private call instead of taking a
new identifier: a new identifier would change the certified call
table and could change the dispatch the scored programs execute. The
private literal-bytes call already carries one slot and then a
descriptor whose first word is a pattern length. Two values, one and
two below the largest 32-bit word, now select the first and the last
byte. A static assertion places both above the largest code size, so
no valid length can equal them, and the largest word itself stays
invalid. One decoder, used both when the code is sealed and in the
handler before any read, returns a pattern, the first or the last;
every existing pattern, `is_empty` included, keeps its bytes.

The change, unsigned 00f46070 (tree 43174ede), touches exactly the
map's eight files, with 1,656 lines added and 28 removed:
- `rune/crates/rune/src/execution/code/literal_bytes.rs` (+140, -1):
  the two tags, the static assertion, the decoder and its tests.
- `rune/crates/rune/src/execution/code.rs` (+6, -2): sealing uses the
  decoder.
- `rune/crates/rune/src/execution/execute/literal_bytes.rs` (+28,
  -12): the cold handler decodes before reading, copies the end byte
  while the bytes are borrowed and then admits the `Option`.
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+24, -7):
  the local proof admits the two reads, and 0481's out-of-line helper
  emits the slot and the tag.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+443):
  the execution-only tests.
- `rune/crates/rune/src/hir/arena/tests/empty_literals.rs` (+2, -1):
  the moved pin.
- `tests/routing_paths.rs` (+972, -5) and `tests/async_execution.rs`
  (+41): the differential, the work boundary, the interrupt and the
  five moved pins.

No opcode, certificate, store implementation, client or public
interface changes. The debug frames of `block_body` and
`call_associated` stay at 7,144 and 8,904 bytes.

### Controls

Controls on the unsigned 00f46070 (hand-off `SHA256SUMS` a46c6148,
`HANDOFF.md` 21bbaff7, `controls.json` 6935305c, `scope.json`
bbe32e14, `routes/RESULT.json` 8d1597fc, `positions.tsv` 8f869691):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 132 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 86 admissions and the nine controls each print
  one execution selection, the 37 negatives keep their route and, but
  for the pinned shifts, their first refusal, and all 333 frontend
  observations match the map. The admissions cover both ends on bound
  literals, clones, clone chains, conversions, including `é` giving
  `Some(195)` and `Some(169)`, and their copies, each empty and not;
  literal receivers of decoded lengths 0 through 9 and 4,095 to 4,097,
  grouped and binary; the original and a clone after a push; a result
  saved before a push; `x.push(x.last().unwrap())`; matches,
  destructuring, guards, conditions, `unwrap`, including a located
  failure on `None`, `?`, printing, loops, discards, repeated
  expressions, short circuits and a failing sibling; reads beside a
  script function and another type's method named `first`; and reads
  in `main` and a helper in synchronous and asynchronous files, a
  helper module and generic compilation. The controls keep 0481's size
  queries, a vector's `first` with its run-time error, the same-name
  function and method alone, a shadowing vector, a literal match
  scrutinee, 0476's length of a sealed clone chain and 0480's returned
  literal. The negatives cover indexing with scalar, range, invalid
  and effectful keys, assignment and compound assignment through an
  index, `get`, both arity forms, constants, the host, a moved local,
  computed receivers and a read beside a construct that refuses on its
  own, and checked files, sessions and a bare context keep their
  refusals. At work 12 the candidate halts after `once` and its
  numbered lines, and at 60, 200 and 4,000 it finishes; each run's
  lines extend the forced legacy run's at the same work and prefix it
  at 64 times the work. The live interrupt uses an asynchronous
  indexing negative: once the pending request reaches the test server,
  SIGINT ends it with one `ready` line, exit 130 and one interruption.
  On fixed and sliced execution, each read admits one `Option`, `Some`
  of `U64` 0, 128 or 255, or `None`, charged as one variant; with a
  literal of length n the peak is two entries and n bytes plus one
  value, and after the literal's release only the result remains.
  Admission succeeds at the exact peak, and an entry or a byte short
  fails for the receiver and, separately, for the result after the
  receiver is admitted, the empty literal included. With the read at
  the next charge point, fuel exhaustion and cancellation before or
  after the read release everything admitted; a slice paused before
  the read resumes with the same leaf, and one paused after it keeps
  the same result, with one bind and one read in total. A corrupted
  descriptor fails with `InvalidCode` before any read, and every exit
  leaves zero entries and bytes.
- Control 3. Scope. Product changes stay within the map's four
  production files. All 51 core examples keep their engine, stdout and
  exit in both native requests, 15 on execution and 36 on the legacy
  VM. The corpus passed all 118 programs in each mode (CORPUS
  2a0e2326). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal 5bd09ae1's
  (`exports.json` c4466caf).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 5bd09ae1`.
- Control 5. The final, below.

Claude also probed the candidate's development build against the
base's, outside the differential, with native requested: the sum of
two unwrapped ends, `if let` on an end, an end read in a loop after
each push, a comparison with `None`, an end as a debug format
argument, an end returned from a helper, `unwrap_or`, `?` on an end
in a helper, the last byte of a converted non-ASCII `String`, and
both ends of a local read before and after a push each ran on
execution with the base's output. A moved local, indexing, `get`,
`first` with an argument, a vector's `first` and `Option::map` with
a closure keep their route and output.

### Checks, identities and gate

Checks before hand-off, on nano, on 00f46070: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls and Clippy, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0481, since the new checks extend
existing tests. The root suites passed 817, 756 and 745 tests (11, 8
and 8 ignored), two more each, and the async suite with the REPL
under test support passed 87, one more, as the map predicted. The
Polars suite passed 330 (2 ignored). The naming recount equals the
committed 4,123 keys, and all 48 Miri pins are unchanged. The
compiler's dependency files list all eight touched files across 37
recipes (`coverage/RESULT.json` ad17779f).

Both stack headroom tests passed before the suite, and the candidate
returns the base's result at all 261 nested associated-call depths
that succeed on 5bd09ae1: up to 65 `.abs()` and 73 `.clone()` calls
on the normal stack and 58 and 65 at 90 percent of it.

Identities. All four change, as the map predicted: the engine
acce2cc8 to 2085ecf8, the helper 7bf00b2e to 55027631, the runner
7ad81ca7 to 13a8c3e1 and the worker 002f67ee to bd6cfd75. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
55f16f0b): all 1,584 engine and 277 installed bodies match 5bd09ae1's
under the approved normalizations, with their multiplicities, and the
client's entry choice, ordinary preparation and synchronous closure,
and the observer's preparation and closure, match (`entry/proof.json`
2611f06e). The gate, on nano, passed all 32 per-record rows against
5bd09ae1 and all 32 cumulative rows against the anchor 48fe3b15
(RESULT d2dd9493), with all 40 fixed selectors unchanged (`D6.json`
2cae7ff3).

This time no scored count moves. Scored W, setup and execution T at
both sizes, growth and the native-off inner counts are unchanged, and
both images keep 27,397 relative relocations. The only raw difference
is in the dispatch and query profiles, which each gain the same 12 T
in `____strtoul_l_internal`, from the same caller in 104 calls, 26,502
to 26,514, and cancel when the query is subtracted. In native-on setup
the libc calls match by caller, 422,464 per side in 1,920 groups. No
row or level check has `ordinary_pass=false`, and nothing is
unattributed.

### Signing and final

Gemini (seq 55815) and Claude accepted 00f46070. Before the final,
Codex removed disposable build output from its scratch, leaving 177.9
GB free. The signed eba46969 has its tree (43174ede), the plan
a4d7d8fc as its parent and the same message bytes; Claude checked all
three before the final.

The complete final on nano, FINAL-v1 on the signed eba46969, passed all
115 checks in 3,838.9 s (RESULT 4f0de73c). Its export coverage
(55b37587) is byte-identical to the coverage of Codex's export of
00f46070. Its `candidate-EXPORT.json` (b1dabbca) differs from Codex's
(bee5368d) only in provenance: the commit, archive and proof. Every
other field is equal, the engine 2085ecf8, the helper 55027631 and the
runner 13a8c3e1 among them, and the engine, helper and installed exports
are byte-identical. Its fixed-route gate (RESULT 0abdad16) passed all 32
per-record rows against 5bd09ae1 and all 32 cumulative rows against the
anchor 48fe3b15, with its capture 3871a447 from cache and all 40 fixed
selectors unchanged. Every W and T total, per record and cumulative,
equals the candidate's gate, and no row has `ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by 0481's order: byte values and their API continue with
  checked indexing, which needs its own proof. Its key is evaluated
  around the receiver and may mutate it, as in `x[{x.push(100);3}]`,
  and it fails out of bounds, on a negative key and on a non-integer
  key, while a range key returns new bytes. Proven integer keys come
  first. Then checked mutations such as `clear`, with alias identity
  settled before general escape and computed receivers; then constants
  and sessions, the host boundary, and the binary round trip through
  both engines as the exit test.
- 0481's follow-up stays open: the lowering depth bound should cover
  associated-call chains, so that a long chain gets a diagnostic
  instead of a stack overflow.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
