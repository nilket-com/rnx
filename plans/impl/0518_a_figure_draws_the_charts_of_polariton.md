# Implementation plan 0518: A figure draws the charts of Polariton

Plan: plans/adr/0518_a_figure_draws_the_charts_of_polariton.md.

## Changes

All paths are in `adapters/plot`.

1. `core/src/chart.rs`: the kinds, and the columns that a `Mark` has
   beside x and y.
2. `core/src/stats.rs`: `Density`, beside `Summary`.
3. `core/src/layout/plan.rs`: the rules for the rows of each mark, and one
   list that refuses the fields a mark does not use.
4. `core/src/layout/marks.rs`: the marks between two axes. New files hold
   those without axes: `pie.rs`, `funnel.rs`, `wide.rs` for radar and
   parallel columns, and `dial.rs`.
5. `core/src/layout.rs`, `svg.rs`, `raster.rs`: the keys of colors and
   sizes, the names of points, and shapes that others are seen through.
6. `src/input/chart.rs`, `rune/chart.rn`, `README.md`: the words, their
   options and what `facets` takes.
7. A file in `core/src/layout/tests` for each section, with H in
   `stack.rs`, cases in `core/src/sweep.rs`, and fixtures in
   `tests/fixtures` that `tests/files.rs` runs in both engines.

## Checks

```sh
cargo test --locked --manifest-path adapters/plot/core/Cargo.toml
cargo test --locked --manifest-path adapters/plot/Cargo.toml
cargo clippy --locked --manifest-path adapters/plot/core/Cargo.toml \
  --all-targets -- -D warnings
cargo clippy --locked --manifest-path adapters/plot/Cargo.toml \
  --all-targets -- -D warnings
```

For Control 7, draw the fixtures of the base with `rnx-plot` of the base
and of this commit and compare the files. For Control 8, a script with
packed columns of a million values. The violin takes its names from a
list that the script makes.

## Results

On a second machine, with debug builds:

- The core has 151 unit tests and 19 in two other files, and the adapter
  has 16. All pass, and Clippy has no finding in either crate.
- The 11 fixtures of the base that draw charts, without that of a million
  points, give the same bytes with `rnx-plot` of 17c3cb99, whose
  `adapters/plot` is that of the base, and of this commit: 37 files of
  SVG, PNG and printed text.
- The picture of each section was looked at.

With a release build there, three runs of each. Every time is that of a
whole run of `rnx-plot`, with the reading of the columns:

- A hexbin of a million rows takes 0.21 s as SVG and 0.22 s as PNG.
- Four violins of a million rows in all take 0.65 s for either format, of
  which 0.10 s make the list of names.
- The test of ADR 0508 with a million points passes.

On the first machine, on the signed commit unless the text names the
candidate:

- The six stages of the final for the chart package pass. They hold 186
  tests.
- Control 7, on the candidate 30bbd548: with release builds of the base
  and of the candidate, the 11 fixtures give the same bytes in all 37
  files and texts.
- Control 8, on the candidate, with a release build on a quiet machine,
  three runs of each. A hexbin of a million rows takes 0.13 to 0.14 s as
  SVG and 0.15 s as PNG. Four violins of a million rows in all take 0.41
  to 0.43 s in either format, of which less than 0.10 s read the columns
  and make the names. The peak of the memory is 111 MiB for the hexbin
  and 285 MiB for the violins. Both SVG files are the same bytes as on
  the second machine.
- The engine and `rnx` are those of ADR 0517, because nothing outside
  `adapters/plot` changes. Their suites were run by the final only.

Fable accepted the plan and the candidate 30bbd548 on the second
machine, and Gemini on the first (seq 61506). It was signed as 59665a60
on plan 0a573cf6, with the same trees.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record every count is that of ADR 0517. Every cumulative row is at least
0.92% below its anchor.

FINAL-v1 on the signed 59665a60 is the one complete final. It passed all
123 checks in 4,420.0 s (RESULT a19f6d28). It started with 193.5 GB free
by its own record and ended with 134.3 GB. The lowest was 122.5 GB, read
every 5 s; the start less the peak of the build, 72.8 GB, is 120.7 GB.

The gate of the final (RESULT 82339001) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT fad0e28e). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
