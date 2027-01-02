# Implementation plan 0528: Bars and bins cover periods of the calendar

Plan: plans/adr/0528_bars_and_bins_cover_periods.md.

## Changes

1. `adapters/plot/core/src/calendar.rs`: the period of a moment, the edges
   of a range, the nearest automatic step, and weeks for periods.
2. `core/src/stats.rs`: bins of moments. `core/src/chart.rs`: the interval
   of a mark.
3. `core/src/layout/plan.rs`: the axis where bars stand, their periods, and
   what is refused.
4. `core/src/layout/marks.rs`: the band of a period. `core/src/layout.rs`:
   labels at the middle of a period and the first step.
5. `src/input/chart.rs`: the reader. `rune/chart.rn`: `every`. `README.md`
   of the adapter.
6. Tests: `core/src/layout/tests/periods.rs`, those in `calendar.rs` and
   `stats/tests.rs`, `tests/files.rs` and `tests/fixtures/periods.rn`.
   `times.rn` and `layout/tests/times.rs` no longer expect that a histogram
   of moments is refused.

No file of `rune/` or `src/` of the root changes, and no dependency does.

## Checks

```sh
cargo test --locked --manifest-path adapters/plot/core/Cargo.toml
cargo test --locked --manifest-path adapters/plot/Cargo.toml
```

Clippy with `-D warnings` runs for both. Control 1 draws every fixture of
the base with a build of the base and with this one and compares the files.

## Checks before the review

These ran on the second machine, on the unsigned candidate on 0777dbac.

| Suite | Passed |
|---|---|
| `adapters/plot/core` | 217, of them 15 for this record |
| `adapters/plot` | 19; one more fixture, on both engines |

Clippy with `-D warnings` passes for both.

Control 1: the SVG and PNG files of 28 fixtures are the same bytes as with
ADR 0525, on the execution engine, without the fixture of a million rows.
The 26 approved files are also the same. With `run --debug-engine` these
fixtures and two files that call `plot::show` give the same route, exit
code and output as with ADR 0525. One output differs as planned: the
`times.rn` of the base says that a histogram of moments is no error now.

Controls 2 to 5 are the tests of the core, and control 6 is at the end of
`tests/fixtures/periods.rn`. Its page has twelve charts. Ten faults were put
into a copy one by one. Two of them passed the tests at first, and each of
the ten now fails at least one. The first review found three more: values
inside a bar that left the plot, values that no width had room for, and bins
of a month for moments a millisecond apart. The tests for them failed before
the repair.

## Results

The candidate is 1944ced3 on the plan 631cb44a, both on ADR 0527 as
published, a96899a6.

### Before signing

- The pair accepted first was 8fafb414 on ADR 0525. The move onto ADR 0527
  changed the number, the base and the names; `adapters/plot` is the same.
- On the machine of the gate eight stages passed by hand on the candidate:
  tests, format and lint of `adapters/plot` and of its core, the list of
  Python files and the inventory. No other file than the package and the two
  documents changes, so the other stages ran in the final only.
- Line and scatter charts of a million rows are the same bytes with release
  builds of ADR 0527 and of the candidate, as SVG and as PNG.
- A histogram of a million moments in two years takes 0.06 s as SVG and
  0.07 s as PNG, with bins of a month. Bins of a day and of a week take
  0.06 s as SVG.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record every row equals that of ADR 0527 in every count. Every cumulative
row is at least 0.91% below its anchor.

FINAL-v1 on the signed c8d48878 is the one complete final of the candidate. It
passed all 123 checks in 4,719.3 s (RESULT 7cbf72da). It started with
187.8 GB free by its own record and ended with 126.4 GB. The lowest was
114.9 GB, read every 5 s. The peak of memory was 34.2 GiB.

In it `rune-suite` took 2,856 s (RESULT bc99c08c) and
`rune-contracts-exclusive` 67 s (RESULT 01d8421b). The tests of
`adapters/plot` took 323 s and those of its core 47 s.

The gate of the final (RESULT 6a38208b) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 0b66b872). Before the
start, the signed commit also passed the subjects, the preflight, the check
of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

The package was written on strix and reviewed there first. On nano Gemini and
Fable accepted the pair. Plan and candidate were signed as 6da41244 and
c8d48878, with the same trees.
