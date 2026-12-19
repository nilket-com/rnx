# Implementation plan 0467: HTTP route preparation checks its handlers without a VM

Plan: plans/adr/0467_http_route_preparation_checks_its_handlers_without_a_vm.md.

## Steps

1. Map on the published base ee932846, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch;
   - the case matrix with each case's base result and text;
   - which guard or the lookup decides each case, and whether
     compiled source can reach the lookup's failure;
   - the debug and unit argument counts of every HTTP-addressable
     entry that passes the guards;
   - each route preparation path with its startup error, location
     and log events;
   - the inventory before and after, the predicted identity changes,
     the naming delta and the test count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the root suites in every configuration the final runs, the
     HTTP server's tests, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate: Controls 1 to 5 on nano, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. `Program::http_function` checks a handler through
`Unit::validate_entrypoint` and constructs no VM. The four guards
before it keep their order and text, and every case of the map gives
the base's result through the check itself and through route
preparation. The routing inventory has six VM constructor sites, down
from seven. Only the runner's identity changes. HTTP handlers still
run on the legacy VM, and startup still runs a valid `routes`.

The map (Step 1) has the ID 5389a8a6, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is c7cbefc2. Claude and Gemini accepted it
(seq 53934, 53938). It ran 172 direct checks on ee932846, each through
`http_function`, and 170 of them through route startup as a route
handler, one of the three hooks, `routes` or `main`:

| Decided by | Cases | Base result |
|---|---:|---|
| No debug info | 6 | "compiled function metadata is unavailable" |
| No debug signature | 66 | `None` |
| Signature not named | 14 | "NAME is not a compiled Rune function" |
| No reverse entry | 0 | unreachable by an item path |
| Lookup | 86 | the count, the same in debug info and unit |

Of the 170 startups, 80 loaded a table, 12 found none and 78 failed,
70 of them with a location; 12 logged "main is unused". The map
showed why no compiled source reaches a lookup failure:
- every one of the 268 named signature occurrences an item path can
  select has a reverse entry and the same count in the unit,
  associated functions and instance methods included, `self` counted;
- an instance method's second, dispatch hash has no reverse entry,
  but no item path spells it;
- closures and async blocks can count arguments differently in the
  debug info and the unit, but their paths have numeric components
  that no route name can spell;
- a re-export copies the target's unit entry without a debug
  signature, so the alias stops at the debug signature check, as a
  `routes` alias with a valid zero-argument target does.
These hold for units the compiler built, and assume that path and
generated hashes do not collide.

The candidate changes exactly the map's three paths, with 389 lines
added and 4 removed:
- `src/server.rs`: the VM construction and `lookup_function`
  become `validate_entrypoint(hash, args.len())`, under the same
  located "cannot resolve NAME: ERROR" error;
- `src/routing_inventory.rs`: a wiring check that `http_function`
  calls `validate_entrypoint`, and the removal of its allowed
  constructor;
- `src/http_server/routes.rs`: one table-driven test,
  `route_preparation_matches_compiled_metadata`, in a 380-line test
  module. It covers the map's cases with in-tree sources, puts a
  panicking body in every function the check must never run, and
  compares the captured log events.

The base's VM construction allocated an empty runtime context, and
that allocation could fail on its own. The candidate has no such
allocation, so that failure is removed on purpose; no allocation
sweep was run. One known behavior stays as it was: when the compiler
emits no debug information, route startup still reports "compiled
function metadata is unavailable". The empty, constant-only,
named-field struct, const fn and unused private function examples
take this path. A static alone can supply debug information without
a function signature, so the static-only example finds no table.

### Controls

Controls on the candidate, unsigned 94c6b67c (hand-off `SHA256SUMS`
b22970f6, `HANDOFF.md` 8ecdad91, `binding.json` fa305e64):
- Control 1. The map, above.
- Control 2. Answers. An observer built apart from the candidate ran
  the map's probe on it. Its 172 direct results and 170 startups,
  with texts, locations and log events, are byte-identical to the
  map's (`observations.jsonl` 9156bbf1; `probe/RESULT.json`
  a66dcb30).
