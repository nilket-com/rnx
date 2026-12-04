Run `compare.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU [on|off]` with the workspace Rust toolchain on a quiet Linux host. Keep the binary digest, matching source revision, compiler settings, raw samples and generated scripts with the receipt.

At 256, 4,096 and 65,536 elements, build one vector by pushing scalars into an empty vector. Run zero scans, then two nonzero scan counts totaling 262,144 and 1,048,576 visits respectively. The running sum carries across passes. The boolean sum counts true values. Compare every scalar result with the C program as signed integer bits or binary64 bits after decimal round-trip. Run once per native mode (default off) in separate receipt directories. Confirm the requested execution route outside the timed samples. C runs with ordered floating-point addition, a buffer observation barrier once per pass, and a monotonic clock around the scans alone. The C boolean buffer uses ordinary C bools.

Pin the driver and children to one CPU. In each of six rounds rotate scan counts and alternate which implementation runs first. The zero-scan Rune process time includes startup, compilation, building the input, output and teardown. Estimate scan time per element from the difference between the two nonzero counts in the same round, divided by the difference in visits. Report the median across rounds. The Rust accounting probe replays the same Vec construction through the execution store and reports its live payload charge and separate bookkeeping growth. It verifies complete payload release.

On the candidate, repeat Vec and measure packed reads by replacing the scan receiver with a packed snapshot created once before the pass loop. To measure conversion separately, build the source once, repeat each conversion at different counts, observe every destination length and release it before the next conversion. For unpacking, pack the input once before timing repeated unpacks. Use the same within-round slope and report time per conversion, including release, separately from indexed reads.

For the native float vector decision, append `on baseline` on the published base,
`on parity` for an unscored parity check, or `on score` for the single
candidate score. These modes use the same float input and sum with 0, 2^23
and 2^25 visits, and check each output against C on both execution modes and
forced legacy. The score at each length is the median of the six within-round
ratios of execution to C scan slopes. A nonpositive slope invalidates the long
measurement. All three medians must be at most 4.0. The baseline only reports
these ratios. Region entry is established separately by an execution test.

Run `array-comparison.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU` for the packed owner. The short Vec scan and the Array scan use the same C comparison and pass counts. The Array is packed once before scanning. The pack and unpack cases observe the length of each destination, drop the destination on leaving the loop body, and report the median difference in elapsed time per extra conversion. Each unpack case builds its source Array before the loop. The storage table measures the actual Store charge with the source still rooted and after release. All timings from these short windows are descriptive. Nonpositive within-round slopes indicate insufficient resolution.

Use `dot.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU baseline|score`
for the two-input comparison. Pack two distinct inputs once before the passes.
The ordinary-vector comparison uses the same values and loop. The signed
bound is the first input's length. Take the three lengths, six paired rotating
rounds, and the zero, 2^23 and 2^25 visit counts of the long window. Both
inputs are observed by C once per pass. All timed outputs must equal the
corresponding ordered C result as decoded bits. All paired slopes must be
positive. Report all three routes against C. In score mode only packed f64
with native code on has a speed limit, 4.0 at each length.

Pass a final `sum` argument to `dot.sh` for the single-input comparison.
The signed loop bound is read once from the receiver. The six series use the
same long window, paired slopes and acceptance rule as the dot comparison.
Compile the same C source in its one-input sum mode for all three routes.

The `negated` mode uses the sum protocol for f64 only. The loop adds
each negated element to the running total in order. It compares the
packed native-off and native-on scans and the native-on vector scan
with the same C expression. Only the packed native-on ratio is scored.

Use `vec-score negated` for ADR 0394. It applies the 4.0 limit to the
native-on Vec series at each length. Both packed series are controls.

Use `baseline i64-negated` and `vec-score i64-negated` for ADR 0395.
Apply the six-round long window to signed integers with the same bounded
inputs at all three lengths. Compare the ordinary Vec/on and packed
Array/off and Array/on negated sums with C compiled with NEGATED_SUM.
Compare the plain Vec/on sum with the same C source built without that
define. Only Vec/on negated is scored, at most 6.0 times C at each length.

Use `length.sh RUNNER MATCHING_SOURCE NEW_RECEIPT CPU sources|baseline|score [BASE_RECEIPT]`
for the single-owner condition-length decision. Sources mode emits the exact programs for
the separate admission witnesses. Each timed pair compares the bare length condition
with an explicitly hoisted signed length. Check both and the adjacent cast with native
code off and on against C at nine lengths. Time three primary rows (plain Vec/f64 and
Vec/i64, negated packed/f64) and one unscored plain packed/f64 control. At each timed
length use 0, 2^23 and 2^25 visits. Each of six rounds uses a different permutation of
the three pass counts. At each count use a different permutation of the three actors
on each round. Keep raw times and result bits. Compare the positive within-round scan
slopes of condition/hoisted, condition/C and hoisted/C and report the median of each
ratio. The candidate's condition/hoisted limit is 1.25. Its hoisted/C limit is 1.15
times the published base's hoisted/C median for the matching primary cell.

