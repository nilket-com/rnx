# ADR 0407: A final runs built tests while it compiles

Status: Proposed

Base: published cf4de5d1 (ADR 0406).

## Problem

1. Every core-language record waits on one complete final. The
   complete final of ADR 0406 took 3,824.86 s on nano, including
   cleanup. Its systemd unit consumed 28,825 CPU-seconds, an
   average of 7.5 busy hardware threads under a job budget of 13
   tokens, with a memory peak of 45.1 GiB. From 3,190.9 s until
   `fixed-route` started at 3,536.4 s, the stages ran one at a
   time.
2. `rune-suite` took 2,045.8 s. Its twelve commands run one
   after another, and each is a Cargo listing run, which
   compiles, followed by the test run. Cargo reported 13.4
   minutes of compilation in the listing runs. The three large
   engine-dev test runs held the engine-dev target directory for
   473.3 s of test execution while nothing compiled there. The
   50 contract cases, 705.1 s, start only after all twelve
   commands end, although their test executable is built by the
   second command. Gemini's boundary report (seq 41443) gives
   the breakdown.
3. Stages that share a target directory run one at a time in
   admission order. In the 0406 final the root `target/debug`
   lane was released by `rune-suite` at 490.1 s and was busy
   until `fixed-route` started at 3,536.4 s. Among its last
   stages, `budget-controls`, `clippy-budget`, `final-controls`,
   `clippy-final`, `engine-image-controls` and
   `clippy-engine-image` started after 3,275 s. The first four
   build crates that depend on neither `rnx` nor `rune`. The
   nightly stages `lint-package-no-std` and `package-no-std`
   share no compiled artifacts with the stable stages of that
   lane.
4. Measurement needs a quiet host and correctness work does not.
   In the concurrency experiment of 2026-12-05 on nano, four
   busy physical cores lowered the clock from 5.2 to 4.2 GHz and
   lengthened timed work by about 21%. `fixed-route` is the one
   timed stage of the final and runs alone.
5. ADR 0399, withdrawn, changed token admission: bypassing a
   waiting stage, holding tokens for it and giving a lane
   priority. Its finals took 4,544.7 s, 3,603.0 s and 3,660.3 s
   against a 3,749.6 s baseline, because nested Cargo clients
   take free tokens from the shared pool before a waiting stage
   can. Ten finals between ADR 0379 and ADR 0388, with no change
   in the work, spanned 3,814 to 4,072 s.
6. The feasibility replay of this record (Gemini, seq 41486)
   reproduced the 0406 wall time within 0.8% and its critical
   path. With the changes below, the 13-token pool and admission
   unchanged, it predicts `rune-suite` at 1,173 to 1,425 s and
   the root lane ending at 2,519 to 2,755 s, and the final at
   0.811 times the before when nested Cargo borrowing is
   calibrated to 0406 and 0.873 times at the conservative bound.
   Two limits then remain. The pool: 0406 used 28,825
   CPU-seconds, so 0.80 times would need about 85% sustained use
   of 13 tokens against 64% in 0406. And the admission tail that
   ends with `clippy-adapter-polars`.

7. The first complete final of this record, FINAL-v1 on
   candidate `11a48343`, failed after 2,297.3 s. Three of the
   record's controls failed inside `final-controls`, although
   they had passed outside a final. The direct route took the
   toolchain library path from rustc's canonical sysroot, where
   rustup forms it from the final's `RUSTUP_HOME`. One fixture
   inherited the final's `RNX_FINAL_*` environment. A
   cancellation fixture that needs two build scripts at once
   inherited the stage's jobserver. `rune-suite` passed in 2,136
   s, against 2,045.8 s in 0406. Its test runs waited for a
   four-token lease that polling lost to Cargo clients blocked
   on the FIFO: the first executable was built and listed by 704
   s and ran at 1,210 s. Its exclusive contract case asked for
   the whole pool at 1,521.6 s and received it at 2,164.9 s.
   Meanwhile the controller admitted fifteen more stages, and
   the stage's own four tokens stayed idle. The root debug lane
   was released at 655.7 s, against 490.1 s in 0406.
