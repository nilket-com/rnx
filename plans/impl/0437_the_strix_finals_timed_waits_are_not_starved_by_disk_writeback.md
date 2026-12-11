# Implementation plan 0437: The strix final's timed waits are not starved by disk writeback

Status: Proposed

Paired ADR:
../adr/0437_the_strix_finals_timed_waits_are_not_starved_by_disk_writeback.md.

1. Measurement. On nano, add the per-stage cgroups, the storage
   series and the timed-wait records of Decisions 2 and 3, with
   the controls of Controls 2 and 4, quality mode and the scoped
   stages green first (ADR 0426). Add no Python file to rnx.
   Send the change and its controls.
2. Diagnostic run. After review, run the complete final once on
   strix with the measurement applied to the published base
   f2577eba, as a diagnostic, not a publication. Send its stage
   table of interval write bytes and pressure, the storage
   series, the stages writing during each latency rise, and the
   comparable window and quantity proposed under Decision 4.
   Stop and report if the run cannot attribute the writes or
   shows no stall.
3. On the mitigation branch, the fix of Decision 5, chosen from
   step 2 and agreed in writing before it is built, with the
   memory accounting of Decision 6 and the controls of Controls
   3 and 5; on the agreed measurement-only branch, step 1's
   change alone, with Controls 2, 4 and 5. Before hand-off run
   fmt, Clippy, the `tools/final` tests, preflight on the signed
   plan with the candidate changes in the worktree and the
   scoped stages. Commit the candidate unsigned and hand it in
   with the command and result of every check.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. The final now measures each stage's storage
traffic and pressure, and its timed waits record what happened.
On strix it keeps the Cargo target directories of thirteen build
groups, which it deletes anyway, in a private, memory-accounted
directory on the host's `/tmp` tmpfs, and it runs the scheduling
control's disposable fake final there. The complete final on
strix passed all 113 stages in 1,798.3 s on the sixth candidate
(FINAL-v6, RESULT `ed4468d6`, STORAGE `eb98555e`). Four finals
of earlier candidates failed, and the fifth passed but dropped
the gap-hunt contract wait logs, so it was not published
(below). Between the fourth and the fifth the user made two host
changes, which this record cannot separate from its own. One
passing final is one observation.

The diagnostic run of Decision 4, on f2577eba with the
measurement applied (b5f858eb), failed after 1,685.3 s. Four
rune-suite discovery calls (`iter_adapters-fresh`,
`iter_terminals-fresh`, `static_methods-fresh` and
`range-range_index-contract`) exceeded their 60 s limit
together. Over the sampled 1,637.4 s, the drive recorded 92.76
GiB of writes and the 113 stage cgroups accounted for 77.74 GiB
(83.8%) of them; the host spent 282.1 s fully stalled on I/O.
Claude and Codex agreed the window and quantity in writing
before the fix was built. The window is the 90 s after
rune-suite finishes `contracts-prebuilt-list`. The quantity is
the rune-suite cgroup's full I/O stall over that window: 20.55 s
in the diagnostic run, with a range of 20.41–20.81 s depending
on where stalls fall in the two partial boundary intervals.

| Measurement | Diagnostic b5f858eb | FINAL-v3 0bc64a69 | FINAL-v4 c59b3050 | FINAL-v5 29079345 | FINAL-v6 a9773561 |
|---|---:|---:|---:|---:|---:|
| Outcome, RESULT seconds | FAIL, 1,685.3 | FAIL, 1,320.0 | FAIL, 1,615.3 | PASS, 1,796.8 | PASS, 1,798.3 |
| Window: rune-suite full I/O stall | 20.552 s | 11.2 ms | 3.3 ms | 5.1 ms (4.1–6.2) | 5.1 ms (3.4–5.3) |
| Window: host full I/O stall | 32.240 s | 16.2 ms | 9.7 ms | 29.0 ms | 29.4 ms |
| Window: device writes | 4.89 GiB | 2.45 GiB | 1.11 GiB | 2.00 GiB | 2.06 GiB |
| Window: four discoveries | 4 FAIL | 4 PASS | 4 PASS | 4 PASS | 4 PASS, 3 dispatched in the window |
| Run: device writes over sampled span | 92.76 GiB | 41.60 GiB | 50.30 GiB | 43.16 GiB | 44.08 GiB |
| Run: sampled span | 1,637.4 s | 1,271.8 s | 1,563.6 s | 1,700.7 s | 1,706.5 s |
| Run: host full I/O stall | 282.12 s | 3.12 s | 109.54 s | 2.65 s | 4.75 s |
| Run: completed device requests | 1,573,712 | 639,016 | 1,098,875 | 872,150 | 892,958 |

