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
