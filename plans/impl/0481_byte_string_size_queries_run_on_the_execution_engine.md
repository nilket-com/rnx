# Implementation plan 0481: Byte-string size queries run on the execution engine

Plan: plans/adr/0481_byte_string_size_queries_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 44adae36, read-only, handed over for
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

Outcome: accepted. Wherever a proven byte local's `len()` and
`capacity()` already ran on the execution engine, its `is_empty()` now
runs there too, under the same proof, for a bound literal, its named
clones and a proven conversion of a `String`. All three queries also
run on an immediate byte-string literal receiver, grouped or not: each
time evaluation reaches the call, the literal becomes one fresh leaf
charged at its length, is read once and is released before evaluation
continues, with nothing folded. The method is identified as the byte
type's own associated function, so a script function or another
type's method named `is_empty` keeps its own resolution and result.
No opcode is added; `is_empty` reuses the existing literal-bytes
comparison against an empty pattern. No core example moves, as
Decision 3 predicted: 36 of the 51 still select the legacy VM in each
native request. Every case of the differential gives the forced
legacy result, and the record's one complete final passed all
115 checks.

### Map and change

The map (Step 1) has the ID 2660a649, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 80ec51a6. Gemini (seq 55696) and Claude (seq 55702)
accepted it. It confined the change to six files, two of them
production, and froze 139 file cases per native request on 44adae36:
87 that move to execution, 62 from `ByteStr` and 25 from `Method`, two
of which fail at run time as legacy does; 14 that already run on
execution and keep their route and result; and 38 that keep the legacy
VM. Four of the 38 shift their first refusal, as Decision 3 allows: in
each, `main` reads a literal or a local and calls a function `f` whose
format specification refuses on its own, so the base refuses with
`ByteStr` at the read and the candidate with `FormatSpec` at the `255`
in `f`, with `f` after `main` and before it. In generic compilation
one more program, a read followed by a returned literal, keeps
`ByteStr` but moves it from the read to the literal, which generic
compilation does not seal. The map pinned every first refusal, span
and kind, and accepted no other shift.

The map searched 6,513 tracked files for pinned routes, including the
programs that 148 shell scripts, 23 C sources and 297 Python files
generate, as 0480's Results asked. Four pins move: three expected
refusals in `tests/routing_paths.rs` and the arena test
`execution_bytes_refused`, whose source `b"".len()==0` now succeeds.
That test keeps its name, its Miri selector and its source, and adds
`b"".first()`, which still refuses with `ByteStr`. No shell, C or
Python fixture moves. The C16g stock oracle has no automatic route and
does not change; its `methods/len` and `methods/empty` bodies, probed
as files, move from `ByteStr` to execution with the forced legacy
output.

The change, unsigned 1a20c80b (tree 4422b628), touches exactly the
map's six files, with 1,534 lines added and 41 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+77): the
  local proof admits a zero-argument `is_empty` read, and an
  out-of-line helper lowers the three queries and the existing clone.
  It reads a proven local's slot, or checks an immediate literal
  receiver through groups before it changes anything, binds one leaf
  into a temporary under the ordinary depth limit, emits the query
  and releases the temporary. Any other receiver is declined with
  nothing emitted.
- `rune/crates/rune/src/execution/lower.rs` (+21, -37): the
  associated-call lowering calls that helper for zero-argument calls
  and keeps `push` in place.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+467):
  the execution-only tests.
- `rune/crates/rune/src/hir/arena/tests/empty_literals.rs` (+2, -1):
  the moved pin.
- `tests/routing_paths.rs` (+926, -3) and `tests/async_execution.rs`
  (+41): the differential, the work boundary, the interrupt and the
  three moved pins.

`is_empty` compares the slot with an empty pattern through the existing
literal-bytes comparison and yields a `Bool`; `len` and `capacity`
yield an unsigned integer. No opcode, executor, store, intrinsic,
client or public interface changes. The debug frame of `block_body`
stays at 7,144 bytes, and the frame of `call_associated` falls from
9,528 to 8,904 bytes.

