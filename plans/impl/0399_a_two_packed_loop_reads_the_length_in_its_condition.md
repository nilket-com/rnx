# Implementation plan 0399: A two-packed loop reads the length in its condition

Status: Proposed

Paired ADR:
../adr/0399_a_two_packed_loop_reads_the_length_in_its_condition.md.

1. Baseline. Add the two-packed in-condition dot mode of
   Decision 9 to `probes/packed-array/` and fix its sources and
   method by hash before any other edit. On the published base
   5f756ac8, repeat the witnesses of Decision 6 on the frozen
   sources, with decoded refusal pcs and execution counters,
   then measure every series on the installed runner, recording
   the runner's hash, the matching source and the host, and send
   the figures and the classification. If a bare or
   adjacent-cast in-condition scan header already enters on the
   base, withdraw. If either in-condition spelling refuses for a
   different reason, report the actual opcode and refusal before
   editing. The hoisted scan is the positive control and must
   already enter at the containing pass header.
2. Two packed reads with the length in the condition, and the
   controls. Before hand-off run fmt, rune-clippy, the library
   tests of the code changed with the native and simulator
   tests, the gap_hunt lowering tests and both stack-boundary
   tests if lowering changed, the Miri subsets that cover the
   native boundary if they exist for the changed code,
   preflight, the comparison's parity, the corpus in both modes,
   and verify the source inventory against the base. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the dot timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit. A replacement unsigned candidate requires fresh
   scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: a read-only loop over two packed numeric arrays whose signed
condition reads the length of one of them, `j < a.len()` or the same
with an adjacent `as i64`, now runs natively. The condition-length proof
accepts a second projected packed read when the packed kind hint of the
length receiver is I64 or F64. Packed analysis places the length
receiver in the primary operand slot, so the length node reads that
operand's length, while the read nodes keep source order with their own
bounds checks, clamps and retry pcs. The existing packed-pair entry, its
runtime checks on both views, its argument layout, the eight-byte packed
audit permissions and the U64 length-exit proof of ADR 0396 carry the
loop with zero scratch. Two production sites changed, in
`region/length.rs` and `region/mod.rs`. No new opcode, engine value,
payload variant, storage layout, entry, memory permission or dependency.
No pinned-function source changed.

Controls:
- Control 1. The comparison's parity check ran the hoisted dot, the bare
  in-condition dot and the adjacent cast, for f64 and i64, at lengths 1,
  7, 8, 9, 64, 65, 256, 4,096 and 65,536 with three passes, in both
  native modes, on the base and on the candidate's installed runner: 108
  cases, each equal to C. The worker `two_packed_condition_length`
  admits and runs `a[j]-b[j]` and `a[j]+b[j]-a[j]` in both spellings, so
  the admission is not specific to the dot.
- Control 2. For both spellings the worker sweeps fuel from zero through
  one more than suffices on a longer second array, a second array
  shorter than the length receiver after a safe prefix, a start at -1,
  an i64 multiplication overflow and an addition starting at
  9223372036854775806. Complete invocations under the interpreter, the
  simulator and the native hook agree in result or error, location,
  committed state and remaining fuel, and the region's counters record a
  retry for the faulting cases. Its float fixture covers signed zeros,
  infinities and NaN.
- Control 3. With `[1,2]` and `[3,4,5]`, the loop bounded by `a.len()`
  reading `b[j]` first and the loop bounded by `b.len()` reading `a[j]`
  first agree with the interpreter under the fuel sweep, the second
  faulting at `a[2]`. In both, the length node's receiver is the
  collection's primary slot, the scratch requirement is zero, and the
  read nodes keep source order. For each timed kind and spelling the
  lowered IR has one element load from each operand.
- Control 4. Built and entered: the dot itself, and the same array in
  both slots. Built but not entered, with the result equal to the
  interpreter's: an empty first or second array, and an f64 second array
  with an i64 length receiver. No packed numeric-pair region was built
  and no region entered: a write to another vector, a push or a call in
  the loop, a third packed array read in the loop, the length of a
  packed array the loop does not index, a packed array with an ordinary
  vector, and a packed Boolean pair. For an entered region, an f64 array
  and an empty array supplied directly to the built entry, in each
  operand position, are refused at the tag check before native fuel is
  spent, with the frame unchanged. With the length in the condition,
  each owner overwritten or released in the loop, patched in after both
  reads, is refused at that pc with CollectionSlot, and the result
  agrees with the interpreter.
- Control 5. On 5f756ac8 the f64 headers 44 and 48 made only the scalar
  attempt and refused `ARRAY_LEN` at pc 49 (Inline, IntrinsicCall), and
  the i64 headers 37 and 41 at pc 42, in both spellings, with no entry
  at any timed length. On the candidate the same scalar refusal is
  followed by a successful packed retry: F64 with slot 4 primary and
  slot 5 second, and the i64 equivalent, with zero scratch. In the
  three-pass witnesses header 44 or 37 entered once and exited normally
  at every length; the inner header had no separate entry. The hoisted
  controls, f64 headers 47 and 51 refusing `ARRAY_INDEX` at pc 53 and
  i64 headers 40 and 44 at pc 46 before their packed success, kept their
  attempts and their single entry at the containing pass header. Across
  the 72 frozen probe variants and 72 earlier compatibility sources, the
  one-owner, two-vector and packed Boolean controls kept their routes
  and results; only the targeted in-condition headers changed.
  `two_packed_operands`, `length_in_condition`,
  `owner_overwrite_and_release`, `two_vectors_read_in_place`,
  `packed_boolean_reads_in_place`,
  `packed_operands_have_independent_read_permissions` and both
  stack-boundary tests pass.
