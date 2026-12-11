# ADR 0437: The strix final's timed waits are not starved by disk writeback

Status: Proposed

Base: published f2577eba (ADR 0436).

## Problem

1. Four of the last six strix complete finals failed in a test
   unrelated to the record, three of them on a 20 s wall-time
   wait; the five finals of ADRs 0430 to 0434 had passed:
   - ADR 0435 FINAL-v1: a bounded `gap_hunt::cmp_ordering`
     child, `receiver/string/equal`, failed, with a
     `tools/final` signals race fixed in that record; that
     receipt's supervisor did not yet record elapsed time.
   - ADR 0436 FINAL-v1: `gap_hunt::iter_adapters` case 47, a
     fresh-engine child, exceeded its 20 s deadline.
   - The writer-hoist record's FINAL-v1 (impl ad2c2086,
     `RESULT.json` SHA-256
     `52c5f0821934b1dbf2c080f559eb2f45d9aa9766f8fe5c9399c1bdc0f0694bcb`):
     two `gap_hunt::cmp_ordering` stock-engine children, started
     milliseconds apart, had used 5 and 4 clock ticks of process
     CPU when their 20 s deadline fired, with the libtest leader
     thread asleep on a futex; each run's total elapsed time was
     65.7 s, and with no firing timestamp the extra 45 s cannot
     be divided among the snapshot, the kill, the wait and the
     drain.
   - Its FINAL-v2 (impl 64e33de4,
     `6a2be8af2d82cf2c270b657b34348dbfdc7de60339ce3fbd9e305b72bad639da`):
     in `final-controls`, two `tools/final/tests/scheduling.rs`
     controls,
     `a_removed_jobserver_watch_fails_the_final_by_name` and
     `a_burst_and_a_return_before_the_block_each_wake_once_enough`,
     ran out of their 20 s fake-scheduler readiness waits.

   ADR 0435 FINAL-v2 and ADR 0436 FINAL-v2 passed. Neither child
   failure reproduced off the final: 110 loaded replays of each
   of four selectors (`cmp_ordering` cases 62 and 131, and
   `iter_adapters` case 47 on the fresh and the stock engine),
   440 in all, on nano under CPU contention and 440 on strix
   beside the memory-pressure fixture, which holds 5 GiB, all
   finished within
   0.26 s. The two scheduling failures were not replayed.
2. Strix's storage stalls during the final. Strix writes to one
   Crucial P3 4 TB NVMe drive (`CT4000P3PSSD8`), a QLC drive,
   with `/` 82% full; the final's builds and scratch are on it.
   That its write cache is exhausted during the final is a
   hypothesis. The ten-minute sysstat samples covering the
   failures show writes of about 70 MiB/s with almost no reads,
   but average request latency of 41 ms then 4.8 s around the
   first failure and 1.77 s with 2,091 requests outstanding
   around the second, 15% of CPU time in iowait, 22 to 28% full
   I/O pressure, up to 7.4 GiB dirty, no swap and no memory
   pressure. Writeback that slow can block any process that
   writes to that filesystem, and the default dirty limits (20%
   and 10% of memory) let gigabytes queue first. These
   measurements support storage contention; they do not show
   that any failed wait was waiting on storage.
3. The evidence is too coarse to prove the link. Sysstat samples
   every ten minutes, the final records no per-stage written
   bytes or pressure, and a timed test's receipt does not say
   when its awaited event happened. A planted blocked file open
   reproduces the stock children's leader futex wait, which
   shows that a leader snapshot cannot tell a storage stall from
   a missed wake. The published deadline snapshot, from ADR
   0436, samples the leader and, under GNU `time`, its timed
   child; an all-thread snapshot with each thread's state, wait
   channel and system call exists only in the unpublished
   writer-hoist commit.
4. ADR 0429 raised overlap, although the five finals after it
   passed: a full-width library run borrows idle outer tokens,
   `shadow` runs in eight parts and `fixed-route` no longer runs
   alone, so more builds and fixtures write at the same time.

## Decision

1. Goal: a strix complete final runs every wall-time wait of its
   stages while the storage stays responsive, so no such wait
   fails because the host's disk writeback stalls. The stage
   set, every check, every tested predicate and every deadline
   stay as they are; widening a deadline is not a fix. A device
   request latency of 100 ms is the engineering target,
   reported, not a limit.
