# ADR 0424: A file no longer selects the old engine

Status: Proposed

Base: published 09d6530f (ADR 0423).

## Problem

1. `rnx run --engine=legacy FILE` still forces the old engine on
   a file. `FileOptions::parse` in `src/lib.rs` accepts it
   before the file on every product entry that parses file
   options: `rnx run`, the installed stock helper, the
   standalone adapter and demo executables and custom
   `main_with` executables. `rnx project run` and `rnx-project
   run` forward it to the child
   (`tools/project/src/workflow.rs`). A generated image launcher
   answers it with a `legacy_explicit` route event before
   checking its image and cache members
   (`src/installed_file.rs`), and the runner's explicit arm
   skips admission. Since ADR 0422 no comparison oracle needs
   the product flag (Codex, seq 43376).
2. On 2026-12-07 the user ruled on the two programs only the
   flag could still run. The aliased `main` inside the reviewed
   Polars and Candle pair was fixed first, by ADR 0423. Losing
   the flag's bypass of an invalid image or cache is accepted:
   the ordinary launcher error remains, with no old-engine
   escape. The 2026-12-01 ruling already authorized losing
   unenrolled Polars and Candle operations in the pair, which
   ADR 0421 made terminal. Any other program that only the flag
   can run goes back to the user.
3. The flag shares the old-engine file constructor
   `src/runner.rs::legacy_file` with the automatic stock
   fallback, the retained private resume and the test-owned
   oracle, so removing the flag removes no `vm_boundaries` row.
   It removes the last product entry point that asks for the old
   engine by name.

## Decision

1. Every product file entry rejects `--engine=` before the file
   path, in any value, with a usage error saying that the file
   engine option was removed. The rejection comes before the
   file is opened, a manifest, lock or cache is read, a launcher
   is invoked, or anything is compiled or run. `--native=`,
   `--debug-engine`, `--debug-source`, the budget and source-map
   options keep their meaning. An argument after the file path,
   or after the manager's `--`, still belongs to the script,
   `--engine=legacy` included. ADR 0422's oracle keeps its own
   entry and its refusal of an engine flag.
2. `rnx project run` and `rnx-project run` reject the option the
   same way, before manifest, lock, cache, verification or
   executable-override work, and forward no engine option to any
   child. A historical executable keeps its own compiled parser
   when run directly; the current manager never hands it the
   option.
