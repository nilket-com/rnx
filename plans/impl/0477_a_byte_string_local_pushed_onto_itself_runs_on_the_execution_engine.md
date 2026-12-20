# Implementation plan 0477: A byte string local pushed onto itself runs on the execution engine

Plan: plans/adr/0477_a_byte_string_local_pushed_onto_itself_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 7d77abb5, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the self-argument is recognized, and why no other argument
     is;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, both first refusals of each mixed case, and the store
     state and diagnostics the execution-only tests of Decision 5
     expect;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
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

Outcome: accepted. A byte local's one-argument unparameterized `push`
whose argument is that same local, by binding identity and possibly
grouped, no longer forbids the local. The analysis skips exactly that
argument edge at each such call; it walks every other argument and use
as before, so any remaining forbidden use still refuses, and no
condition is folded. A self-push that never runs leaves the program on
the execution engine with the legacy VM's result. A self-push that runs
fails as on the legacy VM, with the located type error at the push
before any change to the local, any growth or charge, and any later
effect. `byte-push-alias` moves from the legacy VM to execution with
the same stdout and exit, so 37 of the 51 core examples select the
legacy VM in each native request, down from 38. Every case of the
differential gives the forced legacy result. The record's one complete
final passed all 115 checks.

### Map and change

The map (Step 1) has the ID 73291f1f, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 74c54a18. Claude (seq 55267) and Gemini (seq 55270) accepted
it. It confined the change to five files, one production change, a
test-only hook in a second production file and three test files, and
froze 82 file cases per native request on 7d77abb5: 41 that the change
admits, of which 18 succeed and 23 fail with the located type error;
seven controls that already run on execution and keep their route and
result; and 34 negatives that keep their route. Five negatives keep
their route but shift their first refusal once the self-push no longer
refuses first, two of them to a different kind; the map pinned both
first refusals, span and kind, in file and generic compilation, as
Decision 3 allows. Each still prints `once` and `4`.

The change, unsigned 53a47ff9 (tree b2c92dd7), touches exactly the
map's five files, with 1,052 lines added and 25 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+5, -3):
  inside the existing guard for a one-argument unparameterized `push`,
  the argument is not queued for the use walk when it resolves through
  groups to the receiver's binding.
- `rune/crates/rune/src/execution/heap/literal_bytes.rs` (+2): a
  test-only observation just before the store returns the type error.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+242,
  -19): the execution-only tests; the generic and file self-push
  refusals move to success, and the generic asynchronous, missing
  module and session refusals stay.
- `tests/routing_paths.rs` (+762, -3) and `tests/async_execution.rs`
  (+41): the two pinned routes now select execution; the
  differential, the work boundary and the interrupt.

No opcode, selector, entry, evaluation order or store rule changes.
The decoded push already passes the local's slot as both operands, or
a copy of it for a grouped argument, and the store already rejects a
byte argument before it touches the receiver.

### Controls

Controls on the unsigned 53a47ff9 (hand-off `SHA256SUMS` be1d60e2,
`HANDOFF.md` bd6374cf, `controls.json` ece9ea1e, `scope.json`
ecc41939, `routes/RESULT.json` 9241bc29):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 82 cases give the
  forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 41 admissions and the seven controls each print
  one execution selection, and the 34 negatives keep their route and,
  but for the five pinned shifts, their first refusal; all 270 frontend
  observations match the map. The admissions cover the example from a
  helper module and in the main file; literal, converted, copy,
  chained-copy and converted-copy locals, each under a constant false
  condition and live with a bare and a grouped argument; empty, NUL,
  high-byte and 4,097-byte literals; a condition false only at run time
  and one true at run time; a loop that never runs; a self-push nested
  in another push's argument, live and skipped, where the error is the
  inner push's; a self-push beside a length read; an asynchronous file,
  live and skipped; a self-push on a shadowing binding; two self-pushes;
  and a self-push after a legal push has grown the local. The controls
  are a length read, integer and byte arguments, two shadowing bindings,
  an argument block whose effect runs once, and a `bool` argument, whose
  error names `std::bool`. The negatives cover another byte local, a
  copy and its original, an alias as argument and as receiver,
  `x.push({let x=b"b";x})`, a block that passes the local to a call, two
  arguments, no argument, a parameterized `push`, captures, escapes, a
  return of the local, a forbidden use in a dead branch, both partial
  matches and the mixed cases. At work 12 the candidate halts after
  `once` and eleven numbered lines, and at 60, 200 and 4,000 it
  finishes; each run's lines extend the forced legacy run's at the same
  work and prefix it at 64 times the work. The live interrupt uses an
  asynchronous negative refused by a separate alias: once the pending
  request reaches the test server, SIGINT ends it with one `ready` line,
  exit 130 and one interruption. On the admitted path, a cancellation
  injected before the self-push, on fixed and one-charge sliced
  execution, ends the run with no later work, and fuel exhaustion at the
  same point does too. On both drivers, a self-push that runs fails with
  `Type`, `NumericArgumentNumber` on argument 1, expected a number and
  found `std::bytes::Bytes`, at the push's span; the receiver is the
  same live handle as the argument, and its contents, length, capacity,
  charge and the store's totals are unchanged. With a byte limit that
  leaves no room to grow, the error is still `Type`, not
  `StoreCapacity`. No entry or byte survives any exit.
