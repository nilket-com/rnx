# Implementation plan 0478: A byte match returning an integer or the matched local runs on the execution engine

Plan: plans/adr/0478_a_byte_match_returning_an_integer_or_the_matched_local_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base e8ad4089, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the producer is proved and the wildcard's body exempted,
     which entry runs the program and how it shows each result;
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

Outcome: accepted. In a synchronous file, a sealed byte return's
producer may now end in a match on a byte local whose arms are one or
more unguarded literal byte patterns with integer literal bodies,
followed by an unguarded wildcard that returns that same local. The
analysis exempts only that wildcard body, and only once the return is
sealed; a failed proof gives the base refusal at the local's original
literal or conversion. The program runs through a new file entry that
shows either result to an observer: the arm's integer, with its HIR
kind and value, or the local's live bytes, read once within the
display limit with their full length and released before the entry
returns on every exit. The ordinary entry and the bytes-only entry
refuse these programs and every member. `byte-partial-match` moves
from the legacy VM to execution with the same stdout and exit, so 36
of the 51 core examples select the legacy VM in each native request,
down from 37, and row 5's six examples are done. Every case of the
differential gives the forced legacy result. The record's one complete
final passed all 115 checks.

### Map and change

The map (Step 1) has the ID a36c6ce5, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is eda06d51. Claude (seq 55351) and Gemini (seq
55354) accepted it. It confined the change to 14 files, ten of them
production, and froze 113 file cases per native request on e8ad4089:
45 that the change admits, six controls that already run on execution
and keep their route and result, and 62 negatives that keep their
route. Four negatives keep their route but shift their first refusal,
two of them to a different kind, because admitting the returning
local exposes an independent alias that refuses on its own; the map
pinned both first refusals, span and kind, as Decision 3 allows. Each
still prints `once` and `42`, and generic compilation keeps every
original location.

The first candidate, 836332ee, stopped at the screen of Decision 6
before any gate run, and was never scored. The mixed-result marker, a
`bool` in the entry policy's padding, gave the compiler a niche that
reordered `Program`'s fields, so an offset inside
`PreparedInvocation::invoke` moved by 16; and a new call left a third
copy of a profiled `try_push` body in the export. A supplement to the
map (`SUPPLEMENT.md` e7e1eb58), accepted by Gemini (seq 55370) and
Claude (seq 55375), made the marker a full-range `u8` and the one
append a slice append, each with a short comment saying why. The
screen and its rules did not change.

The change, unsigned 6033a627 (tree 22e68ba8), touches exactly the
map's 14 files, with 1,741 lines added and 73 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+65,
  -10): the exact returning match, the wildcard exemption, the walk
  back over copies to the original, and the saved refusal.
- `rune/crates/rune/src/execution/frontend/byte_returns.rs` (+40,
  -16) and `rune/crates/rune/src/execution/frontend.rs` (+19, -7):
  the producer kind, sealing with 0476's length refused for it, the
  original refusal on failure, and the private marker and its query.
- `rune/crates/rune/src/execution/lower.rs` (+4, -4),
  `.../lower/host_callables.rs` (+1, -1), `.../code.rs` (+1, -1) and
  `.../execute.rs` (+1, -1): field names and the observer's export.
- `rune/crates/rune/src/execution/execute/literal_bytes.rs` (+106,
  -16): the guarded preparation and the observer, with one release
  path and a drop guard through unwinding, shared by test slicing.
- `src/runner/execution.rs` (+7, -8) and `src/format/execution.rs`
  (+18): the client's byte branch calls the new entry and renders an
  integer as the ordinary route does.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+35,
  -5) and `.../tests/returns.rs` (+382): the execution-only tests;
  the file success splits from the generic refusal, which stays.
- `tests/routing_paths.rs` (+1,021, -4) and
  `tests/async_execution.rs` (+41): the four pinned routes now select
  execution; the differential, the work boundary and the interrupt.

The client still chooses its entry with one test of the same tag, and
the ordinary branch, its preparation and its synchronous closure are
unchanged. No opcode is added; the existing byte match and copy run
both arms.

### Controls

