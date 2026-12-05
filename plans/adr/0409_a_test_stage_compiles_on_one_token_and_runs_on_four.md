# ADR 0409: A test stage compiles on one token and runs on four

Status: Proposed

Base: published e7b03791 (ADR 0408).

## Problem

1. The complete final of ADR 0408 took 3,435.6 s on nano with 14
   tokens. Two tails end within 37.4 s of each other before the
   alone block: `clippy-adapter-polars` at 3,053.6 s, and the
   root `target/debug` lane, whose 13 stages run one after
   another, at 3,016.2 s. Gemini's replay of that schedule (seq
   41762), calibrated to it, puts an order-only change at 0 to
   170 s of gain, inside the 258 s spread of the ten unchanged
   finals between ADR 0379 and ADR 0388.
2. The 14-token pool is over-reserved. Fourteen `cargo test`
   stages are admitted at weight 4 and hold it for their whole
   run: in 0408 FINAL-v1 they spent 1,874.2 s compiling at about
   2.5 busy threads and 89.2 s running tests, about 5,623
   token-seconds held beyond weight 1 (seq 41767). Their compile
   phase needs one token plus Cargo's nested jobserver
   borrowing; only the test run needs its libtest width.
3. Four stages on the root lane, `lint-package-examples`,
   `lint-package-benches`, `package-examples` and
   `package-benches`, reuse no artifact of the stages before
   them on that lane; they build their own packages and share
   only registry dependencies with each other. They occupy 486.6
   s of root-lane time. Moving them to one sibling lane costs
   about 25 CPU-seconds and 0.5 GiB of build bytes. Heavier
   splits cost 620 to 2,125 CPU-seconds for no predicted gain
   while the pool is saturated (seq 41767).
4. A stage admitted at weight 1 cannot take three more tokens by
   polling the FIFO: blocking Cargo readers win the returned
   tokens, as the polling leases of ADR 0407 FINAL-v1 showed,
   and a stage that holds one token while waiting for three can
   deadlock with others doing the same (seq 41784).
5. For the 13 two-phase stages of Decision 1 with the four-stage
   lane of Decision 4, the replay calibrated to 0408 FINAL-v1
   (seq 41784) predicts, with the run priority of Decision 2,
   3,295.6 s (0.959 times, Model A) and 2,965.9 s (0.863 times,
   Model B) at nested borrowing 1.0, and 3,264.3 s (0.950 times)
   and 3,144.9 s (0.915 times) at the conservative 1.5; with the
   longest-remaining-path order instead, 0.862 times in both
   models at 1.0, and 0.951 and 0.923 times at 1.5. The
   conservative ranges overlap the 258 s spread of unchanged
   finals: 3,144.9 s implies 290.7 s of savings and 3,264.3 s
   171.3 s, so one final cannot by itself confirm a wall gain of
   this size.

## Decision

1. Thirteen `cargo test` stages run in two phases: `inventory`,
   `column-host`, `column-adapter-unit`,
   `column-adapter-integration`, `async-test-support`,
   `project-suite`, `suite-adapter-candle`,
   `suite-adapter-postgres`, `package-xtask`,
   `file-provider-controls`, `package-hegel`, `jupyter-tests`
   and `budget-controls`. The build phase is admitted at weight
   1 under the stage's lane: Cargo builds with `--no-run` under
   the existing jobserver, and the stage binds the produced
   executables and their runtime closure with ADR 0407's parser,
   artifact discovery, immutable binding, runtime environment
   and guarded execution. When Cargo has exited and the closure
   is bound, the build returns its token and the stage's run is
   queued holding no token. The four stages whose command omits
   a target selector, `file-provider-controls`, `package-hegel`,
   `jupyter-tests` and `budget-controls`, also run `cargo test
   --doc` with the same features, after their direct run has
   passed and returned its width, as Cargo orders them; the
   logical stage is complete only when the doc work passes.
   These four keep their build lane through the doc work. The
   doc work runs at weight 1 only when the stage's doc-test
   inventory is empty, as for all four in 0408 FINAL-v1; a
   nonempty inventory takes the stage's original single Cargo
   command at its original width instead, as a named fallback.
   The doc launch reuses ADR 0407's Cargo-doc pieces with the
   ordinary doc-inventory comparison, without `rune-suite`'s
   twin assertion. `engine-image-controls` stays a single Cargo
   phase at weight 4, because its tests load
   `examples/libengine_image.so` relative to the live
   executable. A command that needs a Cargo-side runtime input
   under ADR 0407's fallback rules runs through Cargo at its
   original weight and lane, and the schedule names it, with one
   exception for these 13 stages only: a build-script native
   search directory inside the build tree does not force the
   fallback when it belongs to a dependency on a committed,
   audited list, whose build script links only static archives
   into the test executable, and whose directory the detached
   runtime is positively shown not to need. Every other native
   search directory, including an unaudited one or one holding
   anything loadable, still forces the fallback. `rune-suite`
   and every other stage keep ADR 0407's rule unchanged.
