# Implementation plan 0485: Byte-string locals share one value on the execution engine

Plan: plans/adr/0485_byte_string_locals_share_one_value_on_the_execution_engine.md.

## Steps

1. Map on the published base 31f31e34, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how a share is identified, how a veto of one name reaches every
     name of its root, why no admitted operation can rebind a name,
     and how each name's slot owns and releases the shared entry;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, both first
     refusals of each shifted case, and the entries, charges and
     releases the execution-only tests of Decision 5 expect;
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

Outcome: accepted. On the execution engine, `let y = x` now gives a
proven byte local a second name for the same bytes when its whole
initializer is the bare name, and so does a chain of such bindings, a
shadowing `let x = x`, a share in a nested block and an unused share,
from a bound literal, a proven conversion or a named clone. Every
operation that 0476 to 0484 admit then runs through any of the names and
sees every earlier mutation made through any of them, with the legacy
result. A share adds no store entry and no bytes; the shared bytes are
released with their last owning reference. Each name remains its own
binding for the rules that compare bindings, a veto of any name vetoes
every name of its share, and a share stands for its root in the
tail-clone rule. Assignment to any name keeps the legacy VM. No opcode,
private encoding or error detail is added. The first candidate passed
every check, and no core example moves: 36 of the 51 still select the
legacy VM in each native request. Every case of the differential gives
the forced legacy result, and the record's one complete final passed all
115 checks.

### Map and change

The plan followed a joint survey of the remaining byte work by Claude,
Codex and Gemini, which ordered it as shared identity among locals,
general value flow, the remaining indexing and mutation forms, and the
byte protocols. This record takes the first, narrowed to bare `let`
shares. Codex held the first draft (seq 56102) for the `move` capture,
the share's exact form, the rules that compare bindings and the clone
provenance, and both reviewers accepted the second (seq 56113 and
56116).

The map (Step 1) has the ID 1c135797, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 711a77a4. Claude and Gemini (seq 56129) accepted it. It
confined the change to five files, two of them production, and froze
1,207 file cases per native request on 31f31e34: 991 that move to
execution, 657 from `ByteStr` and 334 from `Method`, 51 of which fail at
run time as legacy does; 14 that already run on execution and keep their
route and result; and 202 that keep the legacy VM. It pinned 4,442 first
refusals and positions and every run-time error by message and location.
Eighteen first refusals shift, each pinned with both spans and an
independent witness of the same width. In file and generic compilation,
four programs that refuse on their own expose `FormatSpec` at the `255`
of a function before or after `main` once the share no longer refuses:
`ByteStr` at 67..73 and 38..44 moves to 23..26 and 91..94 for a literal
root, and `Method` at 79..93 and 50..64 to 23..26 and 111..114 for a
conversion. Ten more shift in generic compilation only, where an
admitted share exposes a byte tail that generic compilation does not
seal; as files, all ten run on execution. No other shift is accepted.

The proof now reads whole statements before the walk flattens a block,
in the root block and in every nested block, and records each bare `let`
whose source is a proven byte name, by the binding's identity. Each name
keeps a root: a literal or a conversion is its own root, a share takes
its source's root, and a named clone starts a new root linked to its
source. Only the recorded initializer read and the proven clone receiver
are exempt from the ordinary use walk; any other use of any name, in
dead code included, vetoes its root and with it every name of the share,
and a clone's veto still reaches its source. The comparisons of 0477 and
0478 still compare names, so `y.push(y)` is the self-push error on
execution while `x.push(y)` keeps its refusal. In 0475's tail-clone rule
a share stands for its root, so `let c=x.clone();let y=c;y.clone()`
cannot pass as a clone of an original, and a refused share reports the
original initializer's refusal, found by following shares and clones
back to the literal or conversion. At emission, an ordinary `let y = x`
first asks whether `x` is an emitted byte name, without allocating, and
otherwise takes its unchanged path; an admitted share lowers through the
ordinary variable copy into the new name's own slot, which retains the
store entry, and the existing slot and frame releases discharge each
owner.

The change, unsigned 29b7f56f (tree e05f2895), touches exactly the map's
five files, with 3,184 lines added and 212 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+200, -113):
  the per-block collection of shares and clones, the roots, the vetoes
  by root, the share binding and the original refusal.
- `rune/crates/rune/src/execution/heap/literal_bytes.rs` (+12, -2):
  test-only observations of a push, within the capacity, with growth and
  on a failed growth, and the module comment.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+507,
  -22): the execution-only tests.
- `tests/routing_paths.rs` (+2,420, -74) and `tests/async_execution.rs`
  (+45, -1): the differential, the work boundary, the interrupts and the
  moved pins.

No opcode, private encoding, error detail, store behavior, client or
public function changes; outside test builds, the store's code is
unchanged.

### Controls

