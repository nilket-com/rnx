# Implementation plan 0396: A native loop reads the length in its condition

Status: Proposed

Paired ADR:
../adr/0396_a_native_loop_reads_the_length_in_its_condition.md.

1. Baseline. Add the matched pairs of Decision 7 to
   `probes/packed-array/` and fix their sources and method by
   hash before any other edit. On the published base a1e32809,
   repeat the witnesses of Decision 4 on the frozen sources,
   then measure both spellings of every row, recording the
   runner's hash, the matching source and the host, and send the
   figures and the classification. If a timed in-condition
   header already enters, withdraw. If one declines for a
   different reason, report the actual opcode and refusal before
   editing.
2. Length in the condition and the controls. Before hand-off run
   fmt, rune-clippy, the library tests of the code changed with
   the native and simulator tests, the gap_hunt lowering tests
   and both stack-boundary tests if lowering changed, preflight,
   the comparison's parity, the corpus in both modes, and verify
   the source inventory against the base. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the matched-pair timing on
   the installed runner built from that commit, record the
   source commit and runner SHA-256 with both receipts, and hand
   in that commit. A replacement unsigned candidate requires
   fresh scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: a loop whose condition compares a signed index with the length of
the single owner of its indexed reads, `j < a.len()` or `j < (a.len() as
i64)`, now gets the existing collection attempts. When the scalar
attempt refuses at `Len` (ordinary vector) or at a one-argument
`ARRAY_LEN` call (packed array), the new `condition_length` in
`region/length.rs` checks the shape. The length read is followed,
through straight fall-through edges inside the loop, by a signed
less-than, optionally preceded by a cast to I64 and, after that cast, an
optional release of the raw length whose right operand is the bound,
releases, and the branch on that comparison. The sequence starts at a
back-edge target, optionally after straight-line copies. Every other
instruction of the loop must avoid Get from another owner, Set, Push,
Call and IterNext, and there must be an indexed read of that owner. For
the packed owner `ARRAY_INDEX` counts as that read and every other call
refuses. A match tries the packed specialization for a packed owner. For
an ordinary vector it starts the existing I64, Bool and F64 order with
the length's receiver. In those attempts the length read becomes the
region node `Length` and the cast becomes a copy. The existing owner
checks reject a write to the receiver slot. Lowering defines the node
from the logical length the entry check already passes, and the
simulator from the same length. A flow over the loop tracks whether the
length's slot holds the raw length at each point. While the slot may
still contain the raw length, its only admitted read is the consuming
cast or comparison. A later write can reuse the slot. If an exit cannot
distinguish a written length from another written value, analysis
declines the region. Otherwise the exit identifies any raw length to
restore, and commit writes U64 only when the region actually wrote that
slot. It shares the analysis step limit. The commit accepts such an exit
only for a read-only, non-iterator collection. No general unsigned
region type was added, and the fuel and exit contract is unchanged. The
rest of the candidate is tests and the comparison's matched pairs. No
new opcode, engine value, payload variant, dependency, audit permission
or entry. No pinned-function source changed.

Controls:
- Control 1. For each of the four rows, the parity check ran the
  condition, adjacent-cast and hoisted spellings at lengths 1, 7, 8, 9,
  64 and 65 and at the timed lengths, in both native modes, on the base
  and on the candidate's installed runner. Every result equaled the
  interpreter's and C's, float results as decoded bits and integer
  results as signed integer bits. Every timed result equaled C's.
- Control 2. The new worker `length_in_condition` runs an ordinary
  vector and a packed integer array, each with the bare and the
  adjacent-cast bound. The cases are a normal scan, a read of `a[j +
  1]`, which faults one past the end after a safe prefix, and a start at
  -1, which enters the body and faults at the read. For each, complete
  invocations under the interpreter, the simulator and the native hook
  agree in result or error, location, output and remaining fuel at every
  initial fuel from zero through one more than suffices. The region's
  counters record the normal exit or the fault exit. A second fixture
  returns the length temporary after an ordinary scan; the interpreter
  returns `U64(2)` and the native run returns the same after a normal
  exit.
