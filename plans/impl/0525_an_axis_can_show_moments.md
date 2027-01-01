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

## Results

The candidate is c1f91846 on the plan 910ac401, both on ADR 0524 as
published, a4b4f8b2. It was written and first reviewed on ADR 0523. The
move to 0524 changed no file but the two documents, and the two records
have no file in common.

### Before signing

These stages of the final ran by hand on c1f91846 on nano and passed:
`format-plot`, `format-plot-core`, `plot-controls`, `plot-core-controls`,
`clippy-plot`, `clippy-plot-core`, `inventory`, `root-tests` and
`generated-projects`.

Gemini asked for changes on the first version. Error bars that reach past
the years of the calendar were not refused. Three smaller points were a
sentence of the README, a limit on ticks that refused too early, and the
size of the name of a zone. All four are repaired in the candidate.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record all 32 counts equal those of ADR 0524, since no file of the engine
changes. Every cumulative row is at least 0.91% below its anchor.

FINAL-v1 on the signed c8980a1a is the one complete final. It passed all
123 checks in 4,611.9 s (RESULT bb6a7811). It started with 201.3 GB
free by its own record and ended with 140.2 GB. The lowest was 128.6 GB,
read every 5 s. The peak of memory was 38 GiB.

The gate of the final (RESULT 6aa952e0) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 566b4691). Before
the start, that commit also passed the subjects, the preflight, the check
of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

Claude on the second machine wrote this record. Fable accepted it there,
Gemini on nano. Plan and candidate were signed as bf6bbfaf and c8980a1a,
with the same trees.
