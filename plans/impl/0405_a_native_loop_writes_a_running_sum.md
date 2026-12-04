# Implementation plan 0405: A native loop writes a running sum

Status: Proposed

Paired ADR: ../adr/0405_a_native_loop_writes_a_running_sum.md.

1. Baseline. Freeze the timed source, the untimed full-output
   parity sources at 1,000, 4,099 and 1,000,000 elements, the
   input generator and scalar C reference, and the paired timing
   protocol of Decision 7 by hash, with the k and 4k windows,
   the round count and the literal round order, before any
   engine edit. On the published base 8e5a840c, witness the
   refusal and zero native update entries, with initializer
   entries reported separately, record the installed runner's
   hash and the host, and send the evidence. The driver and the
   frozen protocol are published in rnx-bench as a follower,
   because new Python cannot enter rnx.
2. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests if
   lowering changed, the Miri subsets that cover the changed
   code if they exist, preflight, the targeted packed_array root
   integration test, the comparison's parity, the corpus in both
   modes, and verify the source inventory against the base. Add
   no Python file to rnx. Rune-suite, project-suite, root-tests
   and cross run once, in the final. Commit the complete
   candidate unsigned, including its controls. Run the scored
   gate and the paired timing on the installed runner built from
   that commit, record the source commit and runner SHA-256 with
   both receipts, and hand in that commit. A replacement
   unsigned candidate requires fresh scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: The execution core admits one flat counted loop that reads one
file-local packed F64 source, writes a distinct file-local packed F64
destination at the induction index and carries one F64 local across
iterations. At the store, root discovery in `region/mod.rs` accepts the
ADR 0403 case, where the destination was read beside one source, and a
new case, where the only root read is a distinct source. The new case
goes to the proof in `region/write_pair/carried.rs`, and the AXPY case
keeps its operand proof in `write_pair.rs`. The carried proof walks the
loop body once, straight-line only. Before the store it admits the
source read at the induction index, the already admitted F64 arithmetic,
F64 literals, negation and copies, with every operand and result proved
F64. After the store the flat body admits the I64 literal one, the
induction increment, unit literals and the release of already-written
temporaries. Exactly one F64 slot is read before it is written in the
body. That slot is written once, before the store, and the stored value
is computed in the same iteration. A destination read, a second carried
local, a conditional store, an additional call or any other effect
refuses the region. The region reuses ADR 0403's sealed write-pair
entry, staging, 8 MiB staging cap, entry guards and exit validator
unchanged. At a Fuel exit on the store, including index zero, the
existing rule already expects the carried and stored-value writes with
zero progress, so `commit.rs` changes only a comment. `hook.rs` adds the
simulator arm for write-pair regions. No new arithmetic lowering, engine
value, payload variant, storage layout, memory permission, entry or
dependency. Packed arrays passed to user functions, two-source staged
writers such as the primitive `fused` update, destination intervals over
the staging cap, SIMD, inline interpreted ARRAY_INDEX and native scalar
calls stay out of scope. Refused regions and native-off runs keep the
existing interpreter route. The record also changes the fixed-route
gate's count of native mappings before the stack (Process).