8. The replay of implementation step 4 (Gemini, seq 41611 and
   41616), calibrated to FINAL-v1, whose milestones it fits best
   with nested Cargo borrowing at 1.0 (mean error 62.7 s), stops
   the record at 13 tokens. The amended decisions give 0.921
   times the before. `rune-suite` falls to about 1,031 s and
   leaves the critical path, and the wall is set by the release
   of the root debug lane, the 100.5 s alone tail and the
   admission tail through `clippy-adapter-polars`. Holding the
   debug build ahead of the stage's other work gives 0.914 to
   0.923 times. With 13 tokens the modeled throughput ceiling,
   513.2 s plus 28,200 CPU-seconds over 9.5 busy threads, is
   0.910 times. With that debug-first order and 14 tokens the
   replay gives 0.817 times, and 0.847 times if the debug build
   runs as slowly as in FINAL-v1, with memory projections of
   44.2 to 49.1 GiB. Fifteen tokens leave 3 to 4 GiB below the
   memory limit, and sixteen exceed it under one projection. The
   pool width is set by `final_jobs`: available memory less a
   quarter, divided by 3 GiB per job. On 2026-12-05 nano had
   52,796,468 kB available, 50.35 GiB, with about 6.2 GiB of
   desktop shared memory pinned. Holding back a fifth at 3 GiB
   per job, that derives 13. At 2.75 GiB per token the same
   memory derives 14, and the pool refuses below about 48.1 GiB.
   The upper 14-token projection, 49.1 GiB, includes page cache,
   as did FINAL-v1's 41 GiB peak with 13 tokens.

## Decision

1. Token admission does not change, except for the width of the
   pool. Weights, whole-or-nothing takes, admission order, the
   end of an admission pass at a stage that cannot take its
   weight, producer gates, lane exclusion, and `fixed-route`
   running alone stay as they are. `final_jobs` holds back a
   fifth of memory instead of a quarter and sizes the pool at
   2.75 GiB per token, an estimate of its own for this
   measurement. Cargo's build jobs and the final's bootstrap
   keep 3 GiB per job. The derivation stays automatic, but every
   complete final, this record's included, runs at exactly 14
   tokens until a later record changes it: the final caps the
   derived width at 14 and refuses to start when it derives
   fewer. It checks the same observation that sets the
   controller's pool, inside the final's unit, before any stage
   starts, and records the effective width, the available
   memory, the CPU affinity and the limit that bound it, which
   is either an ancestor's `memory.high` or `memory.max` or the
   host's margin. Where they are readable, the deltas of
   `memory.events` `high` are recorded as diagnosis and do not
   change a verdict. The gain must come from the changes below,
   not from admission policy. The coordination of Decision 3 is
   local to `rune-suite`. The exclusive contract case becomes a
   stage of its own that runs alone (Decision 2), under the
   alone gate that `fixed-route` already uses, which does not
   change.
2. `rune-suite` separates building from running. Each of its
   twelve commands keeps its manifest, toolchain, profile,
   features, target directory, selectors, environment and test
   arguments. For commands whose tests are compiled executables,
   Cargo builds them without running them, and the stage takes
   each executable's path from Cargo's JSON messages of that
   command. It lists and runs each executable under Cargo's test
   runtime contract: the package directory as working directory,
   the effective runtime environment including dynamic-loader
   paths and any configured runner, the selected harness and
   target, the filters, the ignored tests and the
   `--test-threads` width. Listing and running are bound to the
   exact artifact that command produced, and to any runtime file
   that a later Cargo invocation on the same target directory
   could overwrite. Cargo then builds the next command on that
   target directory while those tests run. The debug build has
   the stage to itself until it releases the root lane: until
   then, `rune-suite` dispatches no engine-dev build and no
   shared contract case, while stages outside it keep the
   existing admission order. Doc tests keep running through
   Cargo. Once the root debug lane is released, the engine-dev
   builds, which write a separate target directory, overlap the
   debug command's test run. A lane is released early only after
   its writers and producer marks are complete and the inputs of
   overlapping readers are stable, and the root lane is released
   no later than now. The shared contract cases start once their
   test executable is built and has passed the existing feature,
   source and receipt verification of the contract runner; an
   early library artifact does not substitute for it. The
   exclusive contract case leaves `rune-suite` for a new stage,
   `rune-contracts-exclusive`. It sits in the catalogue
   immediately before `fixed-route`, takes `rune-suite` as its
   producer and uses the existing alone gate, so it starts only
   after every earlier stage has finished, and only
   `fixed-route` follows it. `rune-suite` seals an immutable
   receipt of the shared cases that binds the contract binary,
   its binary receipt, the manifest and the source. The new
   stage verifies those bindings, runs the manifest's exact
   exclusive case and publishes its own receipt of all cases in
   manifest order. It never rewrites the producer's receipt
   after the controller has hashed it. The complete native
   contract check, including the catalogue of contracts that
   selection now takes from `rune-suite`, moves to the new
   stage, and a scoped selection that includes `rune-suite`
   still gets the complete native verdict. An absent, altered or
   failing handoff fails the new stage, and `fixed-route` does
   not start after it.
