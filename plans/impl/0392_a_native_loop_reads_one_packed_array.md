# Implementation plan 0392: A native loop reads one packed array

Status: Proposed

Paired ADR: ../adr/0392_a_native_loop_reads_one_packed_array.md.

1. Baseline. Add the sum mode of Decision 5 to
   `probes/packed-array/`. Fix its sources and method by hash
   before any other edit. Measure it on the published base
   d1330911, recording the runner's hash, the matching source
   and the host, and send the figures.
2. The single-site read of Decisions 1 to 4, the controls, and
   the candidate's comparison. Before hand-off run fmt,
   rune-clippy, the library tests of the code changed with the
   native and simulator tests, preflight, the comparison's
   parity and the fixed-route gate, and verify the inventory
   against the base and any exact transition confirmed under
   Decision 4. The broad suites, rune-suite, project-suite,
   root-tests and cross, run once, in the final. Run the scoped
   checks and commit the complete candidate unsigned, including
   its controls. Run the scored gate and sum timing on the
   installed runner built from that commit; record the source
   commit and runner SHA-256 with both receipts. Hand in that
   commit. A replacement unsigned candidate requires fresh
   scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: in a plain file on the new engine, a native region now admits a
loop that reads one packed array of 64-bit integers or 64-bit floats,
with one read site or more. Region analysis previously counted read
sites and refused a region with fewer than two; it now requires at least
one packed owner. A single owner is passed as the same read-only view in
both operand positions of ADR 0391's sealed six-argument entry, so the
entry, its signature, the audit's permissions and every rule of ADR 0391
on operands, entry, failures, fuel and float semantics are unchanged. An
empty or boolean array declines entry and runs the ordinary loop. The
engine change is the analyzer's admission condition; the rest of the
candidate is a test-only load counter, tests and the probe's sum mode.
No new opcode, engine value, payload variant, dependency, audit
permission or pinned-function source changed.

Controls:
- Control 1. A scratch parity driver ran on e20e29e3's installed runner
  in native-off and native-on modes, beside an ordered C sum: the
  committed sum template at six lengths, 1, 7, 8, 9, 64 and 65, for both
  element types, plus five separate float edge fixtures with positive
  and negative zeros, both infinities, and a NaN produced by adding
  opposite infinities. All 34 of 34 comparisons passed, integers exactly
  and floats as decoded bits (the NaN as a NaN). At the three timed
  lengths every timed result in all six series equaled C's as decoded
  bits.
- Control 2. `one_packed_operand` runs a loop that starts at -1, a loop
  to n + 1 and an integer overflow after a valid prefix over one packed
  array. Each exits native code by retry at the failing read or
  operation, and the interpreter gives the same failure kind, fields and
  span.
- Control 3. For those fixtures, `sum += a[j]` and `sum += a[j] * 3`,
  complete invocations under the interpreter, the simulator and the
  native hook agree at every initial fuel from zero through one more
  than needed, on the typed return value or error, remaining fuel and
  store state, and the fixtures witness native entry with the expected
  normal or retry exits.
- Control 4. For each numeric element type, the test lowers the timed
  template's scan and counts operand element loads in the lowered IR,
  excluding the scalar frame and exit record: one load, guarded by the
  first operand's length, and none from the second operand. Native entry
  and a normal exit are witnessed for the timed sum and for `sum += a[j]
  * 3`. The guard cases exercised by `two_packed_operands` show that an
  empty array and a boolean array run the ordinary loop with the
  interpreter's result and no native entry. `two_packed_operands`,
  `packed_operands_have_independent_read_permissions` and
  `owner_overwrite_and_release` still pass, so the two-array cases of
  ADR 0391 still enter natively and agree.
- Control 5. All 118 public file entries kept their source, route,
  output and exit in both native modes against ADR 0391, 236 of 236
  comparisons, on e20e29e3's installed runner. Cross passed in the
  final.
- Control 6. The fixed-route kernels use no array, so no scored row
  enters the packed specialization. The relative relocation count of the
  installed runner was 31,770 on d1330911 and on the candidate, and of
  the engine image 29,928 on both. The 40-item source inventory was
  unchanged.
- Control 7. The comparison follows.
- Control 8. One complete final.

