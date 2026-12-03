# Implementation plan 0391: A native loop reads two packed arrays

Status: Proposed

Paired ADR:
../adr/0391_a_native_loop_reads_two_packed_arrays.md.

1. Baseline. Extend `probes/packed-array/` with the dot mode of
   Decision 8: a two-input Rune template and a C dot product
   with contraction off and both inputs observed. Fix its
   sources and method by hash before any other edit. Measure it
   on the published base a706dbdf, recording the runner's hash,
   the matching source and the host, and send the figures.
2. The two-array read of Decisions 1 to 7, the controls, and the
   candidate's comparison. Before hand-off run fmt, rune-clippy,
   the library tests of the code changed (including the lowering
   gap tests and both stack-boundary tests, since lowering
   changes), the native and simulator tests, preflight, the
   comparison's parity and the fixed-route gate, and verify the
   inventory against the base and any exact transition confirmed
   under Decision 7. The broad suites, rune-suite,
   project-suite, root-tests and cross, run once, in the final.
   Commit unsigned.
3. Review, signing, one complete final, Results.

## Results

Scope: in a plain file on the new engine, a native region now admits a
loop whose body reads two packed arrays by index, both of 64-bit
integers or both of 64-bit floats, and combines the elements with the
scalar arithmetic native regions already admit. Region analysis maps
each `ARRAY_INDEX` call with two arguments onto its indexed read and
recognizes each read on its own, so the dot product and `sum += a[i] -
b[i]` take the same path. The two receivers may appear only as the
receiver of such a read; any other use in the region, its outputs
included, and any third array refuse the region. The element type is
chosen from the constructor that feeds the binding. It is only a hint:
at entry the region resolves both handles once, as shared views of the
store's own buffers, and declines entry if either is empty, boolean or
of the wrong type. A declined entry runs the ordinary loop. Native code
receives the two views as read-only base and length pairs through a
separately sealed six-argument entry, and the borrows end before the
scalar results are validated and committed. No new opcode, engine value,
payload variant, dependency or pinned-function source changed.

Controls:
- Control 1. `child_packed_reads` and `float_edges` compare the native
  run with the interpreter. The committed dot probe compares the timed
  outputs with C. A separate scratch parity driver checked 18 cases on
  a004a860's installed runner in each of native-off and native-on, for
  36/36 comparisons. The cases cover lengths 1, 7, 8, 9, 64 and 65 for
  both element types, one array read twice, a longer second array,
  signed zeros, infinities, a NaN, and an input whose result differs
  between a separate multiply and add and a fused one. Every timed
  result equaled C's as decoded bits.
- Control 2. The child cases cover a shorter second array, a loop to n +
  1, a loop that starts at -1, and two integer overflows after a valid
  prefix. Each exits by retry at the failing read or operation, and the
  interpreter gives the same failure kind, fields and span, with the
  same earlier effects.
- Control 3. For each small fixture, complete invocations under the
  interpreter, the simulator and the native hook run at every initial
  fuel from zero through one more than needed. At every fuel value the
  complete invocations agree on the typed return value or error
  (including location and call chain), remaining fuel, executor idle
  state and final store state. The fixtures witness native entries and
  the expected normal or retry exits.
- Control 4. `guards` shows that an empty first or second array, mixed
  element types, boolean arrays, a third array, a conversion and a host
  call each run the ordinary loop with the interpreter's result and no
  native entry. A source file cannot express a write to or a release of
  an array receiver, because the file compiler refuses it first. So
  `owner_overwrite_and_release` compiles an admitted dot loop, copies
  its lowered function through a test-only builder hook, and patches the
  instruction immediately after the last array read to overwrite or
  release each receiver in turn. Each of the four variants is refused at
  the planted instruction and matches the interpreter, while the
  unmodified copy is admitted.
- Control 5. `packed_operands_have_independent_read_permissions`: for
  each operand the test builds an IR fixture using the production packed
  signature. The audit admits a load guarded by that operand's own
  length and refuses a crossed length, an address using the raw index,
  or a store through the operand.
- Control 6. The timed template enters its scan natively with both loads
  and exits normally. Both loads and a normal exit are also witnessed
  for `sum += a[i] - b[i]` and for two local names bound to one array,
  and at the native boundary both views point at the arrays' actual
  buffers. All 118 public file entries kept their routes, outputs and
  exits in both native modes, 236 of 236 comparisons. Cross passed in
  the final.
