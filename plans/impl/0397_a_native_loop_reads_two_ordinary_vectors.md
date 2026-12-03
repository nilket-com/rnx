# Implementation plan 0397: A native loop reads two ordinary vectors

Status: Proposed

Paired ADR:
../adr/0397_a_native_loop_reads_two_ordinary_vectors.md.

1. Baseline. Add the two-vector dot mode of Decision 9 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base 7fbfc4fc, repeat
   the witnesses of Decision 6 on the frozen sources, then
   measure every series, recording the runner's hash, the
   matching source and the host, and send the figures and the
   classification. If a timed ordinary-vector header already
   enters, withdraw. If one declines for a different reason,
   report the actual opcode and refusal before editing.
2. Two vectors read in place and the controls. Before hand-off
   run fmt, rune-clippy, the library tests of the code changed
   with the native and simulator tests, the gap_hunt lowering
   tests and both stack-boundary tests if lowering changed, the
   Miri subsets that cover the native boundary if they exist for
   the changed code, preflight, the comparison's parity, the
   corpus in both modes, and verify the source inventory against
   the base. Rune-suite, project-suite, root-tests and cross run
   once, in the final. Commit the complete candidate unsigned,
   including its controls. Run the scored gate and the dot
   timing on the installed runner built from that commit, record
   the source commit and runner SHA-256 with both receipts, and
   hand in that commit. A replacement unsigned candidate
   requires fresh scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: a read-only loop over two ordinary vectors held in two receiver
slots, with elements of one numeric kind, I64 with I64 or F64 with F64,
now runs natively and reads both vectors in place. In the existing
collection attempts, a second Get from a different receiver slot forms a
pair of tagged-vector operands instead of refusing with CollectionSlot.
The pair is refused if the loop writes to a collection, pushes or makes
a call, if either read is not a plain Get, or if `invalid_use` in the
new `region/pair.rs` finds an overwrite, release, capture or third owner
anywhere in the natural loop. Boolean pairs are refused. The storage
kind, Snapshot, Packed or Tagged, is an explicit field of the collection
and selects the stride shift in lowering, the audit permission and the
entry. The new `heap/native_tagged.rs` adds `Store::tagged_view`, which,
under the store borrow, checks the handle generation, a live vector
payload with no outstanding reader, and that every element carries the
requested tag. It takes the numeric field's offset from the address of
the matched field relative to its value, requires the same offset for
every element, eight-byte alignment, offset plus eight within the stride
and the stride a power of two, and derives the address passed to
generated code from the whole slice's pointer plus that offset. The
renamed boundary entry `enter_pair` (`call_pair`, `PairEntry`) holds
both views through the synchronous call and drops them before scalar
commit; a tagged view is refused by the packed entry and a packed slice
by the tagged one. For the length in the condition (ADR 0396), the
condition proof accepts a second owner only on this route. At an inner
fuel exit the length temporary may hold a previous U64 or Unit after
release; only the two-tagged-vector proof distinguishes these through
the existing dynamic Unit bit, and other ambiguous overwrites still
refuse. During entry no element copy, retain, allocation or store
mutation is made, and `scratch_bytes` is 0 on this route;
`size_of::<Value>()` is 16. No new opcode, engine value, payload
variant, dependency or exit ABI. The only new IR permission is the
read-only tagged-vector field load. No pinned-function source changed.

Controls:
- Control 1. The comparison's parity check ran the hoisted, condition
  and adjacent-cast spellings and the packed dot, for each kind, at
  lengths 1, 7, 8, 9, 64 and 65 and at the timed lengths, in both native
  modes, on the base and on the candidate's installed runner. Every
  result equaled the interpreter's and C's, float results as decoded
  bits.
- Control 2. The worker `two_vectors_read_in_place` runs, for each kind
  and each spelling, a dot that reads the right vector first with the
  bound taken from the left. On these output-free fixtures the
  interpreter, simulator and production native entry agree on result or
  error, error location and remaining fuel across the full fuel sweep.
  With the length in the condition the worker repeats this inside a
  three-pass outer loop, where the inner fuel exit sees the length
  temporary left by an earlier pass. For each fault case the region
  entered at its header and returned a retry at the failing indexed
  read, multiplication or addition. The same comparison covers: a right
  vector shorter than the left after a safe prefix; a loop bounded by
  `b.len()` with a shorter left vector; a start at -1; i64 overflow in
  the multiplication; and i64 overflow in the addition. The empty right
  vector declines entry and agrees with the interpreter (Control 4).
  Float inputs of -0.0, 0.0, both infinities, NaN and 1.0000000000000002
  agree with signed zeros exact and NaN by class. Separately, a scratch
  dispatcher trace compared 500 simulated and native invocation traces
  with the matching interpreter runs, 5,196 frame, pc and fuel
  comparisons including heap slots and generations and all scalar tags.
