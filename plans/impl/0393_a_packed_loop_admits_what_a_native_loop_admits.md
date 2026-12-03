# Implementation plan 0393: A packed loop admits what a native loop admits

Status: Proposed

Paired ADR:
../adr/0393_a_packed_loop_admits_what_a_native_loop_admits.md.

1. Baseline. Add the negated-sum mode of Decision 6 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base 21a79a95, record
   the witnesses of Decisions 2 and 3, then measure the mode,
   recording the runner's hash, the matching source and the
   host, and send the figures and the list. If the target header
   already enters, withdraw. If it declines for a different
   reason, report the actual opcode and refusal before editing.
2. The single admission decision of Decision 1 and the controls.
   Before hand-off run fmt, rune-clippy, the library tests of
   the code changed with the native and simulator tests, the
   gap_hunt lowering tests and both stack-boundary tests if
   lowering changed, preflight, the comparison's parity, the
   corpus in both modes and the fixed-route gate, and verify the
   source inventory against the base. Rune-suite, project-suite,
   root-tests and cross run once, in the final. Commit the
   complete candidate unsigned, including its controls. Run the
   scored gate and the negated-sum timing on the installed
   runner built from that commit, record the source commit and
   runner SHA-256 with both receipts, and hand in that commit. A
   replacement unsigned candidate requires fresh scores for
   both.
3. Review, signing, one complete final, Results.

## Results

Scope: in a plain file on the new engine, a native region that reads a
packed array now admits the scalar operations the shared region analysis
admits. The packed prefilter still finds the packed reads, records their
owners and confines each owner to the receiver of a read. Only the
recognized ARRAY_INDEX call supplies a packed element read, and raw Get,
Set, Push and IterNext keep their refusal in a packed region. The
prefilter no longer refuses every other operation outside its own fixed
list; the shared analysis decides admission and typing, as it does for
any region. The slot footprint used by region analysis now includes the
source and destination of `Unary::Neg`. That footprint belongs to
general region analysis, not only to packed regions, so owner
confinement sees both slots of a negation. The base omitted them; a
negation whose slots no other operation touched then failed analysis at
a checked slot lookup and ran interpreted. The engine change is these
two edits in `region/mod.rs`; the rest of the candidate is tests and the
probe's negated-sum mode. No new opcode, engine value, payload variant,
dependency, audit permission, entry or pinned-function source changed.

Controls:
- Control 1. A scratch parity driver ran on the candidate's installed
  runner in native-off and native-on modes, beside an ordered C negated
  sum: the committed negated-sum template at lengths 1, 7, 8, 9, 64 and
  65, plus five separate float fixtures with positive and negative
  zeros, both infinities and a NaN produced by opposite infinities. All
  22 of 22 comparisons passed as decoded bits, the NaN as a NaN. At the
  three timed lengths every timed result in all six series equaled C's
  as decoded bits. The test `packed_scalar_operations` separately reads
  the negated element before addition on the packed native path and
  under the interpreter, for both zeros, both infinities and NaNs of
  either sign with payloads 0x1234 and 0x5678. In all 12 observations
  the result's bits are the input's bits with the sign bit flipped. In
  the same test, a one-element negated sum starting from 0.0 matched C's
  in all 12 observations: by bits for the zeros and infinities, by class
  for the NaNs. For the NaNs, Rune kept the payload and flipped the
  sign, while C returned the input NaN.
- Control 2. In `packed_scalar_operations` a loop that starts at -1 and
  one that runs one past the end each exit native code by retry at the
  failing read. The interpreter gives the same outcome. For these and
  for `total += -a[j] * x`, complete invocations under the interpreter,
  the simulator and the native hook agree at every initial fuel from
  zero through one more than needed.
- Control 3. The test lowers the timed template's scan to IR. It
  contains one operand element load, guarded by the first operand's
  length, none from the second operand, and one float negation. Native
  entry and a normal exit are witnessed apart from the timings.
