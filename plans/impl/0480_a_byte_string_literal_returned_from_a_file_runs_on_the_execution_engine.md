# Implementation plan 0480: A byte-string literal returned from a file runs on the execution engine

Plan: plans/adr/0480_a_byte_string_literal_returned_from_a_file_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 3b6d2bb5, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the producer is proved and the literal admitted by its
     identity, and how both file entries show the result and release
     it;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, both first refusals of each shifted case, and the
     charges and releases the execution-only tests of Decision 5
     expect;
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

Outcome: accepted. In a synchronous file, a sealed byte return's
producer, the resolved `main` or a helper it reaches through
forwarders, may now end in a byte-string literal itself: its tail or a
final `return` of it, possibly grouped. Only that literal, identified
by its expression ID at the two places a return operand is lowered,
is newly admitted; an equal literal anywhere else keeps its existing
treatment, and a failed proof gives the base refusal at the literal.
Each time evaluation reaches the literal, it becomes one fresh leaf
charged at its length, with no clone. The successful return is read
once within the display limit with its full length and released
before the entry returns on every exit. Both file entries accept the
program and only its `main`, the client's entry choice is unchanged,
and the ordinary entry refuses the program and every member. No core
example moves, as Decision 3 predicted: 36 of the 51 still select the
legacy VM in each native request. Every case of the differential
gives the forced legacy result. The first complete final failed in a
test fixture that the change now runs and that the map had missed. A
reviewed supplement to the map replaced the fixture in this record,
and the second complete final passed all 115 checks.

### Map and change

The map (Step 1) has the ID 7cfbaf0d, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is c21e9bb4. Claude (seq 55557) and Gemini (seq 55552) accepted
it. It confined the change to seven files, four of them production (a
supplement, below, later added an eighth), and froze 122 file cases per
native request on 3b6d2bb5: 41 that the change admits, 12 controls that
already run on execution and keep their route and result, and 69
negatives that keep their route. Two of the 41 fail at run time as
legacy does. Two negatives keep their route but shift their first
refusal, as Decision 3 allows and asks for: in both, `main` returns the
literal and calls a function `f` whose format specification refuses on
its own, so the base refuses with `ByteStr` at the literal in `main` and
the candidate with `FormatSpec` at the `255` in `f`, with `f` after
`main` and before it. The map pinned both first refusals, span and kind,
with analogs that confirm the later refusal on the base. The map found
no existing route pin that changes (the supplement found one); the
generic refusal of the same source in the byte library tests stays, and
the C16g cases keep their routes. On a failed seal the map gives a
literal producer priority over a direct local, a match and a clone, in
lowering order, because the base refused a literal while lowering and
the other three only at sealing.

The change, unsigned dd7dd9cc (tree 30bfb0a2), touches exactly the
map's seven files, with 1,472 lines added and 11 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+41): an
  out-of-line return-operand helper that admits the body's saved
  literal by its ID through groups, charges the ordinary lowering
  depth per group, emits the existing literal binding into the result
  slot and saves the refusal only after emission.
- `rune/crates/rune/src/execution/lower.rs` (+2, -2): the implicit
  and explicit return operands call that helper; every other operand
  lowers as before.