Whole-run figures span different stopping points and omit the
bootstrap before the sampler starts.

Controls 1 asks for the latency, completed requests, requests in
flight, pressure and timed waits of both runs:

- Latency: FINAL-v6's mean request time was 4.129 ms over
  892,958 completed requests. The diagnostic run's request-time
  series is not usable. Its summed numerator jumped by about
  +3.27 × 10⁹ ms twice and fell twice, and the sum of read,
  write, discard and flush times hides the cause. The
  candidate's sampler keeps each component and flags resets and
  discontinuities, so no diagnostic latency is reported. Two of
  FINAL-v6's 5 s interval means exceeded the 100 ms target, at
  167.40 and 371.74 ms, both well after the window. The samples
  do not bound individual request latency.
- Requests in flight: every sample read zero in both runs. The
  field is an instantaneous gauge, so this establishes nothing
  about queue depth between samples.
- Timed waits: the four discovery cases' enclosing durations
  were 82.73, 82.73, 82.73 and 82.73 s, all failing, in the
  diagnostic run. In FINAL-v6 they were 185.4, 76.6, 74.5 and
  70.9 s, all passing, dispatched 98.0, 8.9, 8.6 and 56.7 s
  after the anchor. `iter_adapters-fresh` was dispatched 8.0 s
  after the 90 s window closed, so only three of the four ran in
  it; the run's schedule moved it. The scored quantity stays the
  90 s figure. As a check chosen after the run, a 100 s window
  from the same anchor contains all four starts in both runs and
  gives 20.552 s in the diagnostic run and 5.705 ms in FINAL-v6.
  Enclosing durations include hashing, discovery, execution and
  drain, because successful discovery is not timed separately.
  The scheduling control's 39 wait records took at most 352 ms
  in the diagnostic run and 302 ms in FINAL-v6. In both, the
  only deadline that fired was the control's intentional forced
  missing notification.

Memory (Decision 6): the final reserves 92.44 GiB for the run's
slice before starting. It starts only when at least 116.44 GiB
is available, leaving 24 GiB of strix unaccounted. In FINAL-v6
the slice's memory peaked at 69.71 GiB, and sampled shared
memory across the whole slice peaked at 39.54 GiB against the 44
GiB ceiling. No memory event was recorded. Time (Decision 7):
FINAL-v6 took 6.71% longer than the diagnostic run, inside the
10% goal and the 5,100 s limit.

The finals, each on its own signed candidate:

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| DIAGNOSTIC-v1 | b5f858eb | FAIL (diagnostic, not a publication) | 1,685.3 | four discovery calls exceeded 60 s |
| FINAL-v1 | 52a44039 | FAIL in bootstrap | 14.9 | the nested `bwrap` of a private tmpfs mount was denied by strix's AppArmor restriction on unprivileged user namespaces |
| FINAL-v2 | a750d24d | FAIL in bootstrap | 49.9 | the admission proof was written to the out directory, which the controller requires to hold only `STATIC.json` |
| FINAL-v3 | 0bc64a69 | FAIL | 1,320.0 | `final-controls` `bootstrap.rs:135`: a nested test entry took the strix-only path, which was chosen by hostname |
| FINAL-v4 | c59b3050 | FAIL | 1,615.3 | `final-controls` `scheduling.rs:1574`: two 20 s waits while sampled mean write times reached 1.8–2.5 s |
| FINAL-v5 | 29079345 | PASS, not published | 1,796.8 | its receipts indexed no gap-hunt contract wait log (the diagnostic run indexed 31): the storage session copied only the scheduling logs out of the runtime directory |
| FINAL-v6 | a9773561 | PASS | 1,798.3 | — |

After FINAL-v2, `strix.sh rehearse` was added. It runs the
entry, admission and controller on strix up to stage dispatch
and stops there. It passed before FINAL-v3, FINAL-v4, FINAL-v5
and FINAL-v6. Its first run, on 8eca12ce, showed an admission
margin of 7,655,424 bytes, which led to the trim below. After
FINAL-v3, the strix path is chosen by an explicit
`--writeback-slice` argument from the launcher, never by
hostname, so nested test runs no longer inherit it.

Agreed by Claude and Codex, bending the plan:

1. Admission takes pool 30 from the host and ancestor limits.
   ENTRY-REHEARSAL-v1, FINAL-v5 and FINAL-v6 recorded 26 inside
   the private cap.