### Controls

Controls on the unsigned 1a20c80b (hand-off `SHA256SUMS` 85f5ac88,
`HANDOFF.md` 06b86f7e, `controls.json` ea270176, `scope.json`
0a985b50, `routes/RESULT.json` 1de75ab3, `positions.tsv` 06155d16):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 139 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 87 admissions and the 14 controls each print one
  execution selection, the 38 negatives keep their route and, but for
  the pinned shifts, their first refusal, and all 319 frontend
  observations match the map. The admissions cover `is_empty` on a
  bound literal, a named clone, a clone of a clone, a conversion and a
  clone of a conversion, each empty and not, and on the original and a
  clone after a push to the original; all three queries on literal
  receivers of decoded lengths 0 through 9 and 4,095 to 4,097 and on a
  binary literal, grouped, repeated in a loop, twice in one expression
  and discarded; reads in a tuple, a condition, `&&`, a guard and an
  argument of `push`, with effects in order, a located panic after a
  read and a read before a sealed byte return; a read beside a script
  function and beside another type's method named `is_empty`, each
  keeping its own result; and literal and bound reads in `main` and in
  a helper in synchronous and asynchronous files, in a helper module
  and in generic compilation. The controls include a local's `len`
  and `capacity` after growth and after a conversion of a reserved
  empty `String`, a shadowing vector's `is_empty`, the same-name
  function and method alone, 0476's length of a sealed clone chain, a
  literal match scrutinee and 0480's returned literal. The negatives
  cover `first`, `last`, indexing, `clear` and other methods, both
  arity forms, a moved local, computed receivers such as a clone, a
  conversion or a call's result, captures, the host, constants, byte
  constructors, a read beside a construct that refuses on its own, and
  checked files, sessions and a bare context, each with its base
  refusal. At work 12 the candidate halts after `once` and its numbered
  lines, and at 60, 200 and 4,000 it finishes; each run's lines extend
  the forced legacy run's at the same work and prefix it at 64 times
  the work. The live interrupt uses an asynchronous negative: once the
  pending request reaches the test server, SIGINT ends it with one
  `ready` line, exit 130 and one interruption. On fixed and sliced
  execution, each literal query admits one fresh leaf charged at its
  length, reads it once and releases it before evaluation continues,
  so two reads fit where the store holds one leaf; admission succeeds
  at the store's limit and refuses one byte short, and one slot short
  for the empty literal. With the read placed at the next charge
  point, fuel exhaustion and injected cancellation after the leaf is
  bound and before the read admit it once, read nothing and release
  it; a paused slice resumes and reads the same leaf without binding it
  again, and cancelling or dropping it at the pause releases it. A
  malformed comparison descriptor is rejected before any read, and
  every exit leaves zero entries and bytes.