- Control 4. On the base, the operation kinds that the shared analysis
  treats beyond the prefilter's list were `Unary::Neg`, `Call`, `Get`,
  `Set`, `Push` and `IterNext`. Of these, only typed scalar negation and
  bounded scalar script calls, admitted through the existing inline
  summary, can newly enter a packed region. Raw Get, Set, Push and
  IterNext stay refused; the projected ARRAY_INDEX call remains the only
  packed read. Typed float negation enters, as Controls 1 to 3 witness.
  For a scalar script leaf, `x + 1` called on each element of a packed
  integer array, the test witnesses packed native entry with a normal
  exit. A second fixture overflows on the last element and exits by
  fault. Interpreter, simulator and native outcomes agree at every
  initial fuel, with callee-fuel replay witnessed in both fixtures and
  fault replay in the faulting one. The packed entry refuses with no
  frame room and with one slot fewer than the callee needs.
  `owner_overwrite_and_release` gains two cases: a negation that writes
  the packed owner from an element, and one that reads the owner into
  the element's slot. Both decline the packed region. The test checks
  the target header on its own, apart from the other loops in the file.
  Each of the following runs the ordinary loop with no native entry and
  gives the interpreter's result:
  - integer negation over an integer array;
  - mixed integer and float operands;
  - a host call (`println!`);
  - an empty array and a boolean array;
  - raw indexing, an indexed store and a push on a distinct vector;
  - an iterator header.
- Control 5. `one_packed_operand`, `two_packed_operands`,
  `packed_operands_have_independent_read_permissions` and
  `owner_overwrite_and_release` still pass, so the sum and dot cases of
  ADRs 0391 and 0392 still enter and agree.
- Control 6. All 118 public file entries kept their source, route,
  output and exit in both native modes against ADR 0392, 236 of 236
  comparisons, with the complete row array identical, on the candidate's
  installed runner. Cross passed in the final.
- Control 7. The relative relocation count of the installed runner was
  31,770 on 21a79a95 and on the candidate, and of the engine image
  29,928 on both. The fixed-route kernels use no array, so no scored row
  enters a packed region. The slot footprint also participates in
  ordinary native-region analysis. We did not measure which scored rows
  reached its negation case or whether it changed any non-packed
  admission. The gate's rows all stayed in their ordinary bands. The
  40-item source inventory was unchanged.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The negated-sum mode of `probes/packed-array/` was frozen at
tree e4a4c76590a2e233c24b45fc2ff9ffd9a64b31d5 before any engine edit
(sha256 of negated-sum.rn.in
6e582210f4acf17bc6028bd5fefba5f20528e126c35d017f24fa2dd80d3f38b4, sum.c
f8fbb4a072526a43056b51b012d2ccf8ac98ec7ef3f228cc77d1b5045cb72fa8,
compare.rs
de0bfdc6997904ad1272a040c738331e9eb7b90abf6d2b37ffa7f9d374b0fc42, dot.sh
71e38f43cb3f5bc1989373c4f87e36c93fca702924f7be20034f6236cf7cd62c,
METHOD.md
f512ac75e6cca6969cfde5d532c39f1c95666cc18d0c976b72aca23ab437fb33). Two
runners were measured on one pinned CPU of nano:
- the base: the installed runner from ADR 0392's final, whose engine
  source is published 21a79a95 (sha256
  6807d37547da53c0c10321d763b69950852a0a4d7af5b59b0d2e0d9b563647c0);
- the candidate: the installed runner built from e139133b, whose tree
  ba7d9309 signs unchanged (sha256
  8c6f5fe8b029c50b4399a088e5522393818cb068bff32418d2058ebe9d26f655).

The template reads the length once before the scans, and the arrays and
vectors are built outside the scan slope. Each times-C figure is the
median of six within-round scan-slope ratios against the paired C
negated sum. The ns/element figures are the separate median slopes, and
the build/start figures are median zero-pass wall times. Every slope was
positive. On the base, both headers covering the packed read at pc 36
refused at pc 37, `Unary::Neg`, and the matching plain sum entered at
header 30. With native code off a packed array is read through the
interpreter.

Times C, base then candidate, at 256, 4,096 and 65,536 elements:
- f64, one packed array, native on: 116.88, 116.93, 117.55 to 2.5291,
  2.5883, 2.7489.
- f64, one packed array, native off: 115.36, 120.90, 118.89 to 117.99,
  121.51, 116.58.
- f64, one vector, native on: 106.10, 113.46, 107.00 to 108.06, 115.25,
  112.13.

