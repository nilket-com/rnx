# ADR 0390: A final links each test suite once

Status: Proposed

Base: published 725e6e1e (ADR 0389).

## Problem

1. A complete final writes about 127 GB of build artifacts at its peak
   (127.11 GB in ADR 0385, 127.13 GB in ADR 0386, 127.10 GB in ADR 0387,
   127.12 GB in ADR 0388) and peaks at 46 to 54 GiB of memory. The
   withdrawn scheduling candidate `5e9d447b` ("a stage holds only the
   tokens it uses", receipt `0386-withdrawn-5e9d447b/FINAL-v1`) failed
   when five unrelated processes stalled together for 41 to 55 s on the
   measurement host's drive, a DRAM-less QLC device behind disk
   encryption, 84 percent full, after about 94 GB had been written in
   half an hour.
2. About 104 GB of that peak build footprint come from three adapter
   test builds: the Polars adapter's tests about 74 GB, the file
   provider's about 18 GB and the Candle adapter's about 12 GB. Of
   that, about 90.5 GB is linked test executables and static libraries,
   not duplicated compiled crates.
3. The Polars adapter has 56 integration test files (59 test
   executables in total, with 3 unit-test executables), and Cargo links
   each into its own executable carrying the whole of Polars, 1.30 to
   1.35 GB each. The Candle adapter has 19 integration test files (21
   test executables in total, with 2 unit-test executables). The file
   provider and the Candle adapter set no debug level for their `dev`
   and `release` profiles (Cargo uses the `dev` profile for tests), so
   they build with full debug information, whereas the root workspace,
   the Polars adapter and the Postgres adapter build without it.
4. An earlier submission of this design (withdrawn commit `57477b19`)
   passed all 108 stages and cut peak build bytes by 62.3 GB (127.11 to
   64.80 GB) and memory peak from 46.7 to 26.4 GiB, but was withdrawn
   after missing its wall-time and CPU-second bars for three reasons
   established from its receipts:
   - First, because the candidate modified package manifests, the
     controller's per-stage selection check re-ran Cargo metadata over
     unpacked archives roughly 438 times, adding 341 s of synchronous
     controller work; ADR 0388 (published `74c92392`) removed that
     recheck storm.
   - Second, the earlier submission misread a 7,044 s figure as
     linking CPU-seconds. That figure was the sum of concurrent
     compiler invocation wall times (inflated by I/O wait and
     concurrent-job overlap), not `rusage` CPU-seconds; the actual
     linking CPU saving on the measurement host is roughly 800 to
     1,400 CPU-seconds, smaller than the host's 1,500 to 2,000
     CPU-second run-to-run thermal and power-limit swing (passing
     finals from ADR 0381 to ADR 0386 span 28,242 to 30,034 CPU-seconds
     on identical 7,654 total compile-plus-check counts, and ADR 0385
     to ADR 0386 rose by 710 CPU-seconds and 145 s wall with no
     manifest change).
   - Third, the earlier bar compared against ADR 0385 rather than the
     immediately preceding published base.
5. Across the ten passing complete finals from ADR 0379 through ADR
   0388 (excluding withdrawn runs), wall times were 3,842.8, 3,813.7,
   4,065.3, 3,909.8, 3,902.9, 4,054.7, 3,927.7, 4,072.4, 3,897.7 and
   3,968.3 s, with consecutive rises reaching +252 s (ADR 0380 to ADR
   0381) and +152 s (ADR 0383 to ADR 0384).
6. Duplicated compilation across workspaces is a separate cost. Across
   every passing complete final from ADR 0381 through ADR 0388,
   `Compiling` plus `Checking` lines across all stage logs total 7,654,
   while the `Compiling` split moves between 3,806 and 3,809 (a 3-unit
   jitter). Removing duplicated compilation is a later record. This
   record takes the redundant linking and debug-info writes, judged by
   deterministic structural metrics plus a pre-declared wall-time
   regression guard.

## Decision

1. The Polars test suite links 7 test executables instead of 59, and
   the Candle adapter test suite links 4 test executables instead of 21.
   Those counts are the floor under the existing stage and crate layout:
   - Polars keeps its 3 unit-test executables (library, main binary and
     test-support fixture binary), consolidates 53 integration test
     files into 1 integration test executable, and retains 3 standalone
     integration targets required by external or crate-level
     constraints (one invoked directly by name by a final stage, one
     emitted by the bindings generator with extra required features,
     and one gated by a crate-level feature attribute).
   - Candle keeps its 2 unit-test executables (library and main binary),
     consolidates 18 integration test files into 1 integration test
     executable, and retains 1 standalone integration target invoked
     directly by name by a final stage.
2. The Candle adapter and file-provider workspaces build their `dev`
   and `release` profiles without debug information, matching the root,
   Polars and Postgres workspaces.
3. What is checked does not change. Every test that ran in the base's
   final runs, under a name that maps one to one onto the old one, with
   the same arguments, filters, ignored set and thread width. Every
   test whose isolation depended on running in its own process keeps
   that isolation via self-re-execution in a child process, and the
   Results record the isolated counts.
4. The final is still one clean build that ends in cargo clean, with
   nothing carried between runs and the target directory exclusion it
   has. No stage's command changes except where a suite's executables
   change, and nothing under `rune/` changes.
5. The record carries committed tooling that reproduces every
   deterministic figure from receipts or off the measurement host:
   - an off-host comparison command that measures, for each changed
     workspace before and after on the same host, the target footprint
     (retained apparent and allocated bytes by unique inode after the
     build), CPU-seconds and wall time;
   - a test-inventory map check proving the one-to-one mapping and
     identical ignored sets across all changed suites; and
   - a final-metrics command that reads a final's output directory and
     reports `peak_bytes.build` from `CLEANUP.json`, the linked test
     executable counts from the Polars and Candle suite stage logs'
     `Running` lines, and the `Compiling` and `Checking` unit counts
     (and their sum) across all stage logs. It fails closed if a
     required suite log (`polars-suite.log` or
     `suite-adapter-candle/0-test.log`) is missing, unreadable, or has
     zero test-binary `Running` lines, or if `CLEANUP.json`
     `peak_bytes.build` is missing or unreadable.
6. The complete final of this record's candidate is compared against
   the complete final of the base named in the Base line (ADR 0389).
   The record stops for review unless all four bars hold:
   - Peak build bytes (`CLEANUP.json` `peak_bytes.build`) are at least
     60,000,000,000 bytes lower than the base.
   - Linked test executable counts — the `Running` lines of
     `polars-suite.log` and `suite-adapter-candle/0-test.log` as
     counted by the fail-closed final-metrics command, bound to the
     non-empty matching test inventory of Control 1 so a renamed or
     empty log cannot pass at zero — are at most 7 in the Polars suite
     and at most 4 in the Candle adapter suite (down from the base
     final's 59 and 21 reported by that same command; the Results run
     it on both finals).
   - Both `Compiling` units and total `Compiling + Checking` units
     across all stage logs in the final, as counted by the final-metrics
     command, are no higher than the base (Problem 6 notes the 3-unit
     jitter in the `Compiling` split across ADR 0381 to ADR 0388, which
     this change's reduction dwarfs).
   - Wall time is no more than 300 s above the base's wall time. Based
     on the +252 s largest consecutive rise across the ten passing
     finals ADR 0379 to ADR 0388, this +300 s tolerance is a guard
     against a wall-time regression, not a claim of a wall-time saving.

## Controls

1. The committed test-inventory map check lists every test of each
   changed suite on the base and on the candidate and verifies the
   one-to-one map of Decision 3 with identical ignored sets.
2. Deterministic tests run the final-metrics command on both a valid
   fixture final output directory (verifying exact `peak_bytes.build`,
   linked test executable counts, and `Compiling` / `Checking` counts)
   and negative fixtures where a required suite log is missing or has
   zero test-binary `Running` lines (verifying fail-closed error).
3. Each changed suite passes by its stage command, along with the final
   tool's controls, format, Clippy, Python list and preflight, verified
   off the measurement host before signing.
4. The committed off-host comparison of Decision 5 runs against the
   base and candidate, with its figures recorded in the Results.
5. One complete final on the measurement host. The Results report the
   final-metrics command's output (peak build bytes, linked test
   executable counts, `Compiling` and `Checking` unit counts), wall
   time, CPU-seconds from the final's systemd unit, service memory peak,
   memory events, and per-stage durations for the changed suites, beside
   the base's complete final.
