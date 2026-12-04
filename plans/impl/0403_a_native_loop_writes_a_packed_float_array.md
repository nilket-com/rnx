# Implementation plan 0403: A native loop writes a packed float array

Status: Proposed

Paired ADR:
../adr/0403_a_native_loop_writes_a_packed_float_array.md.

1. Baseline. Freeze the exact probe source and paired timing
   protocol of Decision 10 by hash, with the common k and 4k
   windows, the round count and the ordering, before any engine
   edit. On the published base f438b7ef, witness the packed
   update refusal and the checksum entry, record the installed
   runner's hash, the matching source and the host, and send the
   evidence.
2. Feasibility. Show, in a test or a scratch witness, that the
   sealed write-pair entry on the six-argument layout and a
   private progress cell keep the guarantees of Decisions 3 and
   6: the audit admits only dominated destination stores and
   rejects the planted cases of Control 4, and the completed
   prefix is exact at a Fuel exit before and after the store,
   the latter with the test-only charged fixture of Control 2.
   If it cannot be done within Decision 8, stop and report.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the targeted packed_array root integration test, the
   comparison's parity, the corpus in both modes, and verify the
   source inventory against the base. Add no Python file to rnx.
   Rune-suite, project-suite, root-tests and cross run once, in
   the final. Commit the complete candidate unsigned, including
   its controls. Run the scored gate and the paired timing on
   the installed runner built from that commit, record the
   source commit and runner SHA-256 with both receipts, and hand
   in that commit. A replacement unsigned candidate requires
   fresh scores for both.
4. Review, signing, one complete final, Results.

## Results

Scope: The execution core admits one native packed write shape: an inner
counted loop in a file main that updates `y[j] = y[j] + a * x[j]` over
two proven local packed F64 bindings with an exact F64 loop-invariant
coefficient. `region/write_pair.rs` proves the shape over the verified
bytecode and keeps the original charged ARRAY_SET, its location and its
charge for fallback. The multiply and the add stay separate roundings. A
sealed write-pair entry on the existing six-argument layout,
`call_write_pair` in `experimental_native/boundary.rs`, gives native
code an exclusive initialized private copy of the destination interval
and a shared source slice; the audit admits only 8-byte stores at offset
zero off the destination base under a clamped index guard and a
dominating bound, and a private progress cell after the scalar frame is
store-only. `commit::enter_write_pair` stages, runs, validates the exit
record, cross-checks the progress count against the exit phase, the
induction, the exact charge and the written mask, rechecks the owner,
and then publishes the validated prefix through
`Store::commit_packed_f64` as one transaction; an error after
publication is an invariant error and never replays.
`Store::stage_packed_f64` refuses the same handle under two names, an
active reader and a short owner, and the staging capacity is the minimum
of 8 MiB, the snapshot ceiling and the Store room. Packed writes outside
this shape and refused write-pair entries take the checked ADR 0402
route; read-only packed loops keep their native routes. No new engine
value, payload variant, storage layout or dependency; the one new memory
permission is the sealed write-pair entry.

Controls:
- Control 1. The comparison follows.
- Control 2. `fuel_and_exit_controls` in `p2_tests/packed/write_pair.rs`
  selects the inner update region from a two-pass file and drives it
  directly over a four-element interval, sweeping its entry fuel from
  zero through one past completion on the natural schedule and on a
  verified fixture that additionally charges the instruction after the
  store. Simulator and installed native code agree on the exit record,
  raw cells and post-commit frame. Both agree with the checked
  interpreter on the fuel stop, remaining fuel and visible destination
  through a retained alias. The source, untouched suffix and Store room
  are checked. Finite output and signed zeros agree bitwise, and NaNs
  agree by class. The cases include infinity and a two-rounding witness,
  and one owner is longer than the interval. On the natural schedule
  fuel 1 stops before the store with prefix 0 and fuel 2 resumes at the
  header with j = 1 and prefix 1; with the test-only charge fuel 2 stops
  after the store with j = 0 and prefix 1. A separate test-only run
  swept the complete file on the natural schedule, including both update
  passes and the checksum, against the checked interpreter
  (candidate-supplement.log, sha256
  a5da38904f1ef153ec24d6c5ecd56dd66a6b759d71aeb0b30b9b009713d145ce). The
  worker `child_packed_write_pair` also runs the two-pass file with n =
  3, compiles the admitted region, finds the separate `fmul` and `fadd`
  in the optimized listing, and observes two native update entries and a
  separate native checksum entry. The existing native packed read tests
  ran unchanged in the final.
