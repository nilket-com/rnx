# Implementation plan 0479: A byte local returned directly from a file runs on the execution engine

Plan: plans/adr/0479_a_byte_local_returned_directly_from_a_file_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 58428ad2, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the producer is proved and the tail exempted, and how both
     file entries show the result and release it;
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
producer, the resolved `main` or a helper it reaches through
forwarders, may now end in a byte local itself: its tail or a final
`return` of it, possibly grouped. The local may be bound by a literal,
a conversion or 0475's copy rule. The analysis exempts only that read
of that binding, and only once the return is sealed. Every other use
of it and every other local keep today's checks, and a failed proof
gives the base refusal at the local's original literal or conversion.
The result is the local's own handle, with no copy and no new charge,
read once within the display limit with its full length and released
before the entry returns on every exit. Both file entries accept the
program and only its `main`, the client's entry choice is unchanged,
and the ordinary entry refuses the program and every member. No core
example moves, as Decision 3 predicted: 36 of the 51 still select the
legacy VM in each native request. Every case of the differential
gives the forced legacy result. The record's one complete final passed
all 115 checks.

### Map and change

The map (Step 1) has the ID b872aaf0, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is d8a330d8. Claude (seq 55466) and Gemini (seq
55469) accepted it. It confined the change to nine files, five of them
production, and froze 116 file cases per native request on 58428ad2:
39 that the change admits, 13 controls that already run on execution
and keep their route and result, and 64 negatives that keep their
route. Of the 39, 34 move from `ByteStr` and five from `Method`, and
two of them fail at run time as legacy does. Within the frozen
differential, four negatives keep their route but shift their first
refusal, three of them to a different kind, because admitting the
returned local exposes a sibling that refuses on its own; the map
pinned both first refusals, span and kind, as Decision 3 allows. On a
failed seal the map gives a direct producer priority over a match and
a match over a clone, in lowering order, because the base refused a
direct return while lowering and the other two only at sealing.

The change, unsigned 848c7cb9 (tree 80d2729c), touches exactly the
map's nine files, with 1,708 lines added and 54 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+69, -9):
  the exempt tail read, the walk back over copies to the original,
  the saved refusal and slot, and an out-of-line check that fails
  closed at the saved refusal.
- `rune/crates/rune/src/execution/lower.rs` (+4): the check runs
  before the return leaves the body, while its locals are visible.
- `rune/crates/rune/src/execution/frontend/byte_returns.rs` (+23,
  -12) and `rune/crates/rune/src/execution/frontend.rs` (+13, -4): a
  compile-time producer kind, clone, match or direct, in place of the
  mixed `bool`; the direct tail; the strict seal for direct as for
  match; the refusal priority; and the mixed marker set only for a
  match. No field is added to `Program`.
- `rune/crates/rune/src/execution/execute/literal_bytes.rs` (+16): a
  test-only sliced observer for the bytes-only entry.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+62,
  -20) and `.../tests/returns.rs` (+438, -2): the execution-only
  tests; the file success splits from the generic refusal, which
  stays.
- `tests/routing_paths.rs` (+1,042, -7) and
  `tests/async_execution.rs` (+41): the seven pinned routes now select
  execution; the differential, the work boundary and the interrupt.

The client still chooses its entry with one test of the same tag and
calls 0478's entry, and the ordinary branch, its preparation and its
synchronous closure are unchanged. No opcode is added. The debug
lowering frame of `block_body` stays at 7,144 bytes, and both stack
headroom tests passed before the suite.

### Controls

