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
