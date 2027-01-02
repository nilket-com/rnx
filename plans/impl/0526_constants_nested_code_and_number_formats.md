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

## Results

The candidate is 9acbcde1 on the plan 9ba60984, both on ADR 0525 as
published, 0777dbac. Most long runs used two states before it:

- 09538e94 has the same engine. It ran the gate, 107 stages of the final by
  hand, the root tests and the comparisons by Fable.
- 59490afa has one change of a test helper: the programs of a constant test
  share one context. It ran the library suites and the long Miri tests.
- 0799044a differs from it only in documents. It was signed as f1be4e53 and
  ran the first complete final.
- The candidate differs from that only in tests and both documents. 15 test
  files change what they expect or pin, and one test is new.

### Found before signing

The root tests found a fault that the comparisons of the first version had
missed. A print in a constant refused the file even where the print was
never reached. A constant now runs until it reaches an effect, and only that
refuses the file. Gemini then found that a print held in a variable printed
while the file was compiled, and that a real error could be taken for an
effect. Each effect now stops at a place of its own, and only that place
refuses. Both have tests.

### Before signing

- The library suites passed without optimization: 115 tests of depth, 2,590
  with native code, 2,229 with serde and 650 of the legacy VM.
- 113 root tests passed.
- Twelve tests passed under Miri. The four long tests of
  `constant_program` in the Miri list took 479 to 967 s, side by side. With
  a context for each program two of them had taken 5,769 and 6,645 s, and
  `patterns` was stopped after more than three hours and a half without a
  result. The fifth ran without its row with an endless loop.
- 14 programs of two files whose constants reach or pass by an effect, and
  94 programs by Fable, gave what the plan says.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record 25 of 32 rows equal those of ADR 0525 in every count, and no other
row moves by more than 0.0004%. Every cumulative row is at least 0.91% below
its anchor.

FINAL-v1 on f1be4e53 failed after 2,174 s. `cross` expected that the engine
refuses a printing `const fn` in code that never runs, and the inventory of
`rune-suite` that it refuses `stringify!`, `file!` and `line!`. This record
makes all four run. No stage by hand had covered the two.

After that repair `cross` and the two oracle builds that had not run passed
by hand on c362f3b0. The whole `rune-suite` failed there, in a part that
FINAL-v1 had not reached. Rows of seven contracts expected a refusal where
the engine now gives the answer of the VM; seven of the rows repeat a name
in a pattern. The plan had not named that change; Decision 5 now does, and
it replaces an older ruling. Fable compared 69 programs with repeated names
with the VM, with native code on and off: no difference. On the candidate
the whole `rune-suite` passed in 2,026 s (RESULT 6fbe9c80) and
`rune-contracts-exclusive` in 87 s (RESULT 7dd3ee7e).

FINAL-v2 on the signed 3cb7545c is the one complete final of the candidate.
It passed all 123 checks in 4,764.0 s (RESULT 0a55739a). It started with
186.3 GB free by its own record and ended with 125.3 GB. The lowest was
113.7 GB, read every 5 s. The peak of memory was 30.5 GiB.

The gate of the final (RESULT e5195de4) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 6d8321d3). Before the
start, that commit also passed the subjects, the preflight, the check of the
approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

### A correction to ADR 0524

The Results of ADR 0524 say that two routing tests differ between its states
9ec2bc21 and 27bab422. They do not. Only documents and the route policy do.

Claude wrote this record. Gemini and Fable accepted the pair. Plan and
candidate were signed as 102d4998 and 3cb7545c, with the same trees.