- Control 3. Each worker fixture's region lowers with one element load.
  For each built region containing the new Length node on the frozen
  condition and cast inputs, the candidate trace checked that the
  lowered IR had one element load. The Length lowering itself uses the
  entry length argument directly. At length 256 with three passes, for
  each primary row the trace witnessed one native entry and one normal
  exit at the containing pass header: on both commits for the hoisted
  spelling, and on the candidate for the bare and adjacent-cast
  spellings. The pass headers that entered were 21 for the f64 vector,
  18 for the i64 vector and 27 for the packed arrays; the hoisted
  spellings entered at 23, 20 and 30. The vectors' inner scan headers
  (25 and 22 in condition form) decline CollectionInner. The packed
  inner header 31 builds and does not enter, as the hoisted packed inner
  header 34 also did on the base.
- Control 4. In the worker's guard cases, the result equals the
  interpreter's. A region is built and entered for a push through an
  alias before the loop, and for an empty vector, which runs zero
  iterations. A region is built but not entered for a vector mixing
  integers and floats and for a Boolean receiver. No region is built for
  a push in the loop, directly or through an alias, a Set in the loop,
  the receiver reassigned in the loop, the receiver passed to a function
  in the loop, the length of one vector with reads from another, and a
  packed array of Booleans. A `pop` or `clear` in the loop, directly or
  through an alias, is refused by the new engine's compiler as an
  unsupported method before region analysis.
- Control 5. `native_float_vector_regions`, `checked_integer_negation`,
  `negated_vector_hint_follows_only_bounded_straight_line_definitions`,
  `one_packed_operand`, `two_packed_operands`,
  `packed_operands_have_independent_read_permissions`,
  `owner_overwrite_and_release` and `packed_scalar_operations` pass. So
  do the 0385 literal-bound vector sum and the previously admitted
  hoisted scans, including the 0392 vector sum, the packed scans of ADRs
  0391 to 0393 and the negated scans of ADRs 0394 and 0395. On the base,
  each timed condition header in both spellings ran only the scalar
  attempt and refused at the length read: `Len` at pc 26 (f64 vector,
  headers 21 and 25), `Len` at pc 23 (i64 vector, headers 18 and 22),
  and `ARRAY_LEN` at pc 32 (both packed rows, headers 27 and 31). On the
  candidate the f64 vector pass header refuses the scalar attempt at pc
  26, then I64 and Bool at the float addition (pc 31 bare, pc 32 cast),
  and accepts F64. The i64 vector pass header accepts I64 after the
  scalar refusal at pc 23. Both packed headers accept the packed F64
  specialization after the scalar refusal at pc 32. The hoisted
  spellings made the same attempts in the same order on both commits.
  Codex observed no other admission change.
- Control 6. All 118 public file entries kept their routes, outputs and
  exits in both native modes against the corpus record carried since ADR
  0389, 236 of 236 comparisons, on the candidate's installed runner.
  Cross passed in the final.
- Control 7. The relative relocation count of the installed runner went
  from 31,775 on the base to 31,785 on the candidate, and of the engine
  image from 29,933 to 29,943. None of the fixed-route kernels has a
  loop condition that reads a length; shared_rows reads lengths only
  after its loop. The analysis and the exit handling they run through
  did change, and all gate rows stayed in their ordinary bands. The
  40-item source inventory was unchanged.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
ba0c4e3451d31d6ca380263353b32e9b4519a1aa, the matched pairs included,
before the base witnesses and before any engine edit; the candidate's
probe tree is the same tree. Two runners were measured on one pinned CPU
of nano:
- the base: the installed runner from ADR 0395's final, built from
  acf70bcc, whose tree differs from published a1e32809 only in the 0395
  Results (sha256
  78889c99e79c01ed7e1cc4f022908e4b93f19e5c9cb97c71eef1094c6a369e14);
- the candidate: the installed runner built from 3d667b74, whose tree
  d0d1fd16 signs unchanged (sha256
  2d099fe55e4553fd9aa8d168b00f0f15e89ab87a12e92f12510851341f133735).

Each pair has one scan in two spellings that differ only in the bound,
`j < a.len()` against `let n = a.len() as i64` before the loop. The
adjacent-cast spelling was checked for parity and entry but not timed.
Construction and start-up are outside the scan slope. The two Rune
spellings and the paired ordered C sum were interleaved over six
counterbalanced rounds. Each ratio is the median of six within-round
ratios of scan slopes; the ns/element figures are the separate median
slopes. Every slope was positive.

In-condition over hoisted, base then candidate, at 256, 4,096 and 65,536
elements (limit 1.25 on the candidate):
- f64 sum, one vector: 75.84, 81.26, 76.72 to 1.1827, 1.2171, 1.2018.
- i64 sum, one vector: 61.64, 61.90, 62.18 to 1.1638, 1.1805, 1.1589.
- f64 negated sum, one packed array: 75.98, 75.86, 82.28 to 1.1179,
  1.1596, 1.1420.
