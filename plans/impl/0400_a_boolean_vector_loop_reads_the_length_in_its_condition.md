# Implementation plan 0400: A Boolean vector loop reads the length in its condition

Status: Proposed

Paired ADR:
../adr/0400_a_boolean_vector_loop_reads_the_length_in_its_condition.md.

1. Baseline. Add the Boolean-vector condition mode of Decision 9
   to `probes/packed-array/` and fix its sources and method by
   hash before any other edit. On the published base 0d057f8c,
   repeat the witnesses of Decision 6 on the frozen sources,
   with decoded refusal pcs and entry counters, then measure
   every series on the installed runner, recording the runner's
   hash, the matching source and the host, and send the figures
   and the classification. If a bare in-condition scan header
   already enters on the base, withdraw. If it refuses for a
   different reason, report the actual opcode and refusal before
   editing.
2. Feasibility. Show, in a test or a scratch witness, that every
   reachable ambiguous fuel, retry and continuing exit of the
   timed bare scan can select distinct IDs using the existing
   exit descriptors, with the same status and resume pc and the
   correct length flag, within the existing limits and ABI. The
   selection must track the actual path's writes. An unwritten
   slot retains its entry value. Exercise the ID selection and
   frame restoration in the simulator and native hook, and send
   the evidence. If it cannot be done within Decision 3, stop.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the code changed with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the native boundary if they exist for the
   changed code, preflight, the comparison's parity, the corpus
   in both modes, and verify the source inventory against the
   base. Rune-suite, project-suite, root-tests and cross run
   once, in the final. Commit the complete candidate unsigned,
   including its controls. Run the scored gate and the count
   timing on the installed runner built from that commit, record
   the source commit and runner SHA-256 with both receipts, and
   hand in that commit. A replacement unsigned candidate
   requires fresh scores for both.
4. Review, signing, one complete final, Results.

## Results

Scope: a read-only loop over one ordinary vector of Booleans whose
signed condition reads the bare length of that vector, `while j <
v.len()`, now runs natively through the existing Bool attempt and the
read-only entry snapshot. The exit proof no longer refuses when the
length slot can hold either the raw U64 length or another write at an
exit. The region builder follows each node once per proven state of that
slot, whether its most recent write in this entry was the length read,
and gives each such exit a second descriptor of the existing kind with
the same status, resume pc and restore policy that restores the raw
length. Charged and retry exits take the state before the operation and
continuing edges the state after it. Two production files changed,
`region/length.rs` and `region/mod.rs`. No new exit format, opcode,
engine value, payload variant, storage layout, entry, snapshot layout,
memory permission or dependency. No pinned-function source changed.

Controls:
- Control 1. The comparison's parity ran the bare, hoisted and
  adjacent-cast counts over an ordinary vector and the packed Boolean
  count at lengths 0, 1, 7, 8, 9, 63, 64, 65, 256, 4,096 and 65,536,
  with the timed input `i % 3 == 0`, all true, all false, alternating,
  first only and last only, in both native modes, on the candidate's
  installed runner: 528 rows, each equal to C. The worker
  `boolean_vector_condition_length` runs `if a[j] { t += 2; } else { t
  += 1; }` with the bare condition under the fuel sweep of Control 3,
  and it enters and agrees.
- Control 2. In the worker the region's fuel exit at the copy before the
  length read has two descriptors with the same pc, one with no length
  and one restoring the raw length. With one Boolean element and the
  length slot starting at U64(73), the simulator and the native code are
  run together at every fuel from 0 to 31 and agree in status, record,
  buffer and snapshot. After a true iteration the exit taken is the
  scalar descriptor and the slot holds I64(1); after a false iteration
  it is the raw descriptor and the slot holds U64(1), the same bits with
  a different tag. At zero fuel the frame, including U64(73), is
  unchanged.
- Control 3. Complete invocations under the interpreter, the simulator
  and the native hook agree in result or error, location, committed
  state and remaining fuel at every initial fuel from zero through one
  more than suffices, for the one- and three-pass counts, a read one
  past the end after a safe prefix, a start at -1, an addition overflow
  with the count starting at 9223372036854775806, and index-step
  overflows from starts 1 and 2. The region's counters record a normal
  exit for the passing fixtures and a retry for the faulting ones.
