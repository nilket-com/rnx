# Implementation plan 0385: A native loop reads floats from a vector

Status: Proposed

Paired ADR:
../adr/0385_a_native_loop_reads_floats_from_a_vector.md.

1. Window. Add the longer timing window of Decision 8 to the
   frozen comparison, fix it by hash, measure the base on the
   published runner and send the figures. The comparison enters
   the tree in the one implementation commit.
2. The float element of Decisions 1 to 7, the gate rule of
   Decision 10, and the controls. Before hand-off run fmt,
   rune-clippy, the library tests of the region and native code,
   the gate's own tests, preflight, the comparison's parity and
   the fixed-route gate, once. The broad suites, rune-suite,
   project-suite, root-tests and cross, run once, in the final.
   Commit unsigned.
3. Review, signing, one complete final, Results.

Native setup levels v1 delta sha256: 371b3416759132f9617ee42365332f64e61e35628df00e9ca103a5c7b54664c1

## Results

Scope: within the existing eligibility and resource limits of a region,
a loop that reads a plain vector whose elements are all 64-bit floats
now runs as a native region, by index and by iteration, in the loop
shapes the integer and boolean routes already admitted. An element read
from the guarded vector is a float inside the region, and the float
arithmetic is ADR 0384's: literals, copies, addition and multiplication.
Assignment of a float to an element and a push of a float are admitted
in the existing shapes. The float attempt follows the failed integer and
boolean attempts, and only when the boolean attempt was refused for a
type at an instruction with float evidence: a stored or pushed value
that the function's own types prove a float, or an addition or a
multiplication with an operand that is a float or may be one. A vector
with a non-float element refuses the float specialization, and an
integer or a boolean vector can still run natively by its own route. A
subtraction or a comparison on an element, and a loop that only moves
untyped values with nothing proven a float, stay interpreted, the last
as it does for booleans today. The routines that snapshot, copy and
commit integer and boolean vectors are unchanged; the float element has
routines of its own in two new files, selected outside the element loops
for the snapshot and commit operations. The private native snapshot
holds 64-bit integer cells that carry the floats' bits and are
reinterpreted only where arithmetic uses them, while the source vector
still holds float values, so the audit admits no new instruction. No
opcode, engine value or payload variant, dependency or public route
changed.

Decision 8, the comparison: `probes/packed-array/compare.sh` builds a
vector by pushing scalars, sums it by index inside a pass loop, and
times the same sum in C built by GCC 15.2.0 at `-O2` with ordered
addition. For this record it runs 0, 2^23 and 2^25 element visits at
256, 4,096 and 65,536 elements in six rounds on one pinned CPU of an
i7-14700, takes the scan cost of each program in a round from the
difference between the two non-zero counts, and scores each length by
the median over rounds of native on over C. The method was fixed by hash
before any candidate was measured (manifest sha256
1d82a9c247261261ff7d0ef8ae6f1b0c5304c6d8aef0606e438e5d691a0d70cf). On
ADR 0384's installed runner the base scored 91.04, 100.34 and 92.84
times C at the three lengths, about 38 ns an element against 0.39 to
0.41. The limit, fixed in writing before the measurement, was 4.0 at
each length. The scored run on the commit handed for signing gave 2.05,
2.13 and 2.00: 0.79, 0.85 and 0.76 ns an element against 0.39. An
earlier run, on a commit with the same engine code before the hand-in
changed, gave 2.08, 2.13 and 1.90; it is reported because the candidate
was rebuilt after it, for the reason under Process. Only native on and C
are timed in the six rounds; native off and the old engine are parity
runs. Every timed sum and every parity result equals the C program's as
decoded bits. This is a first milestone for one loop over one vector. It
claims neither parity with C nor anything about loops over two vectors.