- Control 3. Scope. The product change stays within the map's one
  production file. Of the 51 core examples, 50 keep their engine,
  stdout and exit in both native requests, and `byte-push-alias`
  moves to execution, printing `once` and `42`. The corpus passed all
  118 programs in each mode (CORPUS 53f6e917). The engine's seven, the
  helper's one and the installed client's zero defined dynamic symbols
  equal 7d77abb5's (`exports.json` a833ca53).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision 7d77abb5`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on 53a47ff9: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0476, since the new checks extend existing tests. The root suites
passed 807, 746 and 735 tests (11, 8 and 8 ignored), two more each,
and the async suite with the REPL under test support passed 82, one
more, as the map predicted. The Polars suite passed 330 (2 ignored).
The naming recount equals the committed 4,123 keys, and the Miri
manifest is unchanged. The compiler's dependency files list all five
touched files across 37 recipes (`coverage/RESULT.json` 19cc5491).

Identities. All four change, as the map predicted: the engine
f42f758b to 6ddcde5c, the helper 18cf086e to e0435078, the runner
61a1a50d to 6a144ce5 and the worker 3543ac2b to faa66c31. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
e6031f7b): all 1,584 engine and 277 installed bodies match 7d77abb5's
under the approved normalizations, and the launcher's four
engine-size immediates equal 29,339,736 and 29,339,608 bytes on their
sides. The gate, on nano, passed all 32 per-record rows against
7d77abb5 and all 32 cumulative rows against the anchor 48fe3b15
(RESULT 90d88a0d), with the anchor's capture 3871a447 from cache and
all 40 fixed selectors unchanged. Every scored W and T total equals
the base's at both sizes: setup, execution, growth and the native-off
inner counts are unchanged (`D6.json` 1551845b). The installed client
keeps 27,380 relative relocations, so the loader does no new work. In
native-on setup the libc routines show no difference: calls match by
caller, 422,464 per side in 1,920 groups, so Decision 6's libc
provision was not needed. Outside the scored counts, the raw dispatch
and query profiles each lose the same 6 W and 2,158 T, function by
function, in the stack query: `pthread_getattr_np` reads one line
fewer of the process map, 51 calls each to `getline` and `sscanf`
against 52, and three unnamed entries, each 4,096 bytes lower, that
call `memchr`, `strlen` and `memcpy` run two instructions fewer
each. No row has `ordinary_pass_all=false`, and nothing is
unattributed.

### Signing and final

Gemini (seq 55286) accepted 53a47ff9. The signed 4859a0b0 has its tree
(b2c92dd7), the plan 051a843e as its parent and the same message bytes;
Claude checked all three before the final, and Codex (seq 55285)
confirmed the signed commit.

The complete final on nano, FINAL-v1 on the signed 4859a0b0, passed all
115 checks in 3,751.3 s (RESULT eddc7e53). Its export coverage
(747eb249) is byte-identical to the coverage of Codex's export of
53a47ff9. Its `candidate-EXPORT.json` (90c61257) differs from Codex's
(aa73f258) only in provenance: the commit, archive and proof. Every
other field is equal, the engine 6ddcde5c, the helper e0435078 and the
runner 6a144ce5 among them. Its fixed-route gate (RESULT 04646667)
passed all 32 per-record rows against 7d77abb5 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by Decision 8: row 5's last example, `byte-partial-match`, a
  byte local matched against a literal pattern whose wildcard arm
  returns the local, as in `match x {b"abc"=>42,_=>x}`.
  With it row 5's six examples are done; the rest of row 5 is the
  byte API surface, constants and sessions, the host boundary and the
  round-trip exit test.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