- Control 3. `refusal_sources` refuses admission when the source is the
  destination binding itself, read at the same index (`y[j] + 0.5 *
  y[j]`) or shifted (`y[j] + 0.5 * y[j+1]`), for a negative start and
  for an I64 source, and keeps admission with the fallback taken for a
  short source, a short destination and an empty or negative limit.
  `guard_controls` drives the entry with the same handle as destination
  and source, with a zero, negative, one-past-the-owner and 1,048,577
  limit and with cancellation before entry, and requires a refusal
  before native code runs with the frame, the Store room and the
  destination unchanged; it also refuses at the Store boundary for an
  active reader, a stale generation and scratch one byte short. The root
  test
  `counted_packed_updates_match_stock_through_an_alias_and_on_short_inputs`
  requires the same output, exit and diagnostic as stock through an
  alias, on a short source with the index error and on an empty loop.
  ADR 0402's aliased shifted-write root test and its write-prefix and
  cancellation tests ran unchanged.
- Control 4. `audit_controls` plants seven stores in copies of the
  lowered write-pair IR, among them a source store, a crossed length, a
  missing guard, an unclamped index, a narrow and a widened store and a
  past-end offset, and the IR audit rejects each, before code
  generation. The write entry refuses a compiled read region, and a
  write region refuses the read-pair and collection entries while its
  scalar entry is the rejecting stub. `malformed_exit_controls` lets
  native code change the scratch and then corrupts, one at a time, the
  status, pc, fuel, written mask, progress count, the count and the
  induction together with the charge and exit unchanged, the exit index
  and the Boolean mask, and each of the eight returns InvalidExit with
  the frame, the owners, the Store room and the staged byte counters
  unchanged. A valid exit at the header with an advanced induction
  publishes the completed prefix and no valid resumed exit re-executes a
  store.
- Control 5. On the installed runner built from 9061ef49 (sha256
  9391fb5172ef2cdd021f4882c95b88a0156b27ff92e1cae7e022e51d83182c09), the
  scored gate passed 32 of 32 rows per record and 32 of 32 cumulative
  with the same 40 selectors, so no source transition was needed
  (RESULT.json sha256
  615d98ccd0efeaeb525f01438f8ead9f16b115a6d305be6fa7661ca980ab9d21). The
  installed public corpus matched all 236 prior observations (sha256
  f422ddc1c081a8f46a80fa345913a73c73c18cfaedde63e8fb6c5709bcc36749).
- Control 6. One complete final.

Comparison. The probe and the paired protocol were frozen by hash before
any engine edit (manifest sha256
22a994337f485d510591e8ba680ebda5bea419b5908299e33bfd5f3008b7585e): the
ADR 0402 sources, generator and scalar C reference of rnx-bench
f0f6a3bb, k = 64 and 4k = 256 passes at 1,000,000 elements, and five
literal paired round orders. On f438b7ef the frozen packed source
refused native entry at the update loop and its enclosing pass loop and
entered once at the checksum. The driver and the frozen protocol are
published in rnx-bench under `scripts/simd_crumble/axpy/paired/`,
because new Python cannot enter rnx, with a replay that verifies every
hash. Nano CPU 4, ns per element, median of the five within-round
slopes, base installed runner d9b8fbbe (built from d9a8658e, plans-only
difference to f438b7ef) against the scored candidate runner:
- Packed destination, native requested on, the scored row: 76.505 to
  2.298. The paired candidate-over-base slope ratios were 0.026147,
  0.039671, 0.037595, 0.027863 and 0.030795, every slope positive,
  median 0.030795, or 32.47 times faster, against the 0.125 limit.
