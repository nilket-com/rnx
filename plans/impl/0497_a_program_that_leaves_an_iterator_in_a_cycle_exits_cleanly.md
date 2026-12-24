# Implementation plan 0497: a program that leaves an iterator in a cycle exits cleanly

Plan: plans/adr/0497_a_program_that_leaves_an_iterator_in_a_cycle_exits_cleanly.md.

## Steps

1. Map on the published base 48ae4905, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. A mistake in an added test's fixture is
   corrected without a stop if the product, the map and every assertion
   stay as strong, and the hand-off lists it. On nano, stopping at the
   first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - a build of the gate's controller on this exact commit first, then
     the exact exports, with the list of scored bodies that changed and
     the cause of each, then the startup count of Decision 6, then the
     gate;
   - the differential, the compiled-code digests, the Miri tests of
     Control 4, the engine tests, the session tests with the notebook's,
     both stack headroom tests, the frame bounds and the allocation
     comparison;
   - all 56 shared contracts of `rune-suite`, and then `wrong_arity`
     alone with nothing beside it;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3, 6 and 7, the
   identities and the corpus, and the gate and the startup count again
   if the exports differ from those of Step 2. Commands and output
   hashes are kept for the Results. No log is overwritten: each step
   writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. A store closes whatever leases its entries have, so a
program that leaves an iterator in a cycle, or held by one, exits as on
the legacy VM. A session with such an iterator ends and resets without
an error. The product change is the deletion of one check in
`Store::close`. One complete final passed all 115 checks.

### Plan, map and change

Both reviewers accepted the plan's second version, b1e44361 (Codex seq
59303, Gemini seq 59305). Gemini accepted the first, fafbca0b. Codex
held it (seq 59291): `Vec::resize` takes a lease that no entry holds,
two tests go on with the store after the refusal, and the reset of a
session was missing.

The map (Step 1) has the ID 645869ec, the SHA-256 of its `SHA256SUMS`.
Claude (seq 59322) and Gemini (seq 59328) accepted it. Claude's
acceptance had one condition: the changed and added tests are run on the
unchanged `Store::close` and fail there. They did: all four library
tests and the root test, each with the refusal. Before that, the native
test had not compiled, for want of an import.

Codex wrote the product change, the tests and the map. The proof on the
leases in the map, the check of the new programs' compiled code, the
Miri run and every check of Step 2 from the focused tests on are
Claude's, with the scripts that Codex had prepared. Gemini reviewed all
of it.

The change, signed as 833a0c7b (tree 1b78ad5b), touches six files, with
166 lines added and 16 removed:
- `execution/heap.rs`: `Store::close` loses the check, and its
  documentation says what happens to leased entries. No other product
  line changes.
- `execution/tests/values.rs`, `execution/heap/sorting_tests.rs` and
  `execution/heap/native.rs`: the closings of Decision 5.
- `execution/heap/host_value_tests.rs`: one new test. It closes a store
  with every kind of lease and a host value in a cycle, and then a
  second store in which a host value's destructor fails.
- `tests/routing_paths.rs`: one new table of nine programs against the
  legacy VM, with native code off and on.

### What still differs

Nothing that the map covers. The map's oracle was an older build of the
legacy VM without `Array.iter`, so the map took its expected results for
eight programs from other evidence: six from the installed build's
legacy fallback, and two that sum an `f64` array from the same sum
without a cycle. On the current stock legacy binary (6aa26391) the
candidate has the legacy VM's stdout, stderr and exit in all 610
observations, these eight programs included.

### Controls