- Control 3. Scope. Product changes stay within the map's two
  production files. All 51 core examples keep their engine, stdout and
  exit in both native requests, 15 on execution and 36 on the legacy
  VM. The corpus passed all 118 programs in each mode (CORPUS
  91dcd541). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal 44adae36's
  (`exports.json` 70caa13b).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 44adae36`.
- Control 5. The final, below.

Claude also probed the candidate's development build against the
base's, outside the differential, with native requested: two literal
lengths added, `is_empty` of an empty literal as a condition, a
literal length summed in a loop, a local compared with `false`, a
doubly grouped `capacity`, a literal query as a format argument, in a
guard, in a closure and in a helper, a literal length pushed before a
returned local, and a `while` loop on a local's `is_empty` each ran on
execution with the base's output. A moved local's `len` and a literal
length passed to `max` keep `legacy` with the same output.

### Checks, identities and gate

Checks before hand-off, on nano, on 1a20c80b: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls and Clippy, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0480, since the new checks extend
existing tests. The root suites passed 815, 754 and 743 tests (11, 8
and 8 ignored), two more each, and the async suite with the REPL
under test support passed 86, one more, as the map predicted. The
Polars suite passed 330 (2 ignored). The naming recount equals the
committed 4,123 keys, and all 48 Miri pins are unchanged. The
compiler's dependency files list all six touched files across 37
recipes (`coverage/RESULT.json` 19b3f7f1).

Both stack headroom tests passed before the suite. Associated-call
chains are not covered by those tests, and the map found that on the
base a debug build already overflows the stack at 65 nested `.abs()`
calls and 72 nested `.clone()` calls on the normal stack. The
candidate returns the base's result at every depth that succeeds on
the base, 64 and 71 on the normal stack and 57 and 64 at 90 percent
of it.

Identities. All four change, as the map predicted: the engine
ff0cc445 to acce2cc8, the helper 5a4e277e to 7bf00b2e, the runner
ba89455a to 7ad81ca7 and the worker 84b65e14 to 002f67ee. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
b9399f84): all 1,584 engine and 277 installed bodies match 44adae36's
under the approved normalizations, with their multiplicities, and the
client's entry choice, ordinary preparation and synchronous closure,
and the observer's preparation and closure, match (`entry/proof.json`
e056817a). The gate, on nano, passed all 32 per-record rows against
44adae36 and all 32 cumulative rows against the anchor 48fe3b15
(RESULT 44a7bfcd), with all 40 fixed selectors unchanged. Scored W,
execution T at both sizes, growth and the native-off inner counts are
unchanged (`D6.json` 16915612).

Native-on setup T and native-off dispatch T rise by 12 in every
program at both sizes, all of it loader work. The installed client
has one more relative relocation, 27,397 against 27,396, and
`_dl_relocate_object_no_relro` runs 12 more instructions, 381,119
against 381,107; the loader's `strcmp` is unchanged. Decision 6's
loader rule attributes all 12 with zero residual. For `shared_rows`,
whose frozen setup level allows 11, that attribution decides the
level check at both sizes, 820,775 to 820,787: its two setup levels
pass by the frozen rule, not the ordinary one. Outside the loader, the
raw dispatch and query profiles each lose the same 42 T in
`____strtoul_l_internal`, from the same caller in 104 calls, 26,544
to 26,502, and so do not reach the scored count. In native-on setup
the libc routines show no difference: calls match by caller, 422,464
per side in 1,920 groups. No row has `ordinary_pass_all=false`, and
nothing is unattributed.

### Signing and final

Gemini (seq 55722) and Claude accepted 1a20c80b. The signed 82463c71
has its tree (4422b628), the plan 4e18d1fe as its parent and the same
message bytes; Claude checked all three before the final.

The complete final on nano, FINAL-v1 on the signed 82463c71, passed all
115 checks in 3,821.1 s (RESULT 422c0232). Its export coverage
(6e5843c9) is byte-identical to the coverage of Codex's export of
1a20c80b. Its `candidate-EXPORT.json` (dd4f12b0) differs from Codex's
(12112144) only in provenance: the commit, archive and proof. Every
other field is equal, the engine acce2cc8, the helper 7bf00b2e and the
runner 7ad81ca7 among them, and the engine, helper and installed
exports are byte-identical. Its fixed-route gate (RESULT 57fdfbb1)
passed all 32 per-record rows against 44adae36 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by 0480's order: byte values and their API continue by
  family. Element access, `first` and `last` with their
  `Option<u8>` results, goes with checked indexing, then checked
  mutations such as `clear`, with alias identity settled before
  general escape and before computed receivers; then constants and
  sessions, the host boundary, and the binary round trip through both
  engines as the exit test.
- The lowering depth bound does not cover chains of associated calls,
  so on the base a debug build overflows the stack on a chain of about
  65 calls instead of refusing it. A later record should bound such
  chains so that a long chain gets a diagnostic.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