2. Phase admission belongs to the existing controller; no stage
   runs a scheduler of its own. A queued run is admitted at its
   exact declared width, normally four, by one whole-or-nothing
   controller take. The oldest eligible queued run has the first
   claim on width returned to the pool, ahead of new weight-1
   builds; when the full width is not free, the controller waits
   on its existing FIFO events. Admission order, weights of
   other stages, whole-or-nothing takes, the end of an admission
   pass at a stage that cannot take its weight, producer gates
   and lane exclusion are otherwise unchanged. Each stage keeps
   its logical identity, completion dependencies, recipe,
   package working directory, libtest arguments including
   `--test-threads`, per-command timeouts, its one stage
   deadline across both phases and its failure receipt; a queued
   run counts as outstanding at the alone boundary, so
   `rune-contracts-exclusive` and `fixed-route` still start only
   after every earlier stage has finished. Cancellation of a
   build, a queued run or an active run reaps its children and
   returns every token, and the pool reconciles to 14.
3. A lane is released at the end of a build phase only when the
   bound runtime closure no longer depends on later writes to
   that lane; otherwise the run keeps the lane until it ends.
4. The candidate routes of `lint-package-examples`,
   `lint-package-benches`, `package-examples` and
   `package-benches` move to one sibling lane,
   `target/examples-benches-debug`, inside the final's build
   area and removed at cleanup, and hold no root `target/debug`
   lease. The published-baseline recipes of the two lint stages,
   which build archived baseline source, keep their existing
   separate targets; their remaining contention is counted in
   the replay. Every other lane mapping is unchanged.
5. The admission order is one fixed order chosen from the replay
   before the change and frozen in the plan's step 2: the short
   format stages first, then the root lane ahead of the
   longest-remaining-path order of the rest, with relative order
   kept within every shared target lane. It is part of this
   bundle and carries no time claim of its own.
6. The schedule records, for each two-phase stage, the build,
   bind, doc-test and fallback intervals and the queued,
   acquired, started and ended times of its run, with the weight
   it actually held in each interval. It reports the excess
   reservation, weight held beyond one during compilation,
   defined identically for 0408 FINAL-v1 and this final, beside
   the nested borrowing and fallback costs; the root lane's
   writer occupancy; its idle gaps partitioned by blocker (no
   ready writer, tokens, producer, barrier); and when the last
   required stage clears.
7. The checks do not change. Every stage keeps its tests and
   verdict; the committed comparison against 0408 FINAL-v1
   reports identical stages, recipes, targets, test names,
   ignored tests and counts, with the split commands accounted
   as one logical stage. Lost coverage, a substituted target or
   an unexplained difference stops the record.
8. Out of scope: the token width and its derivation; ADR 0399's
   admission bypass; changing `--test-threads`; splitting other
   lanes, including the `rnx` cluster off `rune-suite`'s debug
   build (S-C1); `engine-image-controls`; caches across finals.
   Each final still builds from clean and ends in `cargo clean`.
9. The before is 0408 FINAL-v1 on nano (3,435.63 s; CPU 30,050.4
   s from the unit's "Consumed" line; build peak 64,788,029,440
   bytes from `CLEANUP.json`; memory peak 44.8 GiB). The after
   is this record's one complete final on nano at 14 tokens.
   Hard limits: every structural requirement of Decisions 1 to 6
   holds in `SCHEDULE.json`, namely zero weight beyond one held
   during a separated build, zero tokens held by a queued run,
   each run at its exact width, every fallback named, the four
   stages and no others on the sibling lane, and FIFO
   reconciliation; the comparison of Decision 7 passes;
   CPU-seconds at most 1.05 times; build bytes peak at most 1.05
   times; memory peak at most 54 GiB; no increase in `oom`,
   `oom_kill` or `oom_group_kill` and no stage stopped for
   memory; and wall time at most 1.00 times. The stated wall
   target is 0.95 times, 3,263.85 s. A final that meets the hard
   limits but not the target is reported as such, with its
   structural results, and brings an explicit decision on
   publication; it is never reported as meeting the target.
   There is no second final on an unchanged commit.

## Controls

1. Two-phase tests in the final tool: a build phase admitted at
   weight 1 returns its token once the closure is bound and
   never holds more; a queued run holds zero tokens and is
   admitted only at its exact width by one controller take; the
   doc phase covers the same doc tests as the single Cargo
   command, runs after the direct run has returned its width,
   and with a nonempty doc inventory fixture takes the original
   Cargo command at its original width; the named fallbacks keep
   their weight and lane; an audited static-only dependency runs
   direct, while an unaudited native directory and an audited
   one that also holds a loadable object, under any file name,
   take the Cargo fallback; `rune-suite`'s routing is unchanged;
   each stage's test names, ignored tests and counts equal the
   single-command route; a failing build, a failing test and
   cancellation in each phase give the same verdict and
   diagnostic as now, reap every child and reconcile the pool.
2. Starvation and priority: a queued run facing a stream of
   weight-1 admissions and an outside nested Cargo borrower is
   admitted before any newer build, with no circular wait, and
   the replay of step 2 bounds its queue-to-grant delay through
   the critical tail.
3. Lane tests: exactly the four named candidate routes share
   `target/examples-benches-debug` and hold no root lease, the
   two published-baseline lint routes keep their own targets,
   both role mappings are checked so the two writers never
   merge, cleanup removes the directory, every other mapping is
   unchanged, a lane released after a build is never written
   while its run's closure depends on it, and a following writer
   of the same lane waits for a doc-phase stage without the doc
   work ever waiting on a lane held by a run's width.
4. Order tests: the fixed order is a bijection over the stages,
   keeps the first stages first and the alone stages last,
   respects every prerequisite and keeps relative order within
   every shared target lane, for complete and scoped selections;
   selection and receipt order stay in catalogue order.
5. The comparison of Decision 7 against 0408 FINAL-v1.
6. One complete final, with the limits of Decision 9.