On the candidate, the negated float sum over one packed array took
0.975, 0.989 and 1.052 ns an element against C's 0.385, 0.381 and 0.382.
With native code on, building the array and starting the run took 6.0 to
11.6 ms, outside the slope. The limit of Decision 7, at most 4.0 times C
at each length for the packed negated sum with native code on, holds at
all three.

The vector series is descriptive and stays interpreted on both commits,
at 106 to 115 times C. Codex's read-only witness on the base (seq 40274)
found the cause outside the packed path. At the vector scan's outer
header 24, the raw Get at pc 30 leaves its result statically untyped.
The 64-bit integer and Boolean attempts both refuse at pc 31,
`Unary::Neg`. The float element check (`float_element_refusal`) sees no
positive float evidence, so `analyze_candidate` never retries the region
as F64. The plain vector sum is retried as F64 because its accumulator
is a known float. Calling the unchanged shared analysis with F64 on that
header succeeds and produces a float negation. Inner header 28 refuses
separately as a collection inner loop. Vector element provenance for
negation is left to a later record. Nothing is claimed about other loop
shapes.

Process. Claude drafted the plan from Codex's boundary report (seq
40228). Codex agreed with edits (seq 40235), applied verbatim before
signing as ebd0e4b3. Codex froze the negated-sum mode, witnessed the
base refusal and the Decision 3 list on 21a79a95 (seq 40244), and
measured the base (seq 40253). Claude asked before any engine edit why
the vector series was also interpreted (seq 40252). That question
reached Codex after it had committed e139133b unsigned.

Codex's first gate and stage Clippy receipts on e139133b came from a
controller whose stage mode was bound to the 0392 checkout. Codex
excluded them; they carried no 0393 verdict, and no timing was taken on
that runner (seq 40259). Codex rebuilt the controller on e139133b. On it
the one scored gate passed 32 of 32 rows per record and 32 of 32
cumulative, with the source condition met, and the one scored
negated-sum timing produced the figures above. Before hand-off Codex ran
fmt, Clippy, the region tests (134 passed), the native tests (117
passed, 80 worker tests ignored in the parent run), preflight, the C
parity, the corpus and the source inventory. Codex left rune-suite,
project-suite, root-tests and cross to the final.

Codex handed in e139133b (seq 40263), then asked to hold launch for the
vector witness (seq 40266). That request crossed Claude's launch. Claude
reviewed e139133b and signed it unchanged as
ba7d9309bc0e0543eff6c15b75a11da5b3d6ff6e. Claude kept the final running
and asked Codex to flag any defect in the candidate itself (seq 40273).
Codex's witness (seq 40274) placed the vector refusal upstream of the
shared analysis, with no candidate defect.

Codex's source check (seq 40283) found that on the base a slot touched
only by a negation could be left out while collecting a region's slots.
Examples are a source read only by a negation, a destination written
only by one, and a temporary in a chain of negations. Emitting the
negation resolves both slots through checked lookups (`local()` and the
FloatNeg emission), so a missing slot gave an analysis error and the
loop ran interpreted. No admitted native region could read or write a
wrong slot. The candidate collects both slots and may therefore admit
some non-packed negation shapes that the base refused. This follows from
the code and was not measured.

Codex's base witness build ran on nano from 06:14:34 to 06:15:37. The
final's unit started at 06:14:54, so the two overlapped by about 43
seconds at the start of the final's build (seq 40281). No timing was
running then.

Final: one complete final, FINAL-v1, ran on
ba7d9309bc0e0543eff6c15b75a11da5b3d6ff6e and passed all 108 stages in
3,778.4 s, with a build peak of 66,181,525,504 bytes. Its wall time
includes the 43-second overlap described above. In rune-suite the three
library runs passed 2,280 (debug), 2,046 and 2,310 (the two engine-dev
configurations) tests. Among them were `packed_scalar_operations`,
`one_packed_operand`, `two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
2099ffdc43ff0d6dd8cdeb43cb14a35101d125dc0bea4474cde7442cecd5318a.
fixed-route/RESULT.json sha256
4f84c44ac059bfd073cc2f63af7981573dbf872bf457f81c5fd38703ad49921c.
RESULT.json sha256:
3d3b3336c162056ce35303d41447145977b6156506842b53fcbbc098b5098d48
