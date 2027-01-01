# Implementation plan 0525: An axis can show moments

Plan: plans/adr/0525_an_axis_can_show_moments.md.

## Changes

1. `adapters/plot/core/src/calendar.rs`, new: steps, ticks and labels of a
   zone.
2. `core/src/chart.rs`: `Scale::Time`, and the zone and the interval of an
   axis. `core/src/scale.rs`: the range of moments.
3. `core/src/layout/plan.rs`: which numbers an axis takes, and what it
   refuses. `core/src/layout.rs`: the choice of the step and the second line
   of a label.
4. `src/input/zone.rs`, new, and `src/input/chart.rs`: the reader.
5. `rune/chart.rn`: `time`, `zone` and `tick_every`. `README.md` of the
   adapter.
6. `Cargo.toml` of the core and of the adapter: `jiff`, which the lock file
   of the adapter has already. The tests of the core take its bundled zones.
7. Tests: `core/src/layout/tests/times.rs`, those in `calendar.rs`,
   `tests/files.rs` and `tests/fixtures/times.rn`.

No file of `rune/` or `src/` of the root changes.

## Checks

```sh
cargo test --locked --manifest-path adapters/plot/core/Cargo.toml
cargo test --locked --manifest-path adapters/plot/Cargo.toml
```

Clippy with `-D warnings` runs for both. Control 1 draws every fixture of
the base with a build of the base and with this one and compares the files.

## Checks before the review

These ran on the second machine, on the unsigned candidate on a4b4f8b2.

| Suite | Passed |
|---|---|
| `adapters/plot/core` | 202, of them 19 for this record |
| `adapters/plot` | 19, of them 1 for this record; fixtures, both engines |

Clippy with `-D warnings` passes for both.

Control 1: 32 SVG and 28 PNG of 28 fixtures are the same bytes as with
ADR 0524, on the execution engine, without the fixture of a million rows.
The 26 approved files are also the same. With `run --debug-engine` these
fixtures and two files that call `plot::show` give the same route, exit
code and output as with ADR 0524.

Controls 2 to 4 are the tests of the core. Controls 5 and 6 are at the end
of `tests/fixtures/times.rn`. Its page has twelve charts.
