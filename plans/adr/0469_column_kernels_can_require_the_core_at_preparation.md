# ADR 0469: Column kernels can require the core at preparation

Status: Proposed

Base: published 1f0b911f (ADR 0468).

## Problem

1. By the user's order of 2026-12-18, a Python interface is scoped
   right after 0468. Claude, Codex and Gemini agreed the scope: a
   numexpr-like package in the `rnx-utils` repository, on rnx's
   column API (`src/column.rs`), in which a kernel compiles on the
   column core or is refused with a reason, and never falls back to
   the legacy VM. The scope needs one rnx change, this record. The
   legacy VM retirement series resumes after it.
2. Today `Kernel::prepare` (`src/column/prepare.rs`) cannot express
   that requirement for every signature:
   - It compiles the source once through the stock compiler and
     validates the entry (`prepare.rs:77-92`), then compiles through
     the execution frontend.
   - For a signature with a narrow input or output, `requires_core`
     (`prepare.rs:94`) makes each refusal an error with its
     structured cause (`prepare.rs:123-128`, `134-135`): a refused
     graph (`Refused`, `prepare.rs:114`), a missing function
     (`MissingFunction`, `prepare.rs:119`) or a frontend failure
     (`Frontend`).
   - For a signature of `i64`, `f64` and `bool` only, the same
     outcomes select `Scalar::Stock` (`prepare.rs:137-146`). The
     handle retains the stock unit and runtime, and the legacy VM
     executes them at call time (`src/column/scalar.rs:155`). The
     handle keeps only the refusal reason. A frontend failure is
     reduced to `Unsupported` (`prepare.rs:129-132`), and the cause,
     including `MissingFunction`, is dropped (`prepare.rs:134-137`).
   - Before the first `map`, a caller sees that refusal only as
     `explain()` text and a `None` `row_charge()`. A fallback `map`
     sets `last_path().refusal` (`src/column.rs:272-273`), too late
     for compile-or-refuse. In the Polars demo, one such handle
     retained 482,465 bytes.
3. The first complete final of this record, on the signed 10c13c05,
   failed one check: the live cache control in
   `tools/column/memory_live.py`, a stage of the final's controls.
   Inside its own scope with a 5 GiB `memory.high`, the fixture
   writes and syncs a clean file and needs that cache to stay charged
   to the scope. Raw headroom must fall below the 4 GiB refusal line
   while headroom plus clean cache stays at or above it. After 2, 2.5
   and 3 GiB written, only 886, 890 and 886 MiB of clean cache
   remained, and even the last sample's raw headroom was about 93 MiB
   above the line. So the fixture failed as an unmet precondition,
   the distinct failure 0336 added, before scoring the accounting.
   The samples show no finite `memory.high` or `memory.max` above the
   scope. They are consistent with outside reclaim but do not
   establish what removed the pages. Evicting cache from the
   fixture's own file during a Rune build reproduces the symptom on
   nano. The precondition needs about 1 GiB of resident clean cache,
   which a busy host does not guarantee.
   Leaf-only protection cannot guarantee it either: the scope's
   ancestors set `memory.min` and `memory.low` to zero, so they bound
   any protection it asks for.

## Decision

1. `Kernel::prepare_core(source, entry, inputs, output, limits)`
   joins `Kernel::prepare`, with the same arguments and result type.
   It shares `prepare`'s implementation and treats every signature
   as `requires_core` treats a narrow one today, from before the
   frontend match. When admission refuses the graph, the function is
   missing or the frontend fails, it returns that structured cause:
   `Refused`, `MissingFunction` or `Frontend`. It never selects
   `Scalar::Stock`. Validation, compilation and memory errors before
   admission propagate exactly as from `prepare`.
2. `Kernel::prepare` does not change. For every signature, its
   results, retained bytes, fallback, observations and errors equal
   1f0b911f's.
3. An admitted kernel is the same from either constructor: the same
   retained bytes, plan, row charge and `explain()` text, and the same
   execution, including the core's scalar replay after an arithmetic
   fault. It never reaches the legacy VM.
4. Tests in the column suite cover:
   - each cause on a wide signature: `prepare_core` returns it, while
     `prepare` still returns its fallback handle;
   - narrow parity: both constructors give equal results;
   - admitted kernels, wide and narrow: equal between constructors,
     and the core route kept across `reset_observation` and an
     arithmetic replay;
   - a budget too small to prepare, refused by both as before.
5. Out of scope: removing the stock compilation used for entry
   validation, which belongs to the retirement series; any change to
   Rune, to `prepare`, or to the Polars adapter's or CLI's surface;
   and the Python package itself, which lives in `rnx-utils`.
   After the retirement series, `prepare` and `prepare_core` become
   the same function, and one of them is deleted.
