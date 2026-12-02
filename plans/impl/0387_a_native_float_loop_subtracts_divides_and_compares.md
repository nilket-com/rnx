# Implementation plan 0387: A native float loop subtracts, divides and compares

Status: Proposed

Paired ADR:
../adr/0387_a_native_float_loop_subtracts_divides_and_compares.md.

1. Baseline. Write the comparison of Decision 7, fix it by hash,
   measure the base on the published runner and send the
   figures. Claude and Codex fix the limit before any candidate
   is measured. The comparison enters the tree unchanged in the
   one implementation commit.
2. The operations of Decisions 1 to 6, and the controls. Before
   hand-off run fmt, rune-clippy, the library tests of the
   region and native code, preflight, the comparison's parity
   and the fixed-route gate. The broad suites, rune-suite,
   project-suite, root-tests and cross, run once, in the final.
   Commit unsigned.
3. Review, signing, one complete final, Results.

## Results

Scope: within the existing eligibility and resource limits of a region,
subtraction, division and negation of proven floats, and the six
comparisons of two proven floats, now run in a native region. This
covers the compound assignments that lower to them, in a scalar loop and
on the elements of the one guarded float vector. A float comparison
yields the existing boolean, which the existing branch consumes. The
region keeps one arithmetic node for floats, which gains subtraction and
division; negation is a new node of its own, and the existing comparison
node carries a flag for float operands. The remainder of floats, the
method `cmp`, an operand that is not a proven float and a slot that is a
float on one path only stay on their present routes. No opcode, engine
value, payload variant, dependency or public route changed.

The audit now admits the Cranelift instructions `fsub`, `fdiv` and
`fneg` on 64-bit floats, and `fcmp` on two 64-bit float operands with
six predicates: equal, not equal, less than, less than or equal, greater
than and greater than or equal. Not equal is Cranelift's
unordered-or-not-equal, which is the interpreter's `!=` on a NaN; the
other five are ordered. The predicate widens to the boolean through the
existing `uextend`. The machine listing check admits the scalar double
divide `divsd` and keeps its other exclusions of mnemonics beginning
with `div` or `idiv`. Integer division keeps its checks.

Decision 7, the comparison: `probes/float-operators/compare.sh` runs two
loops against C built by GCC 15.2.0 at `-O2` with contraction and
reassociation off. The vector loop sums the squared difference of each
element of a pushed vector from a centre chosen by the run-time argument
count, at 256, 4,096 and 65,536 elements with 0, 2^23 and 2^25 element
visits. The scalar loop divides 1.0 by one plus two to the minus 23
while the value is above a threshold, taking 0, 5,814,541 and 11,629,081
divisions. In each of six rounds on one pinned CPU of an i7-14700, each
program's cost per trip is the difference between the two non-zero
windows over the extra trips, and each cell is scored by the median over
rounds of native on over C. The method was fixed by hash before the base
was measured (manifest sha256
a5acd06d0f8588bfb82f0395d013b57f511d86d8ccfd254e321ac4fb6e5445c7). On
the installed runner of ADR 0385's final, whose engine ADR 0386 did not
change, the base scored 113.95, 121.76 and 122.23 times C on the vector
loop, about 50 to 52 ns an element against 0.43, and 15.58 times C on
the scalar loop, 42.88 ns a division against 2.78. Claude and Codex
fixed the limits in writing before any candidate was measured: at most
4.0 times C at each vector length and at most 2.0 on the scalar loop.
The one scored run, on the installed runner of the commit handed for
signing, gave 2.74, 2.68 and 2.65 times C on the vector loop, 1.10, 1.01
and 1.07 ns an element against 0.40, 0.38 and 0.41, and 1.005 times C on
the scalar loop, 2.81 ns a division against 2.79. The near-equal scalar
timing is consistent with each program waiting on a dependent division;
the harness measures slopes, so this is an interpretation, not a
measurement. Every timed window and every parity window printed C's
count and C's value as decoded bits. This is a measurement of two loops;
it claims nothing about other loops.

Controls:
- Control 1. `native_float_operators` takes each of the nine operations
  in a two-trip loop, once on scalars and once on an element of a
  one-element float vector, over ten operand pairs. The pairs are a
  finite value over each zero, positive zero with positive zero,
  negative zero with positive zero, infinity over infinity, negative
  infinity, a subnormal, a NaN with a payload on either side and an
  ordinary pair. At every fuel from zero to one more than the run needs,
  the simulator and native code each equal the interpreter. Results are
  compared bit for bit, except that a NaN made by subtraction or
  division is compared by class; negation's results, payloads included,
  are compared bit for bit. Each loop is shown to enter native code and
  to leave it by its normal exit.