- Control 7. The fixed-route kernels use no array, so no scored row
  enters the packed specialization; native-enabled analysis and lowering
  run as before. The relative relocation count of the installed runner
  went from 31,766 on a706dbdf to 31,770, and of the engine image from
  29,924 to 29,928.
- Control 8. The comparison follows.
- Control 9. One complete final.

Comparison. The dot mode of `probes/packed-array/` was frozen at tree
596b713c01c4039bce06c33521e614db57138a78 before any engine edit (sha256
of dot.sh
0ef8149528ad58e54af209960550a36584dd2cd274bdb222d97dc73cb99318f7,
dot.rn.in
e0261f6105eb3ffe75b3d41774184156797a31049c380d72fff17c199a1fa0bd,
compare.rs
be5e7e4292016cbf324beb672aee7606d9c836b3d1def2d2bf6a676e10e1eb27). The
base was measured on the published a706dbdf (installed runner sha256
be7145a43c207bb8751df4f6dce228e6f0fb35bda3dd292960e97035ddccd529) and
the candidate on a004a860 (installed runner sha256
a50667e6638308a796eb809a64045e0b8b607119f9169c2038e8e5e0feacca6c), on
one pinned CPU of nano. Each figure is the median of six within-round
ratios of scan time to the paired C scan, every slope was positive, and
the arrays were built outside the scans. With native code off a packed
array is read through the interpreter.

Times C, base then candidate, at 256, 4,096 and 65,536 elements:
- f64, two packed arrays, native on: 138.80, 144.08, 140.83 to 3.0016,
  2.9489, 3.2503.
- f64, two packed arrays, native off: 144.15, 145.83, 138.71 to 141.53,
  140.59, 141.93.
- f64, two vectors, native on: 105.33, 112.12, 114.05 to 108.72, 111.47,
  108.11.
- i64, two packed arrays, native on: 232.78, 170.09, 194.69 to 6.5772,
  5.1300, 5.6424.
- i64, two packed arrays, native off: 231.57, 178.26, 167.17 to 218.02,
  170.40, 189.15.
- i64, two vectors, native on: 166.80, 130.12, 146.45 to 163.35, 133.86,
  138.01.

On the candidate, the float dot over two packed arrays took 1.156, 1.143
and 1.235 ns an element against C's 0.385, 0.382 and 0.381, and the
integer dot 1.372, 1.376 and 1.459 ns against 0.205, 0.267 and 0.254.
The limit of Decision 9, at most 4.0 times C for the float dot at each
length, holds at all three. The integer figures are descriptive: the C
program does not check for overflow and Rune does. Two vectors are still
read through the interpreter. This is a first milestone for one loop
shape; nothing is claimed about other loops.

Process. Codex sent the boundary report from a706dbdf (seq 40043),
Claude drafted the plan, and Codex agreed with edits (seq 40050), all
applied before signing as 8833b345. Codex froze the comparison, measured
the base (seq 40063), and handed in 2c9ea3fd. On it the gate passed 32
of 32 rows per record and 32 of 32 cumulative, and the float dot
measured 3.2289, 3.2530 and 2.9646 times C. Claude's review held it for
one item: the overwrite-and-release control existed only as a scratch
patch. Codex committed it as a004a860, which changes only a builder hook
compiled into tests, the test file and these Results. Claude allowed
score carry first for byte-identical installed runners, then also for
differences confined to the embedded identifiers. The installed .text
and .rela.dyn differed outside those identifiers. The engine .text and
relocation sections matched. The cause remains open. So nothing carried.
The first fresh launch captured the anchor and built the record pair,
then stopped with EEXIST before candidate row capture or scoring,
because retained gate inputs from the earlier checkout were in its path.
One subsequent gate and one dot timing scored a004a860 afresh. The
figures above are a004a860's. Claude signed it as
7ba1dbe664042d07bf465c17bf831395104f8de4 and ran one complete final.

Final: one complete final, FINAL-v1, ran on
7ba1dbe664042d07bf465c17bf831395104f8de4 and passed all 108 stages in
3,690.5 s, with a build peak of 64,573,550,592 bytes. In rune-suite the
three library runs passed 2,278 (debug), 2,046 and 2,308 (the two
engine-dev configurations) tests, among them `two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
9762df761cc14d577dbfd3fc6981b99c4ceeef6e41926dd879685c8440344b01.
fixed-route/RESULT.json sha256
ebf39d54f3bd0eb1b1a5a605af25b2ab8ad2e47bbda79c2b78b350dfece30028.
RESULT.json sha256:
6d7ed773976fb4abf7c385e6e0a4f4a961a55446e1c7efbae2f289a21147688a
