# Implementation plan 0394: A native loop negates float vector elements

Status: Proposed

Paired ADR:
../adr/0394_a_native_loop_negates_float_vector_elements.md.

1. Baseline. Add the vector selector of Decision 6 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base 977b6901, record
   the witnesses of Decision 3, then measure the mode, recording
   the runner's hash, the matching source and the host, and send
   the figures and the classification. If the target header
   already enters, withdraw. If it declines for a different
   reason, report the actual opcode and refusal before editing.
2. The evidence search of Decisions 1 and 2 and the controls.
   Before hand-off run fmt, rune-clippy, the library tests of
   the code changed with the native and simulator tests, the
   gap_hunt lowering tests and both stack-boundary tests if
   lowering changed, preflight, the comparison's parity, the
   corpus in both modes, and verify the source inventory against
   the base. Rune-suite, project-suite, root-tests and cross run
   once, in the final. Commit the complete candidate unsigned,
   including its controls. Run the scored gate and the
   negated-sum timing on the installed runner built from that
   commit, record the source commit and runner SHA-256 with both
   receipts, and hand in that commit. A replacement unsigned
   candidate requires fresh scores for both.
3. Review, signing, one complete final, Results.

## Results

Scope: in a plain file on the new engine, an ordinary single-receiver
indexed vector region whose integer and Boolean attempts both refuse at
the same `Unary::Neg` now gets one more reason to try the existing F64
specialization. `analyze_candidate` keeps the receiver of the Get, Set
or Push whose operation refusal starts the collection path, and the pc
of the integer type refusal. When the Boolean refusal is a type refusal
at that same pc, `negated_element_hint` looks at most eight raw
instructions back from the negation, along straight fall-through edges,
through unambiguous copies and operations that do not touch the traced
slot, for a raw Get from that receiver into the negated value. It then
looks at most eight forward for a float arithmetic or comparison
operation that uses the result, whose other operand is distinct and is
F64 or MIXED_FLOAT in the static facts at that operation. Any other
instruction, split, join or edge ends the search without evidence. A
match only retries F64. The F64 analysis, its typing and the entry check
of every vector element are unchanged. The engine change is in
`region/mod.rs`: the helper `independent_scalar_op`, the receiver and pc
capture, and `negated_element_hint`. The rest of the candidate is tests,
a test helper renamed from `packed_load_counts` to `element_load_counts`
that also accepts the single-vector ABI, and the probe's `vec-score`
selector. No new opcode, engine value, payload variant, dependency,
audit permission, entry or pinned-function source changed.

Controls:
- Control 1. A parity driver ran on the candidate's installed runner in
  native-off and native-on modes, beside an ordered C negated sum. It
  ran the committed negated-sum template over a vector at lengths 1, 7,
  8, 9, 64 and 65, plus five separate vector fixtures: positive and
  negative zeros, both infinities, and a NaN produced by opposite
  infinities. All 22 of 22 comparisons passed, finite results and signed
  zeros as decoded bits and the NaN by class. At the three timed lengths
  every timed result in all three series equaled C's as decoded bits. A
  separate worker ran a one-element vector negated sum from 0.0 under
  the interpreter and natively, with native entry and a normal exit, for
  both zeros, both infinities and NaNs of either sign with payloads
  0x1234 and 0x5678. All 12 of 12 observations matched C, by bits for
  the zeros and infinities and by class for the NaNs. For the NaNs, Rune
  kept the payload and flipped the sign, while C returned the input NaN.
  In vector_differential the existing payload NaN is negative
  (0xfff8_0000_0000_0042); the new input is its positive counterpart,
  -nan.
- Control 2. `vector_differential` gains a loop that runs one past the
  end, one that starts at -1, and `t += -a[j] * 2.5`. Each enters native
  code, and for every input, complete invocations under the interpreter,
  the simulator and the native hook agree at every initial fuel from
  zero through one more than needed.
- Control 3. `negated_scans` lowers the timed template's scan over a
  vector to IR. It contains one element load and one float negation.
  Native entry and a normal exit are witnessed apart from the timings.
  The second shape, `if -a[j] < 0.0 { total += 1.0; }`, whose negated
  element reaches a comparison, is checked the same way and also enters
  once with a normal exit.