3. Inside `rune-suite` every live command holds its own lease. A
   Cargo invocation is charged one slot for its implicit job,
   and a test run is charged its full libtest thread width. The
   stage's own slots are spent by one command at a time, so two
   concurrent Cargo invocations, a test run and the contract
   workers never spend the same slots. A test run that needs the
   stage's full width queues for the stage's own slots. Once it
   waits, no new command takes an own slot, the running holders
   finish, and the head of the queue receives all the own slots
   at once. It holds no pool token while it waits. Narrower work
   may take whole tokens from the shared pool when they are
   free, without a partial reservation, and never waits for
   other work while it holds them. Cancellation removes waiters
   and wakes both kinds. The schedule records when each run
   entered the queue and when it received its slots.
4. A stage runs on its own lane when it uses no workspace `rnx`
   or `rune` artifact that an earlier stage on its current lane
   compiles. Toolchain is part of a lane's identity, so the
   nightly stages leave the stable root lane. The stages of
   `budget`, `final`, `xtask`, `builder`, `generate`, `site` and
   the engine image are examined the same way. Sibling tools may
   share one lane of their own when that saves recompiling
   common dependencies. The engine image builds `rnx` and
   `rune-alloc` under its `linked` features, so whether it moves
   is decided against the CPU and build-bytes limits of Decision
   9. The implementation names every moved stage and the
   compiler units it builds in both finals. Every new target
   directory is created inside the final's build area and
   removed at cleanup.
5. The schedule records each stage's user and system CPU-seconds
   from its reaped process tree, and `rune-suite` records each
   child command's kind (build, list, run, doc test or contract
   case), its start, its end and its CPU-seconds. CPU use is
   attributed through command-owned reaping, so a command's
   figure covers it and its descendants, including on the
   cancellation and drain path, and is never charged to a
   sibling running at the same time. A per-command difference of
   the process-wide `RUSAGE_CHILDREN` is not that, because
   overlapping siblings mix in it. Nested command rows are not
   counted twice in stage totals. The new schedule fields are
   optional, so earlier schedules, including the 0406 one, stay
   valid. Recording only observes.
6. `fixed-route` keeps its recipe, inputs, host conditions and
   bands, and runs alone. The Results identify the input reuse
   state of the anchor, the baseline and the candidate in both
   finals: a published hit or a miss, with seconds. The 0406
   final had an anchor hit (0.293 s). Any difference is reported
   separately from the scheduling change, so a cheaper
   quiet-gate path is not claimed as a scheduling gain.
7. The checks do not change. Every stage keeps its recipe,
   targets, toolchain, flags, features, tests and verdict; only
   its start time and, for Decision 4, its target directory
   change. The committed `compare` and suite comparison of the
   final tool report, per stage, the recipe, targets, toolchain,
   features, outcome and test counts, and for `rune-suite` the
   test names and the ignored tests per command. Every 0406 test
   and target remains selected with the same verdict, and no
   test that ran in 0406 becomes ignored. The tests this record
   adds are named in the Results and reconcile every increase in
   a stage's test count. The exclusive contract case moves from
   `rune-suite` to `rune-contracts-exclusive` with the same
   case, binary and verdict, and the comparison checks the same
   50 cases across the two stages, reading earlier receipts,
   including those of 0406, as before. Lost coverage, a
   substituted target or an unexplained difference stops the
   record.
