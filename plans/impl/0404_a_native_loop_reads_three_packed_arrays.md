# Implementation plan 0404: A native loop reads three packed arrays

Status: Proposed

Paired ADR:
../adr/0404_a_native_loop_reads_three_packed_arrays.md.

1. Baseline. Freeze the three sources, the input generator and
   scalar C reference, and the paired timing protocol of
   Decision 9 by hash, with the k and 4k windows, the round
   count and the literal round order, before any engine edit. On
   the published base 14de248f, witness the refusal and zero
   native entries of the three sources, record the installed
   runner's hash and the host, and send the evidence. The driver
   and the frozen protocol are published in rnx-bench as a
   follower, because new Python cannot enter rnx.
2. Feasibility. Show in a focused test or scratch witness that a
   sealed three-read entry on the pinned compiler and System V
   x86-64 passes both IR audits and the existing machine audit
   with the third pair in incoming stack slots, that the listing
   accounts for the two incoming stack arguments and that both
   IR audits bind every collection load to its own base and
   length, and that the audit rejects the planted cases of
   Control 4. If it cannot be done within Decision 4, stop and
   report.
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

Scope: The execution core admits one loop region that reads exactly
three independently rooted, file-local packed arrays, one I64 and two
F64 in any order of first use. Root discovery in `region/mod.rs` tries
the new proof only when a third packed root appears, and only if the
region has no packed store and no length bound so far.
`region/read_three.rs` checks each slot's kind from the constructor
trace. It refuses any other kind combination, a fourth root, and any use
of an owner outside the read receiver position, including a copy, an
ARRAY_SET, and an ARRAY_LEN or other length read. Each projected read
records its operand index and that operand's kind, so
`float_element_ops` and `ret_of` type the I64 predicate read as I64 and
the two F64 reads as F64. `commit::enter_three` reuses the existing
scalar entry checks, cancellation and exit validation. It rechecks all
three owners as live, nonempty and of the exact kind, and declines with
a tag refusal before any loop work. It lends three shared views in
place, with zero snapshot or staging bytes. `NativeRegion::call_three`
in `experimental_native/boundary.rs` is a sealed eight-argument entry:
the scalar frame, the exit record, then three (base, element count)
pairs. The third pair arrives in the two incoming System V stack slots.
The read-pair, write-pair and collection entries refuse a three-read
region, and `call_three` refuses every other region. Under the exact
three-read signature, the IR audit admits only I64 loads at offset zero,
each through the clamped eight-byte address form against its own base
and length. The machine audit and its listing checks are unchanged.
Packed arrays passed to user functions, SIMD and an inline interpreted
ARRAY_INDEX stay out of scope. Refused regions and native-off runs keep
the existing interpreter route. No new engine value, payload variant,
storage layout or dependency. The one new permission is the sealed
three-read entry.

Controls:
- Control 1. The comparison follows.
- Control 2. `child_packed_three_read` in
  `p2_tests/packed/read_three.rs` admits nine short fixtures with prior
  totals 7.25 and 1 and checks the recorded kind of each read:
  - three independent operands, with the middle row rejected;
  - a shorter F64 operand whose read only a rejected row would reach, so
    the read stays skipped;
  - a short operand on a selected row at each of the three reads;
  - an all-rejected pass;
  - a same-kind alias pair (`y = x`);
  - an F64 read discovered before the predicate;
  - both F64 reads discovered before the predicate.

  For each fixture it sweeps total initial fuel from zero through one
  past completion. The checked interpreter, the simulator and native
  execution of the production entry under the test harness must agree on
  the result and remaining fuel. On every native entry the harness
  asserts the same status, exit record and scalar frame as the
  simulator. The sweep observed native Fuel exits on every fixture,
  Retry exits on the three short-read fixtures and Normal exits on the
  other six. A full-fuel native run matched the checked run. The
  installed runner's full-source outputs matched scalar C in both modes
  (Control 1).
- Control 3. `refused_shapes` takes five sources that must not get a
  three-read region: an owner copy, a packed length call, a packed
  write, three I64 roots, and a fourth packed root. Each one runs
  native-requested with the same output as the checked route.
  `refused_views` enters an admitted region with cancellation pending.
  It also enters with a unit value, a released handle, an empty array
  and an I64 array in the third operand's slot. Each declines with
  Cancel or a tag refusal at that slot, before the run callback, with
  the window unchanged. The existing one- and two-receiver packed read
  tests and ADR 0403's write-pair tests passed in the final. Their
  metadata assertions were adapted to the operand index and
  CollectionAccess.
- Control 4. `audit_plants` works on copies of the lowered three-read
  IR. For each of the three loads it plants a bound to each of the other
  two lengths, an unchecked index, an offset of eight and a store
  through that load's address. The IR audit rejects all 15. It also
  rejects the signature with one argument fewer. A compiled three-read
  region is refused by the read-pair, write-pair and collection entries,
  and its scalar entry is the rejecting stub. A two-read packed region
  and a write-pair region each fail the IR audit under the three-read
  access map, and the three-read IR fails under theirs. `call_three`
  refuses both compiled regions. Step 2 also rejected a wrong calling
  convention.
- Control 5. On the installed runner built from 5105a437 (sha256
  12cf812d02fca9e7bffb15a391b190ffa9a6cc817b7969f9d81c5b0580c37a19), the
  scored gate passed 32 of 32 rows per record and 32 of 32 cumulative
  with the same 40 selectors, so no source transition was needed
  (RESULT.json sha256
  6404685dbd715a07605138af6d945e9bb20c5968c0eb27caaa674d9f5be87552). The
  installed public corpus matched all 236 prior observations (sha256
  c8f1b06c3bb2297e443a3e109cd69bafb20f102fbaef0efd6cd69424d765b07d).
