# Implementation plan 0406: A native loop writes from two packed arrays

Status: Proposed

Paired ADR:
../adr/0406_a_native_loop_writes_from_two_packed_arrays.md.

1. Baseline. Freeze the timed source, the untimed full-output
   parity sources at 1,000, 4,099 and 1,000,000 elements, the
   input generator and scalar C reference, and the paired timing
   protocol of Decision 9 by hash, with the k and 4k windows,
   the round count and the literal round order, before any
   engine edit. On the published base 5608b335, witness the
   refusal and zero native update entries, with initializer
   entries reported separately, record the installed runner's
   hash and the host, and send the evidence. The driver and the
   frozen protocol are published in rnx-bench as a follower,
   because new Python cannot enter rnx.
2. Feasibility. Show in a focused test or scratch witness that a
   sealed two-source write entry on the pinned compiler and
   System V x86-64 passes both IR audits and the existing
   machine audit with the third pair in incoming stack slots,
   that the listing accounts for the two incoming stack
   arguments, that both IR audits bind each source load to its
   own base and length and the store to the destination alone,
   and that the audit rejects the plants of Control 5. If it
   cannot be done within Decision 2, stop and report.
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

Scope: The execution core admits one flat counted loop that reads two
file-local packed F64 sources at the induction index and writes a third,
distinct packed F64 destination there. At the store, root discovery in
`region/mod.rs` tries the new proof only when two read roots both differ
from the store's destination and the region has no length bound.
`write_pair.rs` now shares one header check, `write_header`, between the
ADR 0403 writer and the new `prove_write_three`. It keeps the start at
zero, the stable signed limit, the F64 kind of every owner and distinct
receiver slots. `carried.rs`'s straight-line proof is generic over the
source count. With two sources it lets each source be read more than
once and requires both to be read. It refuses a destination read, and it
refuses any F64 slot that is read before its first write in an iteration
and also written in it, so the induction variable is the only
loop-carried mutable local. The stored value must be computed in the
same iteration. With one source the ADR 0405 rule, one carried F64
local, is unchanged. The region's collection access is `WriteThree`.
`commit::enter_write_three` shares the ADR 0403 staged entry, its 8 MiB
cap, snapshot ceiling, Store room accounting, cancellation and exit
validation with `enter_write_pair`. `stage_packed_f64_three` checks the
second source as live, F64 and long enough, and refuses it when it names
the destination; the existing staging refuses the first source naming
the destination and an active destination reader. The two sources may be
one live array. `NativeRegion::call_write_three` is a sealed
eight-argument entry: the scalar frame, the exit record, the staged
destination (base, element count) and two shared source pairs, the
second in the two incoming System V stack slots. Under its access map
the IR audit allows loads only from the two source pairs, each clamped
against its own length. It allows stores only to the destination pair,
through the clamped address and ADR 0403's dominating bounds guard, and
to the scalar and exit cells; the progress cell is store-only. The
write-pair, three-read and collection entries refuse a two-source write
region, and `call_write_three` refuses every other region. The simulator
gains `simulate_write_three` and the test hook its arm. No new engine
value, payload variant, storage layout or dependency; the one new
permission is the sealed two-source write entry. A carried local beside
two sources, destination intervals over the staging cap, the enclosing
pass loop, SIMD, inline interpreted ARRAY_INDEX, packed user-function
arguments and native scalar calls stay out of scope. Refused regions and
native-off runs keep the existing interpreter route.

