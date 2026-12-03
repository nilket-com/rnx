# Implementation plan 0398: A native loop reads a packed Boolean array

Status: Proposed

Paired ADR:
../adr/0398_a_native_loop_reads_a_packed_boolean_array.md.

1. Baseline. Add the packed Boolean count mode of Decision 9 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base a360539c, repeat
   the witnesses of Decision 6 on the frozen sources, then
   measure every series, recording the runner's hash, the
   matching source and the host, and send the figures and the
   classification. If a timed packed Boolean header already
   enters, withdraw. If one declines for a different reason,
   report the actual opcode and refusal before editing.
2. Packed Boolean reads in place and the controls. Before
   hand-off run fmt, rune-clippy, the library tests of the code
   changed with the native and simulator tests, the gap_hunt
   lowering tests and both stack-boundary tests if lowering
   changed, the Miri subsets that cover the native boundary if
   they exist for the changed code, preflight, the comparison's
   parity, the corpus in both modes, and verify the source
   inventory against the base. Rune-suite, project-suite,
   root-tests and cross run once, in the final. Commit the
   complete candidate unsigned, including its controls. Run the
   scored gate and the count timing on the installed runner
   built from that commit, record the source commit and runner
   SHA-256 with both receipts, and hand in that commit. A
   replacement unsigned candidate requires fresh scores for
   both.
3. Review, signing, one complete final, Results.

## Results

Scope: a read-only loop over one packed Boolean array, with the length
read before the loop, now runs natively and reads the array's bits in
place. The packed kind hint recognizes `PACK_BOOL`, and
`Array::numeric_slice` returns a new `NumericSlice::Bool(BitSlice)` only
when the initialized byte count equals the logical length divided by
eight and rounded up. `BitSlice` holds those bytes and the logical
length in bits; its fields are private. The existing one-packed entry
carries the bit count as its length argument and the byte slice's
address as its base, and accepts a Boolean slice only for a Boolean
region. Lowering guards the signed index against the bit count, clamps
it with the existing Spectre guard, forms the byte address from the
clamped index shifted right by three, loads one byte zero-extended by
the load itself, and tests the bit selected by the low three bits of the
index. The IR audit admits a one-byte load in a packed Boolean region
only from the bound base, at offset zero, on the success edge of the
same bit-index check that clamps its address; the eight-byte packed and
snapshot permissions are unchanged. The region proof refuses a second
owner and any call other than the packed read in a Boolean loop. The
region uses no scratch. No new opcode, engine value, payload variant,
storage layout, entry or dependency. No pinned-function source changed.

Controls:
- Control 1. The comparison's parity check ran the hoisted packed and
  ordinary-vector counts at lengths 0, 1, 7, 8, 9, 63, 64 and 65 and at
  the timed lengths, with six inputs: the timed `i % 3 == 0`, all true,
  all false, alternating, only the first and only the last element true,
  in both native modes, on the base and on the candidate's installed
  runner. Every result equaled the interpreter's and the bitmap C
  count's.
- Control 2. The worker `packed_boolean_reads_in_place` runs a
  three-element array, whose final byte is partly filled, so that the
  bit one past the logical end is physically addressable. With the
  length read before the loop, a normal count, a bound one past the end,
  a start at -1 and a count starting at 9223372036854775806 that
  overflows the addition; with the length in the condition, a normal
  count and a read of `a[j + 1]`. For each, complete invocations under
  the interpreter, the simulator and the native hook agree in result or
  error, location and remaining fuel at every initial fuel from zero
  through one more than suffices, and the region's counters record a
  normal exit or, for the fault cases, a retry at the failing read or
  addition.
- Control 3. The lowered IR of each region the worker enters has exactly
  one one-byte load, with the Spectre clamp, the shift and the mask, and
  the region's scratch requirement is zero. At length 256 with three
  passes, header 26, the containing pass loop, entered once per
  invocation and exited normally; the inner scan header 30 has no
  separate entry. `packed_bitmap_load_permission` builds the read and
  checks the audit before and after optimization: it admits the correct
  read and rejects a load with no branch guard, a load with the guard
  but no clamp, a wrong base, a wrong length, a byte load of the frame
  or of the exit record, an eight-byte load of the Boolean storage, a
  store, and a one-byte load in a numeric packed region.