- Control 6. One complete final.

Comparison. Three sources and the paired protocol were frozen by hash
before any engine edit (manifest sha256
417c48f34ecf73c9603f533416806df400ecdf27672fdc8b5d08500b4368a392). The
sources are the published fused pipeline, the same source reading `x[j]`
and `y[j]` once each on a selected row (the hoisted source), and the
unchanged element source. They run at 10,000,000 rows and threshold 50,
with the SIMD crumble generator and scalar C reference, 4- and 16-pass
windows and five literal round orders. On 14de248f the four-pass files
of all three compiled for the execution core and made zero native
entries. The outer pass and inner filter-reduction headers refused the
third packed root with CollectionSlot. The driver and the frozen
protocol are published in rnx-bench under
`scripts/simd_crumble/three_reads/`, because new Python cannot enter
rnx. Nano CPU 4, ns per input row, median of the five within-round
slopes, base installed runner a6454165 (built from 45a0b427,
Results-only difference to 14de248f) against the scored candidate
runner:
- Hoisted source, native requested on, the scored row: 76.066 to 5.038.
  The paired candidate-over-base slope ratios were 0.061295, 0.058881,
  0.074119, 0.066178 and 0.071820. Every slope was positive. The median
  was 0.066178, or 15.11 times faster, against the 0.125 limit.
- Published fused source: 88.201 to 4.707 native requested on, 87.265 to
  87.302 off.
- Element source, native requested on: 152.334 to 149.758. The four-pass
  element witness completed no pass natively on either revision.
- Same-host scalar C: 2.957, descriptive.

Every timed output and the installed on/off parity runs matched scalar
C's count and total: 20,003,752 and 4,242,257.0 at 4 passes, 80,015,008
and 16,969,028.0 at 16. The untimed native-completion witness ran the
test-only `child_three_read_crumble` worker on both fused sources at 4
and 16 passes and on the element source at 4 passes (receipt sha256
41dfd0e03f14b77a2dc7c1b45ce498c65a87352d21ab1ba0d4f6dafd73262cb8). For
both fused sources at both pass counts, the outer pass region was the
three-read region. It entered once and left through one Continue exit
with no Fuel, Retry or replay, and it completed every pass. The element
source completed no pass natively and matched scalar C. That witness ran
on the first candidate 6386e2c4, whose tree differs from 5105a437 only
in two test functions of `p2_tests/packed/read_three.rs`; the witness
function is byte-identical. Timing receipt sha256
0b97ff280a254fb383341b7dad643c3dc2169d8d340fd3e1f32be70e4e6f26a6. The
candidate takes 1.7 times scalar C's ns per row on the scored row and
stays scalar. For context, the Strix table of ADR 0403 had 76.3 for the
fused source and 1.52 for C SIMD with 1,024-row crumbs.

Process. Claude asked for the boundary of a third packed receiver (seq
41187). Codex proposed it with a nano source control: reading `x[j]` and
`y[j]` once each saved 11.5% and left the loop interpreted (seq 41194,
receipt a63a5202). Claude drafted the plan with a 0.125 limit against
Codex's proposed 0.25. Codex agreed with four edits (seq 41202):
- the native-completion witness;
- the listing and IR-audit wording of Step 2;
- native execution under the test harness, with observed exit kinds;
- the label of the C SIMD comparator.

The plan was signed as 0a2572c1 (seq 41206). Step 1 froze the protocol
and witnessed the refusal (seq 41209, receipt bbc9a4ce). Step 2 compiled
a scratch sealed triple on the pinned Cranelift for all three kind
orders (seq 41216, receipt fe868d9d). The listing read the third base
and length from the incoming stack slots at [rbp+0x10] and [rbp+0x18].
The unchanged machine audit accepted it, and both IR audits rejected 15
memory plants.

Codex handed in 6386e2c4 with its gate, timing and corpus receipts (seq
41223). Before hand-off it ran fmt, hygiene, preflight, rune-clippy and
the packed_array unit tests. It also ran the region and simulator,
native, gap_hunt and both stack-boundary tests, the nine targeted
packed_array root tests, and the targeted region Miri subset (10
passed). Claude accepted the engine change and held on seven
space-indented test lines (seq 41227). Codex replaced the candidate with
5105a437, which changes only that test file. Claude proposed reusing the
scores if the release runners differed only in the commit id and
build-id notes. The rebuilt runner also differed elsewhere, although the
engine's executable section was byte-identical, so no score was carried
forward. Codex scored the replacement afresh (seq 41230), and those are
the scores above. Claude signed the tree unchanged as 471b7fc2.

Final: FINAL-v1 ran on 471b7fc25c45d024f60fdc24e844331aa2dfa200 and
passed all 108 stages in 3,709.9 s, with a build peak of 64,600,649,728
bytes and no memory events. The four full rune-suite library runs passed
2,296 (debug native), 2,050 (engine-dev checked execution), 634
(engine-dev stock) and 2,326 (engine-dev native) tests, against 2,295,
2,050, 634 and 2,325 in ADR 0403. Both native runs add
`packed_three_read`, which launches the ignored child worker
`child_packed_three_read`; the witness worker `child_three_read_crumble`
is also ignored. No library test was removed. Root tests passed 781, as
in ADR 0403. Gate rows passed 32 of 32 per record and 32 of 32
cumulative. file-adapter-parity/RESULT.json sha256
5791b2838c46308af0786cc355bf82d8431d8dc4f67c30a1db822e877930a4ca.
fixed-route/RESULT.json sha256
e45f1c50ebfd211ce8434ae77d391e48c54c3264ab849af64235f8f1fcb56aac.
RESULT.json sha256:
9313bd23e35f8fdf9c446d02721d2c93003eb63e27fd5a18f015475a4f5092b1