Controls on the unsigned 6033a627 (hand-off `SHA256SUMS` fd94e0db,
`HANDOFF.md` 1750b412, `controls.json` b13d4b6c, `scope.json`
608ca6d9, `routes/RESULT.json` 30d9decc):
- Control 1. The map and its supplement, above.
- Control 2. Differential. In each native request, all 113 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 45 admissions and the six controls each print one
  execution selection, the 62 negatives keep their route and, but for
  the four pinned shifts, their first refusal, and all 337 frontend
  observations match the map. The admissions cover the example and its
  miss from a helper module, the direct form, an explicit `return`,
  groups, one and two forwarders, a reexported `main`, effects in order
  across `main`, helpers and the producer, and two that fail as legacy
  does, a panic in a helper and a live self-push before the match. They
  cover `-42`, an unsigned literal above `i64::MAX`, `b'A'`, suffixed
  and grouped integers, several arms matching first, second or not at
  all, an outcome that depends on the run-time arguments, which flips
  with no arguments as legacy does, literal, converted, copied,
  twice-copied and converted-and-copied locals, and empty, NUL,
  high-byte and 4,097-byte literals, each as a hit and a miss, a
  converted UTF-8 string, and a legal push that changes the outcome. The
  controls are a match whose arms all return integers, the sealed clone,
  0476's length, a match on another type, a discarded match and a length
  read in the wildcard. The negatives cover a wildcard-only match,
  guards, a wildcard first, binding and other patterns, arm bodies other
  than an integer literal, wildcard bodies other than the local, another
  local, an alias, a capture, another use, a copy veto, a match that is
  not the tail, an early `return`, `?`, asynchronous files, 0476's
  length and every other consumer of the result, a second caller,
  function values of a member and of `main`, two producers, a cycle, a
  label, `yield`, wrong arity, and failed proofs on a copy and on
  converted sources, which keep their refusals at the original. At work
  12 the candidate halts after `once` and eleven numbered lines, and at
  60, 200 and 4,000 it finishes with `b"abc"`; each run's lines extend
  the forced legacy run's at the same work and prefix it at 64 times the
  work. The live interrupt uses an asynchronous negative: once the
  pending request reaches the test server, SIGINT ends it with one
  `ready` line, exit 130 and one interruption. On fixed and one-charge
  sliced execution, through the new entry's own observation and release,
  each result is observed once with its exact kind and value: no byte
  read on a hit, and on a miss one read of the returned handle, at
  limits 0, 1, 4,096 and unbounded, with the full length. The ordinary
  entry and the bytes-only entry refuse `main` and every member before
  any work, and so does the new entry for any other function. A run-time
  error, fuel exhaustion, injected cancellation and an observer that
  unwinds each leave zero entries and bytes, as does every other exit.
- Control 3. Scope. Product changes stay within the map's ten
  production files. Of the 51 core examples, 50 keep their engine,
  stdout and exit in both native requests, and `byte-partial-match`
  moves to execution, printing `once` and `42`. The corpus passed all
  118 programs in each mode (CORPUS 061602f5). The engine's seven,
  the helper's one and the installed client's zero defined dynamic
  symbols equal e8ad4089's (`exports.json` f37f4649).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision e8ad4089`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on 6033a627: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0477, since the new checks extend existing tests. The root suites
passed 809, 748 and 737 tests (11, 8 and 8 ignored), two more each,
and the async suite with the REPL under test support passed 83, one
more, as the map predicted. The Polars suite passed 330 (2 ignored).
The naming recount equals the committed 4,123 keys, and the Miri
manifest is unchanged. The compiler's dependency files list all 14
touched files across 37 recipes (`coverage/RESULT.json` 38f51adb).

Identities. All four change, as the map predicted: the engine
6ddcde5c to dd4deb69, the helper e0435078 to 23d3f559, the runner
6a144ce5 to 39ec7db3 and the worker faa66c31 to 426ffe46. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
e1f0efde): all 1,584 engine and 277 installed bodies match e8ad4089's
under the approved normalizations, with their multiplicities, and the
launcher's four engine-size immediates equal 29,339,608 and
29,345,312 bytes on their sides. `Program`'s field offsets equal the
base's, and the client's entry choice, ordinary preparation and
synchronous closure match (`entry/proof.json` 69950320). The gate, on
nano, passed all 32 per-record rows against e8ad4089 and all 32
cumulative rows against the anchor 48fe3b15 (RESULT 2e5fda57), with
the anchor's capture 3871a447 from cache and all 40 fixed selectors
unchanged. Scored W, execution T at both sizes, growth and the
native-off inner counts are unchanged (`D6.json` 6c048171).

Native-on setup T and native-off dispatch T rise by 126 in every
program at both sizes, all of it loader work. The installed client
has 13 more relative relocations, 27,393 against 27,380, and
`_dl_relocate_object_no_relro` runs 156 more instructions; the
loader's `strcmp` runs 30 fewer, all in `check_match`, with equal
calls from each of its seven callers. Both appear alike in dispatch
and in setup, so Decision 6's loader rule attributes all 126 with
zero residual. For `shared_rows`, whose frozen setup level allows 11,
that attribution decides the level check at both sizes, as in 0470
and 0472 to 0477: its two setup levels pass by the frozen rule, not
the ordinary one. Outside the loader, the raw dispatch and query
profiles each gain the same 6 W and 2,134 T, function by function, in
the stack query, and so do not reach the scored count. In native-on
setup the libc routines show no difference: calls match by caller,
422,464 per side in 1,920 groups, so Decision 6's libc provision was
not needed. No row has `ordinary_pass_all=false`, and nothing is
unattributed.

### Signing and final

Gemini (seq 55397) accepted 6033a627. The signed ab25da75 has its tree
(22e68ba8), the plan 366ed392 as its parent and the same message
bytes; Claude checked all three before the final, and Codex (seq
55408) confirmed the signed commit.

The complete final on nano, FINAL-v1 on the signed ab25da75, passed all
115 checks in 3,785.6 s (RESULT 0bd98b6e). Its export coverage
(cfcfaf98) is byte-identical to the coverage of Codex's export of
6033a627. Its `candidate-EXPORT.json` (bfc09336) differs from Codex's
(4de74780) only in provenance: the commit, archive and proof. Every
other field is equal, the engine dd4deb69, the helper 23d3f559 and the
runner 39ec7db3 among them. Its fixed-route gate (RESULT 3e22198d)
passed all 32 per-record rows against e8ad4089 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by Decision 8: with row 5's six examples done, the rest of
  row 5: the byte API surface, constants and sessions, the host
  boundary and the round-trip exit test.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
