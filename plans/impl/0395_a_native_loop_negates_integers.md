# Implementation plan 0395: A native loop negates integers

Status: Proposed

Paired ADR: ../adr/0395_a_native_loop_negates_integers.md.

1. Baseline. Add the integer negated-sum mode of Decision 7 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base 2cbaa821, record
   the witnesses of Decision 4, then measure the mode, recording
   the runner's hash, the matching source and the host, and send
   the figures and the classification. If the target header
   already enters, withdraw. If it declines for a different
   reason, report the actual opcode and refusal before editing.
2. Checked integer negation and the controls. Before hand-off
   run fmt, rune-clippy, the library tests of the code changed
   with the native and simulator tests, the gap_hunt lowering
   tests and both stack-boundary tests if lowering changed,
   preflight, the comparison's parity, the corpus in both modes,
   and verify the source inventory against the base. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the integer negated-sum
   timing on the installed runner built from that commit, record
   the source commit and runner SHA-256 with both receipts, and
   hand in that commit. A replacement unsigned candidate
   requires fresh scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: in a region specialization where the operand of `Unary::Neg` is
statically a 64-bit integer, the negation is now a region operation that
produces I64. It lowers to a checked subtraction from zero,
`ssub_overflow`, whose overflow branch leaves native code through the
existing overflow exit at the negation's pc, with the slots and fuel as
they were before the operation. The simulator uses `checked_neg` and
takes the same exit. The rule depends only on the operand's static type
and applies to scalar regions, packed integer arrays and the integer
specialization of an ordinary vector. In `region/mod.rs` the node
`FloatNeg` became `Neg` with an optional retry: a retry marks the
integer form, and none marks the float form, whose typing and lowering
are unchanged. The retry helper that covered the collection operations,
renamed `op_retry`, now also covers integer negation. For the integer
form, if a reaching path can supply the operand from outside the region,
the operand must also be statically I64 at the negation. In the ordinary
vector's I64 attempt over an indexed scan, a negation is still refused
when its operand is MIXED_FLOAT or when the bounded float-use evidence
of ADR 0394 holds. That keeps the refusal site from which the ADR 0394
retry fires, and the condition of that retry did not need restating. A
Boolean collection attempt keeps a statically F64 negation on the float
path. For other negations it requires a statically I64 operand. No
rewrite into subtraction was made: `total += -x` reports the negation's
overflow. The rest of the candidate is tests, the renames in four test
files, and the comparison's integer negated-sum mode. No new opcode,
engine value, payload variant, dependency, audit permission or entry. No
pinned-function source changed.

Controls:
- Control 1. A parity driver ran the committed negated-sum template with
  integer elements `i % 31 - 12` and three passes on the candidate's
  installed runner in both native modes, against the ordered C negated
  sum. At lengths 1, 7, 8, 9, 64 and 65 and at the three timed lengths,
  all 18 of 18 runs printed C's result and exited normally. Every timed
  result in the comparison equaled C's.
- Control 2. The new worker `checked_integer_negation` runs six operand
  cases through a scalar loop, an ordinary vector and a packed integer
  array: zero; MAX then MIN+1; MIN on the first iteration; MIN after a
  safe prefix; MIN with the total at -1; and a representable negation
  whose following addition overflows. For the vector and the packed
  array it also runs a read past the end and a start at -1. The
  interpreter's error carries the negation's location, the addition's
  for the addition overflow, or the read's for the bounds cases, with
  the overflow kind for arithmetic faults. For each fixture, complete
  invocations under the interpreter, the simulator and the native hook
  agree in result or error, location and fuel at every initial fuel from
  zero through one more than suffices, and the region's counters record
  the exit the case takes.
- Control 3. The same worker lowers the timed template's scan to IR. It
  contains one element load and one `ssub_overflow`. A separate
  invocation enters that header and exits normally, apart from the
  timings. The scalar and packed fixtures without a fault each enter and
  exit normally, including the packed case that assigns the integer
  result of `-a[j]` to a local initialized to 0.0.