Controls:
- Control 1. The comparison follows.
- Control 2. `child_packed_write_three` in
  `p2_tests/packed/write_three.rs` runs three admitted sources, which
  use a six-element destination and a two-element interval. The
  independent source arrays have five and four elements. In the
  same-handle case both source slots name the five-element array. The
  sources are the published `z[j] = x[j] * y[j] + x[j]`, the positive
  control `z[j] = (x[j] - y[j]) * factor` with a loop-invariant
  `factor`, and `let y = x`, two source receiver slots holding the same
  runtime handle. For each source it sweeps total initial fuel from zero
  through one past completion. The checked interpreter, the simulator
  and native execution of the production entry under the test harness
  must agree on the observable outcome, remaining fuel and any
  diagnostic, and the region's counters record native Continue and Fuel
  exits. The optimized listing contains `fmul` and `fadd`.
  `direct_exits` drives `enter_write_three` directly against a scalar
  Rust expectation of the written prefix, under the production charges
  (stride two) and under ADR 0403's test-only next-instruction charge
  (stride three). Its inputs are four lanes over a five-element
  destination: operands asserted to give a different scalar result under
  a fused multiply-add, -0.0, NaN, infinity, and sources of six and four
  elements. A retained alias of the destination observes the written
  prefix. At every fuel it checks the exit status, pc and remaining fuel
  at the header, at the store and after the store; the destination
  through the alias and both sources bit for bit for non-NaNs and by NaN
  class for NaNs; the unchanged snapshot room; and the same exit record,
  status and frame from the simulator and native code, F64 slots by the
  same rule and other slots exactly. At fuel one, native exits Fuel at
  the store at index zero.
- Control 3. Four sources must not get a two-source write region: a
  destination read in the loop, a carried local, a conditional store and
  a third packed source. Each native-requested run matches the checked
  outcome. Two admitted sources make one source a copy of the
  destination binding (`let y = z`, `let x = z`), so the receiver slots
  differ and the runtime owner guard declines them; both record zero
  native entries through the full fuel sweep. `guard_controls` enters an
  admitted region directly with 16 cases, and each declines with Cancel
  or a Store refusal before native code, with the window unchanged: an
  empty interval, 1,048,577 elements over the staging cap, pending
  cancellation, a short operand and a wrong kind in each of the three
  positions, an active destination reader, the destination passed as
  either source, a released owner in each position, and a room one byte
  short of the staging allocation. `short_operands` shortens each of the
  three operands to one element in the source with an interval of two.
  The native-requested run matches the checked run, with zero native
  entries and the same IndexOutOfBounds error. A checked body with
  externally held owners shows the committed first lane through a
  retained destination alias, and the unchanged sources. The ADR 0402
  write-prefix and cancellation tests, ADR 0403's AXPY tests, ADR 0404's
  three-read tests and ADR 0405's carried-write tests passed in the
  final.
- Control 4. `malformed` plants ten malformed records after native
  computation in private state. It removes the stored-value write at the
  index-zero store exit and at the next store exit, after a witnessed
  write to scratch lane zero, and adds the induction write at the
  index-zero store exit. It plants a false prefix, a jointly forged
  induction and prefix, and a bad status, pc, fuel, exit and Boolean
  mask. The validator discards each with InvalidExit. The window, the
  destination through a retained alias, both sources and the snapshot
  room are unchanged, and no bytes are counted as staged or committed.
  No valid resumed exit repeats a store: the fuel sweeps of Control 2
  match the checked route at every fuel. Honest stored values are
  checked by Control 2, against the checked interpreter in the
  full-invocation sweep and against the scalar Rust expectation in the
  direct sweep.
- Control 5. `audit_controls` works on the lowered two-source IR before
  and after optimization, and checks that the optimized function equals
  the compiled listing. For every source load it plants a bound to each
  other operand's length, an unchecked index, an offset of eight and a
  store through the load's address. For the destination store it
  replaces the address clamp with a fresh comparison against each of the
  three lengths. The two source-length plants bind the store to a wrong
  length. The destination-length plant supplies the correct length but
  has no dominating taken edge for the fresh comparison. A separate
  plant loads through the original store address. It also drops one
  signature argument. The IR audit rejects every plant, and the test
  checks the exact count. A compiled two-source region's scalar entry is
  the rejecting stub, and its collection, write-pair and three-read
  calls return nothing with the exit record and destination unchanged. A
  write-pair region and a three-read region each fail the IR audit under
  the two-source access map, and the two-source IR fails under each of
  theirs. `call_write_three` refuses both compiled regions, including
  the three-read entry of the same arity.