Decision 10, the bent rule: by agreement of Claude and Codex, written
into the plan before the candidate was measured and confirmed by the
user, the setup phase of the native-on per-record rows was held to the
gate's per-record limit of 5 per mille of each row's own setup on the
base, in place of each row's frozen allowance, which on the five rows
whose verdict changed is 11 to 314 instructions. The rule is the policy
kind `native_setup_levels_v1`. It applies only when the candidate's
parent is a signed plan that changes documents alone on the published
base 4ddf70e2 and carries one line with the sha256 of the candidate's
whole change apart from the Markdown files directly in the two plans
directories; that line is in this plan. The receipt records the base,
the plan, the digest and the candidate, keeps the ordinary verdict
beside the special one for every row, and is checked again on
revalidation. Execution rows, native-off rows, every growth axis, the
cumulative rows and the loader's own limit were scored by their ordinary
rules.

Controls:
- Control 1. `native_float_vector_regions` compares the interpreter, the
  simulator and native code on six loops: a read, an identity multiply
  and a write back of each element; an indexed sum of doubled elements;
  a sum by iteration; an assignment through one name read through an
  alias; a push; and an indexed sum of a one-element vector run past its
  end. Each takes both zeros, a subnormal, both infinities, a NaN with a
  payload and an ordinary value as its varying element, and runs at
  every fuel from zero to one more than the run needs, with results
  compared by bits and a NaN made by arithmetic by class.
- Control 2. The same test builds the comparison's script from its
  committed template, finds three headers, and shows that the region at
  the pass loop's header contains a float element read and a float
  addition, compiles, is entered once and leaves once by the normal
  exit. A single loop over a float vector does the same at its own
  header.
- Control 3. Vectors with a boolean in the first, the middle and the
  last position, and a float vector whose loop subtracts, enter no
  native region and give the interpreter's results. An empty vector
  gives the interpreter's result. A function that stores an untyped
  argument into each element enters no native region. The existing
  integer and boolean vector tests pass unchanged in rune-suite.
- Control 4. `float_snapshot_refusals_leave_frame_and_vector_intact`
  takes a loop that doubles each element in place, attempts entry with a
  cancellation pending and with no scratch budget, and runs the body
  once with its exit record then corrupted. Each is refused with the
  frame equal to its state before, and the vector still holds its NaN
  payload and its signed zero bit for bit. The differential loops of
  Control 1 cover the index past the end, fuel ending at each charge,
  and the vector read through an alias.
- Control 5. The scored run's sums with native code on, and a separate
  parity run with it on, with it off and on the old engine, are the same
  at each length and count and equal C's as decoded bits. Codex's
  pre-sign run compared all 118 public file entries in both native modes
  with their baselines, 236 comparisons: routes, outputs and exits are
  unchanged. Cross passed in the final.
- Control 6. No scored program reads a float vector. In the final the 16
  native-off per-record rows have the base's workload counts, and their
  eight T dispatch levels rose by 95 instructions at both levels. On the
  16 native-on rows execution is unchanged on ten; at the larger size it
  rose by 40 instructions on the two sieve rows, by 310 on the two
  integer iterator rows and by 430 on the two boolean iterator rows,
  each far inside its band. Setup moved by between -166 and +2,644
  instructions. Twenty-seven of the 32 per-record rows pass their
  ordinary allowances. The five that pass by the rule of Decision 10
  alone, with the change, the frozen allowance and the cap: shared_rows
  W +129, 37, 661; shared_rows T +224, 11, 4,351; awfy_sieve W +2,549,
  314, 75,734; vec_iter_i64 W +304, 233, 45,811; vec_iter_bool W +889,
  199, 41,650. All 32 cumulative rows pass by their ordinary rule.
  Counted from the binaries the finals of 0384 and 0385 kept, the
  installed runner went from 31,661 relative relocations to 31,669 and
  the engine image from 29,821 to 29,829.