Controls on the unsigned 848c7cb9 (hand-off `SHA256SUMS` e8e52843,
`HANDOFF.md` 97891e41, `controls.json` 78302a29, `scope.json`
a07f6ae8, `routes/RESULT.json` cba779ea):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 116 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 39 admissions and the 13 controls each print one
  execution selection, the 64 negatives keep their route and, but for
  the four pinned shifts, their first refusal, and all 331 frontend
  observations match the map. The admissions cover the example, an
  explicit `return`, groups, zero, one and two forwarders from a helper
  module, a reexported `main`, effects in order across `main`, helpers
  and the producer, and two that fail as legacy does, a panic in a
  helper and a live self-push type error. They cover literal, converted,
  copied, twice-copied and converted-and-copied locals, empty, NUL,
  high-byte, UTF-8 and 4,097-byte results, legal pushes before the
  return and a push on a copy after it was made, two independent byte
  locals returning either, and outcomes that depend on the run-time
  arguments, which flip with no arguments as legacy does. The seven
  route pins that move are `bytes-return`, `clone-bad-return`,
  `clone-bad-grandchild`, `clone-converted-bad-deep`,
  `self-push-copy-escape`, `self-push-return` and
  `byte-match-no-pattern`. The controls are the sealed clone, 0476's
  length and a length read, 0478's match on a hit and a miss, a scalar
  tail, scalar shadows of the same name, one of them a shadow of a named
  copy, a parameter, alone and beside a byte literal, text and vector
  returns, and an unrelated program. The negatives cover a wildcard-only
  match, the local inside a block, a method call, a tuple or an
  argument, a non-tail `return`, an alias, a capture, another use, a
  copy veto, a forbidden use of a sibling, asynchronous files, 0476's
  length and `leaf().len()` on a direct producer, a second caller,
  function values of a member and of `main`, a script call of `main`, an
  extra `return`, labels, `yield`, a cycle, wrong arity, a direct
  producer beside a sealed clone or a 0478 match in either order, and
  failed proofs on a copy and on converted sources, each keeping the
  earliest base refusal. At work 12, 60 and 200 the candidate halts
  after `once` and its numbered lines, and at 4,000 it finishes with
  `b"abc"`; each run's lines extend the forced legacy run's at the same
  work and prefix it at 64 times the work. The live interrupt uses an
  asynchronous negative: once the pending request reaches the test
  server, SIGINT ends it with one `ready` line, exit 130 and one
  interruption. On fixed and one-charge sliced execution, through both
  entries' own observation and release, the result is the local's own
  handle with the charge the map lists, observed once at limits 0, 1,
  4,096 and unbounded with the full length. Both entries give the same
  bytes and refuse every member but `main`; prepare and invoke refuse
  the program and every member. A run-time error, store capacity, fuel
  exhaustion, injected cancellation and an observer that returns an
  error or unwinds each leave zero entries and bytes, as does every
  other exit. A one-shot fault that invalidates the proof gives the
  original refusal and no program, on an original and on a copied
  conversion, and the next compilation succeeds.