- Control 6. On the installed runner built from a4b05a39 (sha256
  9ca10c20c2a6beb69566b6ec2c449ee65cf69f04b7320d98ca00a5319b99c355), the
  scored gate passed 32 of 32 rows per record and 32 of 32 cumulative,
  with source condition PASS (RESULT.json sha256
  31a1394748e80e8f2c119554f20dc246753331e2b6f9c219f6212b25fe805f23). The
  installed public corpus matched all 236 prior observations, 118
  sources in both modes (sha256
  4930c26535a3f8eb3d0d9db97ae183e69cbc9530c17ea093980bfb9fcd6e2fec).
- Control 7. One complete final.

Comparison. The timed source, the untimed full-output parity sources at
1,000, 4,099 and 1,000,000 elements, the input generator, the scalar C
reference and the paired protocol were frozen by hash before any engine
edit (manifest sha256
765cfbb3b76ce3473fb106031d5b302565ccd72aa16885ccb0466e7eaae05b82). The
timed source is the SIMD crumble primitive `fused` at 1,000,000 elements
as generated by rnx-bench 80243b8, with 64- and 256-pass windows, a
one-pass context run and five literal round orders. The driver and the
frozen protocol are published in rnx-bench under
`scripts/simd_crumble/fused_write/`, because new Python cannot enter
rnx. On 5608b335 the update loop (header 71) refused the destination
store with CollectionSlot at pc 82, and the enclosing pass loop (header
67) refused at the checksum read at pc 89, at 1,000,000 and 10,000,000
elements. They made zero native update entries and staged nothing. The
separate output initializer (header 52) entered once at each size (Step
1 receipt sha256
a70edb70f4dff496970fd94711bd303e03384d3f5e5373edf307928ffa41f4a5). Nano
CPU 4, ns per element, median of the five within-round slopes, base
installed runner 4e3c2058 (the ADR 0405 final image of c1b2a3a4,
Results-only difference to 5608b335) against the scored candidate
runner:
- Native requested on, the scored row: 82.296 to 2.716. The paired
  candidate-over-base slope ratios were 0.032534, 0.042686, 0.033055,
  0.032204 and 0.031038. Every slope was positive. The median was
  0.032534, or 30.74 times faster, against the 0.125 limit.
- Native off: 76.878 to 75.470.
- Same-host scalar C: 0.536, descriptive.
- One-pass process medians, context: base 403.3 ms, candidate 303.6 ms
  native on; 397.3 and 387.1 ms off; scalar C 8.6 ms.

Every timed observation matched scalar C's checksum at its pass count.
The complete output array matched scalar C at 1,000, 4,099 and 1,000,000
elements on both runners in both modes, and the 10,000,000-element
fallback matched its checksum: 16 parity observations in all (timing
receipt sha256
8ab63c0363a40fbb1cd0c8c65041f5df2e062628cbf0cc356545ded77e1eecbd). An
untimed witness exercised the production route with the frozen
three-pass sources in a test build bound to a4b05a39's source tree, with
the scratch instrumentation patch recorded in the receipt (receipt
sha256
5fb3f6e80e792d7934fc64b9c483791bb6257c5d2e833640bb39f8ab10facd57). At
1,000,000 elements the update region entered natively three times, once
per pass, and left through three Continue exits with no Fuel, Retry or
replay exit. It staged and committed 24,000,000 bytes. The initializer
entered once, separately. At 10,000,000 elements the update region made
zero native entries and staged and committed nothing, and the
initializer left through Retry. Both outputs were 32.125, as in scalar
C. The candidate takes 5.1 times scalar C's ns per element and stays
scalar. For context, the SIMD crumble on strix at 5608b335 had 68.8 ns
per element for rnx `fused` at 1,000,000 elements.

Process. After ADR 0405 Codex ranked the two-source staged writer first,
then bounded staging for arrays over the cap, native scalar calls,
inline interpreted ARRAY_INDEX and packed user-function arguments (seq
41359). Claude drafted the plan with Codex's 0.125 limit, and Codex
agreed with five edits (seq 41364):
- Problem 2 and Decision 1: the cited evidence, distinct receiver slots,
  the induction as the only carried local, and loop-invariant F64
  inputs;