- Control 7. The gate's own tests score a row under the rule and show
  that it fails when a setup change exceeds the cap, when the loader
  exceeds its budget, when an execution axis fails, when the setup
  growth axis fails and when whole growth fails, and that a native-off
  row is left as it was. A second test builds a signed plan and a
  candidate in a scratch repository and shows the rule accepted for
  them, refused for another base and for a changed blob, and a receipt
  altered after scoring failing the replay check. Codex also ran the
  built controller's revalidation over a final wrapping the real gate
  receipt: it passed, and failed once the bound candidate in the proof
  was replaced.
- Control 8. From the profiles of the candidate and the base at the
  larger size, the integer iterator snapshot executes 5,205,280
  instructions on both, 13.01 an element, the boolean one 5,605,200 on
  both, 14.01 an element, and the sieve's indexed snapshot 350,400 on
  both. `analyze_header` is called 7 times on shared_rows and 3 on fib
  on both, and `preds` 145 and 93 times. Three earlier candidates added
  the float element inside the shared routines and failed the ordinary
  gate unsigned: the first on 13 per-record and 7 cumulative rows, the
  second on 11 and 3, the third on 6 and none, the last with the sieve's
  execution 1.9 percent over the base.
- Control 9. One complete final.

Process. Before hand-off Codex ran fmt, rune-clippy, the region and
native library tests, the final tool's own tests, preflight, the
comparison's parity and the fixed-route gate, and left rune-suite,
project-suite, root-tests and cross to the final. Claude and Codex
agreed that change on 2026-12-02: over ADRs 0375 to 0384 the repeats of
the broad suites before hand-off had caught nothing the final would not.
This record was planned as 0386 behind a record on the final's running
time and took 0385 when it was ready first; the plan changed by its
number alone. Before the first gate run an existing test of the final's
tool, which expected a closed pipe to report at once, failed for Codex
in a parallel run beside the new gate tests. The first gate and the
first timing ran on the unsigned d6c4ca31 (gate receipt sha256
8f4ddca3ab0a8dfd5bb111686faf1f6334c305cf23d731b2ab7886e63e2d2cfe,
installed runner
7c13d30c41c91a97602874c6e89b48d87c3c1a1f23218446de8e47a193901410). After
that gate the fix written for the other record was carried here by one
test hunk. That and the new number replaced the pin, so the plan was
re-signed, and before signing the gate ran again on the unsigned
4d3abaf0 with every count equal to the first run's (receipt
44646941972db625308e7bff34def3b419ff5b81300bcf296383448e6e5fe63f). Its
installed runner,
9f0f7b609bd73037cd7127288386d09999afa673abe1ca14705a2334cbc37213,
differed by hash from the one first timed, with the engine's code
section identical, so the comparison was run once more on it, and that
run is the scored one. Claude signed that tree as f8e52815, and the
complete final ran there.

Final: one complete final, FINAL-v1, ran on
f8e52815f5f5c38fbf7e7f090df9f9709062c7b0 and passed all 108 stages in
3,927.7 s, 127.0 s less than ADR 0384's and 1,172.3 s under the limit,
with the verdict native_setup_levels_v1. Notable stages: rune-suite took
1,840.5 s, file-adapter-parity 886.4 s, production-cli-build 781.7 s,
cross 752.7 s, adapter-clippy 443.6 s, file-provider-controls 395.3 s,
clippy 294.3 s, fixed-route 242.3 s, rune-clippy 188.1 s, root-tests
186.8 s, adapter-polars 178.3 s and final-controls 152.8 s. Gate rows
passed 32 of 32 per-record and 32 of 32 cumulative. The parity stage
passed with 146 cases. file-adapter-parity/RESULT.json sha256
b22219126f5aea1b38eedfb58df0a3751d1fdebc984a1c21c9910bf7c0167d7d.
fixed-route/RESULT.json sha256
c98ba12d219835a7ab27c8bd20bb28efbfcbdf5de4e970bcd2256f1ba89fbfbd.
RESULT.json sha256:
1434e6a345eb99f5a1f795df997aada03be6cbacbe73bb251f5e10368ec5c090