- Control 3. For the frozen ordinary-vector scan shapes and the guard
  cases that build a tagged region, the lowered region has two
  independently clamped element loads at the tagged stride, one per
  operand, and `scratch_bytes` is 0. For each kind and each timed
  spelling a native entry and a normal exit at the containing pass
  header were witnessed apart from the timings: hoisted at header 36
  (f64) and 29 (i64), condition and adjacent cast at 34 and 27. The
  nested scan headers still decline CollectionInner.
  `tag_validation_requires_a_live_unleased_vector_of_the_requested_kind`
  checks that a view needs a live vector of the requested kind with no
  iterator lease and a current generation, and that tagged and packed
  operands each refuse the other storage. Before and after optimization,
  the audit tests run over both storages and reject a crossed operand
  length, a wrong stride, an unchecked address and a store through
  either operand; the packed and tagged permissions are distinct.
- Control 4. In the worker's guard cases, the result equals the
  interpreter's at every initial fuel. A region is built and entered for
  the same vector in both slots, for a right vector longer than the
  left, for an additional alias with reads at different indices (`a[j] *
  b[1 - j]`), and for a push through an alias before the loop. A region
  is built but not entered for a mixed tag in the left vector, a mixed
  tag in the right vector both inside and beyond the prefix the loop
  reads, I64 with F64 elements, both vectors empty and either one empty.
  No two-vector region is built for a write through an alias in the
  loop, a push through an alias in the loop, a call passing the right
  owner (`sink(b)`), either owner reassigned in the loop, or a third
  vector read. `a[j] * a[j]` over one vector builds no two-vector region
  and keeps its single-vector route, which enters.
- Control 5. `length_in_condition`, `native_float_vector_regions`,
  `checked_integer_negation`,
  `negated_vector_hint_follows_only_bounded_straight_line_definitions`,
  `one_packed_operand`, `two_packed_operands`,
  `packed_operands_have_independent_read_permissions`,
  `owner_overwrite_and_release` and `packed_scalar_operations` pass,
  covering the single-vector scans of ADRs 0385, 0392, 0394, 0395 and
  0396 and the packed scans of ADRs 0391 to 0393 and 0396. On the base,
  the hoisted containing headers refused the scalar attempt at the first
  Get (f64 header 36 at pc 42, i64 header 29 at pc 35) and the I64
  attempt with CollectionSlot at the second Get (pc 43, pc 36); the
  condition and adjacent-cast headers ran only the scalar attempt and
  refused at `Len` (f64 header 34 at pc 39, i64 header 27 at pc 32). On
  the candidate the i64 headers accept I64 after the same scalar
  refusal. The f64 headers refuse I64 and Bool at the float
  accumulation, with positive float evidence (pc 47 hoisted, 48
  condition, 49 cast), and accept F64. The packed headers 47 and 40 made
  the same attempts on both commits, a scalar refusal at `ARRAY_INDEX`
  followed by packed success. Codex observed no other admission change.
- Control 6. All 118 public file entries kept their routes, outputs and
  exits in both native modes against the corpus record carried since ADR
  0389, 236 of 236 comparisons, on the candidate's installed runner.
  Cross passed in the final.
- Control 7. The relative relocation counts of the installed runner,
  31,785, and of the engine image, 29,943, are unchanged from the base.
  No fixed-route kernel has a read-only loop indexing two distinct
  ordinary vectors: Sieve and Permute mutate one object, shared_rows
  mutates rows, vec_iter reads through iterators and the rest is scalar
  or recursive work. The native analysis and the shared region dispatch
  and validation they run through did change, and all gate rows stayed
  in their ordinary bands. The 40-item source inventory was unchanged.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
d8bf7020de24eb0438d10f9ed004a358d3193ba1 in probe commit 016ec466 before
the base witnesses and before any engine edit; the candidate's probe
tree is the same tree. Two runners were measured on one pinned CPU of
nano:
- the base: the installed runner from ADR 0396's final, built from
  d0d1fd16, whose tree differs from published 7fbfc4fc only in the 0396
  Results (sha256
  8dddb4d9be912d3e32daf54f6e3216b7c13d5f4bb02d74be8ed16dfeba5deff3);
- the candidate: the installed runner built from ab636c08, whose tree
  ea31fe76 signs unchanged (sha256
  ed1cc02350bffef14cde3ac8c4e0c600c0fb3162cb50fd4d1c63bf6c8dc37ec2).

Each kind times the dot product over two ordinary vectors with the
length before the loop (hoisted) and in the condition, the dot over two
packed arrays with the length before the loop, and the ordered C dot,
which multiplies and adds separately with no fused multiply-add. Integer
inputs are bounded so that no checked operation overflows. The
adjacent-cast spelling was checked for parity and entry but not timed.
Construction and start-up are outside the scan slope. The four series
were interleaved over six counterbalanced rounds. Each ratio is the
median of six within-round ratios of scan slopes; the ns/element figures
are the separate median slopes. Every slope was positive and every timed
result equaled C's.