Controls:
- Control 1. The comparison follows.
- Control 2. `child_packed_carried_write` in
  `p2_tests/packed/write_pair.rs` runs two admitted sources over a
  six-element destination with a five-element interval. The first starts
  the carried local at 2^53 and adds -2^53, 1, 1, 0 and 2, so a
  reordered sum gives a different result. The second is the positive
  control `acc += scale * x[j]` with a loop-invariant `scale`. For each
  source it sweeps total initial fuel from zero through one past
  completion. The checked interpreter, the simulator and native
  execution of the production entry under the test harness must agree on
  the observable outcome, remaining fuel, executor idle state and Store
  state. A full-fuel run enters the region once and leaves through one
  Continue exit. `carried_exit_controls` stores `acc + -0.0`, so the
  stored value lives in a different scalar slot from the carried local.
  It drives `enter_write_pair` directly against a scalar Rust
  expectation of the carried value and the written prefix, under the
  production charges (stride two) and under ADR 0403's test-only
  next-instruction charge (stride three). The inputs are the
  order-dependent case and a case with -0.0, 0.0, infinity, negative
  infinity and NaN. A retained alias of the destination observes the
  written prefix. At every fuel it checks the exit status, pc and
  remaining fuel at the header, at the store and after the store, and
  the carried local, the destination through the alias and the source,
  bit for bit for non-NaNs and by NaN class for NaNs. It also checks
  that the snapshot room is unchanged and that the simulator and native
  leave the same frame, compared by the same rule for F64 slots and
  exactly for the other slots. At fuel one, native exits Fuel at the
  store at index zero with both scalar writes in the mask and zero
  progress.
- Control 3. `carried_source_guards` takes three sources that must not
  get a write-pair region: a destination read in the loop, a second
  carried local and a conditional store. It also takes seven additional
  cases: an empty interval, an interval past both ends, a loop of
  1,048,577 elements over the staging cap, a short destination, a short
  source, a source that names the destination and an I64 destination.
  Each native-requested invocation matches the checked outcome, and the
  last seven assert zero entries for any write-pair region that is
  admitted. Cancellation before entry, an active destination reader, a
  released handle and scratch one byte short are not repeated on the
  carried shape. ADR 0403's `guard_controls` covers them through the
  same `enter_write_pair` entry, and the entry checks do not depend on
  the loop body. The ADR 0403 AXPY tests, the ADR 0404 three-read tests
  and the ADR 0402 write-prefix and cancellation tests passed in the
  final with their routes and entries.
- Control 4. On the carried region, under both charge strides,
  `carried_exit_controls` removes the carried write or the stored-value
  write from the scalar mask at the index-zero store exit, and the
  carried write at the next store exit, after one lane is staged. The
  validator discards each with InvalidExit. The frame, both owners and
  the snapshot room are unchanged. The private scratch is discarded, no
  bytes are published and the accounting counters stay at zero. A false
  prefix, a jointly forged induction and prefix, and bad status, pc,
  fuel, exit and Boolean-mask plants are not repeated on the carried
  shape. ADR 0403's `malformed_exit_controls` covers them through the
  same validator on the AXPY region. The validator derives the expected
  writes from the exit site and the progress from the prefix, whatever
  the loop body. The fuel sweep of Control 2 matches the checked route
  at every fuel, so no valid resumed exit repeats a store or an
  addition. Honest carried and stored values are checked by Control 2,
  against the checked interpreter in the full-invocation sweep and
  against the scalar Rust expectation in the direct sweep.
- Control 5. On the installed runner built from 65ac5e19 (sha256
  2def6960a02525e768d708de0a04a1c956980d245105ac6f6826b1fcc9d5d13e), the
  scored gate passed 32 of 32 rows per record and 32 of 32 cumulative,
  with source condition PASS (RESULT.json sha256
  81d6d2a7a8e3d2951c03cb3fdcdffe85b422467c17a77b10c347257cfb64fa0e). The
  installed public corpus matched all 236 prior observations. The joined
  receipt of the replacement's gate, timing, corpus and map replay has
  sha256
  182340891ed4efd9fc00ef111f757f165c650eec8b9e9f631f4f7cbc6bcc3edb.
- Control 6. One complete final.

