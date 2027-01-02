# Implementation plan 0526: Constants, nested code and number formats run on the execution engine

Plan: plans/adr/0526_constants_nested_code_and_number_formats.md.

## Changes

Paths are below `rune/crates/rune/src/` unless they start at the root.

1. `execution/lower/spine.rs`, new: a long run of first operands is lowered
   in pieces of 16 levels. The bound of 128 levels is here too. Brackets
   take no level.
2. `execution/lower/patterns.rs` and `execution/lower.rs`: any expression is
   the value of a pattern, type tests of ranges, the source macros.
   `call_known` holds the functions of the library, so that a nested call of
   the script needs less stack. `type_binary` and `short_circuit` leave
   `binary` for the same reason.
3. `execution/format_spec.rs` and `execution/heap/formatting.rs`: the number
   formats.
4. `execution/constant_program.rs`, new: a constant and a folded call as a
   program of its own, and the limits. `execution/frontend.rs` gives it a
   collector. `stop_at_effects` in `execution/code.rs` lets each print and
   each call of the host fail at a place of its own, and only a failure there
   refuses the constant. `execution/execute/cross.rs` does the same for `dbg`
   as a value, which prints without a body.
5. `execution/constants.rs`: the interpreter of trees goes, and with it
   `constant_loops.rs` and `constant_patterns.rs`.
6. `compile/const_eval.rs`, `query/query.rs` and `query/mod.rs`: the compiler
   asks the engine, and the query keeps the work and the bytes spent.
7. `src/runner/execution/checked.rs` of the root: one way out of a file,
   which closes it.
8. `src/session/domain_session.rs`, `src/session/remedy.rs` and
   `src/config/execution.rs` of the root: sessions and settings files.
9. Tests: `execution/constant_program/tests.rs`, `execution/tests/gap_hunt`,
   `tests/routing_paths.rs`, and the tables `tests/fixtures/settings_files.json`
   and `tests/fixtures/session_parity.json`. The Miri lists of the removed
   files go. Root tests, `src/verification/census/module_trees.rs` and
   `engine/image/tests/builtin-file.sh` used a printing `const fn` as the
   refused program and now use a printing constant.
   `compile/context/embedding_inventory.rs` expects that the engine runs
   `stringify!`, `file!` and `line!`.
   Rows of seven contracts in `gap_hunt` change from a refusal to the answer
   of the VM: seven repeated names, the number formats and 128 nested calls.
   Two rows of `tuple_let` now meet the bound of depth in the pattern.
10. `tools/identity/inputs.tsv` and `tools/final/src/export.rs`: the source
   files of the engine, and how the gate reads a tree before this record.

## Checks

```sh
cargo test --locked -p rune --profile engine-dev --lib --features fmt,workspace,native-code,capture-io,disable-io,sha2
cargo test --locked --test routing_paths
```

## Before the review

A release build of this source ran the program sets of Controls 2, 6 and 7
against the VM. No run differs beyond what the plan names. In the sets,
"folded" stands for the 12 programs with folded calls and their arguments.

| Set | Programs | On the engine | Differ from the VM | Of these, the VM fails |
| --- | ---: | ---: | ---: | ---: |
| Values for `match` | 231 | 231 | 2 | 1 |
| More values for `match` | 108 | 99 | 0 | 0 |
| Depth | 326 | 316 | 12 | 12 |
| Formats and macros | 632 | 611 | 351 | 351 |
| Harder constants | 87 | 57 | 1 | 1 |
| Folded | 12 | 11 | 8 | 5 |

In the depth set 10 programs of more than 125 steps to the right stay
refused, and the VM runs them. In the census the engine refuses five that
the VM runs: two of depth, and those with too many functions, locals and
types. Six print something else. In five it is the address of an object,
with or without `::` before its type. The sixth has a `main` without `pub`.

Long runs of first operands: 271 forms at 75 lengths from 88 to 1,023, with
locals that change on the way, and inside 0 to 64 blocks. All 19,725 runs on
the engine give the output of the VM. The other 600 start inside 50 and 64
blocks, which is more than 95 levels, and are refused.

The three configurations of the library suites passed, unoptimized: 2,589
tests with native code, 2,228 with serde and 650 of the legacy VM.

The cost in user instructions on one P core of nano, the least of 7 runs,
against a build of the base:

| File | Base | Here | Change |
| --- | ---: | ---: | ---: |
| `main` returns 42 | 29,003,396 | 28,996,809 | -0.02% |
| one `println!` | 29,139,535 | 29,111,294 | -0.10% |
| 300,000 calls | 39,269,885 | 39,274,857 | +0.01% |
| 50 constants | 32,884,626 | 33,777,684 | +2.72% |

A constant like `3 * 2 + 1` thus costs about 18,000 instructions more than
with the interpreter of trees.