- Control 4. In the worker's guard cases, the result or error equals the
  interpreter's for an empty vector, `[1, 2.0]`, `[true]`, a vector
  changed through an alias to hold a Boolean beyond the touched index
  before entry, and a loop that stores a Boolean into the vector. The
  scan header is the only loop in each fixture. The empty scan runs zero
  iterations. The mixed, Boolean and alias cases record zero entries and
  a refused tag. The loop that stores a Boolean still builds no region
  on either commit: its I64 refusal moves from the negation at pc 9 to
  the store at pc 14.
- Control 5. `native_float_vector_regions`, which drives
  `negated_scans`, `one_packed_operand`, `two_packed_operands`,
  `packed_operands_have_independent_read_permissions`,
  `owner_overwrite_and_release` and `packed_scalar_operations` pass: the
  vector sum of ADR 0385, the packed sum, dot and negated sum of ADRs
  0391 to 0393, and the negated float vector scans of ADR 0394,
  including its comparison with a float literal and its MIXED_FLOAT-peer
  case, still enter and agree. The packed decline of an integer
  negation, which ADR 0393 tested, was removed because that loop now
  enters (Control 3). Two shapes of ADR 0394 changed route, as confirmed
  under Decision 5 (seq 40434): a bare `-a[j]` and `t = -a[j] * x` with
  an unknown parameter. On the base both declined I64 and Bool at the
  negation at pc 8 of header 4 and built no region. On the candidate
  each builds the guarded I64 collection region and neither requests
  F64. On float input each invocation now attempts entry and fails the
  tag guard, where the base refused at compile time, and the result is
  the interpreter's. On integer input both enter and exit normally, and
  a bare negation of MIN takes the overflow exit once with the
  interpreter's location. `negated_scans` now asserts for these two
  shapes that an I64 region is built, that its counter records a refused
  tag on float input, and that no F64 region exists. At my request (seq
  40446) Codex also traced three more shapes on both commits with the
  same instrumentation (seq 40449). For `for v in a { t += -v; }` the
  base refused Neg at pc 6 in the scalar, iterator I64 and iterator Bool
  attempts. On the candidate, with float elements and t = 0.0 no region
  builds and the result is the interpreter's; with integer elements and
  t = 0 the I64 vector companion builds and enters once with a normal
  exit. `for v in a { t = -v * x; }` with an unknown parameter builds
  the I64 companion on the candidate: integer elements with an integer x
  enter, float elements with a float x record a refused tag, and crossed
  types keep the multiplication's type error and location with no entry.
  A scalar loop negating a statically MIXED_FLOAT value refuses at the
  negation on both commits. None of these attempted F64 on either
  commit, and all eight invocations matched the interpreter. For the
  timed integer header 20, the base tried the scalar specialization
  (refused Get at pc 26), then I64 and Bool, both refused at the
  negation at pc 27, and did not try F64; the candidate's scalar attempt
  refuses the same way and its I64 attempt succeeds. For the timed float
  header 24 of ADR 0394, both commits refuse I64 and Bool at the
  negation at pc 31 and accept F64.
- Control 6. All 118 public file entries kept their routes, outputs and
  exits in both native modes against the corpus record carried since ADR
  0389, 236 of 236 comparisons, on the candidate's installed runner.
  Cross passed in the final.
- Control 7. The relative relocation count of the installed runner went
  from 31,770 on the base to 31,775 on the candidate, and of the engine
  image from 29,928 to 29,933. A separate invocation of the benchmark
  template witnessed native entry and a normal exit at the scan header.
  The IR for that header contains the checked integer negation. The
  fixed-route kernels were measured without per-operation tracing. The
  gate's rows all stayed in their ordinary bands. The 40-item source
  inventory was unchanged.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
cc97736858f37b152f33d3d7710cade6774b9215, the integer negated-sum mode
included, before the base witnesses and before any engine edit; the
candidate's probe tree is the same tree. Two runners were measured on
one pinned CPU of nano:
- the base: the installed runner from ADR 0394's final, whose engine
  source is published 2cbaa821 (sha256
  2d72261bd36a822d5edbbf70f9a10ce4b2d261077a8b61e1bb95fa1266abc107);
- the candidate: the installed runner built from 4a6f6390, whose tree
  acf70bcc signs unchanged (sha256
  3ffe66822743fa840d26e113dbb8722e01a200963397b9e887b6e54f3591e2e4).