Vector over packed, hoisted then condition, at 256, 4,096 and 65,536
elements (limit 1.50 on the candidate):
- f64, base: 37.92, 38.28, 37.92; 61.40, 62.80, 62.71.
- f64, candidate: 1.060, 1.090, 1.083; 1.143, 1.145, 1.157.
- i64, base: 24.38, 26.45, 25.69; 47.11, 48.04, 46.40.
- i64, candidate: 1.063, 0.995, 1.105; 1.135, 1.103, 1.190.

Vector over C, hoisted then condition (limits 5.0 for f64 and 9.0 for
i64 on the candidate):
- f64, base: 111.94, 115.46, 109.27; 188.97, 190.55, 183.22.
- f64, candidate: 3.448, 3.494, 3.223; 3.739, 3.774, 3.489.
- i64, base: 162.68, 139.69, 136.02; 308.14, 260.25, 250.16.
- i64, candidate: 7.423, 5.227, 5.552; 7.846, 5.649, 6.039.

Packed over C, base then candidate, and the candidate over the base
(limit 1.15):
- f64: 3.056, 2.991, 2.931 to 3.216, 3.198, 3.073; 1.052, 1.069, 1.048.
- i64: 6.668, 5.447, 5.182 to 6.642, 5.222, 5.075; 0.996, 0.959, 0.979.

On the candidate the f64 vector dot took 1.39, 1.36 and 1.37 ns an
element hoisted and 1.50, 1.46 and 1.49 in the condition, against 1.30,
1.27 and 1.29 for the packed dot and C's 0.41, 0.39 and 0.42; on the
base the vector dot took 47.9, 47.4 and 45.1 ns hoisted and 79.1, 79.4
and 75.0 in the condition. The i64 vector dot took 1.63, 1.57 and 1.65
ns hoisted and 1.77, 1.72 and 1.80 in the condition, against 1.54, 1.56
and 1.49 packed and C's 0.23, 0.30 and 0.29; on the base it took 36.1,
37.1 and 36.4 ns hoisted and 68.1, 67.6 and 66.3 in the condition. All
limits of Decision 10 hold in the twelve primary cells and the six
packed cells.

Entry cost, unscored. On the base no ordinary two-vector region enters,
so there is no base entry cost. On the candidate, an instrumented
engine-dev build timed, separately from the scored runs, each
synchronous entry from its start through scalar unboxing and the
validation of both views, excluding native execution, on two successive
calls of the same compiled header over the same two vectors, each call
doing three scans. One entry per call was counted. The first and
subsequent entries took 11.7 and 8.7 µs at 256 elements, 119 and 121 µs
at 4,096, and 1.77 and 1.82 ms at 65,536 for the hoisted i64 dot, and
nearly all of each was view validation, which checks every element's
tag. The other three series were similar, from 8.1 µs to 2.09 ms. The
cost grows with the length, about 14 ns for each element validated.
These are engine-dev figures and are not comparable with the
release-profile scan slopes above.

Process. Claude chose two ordinary vectors from the queue and Codex
reported the boundary (seq 40540). Claude drafted the plan, Codex agreed
with edits (seq 40547), and Claude applied them verbatim before signing
as 179ac172. Codex froze the probe at 016ec466, recorded the witnesses
of Decision 6 on all 96 frozen source, length and pass combinations, and
measured the base (seq 40554).

Before hand-off Codex ran fmt, rune-clippy, the region tests (135), the
native tests (121), the gap_hunt lowering tests (144), both
stack-boundary tests, preflight with the candidate's contents on the
signed plan, the parity checks, the corpus and the source inventory. No
Miri group in the committed manifest covers the changed native modules.
Codex left rune-suite, project-suite, root-tests and cross to the final.
On the installed runner built from ab636c08 the one scored gate passed
32 of 32 rows per record and 32 of 32 cumulative, with the source
condition met, and the one scored timing produced the figures above.
Codex handed in ab636c08 (seq 40561). Claude reviewed it and signed it
unchanged as ea31fe7620b56be6ffb5875144a4159ad95ecb35.

Final: one complete final, FINAL-v1, ran on
ea31fe7620b56be6ffb5875144a4159ad95ecb35 and passed all 108 stages in
3,705.0 s, with a build peak of 64,560,586,752 bytes. In rune-suite the
three library runs passed 2,285 (debug), 2,046 and 2,315 (the two
engine-dev configurations) tests. Among them were
`two_vectors_read_in_place`,
`tag_validation_requires_a_live_unleased_vector_of_the_requested_kind`,
`length_in_condition`, `native_float_vector_regions`,
`checked_integer_negation`,
`negated_vector_hint_follows_only_bounded_straight_line_definitions`,
`packed_scalar_operations`, `one_packed_operand`, `two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
15a47366352722238c2270935c904d412acc0d3c09dab18673f4fb327a12cffc.
fixed-route/RESULT.json sha256
9c3c0a7f9af1933d9890767bfac2a79205e5271da488d94324be2174808fb727.
RESULT.json sha256:
1d3f9fa90b35c550772038c59918b6c781e2d26f2fa8ecaa1460b5948db31225