- Control 4. In `negated_scans`, each of these runs the ordinary loop
  with no native entry and gives the interpreter's result: an integer
  vector, a Boolean vector, `[1.0, true]`, a vector changed through an
  alias to hold a Boolean beyond the touched index before entry, a loop
  that stores a Boolean into the vector, and a bare negation with no
  float use. A NON_FLOAT_TOP peer, `t = -a[j] * x` with an untyped
  argument, gives no evidence: the retry does not fire and no region
  counter appears. A MIXED_FLOAT peer in a non-accumulating operation,
  `t = -a[j] * m` over `[1.0, true]`, retries F64, and the entry check
  declines the vector, recorded as a refused tag. The `[1.0, true]`
  vectors and the alias case also record a refused tag. The region test
  `negated_vector_hint_follows_only_bounded_straight_line_definitions`
  exercises the search itself. Seven padding instructions on both sides
  find the read and the use; eight before the negation, or eight after
  it, do not. Copies with the source released after its last use are
  followed. An overwrite of the read's slot before the negation, a
  release of the negated value before its use, a branch that can bypass
  the padding into the negation, and a branch that can bypass it into
  the use give no evidence. A read from another receiver gives none.
- Control 5. On the published base, the timed scan header 24 refused
  both I64 and Bool at the negation at pc 31, F64 was not attempted, and
  the header did not enter. On the candidate the same header refuses I64
  and Bool at pc 31, the search then runs at pc 31, finds the
  accumulator at pc 33 (MIXED_FLOAT, slot 5), and retries F64. A
  separate invocation with the pass count reduced from 32,768 to three
  enters that header once and exits normally. For the comparison with
  0.0 the base made the same refusal; on the candidate the search finds
  the exact F64 literal peer at pc 34 and retries F64, and a separate
  invocation with the pass count reduced to three enters that header
  once and exits normally. For the bare negation the search runs after
  the same refusal, finds no use, and the header keeps its base refusal.
  The comparison of two untyped reads refuses I64 at pc 24 and Bool at
  the less-than at pc 32 on both commits; the refusals are at different
  pcs, so the search does not run. For the script call the I64
  collection attempt returns CollectionSlot at pc 31 on both commits.
  Analysis stops there before the Boolean attempt or the new search.
  None of the five fixtures entered the scan header on the base.
- Control 6. `native_float_vector_regions`, which drives the vector sum
  of ADR 0385 and the new vector cases, `one_packed_operand`,
  `two_packed_operands`,
  `packed_operands_have_independent_read_permissions`,
  `owner_overwrite_and_release` and `packed_scalar_operations` pass, so
  the vector sum and the packed sum, dot and negated sum of ADRs 0391 to
  0393 still enter and agree.
- Control 7. All 118 public file entries kept their source, route,
  output and exit in both native modes against the corpus record carried
  since ADR 0389, 236 of 236 comparisons, on the candidate's installed
  runner. Cross passed in the final.
- Control 8. The relative relocation count of the installed runner was
  31,770 on 977b6901 and on the candidate, and of the engine image
  29,928 on both. The new search runs during region analysis, only after
  a matching indexed vector refusal; we did not instrument whether any
  scored row reached it. The runtime entry guards, element loads and
  negation execution are existing code. The gate's rows all stayed in
  their ordinary bands. The 40-item source inventory was unchanged.
- Control 9. The comparison follows.
- Control 10. One complete final.

Comparison. The probe tree `probes/packed-array/` was frozen at
a6de49c182d95c27bc376fe50768fb6e63e60ccd, the `vec-score` selector
included, before the base witnesses and before any engine edit; the
candidate's probe tree is the same tree. Two runners were measured on
one pinned CPU of nano:
- the base: the installed runner from ADR 0393's final, whose engine
  source is published 977b6901 (sha256
  2a9910f4d5281da82173b06ad95948a76624f993e8e31aea3957e030327bb8b1);
- the candidate: the installed runner built from 3064b4c5, whose tree
  276a6027 signs unchanged (sha256
  5c58d6f5ce62659497f263ec8e15a0a67a341ff88aa713c5aaf4aba0326def06).

The template reads the length once before the scans, and the arrays and
vectors are built outside the scan slope. Each times-C figure is the
median of six within-round scan-slope ratios against the paired C
negated sum. The ns/element figures are the separate median slopes, and
the build/start figures are median zero-pass wall times. Every slope was
positive.

