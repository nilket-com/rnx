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

## Checks before the review

These ran on the second machine, on the unsigned candidate on 99cbb71b.
After them only this document changed.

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
findings, none of them in a line of this record.

The library tests of Rune do not build without `fmt` and `workspace`, here
as before this record. The library itself does, plain and with `execution`
alone.