The template reads the length once before the scans, starts the total at
integer zero and bounds the elements so that no timed operation
overflows; the arrays and vectors are built outside the scan slope. The
three negated series pair with the C negated sum, and the plain sum with
the C plain sum. Each times-C figure is the median of six within-round
scan-slope ratios. The ns/element figures are the separate median
slopes, and the build/start figures are median zero-pass wall times.
Every slope was positive.

Times C, base then candidate, at 256, 4,096 and 65,536 elements:
- i64 negated, one vector, native on: 182.10, 189.27, 183.25 to 5.5775,
  5.3710, 5.6832.
- i64 negated, one packed array, native off: 213.22, 213.77, 201.17 to
  217.63, 210.36, 201.88.
- i64 negated, one packed array, native on: 200.12, 195.20, 212.44 to
  5.6612, 5.7164, 5.3812.
- i64 plain sum, one vector, native on: 4.5172, 4.5105, 4.3096 to
  4.4829, 4.3176, 4.6115.

On the candidate, the integer negated sum over one vector took 1.147,
1.076 and 1.122 ns an element against C's 0.211, 0.199 and 0.190; on the
base it took 37.2, 38.2 and 36.6 ns. The plain integer sum took 0.855,
0.842 and 0.934 ns on the candidate. With native code on, building the
vector and starting the run took 5.9 to 10.6 ms, outside the slope. The
limit of Decision 8, at most 6.0 times C at each length for the vector
negated sum with native code on, holds at all three. The packed
native-on series, which also became native, is a control.

Process. Codex chose the shape and reported the boundary (seq 40410).
Claude drafted the plan, Codex agreed with edits to Controls 2, 4 and 5
(seq 40417), and Claude applied them verbatim before signing as
e53d24d7. Codex froze the probe tree at 71b09383, recorded the witnesses
of Decision 4 on 2cbaa821 and measured the base (seq 40424). During
implementation Codex reported the two ADR 0394 shapes that now build a
guarded I64 region (seq 40431), and Claude confirmed them under Decision
5 on the condition that the 0394 assertions were narrowed rather than
dropped, that the integer side was tested, and that these Results state
the float-input behavior (seq 40434). Codex recorded both traces (seq
40437). The first gate invocation used a cached controller that pointed
at the ADR 0394 checkout and ended on an existing file there before
recording any score (seq 40441); its receipt is kept. Codex then ran the
one scored gate and the one scored timing with the candidate's own
controller.

Before hand-off Codex ran fmt, rune-clippy, the region tests (135
passed), the native tests (118 passed, worker tests run in their
children), the gap_hunt lowering tests (144 passed), both stack-boundary
tests, preflight, the C parity, the corpus and the source inventory.
Clippy and the scoped Rust tests were repeated with a candidate-only
build target. Codex left rune-suite, project-suite, root-tests and cross
to the final. On the installed runner built from 4a6f6390 the one scored
gate passed 32 of 32 rows per record and 32 of 32 cumulative, with the
source condition met, and the one scored timing produced the figures
above. Codex handed in 4a6f6390 (seq 40443). In review Claude asked for
the iterator and MIXED_FLOAT shapes of Control 5 (seq 40446); Codex
traced them without new scores or edits (seq 40449), and Claude signed
4a6f6390 unchanged as acf70bccdc3b50cbc841ec42471598119d905acf.

Final: one complete final, FINAL-v1, ran on
acf70bccdc3b50cbc841ec42471598119d905acf and passed all 108 stages in
3,811.3 s, with a build peak of 64,546,713,600 bytes. In rune-suite the
three library runs passed 2,282 (debug), 2,046 and 2,312 (the two
engine-dev configurations) tests. Among them were
`checked_integer_negation`, `native_float_vector_regions`,
`negated_vector_hint_follows_only_bounded_straight_line_definitions`,
`packed_scalar_operations`, `one_packed_operand`, `two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
fbcdc914684350db14db3d127dc34a1e48728f0da3eaf764c69de1210146f6d0.
fixed-route/RESULT.json sha256
36f2b011ecc7de85dcfff182d7d056dc28440ba335f8de1fd6b9dd2f63bc2d1d.
RESULT.json sha256:
170f80fd8df5e9c5c6fae46ba198c70b39fc62639c8ec7372a765a65685f1ffc