6. Identities and gate. The map predicts which identities change,
   and the candidate reproduces them independently. The gate passes
   its committed rules, including `base_per_mille_v1`, and the
   Results disclose every row with `ordinary_pass_all=false`. Each
   per-record W or T difference is attributed by phase and function
   from retained profiles before hand-off. Loader work that the
   relocation phase or matched dispatch profiles attribute with zero
   residual is reported, not a stop. A native setup difference from
   a moved inlining boundary is reported, not a stop, when all four
   conditions of 0466's exception (seq 53808) hold: execution W and
   T deltas are zero at both sizes, with growth deltas zero and the
   native-off inner counts unchanged; the gate passes its committed
   rules; the function attribution reconciles with zero residual;
   and the call counts of the operations involved match by caller.
   Any other executed difference on a scored route stops the record.
   The fixed-route recipe does not change.
7. Hosts. Nano builds, gates and runs the corpus and the complete
   finals: the failed first final (Problem 3) and one complete final
   on the signed candidate with Decision 9's repair. The record claims
   no speed, so nothing is timed. The docs successor runs before
   publication.
8. The Results place the next record: the legacy VM retirement
   series resumes at its next row.
9. The live cache fixture needs much less resident cache, and still
   scores the accounting on a real kernel sample. The scope, its
   5 GiB `memory.high` and 6 GiB `memory.max`, the absence of swap,
   the 2 GiB reserve and the 2 GiB per worker don't change.
   - For the clean phase only, the fixture holds a fixed 768 MiB of
     private, touched anonymous memory, which the accounting does not
     credit. Before writing a file, it requires raw headroom under the
     scope's own `memory.high` of at least 4 GiB, so anonymous memory
     alone cannot cross the line.
   - It then writes and syncs one 512 MiB ordinary file. From that
     one sample's kernel fields, derived as today, it requires raw
     headroom below 4 GiB and headroom plus clean cache at or above
     it, with the scope's own `memory.high` binding. It scores that
     sample once and requires exactly one worker.
   - No further writes, retries, lowered thresholds or synthetic
     inputs to the accounting. A shortfall fails as an unmet
     precondition and keeps every observation. The anonymous memory
     is released on every exit, before the unchanged 2.5 GiB
     anonymous refusal.

   The nominal need for clean cache falls from about 1 GiB to about
   256 MiB. With no useful cache, the fixture still fails as an unmet
   precondition. The accounting, its thresholds, the admission, the
   schedule and the timeouts don't change.
10. Scope exception. The fixture repair rides in this record because
    it stopped this record's complete final, as in 0336. It changes
    only `tools/column/memory_live.py` and
    `tools/column/test_memory_resources.py`. The product change is
    the reviewed tree 0cacfa77.

## Controls

1. Map. Before any edit, Codex writes, on 1f0b911f:
   - the change surface with file and line;
   - each preparation outcome, for each constructor and signature
     class, with its line and the cause returned;
   - the tests Decision 4 adds and where they live;
   - the observer pins affected: the `prepare.rs` digest and anchors
     in `tools/column/observe_narrow.rs:29-64`, and the
     `src/column.rs` digest at line 7 if that file changes;
   - the predicted identity changes, the naming delta, the Miri pins
     and any test count change in
     `rune/tools/xtask/manifests/native.json`.

   Both reviewers accept it, and the Results cite its hash.
2. Behavior. Decision 4's tests pass. `prepare` keeps its answers:
   0468's oracle reruns byte-identical through it, and the existing
   column, Polars and root suites pass with their counts unchanged
   except for the added tests.
3. Scope. Product changes stay within the map's change surface, and
   no file under `rune/` changes. The 51 core examples keep their
   engine, stdout and exit in both native requests. The corpus passes
   its 118 programs in each mode. The defined dynamic symbols of the
   engine image and the installed client equal 1f0b911f's, or the
   map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 1f0b911f`.
5. Final. After the failed first final, one complete final on nano
   passes on the signed candidate with the repair. Its export
   identity checks and gate rows are cited in the Results, and the
   Results report the first final's failure.
6. The fixture. Its tests plant a pre-file shortfall, the raw
   boundary, too little clean cache once dirty, writeback and mapped
   pages are subtracted, the exact credit boundary, a wrong binding
   and a wrong worker count. They check the exact write and score
   counts, scoring on the same sample, and the release of the
   anonymous memory on an early exit. The fixture's test count is
   unchanged. During a Rune build on nano, evicting cache from only
   the fixture's file reproduces the first final's failure on the
   published fixture and passes on the repair, and evicting all the
   file's cached pages fails the repair's precondition before
   scoring.