8. Out of scope: token admission and reservation, apart from the
   width of Decision 1; the admission order, the other limit of
   Problem 6, which a later record takes up with this record's
   CPU accounting; any width other than 14 tokens in a complete
   final; CPU affinity for stages other than `fixed-route`, so
   compiling and correctness work may use both hardware threads
   of a core; running Clippy roles in parallel; changing an
   exclusive contract case; doc tests outside Cargo; building
   shared dependencies once for several lanes; caches across
   finals. Each final still builds from clean and ends in `cargo
   clean`.
9. The before is the complete final of ADR 0406 on nano. The
   after is this record's one complete final on nano, with the
   14 tokens of Decision 1 against the 13 of the before. The
   sources, read the same way for both: wall time from
   `RESULT.json` field `seconds`; CPU-seconds and memory peak
   from the unit's systemd "Consumed" journal line (0406: "8h
   25.357s", 28,825.357 CPU-seconds, and 45.1 GiB); build bytes
   peak from `CLEANUP.json` field `peak_bytes.build` (0406:
   64,619,118,592); memory pressure from `ACCEPTANCE.json`
   `memory.events_after` minus `memory.events_before`. The
   limits: wall time at most 0.90 times the before, 3,442.4 s,
   which is 382 s less, about one and a half times the spread of
   unchanged finals, and above the replay's conservative bound;
   CPU-seconds at most 1.10 times, 31,707.9; build bytes peak at
   most 1.15 times; memory peak at most 56 GiB; no increase in
   `oom`, `oom_kill` or `oom_group_kill`, and no stage stopped
   for memory. A miss stops the record for review. There is no
   second final on an unchanged commit.

## Controls

1. Unit tests in the final tool show, for the separated
   `rune-suite`: the executables come from Cargo's JSON messages
   of the same command; a Cargo-versus-direct fixture observes
   the working directory, runtime dependencies, environment,
   filters, ignored tests and thread width, and they match; the
   listed and ignored tests per command equal those of the Cargo
   route; a wrong or stale executable is refused; a failing
   test, a failing build, a missing executable and cancellation
   each fail the stage with the same verdict and diagnostic as
   now, drain every running child and return every token once.
   These controls also pass in a final's own environment and
   jobserver: the loader path is compared under a symlinked
   rustup home, and each fixture builds its environment from a
   base without the final's variables and jobserver, then adds
   only its own.
2. Token tests: concurrent Cargo invocations, test runs and
   contract workers each hold their own lease and never exceed
   the shared pool; tokens are conserved on pass, failure and
   cancellation; a queued full-width run receives the stage's
   own slots while an outside client holds pool tokens and
   borrows more, with no circular wait; the same test with
   cancellation shows the pool and the stage's slots recover
   fully. Scheduler tests: `rune-contracts-exclusive` waits
   until every earlier stage has finished and runs alone, and an
   absent, altered or failing handoff fails it, with
   `fixed-route` not starting after it.
3. Width and lane tests: `final_jobs` with a fifth held back and
   2.75 GiB per token derives 14 from 52,796,468 kB available,
   refuses when the lesser of host availability and ancestor
   headroom is below about 48.1 GiB, including when an ancestor
   limit binds, and leaves Cargo's build jobs at 3 GiB per job;
   the final caps a larger derivation at 14 and refuses a
   smaller one before any stage starts, and the schedule records
   the width, the available memory, the affinity and the binding
   limit; `rune-suite` starts no engine-dev build and no shared
   contract case before the root debug lane is released. Lane
   tests: no two stages write one target directory at the same
   time; a moved stage builds into its own directory inside the
   build area; cleanup removes every new directory; toolchain
   separates lanes.
4. Accounting tests: per-stage CPU-seconds and per-child records
   appear in the schedule and are ordered and nonnegative; an
   overlap control with siblings of known CPU use, including a
   cancelled and drained one, assigns each its own use and that
   of its descendants, with no double count in the stage total;
   recording changes no admission decision.
5. The suite comparison of Decision 7 against the 0406 final.
6. One complete final, with the limits of Decision 9.