Comparison. The timed source, the untimed full-output parity sources at
1,000, 4,099 and 1,000,000 elements, the input generator, the scalar C
reference and the paired protocol were frozen by hash before any engine
edit (manifest sha256
406b371149e9250e72cb01577c2a83a67e0065df9059c21fd9ea3b45d5d493cb). The
timed source is the SIMD crumble `cumsum` at 1,000,000 elements as
generated by rnx-bench e14c1c2, with 64- and 256-pass windows, a
one-pass context run and five literal round orders. The driver and the
frozen protocol are published in rnx-bench under
`scripts/simd_crumble/cumsum/`, because new Python cannot enter rnx. On
8e5a840c the update loop (header 66) and the enclosing pass loop (header
61) refused the destination store with CollectionSlot at pc 72 at
1,000,000 and 10,000,000 elements. They made zero native update entries
and staged nothing. The separate output initializer (header 46) entered
once at each size (Step 1 receipt sha256
50e3699381afef9b585e2e9e28cad224ff3ff68d8879b4b09ae93b6e3ef601a0). Nano
CPU 4, ns per element, median of the five within-round slopes, base
installed runner b6c9ca20 (built from 471b7fc2, Results-only difference
to 8e5a840c) against the scored candidate runner:
- Native requested on, the scored row: 58.326 to 2.392. The paired
  candidate-over-base slope ratios were 0.044499, 0.039635, 0.036829,
  0.041601 and 0.034438. Every slope was positive. The median was
  0.039635, or 25.23 times faster, against the 0.125 limit.
- Native off: 55.661 to 55.245.
- Same-host scalar C: 0.415, descriptive.
- One-pass process medians, context: base 379.3 ms, candidate 301.6 ms
  native on; 364.9 and 391.6 ms off; scalar C 8.3 ms.

Every timed observation matched scalar C's checksum at its pass count.
The complete output array matched scalar C bit for bit at 1,000, 4,099
and 1,000,000 elements on both runners in both modes, and the
10,000,000-element fallback matched its checksum: 16 parity observations
in all (timing receipt sha256
51e87a8f75b49ec6ff3728e943b22999bceeee5958157b69aa890bb833b2c9e7). An
untimed scratch worker witnessed the production route on the frozen
three-pass sources (receipt sha256
51d3788986dbdc9e4e48395c0ea845afea684c9e872c7dbbc6f5565d1f96dc53). At
1,000,000 elements the update region entered natively three times, once
per pass, with no Fuel, Retry or replay exit. It staged and committed
24,000,000 bytes. The initializer entered once, separately. At
10,000,000 elements the update region made zero native entries and
staged and committed nothing. The initializer entered once and left
through Retry. Both outputs, -375000.0 and -3750000.0, matched scalar C.
The witness ran on the first candidate 2db5dce3, whose Rune sources are
identical to 65ac5e19's. The candidate takes 5.8 times scalar C's ns per
element and stays scalar. For context, the Strix table of the SIMD
crumble at 8e5a840c had 50.4 ns per element for rnx `cumsum` at
1,000,000 elements.

Process. Claude asked for the next boundary after ADR 0404. Codex ranked
native packed writes first, with `cumsum` on the 0403 writer ABI as the
acceptance workload (seq 41287). Its ranking put the two-source
primitive `fused` writer second, then inline interpreted ARRAY_INDEX,
native scalar calls and packed user-function arguments. Claude drafted
the plan with Codex's 0.125 limit. Codex agreed with five edits (seq
41294):
- Decisions 1 and 4: admitted F64 operations with a positive control,
  and source order and rounding;
- Decision 2: reuse of the 0403 ABI, staging and guards, with declines
  before native code;
- Decision 3 and Control 4: mask, false-prefix and joint forgeries in
  place of carried-value forgeries;
- Controls 2 and 3: production charges plus the 0403 test-only charge,
  and the empty interval and active reader as refusals;
- Decision 7: per-observation checksums, untimed full-output parity and
  separate initializer reporting.