### Two ordinary vectors (ADR 0397)

Run `vec-dot.sh RUNNER SOURCE_TREE RECEIPT CPU baseline`, or use `score BASE_RECEIPT` for the candidate. The two Vec spellings, hoisted packed dot and ordered C dot share the ADR 0391 inputs and arithmetic. The adjacent cast is a parity and entry control. All Rune measurements in the scored series request native execution. Parity also runs native-off. The three lengths, six orders of pass count, actor order in each block, and the score arithmetic are frozen in vec_dot.rs. For each length n, k = 2^23/n. Retain elapsed time and checksum at 0, k and 4k passes; divide the 4k minus k time by 3kn for the scan slope. Form each ratio within a round before taking the median. C reports its internal ordered scan duration. Rune uses whole-process wall time differenced across pass counts. Neither slope measures the cost of acquiring the two tagged views. The separate unscored entry diagnostic counts actual tagged-pair entries and measures their validation boundary on the same inputs; when the base never enters, record zero entries and no entry time.

### Packed Boolean count (ADR 0398)

Run `bit-count.sh RUNNER SOURCE_TREE NEW_RECEIPT CPU sources|baseline|score [BASE_RECEIPT]`.
The four Boolean actors are packed/on, Vec/on, scalar bitmap C and byte-Boolean C.
The numeric stability pairs are the ADR 0392 packed/on and C hoisted sums.
Use the six pass and actor orders from vec_dot.rs, filtering that actor order to
the first two actors for a numeric pair. At each length set k = 2^23/n. Sample
0, k and 4k passes and divide the difference between the last two durations by
3kn. Preserve all samples, require positive slopes and equal checksums, and take
the median of the six within-round ratios. C times the scan internally. Rune
uses differenced whole-process wall time. Record each C loop's disassembly and
GCC vectorization report. Only the bitmap count function disables vectorization.

The three primary length cells each require packed/on divided by Vec/on at most
1.25 and packed/on divided by scalar bitmap C at most 8.0. For stability the
Vec/on to byte-Boolean C ratio and each packed numeric to same-kind C ratio may
each grow to at most 1.15 times its matching base ratio. Entry acquisition is
measured separately with actual entry counts. Parity uses three passes in both
native modes, including partial final bytes and six Boolean input patterns.

### Two packed arrays with the length in the condition (ADR 0399)

Use `vec-dot.sh --packed-condition RUNNER MATCHING_SOURCE NEW_RECEIPT CPU
sources|parity|baseline|score [BASE_RECEIPT]`. The three timed actors are
hoisted packed dot, in-condition packed dot and ordered C dot. Use the same
inputs, lengths, pass orders and sweep as the two-Vec comparison. Keep the
first three actor indices from each order, with C at index two. Compile the
C dot with contraction disabled. Parity covers both packed forms and the
adjacent signed cast at nine lengths with three passes in both native modes.
Collect region entry counters separately from the scan timings.

At each length score the median of six within-round slope ratios. The
condition over hoisted limit is 1.25 and the condition over C limits are 5.0
for f64 and 9.0 for i64. The candidate's hoisted over C ratio may be at most
1.15 times the corresponding ratio from the published baseline. All timed
checksums must match C and every slope must be positive.

### Boolean Vec with the length in the condition (ADR 0400)

Use `bit-count.sh --vec-condition RUNNER MATCHING_SOURCE NEW_RECEIPT CPU
sources|parity|baseline|score [BASE_RECEIPT]`. Time the bare condition,
the hoisted Vec form and the ordered byte-Boolean C count. The adjacent
cast and packed Boolean forms are parity and admission controls. The
bare and cast sources omit the unused hoisted length. Keep the inputs,
lengths, pass orders and scan-slope method of ADR 0398, filtering the
actor orders to indices 0 through 2. Compile the C parity reference
separately, with the six matching patterns selected before the scan.

At each timed length, score the median of six within-round ratios. Bare
over hoisted must be at most 1.25 and bare over byte-Boolean C at most
6.0. Hoisted over C must be at most 1.15 times the matching published
baseline. Require positive slopes and matching checksums. Use the one-
and three-pass sources for separate acquisition diagnostics.