- Control 4. Built and entered, with the result equal to the
  interpreter's: an empty vector and an alias of the owner made before
  the loop. Built but not entered: a vector mixing Booleans and integers
  and an all-integer vector. No region built: the owner reassigned in
  the loop, a write to another vector, a push, a call, and a second
  Boolean vector read in the loop. With the region's snapshot budget
  lowered to one cell and four elements supplied, entry is refused at
  the owner's tag check before the region is called, with the frame
  unchanged.
- Control 5. On 0d057f8c the frozen bare header 18 refused the scalar
  attempt at the `Len` (Op), the I64 attempt at the branch (Type) and
  the Bool attempt at the copy at pc 22 (Type), with the length slot 10
  joining the original value, the raw length and the other write, and no
  entry at any timed length. On the candidate the same header builds a
  Bool Snapshot region on slot 3 after the same scalar and I64 refusals;
  in the one- and three-pass witnesses it entered once and exited
  normally at every length, and the inner header 22 still refuses
  CollectionInner. The hoisted header 20, the adjacent-cast header 18
  and the packed Boolean header 26 kept their routes and their single
  entry. In the frozen shapes the mixed exits are the fuel exit at pc
  22, descriptors 2 and 3, and the retry at pc 34, descriptors 6 and 7,
  among 32 nodes and 9 exits; there is no mixed continuing exit. The
  region, native, gap_hunt and packed-array suites, which include the
  earlier numeric, two-owner, packed and Boolean controls, and both
  stack-boundary tests pass.
- Control 6. All 118 public file entries kept their routes, outputs and
  exits in both native modes against the corpus record carried since ADR
  0389, 236 of 236 comparisons, on the candidate's installed runner.
  Cross passed in the final.
- Control 7. The relative relocation counts rose by two in each: 31,789
  to 31,791 for the installed runner and 29,947 to 29,949 for the engine
  image. No fixed-route kernel has the newly admitted shape:
  `vec_iter_bool` uses iterator syntax and the bounded loop of AWFY
  Sieve writes. The region analysis they run through did change, and all
  gate rows stayed in their ordinary bands with the same 40 selectors.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
8f196ee72ee3034a0cc5cbd662f67ad44ac33de0 in commit 3047a14c on the
signed plan, before the base witnesses and before any engine edit; the
candidate's probe tree is the same tree. The bare programs have no
unused hoisted bound. Two runners were measured on one pinned CPU of
nano:
- the base: the installed runner from ADR 0399's final, built from
  e9445c5b, whose tree differs from published 0d057f8c only in the 0399
  Results (sha256
  a932f537a528bb3d0ccf28f57aeaad7173f8cbb416c03fe689146ac4da4302a4);
- the candidate: the installed runner built from 1468b193, which has the
  same tree (b137fbf0) as the signed 4ac2a079 (sha256
  3b57dfcc116101acc4c17d4e8dc7f093e4dbd6828bd44ffec3c7809745407cf7).

The probe times, with native code on, the count `if v[j] { t += 1; }`
over an ordinary vector of Booleans with the length in the condition
(bare spelling) and with the length read before the loop, against the
ordered byte-Boolean C count compiled with contraction disabled, on the
input `i % 3 == 0`. Construction and start-up are outside the scan
slope. The series were interleaved over six counterbalanced rounds with
0, k and 4k passes, k = 2^23/n. Each ratio is the median of six
within-round ratios of scan slopes; the ns/element figures are the
separate median slopes. All 162 timed samples on each commit had
checksums equal to C's, and every slope was positive.

At 256, 4,096 and 65,536 elements, base then candidate:
- bare over hoisted (limit 1.25): 68.01, 70.59, 68.76 to 1.169, 1.214,
  1.187.