- Decision 2, Decision 3 and Control 5: an explicit access map, a
  feasibility artifact with the real store and both loads, and the
  destination load, unguarded store, wrong-bound store and call-mode
  plants;
- Controls 2 and 3: the comparison rules, the asserted FMA difference,
  same-handle sources, short operands with one valid iteration, and
  distinct-slot destination aliases;
- Control 4: malformed records planted after native computation in
  private state;
- Decision 9: one Continue exit per pass and checked-route parity at
  10,000,000.

The plan was signed as 924e2495 (seq 41368). Step 1 froze the protocol
and witnessed the refusal (seq 41371). On nano the base took 82.754 ns
per element native on, 78.197 off and 0.580 for scalar C. Step 2
compiled a scratch duplicate of the AXPY lowering with its two loads
redirected to two shared source pairs, on the pinned Cranelift (seq
41374, receipt SHA256SUMS sha256
81a55a16d5a0017f9c9cc0c72847879a2333ce5f5c7d00c35dafbbfffe1b7498). The
listing read the second source's base and length from the incoming stack
slots at [rbp+0x10] and [rbp+0x18], and the unchanged machine audit
accepted it. Both IR checkpoints accepted the two load pairs and the
store pair and rejected 15 plants each, and a real call wrote 11 and 22
from two borrowed sources. The first scratch run failed at fixture
setup, because its substitute three-read sample was not an admitted
shape; the passing run used the ADR 0404 control body.

Codex handed in 03fe8404 (seq 41376). It passed the paired bar at
0.035250 (28.37 times) on its own runner (timing receipt sha256
a6634a75c80a475f49e771fca58390f167e962de282ad10dddd4354d666ae745). It
also passed the gate (sha256
aa40a8636779abd09c6705bcd9e9d2057fe22b5e89dfde1b214601270cb2fdfb) and
the corpus. Before hand-off it ran fmt, rune-clippy, the packed-array
and region library controls, the native and simulator tests, gap_hunt
with both stack-boundary tests, the Miri commit subset (8 tests),
preflight, the packed_array root integration test (9 tests) and the
pinned source inventory. The first pre-sign run caught an unused
variable in a new test, which the candidate corrects. Claude accepted
the engine change and held on 20 space-indented lines in the two
embedded Rune sources of `write_three.rs` (seq 41379). Codex replaced
the candidate with a4b05a39, which changes only that indentation; the
patch is empty under `--ignore-space-change` (seq 41382). Its first gate
launch refused after anchor capture and before per-record capture or
scoring because the previous candidate's standalone target/gate-inputs
still existed. Codex verified that the inputs belonged to 03fe8404,
moved them under that candidate's gate directory, and used a fresh
output directory for the replacement's only scored gate. Those scores
are the ones above, and 03fe8404's are context only (seq 41385). Claude
signed the tree unchanged as 43c22505.

Final: FINAL-v1 ran on 43c22505f57685c6f9e091b227e122bfc7e41e95 and
passed all 108 stages in 3,824.9 s, with a build peak of 64,619,118,592
bytes and no memory events. The four full rune-suite library runs passed
2,298 (debug native), 2,050 (engine-dev checked execution), 634
(engine-dev stock) and 2,328 (engine-dev native) tests, against 2,297,
2,050, 634 and 2,327 in ADR 0405. Both native runs add
`packed_write_three`, which launches the ignored child worker
`child_packed_write_three`. No library test was removed. Root tests
passed 781, as in ADR 0405. Gate rows passed 32 of 32 per record and 32
of 32 cumulative. file-adapter-parity/RESULT.json sha256
ceafafefccee1aaaefc53d5db6e28ebe1746ca70f707c9f2d5d6ae4f5ed28607.
fixed-route/RESULT.json sha256
b354bd8451825a3de1860e3d45042d281db9f2c90d82ddae6ff54cb9b6e38c63.
RESULT.json sha256:
ed1565f87fe72bada94787a6181ef33e074b7cc267d5a8f568b0196a89a7bb0f
