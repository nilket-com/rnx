# Implementation plan 0517: Maps, sets and deques on the engine

Plan: plans/adr/0517_maps_sets_and_deques_on_the_engine.md.

## Steps

1. Start with main at 431341bf. Put the frozen contract repair first.
   Run the 19 contracts with six jobs. Save build time and run time
   separately. Keep the received and expected records for each row
   that fails. Check the live legacy VM before changing an expectation.
   Report an execution error separately and keep the failing case.
   A run writes `COMPLETED` at its end, so a stopped run has none.
   Include the repairs in the implementation of this record.
2. Add the three containers, eight iterators and `std::ops::hash`.
   Check the library registrations, ownership, leases, depth and
   capacity limits. Exercise wrapping and drawing through a method,
   a direct path and a held path. Check the diagnostic for moved
   values and the spelling of every type name in object markers.
3. Run the frozen contracts again on the candidate. Run `cross` with
   the five added host samples. A missing sample must name the path
   and type. Keep the planted wrong answers in the comparison even
   when the legacy VM happens to report no mixed-key errors.
4. Run Controls 1 to 5 with the native backend both off and on.
   Keep the programs, seeds, results and errors. Reduce an unexplained
   difference to a program and add it to the tests. Repeat the checks
   affected by each repair.
5. Prepare the plan and an unsigned implementation on it. Check
   formatting, names, Clippy, the inventory, preflight and subjects.
   Build the controller on that commit. Check its exports and run
   Control 7 before the long checks. Stop on a cost over the limit.
6. Run the gate, contracts and full native suite separately. Include
   the Polars and Candle builds in the controls. Check all other
   stages of the final. Save the commit, command and receipt for each
   check. Identify any evidence from an earlier tree.
7. Hand the plan and implementation to the reviewers together. List
   decisions made since the plan, differences and outstanding checks.
   After acceptance, sign the reviewed tree on the reviewed parent.
   Recheck the subjects, preflight, gate in the final's mode, approvals
   and pinned files. Run one complete final alone on nano. Write the
   results in this document.

## Results

Outcome: accepted. The complete final of the signed commit passed all
123 checks. Of the 1,887 library functions that the stage `cross` lists,
1,859 now run on the engine by their path, in place of 1,439.

### Review

Fable (seq 61439 and 61449) and Gemini (seq 61417 and 61443) accepted
the plan and the candidate c0a52b7f together. It was signed as b3ac92fd
on plan bdbbbc01, with the same trees. Before that, Fable's early
reading found that a text and bytes of the same content had different
hashes on the engine and equal ones on the legacy VM. The two now share
one hash, and a test covers it.

### The controls

- Controls 1 and 2, on the final candidate: all 5,553 programs run on
  the engine, with native code off and on. 55 differ on the temporary
  and nine on the small budget. The pilot in the plan gave the same two
  numbers. 57 answers for keys of unlike types are checked by name.
- Control 3: the 1,326 programs by path and the 490 probes agree, and so
  do 96 typed terminals. 622 programs over the names: 324 agree and 298
  differ only by the leading `::` of the legacy VM. The engine prints
  none.
- Control 3, random programs: 4,096 new seeds in each mode, about 12,010
  comparisons. Seven differ. Three name the receiver before the count in
  `nth_back`, one appends a text to itself, two concern a temporary in a
  register and one is the print order of a set. One more program ends
  the legacy VM with a panic in `clamp` on NaN, where the engine reports
  an error with its place. The driver marks the run as failed because of
  that panic.
- Control 4: of the 625 pairs of keys, 597 agree in each of six
  processes. The other 28 vary from process to process on the legacy VM
  only. Of 46 programs that change or move a key after insertion, 27
  agree and one varies on the legacy VM. 18 differ, all after the table
  has grown.
- A moved or changed key stays in the table. `len` counts it, and the
  table can still grow.
- Control 5: `cross` made 221,706 comparisons with no unexpected
  difference. 504 have a wording that the stage allows: 378 the budget
  error, 124 the argument count of a closure and two the type of a map
  key. The engine refuses 2,763 further programs, which stay on the
  legacy VM: 2,754 call one of the 28 functions that are still missing,
  and nine give `Vec::extend` an iterator in the place of its vector.
- Control 6: the 19 frozen contracts pass on the candidate. On main 6 of
  them fail, because their expectations are out of date. They are
  repaired here.
- Control 7: `42` takes 31,479,862 instructions in place of 31,625,566
  on main, which is 0.46% fewer. The REPL takes 0.53 to 0.56% fewer.
  Both are counted on the exported binaries. The worst program of the
  gate takes 0.31% more. Of the 48 rows of loops the worst takes 0.41%
  more. `rev()` over a list takes 5.5% fewer with native code off and
  6.6% fewer with it on, over a range 10.0% fewer, and `rev().rev()` as
  many as before.
- Earlier records: 687,095 programs in each mode. 163 change only by the
  `::` in the name of an object. None is newly refused. 825 run now that
  did not. Of these, 690 differ only by a type prefix, 20 only by the
  wording of the budget error, and one prints a hash of the process. 80
  give the same error. 34 need an argument and agree when they get one.
- Adapter builds, on the signed commit: with Polars and with Candle,
  each of the 5,553 programs of Control 1 runs on the engine and answers
  as on the plain build. Up to 37 of them print an order or a hash that
  varies from process to process on both. For each adapter 13,990
  programs that hold a value of the adapter give the same result as on
  main. All of those with Candle, and most with Polars, stay on the
  legacy VM, as on main.

### Departures

- The hand-off did not say that the controls had not run on the builds
  with Polars and Candle, which step 6 names. They ran after the signing
  and before the final.
- One stack frame of the unoptimized build is larger than on main:
  `call_associated_original` has 6,720 bytes in place of 6,704. Against
  the table of ADR 0507 two are smaller: `call_associated` 7,216 in
  place of 7,312, and `call_missing_method` 1,568 in place of 1,696. The
  deepest nesting that the release build accepts is the same as on main
  in the eight forms tried, between 124 and 127 levels.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record the counts lie between -0.15% and +0.31%. Every cumulative row is
at least 0.92% below its anchor.

FINAL-v1 on the signed b3ac92fd is the one complete final. It passed all
123 checks in 4,485.7 s (RESULT 86199790). It started with 198.2 GB free
by its own record and ended with 139.2 GB. The lowest was 128.1 GB, read
every 5 s; the start less the peak of the build, 72.0 GB, is 126.2 GB.

The gate of the final (RESULT 90557f08) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 0cc168e8). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