- `rune/crates/rune/src/execution/frontend.rs` (+24, -4) and
  `.../frontend/byte_returns.rs` (+8, -5): the literal producer kind,
  the literal tail, the check that emission left the expected refusal,
  located at the literal, which fails closed without it, and the
  refusal priority.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests/returns.rs`
  (+307): the execution-only tests.
- `tests/routing_paths.rs` (+1,049) and `tests/async_execution.rs`
  (+41): the differential, the work boundary and the interrupt.

The client still chooses its entry with one test of the same tag and
calls 0478's entry, and the ordinary branch, its preparation and its
synchronous closure are unchanged. No opcode is added, and no field
is added to `Program`. The debug lowering frame of `block_body` stays
at 7,144 bytes, and both stack headroom tests passed before the suite.

### Controls

Controls on the unsigned dd7dd9cc (hand-off `SHA256SUMS` fd657464,
`HANDOFF.md` 630939a0, `controls.json` 3e3d8c34, `scope.json`
b96d5236, `routes/RESULT.json` a4df7977):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 122 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 41 admissions and the 12 controls each print
  one execution selection, the 69 negatives keep their route and, but
  for the two pinned shifts, their first refusal, and all 345 frontend
  observations match the map. The admissions cover the example, both
  `return` forms, groups, an external helper module reached directly
  and through one and two forwarders, a reexported `main`, effects in
  order across `main`, helpers and the producer, and two that fail as
  legacy does, a panic in a helper and a live self-push type error.
  They cover decoded lengths 0 through 9 and 4,095 to 4,097, NUL,
  high and escaped control bytes, `é` unescaped and escaped as
  `\xc3\xa9`, each giving `c3 a9`, and an earlier discarded,
  bound, read, pushed, copied or matched occurrence of the same bytes
  before the returned literal, and outcomes that depend on the
  run-time arguments, which flip with no arguments as legacy does. The
  controls are the bound and converted direct locals of 0479, the
  sealed clone and its certified length, 0478's match on a hit and a
  miss, a scalar tail, `b'a'`, a local length, a discarded literal
  statement, a literal match scrutinee and a string return. The
  negatives cover a forbidden same-content occurrence beside the
  returned literal, a literal in a block, a branch, a tuple or an
  argument, a comparison, indexing, byte constructors and conversions,
  a capture, early returns, labels, `?`, `yield`, asynchronous files,
  0476's length on a literal producer directly and forwarded, a second
  caller, function values, a script call of `main`, a cycle, wrong
  arity, and a literal producer beside a direct local, a converted
  direct local, a match or a clone, in either order and with either
  one called, each keeping the earliest base refusal. A bare context,
  a checked file and sessions keep their refusals. At work 12 the
  candidate halts after `once` and its numbered lines, and at 60, 200
  and 4,000 it finishes with `b"abc"`; each run's lines extend the
  forced legacy run's at the same work and prefix it at 64 times the
  work. The live interrupt uses an asynchronous negative: once the
  pending request reaches the test server, SIGINT ends it with one
  `ready` line, exit 130 and one interruption. On fixed and one-charge
  sliced execution, through both entries' own observation and
  release, each reached literal is one fresh leaf charged at its
  length, observed once at limits 0, 1, 4,096 and unbounded with the
  full length, and the store's entry and payload counts match the
  map's table, beside an earlier discard, a live sibling, a pushed
  sibling and a pushed copy. Admission succeeds at the store's limit
  and refuses one byte short, and one slot short for the empty
  literal. Both entries give the same bytes and refuse every member
  but `main`; prepare and invoke refuse the program and every member.
  A run-time error, fuel exhaustion and injected cancellation before
  the return charge and observe nothing; these, an observer that
  returns an error or unwinds, and every other exit leave zero entries
  and bytes. A one-shot fault that removes the emission evidence gives
  the original refusal and no program, for an immediate and a
  forwarded return, and the next compilation succeeds.
- Control 3. Scope. Product changes stay within the map's four
  production files. All 51 core examples keep their engine, stdout and
  exit in both native requests, 15 on execution and 36 on the legacy
  VM. The corpus passed all 118 programs in each mode (CORPUS
  d3591dbe). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal 3b6d2bb5's
  (`exports.json` 83151a32).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 3b6d2bb5`.
- Control 5. The final, below.

Claude also probed the candidate's development build against the
base's, outside the differential, in both native requests: an unused
literal producer, a literal returned from a closure, an early
`return` of a literal, `b"abc".len()` before the returned literal, a
nested function returning a literal and a literal producer with two
callers each keep `legacy/ByteStr` with the same output.

### Checks, identities and gate

Checks before hand-off, on nano, on dd7dd9cc: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0479, since the new checks extend existing tests. The root suites
passed 813, 752 and 741 tests (11, 8 and 8 ignored), two more each,
and the async suite with the REPL under test support passed 85, one
more, as the map predicted. The Polars suite passed 330 (2 ignored).
The naming recount equals the committed 4,123 keys, and the Miri
manifest is unchanged. The compiler's dependency files list all seven
touched files across 37 recipes (`coverage/RESULT.json` 68d97f5b).

Identities. All four change, as the map predicted: the engine
c6509779 to ff0cc445, the helper c784fccd to 5a4e277e, the runner
a824b695 to ba89455a and the worker 0cb4822a to 84b65e14. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
5e947110): all 1,584 engine and 277 installed bodies match 3b6d2bb5's
under the approved normalizations, with their multiplicities, and the
client's entry choice, ordinary preparation and synchronous closure,
and the observer's preparation and closure, match (`entry/proof.json`
793e5948). The gate, on nano, passed all 32 per-record rows against
3b6d2bb5 and all 32 cumulative rows against the anchor 48fe3b15
(RESULT db9c4684), with the anchor's capture 3871a447 from cache and
all 40 fixed selectors unchanged. Scored W, execution T at both
sizes, growth and the native-off inner counts are unchanged
(`D6.json` 23ae2a23).