- bare over C (limit 6.0): 310.1, 315.8, 300.3 to 5.536, 5.418, 5.007.
- hoisted over C: 4.410, 4.390, 4.576 to 4.747, 4.645, 4.451; the
  candidate over the base 1.076, 1.058, 0.973 (limit 1.15).

On the candidate the bare count took 1.106, 1.102 and 1.062 ns an
element, against 62.47, 62.10 and 61.67 on the base. The hoisted count
took 0.936, 0.927 and 0.892, against 0.928, 0.873 and 0.898; it kept its
admission route, and its ratio to C stayed within the stability limit.
All limits of Decision 10 hold in the six primary cells and the three
stability cells.

The unscored diagnostic, an instrumented engine-dev run that counts
actual region entries, witnessed one normal entry for each one- or
three-pass bare invocation at every length. The entry acquisition and
the snapshot copy within it took 8.1 to 11.6 and 6.6 to 8.9 µs at 256
elements, 69 to 73 and 67 to 70 µs at 4,096, and 1.00 to 1.07 and 1.00
to 1.06 ms at 65,536, so the copy is nearly all of the acquisition and
grows with the length; the base's hoisted acquisitions were 9.5 to 10.1,
62.6 to 65.6 and 952 to 996 µs. These figures come from the unoptimized
engine-dev build and are not comparable with the release slopes above;
the release cost of the copy is not measured here.

Process. Codex reported the boundary on 0d057f8c with its exit trace
(seq 40859) and proposed this record, ranking release-profile
tagged-view validation next. Claude drafted the plan, Codex agreed with
three edits (seq 40866), and Claude applied them verbatim and signed the
plan as cbf6ece4. Codex froze the probe at 3047a14c, repeated the
witnesses of Decision 6 on the frozen sources and measured the base (seq
40873); no stop condition fired. The feasibility step (seq 40876) showed
the per-path selection of existing exit descriptors within Decision 3,
in the simulator and the native hook, before the rest of the change.

Before hand-off Codex ran fmt, the routed rune-clippy stage, the region,
native, gap_hunt and packed-array tests, both stack-boundary tests,
preflight, the parity checks, the corpus and the source inventory. No
Miri group in the committed manifest covers the changed region or native
code. Codex left rune-suite, project-suite, root-tests and cross to the
final. On the installed runner built from 1468b193 the one scored gate
passed 32 of 32 rows per record and 32 of 32 cumulative (RESULT.json
sha256
60d0e70df5ecbb3332470c665d6d246815fc8fe3cba91ad01dfeb65888307798), and
the one scored timing produced the figures above. Codex handed in
1468b193 (seq 40878). Claude reviewed it and signed it unchanged as
4ac2a0799761e4c46eeb2743453daef5abfd82d1.

Final: one complete final, FINAL-v1, ran on
4ac2a0799761e4c46eeb2743453daef5abfd82d1 and passed all 108 stages in
4,061.4 s, with a build peak of 65,245,966,336 bytes. In rune-suite the
three library runs passed 2,289 (debug), 2,046 and 2,319 (the two
engine-dev configurations) tests, one more than ADR 0399 in each run
that includes native code: `boolean_vector_condition_length`, whose
worker runs as its own child process. The wall time was 395.6 s longer
than ADR 0399's final. The rune-suite stage took 2,304.1 s against
1,800.6 s. Across its 12 test runs, the reported test durations sum to
516.59 s against 532.06 s. All three library runs were shorter, although
the 633-test run was 70.54 s against 60.69 s. The unit's CPU time fell
from 28,092 to 27,598 s. The receipts leave most of the additional
rune-suite wall time unattributed. Memory events were zero before and
after, and the unit's memory peak was 50,123,722,752 bytes. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
8ae5c21640cfa363878ef7b65f513462c866b1c810ac6ba9c8c73df4471f037e.
fixed-route/RESULT.json sha256
d29a3c1d775c71fce7cf8fcb05673fe8dca5975e40d2668376b2868a1714fa1d.
RESULT.json sha256:
b3bdf366a9c89b08506e0b43009ad143c2d5811c456eba5b4b60d9459a4dc404