3. Generated launchers lose the `legacy_explicit` bypass and its
   route event. An invalid image or cache member reports the
   launcher's existing error, with its repair path, before
   script effects (the user's ruling). Healthy launches,
   manifest route events and retained lock, receipt and artifact
   identities are unchanged.
4. The product cannot express an explicit old-engine file run.
   The explicit branch of `runner::run_loaded` is reachable only
   from the oracle's entry, and the implementer makes the
   product's file options unable to carry the choice, by type
   where the code allows. The retained private resume keeps
   calling `runner::legacy_file` directly from `src/lib.rs`
   after the pre-descriptor query; `checking_resume()`, its
   paired rejection before the private descriptor is opened, the
   retained routes' behavior and the private callback contract
   are unchanged.
5. Out of scope and unchanged: `rnx eval`, `rnx repl`, session,
   worker, Jupyter and `:dep` engine settings; every automatic
   file route; ADR 0421's terminal refusal and its envelope; the
   eight `vm_boundaries` rows; the five `test_file_oracles`
   entries. The automatic file routes are the next records.
6. Callers move off the product flag. Product flag-success
   assertions in `tests/installed_file.rs`,
   `tests/routing_projects.rs`,
   `engine/image/tests/project-scalar-methods.sh` and
   `engine/image/tests/project-continuation.sh` become rejection
   controls; their oracle and automatic assertions stay, and the
   after-file and after-`--` tests stay.
   `tools/routing-bench/run.py`'s forced lane uses a named
   oracle executable or is retired for new revisions.
   `probes/0385/compare.rs`, `probes/float-operators/driver.rs`,
   `probes/packed-array/compare.rs`,
   `tools/column/json_parse_cost.py` and
   `tools/column/old_path.py` move to the oracle or are deleted;
   no live product caller of the option remains. The README,
   both usage texts and the routing inventory's text stop
   offering the option. Historical ADRs and receipts are not
   edited.
7. A census on published 09d6530f, frozen and run before any
   product edit, defines the loss. It reuses the 25 inputs of
   ADR 0421's cohort, restored from the archive of retired
   scratch, with their sources, fixtures and model inputs, and
   adds:
   - ADR 0423's alias witnesses;
   - ordinary stock sources and demos with arguments, a source
     map, a budget and a terminal error;
   - the standalone Polars and Candle demos, single-adapter and
     current-runtime manifests, the Postgres case that needs no
     live service, native registration and source exclusions, an
     executable override through the manager, and representative
     real retained recipes, with historical executables run
     directly and through the current manager as separate
     entries;
   - a separate launcher-fault group: a hard fault, an existing
     verified cache member that is invalid or cannot be opened,
     which is terminal; and, if covered, storage that cannot be
     created or written, which takes the existing sealed-member
     path (`storage`, `cached_bundle` and `launch_bundle` in
     `src/installed_file.rs`). Each class freezes its own
     expected outcome.

   Each applicable case runs with the flag and with default
   selection, native code off and on, through the verified
   manager and the direct executable, on the reviewed pair and
   the stock image, the bare runner, and the current-runtime and
   retained routes. Both arms get the same source, input, argv,
   budget, environment and clean effect state. Every cell
   records exit, stdout, stderr, effects and their count, the
   route event apart from user stderr, and the source,
   executable, lock and receipt digests. The oracle is an
   independent output check only. Unique programs are counted
   apart from command cells.
8. The census classifies each program as: explicit-only success,
   both succeed alike, both succeed with a difference, earlier
   failure, route-only difference, or invalid evidence. Before
   any edit, Claude and Codex review every explicit-only success
   and every both-succeed difference in script output or
   effects, since a forced arm can carry a capability even when
   the default arm exits zero. Any such case outside the
   authorized Polars and Candle operations and the accepted
   launcher bypass stops the record and goes to the user.
   Route-only differences are reported apart. An
   invalid-evidence cell is repaired or reported unresolved;
   while any remains, the census supports no no-loss conclusion.
   On the candidate the frozen matrix replays:
   - default-selection cells keep their frozen outcome;
   - flag cells on current product parsers and on both current
     manager entry points give the usage error of Decision 1
     with no effects, the manager's even when the selected child
     is a historical executable, with evidence that the child
     never starts;
   - a historical executable run directly keeps its frozen
     outcome in both arms;
   - in the launcher-fault group a current launcher given the
     removed option rejects it while parsing arguments, before
     the broken cache is touched, and its default invocation
     keeps the frozen launcher outcome of its class.
9. No new engine value, route event, payload variant or
   dependency. The fixed-route gate keeps all 32 plus 32 rows
   and their bands; its on and off scores use automatic
   selection. There is no new per-record timing target; the
   complete final keeps its 5,100-second deadline in
   `plans/impl/0338-final-limits.json`. One candidate, one
   scored gate, one complete final.

## Controls

1. The frozen census of Decisions 7 and 8 and its classification
   receipt, with no unauthorized explicit-only success.
2. The candidate replay of Decision 8, with its receipt.
3. Rejection witnesses for `rnx run`, an installed helper, an
   adapter executable, `rnx project run`, `rnx-project run` and
   a generated launcher, each showing no file read, manifest
   work, child start or effects; after-file and after-`--`
   witnesses showing the argument reaches the script.
4. A launcher-fault witness: a hard fault on an existing
   verified cache member gives the launcher error with no
   effects and no route event; any covered storage-unavailable
   case keeps its frozen sealed-member outcome.
5. The source inventory shows `vm_boundaries` and
   `test_file_oracles` unchanged, and no product caller passes
   the option.
6. The Rune suite, the corpus in both native modes and the
   gate's rows are unchanged in outcome, and one complete final
   passes.
