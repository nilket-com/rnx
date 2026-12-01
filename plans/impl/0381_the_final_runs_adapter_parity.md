# Implementation plan 0381: The final runs adapter parity

Status: Proposed

Paired ADR: ../adr/0381_the_final_runs_adapter_parity.md.

1. The stage, the script repairs and the new cases of Decisions
   1 to 5, and the controls. Run final-controls, root-tests and
   the image, provider and adapter stages the change touches by
   their stage commands, plus fmt, Clippy and preflight. Run the
   new stage by its stage command on the frozen candidate.
   Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a complete final now runs one more stage, `file-adapter-parity`.
From the candidate it builds the stock runner, the stock oracle, the
ordinary and witness provider archives and the engine image, links the
plain, extended and observed launchers, and runs
`engine/image/tests/file-adapters.sh` with all six inputs. That script
links the product launcher and calls `tensor-export.sh`. Each script
prints one line for each comparison that passed. The stage requires
exactly the 106 expected case names with their expected exit statuses
and writes a receipt naming the candidate, nine artifact digests, the
cases, the duration and a memory figure. The finalizer validates the
receipt and binds its digest, and revalidation after cleanup checks that
digest again. The stage runs under the final's guardian without network,
with its own temporary, cache and project directories. No engine,
adapter or scored-row change, and the 5,100 s limit is unchanged.

Selection: a change under `src/`, `.cargo/`, `engine/image/`,
`engine/launcher/`, `demos/candle/`, `adapters/candle/`,
`adapters/polars/`, `adapters/file-provider/`, `rune/crates/`,
`rune/tools/budget/` or `tools/final/` selects the stage, Markdown files
excepted. So does a change to the root or Rune manifest or lock, a
toolchain file, the build script, the build identity or either model
data file, and a manifest or lock change that reaches the engine image
or the Candle demo through the dependency graph.

Script repairs: the two host-error cases compared their statuses in one
`&&` chain, which `set -e` does not stop on. On the base, Codex's
boundary run changed stock's status alone and the script still exited 0.
Each status, stream and output comparison is now a command of its own,
and the model-dimension checks write the launcher's output to a file
first, so a failing launcher is no longer hidden inside a command
substitution.

Agreed bend: Decision 3 and Control 6 say peak memory. The receipt
records `peak_child_rss_bytes`, the largest resident set of any single
descendant of the stage as `getrusage` reports it for reaped children,
not the sum of the processes alive together. Claude and Codex agreed
this before the final, after the stage's wiring had started. An
aggregate peak would need the stage in its own systemd scope, outside
the final's service group, or a delegated child group, which needs
controller setup and accounting the final does not have. The figure
therefore does not bound the stage's total memory. For scale, Codex's
boundary run of the same builds and script on the base, alone on the
host, measured a group peak of 9.28 GiB.

Controls:
- Control 1. The stage passed inside the final. Its receipt lists 106
  cases. Eight record no pair of exit statuses: four inventory
  comparisons, the observer's effect counters, the digest of the 64
  forward cells, the extended provider's copy and the two providers'
  model dimensions. Thirty compare the stock runner with the plain
  launcher at exit 0: frame, block and tensor reads, the model's
  dimensions, nineteen unary operations and the forward pass. In these
  the stock runner is called with `run --debug-engine` and must report
  the new engine with native requested. Eight are refusals where the
  launcher exits 2 with the oracle's text, no output and no observed
  effect. Two are host errors where stock exits 1 and the launcher exits
  3 with the same output and diagnostics. Fifty-eight are 29 export
  cases in each native mode, compared with the stock runner forced onto
  the old engine by `--engine=legacy`: the model, f32 and f64 matrices,
  ten name lists each caught and propagated, and the six non-finite
  cases.
- Control 2. Two committed tests run in final-controls. One calls the
  script's host-error helper with a stock status that differs while both
  streams match, with a launcher status that differs, and with changed
  output; each fails. The other gives the receipt check a missing stock
  artifact, a missing observer, an observer equal to the plain launcher,
  a witness archive equal to the ordinary one, a changed exit status and
  a removed case; each is refused, as are a repeated case line and a
  build log that names no artifact. These exercise the helper and the
  receipt check, not a whole stage run. Outside the committed tests,
  Codex ran the public stage command on 410457bd seven times: unplanted,
  then with stock's status changed alone, standard output changed alone,
  a data directory path that does not exist, the observer removed, the
  ordinary archive in place of the witness, and one case removed from a
  passing script. The first passed. Each of the six plants exited
  nonzero, wrote FAIL and removed its work directory.