- f64 sum, one packed array (control, unscored): 91.39, 93.88, 89.79 to
  1.1456, 1.2714, 1.2595.

Hoisted over C, base then candidate, and the candidate over the base
(limit 1.15):
- f64 sum, one vector: 2.200, 2.020, 2.096 to 2.186, 2.151, 2.216;
  0.994, 1.065, 1.057.
- i64 sum, one vector: 4.552, 4.344, 4.233 to 4.530, 4.272, 4.466;
  0.995, 0.983, 1.055.
- f64 negated sum, one packed array: 2.592, 2.457, 2.480 to 2.776,
  2.699, 2.342; 1.071, 1.098, 0.944.
- f64 sum, one packed array (control): 2.027, 1.925, 1.958 to 2.160,
  1.940, 2.145; 1.065, 1.008, 1.096.

In-condition over C on the base, in the same length order: 161.642,
162.158, 160.185 (f64 vector); 285.164, 271.100, 261.067 (i64 vector);
199.506, 190.826, 204.812 (packed negated); 185.647, 179.766, 176.717
(packed control). In-condition over C on the candidate: 2.580, 2.593,
2.663 (f64 vector); 5.384, 5.349, 5.184 (i64 vector); 3.070, 3.031,
2.724 (packed negated); 2.636, 2.578, 2.582 (packed control). On the
candidate the in-condition f64 vector sum took 1.035, 0.991 and 1.012 ns
an element against 0.890, 0.823 and 0.849 hoisted and C's 0.401, 0.388
and 0.381; on the base it took 64.3, 64.4 and 62.0 ns. The in-condition
i64 vector sum took 1.085, 1.064 and 1.050 ns (base 56.8, 57.0 and
55.5), and the in-condition packed negated sum 1.205, 1.179 and 1.210 ns
(base 77.4, 76.5 and 78.3). Both limits of Decision 8 hold in all nine
primary cells. The packed plain control exceeded 1.25 at 4,096 and
65,536; it is unscored by Decision 8.

Process. Claude chose the length in the loop condition from Codex's
queue (seq 40481) and Codex reported the boundary (seq 40484). Claude
drafted the plan, Codex agreed with edits to Problem 1, Decisions 2 and
8 and Controls 2, 3 and 5 (seq 40491), and Claude applied them verbatim
before signing as d6d4c348. Two source-generation attempts stopped while
reading the CPU governor, before any witness or timing. Codex corrected
the sysfs path and froze the probe at 59d7afef. Codex then recorded the
witnesses of Decision 4 and measured the base (seq 40498).

Before hand-off Codex ran fmt, rune-clippy, the region tests, the native
tests, the gap_hunt lowering tests, both stack-boundary tests, preflight
with the candidate's contents on the signed plan, the parity checks, the
corpus and the source inventory. Codex left rune-suite, project-suite,
root-tests and cross to the final. On the installed runner built from
3d667b74 the one scored gate passed 32 of 32 rows per record and 32 of
32 cumulative, with the source condition met, and the one scored timing
produced the figures above. Codex handed in 3d667b74 (seq 40505). Claude
reviewed it and signed it unchanged as
d0d1fd16897be03a9f97754a0a9b865e0032b2bf.

Final: one complete final, FINAL-v1, ran on
d0d1fd16897be03a9f97754a0a9b865e0032b2bf and passed all 108 stages in
3,696.0 s, with a build peak of 64,548,249,600 bytes. In rune-suite the
three library runs passed 2,283 (debug), 2,046 and 2,313 (the two
engine-dev configurations) tests. Among them were `length_in_condition`,
`checked_integer_negation`, `native_float_vector_regions`,
`negated_vector_hint_follows_only_bounded_straight_line_definitions`,
`packed_scalar_operations`, `one_packed_operand`, `two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
11d5e21ee2b52968e8a97fc21dd73c97b5d4a484928f33ffeb028cd04fa972e3.
fixed-route/RESULT.json sha256
349e8a6a7d8f58cafd209ffe622e29ceff04dd8638ec3f4adc638e095f169316.
RESULT.json sha256:
6fb98f2609000c24cefffd01d818b7367c1f21ebb0c2bdb50903208b081569a7