- Packed destination, native off: 71.034 to 71.372.
- Mixed destination: 68.933 to 68.578 on, 63.570 to 63.172 off.
- Same-host scalar C: 0.359, descriptive. One-pass process medians,
  packed on: 351.8 to 306.5 ms.

All output elements matched scalar C at 1,000 and 4,099 elements after
three passes for both destinations, both runners and both modes; the
four packed one-pass outputs at 1,000,000 matched lane by lane, and
every timed checksum matched. A separately instrumented run of the exact
probe entered the update three times at 1,000 elements and once at
1,000,000, with one separate checksum entry each, and staged and
committed 24,000 and 8,000,000 bytes; the staging copy is inside the
timed update. A supplementary test-only control on the same revision
entered once at 1,048,576 elements with 8 MiB staged, and one element
more took the checked route with zero staged bytes while the checksum
entered. Timing receipt sha256
66cdd217c2ce2eb953327b953c42a49ed8074dd0b3a79a7fd884de47ff913811. The
candidate takes 6.4 times scalar C's ns per element on Nano at this size
and stays scalar; for context, ADR 0401's Strix numpy AXPY was 0.490.

Process. Codex proposed the boundary on f438b7ef (seq 41098). Claude
drafted the plan, Codex agreed with edits to prefix validation, fuel
controls, staging capacity and timing (seq 41105), and two further
wording fixes (seq 41112) were applied before Step 1 on the signed plan
4f31b32c. Step 1 froze the probe and protocol and witnessed the refusal
(seq 41119). Step 2 showed in a scratch witness that the sealed
six-argument entry and the private progress cell keep Decisions 3 and 6,
with seven audit plants and seven malformed records per schedule
rejected (seq 41123). Codex handed in 9061ef49 with its gate, timing and
corpus receipts (seq 41129); before hand-off it ran fmt, hygiene,
preflight, rune-clippy, 10 packed unit, 135 region and simulator, 127
native and 144 gap_hunt tests, both stack-boundary tests and the nine
targeted packed_array root tests. No Miri group covers the native code.
A first pre-sign run flagged one test-only Clippy pattern; the fixed
candidate was checked and scored once. Claude reviewed the admission
proof, the audit, the boundary and the commit path and signed the tree
unchanged as 45a0b427. Codex confirmed that the timing driver was
complete before any scored measurement and unchanged since (seq 41138);
it is published in rnx-bench as `plan: adr 0403 paired axpy protocol`
da4a304a and `impl: adr 0403 paired axpy protocol` 3597a0a3.

Final: FINAL-v1 ran on 45a0b427ff4bd5782a8089f011d5538b258a71d1 and
passed all 108 stages in 3,811.8 s, with a build peak of 64,593,371,136
bytes and no memory events. The four full rune-suite library runs passed
2,295 (debug native), 2,050 (engine-dev checked execution), 634
(engine-dev stock) and 2,325 (engine-dev native) tests, against 2,294,
2,050, 634 and 2,324 in ADR 0402: both native runs add
`packed_write_pair`, which launches the ignored child worker. No library
test was removed. Root tests passed 781, one more than ADR 0402: the
root test of Control 3. Gate rows passed 32 of 32 per record and 32 of
32 cumulative. file-adapter-parity/RESULT.json sha256
cef0ee28b680cd9d2dead50241b3acfa7c4ab6dfa39918cafad34756d1bf8311.
fixed-route/RESULT.json sha256
a3c642aa2ef9fab985583379abccb443cfaf69d369031f5dccc697e746563f38.
RESULT.json sha256:
8d6608e26168b1c3660180d7a5c54538d0d08f49c4e9814e7f3284643b2caaa8