- Control 4. In the worker's guard cases, the result equals the
  interpreter's. A region is built and does not enter for an empty
  array, and is built and entered for an alias of the owner made before
  the loop. No Boolean region is built for a write to another vector in
  the loop, a push in the loop, a call in the loop, a read of the owner
  through a second slot holding the same array, or a read of a second
  packed Boolean array. A numeric packed array supplied to an already
  built Boolean entry is refused at the tag check with the frame
  unchanged. A loop patched to overwrite the owner before the read
  builds no region at that header, does not enter, and agrees with the
  interpreter. The length in the condition enters through the existing
  condition-length proof, and its fuel sweep and one-past-the-end fault
  agree with the interpreter (Control 2).
- Control 5. `two_vectors_read_in_place`, `length_in_condition`,
  `one_packed_operand`, `two_packed_operands`,
  `packed_operands_have_independent_read_permissions`,
  `native_float_vector_regions`, `owner_overwrite_and_release` and both
  stack-boundary tests pass. On the base, the packed Boolean headers 26
  and 30 ran only the scalar attempt and refused at `ARRAY_INDEX` at pc
  32 (Inline, IntrinsicCall). On the candidate the same scalar refusal
  is followed by a successful packed Bool attempt. The ordinary vector's
  header 20 made the same attempts on both commits: the scalar attempt
  refuses at the Get at pc 26, I64 refuses at the branch at pc 27, and
  Bool succeeds with its snapshot; its inner header 24 refuses
  CollectionInner. The packed numeric controls kept their attempts on
  both commits: a scalar refusal at `ARRAY_INDEX` (pc 36 for f64, pc 32
  for i64) followed by packed F64 or I64 success at headers 30 and 26.
  Codex observed no other admission change across the 48 frozen sources.
- Control 6. All 118 public file entries kept their routes, outputs and
  exits in both native modes against the corpus record carried since ADR
  0389, 236 of 236 comparisons, on the candidate's installed runner.
  Cross passed in the final.
- Control 7. The relative relocation count of the installed runner went
  from 31,785 on the base to 31,789 on the candidate, and of the engine
  image from 29,943 to 29,947. No fixed-route kernel reads a packed
  Boolean array. The region analysis, lowering and audit they run
  through did change, and all gate rows stayed in their ordinary bands.
  The 40-item source inventory was unchanged.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
4a7dd5c0d467dcabd580fb83d73ad75f6c279abb in commit 65b5279d before the
base witnesses and before any engine edit; the candidate's probe tree is
the same tree. Two runners were measured on one pinned CPU of nano:
- the base: the installed runner from ADR 0397's final, built from
  ea31fe76, whose tree differs from published a360539c only in the 0397
  Results (sha256
  d546faa907078273e3e0ee76194913ebf98c2a3b04efa31b221c91305f43f4b7);
- the candidate: the installed runner built from ce9467df, whose tree
  2c699cc8 signs unchanged (sha256
  6fe62907c4ffc9a874b01f8634bb29451649ee59a8f436fe60fe5a692fd7c5d4).

The Boolean mode times, with native code on, the count over a packed
Boolean array and over an ordinary vector of Booleans with the length
read before the loop, `if a[j] { t += 1; }`, against a C count reading
the same bitmap one bit at a time and the existing C count over byte
Booleans, on the input `i % 3 == 0`. The bitmap C count was compiled
with vectorization disabled for that loop; its compiled inner loop
shifts the index right by three, loads one byte, shifts and masks one
bit and adds, with no vector instruction or population count. GCC's
reports mark the byte-Boolean, f64 and i64 C loops unvectorized as
compiled. The packed f64 and i64 sums of ADR 0392 and their C sums are
stability controls. Construction and start-up are outside the scan
slope. The series were interleaved over six counterbalanced rounds with
0, k and 4k passes, k = 2^23/n. Each ratio is the median of six
within-round ratios of scan slopes; the ns/element figures are the
separate median slopes. Every slope was positive and every timed result
equaled C's.

At 256, 4,096 and 65,536 elements, base then candidate:
- packed over vector (limit 1.25): 41.11, 44.73, 41.25 to 1.230, 1.213,
  1.160.
- packed over scalar bitmap C (limit 8.0, relative to scalar bitmap C):
  72.05, 73.67, 77.67 to 2.218, 2.169, 2.102.
- vector over byte-Boolean C: 4.619, 4.374, 4.414 to 4.466, 4.529,
  4.540; the candidate over the base 0.967, 1.035, 1.029 (limit 1.15).
- packed f64 sum over C: 2.038, 2.169, 1.949 to 2.092, 2.092, 2.144;
  1.026, 0.965, 1.100.