- Control 6. All 118 public file entries kept their routes, outputs and
  exits in both native modes against the corpus record carried since ADR
  0389, 236 of 236 comparisons, on the candidate's installed runner.
  Cross passed in the final.
- Control 7. The relative relocation counts were unchanged: 31,789 for
  the installed runner and 29,947 for the engine image on both commits.
  No fixed-route kernel reads two packed arrays with the length in the
  condition; the region analysis they run through did change, and all
  gate rows stayed in their ordinary bands. The 40-item source inventory
  was unchanged.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
11fac607345fcd3d87914abcd6f988ec04c7abeb in commit 1be48289 on the
signed plan, before the base witnesses and before any engine edit; the
candidate's probe tree is the same tree. Two runners were measured on
one pinned CPU of nano:
- the base: the installed runner from ADR 0398's final, built from
  2c699cc8, whose tree differs from published 5f756ac8 only in the 0398
  Results (sha256
  053fc7dc2eef08cccc415637b1d1eaae2bb90d8dd7ed94c3175a7341b9cec7e6);
- the candidate: the installed runner built from db52b43b, which has the
  same tree (be0e866d) as the signed e9445c5b (sha256
  2a7926f122575914a8c801a74a37e7cbfa6ff65b20d08ff87180ca0820130e96).

The probe times, with native code on, the ordered dot `t += a[j] * b[j]`
over two packed arrays with the length in the condition (bare spelling)
and with the length read before the loop, against the ordered C dot
compiled with contraction disabled, on the ADR 0391 inputs. Construction
and start-up are outside the scan slope. The series were interleaved
over six counterbalanced rounds with 0, k and 4k passes, k = 2^23/n.
Each ratio is the median of six within-round ratios of scan slopes; the
ns/element figures are the separate median slopes. All 324 timed samples
on each commit had checksums equal to C's, and every slope was positive.

At 256, 4,096 and 65,536 elements, base then candidate:
- f64 in-condition over hoisted (limit 1.25): 70.69, 73.27, 74.64 to
  1.055, 1.053, 1.077.
- f64 in-condition over C (limit 5.0): 216.1, 223.4, 224.3 to 3.485,
  3.480, 3.517.
- i64 in-condition over hoisted (limit 1.25): 58.05, 57.89, 56.77 to
  1.143, 1.154, 1.149.
- i64 in-condition over C (limit 9.0): 389.0, 299.5, 292.3 to 7.730,
  6.060, 5.976.
- f64 hoisted over C: 3.070, 2.887, 3.060 to 3.277, 3.272, 3.280; the
  candidate over the base 1.067, 1.133, 1.072 (limit 1.15).
- i64 hoisted over C: 6.541, 5.126, 5.416 to 6.825, 5.372, 5.123; 1.043,
  1.048, 0.946.

On the candidate the in-condition dot took 1.377, 1.356 and 1.347 ns an
element for f64 and 1.664, 1.636 and 1.706 for i64, against 90.05, 92.12
and 90.42 and 83.20, 81.90 and 81.15 on the base. The hoisted dot took
1.278, 1.276 and 1.260 for f64 and 1.473, 1.460 and 1.546 for i64; the
hoisted dot kept its admission route, and its ratio to C stayed within
the stability limit. All limits of Decision 10 hold in the six primary
cells and the six stability cells.

Process. Codex reported the boundary (seq 40793) and recommended this
record after the scheduling record that had held number 0399 was
withdrawn unpublished. Claude drafted the plan as ADR 0400, Codex agreed
with three edits (seq 40800), and Claude applied them verbatim.
`ci/commit_subjects.py` requires the record after main, so the plan was
signed as ADR 0399, 4cce2107, as numbers 0353 and 0386 were reused
before. Codex froze the probe at 1be48289, repeated the witnesses of
Decision 6 on 5f756ac8 and measured the base (seq 40810); no stop
condition fired.

Before hand-off Codex ran fmt, the routed rune-clippy stage, the packed
array, region, native and simulator tests, the gap_hunt lowering tests,
both stack-boundary tests, preflight, the parity checks, the corpus and
the source inventory. No Miri group in the committed manifest covers the
changed native boundary. Codex left rune-suite, project-suite,
root-tests and cross to the final. On the installed runner built from
db52b43b the one scored gate passed 32 of 32 rows per record and 32 of
32 cumulative, with the source condition met (RESULT.json sha256
a794bcdf14dea2f0d35ac47ebc292f75cc7a66b3d73e6afbb6c548dc3790cad9), and
the one scored timing produced the figures above. Codex handed in
db52b43b (seq 40817). Claude reviewed it and signed it unchanged as
e9445c5b43b3151dc0118b65633580c45493f895.

Final: one complete final, FINAL-v1, ran on
e9445c5b43b3151dc0118b65633580c45493f895 and passed all 108 stages in
3,665.8 s, with a build peak of 64,571,990,016 bytes. In rune-suite the
three library runs passed 2,288 (debug), 2,046 and 2,318 (the two
engine-dev configurations) tests, one more than ADR 0398 in each run
that includes native code: `two_packed_condition_length`. Among them
were `two_packed_operands`, `length_in_condition`,
`owner_overwrite_and_release`, `two_vectors_read_in_place`,
`packed_boolean_reads_in_place`,
`packed_operands_have_independent_read_permissions` and both
stack-boundary tests. Gate rows passed 32 of 32 per record and 32 of 32
cumulative. file-adapter-parity/RESULT.json sha256
912a55c76c78502fb79de5e297f63dc7d4b3a5fc5bda9523631ffb18b71f8676.
fixed-route/RESULT.json sha256
bcc963695c1bdf678cefd9a23b4dfe5d802be2277d767dc9404f450d9d7f87d9.
RESULT.json sha256:
f707eb41561b69242b0a5e757307da61513b571caaa102f100915fdb6268bb17
