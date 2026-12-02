# ADR 0388: A final computes its selection once

Status: Proposed

Base: published 54dfb34c (ADR 0387).

## Problem

1. Before a final starts, before and after each stage and at the
   end, the controller checks that the run's selection still
   holds by computing the whole selection again and comparing. A
   complete final does this about 219 times.
2. When a candidate changes a package manifest, the selection
   includes the path-dependency graphs of the base and the
   candidate. Each graph unpacks an archive of the whole
   repository and asks Cargo for the metadata of every workspace
   in it. Each recheck builds both graphs again, from commits
   that cannot change during the run.
3. The withdrawn test-linking final changed three adapter
   manifests and paid for this on every recheck. The
   controller's own active time rose from 115.1 s on ADR 0385's
   final and 116.0 s on ADR 0386's to 456.0 s. The median wait
   from a stage being ready to its start rose from 0.40 s to
   1.67 s, and the longest stage started 30.0 s later. A stage's
   job tokens were held idle while the recheck ran.
4. That final also showed that its CPU time and wall time move
   by more than such a change on nano from run to run: between
   ADR 0385's and ADR 0386's finals, on work with the same
   compile units, CPU time rose by 710 s and wall time by 145 s.

## Decision

1. Within a final, the selection is computed once, at the start,
   and its result is pinned for the run. That includes the
   record, its paths, the graphs, the package manifests, the
   required gates and the stages.
2. The checks before and after each stage and at the end verify
   only what can change during a run: the pinned selection's
   form and root, the checked-out commit, a clean tree for a
   final, the digest of the checkout's files, the digest of the
   controller's policy, the written selection file, and the
   tools the selected stages require. Any difference stops the
   run as today.
3. A selection presented from outside a running final is still
   checked by computing it in full, so a forged selection is
   refused as today.
4. The selection file keeps its schema and fields. No stage
   command changes, and nothing in the engine changes.
5. The record sets no limit on time. It is judged by
   deterministic controls and one complete final.

## Controls

1. A controlled final of several stages over a scratch
   repository whose candidate changes a package manifest passes,
   and its evidence revalidates. A stand-in for git on the
   search path records each archive it is asked for and passes
   the call to the real git: there are exactly two, the base and
   the candidate. The controller has no test hook for this.
2. In the same kind of run, each of these changes made between
   two stages stops the run: a new checked-out commit, a changed
   tracked file, a new untracked file, a changed policy file,
   and a changed or deleted selection file. A forged selection
   checked from outside a run is still refused.
3. The final tool's existing controls, its format and lint
   checks, and preflight pass.
4. One complete final.
