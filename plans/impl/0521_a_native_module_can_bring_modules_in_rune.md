# Implementation plan 0521: A native module can bring modules in Rune

Plan: plans/adr/0521_a_native_module_can_bring_modules_in_rune.md.

## Changes

1. `rune/crates/rune/src/module/module.rs`: `Module::script`.
   `compile/context.rs` and `compile/context_error.rs`: the list of the
   modules in Rune, and the refusals of Decision 5.
2. `worker/scripts.rs`: which modules a parsed source names. `worker/mod.rs`
   inserts them as sources and queues them before what waits.
   `grammar/tree.rs`: the two calls to walk a tree do not need `fmt`.
3. `sources.rs`: the names of the loaded modules, and those to load.
   `compile/compile.rs` loads the latter.
4. `execution/frontend.rs`: the sources of a program are read again after
   the compilation if it loaded a module.
5. `compile/unit_builder.rs`: Decision 10.
6. `src/session.rs`, `src/session/one_shot.rs`, and
   `src/session/domain_session.rs` with its files `awaiting.rs` and
   `frames.rs`: Decisions 7 and 8.
7. `adapters/plot/src/lib.rs`: the two modules and their help. Its
   `README.md` and the install command of `README.md`.
8. `tools/identity/inputs.tsv` and `tools/final/src/export.rs`: the row and
   the step of the new source file.
9. Tests: `rune/crates/rune/src/tests/module_scripts.rs`,
   `src/session/modules/tests.rs`, `adapters/plot/tests/files.rs`.

## Checks

```sh
cargo test --locked -p rune --lib --features \
  fmt,workspace,execution,capture-io,disable-io,sha2,doc,languageserver
cargo test --locked
cargo test --locked --manifest-path adapters/plot/Cargo.toml
cargo test --locked --manifest-path tools/final/Cargo.toml export
```

The times of Control 5 are of release builds before and after, in turn.

## Departures

- One more test changes, `gap_hunt/wrong_arity`. It compares both engines
  in 385 programs, and only its driver runs it. In 8 of them the stock
  engine did not refuse a wrong number of arguments. With Decision 10 it
  does, and both engines give the same record. `0521_count_updates.json`
  names the 8 programs, and the special case for them is gone from
  `contract.rs`, with its row in `naming.baseline.tsv`.

## Checks before the review

These ran on the second machine, on the unsigned candidate on 99cbb71b.
After them the test under Departures, `load_file` of `worker/mod.rs` and
this document changed. On 7c508001 the first row and `adapters/plot` ran
again with the same counts, and 216 session tests of rnx passed.

| Suite | Passed |
|---|---|
| Rune library, the wider features below | 2303 |
| Rune, the examples of its documentation | 290 |
| rnx, all test programs, default features | 863 |
| `dep_engine` and `project_sources` | 4 |
| `routing_projects`, ignored by default | 1 |
| `tools/project` | 119 |
| `adapters/plot` | 17, and the fixtures |
| `tools/final`, the tests of the export | 4 |

The wider features are `fmt,workspace,execution,capture-io,disable-io,sha2,
doc,languageserver`.

Control 1 runs in `adapters/plot/tests/files.rs`: every fixture is drawn
once with the copied files and once with the modules of the adapter, on
both engines, and SVG and PNG are the same bytes. One more test has a file
beside the script that names the modules, without a copy. Controls 2 and 3
are `module_scripts.rs`, Control 4 is `src/session/modules/tests.rs`, and
Control 6 is in both.

Control 5, the median of 60 runs each of release builds, in turn. The two
builds are of 7f347871, before Decision 10 and before the rebase:

| Script | Before | After |
|---|---|---|
| without charts | 7.0 ms | 7.0 ms |
| with a copied `chart.rn` | 14.1 ms | 13.9 ms |
| with `plot::chart` | | 13.6 ms |

What a session pays for each later input:

| Engine | No chart named | `plot::chart` named |
|---|---|---|
| execution | 0.04 ms | 3.7 ms |
| legacy | 0.29 ms | 3.8 ms |

A project with a `[runtime] path` was added, locked, built, run and run
with `--verify`, and used in a session on both engines, also on 7f347871.

Clippy with `-D warnings` passes for Rune, the adapter and `tools/final`.
For the root package, with `project-sources,test-support`, it stops at 12
findings, none of them in a line of this record. The library of Rune
without `std` gives no finding that it does not give on 0520.

The library tests of Rune do not build without `fmt` and `workspace`, here
as before this record. The library itself does, plain and with `execution`
alone.

## Results

These runs are of the first machine and used three states of the
candidate. The suites, the contracts, the corpus and the costs are of
87476412. b2ed4500 differs from it by one row of `naming.baseline.tsv`,
which the prechecks of 87476412 had asked for, and half a sentence of
this document. 7c508001 moves one call in `load_file` of
`worker/mod.rs`, drops a second lookup there and adds a sentence here.
It has the tree that was signed.

All test suites of the root package, of Rune, of the adapters, of the
project tool and of the final's own tool pass, as do the generated
projects, the notebook, the HTTP tests and Clippy. The stage of the plot
adapter draws the fixtures of Control 1.

The 57 contracts of Rune pass, among them `wrong_arity` with its 385
programs through its own driver. The corpus of the final passes with 236
rows.

The suites do not cover 49 stages of the final. On b2ed4500 all but one
of them passed, `file-adapter-parity` on its second run, since the
folder of an interrupted run had stopped the first.
`lint-package-no-std` failed: without `std` the second lookup in
`load_file` was an unused variable. 7c508001 repairs that, and the stage
passes on it, with 34 library tests of Rune and 217 session tests of the
root package. The 19 frozen contracts passed on b2ed4500. What ran on
the two earlier states was not repeated by hand on the signed tree; the
final below ran on the signed commit.

### Costs

On 87476412, `42` takes 31,498,316 instructions in place of 31,490,281,
+0.0255% with a limit of 0.2%. The six cases of the REPL take 5,843 to
6,521 fewer.

Gemini accepted 7c508001 on the first machine and Fable on the second.
The reviewer Fable of the first machine did not review this record. Plan
and candidate were signed as 80891d0f and 3de94ebb, with the same trees.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record the counts change by -0.0001% to +0.0006% against ADR 0520. Every
cumulative row is at least 0.91% below its anchor.

FINAL-v1 on the signed 3de94ebb is the one complete final. It passed all
123 checks in 4,512.6 s (RESULT 29e45bd0). It started with 193.2 GB free
by its own record and ended with 133.8 GB. The lowest was 122.5 GB, read
every 5 s; the start less the peak of the build, 72.6 GB, is 120.6 GB.

The gate of the final (RESULT cc7f86b9) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 1536bfc6). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
