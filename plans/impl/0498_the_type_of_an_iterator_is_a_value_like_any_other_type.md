# Implementation plan 0498: the type of an iterator is a value like any other type

Plan: plans/adr/0498_the_type_of_an_iterator_is_a_value_like_any_other_type.md.

## Steps

1. Map on the published base 737b9cb9, read-only, with everything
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
     the cause of each, then the startup count and the four loops of
     Decision 7, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     session tests with the notebook's, both stack headroom tests, the
     frame bounds and the allocation comparison;
   - all 56 shared contracts of `rune-suite`, and then `wrong_arity`
     alone with nothing beside it;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3, 5 and 6, the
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

Outcome: accepted. A type value made from an iterator has the iterator's
exact type, and every operation on it that the plan covers gives the
legacy VM's result instead of an internal error. An iterator that a
closure takes keeps its name for its other aliases. One complete final
passed all 115 checks.

### Plan, map and change

Gemini (seq 59408) and Codex (seq 59410) held the plan's first version,
4af3c7b7. Among the reasons were `Store::take_capture`, which lost the
iterator's name, and the difference between a type on the right of `is`
and a computed type value. Both accepted the second, 852e3167 (seqs
59419 and 59420), and the third, f171374c (Gemini seq 59430, Codex seq
59439), which corrects what a captured alias gives for `==`, `<` and a
call.

The map (Step 1) has two halves, each named by the SHA-256 of its
`SHA256SUMS`: Codex's of the source, 20c3968c, and Claude's captures,
91a8ee1e. Claude (seq 59448) and Gemini (seq 59454) accepted the map.

The map's form of the type value did not hold. It was one public variant
of `Type` with the iterator type as its payload, and Codex's candidate
f758f924 had it. A variant with a payload lengthens the derived
comparison of `Value`, from 128 to 211 bytes. 53 scored bodies of the
engine changed and one, `equal_same_length` for slices of `Value`, was
gone. Eight of the installed program changed. Three loop cases missed
the limit of 2%: `of_val` by +2.07%, the comparison of type values with
native code off by +2.84% and `1 is i64` by +6.37%. The record stopped
there, before the gate (seqs 59469 and 59470). A payload of one byte
missed the limit in three cases too, and one of four bytes in one.

The correction of the map, ae799c10, replaces the variant with 17 public
variants without a payload, and names the three scored bodies that
change. Gemini (seq 59485) and Codex (seq 59488) accepted it, the public
variants by name. The plan did not change, since Decision 4 leaves the
form to the map. The variants, after `Bytes` and in this order, are
`VecIter`, `ObjectIter`, `OptionIter`, `RangeIter`, `UnsignedRangeIter`,
`CharRangeIter`, `RangeFromIter`, `UnsignedRangeFromIter`,
`CharRangeFromIter`, `RangeInclusiveIter`, `UnsignedRangeInclusiveIter`,
`CharRangeInclusiveIter`, `StringSplit`, `CharSplit`, `Chars`, `Skip`
and `Take`.

Claude wrote the form of the second candidate, 0a836c0a. The change to
`Store::take_capture`, its tests and the root table are Codex's. Claude
ran the checks of Step 2 and Step 3. Gemini and Codex reviewed the code
and the evidence.

The change, signed as cd33115c (tree 35307f2e), touches twelve files,
with 338 lines added and 8 removed:
- `execution/value.rs`: the 17 variants, with `Type::of_iterator` and
  `Type::iterator_name`, both `pub(crate)`, from and to the name that
  the engine already had for each iterator type.
- `execution/execute.rs`: `Type::of_val` of an iterator asks
  `diagnostic_type` for the exact type. This branch is behind the tag
  `Type::Iterator`.
- `execution/code.rs`: the check of compiled code refuses these types in
  the pool of types and in literals, and the tag `Type::Iterator` in
  literals too.
- `execution/heap/comparison.rs`: `type_hash` takes their hashes from
  `builtin_hash`. The case "invalid type hash" becomes one with two
  iterator types.
- `execution/heap/view.rs`: `ValueView::kind` answers `Type::Iterator`
  for them, so a host sees what it saw.
- `execution/heap/taking.rs`: `Store::take_capture` reserves the memory
  for the name before anything changes, and records it.
- `execution/detail.rs` and `execution/execute/host_bridge.rs`: the new
  types in two matches over all types. `detail.rs` also has the test of
  the 17 names and of the sizes: `Type` keeps 8 bytes and `Value` 16.
- `tests/routing_paths.rs` and `src/routing_inventory.rs`: one table of
  programs against the legacy VM, with native code off and on, and its
  entry in the inventory.
- `ci/data_consumers.json` and `tools/column/fixed_route_policy.json`:
  the declaration that `any_value_call` changes.

### What still differs

The captures are 2,759 programs, each with native code off and on, so
5,518 observations. On the candidate each has the result that the map
expects:
- 4,978 equal the legacy VM's captured stdout, stderr and exit. 2,100 of
  them did before and 2,878 do since this change.
- 432 still differ from the legacy VM and are as on 737b9cb9, as
  Decision 5 leaves them: 324 of `==`, `<` and a call on a moved
  iterator, 72 texts on other moved values, 6 calls on a type value and
  30 on a closure that captures nothing.
- 108, from 54 programs that make and move thousands of iterators, have
  no usable capture. The captured result is a compile error of the
  legacy VM, "Variable moved". Its compiler refuses
  `if c { drop(x) } else { let g = move || x; }` for any value, a vector
  or an integer too. The engine accepts it, and did on 737b9cb9. The
  captures were not edited. The same programs with `match` in place of
  this `if` compile on both. The engine gives the legacy VM's result for
  the `match` form, and the same result for the captured form, in all
  108.