2. After the first rehearsal, the budget was trimmed by 1.56
   GiB: the cap from 94 to 92.44 GiB and the start threshold
   from 118 to 116.44 GiB. Strix's idle available memory had
   fallen to 117.6 GiB.
3. The 44 GiB ceiling on memory-backed targets is checked
   against sampled shared memory at the end of the run. It is
   not enforced as a hard limit during the run.
4. The memory-backed directory is a private, owner-journaled
   0700 directory on the host's `/tmp` tmpfs. A private mount
   needs nested `bwrap`, which strix denies. `/dev/shm` is
   hidden from sandboxes started with `--dev /dev`.
5. FINAL-v6 is scored on the agreed 90 s window even though one
   of the four discovery cases started after it (above).

User rulings, 2026-12-11:

1. Fix the final's overload before the paused AXPY record, which
   moves to ADR 0438.
2. After FINAL-v4: free space on strix and cut more writes in
   software, then one final on the new commit.
3. Delete the agents' October Cargo target directories on strix,
   about 470 GiB, which took the root filesystem from 82% to 69%
   full.
4. Enable trim. Strix's root filesystem had never been trimmed.
   The LUKS volume was opened without discards, so the drive saw
   none, and the weekly `fstrim.timer` skipped `/` without an
   error. The user enabled persistent discards and rebooted
   twice, with an apt update; the kernel stayed 7.0.0-48.
   `fstrim` then discarded 1,376,872,968,192 bytes. FINAL-v5
   started after 15 idle minutes.

Decision 5 placed host settings and the drive's free space
outside this record. The space and trim changes were the user's,
not the record's, and they came between FINAL-v4 and FINAL-v5,
along with the software changes of the fifth candidate. FINAL-v5
and FINAL-v6 wrote about as much as FINAL-v4 (43.16 and 44.08
against 50.30 GiB), but their whole-run host stall was 2.65 and
4.75 s against 109.54 s. The receipts have no drive cache
counter, and these runs cannot apportion that change between the
trim, the free space and the extra memory-backed groups.
FINAL-v3 and FINAL-v4 already improved on the diagnostic window
before the host changes. FINAL-v5 and FINAL-v6 also improved on
the diagnostic window.

Scope: `tools/final/src/storage.rs` and `storage_counters.rs`
add the sampler, the storage receipt and its checks. They place
each stage in its own cgroup under the final's and target a 5 s
sampling interval and flag intervals over 10 s (the longest
interval in FINAL-v6 was 5,008 ms). On strix they read `io.stat`
for the drive holding the build area. On nano they fall back to
process-accounted I/O from `/proc/<pid>/io`, labeled as such.
Each sample records stage pressure, the drive's completed
requests, request-time components, requests in flight, dirty and
writeback memory, and host pressure. On strix the latest sample
and scheduling wait logs live on the runtime tmpfs. Contract
cases write bounded waits in their case directories, then
`contracts.rs` copies those logs to the runtime tmpfs.
Standalone bounded waits go directly to the receipt directory.
When every stage has drained, the session copies every wait log
there into the receipt directory and indexes its digest, and the
run fails if anything remains in the runtime directory. The
end-of-run check holds the slice's memory peak to the
reservation. `guardian.rs` attaches each stage to its cgroup and
retires it with its process I/O. `tests/scheduling.rs` and the
gap-hunt `live_oracle.rs` record each timed wait: its deadline,
wake, kill, exit and drain times, unobserved events marked as
such, and the nearest sample and its age. The bounded child's
deadline snapshot covers every thread, with its state, wait
channel and system call. `contracts.rs` passes the latest sample
to the gap-hunt cases and collects their wait logs. `strix.sh`
creates the run's transient slice and runtime directory and
passes `--writeback-slice`. `clean/entry.sh`,
`clean/writeback.sh`, `clean/ownership.sh` and
`clean/release.sh` admit the slice against
`tools/final/writeback-budget.json`, set its memory cap, claim
and probe the memory-backed directory, and release it on finish,
abort and recovery. The controller checks the admission proof
and binds its digest into `ACCEPTANCE.json`. `build_targets.rs`
routes the thirteen groups to that directory and turns
incremental compilation off for routes other than development.
`evidence.rs` verifies the wait-log digests and retries the
owner lock for 2 s, closing a race with a forked child that
still holds it. No Python file was added;
`tools/column/memory_live.py` gained a check that its fixture
runs inside the expected slice. No host setting was changed by
this record.
