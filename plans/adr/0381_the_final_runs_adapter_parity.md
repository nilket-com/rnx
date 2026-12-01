# ADR 0381: The final runs adapter parity

Status: Proposed

Base: published e1eddaaa (ADR 0380).

## Problem

1. ADR 0380's comparison of the linked image with stock rests on
   `engine/image/tests/file-adapters.sh` and the scripts it
   calls. No stage of the final runs them, so the comparison was
   a hand run before signing. Every coming adapter enrollment,
   and the acceptance of removing file fallback, will rest on
   the same scripts.
2. One status check in that script cannot fail. It joins the
   stock and checked exit-status tests in one `&&` list, and
   under `set -e` a failure of a test that is not the last does
   not stop the script. With stock's status changed from 1 to 0
   and both output streams unchanged, the published script still
   returns 0.
3. A file can reach a non-finite tensor today, for example the
   square root of -1 read from a CSV, and its export then fails
   in stock with a located error. The script has no such case.
4. Measured on e1eddaaa, building the script's six inputs from
   empty targets and running it takes 544.6 s and peaks at 9.28
   GiB; the script alone takes about 12 s. No existing stage
   produces the release stock runner, the stock oracle, the two
   provider archives or the observable image it needs.

## Decision

1. A complete final runs one new stage, `file-adapter-parity`.
   From the candidate checkout it builds the stock runner, the
   stock oracle, the ordinary and the witness provider archives,
   the observable engine image and the three launchers, and runs
   `file-adapters.sh` with all six inputs. The stage passes only
   if the script passes.
2. A required-scope final selects the stage for a change to
   anything the stage builds from or runs: the engine image and
   launcher, the file provider, the Candle and Polars adapters,
   the demo builder and inventory, the model and its data, the
   runtime and Rune code compiled into the image or oracle, the
   scripts, the stage itself, and the manifests, locks and
   toolchain behind them. An unrelated documentation change and
   a PostgreSQL-only change do not select it.
3. The stage fails closed. A missing input, tool, observer,
   provider variant or case fails it. It uses no network.
   Everything it writes lives under the final's owned disposable
   paths and is removed on pass, failure and cancellation. Its
   receipt names the candidate, the artifacts with every
   provider variant, each case and its outcome, the duration and
   the peak memory, is checked after cleanup, and does not
   depend on a deleted binary.
4. Every status comparison in the scripts stands alone, so a
   difference in exit status with identical output fails the
   run.
5. `tensor-export.sh` gains the tensor failures a file can
   reach: a NaN and an infinity, each caught and propagated, and
   a bad names list competing with a non-finite cell. Failures
   no file can reach yet, a wrong rank, an empty axis and an
   unsupported element type, stay with the Candle test that
   builds those tensors directly.
6. The engine, the adapters and the scored rows do not change.
   The final keeps its 5,100 s limit and the ordinary gate. The
   time the stage adds is measured by this record's final
   against ADR 0380's 3,813.7 s.
7. The other committed entry points that no stage calls are not
   decided here: three project scripts under
   `engine/image/tests`, the eight scripts under
   `engine/launcher/tests`, two notice generators and ten
   ignored adapter tests. A later record gives each a caller or
   deletes it.

## Controls

1. The stage passes on the candidate inside the complete final,
   and its receipt lists the cases that ran.
2. Tests show that each of these fails the stage: an exit status
   that differs while output is unchanged, a missing input, a
   missing observer, the wrong provider archive, a removed case
   and a planted output difference.
3. Selection tests show that a fixture-only, a script-only, a
   registry-only and a build-recipe change each select the
   stage, and that an unrelated documentation change and a
   PostgreSQL-only change do not. The complete scope lists 108
   stages.
4. The new non-finite cases give stock's exit status, output and
   diagnostics in both native modes, with the output printed
   before the failure.
5. After a pass, a failure and a cancellation, the final's
   accounting finds nothing left behind.
6. The Results record the stage's duration and peak memory, the
   time it waited for resources, and the final's total beside
   ADR 0380's.
7. One complete final.
