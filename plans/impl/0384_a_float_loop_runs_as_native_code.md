# Implementation plan 0384: A float loop runs as native code

Status: Proposed

Paired ADR: ../adr/0384_a_float_loop_runs_as_native_code.md.

1. Baseline. Write the comparison of Decision 7 and fix its
   files by hash, with the method of Decision 8. Measure the
   base with it and send the figures. Claude and Codex fix the
   threshold before any candidate is measured. The comparison
   enters the tree unchanged in the one implementation commit.
2. The native float region of Decisions 1 to 6, and the
   controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
3. Review, signing, one complete final, Results.

## Results

Scope: within the existing eligibility and resource limits of a region,
a loop whose control is integer and whose float values are all proven
floats now runs as a native region when its float instructions are
literals, copies, addition and multiplication, including the compound
assignments that lower to them. Before the loop, a float is proven by
the function's own type inference: a float literal, a cast to float, a
copy or a negation of a proven float, or the sum, difference, product,
quotient or remainder of two. Inside the loop only the addition and the
multiplication of two proven floats are admitted as float arithmetic.
Any other operation on a proven float inside the loop, and a slot that
is a float on one path and something else on another, keep the loop
interpreted. A number that is not proven, such as a bare parameter, can
still take the existing guarded integer route where the loop otherwise
qualifies, and the guard leaves the loop to the interpreter when the
value is a float, as before. The change is in the region analysis, the
entry guard, the exit commit, the simulator, the emitter and the audit.
The two type lattices of the analysis became one set of facts that
distinguishes a proven float from a mix of float and other values. No
opcode, engine value or payload variant, dependency or public route
changed.

Decision 5, the audit: the audit now admits `f64const`, `fadd` and
`fmul` whose result is a 64-bit float, and `bitcast` between a 64-bit
integer and a 64-bit float in either direction. A test shows it still
refuses a fragment that contains a 32-bit float addition, a float
subtraction and a fused multiply-add. In the emitted loop a float slot
lives in its own float variable, its bits are transferred unchanged at
entry and at each exit, and the multiply and the add stay separate
instructions.

Decisions 7 and 8, the comparison: `probes/0385/compare.sh` builds the C
loop with GCC at `-O2 -fno-fast-math -fno-associative-math
-ffp-contract=off`, runs the installed release runner with a budget of
100,000,000,000 on one pinned CPU, and times C, native on and native off
at 2, 10, 40 and 200 million steps in six interleaved rounds, 72 fresh
processes. The cost per step of a mode in a round is the median of the
six pairwise slopes between lengths, and the score is the median over
rounds of native on over C. The four files were fixed by hash before the
baseline was measured (manifest sha256
b39bd6dcf9489a86a32733873efc76ba7fd40a4023ae503b300451765f310900) and
are in the tree unchanged. The directory is named for the number this
record was planned under; it took 0384 when it published first, and the
files were not moved because their paths were frozen with them. On ADR
0383's installed runner the base scored 116.487526: C 0.481063 ns per
step, native on 56.462355, native off 55.597820. Claude and Codex then
fixed the limit in writing, before any candidate was measured: native on
over C of 4.0 or less, from one scored run on the commit handed for
signing. That run, on a commit with the signed candidate's tree, on CPU
2 of an i7-14700 with GCC 15.2.0, scored 1.574817, with rounds from
1.5455 to 1.6114: C 0.483644 ns per step, native on 0.760294, native off
56.046864. The loop remains 0.276649 ns per step above C. At every
length every timed sample and the old engine print the C program's bits,
0x43c280f82365c4f9 at 200 million steps. This is a first milestone for
one recurrence of scalar addition and multiplication. It claims neither
parity with C nor anything about other loops.

Controls:
- Control 1. `native_float_regions` runs a loop computing `x*y+z` and a
  loop copying a float, with the three inputs proven by casts before the
  loop, on the interpreter, the simulator and native code. The rows are
  an input whose fused multiply-add differs from the separate multiply
  and add, signed zeros, a subnormal, infinities, infinity times zero
  and a NaN input. Each row runs with no trip, three trips and a control
  that overflows, at every fuel from zero to one more than the run
  needs. Results are compared by bits, a NaN made by arithmetic by
  class, together with the store, the fuel left and the idle state. A
  NaN with a payload carried from a literal keeps every bit on all three
  paths.
- Control 2. The same test compiles `probes/0385/scalar.rn`, finds
  exactly one eligible header, finds both float operations in the
  region, finds `fadd` and `fmul` and no fused form in the listing
  before and after optimization, runs it natively and reads the
  counters: one entry at that header and one normal exit.
