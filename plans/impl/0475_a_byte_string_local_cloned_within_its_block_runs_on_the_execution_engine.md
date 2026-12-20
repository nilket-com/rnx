# Implementation plan 0475: A byte string local cloned within its block runs on the execution engine

Plan: plans/adr/0475_a_byte_string_local_cloned_within_its_block_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base ee7b1b3a, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how a clone site is approved and its destination checked, and
     how a local clone stays out of the return producers;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, both first refusals of each mixed case, and the charges
     and releases the execution-only tests of Decision 5 expect;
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

Outcome: accepted. A zero-argument `clone()` of a byte local now runs
on the execution engine as an expression statement or as the whole
initializer of a named `let` in the block that declares the local.
A statement copy is released at once, and a bound copy is a byte
local in its own right, charged and released apart from its source.
The block analysis records those exact clone sites before its walk,
treats each as an approved read of its receiver, and propagates a
forbidden use of any copy back to the original, which then refuses at
its initializer as before. Local clones are emitted directly and never
become file-return producers; the sealed file return keeps its route
and checks with the original as its only receiver.
`byte-discarded-clone` and `bytes-into-held-clone` move from the
legacy VM to execution with the same stdout and exit, so 39 of the 51
core examples select the legacy VM in each native request, down from
41. Every case of the differential gives the forced legacy result,
with the two first-refusal shifts the map predicted. The record's one
complete final passed all 115 checks.

### Map and change

The map (Step 1) has the ID 5d538ebc, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 60528bf8. Gemini (seq 55092) and Claude
(seq 55098) accepted it. It confined the change to seven files, three
of them production, and froze 72 file cases per native request on
ee7b1b3a: 33 that the change admits, four that already run on
execution, 31 isolated negatives at their exact base spans and four
mixed cases. 0474's contexts carry over.

In two of the mixed cases an admitted clone comes before a forbidden
local, so the base refuses at the cloned local and the candidate at
the forbidden one. The map pinned both refusals on the base by
replacing `a.clone();` with `a.len();` and two spaces, which keeps
every offset:
- `mixed-literal-first-good` moves from `ByteStr` at 38..42 to
  `ByteStr` at 59..63;
- `mixed-conversion-first-good` moves from `ByteStr` at 49..53 to
  `Method` at 70..84.

The other two mixed cases, with the forbidden local first, keep their
base refusal. All four still fall back before any effect and print
`once` and `42`.

The change, unsigned ad156e45 (tree ddc34d76), touches exactly the
map's seven files, with 1,312 lines added and 23 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+136,
  -18): `eligible_byte_bindings` records the direct clone sites and
  their copy edges, skips exactly those receiver edges in its walk,
  limits the sealed tail to an original receiver, and sweeps the edges
  in reverse to propagate a copy's veto; it now returns the eligible
  set and the sites in one boxed proof. `bind_local_bytes` binds a
  proven copy, and a private emitter calls `CLONE_LOCAL_BYTES`
  directly and releases a statement copy at once.
- `rune/crates/rune/src/execution/lower.rs` (+9, -1) and
  `rune/crates/rune/src/execution/lower/host_callables.rs` (+1): the
  set of bound copies on each lowering, and the statement arm of
  `block_body`.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+385)
  and `.../tests/returns.rs` (+47, -2): the execution-only tests and
  the sealed-return chains.
- `tests/routing_paths.rs` (+690, -2) and `tests/async_execution.rs`
  (+44): the two pinned routes now select execution; the
  differential, the work boundary and the interrupt.

No opcode is added, and the store, execution, the general clone arm
and the file-return proof are unchanged.

Before the first commit, a focused build found that a test helper
shadowed `file()`; renaming the binding fixed it. Before hand-off, the
first unsigned candidate, eb93f331, failed the unchanged debug
stack-headroom test at block depth 126 before any export or gate:
the new statement arm and a larger proof had grown
`block_body`'s debug frame from 7,144 to 7,560 bytes. Within the
map's lines, the two statement paths now share one result and the
proof is built lazily in a fallible box; the frame is back to 7,144
bytes, the depth limit stays 128, and the headroom and stack tests
pass. Every check below ran afresh on the replacement, ad156e45.

### Controls

