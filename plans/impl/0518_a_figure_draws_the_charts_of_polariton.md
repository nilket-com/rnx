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

Not run yet: the gate, and Control 8 on the first machine.