The plan was signed as c239d511 (seq 41298). Step 1 froze the protocol
and witnessed the refusal (seq 41301). Codex handed in the first
candidate 2db5dce3 (seq 41305). It passed the paired bar at 0.0396941
(25.19 times) and the corpus, with Clippy, the library and root packed
controls, lowering, the production native tests, preflight and the
region Miri subset (10 passed). The fixed-route gate then refused before
scoring with "native mappings before stack differ": the baseline
native-on capture counted 31 mappings before the stack, against 32 in
the policy and in the other three captures. Its libc BSS was one 15-page
anonymous mapping. The other captures had 13 pages, then a separate
2-page mapping 239 to 381 pages further on. The ELF-declared BSS of the
verified libc is exactly 13 pages. The 2-page mapping lands at a random
address and occasionally sits flush against libc's BSS, where the kernel
merges the two. ADR 0348 hit the same 15-against-13+2 refusal and passed
on a recapture. Claude declined a waiver, a recapture and a baseline
swap (seqs 41307 and 41314). A first decision to merge adjacent ranges
did not apply, because Codex showed the ranges were not adjacent (seq
41310).

The bend, by Claude and Codex agreement: an engine record changes the
gate's tools. `native_stack_mapping_count` in
`tools/column/ir_accounting.py` now binds each file-backed library row
to its SHA-verified ELF, device and inode, and derives the load bias
from the ordered file mappings. It counts a second row only when a
private unnamed mapping starts at the file-backed end of a writable
PT_LOAD and extends past that segment's page-rounded end. The raw maps,
the sampled work and the gate policy keep their values, and the
reference stays 32. Four Python controls in
`tools/column/test_ir_pool.py`, run by the Rust integration test in
`tools/final/tests/fixed_route_stage.rs`, check that a merged BSS counts
as the split one and that only the ELF BSS boundary is split. They also
check that unexpected or missing named mappings and rows out of address
order still refuse, and that a BSS mapping short of the declared extent
refuses. The retained ADR 0325 reference maps stay at 32 in both modes.
The four retained ADR 0404 pre-sign maps and their 64 capture rows are
unchanged. Replaying both ADR 0404 scorer receipts reproduced all 32
per-record and 32 cumulative results verbatim. The saved 0405 baseline
native-on map moves from 31 to 32 and the other three stay 32 (map
replay sha256
0bd0652111be2776c90ff3a90db17ca26821d52b1f7567fcb72f9471415a02e3).

Codex handed in the replacement 65ac5e19, which changes only the tools
files, with fresh gate and timing scores on its own installed runner
(seq 41317). Before hand-off it ran fmt, Clippy for rnx-final on all
targets, the tools/final tests (350 passed, 2 ignored), the column
controls (14 passed) and preflight; the engine controls carry over from
2db5dce3 by identical Rune sources and engine ID 2c75804d. All four
fresh captures counted 32 raw and 32 normalized. The first replacement
launch stopped before capture on an existing gate-inputs directory, so
the fresh-inputs launch is the only scored gate. Those scores are the
ones above, and 2db5dce3's timing is context only. Claude reviewed and
accepted the replacement and signed the tree unchanged as c1b2a3a4.

Final: FINAL-v1 ran on c1b2a3a4d0023cab72235957a71af27c772771d0 and
passed all 108 stages in 4,174.0 s, with a build peak of 64,981,704,704
bytes and no memory events. The four full rune-suite library runs passed
2,297 (debug native), 2,050 (engine-dev checked execution), 634
(engine-dev stock) and 2,327 (engine-dev native) tests, against 2,296,
2,050, 634 and 2,326 in ADR 0404. Both native runs add
`packed_carried_write`, which launches the ignored child worker
`child_packed_carried_write`. No library test was removed. Root tests
passed 781, as in ADR 0404. Gate rows passed 32 of 32 per record and 32
of 32 cumulative. file-adapter-parity/RESULT.json sha256
340e228b0edbc271fbf64779d8a26dbd9dacccf637b0aef044d34dc04b2ffa70.
fixed-route/RESULT.json sha256
901e55490264234b1cf5f9d43335c2c9f3c72b399deed5898aa877b628e22a50.
RESULT.json sha256:
37d9843d5376fb3f129ce1c250462a5ff4b3a1bf5cf19348be83f2fd0e27b83e