- Control 3. No VM. The inventory equals the map's projection: 19
  rows (6 blocked, 12 with fallback, 1 direct), 6 constructor sites
  and 5 file oracles (`R1B-INVENTORY.json` b498209b). Its constructor
  scan finds no VM in `http_function`, and its wiring check finds the
  unit's method. None of the panicking bodies ran.
- Control 4. Scope. Product changes stay within the map's paths
  (`scope.json` 84f33eaa). All 51 core examples kept their engine,
  stdout and exit in both native requests (`core.json` e5767f7f).
  The corpus passed all 118 programs in each mode (CORPUS 7c45a814).
  The engine's seven, the helper's one and the installed client's
  zero defined dynamic symbols equal ee932846's (`exports.json`
  7031e5e1).
- Control 5. Exclusions. No file under `plans/` changed.
  `ci/hygiene.py` passed on the candidate and with
  `--revision ee932846`.

### Checks, identities and gate

Checks before hand-off, on nano: both preflights, development
subjects, formatting, Clippy, the guard's 15, the final's 449 tests
and controls (4 ignored), `cross` with every suite and all 155
measurement cases passed. The root suites passed 785, 724 and 713
tests (11, 8 and 8 ignored); the default suite gained the one new
test. The naming recount equals the committed 4,123 keys. The
compiler's dependency files list all three touched Rust files across
11 recipes (`coverage/RESULT.json` 7c606807).

Identities (`identity/manifest.json` 8733bc9d). Only the runner
changes, from caaebdc5 to d48a9d8e, as the map predicted; the
engine 882c32a1, the helper 31bd9716 and the worker e6f95e1a stay.
The engine and helper bytes are identical to ee932846's.

The gate, on nano, passed all 32 per-record rows against ee932846 and
all 32 cumulative rows against the anchor 48fe3b15, with the anchor's
capture 3871a447 from cache (RESULT d0ec7075, `D7.json` cc64f99b). No
per-record row has `ordinary_pass_all=false`. Inner W and T are
unchanged at both sizes in both modes. Native-on inner setup and
execution are each unchanged. All per-record growth deltas are zero.
Net dispatch W is unchanged and net dispatch T falls by 173 in both
modes: 2,327 fewer gross, 2,154 of them in the matched stack query.
The relocation phase attributes all 173 to the loader with zero
residual: 11 fewer relative relocations, 132 fewer instructions in
`_dl_relocate_object_no_relro` and 41 fewer in `strcmp`
(`dispatch.tsv` d41f0620). Under Decision 7 this is reported, not a
stop; 0466's inlining exception was not needed.

### Signing and final

Claude (seq 53943) and Gemini (seq 53947) accepted the candidate.
The signed b5bb848f has the tree of 94c6b67c (016f61c4) and the plan
f8de6a08 as its parent, with the same message bytes; Claude checked
all three before the final.

The complete final on nano, FINAL-v1 on the signed b5bb848f, passed
all 115 checks in 3,727.7 s (RESULT c7777919). Its export coverage
(0c2f0268) is byte-identical to the coverage of Codex's export of the
candidate. Its `candidate-EXPORT.json` (21b2cb8f) differs from
Codex's (602fd4f1) only in provenance; the engine, helper and
installed `rnx` bytes are the same, with the engine 882c32a1, the
helper 31bd9716 and the runner d48a9d8e. Its fixed-route gate
(RESULT acdacfd6) passed all 32 per-record rows against ee932846 and
all 32 cumulative rows against the anchor 48fe3b15, with its capture
3871a447 from cache. Every W and T total, per record and cumulative,
equals the candidate's gate, and all 16 native-on per-record rows
have `ordinary_pass_all=true`.

### Follow-ups, unnumbered

- Next record: the narrow column kernel, which lets narrow plans keep
  the fast and special drivers with a widening load, measured
  against 0466's timing, as 0466's Results placed it.
- Right after it, a Python interface is scoped, in a repository of
  its own, before the retirement series resumes. Six VM constructor
  sites remain, and the HTTP server still invokes handlers on the
  legacy VM.
- Compensated summation and the 16-CPU kernel gaps stay parked.
- A program without debug information fails route startup instead
  of finding no table. A later HTTP record may decide whether that
  should read as no table; 0467 kept it.
- Earlier follow-ups not placed here, from 0453, 0454 and 0459 to
  0466, stay open.