- Control 2. `comparison_exit_frames` builds a loop whose branch takes a
  float greater-than that overwrites its own left operand, enters it
  with an operand that skips the loop and with one that takes it, and
  runs it at each fuel from zero to four on the simulator and on the
  loaded machine code. Each run ends with the specified status,
  position, remaining fuel and frame: the restored float at the header,
  the boolean at the branch and the false result at the exit. The loops
  of Control 1 also end their fuel at every charged instruction.
- Control 3. `operator_pilots` builds both loops of the comparison from
  their committed templates. The scalar loop commits a native region
  containing a float division, the vector loop one containing a float
  subtraction, and each region at the header the existing routes choose
  is entered and left only by its normal exit.
- Control 4. A float remainder, a slot that is a float on one path and
  an integer on the other, and a call to `cmp` each enter no native
  region and give the interpreter's results.
  `float_audit_accepts_only_enrolled_scalar_double_operations` accepts
  the six predicates and refuses the unordered one, a vector divide, a
  32-bit float addition, a fused multiply-add and a square root; the
  audit's refusal of calls is unchanged. The existing integer, boolean
  and float region tests passed in rune-suite in the final.
- Control 5. A parity run of both loops at every window, with native
  code on, with it off and on the old engine, printed C's count and
  value as decoded bits. Codex's pre-sign run compared all 118 public
  file entries in both native modes with their baselines, 236
  comparisons: routes, outputs and exits are unchanged. Cross passed in
  the final.
- Control 6. No scored program of the gate uses the new operations. In
  the final all 16 native-on rows have exactly the base's execution at
  both sizes. Their setup rose by 96 to 1,103 instructions on the W rows
  and by 127 to 1,134 on the T rows, the same at both sizes; the closest
  to its cap is shared_rows W, +203 of 661. All 32 per-record and all 32
  cumulative rows pass under ADR 0386's rule, with no rule of this
  record's own. The gate receipt also keeps the frozen allowances that
  rule replaced: six native-on rows would have failed them, loops W,
  shared_rows W and T, awfy_sieve W, vec_iter_i64 W and vec_iter_bool W.
  The 16 native-off rows have the base's workload counts; their eight T
  dispatch levels rose by 25 instructions. Codex measured the installed
  runner at 31,669 relative relocations on the base and 31,671 on the
  candidate, and the engine image at 29,829 and 29,831. From the
  profiles of the base and the candidate, `analyze_header` is called 3,
  4, 4, 7, 11, 4, 11 and 12 times on fib, loops, numeric_calls,
  shared_rows, sieve, permute, vec_iter_i64 and vec_iter_bool and 7
  times on the float vector case, equal on both. The integer and boolean
  iterator snapshots execute 5,205,280 and 5,605,200 instructions on
  both, the append snapshot 360, and the float vector's commit, indexed
  and snapshot routines 2,616, 1,330 and 2,609, all unchanged.
- Control 7. One complete final.

Process. Before hand-off Codex ran fmt, rune-clippy, the library tests
of the region and native code with the repository's features, preflight,
the comparison's parity and the fixed-route gate, and left rune-suite,
project-suite, root-tests and cross to the final. Two focused test
commands run first without the fixture features failed to compile; the
same tests passed with them. This change was first scored as 0386 under
the frozen setup allowances. Its first scored gate failed seven setup
rows with execution unchanged. One agreed repair took a newly outlined
admission check back inline. The diagnostic after the repair still put
six rows over their frozen allowances. The largest excess was 789
instructions on awfy_sieve W (+1,103 against 314 allowed). The record
was held, and the allowances were replaced by ADR 0386's rule in a
record of its own. The change was then rebased intact and planned as
0388 behind a record on the final's test linking; when that record was
withdrawn, it took 0387, and the plan changed by its number alone. The
first invocation of the gate on the candidate captured the anchor and
then stopped, before any candidate capture or score, because the gate
inputs of the earlier build 335d8906 were still in its target directory.
They were archived, and the gate then ran once, scored, in a fresh
output directory. The scored comparison ran once. Claude signed the tree
Codex handed in, 147ae560, as bcc6c872, and the complete final ran
there.

Final: one complete final, FINAL-v1, ran on
bcc6c8722750fb8daabdc0493b6fee98b1c1c4ab and passed all 108 stages in
3,897.7 s. Notable stages: rune-suite took 1,809.9 s,
file-adapter-parity 893.2 s, cross 712.3 s, production-cli-build 708.8
s, adapter-clippy 433.7 s, polars-inventories 431.4 s and polars-suite
420.3 s. Gate rows passed 32 of 32 per-record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
4cde93c45bdc96239a84fd6e478ef1d33998090aa0e4f545c21189327a238e1a.
fixed-route/RESULT.json sha256
b4d416b32791e86a3e0b9aa108cff525fe5cc043c1c23571032d190a52f2cb2d.
RESULT.json sha256:
23f88764f088387f832603c83e3e33fc8f5d849d7192620406ed17db4b25b6de