Times C, base then candidate, at 256, 4,096 and 65,536 elements:
- f64, one vector, native on: 103.52, 105.26, 116.00 to 2.6118, 2.5086,
  2.5635.
- f64, one packed array, native off: 117.06, 128.96, 121.72 to 124.52,
  128.53, 119.45.
- f64, one packed array, native on: 2.6371, 2.5178, 2.5051 to 2.5944,
  2.5271, 2.5844.

On the candidate, the negated float sum over one vector took 1.064,
0.967 and 1.001 ns an element against C's 0.424, 0.386 and 0.393; on the
base it took 45.3, 45.3 and 45.2 ns. With native code on, building the
vector and starting the run took 6.0 to 11.6 ms, outside the slope. The
limit of Decision 7, at most 4.0 times C at each length for the vector
negated sum with native code on, holds at all three. The packed series
are controls and stay where ADR 0393 left them.

Process. Claude drafted the plan from Codex's boundary report and Codex
agreed with edits (seq 40320), applied verbatim before signing as
6ecbeec0. Codex froze the probe tree, recorded the witnesses of Decision
3 on 977b6901 and measured the base (seq 40333). Codex's first
implementation required the other operand to be exactly F64, the wording
Codex had proposed at seq 40320. The native control caught that this
excluded the timed sum: after the loop-carried join, the accumulator at
pc 33 is MIXED_FLOAT. An instrumented twin of that rule showed the
comparison with 0.0 entering and the timed sum still refusing. Codex
held before scoring (seq 40337) and proposed an accumulator-only
exception. Claude proposed the evidence standard the existing retry
already applies at a refusing instruction, F64 or MIXED_FLOAT, with
NON_FLOAT_TOP insufficient (seq 40339). Codex agreed (seq 40344), and
Claude re-signed the plan with that D1 sentence and two Control 4
sentences as 371f2c9c, replacing 6ecbeec0 (seq 40347). The frozen probe
tree and the base measurements carried over unchanged. No score was
taken before the amendment.

Before hand-off Codex ran fmt, Clippy in four configurations, the region
tests (135 passed), the native tests (117 passed, 80 worker tests
ignored in the parent run), preflight with the candidate's contents on
the signed plan, the C parity, the edge worker, the corpus and the
source inventory. Codex left rune-suite, project-suite, root-tests and
cross to the final. On the installed runner built from 3064b4c5 the one
scored gate passed 32 of 32 rows per record and 32 of 32 cumulative,
with the source condition met, and the one scored timing produced the
figures above. Codex handed in 3064b4c5 (seq 40369). Claude reviewed it
and signed it unchanged as 276a6027220bf8102e6d96f5e48cee7063294de9.

In the same window Gemini shipped chatd ADR 0016 in the separate chatd
repository. Its tests and release build on nano wrote their files from
08:13:20 to 08:13:50 and the daemon restarted at 08:13:51. That was
after Codex's hand-in at 08:12:58, which followed the end of all its
nano jobs, and before the final's unit started at 08:14:18. Nothing
overlapped the gate, the timing or the final.

Final: one complete final, FINAL-v1, ran on
276a6027220bf8102e6d96f5e48cee7063294de9 and passed all 108 stages in
3,798.5 s, with a build peak of 64,527,667,200 bytes. In rune-suite the
three library runs passed 2,281 (debug), 2,046 and 2,311 (the two
engine-dev configurations) tests. Among them were
`negated_vector_hint_follows_only_bounded_straight_line_definitions`,
`native_float_vector_regions`, `packed_scalar_operations`,
`one_packed_operand`, `two_packed_operands`,
`packed_operands_have_independent_read_permissions`,
`owner_overwrite_and_release` and both stack-boundary tests. Gate rows
passed 32 of 32 per record and 32 of 32 cumulative.
file-adapter-parity/RESULT.json sha256
da002edc24cec862fbde14f03abcdf9c34b64f0f81bec823676d71d0e9dd072c.
fixed-route/RESULT.json sha256
5786476bdecfcec3d6cddb6e373c9ebe6fb9da23c6552ef16bc0ddf06c86bca8.
RESULT.json sha256:
430bbfea2f0c996295b64437f105f31d7479f7faa9b62fab9c9688f2a573d871
