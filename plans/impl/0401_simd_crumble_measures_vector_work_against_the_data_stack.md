# Implementation plan 0401: SIMD crumble measures vector work against the data stack

Status: Proposed

Paired ADR:
../adr/0401_simd_crumble_measures_vector_work_against_the_data_stack.md.

1. The primitive group. The harness of Decisions 3 and 4 ran on
   strix before this plan was signed, against the release runner
   built from published a02a15e6 (sha256
   e5dca8dfe8185163fd12b2be86242e257525915585a244fc818d76746adbad17),
   with five rounds: RESULT.json sha256
   79fb000be78180e103924e1d63fad83805ee23d4350865bec9977804faf1d772.
   Its files had sha256 run.py 5c4f8f09, contender.py 6d15e280,
   vector.c e1211c7f, requirements.txt 25cdd734 and README.md
   b807e2c0. That run.py keyed samples by pass count alone, so a
   1M cell with k equal to 1 would have mixed throughput and
   first-result samples. Its RESULT.json shows the smallest k at
   1M was 3 and every sample key holds exactly five samples, so
   no collision occurred. Commit those files with the
   sample-identity correction of Decision 3, keep the run under
   its original source hashes, and record both sets of hashes in
   the report. Label the primitive timings by their original
   observations: AXPY by its final sum, the fused map by one
   changing lane per pass and cumsum by its last lane. Add the
   untimed full-output parity control of Control 1 for the three
   array-writing kernels. Label the C SIMD build as SIMD-enabled
   unless the report gives the compiler's vectorization evidence
   for each kernel, and label the polars Boolean count as a
   repeatedly reused Series whose bitmap count may be cached.
   Add the native-entry witness of Control 4 for each rnx cell.
2. The pipeline group. Add the workload, strategies and
   contenders of Decision 5 with Controls 3 and 4, pin the added
   libraries, run it on strix against the same runner, and add
   it to the report.
3. Claude implements both steps in rnx-bench and Codex reviews
   them. The README gains a SIMD crumble section linking the
   report; the source-to-completion matrix is unchanged.
4. The checks of Decision 8, Results in the rnx implementation
   plan, and publication of both repositories.

## Results

Scope: SIMD crumble is a separate harness in rnx-bench,
`scripts/simd_crumble/`, with its first dated report,
`results/simd-crumble-2026-12-04.md`, and a README section that links
it; the source-to-completion matrix is unchanged. Both groups were
measured on strix, CPU 4, against the release runner built from
published a02a15e6 (sha256
e5dca8dfe8185163fd12b2be86242e257525915585a244fc818d76746adbad17). This
record changes no rnx code.

Controls:
- Control 1. Every timed count, total or checksum equaled scalar C's at
  the same pass count. The primitive timings carry their original
  observations, as Step 1 specifies: AXPY's final sum, one changing lane
  per pass for the multiply-add map and the final lane per pass for
  cumsum; timed C also adds a full-array memory barrier per pass. A
  separate untimed control compared the complete final arrays of `axpy`,
  `fused` and `cumsum` at 1,000 and 4,099 elements after three passes
  with scalar C for all nine primitive contenders: 54 cells, all equal
  (receipt sha256
  b1724d412c88299aa9551828b034ff275e349d132e4204fe90597c0f6c6f5543, from
  the committed harness). An earlier run of the same control also found
  54 equal cells (sha256
  294b9832a1284683b692c4866d4ab378dc4fa1714ee7df7752d666cac7a99d0c); its
  receipt was deleted in host cleanup before it was archived, so the
  rerun is the receipt of record.
- Control 2. Every per-element and per-row figure is the median of five
  within-round slopes, and no median is nonpositive. The primitive run
  keyed samples by pass count alone; its smallest k at 1M elements was 3
  and every key holds five samples, so no throughput and first-result
  samples mixed. The committed harness keys samples by round and
  purpose.
- Control 3. The six C pipeline strategies gave the same count and total
  for each selectivity and length, with both compiler settings: at 4,096
  rows and threshold 50, 4,112 rows and 5,061.25, and at every timed
  cell the value of scalar C's fused loop.
- Control 4. Instrumented native-entry witnesses on a02a15e6, outside
  the timed runs (seq 40949 and 40964). Primitive group: `sum`, `dot`,
  `count` and `filtered` enter native code once and exit normally; the
  update loops of `axpy`, `fused` and `cumsum` are interpreted, AXPY
  refused first at a read that mixes packed and ordinary storage,
  `fused` and `cumsum` at the ordinary vector Set. Pipeline group: `rnx
  fused` and `rnx element` compile to the execution core, but their
  loops run interpreted, refused when the native region reaches a third
  packed array; the three crumb sources and the whole-column source fall
  back to the legacy engine, because the execution core's frontend
  refuses a packed array passed to a user function (Variable, at the
  call of `sel_lt`). The report labels every rnx row with its route.
- Control 5. The checks of Decision 8 follow under Final.

Primitive group, ns per element at 1M elements:
- rnx: sum 0.713, dot 1.09, count 1.28, filtered 1.00, axpy 57.6, fused
  70.0, cumsum 43.0.
- numpy: 0.137, 0.154, 0.0236, 1.84, 0.490, 0.749, 1.54.
- polars: 0.0879, 0.402, 0.000559, 0.369, 0.630, 0.712, 2.28.
- plain Python: 3.34, 17.5, 1.22, 10.6, 26.5, 25.7, 16.0.
- C scalar: 0.353, 0.361, 0.176, 0.353, 0.374, 0.393, 0.363.
- C SIMD-enabled: 0.102, 0.197, 0.176, 0.108, 0.242, 0.324, 0.361.