On the unsigned candidate 8d3d214a, whose tree is the signed one.
- Control 1. The map, above.
- Control 2. Differential, in both native requests. All 305 programs of
  the map have the expected stdout, stderr and exit. 120 of the 610
  observations change, all of them to the legacy VM's result. The 21,756
  programs that 0496 pinned and the 658,282 rows of the matrix keep
  their results. All 18 session runs, three on each of the three front
  ends in both native requests, agree with the legacy worker's, and a
  reset is followed by a working input in the next epoch. In a separate
  sample Claude ran 3,000 new random programs with iterators in and
  beside cycles as files, each with native code off or on, and compared
  output and exit status with the stock legacy binary. All agree,
  against 2,556 on 48ae4905. The seed is 97. The receipt of this sample
  and of the 610 observations on the current legacy binary is 5795b3df,
  made after the final with the candidate's programs, which are the
  final's.
- Control 3. Compiled code. All 4,162 eligible digests match, and so do
  those of the 205 new programs that compile. The first run of the
  second check stopped on the base: its reader did not know the table of
  a fused array loop. The corrected reader compares that table too.
- Control 4. Memory. Two of the three changed library tests, the new one
  and the older one on a destructor that fails pass in the final's Miri
  configuration. The third changed test, on the native snapshot, needs
  native code, which that configuration does not build. It passes in the
  native suite.
- Control 5. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 6. Scope. The changed files are the map's six. The core
  examples keep their engine, stdout and exit. The corpus passed all 118
  programs in each mode (CORPUS 5273ce19). The defined dynamic symbols
  are equal.
- Control 7. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 8. The final, below.

### Cost

Startup, a file whose `main` returns 42: 31,597,690 Ir on 48ae4905 and
31,602,171 on the candidate, against a limit of 31,660,885. Of the
4,481, 4,247 are in the launcher, most of them in glibc where it reads
`/proc/self/maps` to find the stack. The other 234 are in the engine's
process, where the `memset` of the dynamic loader takes 266 more and the
rest 32 fewer. Both depend on the layout of the image.

No scored body changed. Both stack headroom tests, the frame bounds and
the allocation comparison pass with their limits unchanged.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,121
with execution and serde, 2,479 native and 2,449 optimized. The root
suites passed 836, 764 and 775, with 11, 8 and 8 ignored. The async
support passed 94, Polars 330 (2 ignored), the final's controls 449 (4
ignored) and the guard 15. All are the counts that the map expects. The
cross suite, notebook, measurement cases, frames and allocation checks
passed, and the compile sweep covered 42 recipes and the six touched
files.

All four identities change: the engine a0e9fd32 to b9b5deee, the helper
808aaa12 to 5e29c96e, the runner 26a69f76 to e866c2fd and the worker
92aed4ea to 764b84ab (`checks/exports.json` 8da7aa7a). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against 48ae4905 and
all 32 cumulative rows (RESULT 69259d86). In the per-record rows every
difference is zero, in W and in T, dispatch included. The controller was
built on the candidate first, and the gate ran once. The first call of
the export stopped before it built anything, because its output folder
did not exist.

### Final

Gemini (seq 59360) and Claude accepted the hand-off (seal ad05bcb8).
Codex read it and corrected its wording (seq 59358): which process has
which part of the startup cost, and which of the library tests is new.
The signed 833a0c7b has the plan b1e44361 as its parent and the plan's
message for it.

One complete final on nano, FINAL-v1 on the signed 833a0c7b, started
with 188.5 GB free and passed all 115 checks in 3,936.8 s (RESULT
b1269913). Its export coverage (07ce03ef) and its three programs are
byte-identical to those of Codex's export of 8d3d214a. Its
`candidate-EXPORT.json` (cdabf842) differs from Codex's (8659344a) only
in provenance: the commit, the archive and the proof. Its fixed-route
gate (RESULT 99991cc4) passed all 32 per-record and all 32 cumulative
rows, with its anchor capture 3871a447 from cache, and every value of
both tables equals the candidate's gate (69259d86).

### Follow-ups, unnumbered

- Next: the type of an iterator as a value. Then the constructors and
  conversions of byte strings, constants and sessions, the binary round
  trip and the other steps to the removal of the legacy VM.
- The error texts that 0494 lists and the open follow-ups of 0493 stay
  open.