2. Measurement comes first and stays in the final. Each stage
   runs in its own cgroup under the final's, and fixtures that a
   stage launches as separate systemd units are placed or
   attributed under that stage. The final samples, at no more
   than ten-second intervals and with each sample's time: each
   stage's read and write bytes for the drive that holds the
   final's build and scratch directories, named by its device
   number, from `io.stat`, which strix delegates to the final's
   user service and which is the scored source; nano does not
   delegate the `io` controller, so there the receipt records
   process-accounted I/O of the stage's process tree, labeled as
   such and across all devices, from `/proc/<pid>/io`, which
   already includes waited-for children, and marks per-device
   bytes and late writeback unavailable; and each stage's CPU
   and I/O pressure stall totals, which both hosts provide; and
   for that drive and the host, completed requests, request
   time, requests in flight, dirty and writeback memory and host
   I/O pressure. The receipts keep the interval deltas, aligned
   across stages, and each stage's lifetime totals. Writeback of
   a stage's dirty pages can be charged after the stage ends;
   the receipts keep a stage's counters until the run ends and
   state that late writeback is charged to the cgroup that
   dirtied the pages. No root change to the host is needed or
   made.
3. Timed waits record what happened. The bounded-child
   supervisor and the scheduling-control predicates record the
   time the deadline fired and the times of the wake, the kill,
   the exit and the drain, marking an event that did not happen
   as unobserved; the supervisor's deadline snapshot covers
   every thread, with its state, wait channel and system call,
   taken over from the writer-hoist record. Each such report
   names the nearest storage sample and its age, or says that no
   sample is available, as for a test run outside an
   instrumented final. A nearby sample alone does not establish
   why a wait was late.
4. One instrumented diagnostic run of the complete final on the
   published base f2577eba, on strix, comes before any fix. It
   is evidence, not a publication. If it shows a storage stall,
   its receipt fixes a comparable busy window, the same
   workload, host, pool and timed cohort, and the quantity to
   compare, such as the drive's peak write rate or the timed
   cohort's I/O pressure stall, before the fix is built. If it
   shows none, the record stops for a scoped reproduction or, by
   written agreement, lands the measurement alone, and its
   Results leave the cause and the finals' reliability
   unqualified.
5. The fix cuts the final's writes to the drive, or their peak,
   in that window. The implementer chooses it from the
   diagnostic run, for example: keep build outputs or scratch
   that the final deletes anyway in memory-backed storage, stop
   writing duplicate build outputs, or admit write-heavy stages
   under a write budget as well as the token count. Fixtures
   that need a disk-backed file stay on disk. Host settings such
   as the dirty limits, the I/O scheduler or the drive's free
   space need root or the user, are out of scope, and the
   Results report what they would add.
6. Memory stays safe. The final's memory accounting is the
   cgroup that contains every stage, fixture and memory-backed
   scratch directory, with memory-backed files charged once, as
   shared memory in that cgroup. Before a memory-backed
   directory is used, the final reserves its stated budget and
   refuses to start if the reservation would leave less than 24
   GiB of strix's 123 GiB unaccounted; the run's memory peak, so
   counted, stays under that bound, and the existing memory
   events and limits keep their force.
7. Time stays close. The goal is that the candidate's final
   finishes within 10% of the instrumented diagnostic run's wall
   time; it is not a limit. The 5,100 s limit and the build-byte
   limit stay.

## Controls

1. Acceptance: the candidate's complete final passes with every
   original predicate and deadline. When a fix was built, in the
   window of Decision 4 it improves the declared quantity
   against the diagnostic run. On the agreed measurement-only
   branch of Decision 4, the Results record that no qualifying
   window existed and leave the cause and the finals'
   reliability unqualified. The Results report, for both runs,
   the latency, completed requests, requests in flight, pressure
   and the durations of the timed waits. One passing final is
   one observation and is reported as such.
2. Measurement: a stage writes a known non-sparse file with
   `fsync`, in isolation, and is attributed at least that many
   device write bytes within a stated tolerance, while a sibling
   stage that writes nothing is attributed none; a fixture in
   its own unit is attributed to its stage and not counted
   twice; and a required statistics or pressure file that is
   missing or unreadable where its controller is delegated
   refuses the final rather than reporting zero, while a
   readable `io.stat` with no row yet for an idle device reads
   as zero. On nano the fallback has its own controls under its
   own semantics: a known fsynced writer, an idle sibling, and a
   short-lived child and a fixture each counted once.
3. Memory: a run whose memory-backed reservation would break
   Decision 6 is refused before it starts, and the existing
   memory fixtures keep their outcomes.
4. A forced timeout of a scheduling control and of a bounded
   child each records the event times, marks a missing event as
   unobserved and names the nearest storage sample with its age
   or its absence; the bounded child's also captures every
   thread.
5. Every existing final control keeps its outcome.
6. One complete final on strix.