What the two compilers accept here is an older difference and stays
open. With the two branches swapped, the engine's frontend refuses the
program and it runs on the legacy VM.

### Controls

On the unsigned candidate 0a836c0a, whose tree is the signed one.
- Control 1. The map and its correction, above. On the unchanged source
  the two library tests of the capture and the root table fail, and on
  the candidate they pass.
- Control 2. Differential, in both native requests. The 5,518
  observations are above. All 108 session runs agree with the legacy
  worker's. They are 18 cases on three front ends in both native
  requests: seven iterators and two controls, each with its type value
  made in one input and used in the next, and each captured by a closure
  in one input with the type made from an alias in the next. The 610
  observations of 0497 agree with the legacy VM's. Of the 21,756
  programs that 0496 pinned, one changes: index 341, `.cmp()` of two
  vectors that hold an iterator's type. It was pinned as the internal
  error and now has the legacy VM's result. The map did not list it. The
  supplement for this row is the hand-off, with `differential.py`, which
  requires the legacy VM's result for this index and the pinned one for
  all others. The 658,282 rows of the matrix keep their results.
- Control 3. Compiled code. All 4,162 inherited digests of compiled code
  match 737b9cb9. Of the 2,759 new programs, 2,642 have matching digests
  and 117 have matching refusals.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 5. Scope. The changed files are the map's twelve. The core
  examples keep their engine, stdout and exit. The corpus passed all 118
  programs in each mode (CORPUS e4ad81c0). The defined dynamic symbols
  are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

Four library tests on moved and captured iterators pass under Miri.

### Cost

Startup, a file whose `main` returns 42: 31,602,171 Ir on 737b9cb9 and
31,599,784 on the candidate, 2,387 fewer. Of these, 2,009 are in the
launcher and 378 in the engine's process. The limit was 31,665,375.

The loops, in Ir per round, with a limit of 2% (`logs/loops-check.log`
and `captures/loops-candidate/RESULT.json`):

| Loop | Native | 737b9cb9 | Candidate | Change |
| --- | --- | --- | --- | --- |
| `Type::of_val(1)` | off and on | 1,208 | 1,209 | +0.083% |
| `==` and `<` of two type values | off | 1,479.004 | 1,479.004 | 0 |
| `==` and `<` of two type values | on | 1,682.004 | 1,682.004 | 0 |
| `1 is i64` | off and on | 377 | 377 | 0 |
| a `move` closure that takes a vector | off and on | 6,476 | 6,490 | +0.216% |

The scored bodies that change are the three of the correction. In the
engine, `Store::diagnostic_type` goes from 624 to 621 bytes.
`ValueView::kind` goes from 628 to 611, in the installed program too.
There `Node::named` keeps its 3,618 bytes, and two of its instructions
have another thread-local offset. The pilot in the correction had 577
bytes for `diagnostic_type`. The candidate names every type without a
variant where the pilot had one arm for the rest, and the cause is the
same. Both stack headroom tests, the frame bounds and the allocation
comparison pass with their limits unchanged.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,122
with execution and serde, 2,480 native and 2,450 optimized. The root
suites passed 837, 765 and 776, with 11, 8 and 8 ignored. The async
support passed 94, Polars 330 (2 ignored), the final's controls 449 (4
ignored) and the guard 15. All are the counts that the map expects. The
cross suite, notebook, measurement cases, frames and allocation checks
passed, and the compile sweep covered 42 recipes and the ten touched
Rust files.

All four identities change: the engine b9b5deee to e34ca162, the helper
5e29c96e to b24ee100, the runner e866c2fd to 8ae0dcfa and the worker
764b84ab to 603fd16b (`checks/exports.json` 90029d56). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against 737b9cb9 and
all 32 cumulative rows (RESULT e229f0a0). In the per-record rows the
counts B and C are equal in W and in T. The start of the engine has 36
instructions more, for three more relative relocations in the loader.
With native code on they are in the setup phase of the T rows, at both
sizes, with no growth between them and no change in the execution phase.
With native code off they are in both dispatch levels of the T rows. The
controller was built on the candidate first, and the gate ran once.

Four steps of the verification were repeated, none for a fault in the
candidate. The replay stopped on the 108 observations and the inherited
programs on index 341, until each had its rule. The frames step lacked
an inherited table. The compile sweep still had the file list of 0497,
and its builds were not repeated.

### Final

Gemini (seq 59500) and Codex (seq 59502) accepted the hand-off (seal
404f9d14). The signed cd33115c has the plan f171374c as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed cd33115c, started
with 175.7 GB free and passed all 115 checks in 4,014.4 s (RESULT
f718c31a). Its export coverage (f3ae49ee) and its three programs are
byte-identical to those of the export of 0a836c0a. Its
`candidate-EXPORT.json` (7f21543f) differs from the candidate's
(137f1226) only in provenance: the commit, the archive and the proof.
Its fixed-route gate (RESULT 30b9a28c) passed all 32 per-record and all
32 cumulative rows, with its anchor capture 3871a447 from cache, and
every value of both tables equals the candidate's gate (e229f0a0).

### Follow-ups, unnumbered

- Next: the constructors and conversions of byte strings. Then constants
  and sessions, the binary round trip and the other steps to the removal
  of the legacy VM.
- A value that is moved in one branch and captured in the other, as
  above.
- A closure that captures nothing can still be printed and called after
  `drop`.
- The error texts of `==`, `<` and a call on moved values and of a call
  on a type value join those that 0494 lists. The open follow-ups of
  0493 stay open.