Controls on the unsigned 29b7f56f (hand-off `SHA256SUMS` 4df22264,
`HANDOFF.md` 8b55d2cc, `scope.json` 2f165fcf, `controls.json` 13d574ae,
`routes/RESULT.json` 130400ba):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 1,207 cases give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route: the 991 admissions and the 14 controls each print one
  execution selection, the 202 negatives keep their route and, but for
  the pinned shifts, their first refusal, and all 4,442 positions match
  the map. The admissions cover literal, converted and named-clone roots
  with one to three hops, every writer and every peer, growth, a push
  into the capacity kept by `clear`, `clear` and `x[k] = v`, each
  observed through the other names by length, capacity, emptiness, both
  ends, a read or its fault and a literal match; direct and match
  returns and tail clones; clones before and after a mutation,
  independent in both directions; empty roots growing to 8; unused
  names, shadows, nested blocks, a literal made in a loop body and an
  outer value shared in each iteration; helpers, asynchronous files,
  saved values, siblings, prior output and the fault order of 0484. The
  pairs of the plan are pinned: `y.push(y)` gives its located error on
  execution at column 54 while `x.push(y)` keeps the legacy VM; a match
  returning its own scrutinee on the wildcard path seals while one
  returning another name keeps its refusal; a tail clone of a share of a
  literal or a conversion seals while one of a share of a named clone,
  one outside its receiver's block and a share vetoed in dead code keep
  the initializer's refusal. The negatives cover `let y = (x)` and block
  initializers; assignment to any name, including `x.push({x=b"b";99})`,
  which gives `(98, 4)`, and `x[0]={x=b"b";99}` with and without a
  grouped receiver, which give `(99, 97)`; `x.extend(y)`, which fails
  with `Cannot read argument 1: it is being written` at column 54; a
  `move` capture, which gives `(false, b"abc")`; arguments, tuples,
  containers, captures, hashing and a constant. Without the default
  modules and in sessions, a share keeps `ByteStr` at the initializer in
  `main` and a helper. With a budget of 12 work units the automatic run
  halts after 12 complete lines, where the forced legacy run prints only
  `once`, and with 60, 200 and 4,000 it prints all 22; each automatic
  run's output extends the forced legacy run's at the same budget and is
  a prefix of the forced run at 64 times the budget. Both live interrupt
  files exit 130 with one `ready` line in both requests; the bare share
  moves to execution and its grouped form keeps the legacy VM. On fixed
  and sliced execution, any number of shares of `b"abc"` hold one entry
  of 3 bytes, the same handle and one owner per live slot; a write, a
  `clear` and a push into spare capacity through any name record one
  event each at 3 bytes; a fourth byte through any name records one
  event and grows the entry to 8 bytes once; under a limit of 7 bytes
  that growth fails with the store's capacity error, records no event
  and leaves every name at `abc` and 3 bytes, as a snapshot before
  cleanup shows; a clone holds its own entry, 6 bytes for two of `abc`,
  11 when the original grows after the clone and 12 when it grows
  before; a clone of cleared bytes has capacity 0; and a `String` of
  capacity 42 converted while its source is retained is one byte entry
  of 42 bytes beside the moved marker. Owners are counted at the copy
  and at each release, of a local, a temporary and a sealed result, in
  both orders for a share and a clone; the surviving name keeps its
  bytes and charge, and the last release leaves nothing. A pause before
  a share, after it and after a mutation through a peer resumes with
  each mutation once; fuel exhaustion, cancellation and drop at each
  pause, each run-time error and each failed sibling release every entry
  and byte, with no double release, and the executor is reused.
- Control 3. Scope. Product changes stay within the map's two production
  files. All 51 core examples keep their engine, stdout and exit in both
  native requests, 15 on execution and 36 on the legacy VM. The corpus
  passed all 118 programs in each mode (CORPUS 1f80b8a0). The engine's
  seven, the helper's one and the installed client's zero defined
  dynamic symbols equal 31f31e34's.
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate and
  with `--revision 31f31e34`.
- Control 5. The final, below.

The map searched 6,527 tracked files for pinned routes, including the
programs that shell scripts, C sources and Python files generate. Of 76
pins in `tests/routing_paths.rs` that use a share, 73 now refuse through
a grouped initializer, `let y = (x)`, keeping their names, selectors and
refusals, and their bare forms join the differential; the cross push,
the capture and the tuple escape keep their sources. The library's
`check_byte_binding_contexts` groups 21 initializers the same way, and
one interrupt negative in `tests/async_execution.rs` is grouped while
its bare form runs in a new live signal test. In all, 96 fixture lines
cover 113 pinned rows. The C16g stock oracle does not change. Of the
equivalent files of its 14 value-flow cases, the one that already ran on
execution keeps it and the other 13 keep the legacy VM; scalar
observations of its `methods/alias` and `mutation/alias-set` cases,
`(3, 3, 97, 97)` and `(3, 3, 122, 122)`, move to execution, and the
clone control `(2, 3, 97, 97)` stays.

Claude also probed the candidate's development build against forced
legacy, outside the differential, with 27 programs in both native
requests. All gave the same stdout, exit and diagnostics. Shares
observed through each other name, growth from 3 to 8 seen through both,
a three-name chain, a clone after a mutation through a share, a shadow,
a share per loop iteration, a share of a conversion, a share in a nested
block, an unused share, a share in a helper, a shadowing share of a
clone and a share of a converted root with a clone of it ran on
execution, as did `y.push(y)` with its error. Rebinding through a push
argument and through an index value, `x.push(y)`, `let y = (x)`, a
`move` capture, a share passed to a function in dead code and the tail
clone of a share of a named clone kept the legacy VM.