- Control 3. Scope. Product changes stay within the map's five
  production files. All 51 core examples keep their engine, stdout and
  exit in both native requests, 15 on execution and 36 on the legacy
  VM. The corpus passed all 118 programs in each mode (CORPUS
  75df20bb). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal 58428ad2's
  (`exports.json` e02f151c).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 58428ad2`.
- Control 5. The final, below.

### A refusal shift outside the differential

After the hand-off, Claude probed programs outside the frozen
differential, on the base's and the candidate's development builds.
Deferring the direct initializer's refusal lets an independent
lowering refusal elsewhere in the program come first. Take

```
pub fn main(_){println!("once");let x=b"abc";f();x}
fn f(){println!("{:x}",255);}
```

The base refuses with `ByteStr` at the literal `b"abc"`, and the
candidate with `FormatSpec` at the `255` in `f`. The same shift occurs
with `f` before `main`, and with that `println!` in `main` after the
binding instead of in `f`. Each program prints `once`, `ff` and `b"abc"`
and exits 0 on the legacy VM on both sides, in both native requests;
only the first refusal differs. Two controls give `FormatSpec` on both
sides: a helper producer that `main` calls after another helper that
refuses, and 0478's match form of the first program, so the published
match already behaves this way. This is Decision 3's exposure class: the
direct local is legal, and the format specification refuses on its own,
in another function or in a later statement. These are findings after
the map, not rows of the frozen differential, and the map is unchanged.
The probe's sources, the byte spans of both first refusals, and the
routes, output and exit in both native requests are kept off the tree
(`SHA256SUMS` 5430641f). Codex (seq 55494) agreed that no code or test
change is needed.

### Checks, identities and gate

Checks before hand-off, on nano, on 848c7cb9: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0478, since the new checks extend existing tests. The root suites
passed 811, 750 and 739 tests (11, 8 and 8 ignored), two more each,
and the async suite with the REPL under test support passed 84, one
more, as the map predicted. The Polars suite passed 330 (2 ignored).
The naming recount equals the committed 4,123 keys, and the Miri
manifest is unchanged. The compiler's dependency files list all nine
touched files across 37 recipes (`coverage/RESULT.json` 28109647).
The first unsigned commit, 0f0b5a1e, failed formatting in four new
routing calls; only their formatting changed, and every check ran
again on 848c7cb9. No gate ran on 0f0b5a1e.

Identities. All four change, as the map predicted: the engine
dd4deb69 to c6509779, the helper 23d3f559 to c784fccd, the runner
39ec7db3 to a824b695 and the worker 426ffe46 to 0cb4822a. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
46796714): all 1,584 engine and 277 installed bodies match 58428ad2's
under the approved normalizations, with their multiplicities.
`Program` and `FormatAuthority` keep their layouts, and the client's
entry choice, ordinary preparation and synchronous closure, and the
observer's preparation and closure, match (`entry/proof.json`
8622e194). The gate, on nano, passed all 32 per-record rows against
58428ad2 and all 32 cumulative rows against the anchor 48fe3b15
(RESULT 16c9edf8), with the anchor's capture 3871a447 from cache and
all 40 fixed selectors unchanged. Scored W, execution T at both
sizes, growth and the native-off inner counts are unchanged
(`D6.json` 8ae68736).

Native-on setup T and native-off dispatch T rise by 12 in every
program at both sizes, all of it loader work. The installed client
has one more relative relocation, 27,394 against 27,393, and
`_dl_relocate_object_no_relro` runs 12 more instructions, 381,083
against 381,071; the loader's `strcmp` is unchanged. Decision 6's
loader rule attributes all 12 with zero residual. For `shared_rows`,
whose frozen setup level allows 11, that attribution decides the
level check at both sizes, 820,739 to 820,751, as in 0470 and 0472
to 0478: its two setup levels pass by the frozen rule, not the
ordinary one. Outside the loader, the raw dispatch and query profiles
each lose the same 84 T in `____strtoul_l_internal`, from the same
caller in 104 calls, and so do not reach the scored count. In
native-on setup the libc routines show no difference: calls match by
caller, 422,464 per side in 1,920 groups, so Decision 6's libc
provision was not needed. No row has `ordinary_pass_all=false`, and
nothing is unattributed.

### Signing and final

Gemini (seq 55483) and Claude accepted 848c7cb9. The signed 5cca69c2
has its tree (80d2729c), the plan abe56d18 as its parent and the same
message bytes; Claude checked all three before the final, and Codex
(seq 55494) confirmed the signed commit.

The complete final on nano, FINAL-v1 on the signed 5cca69c2, passed all
115 checks in 3,777.4 s (RESULT 1c7224f6). Its export coverage
(31264e4f) is byte-identical to the coverage of Codex's export of
848c7cb9. Its `candidate-EXPORT.json` (c36217d3) differs from Codex's
(73d8a840) only in provenance: the commit, archive and proof. Every
other field is equal, the engine c6509779, the helper c784fccd and the
runner a824b695 among them. Its fixed-route gate (RESULT 33f90873)
passed all 32 per-record rows against 58428ad2 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by Decision 8: the rest of row 5 continues with byte values
  and their API, then constants and sessions, the host boundary, and
  the binary round trip through both engines as the exit test.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