- packed i64 sum over C: 4.665, 4.439, 4.443 to 4.542, 4.650, 4.437;
  0.974, 1.048, 0.999.

On the candidate the packed count took 1.138, 1.100 and 1.056 ns an
element, against 0.917, 0.891 and 0.910 for the vector, 0.509, 0.503 and
0.503 for the bitmap C count and 0.203, 0.197 and 0.200 for the
byte-Boolean C count; on the base the packed count took 39.2, 39.4 and
40.8 ns. All limits of Decision 10 hold in the three primary cells and
the nine stability cells.

Entry cost, unscored. An instrumented engine-dev build timed each
entry's acquisition, separately from the scored runs, on two successive
invocations of the same frozen three-pass source, each with one entry.
On the candidate the packed view took 5.2 and 0.9 µs at 256 elements,
5.4 and 1.3 µs at 4,096 and 8.1 and 4.7 µs at 65,536, against 12.0 and
6.5 µs, 89.6 and 80.9 µs and 1,348 and 1,169 µs for the ordinary
vector's snapshot, which copies every element. The base recorded the
vector's snapshot at 14.6 and 6.2 µs, 79.1 and 70.7 µs and 1,089 and
1,029 µs, and no packed Boolean entry.

Process. Codex reported the boundary (seq 40596) and recommended the
packed Boolean read first, since the hoisted count over an ordinary
vector of Booleans already entered through its snapshot. Claude drafted
the plan, Codex agreed with edits (seq 40603), and Claude applied them
verbatim before signing as 123e21b5. Codex froze the probe at 65b5279d,
recorded the witnesses of Decision 6 and measured the base (seq 40610);
Claude checked the bitmap C loop's listing.

The first candidate, 134a2d42, stopped at its scored timing (seq 40617):
packed over vector was 1.293, 1.296 and 1.384, above the 1.25 limit,
while its fixed-route gate passed. It was not re-scored. A read-only
comparison of the generated machine code (seq 40624) found avoidable
work in the packed loop that the vector loop did not do: on each element
it reloaded the loop bound and the base from the stack, wrote the
unchanged base back to the stack, and zero-extended the loaded byte
twice, 36 and 42 instructions a false and a true element against the
vector's 29 and 35. Codex kept the limit and narrowed the bit extraction
to a zero-extending byte load and a test of the selected bit; the
repaired loop takes 32 and 38 instructions with one stack reload and no
stack write. The repair is ce9467df, on the unchanged signed plan.

Before hand-off Codex ran fmt, rune-clippy, the packed array, region,
native and simulator tests, the gap_hunt lowering tests, both
stack-boundary tests, preflight with the candidate's contents on the
signed plan, the parity checks, the corpus and the source inventory. No
Miri group in the committed manifest covers the changed native modules.
Codex left rune-suite, project-suite, root-tests and cross to the final.
A first gate setup on ce9467df stopped before capture or scoring because
the gate inputs directory still belonged to 134a2d42. On the installed
runner built from ce9467df the one scored gate passed 32 of 32 rows per
record and 32 of 32 cumulative, with the source condition met, and the
one scored timing produced the figures above. Codex handed in ce9467df
(seq 40627). Claude reviewed it and signed it unchanged as
2c699cc8952875c8c82118708b11766033b09af8.

Final: one complete final, FINAL-v1, ran on
2c699cc8952875c8c82118708b11766033b09af8 and passed all 108 stages in
3,749.5 s, with a build peak of 64,565,755,904 bytes. In rune-suite the
three library runs passed 2,287 (debug), 2,046 and 2,317 (the two
engine-dev configurations) tests. Among them were
`packed_boolean_reads_in_place`, `packed_bitmap_load_permission`,
`two_vectors_read_in_place`, `length_in_condition`,
`one_packed_operand`, `two_packed_operands`,
`packed_operands_have_independent_read_permissions` and both
stack-boundary tests. Gate rows passed 32 of 32 per record and 32 of 32
cumulative. file-adapter-parity/RESULT.json sha256
f97debf5b1dcaeda2ecd2b16a28c9843b0e79a17fe35fe7f9f7cd2a3b5fad19a.
fixed-route/RESULT.json sha256
136dce54d62a67f978f9a2251f28ff2bb941d2f70e3cb386a23b2c2fc7df2f3b.
RESULT.json sha256:
cfd207d3fd725caa607a1bd30d6f4dfb80c7dcd3c187760f4e1d503a9484525b