### Checks, identities and gate

Checks before hand-off, on nano, on 29b7f56f: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls and Clippy, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0484, since the new checks extend
existing tests. The root suites passed 823 tests with default features,
751 without them and 762 with the built-in modules only (11, 8 and 8
ignored), two more each, and the async suite with the REPL under test
support passed 90, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and all 48 Miri pins are unchanged. The compiler's dependency
files list all five touched files across 37 recipes
(`coverage/RESULT.json` 91824b0f).

Before the suite, compilation itself allocated exactly as on 31f31e34:
on the map's 74 inputs, ten forms of ordinary vector and object
assignment, 32 ordinary bindings, copies, groups, chains, shadows, inner
blocks and clones of numbers, vectors, strings and objects, and the 32
gate programs, the base's and the candidate's allocation events both
equal the map's trace (7dc97313), 78,504 events in order, by operation
and size. Both stack headroom tests passed, and the candidate returns
the base's result at all 261 nested associated-call depths that succeed
on 31f31e34. No recursive lowering frame grows: `prove_byte_bindings`
shrinks from 3,208 to 1,064 bytes and `bind_local_bytes` from 2,984 to
2,584, and the other fifteen measured frames, `block_body` at 7,144 and
`call_associated` at 8,904 among them, are unchanged. A development
build had grown `bind_local_bytes` to 3,064 bytes before the clone
binding moved out of line; that build was never a candidate.

Identities. All four change, as the map predicted: the engine b18b40a2
to 5c116798, the helper 109079c2 to 83d926c9, the runner 65f1ff16 to
1036bc64 and the worker 6cf626a3 to 8dec169a. The bare helper's bytes
are unchanged; its ID follows the engine's.

Before the gate, the screen of Decision 6 passed: all 1,584 engine and
277 installed bodies match 31f31e34's under the approved normalizations,
with their multiplicities, and the client's entry choice, ordinary
preparation and synchronous closure, and the observer's preparation and
closure, match. The gate, on nano, passed all 32 per-record rows against
31f31e34 and all 32 cumulative rows against the anchor 48fe3b15 (RESULT
df3b0fc4), with all 40 fixed selectors unchanged (`D6.json` 3fac2592).

No W, execution, growth or native-off count moves, and every inner count
is unchanged at both sizes. The one scored difference is in native-on
setup, which rises 48 T at each size of every workload. It is loader
work: the installed image has four more relative relocations, 27,402 to
27,406, and `_dl_relocate_object_no_relro` rises from 381,179 to
381,227. The dispatch profile accounts for it: dispatch W rises 6 and
its subtracted stack query 6, and dispatch T rises 2,158 and the query
2,110, because the thread attribute query reads 52 lines instead of 51,
with `strtoul` at 104 calls instead of 102 and the string and memory
stubs called once more, all in both, leaving only the loader after the
addresses are aligned. The native-on setup calls into string and memory
routines match by caller, 422,464 per side in 1,920 groups. No row has
`ordinary_pass_all=false`; the two native-on setup levels of
`shared_rows` have `ordinary_pass=false`, 48 against the frozen
allowance of 11, and pass on the frozen check with zero residual under
the relocation rule.

### Signing and final

Gemini (seq 56157) and Claude accepted 29b7f56f, and the final started
with 176.0 GB free on nano. The signed 70324eb0 has its tree (e05f2895),
the plan e39ad969 as its parent and the same message bytes; Claude
checked all three before the final.

The complete final on nano, FINAL-v1 on the signed 70324eb0, passed all
115 checks in 3,921.5 s (RESULT ce9c8725). Its export coverage
(b40fe8a9) is byte-identical to the coverage of Codex's export of
29b7f56f. Its `candidate-EXPORT.json` (40e24044) differs from Codex's
(157bbbd0) only in provenance: the commit, archive and proof. Every
other field is equal, the engine 5c116798, the helper 83d926c9 and the
runner 1036bc64 among them, and the engine, helper and installed exports
are byte-identical. Its fixed-route gate (RESULT 41fe718f) passed all 32
per-record rows against 31f31e34 and all 32 cumulative rows against the
anchor 48fe3b15, with its capture 3871a447 from cache and all 40 fixed
selectors unchanged. Every W and T total, per record and cumulative,
equals the candidate's gate, and no row has `ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next, by the survey's order: general byte value flow, through
  arguments, returns, tuples, vectors, objects and options, captures
  without `move` and computed receivers, with the result formatter
  rendering bytes nested in a returned value. Before assignment to a
  byte name is admitted, by that cut or a later one, push must read its
  receiver before its argument, as the legacy VM does, while an indexed
  assignment to a local reads the local after its value; and once a byte
  value can be moved, a write must fail on the moved value before its
  operands convert, while a read converts its key first. Then the
  remaining indexing and mutation forms, the byte protocols, constants
  and sessions, the host boundary and the binary round trip through both
  engines as the exit test.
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