Native-on setup T and native-off dispatch T rise by 24 in every
program at both sizes, all of it loader work. The installed client
has two more relative relocations, 27,396 against 27,394, and
`_dl_relocate_object_no_relro` runs 24 more instructions, 381,107
against 381,083; the loader's `strcmp` is unchanged. Decision 6's
loader rule attributes all 24 with zero residual. For `shared_rows`,
whose frozen setup level allows 11, that attribution decides the
level check at both sizes, 820,751 to 820,775, as in 0470 and 0472
to 0479: its two setup levels pass by the frozen rule, not the
ordinary one. Outside the loader, the raw dispatch and query profiles
each gain the same 12 T in `____strtoul_l_internal`, from the same
caller in 104 calls, and so do not reach the scored count. In
native-on setup the libc routines show no difference: calls match by
caller, 422,464 per side in 1,920 groups, so Decision 6's libc
provision was not needed. No row has `ordinary_pass_all=false`, and
nothing is unattributed.

### The first final and the fixture repair

Gemini (seq 55567) and Claude accepted dd7dd9cc, and Claude signed it
as 993dd012, with its tree (30bfb0a2), the plan 7e65a80c as its parent
and the same message bytes; Codex (seq 55578) confirmed the signed
commit. The complete final FINAL-v1 on 993dd012 failed (RESULT
0d1c6513): 112 of the 113 checks it ran passed, the fixed-route gate
and the Rune suite among them, and `engine-image-controls` failed;
`clippy-engine-image` and `rune-contracts-exclusive` did not run. The
engine image's C contract test requires the image to refuse a fixture
before any host call, and `engine/image/tests/controls.sh` wrote that
fixture as `pub fn main(args){host::apply(40); b"bytes"}`. The change
runs exactly this program. The map's search for pinned fixtures had
not covered fixtures that shell scripts generate. The final was not
rerun.

Codex linked the test's own C preparation and call to the engine
exports of FINAL-v1's fixed route. On 993dd012 the fixture returns
`RNX_OK` after one host call and prints `b"bytes"`; on 3b6d2bb5 it
refuses with `ByteStr` before any call. The run is correct, so the
product stands. The supplement to the map (`SHA256SUMS` 991556f3,
`SUPPLEMENT.md` 65a31889, `fixture.diff` 2c9eead8) adds that one line
of `controls.sh` to the change surface. It keeps the host call first
and ends the fixture with a call to a helper `fn values(){yield 1;}`
and a scalar tail, which both images refuse with `Yield` before any
host call. `yield` belongs to later generator work, not to byte
support. The C test and its assertions are unchanged. The two other
shell fixtures that end in a byte-string literal use `?` first and
keep their refusal. Gemini (seq 55602) and Claude (seq 55612) accepted
the supplement.

The replacement, unsigned 1ca9bf08 (tree 6087dbc4) on the plan
7e65a80c, differs from dd7dd9cc only by that line, so the change
touches eight files with 1,473 lines added and 12 removed (hand-off
`SHA256SUMS` e43b7396, `HANDOFF.md` d46bda6e). On nano, the engine
image's controls and Clippy, the exclusive Rune contracts on a fresh
suite hand-off, subjects, formatting, the preflights and hygiene
passed. All 808 identity inputs and the four IDs equal dd7dd9cc's, and
the engine, installed and helper exports are byte-equal
(`checks/parity.json` e501ff01). So the controls, screen, gate and
corpus of dd7dd9cc stand for it, as agreed. Gemini (seq 55626) and
Claude accepted it. Claude signed it as 4e19fc2b, with its tree
(6087dbc4), the plan as its parent and the same message bytes, and
checked all three before the final.

### The final

The complete final on nano, FINAL-v2 on the signed 4e19fc2b, passed all
115 checks in 3,782.4 s (RESULT 02572103), the engine image's controls,
its Clippy and the exclusive Rune contracts among them. Its export
coverage (d1d0e09f) is byte-identical to the coverage of Codex's export
of dd7dd9cc. Its `candidate-EXPORT.json` (9aea6779) differs from
Codex's (8c9c9dee) only in provenance: the commit, archive, proof and
root tree. Every other field is equal, the engine ff0cc445, the helper
5a4e277e and the runner ba89455a among them, and the engine, helper and
installed exports are byte-identical. Its fixed-route gate (RESULT
863a0608) passed all 32 per-record rows against 3b6d2bb5 and all 32
cumulative rows against the anchor 48fe3b15, with its capture 3871a447
from cache and all 40 fixed selectors unchanged. Every W and T total,
per record and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by Decision 8: the rest of row 5 continues with byte values
  and their API, by family: nonescaping local reads such as
  `is_empty`, then indexing and checked mutations, with alias identity
  settled before general escape; then constants and sessions, the host
  boundary, and the binary round trip through both engines as the exit
  test.
- Later maps search for pinned fixtures in the source that shell
  scripts and C tests generate, not only in Rust tests and `.rn`
  files.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