The native reductions hold 0.7 to 1.3 ns at every size: 1.4 to 3.2 times
scalar C for the float reductions and about 7 times for the Boolean
count. At 1,000 elements, where each library call's overhead stays in,
the four native reductions are faster than pyarrow and pandas, three of
them are faster than plain Python, and the Boolean count is 1.27 ns
against plain Python's 1.26; the filtered sum is also faster than
numpy's (1.03 against 2.80). At 1M elements the interpreted
array-writing loops take 43 to 70 ns, slower than CPython list
comprehensions and 28 to 118 times numpy; at 65,536 elements AXPY is
about 262 times numpy. The one-pass `sum` at 1M elements takes 205.6 ms
for rnx against 49.1 ms for numpy, including process startup, input
preparation and teardown. Polars has the sub-picosecond Boolean count
cells; Polars and PyArrow both reuse one input across passes, so their
counts are not a fresh scan of each value.

Pipeline group, ns per input row at 10M rows, about 5% then about 50%
selected:
- C scalar: element 1.79 and 3.79; crumb128 1.36 and 1.62; crumb1024
  1.05 and 1.62; crumb8192 1.01 and 1.78; column 1.46 and 3.10; fused
  1.18 and 2.80.
- C SIMD-enabled: element 1.70 and 3.82; crumb128 1.41 and 1.62;
  crumb1024 1.03 and 1.52; crumb8192 0.992 and 1.65; column 1.45 and
  2.72; fused 1.17 and 2.71.
- rnx: fused 35.6 and 76.5; native off fused 34.6 and 75.8; element 62.7
  and 133; crumb128 to column 158 to 165 and 437 to 441.
- Python 17.4 and 31.7; numpy 2.62 and 9.61; numexpr, the
  masked-expression comparator `sum(where(s < t, x*y + 0.5*x - y,
  0.0))`, whose result parity does not show that rejected rows skip the
  arithmetic, 4.33 and 8.21; pyarrow 1.56 and 4.98; pandas 2.13 and
  9.11; polars eager 1.11 and 3.57, lazy 0.837 and 1.67, streaming 0.832
  and 1.65; DuckDB 1.78 and 2.47.
- rnx Column (Polars adapter): unavailable. The prepared column
  interface maps equal-length inputs to one row-preserving output. It
  cannot carry a selection into downstream arithmetic and reduction
  within the same crumb pipeline, so this contender is unavailable for
  this workload.

The six controlled C strategies apply the selection before the
arithmetic in source; compare them within a build. At about 50%
selected, the SIMD-enabled C build took 0.93 ns per input row with
1,024-row crumbs and 2.56 ns with the fused loop at 1M rows. At 10M rows
the same build took 1.52 ns with 28,672 bytes of live crumb scratch,
2.72 ns with 280,000,000 bytes of live whole-column scratch, and 2.71 ns
fused. These are complete-strategy timings. They do not isolate branch
mispredictions or gather costs. Across the four inputs, Polars lazy was
at most about 26% slower than the fastest C crumb, and streaming at most
about 31% slower; both were faster at 10M rows with about 5% selected.
The rnx rows measure what rnx runs today: an interpreted fused loop and,
for the crumb and whole-column sources, the legacy engine.

What the measurements say for later records: the array-writing kernels
are the largest gap in the primitive group, and their first step is the
indexed assignment of ADR 0402; a native region reads at most two packed
arrays; and a packed array cannot yet be passed to a user function in
the execution core.

Process. The user asked for a vectorized comparison with numpy, pyarrow,
pandas and polars as a standing progress table, kept apart from the
source-to-completion matrix, named it SIMD crumble, explained the crumb
as X100's vector, smaller than a morsel, named the crumbler, and asked
that this record define the terms. Codex agreed to renumber, this record
as 0401 and packed assignment as 0402, and to a plans-only check in
place of a complete final (seq 40930 and 40933). Claude drafted the
plan; Codex's four edits (seq 40940) were applied verbatim, and the plan
was signed. Codex agreed to defer the rnx Column row (seq 40955), and
the plan was re-signed as 9fc21111 with that wording in Decision 5,
replacing the unpublished a9a1547f. Claude implemented both groups in
rnx-bench, `plan: adr 0401 simd crumble` 23dd3b44 and `impl: adr 0401
simd crumble` e9d0320f; Codex supplied the native-entry witnesses. The
rnx-bench data hygiene check passes on e9d0320f.

Final: by agreement between Claude and Codex this plans-only record did
not run a complete final. In its place, on the exact signed commit,
commit-discipline, which is `ci/preflight.py`, and
`ci/commit_subjects.py` pass in a fresh clone. The ADR 0400 complete
final it inherits, FINAL-v1 on 4ac2a0799761e4c46eeb2743453daef5abfd82d1,
whose tree b137fbf0 is the tested 1468b193's, was revalidated: status
PASS, a complete final eligible for publication, RESULT.json sha256
b3bdf366a9c89b08506e0b43009ad143c2d5811c456eba5b4b60d9459a4dc404. The
diffs of this commit from published a02a15e6 and from tested 4ac2a079
touch only `plans/`. The successor validator and the gate publication
index are unchanged. Primitive receipt RESULT.json sha256
79fb000be78180e103924e1d63fad83805ee23d4350865bec9977804faf1d772;
pipeline receipt RESULT.json sha256
53247e2b5bd6aefc3d2dd7222a4430d2d376b04f1429e5ffc0574dfabcda6868.