Comparison. The sum mode of `probes/packed-array/` was frozen at tree
b9d15681dbe62cde953616c54e575b6471f4f349 before any engine edit (sha256
of sum.rn.in
4c7a01744cdb31ad049e36970111b15e649fe18ddf39c1faf989dbf92cda96d9, dot.sh
e49f1590f5c76da4b9f471e809e89a3e8119aa3b13f35079b17faab4679d7c9b,
compare.rs
0fb4ec634bcd9e46fa822c508773fcd31c803d490b5d7d4c46f9294770e8c6bc, sum.c
3160fcfdb883cb5a408a59e63f2eb74a34eccd8530043bbd00b4cb15d003cc96). The
base was measured on published d1330911 (installed runner sha256
5d06a3faae5fef5734f5739939cb06387d88435214bd9f2dbfb685fb3f21a33e) and
the candidate on e20e29e3 (installed runner sha256
ba55b2dacbae3fd07aa2b443c5f206b77cd3128aa6e61daebb5a5c0b13a297c5), on
one pinned CPU of nano. The template reads the length once before the
scans and the arrays and vectors are built outside the scan slope. Each
times-C figure is the median of six within-round scan-slope ratios
against the paired C sum. The ns/element figures are the separate median
slopes, and the build/start figures are median zero-pass wall times.
Every slope was positive. With native code off a packed array is read
through the interpreter.

Times C, base then candidate, at 256, 4,096 and 65,536 elements:
- f64, one packed array, native on: 108.26, 109.95, 108.83 to 2.0616,
  2.0158, 2.0433.
- f64, one packed array, native off: 106.79, 108.25, 105.06 to 102.56,
  111.85, 108.06.
- f64, one vector, native on: 2.1527, 1.9811, 2.0729 to 2.0412, 1.9814,
  2.0073.
- i64, one packed array, native on: 191.07, 180.47, 178.06 to 4.6159,
  4.2458, 4.0526.
- i64, one packed array, native off: 191.22, 182.50, 189.69 to 180.64,
  187.31, 189.70.
- i64, one vector, native on: 4.3775, 4.3641, 4.5427 to 4.6880, 4.3082,
  4.2611.

On the candidate, the float sum over one packed array took 0.869, 0.766
and 0.827 ns an element against C's 0.422, 0.381 and 0.396, and the
integer sum 0.906, 0.871 and 0.842 ns against 0.198, 0.205 and 0.202.
With native code on, building the array and starting the run took 6.3 to
12.0 ms, outside the slope. The limit of Decision 6, at most 4.0 times C
for the float sum at each length, holds at all three. At these three
lengths the native packed and vector sums had similar scan times for
each numeric type. ADR 0385 added the float-vector path; the
integer-vector path already existed. The integer figures are
descriptive: the C program does not check for overflow and Rune does.
Boolean arrays are still read through the interpreter. Nothing is
claimed about other loop shapes.

Process. Codex sent the ranked boundary report from d1330911 (seq
40146), Claude drafted the plan, and Codex agreed with three edits (seq
40153), all applied before signing as a1ec9fee. Codex froze the sum mode
and measured the base (seq 40166), then committed the complete
candidate, e20e29e3, unsigned. On it the one scored gate passed 32 of 32
rows per record and 32 of 32 cumulative, and the one scored sum timing
produced the figures above; two scratch wrapper lookups stopped before
timing began. Before hand-off Codex ran fmt, four Clippy configurations,
the scoped native and region tests, preflight, the C parity and the
corpus, and left rune-suite, project-suite, root-tests and cross to the
final. Claude reviewed e20e29e3 and signed it unchanged as
bd471fea6048d2a6bf37ffa46a1eed8e4f450bc0. Nano then had 142.85 GB free,
below the final's launch floor of 151.15 GB. Codex retired its 72
worktrees for published records after verifying an archive bundle of
them, which left 266.9 GB free. Claude ran one complete final.

Final: one complete final, FINAL-v1, ran on
bd471fea6048d2a6bf37ffa46a1eed8e4f450bc0 and passed all 108 stages in
3,707.3 s, with a build peak of 64,539,496,448 bytes. In rune-suite the
three library runs passed 2,279 (debug), 2,046 and 2,309 (the two
engine-dev configurations) tests, among them `one_packed_operand`,
`two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests, including
the guard cases exercised by `two_packed_operands`. Gate rows passed 32
of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
f6b66205af0bc8d8745432aad6f203eb6fd7f62d33ebaf0ef3a6bebb041ea464.
fixed-route/RESULT.json sha256
04df60563026fafb32489a53fc9fbed9fbddaaf47cfc98b5124e15f2b35ec6d6.
RESULT.json sha256:
800d84ef2618970abcf24c3e83c2a8105bfa49c75e930d364c2b1deeaaae8f4d