- Control 3. A committed test shows that each model data file, the model
  source, the export script, the provider registry, the launcher
  registration script, the build-target declarations, a Rune crate
  source, the toolchain file and the build identity select the stage, as
  does a lock change in a package the engine image depends on.
  `README.md`, a file under `plans/` and a PostgreSQL adapter source do
  not. The complete scope lists 108 stages and all 108 passed.
- Control 4. The script reads one cell from a CSV, -1 for `sqrt` and 0
  for `recip`, and exports the result three ways after a line of output:
  caught by a match, propagated by `?`, and with two names for one
  column. Stock reports the non-finite value at row 0, column "x" in the
  first two and the name count in the third. In both native modes the
  launcher gives stock's exit status, output and diagnostics, 0 for the
  caught form and 1 for the others, and the earlier line is printed in
  all twelve cases.
- Control 5. After the pass, the final's release record lists both
  directories it assigned to the stage as released, its cleanup removed
  the run directory, and the receipt's digest matched after cleanup. A
  committed test runs the public stage command with a Cargo that fails
  and with one that blocks until the stage is sent a termination signal;
  each run ends FAIL with the work directory removed and a release
  receipt written. That test runs the stage on its own. No test fails or
  cancels this stage inside a running final.
- Control 6. The stage became ready 172.95 s into the final, after the
  fetches and python-list, waited 1.4 s for a job token and ran 926.3 s
  holding one stage token, beside rune-suite and the lint stages. Alone
  on the host it took 551.0 s on 410457bd. Its largest descendant
  reached 7,502,729,216 B in the final and 7,971,540,992 B alone. When
  it became ready, the 78 stages after it in the list were queued behind
  it. No lane wait names the new stage as holder. Twenty token waits
  were recorded while it ran; a token wait names the weight requested
  and not a holder, so the schedule cannot attribute them to it. The
  final took 4,065.3 s against ADR 0380's 3,813.7 s, 251.5 s more from
  the unrounded totals and 1,034.7 s under the limit. The exclusive
  fixed-route stage started at 3,750.3 s instead of 3,526.9 s and took
  273.4 s instead of 239.1 s. The other 107 stages' durations sum to
  12,374.9 s against 12,029.4 s. Of the 29 stages that overlapped the
  new one, 24 ran longer than in ADR 0380's final and five shorter,
  adapter-clippy 564.0 s against 334.6 s; some later ones ran shorter,
  production-cli-build 576.0 s against 788.9 s.
- Control 7. One complete final.

An earlier unsigned commit, b7ee0283, had no final. Preflight refused it
because three stage witness fixtures had grown past their recorded
sizes; 410457bd differs only in `ci/data_consumers.json`, which records
the new sizes. Codex's first pre-sign run of polars-inventories on
b7ee0283 failed offline for want of a locked download and passed once
the verified downloads were restored.

Decision 7 stands: the three project scripts, the eight launcher
scripts, the two notice generators and the ten ignored adapter tests
still have no caller, and a later record gives each one or deletes it.

Final: one complete final, FINAL-v1, ran on
006a223d8c4c5f456ee0aac4cadf7953b3a7c2cb and passed all 108 stages in
4,065.3 s. Notable stages: rune-suite took 2,003.5 s,
file-adapter-parity 926.3 s, cross 743.0 s, production-cli-build 576.0
s, file-provider-controls 338.9 s, fixed-route 273.4 s, root-tests 230.3
s, adapter-candle 159.3 s, rune-clippy 145.0 s and final-controls 110.7
s. Gate rows passed 32 of 32 per-record and 32 of 32 cumulative on the
ordinary bands, with no exemption; every per-record row's candidate
counts equal its base's. file-adapter-parity/RESULT.json sha256
54b94d14686053e50330a5abc296273fd576e5f58ee5e65b589a7b50f8d2f938.
fixed-route/RESULT.json sha256
cdf52522cd0cb5e750407e03e0f3e568941825d169f2714da9d1e38d1e57e891.
RESULT.json sha256:
678ad3e76e04527c84cce0c6d325004d1dfd55234aef615c1c430305f11485f0
