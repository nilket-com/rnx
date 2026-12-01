# ADR 0379: A string parses to a number

Status: Proposed

Base: published baff4cf2 (ADR 0378).

## Problem

1. After ADR 0378 no public file entry needs the old engine. A
   trial of real workloads on baff4cf2 with file fallback
   disabled kept every stock success but lost the first
   supported outcome of every adapter workload, so file fallback
   stays.
2. Most of those losses are Candle and Polars operations. One is
   in the core language: the archived reranker of 0151 reads a
   tab-separated file and calls `f[0].parse::<i64>()?` and `f[k
   + 1].parse::<f64>()?` on each field. `str::parse` with a
   turbofish refuses as Method, so the file falls back before
   any effect.
3. The core language comes before library adapters, so string
   parsing is admitted before the Candle and Polars operations
   the trial found.

## Decision

1. `parse::<T>()` on a string runs on the new engine for each
   numeric target type that stock's `str::parse` supports,
   returning `Ok` with the same value as stock or `Err` with an
   error that behaves like stock's under `?`, pattern matching,
   `is_ok`, `is_err`, `unwrap` and formatting, on fixed and
   sliced execution.
2. A target type the new engine cannot represent with stock's
   behavior, a call without a statically known target, and every
   other use keep a located compile-time refusal no weaker than
   on baff4cf2, before any effect. The new engine never refuses
   at run time.
3. Every value is released exactly once on every exit: normal
   end, early return, `?`, a run-time error, a fuel halt and
   cancellation.
4. No new opcode or driver change, and no change to the hot
   dispatch and push paths is expected. Any check the new path
   adds runs off them. Each protected source transition is
   confirmed before signing and declared in the fixed-route
   policy.
5. No public file entry changes route, and the trial's archived
   reranker is expected to reach its next operation. Its next
   first refusal is reported in the Results.
6. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover each admitted target type with valid input,
   surrounding whitespace, signs, overflow, empty and malformed
   input, an error propagated by `?` from `main`, matched and
   formatted errors, and release on each exit of Decision 3, on
   fixed and sliced execution in both native modes, with the
   store empty afterwards. Each outcome, including printed error
   text and exit status, matches stock through the public CLI.
2. Each refused form of Decision 2 refuses at compile time with
   a located message no weaker than on baff4cf2, and an effect
   before the refusal prints once on forced and automatic
   routes.
3. All 118 public file entries keep their routes, outputs and
   exits through the public CLI in both native modes. Cross
   passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