Controls on the unsigned ad156e45 (hand-off `SHA256SUMS` 1cc0b52e,
`HANDOFF.md` 551ba1ee, `controls.json` 38673d13, `scope.json`
38d138ac, `routes/RESULT.json` 405af4ec):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 72 cases give
  the forced legacy exit, stdout and located stderr on the
  candidate's automatic route: the 33 admissions and the four
  execution controls each print one execution selection, and the 35
  fallbacks keep their route, with the base refusal except for the
  two mixed shifts above. The admissions cover both examples from a
  helper and in the main file; literal and converted sources; empty,
  NUL, high-byte and 4,096-byte literals; an unread copy and each
  approved read of a copy; a push into either handle, after which
  the other keeps its bytes; two copies of one source and a copy of
  a copy; shadowing, loop re-entry, an early return, `?`, a panic and
  asynchronous bodies; and a local copy beside the original's sealed
  file return, from both sources. The negatives cover every position
  of Decision 2, a copy as the sealed tail's receiver from both
  sources, each forbidden use of a copy, and a forbidden use of a
  copy's copy, which refuses at the original's initializer. At work
  12 the candidate halts after 11 complete lines, and at 60, 200 and
  4,000 it finishes; each run's lines extend the forced legacy run's
  at the same work and prefix it at 64 times the work. In both
  requests, a SIGINT sent after a statement clone, once the pending
  request reaches the test server, ends the run with one `ready`
  line, exit 130 and one interruption. On fixed and one-unit sliced
  execution, source and copy have distinct handles and entries, the
  copy holds only the live bytes, and a push into either leaves the
  other unchanged. A three-byte source and its copy fail at the clone
  with `StoreCapacity` under a five-byte limit, before any later
  output, also as a statement, and complete under six and seven. An
  empty copy is charged zero bytes; under an entry limit it needs two
  entries for a literal source and three for a converted one, and one
  fewer fails at the clone. A statement copy is released at once,
  and every exit leaves zero entries and bytes in the store.
- Control 3. Scope. Product changes stay within the map's three
  production files. Of the 51 core examples, 49 keep their engine,
  stdout and exit in both native requests, and the two examples of
  Problem 1 move to execution, printing `once` and `42`. The corpus
  passed all 118 programs in each mode (CORPUS f95a0b4d). The
  engine's seven, the helper's one and the installed client's zero
  defined dynamic symbols equal ee7b1b3a's (`exports.json` 78f41b45).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision ee7b1b3a`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on ad156e45: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0474. The root suites passed 803, 742 and 731 tests (11, 8 and 8
ignored), two more each, and the async suite with the REPL under test
support passed 80, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and the Miri manifest is unchanged. The compiler's dependency
files list all seven touched Rust files across 37 recipes
(`coverage/RESULT.json` 4370166f).

Identities. All four change, as the map predicted: the engine
0afb096f to 28a411e8, the helper a7c8c63f to a0ba1a96, the runner
e0ee7f2b to 69f759d4 and the worker 4fff84ef to c02acdc2. The bare
helper's bytes are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
03583557): all 1,583 engine and 277 installed bodies match ee7b1b3a's
under the approved normalizations, and the launcher's four engine-size
immediates equal 29,322,600 and 29,332,720 bytes on their sides. The
gate, on nano, passed all 32 per-record rows against ee7b1b3a and all
32 cumulative rows against the anchor 48fe3b15 (RESULT 217da514), with
the anchor's capture 3871a447 from cache and all 40 fixed selectors
unchanged. Scored W, execution T at both sizes, growth and the
native-off inner counts are unchanged.

Native-on setup T and native-off dispatch T rise by 24 in every
program at both sizes, all of it loader work (`D6.json` 307154ab): the
installed binary has two more relative relocations, 27,374 against
27,372, and `_dl_relocate_object_no_relro` runs 24 more instructions.
The gate's relocation phase attributes all 24 to the loader with zero
residual. For `shared_rows`, whose frozen setup level allows 11, that
attribution decides the level check at both sizes, as in 0470 and
0472 to 0474. Outside the loader, the raw dispatch and query
profiles each gain the same 2,272 T: 2,266 in the libc routines with
which `pthread_getattr_np` parses the process's memory map, which
changes with the engine's mappings, and six W at three unnamed engine
sites, two each. Each is equal in the two profiles by function, so
none reaches the scored count. Layout moves 96 unnamed inner sites by
8,192 bytes with equal counts. In native-on setup the libc routines
show no difference: calls match by caller, 422,464 per side in 1,920
groups, so Decision 6's libc provision was not needed. No
row has `ordinary_pass_all=false`, and nothing is unattributed.

### Signing and final

Gemini (seq 55118) accepted ad156e45. The signed 487ed889 has its
tree (ddc34d76), the plan fec4e6a3 as its parent and the same message
bytes; Claude checked all three before the final.

The complete final on nano, FINAL-v1 on the signed 487ed889, passed all
115 checks in 3,784.6 s (RESULT 24c28ea3). Its export coverage
(9e27d23d) is byte-identical to the coverage of Codex's export of
ad156e45. Its `candidate-EXPORT.json` (c2a0819e) differs from Codex's
(a3c6a46e) only in provenance: the commit, archive and proof. Every
other field is equal, the engine 28a411e8, the helper a0ba1a96 and the
runner 69f759d4 among them. Its fixed-route gate (RESULT 38a68bf1)
passed all 32 per-record rows against ee7b1b3a and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and no row has
`ordinary_pass_all=false`. Its native-on setup T and native-off
dispatch T rise by 24 in every program at both sizes, all of it
loader work with zero residual.

### Follow-ups, unnumbered

- Next, by Decision 8: row 5's next cut, `byte-return-checked-use`,
  a single terminal consumer, such as `len`, of a byte value returned
  through a resolved forwarding chain, with the same entry
  restrictions as the sealed return. The row 5 view finds that the
  leaf clone and the relay are each valid, and that the final
  `relay().len()` breaks the chain, so sealing reports the saved
  initializer refusal. `byte-push-alias` and `byte-partial-match`
  follow.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