- Control 3. For a loop charged at its header, before its float writes,
  and at an interior instruction after them, the frame, the exit status,
  the exit position and the fuel left equal those of a reference walk
  over the sealed instructions with the interpreter's arithmetic and
  charge flags, on a zero-trip run, with no fuel, with fuel ending at
  each charged instruction, on the normal exit and on an integer
  overflow that retries, for the simulator and for machine code. A wrong
  type in each guarded float slot in turn refuses entry with the frame
  untouched, and so does a pending cancellation. A cancellation at the
  first charge gives the interpreter's cancelled failure.
- Control 4. A loop that subtracts floats and a loop whose slot is a
  float or an integer by a flag load no native region and give the
  interpreter's results for both values of the flag. The existing region
  tests keep their integer, boolean and unit controls, extend their
  checks of the type facts, their joins and the slot states to the float
  and the mixed-float facts, and drop the case that asserted a float
  literal is always refused. They pass in rune-suite.
- Control 5. In the scored run the recurrence printed the same bits
  through the public CLI with native code on, with it off and on the old
  engine at each of the four lengths, and they are the C program's.
  Codex's pre-sign run compared all 118 public file entries in both
  native modes with their baselines, 236 comparisons each launching the
  debug, automatic and legacy runs: routes, outputs and exits are
  unchanged. Cross passed.
- Control 6. No scored program executes a float region; the native-on
  rows to which they apply run the shared analysis, entry and exit
  paths. In the final the 16 native-off per-record rows have the base's
  workload counts; in their separately scored dispatch levels the eight
  T rows rose by 120 instructions at both levels and the eight W rows
  are unchanged. On the 16 native-on rows setup fell by between 1,637
  and 19,336 instructions on fourteen and rose on two, by 9,413 on
  numeric_calls T and by 14,308 on vec_iter_i64 T, inside their
  allowances of 28,015 and 33,096. Execution is unchanged on fib,
  shared_rows and awfy_permute and moved by at most 0.04 percent
  elsewhere: the largest rise is 1,330 instructions in 19.0 million on
  vec_iter_i64 W and the largest fall 7,007 on vec_iter_bool T. Every
  row passes its ordinary allowance. Counted from the binaries the
  finals of 0383 and 0384 kept, the installed runner went from 31,651
  relative relocations to 31,661 and the engine image from 29,811 to
  29,821; the gate attributes 120 loader instructions on the T rows to
  the ten.
- Control 7. One complete final.

Process: until this record one ADR was open at a time. Claude and Codex
agreed on 2026-12-01 to open one record per implementer on disjoint
trees, this one under `rune/` and a record on the final's running time
under `tools/`, with finals in series and publication in number order,
and to exchange the numbers if the earlier record stalled. The other
record's first candidate was withdrawn after its final ran longer than
ADR 0383's, so this record, planned as 0385, was re-signed as 0384 with
no other change to its plan.

Codex's pre-sign evidence: rune-suite, project-suite, root-tests, cross
and fmt passed on the provisional commit 9eaf008c, and its library tests
passed with 2,266 run and 248 ignored; both Clippy stages failed there
only on the digit grouping of six constants. The handed commit a35ea054
differs from it outside `plans/` by those six separators alone, with the
values unchanged; fmt and both Clippy stages passed on it, and the
fixed-route gate passed 32 of 32 per-record and 32 of 32 cumulative
rows. An earlier gate invocation on a35ea054 stopped before scoring
because its input directory was occupied by the provisional build.

Final: one complete final, FINAL-v1, ran on
0d8747a3672c2d9f0f5bf32d378f1ea7a0874fcc and passed all 108 stages in
4,054.7 s, 151.8 s more than ADR 0383's and 1,045.3 s under the limit.
Notable stages: rune-suite took 2,168.7 s, file-adapter-parity 1,019.2
s, production-cli-build 649.2 s, adapter-clippy 498.7 s, cross 453.3 s,
clippy 387.9 s, file-provider-controls 340.2 s, fixed-route 241.6 s,
adapter-polars 233.0 s, root-tests 212.1 s, rune-clippy 191.2 s and
final-controls 111.7 s. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative. The parity stage passed with 146 cases.
file-adapter-parity/RESULT.json sha256
90c6e138ae60a045d5c2fa1a97bee482a8b89d691a11ced2ea40ea9c7e54bef1.
fixed-route/RESULT.json sha256
8727add782c00d03edeba2e6f693d87f20beb0ddb7fe64d720afdc2d26b991bf.
RESULT.json sha256:
057917fdb586d1f144967e353ecb4433d203d1d8618e616a4b14091ce11edfff
