# Implementation plan 0523: Shapes lie at positions of the axes

Plan: plans/adr/0523_shapes_lie_at_positions_of_the_axes.md.

## Changes

1. `adapters/plot/core/src/chart.rs`: `Part::Shapes` with `Shapes`, `Form`,
   `Place` and `Each`.
2. `core/src/layout/shapes.rs`, new: positions, heads, dashes, texts.
   `layout/plan.rs` places the shapes after the marks, `layout/marks.rs`
   draws both in the order of the figure, and `layout.rs` lays out a figure
   without a mark.
3. `core/src/svg.rs` and `core/src/raster.rs`: a shape with an opacity and
   an area with an edge.
4. `src/input/shapes.rs`, new, and `src/input/chart.rs`: the reader.
5. `rune/chart.rn`: the words. Both `README.md` files.
6. Tests: `core/src/layout/tests/shapes.rs`, `tests/files.rs`,
   `tests/fixtures/shapes.rn` and the three plot types beside it.

No file of `rune/` or `src/` of the root changes.

## Checks

```sh
cargo test --locked --manifest-path adapters/plot/core/Cargo.toml
cargo test --locked --manifest-path adapters/plot/Cargo.toml
```

Clippy with `-D warnings` runs for both. Control 1 draws every fixture of
the base with a build of the base and with this one and compares the files.

## Checks before the review

These ran on the second machine, on the unsigned candidate on 271bf9e1.

| Suite | Passed |
|---|---|
| `adapters/plot/core` | 183, of them 13 for this record |
| `adapters/plot` | 18, and the fixtures on both engines |

Clippy with `-D warnings` passes for both.

Control 1: 31 SVG and 27 PNG of 27 fixtures are the same bytes with the
base and with this candidate, on the execution engine. The fixture with a
million rows was not drawn. The 26 approved files, 24 of
charts and 2 of the poster, are also the same bytes.

With `run --debug-engine` these 27 fixtures and two files that call
`plot::show` give the same route, exit code and output as the base: the
fixtures run on the execution engine, and the two files on the legacy
engine. `shapes.rn` runs on the execution engine.

Control 2 is `tests/fixtures/shapes.rn` with `contour.rn`, `quiver.rn` and
`events.rn`. The four figures of its page with a finer grid of contour
lines take this time in a release build on 8ef73cb5, start to PNG, one run
each:

| Grid of the contour lines | Time |
|---|---|
| 49 by 33 | 0.17 s |
| 121 by 81 | 0.50 s |
| 241 by 161 | stops at the work limit, which `--budget` raises |

The legacy engine counts more work: it stops at 49 by 33 in a build with
debug assertions. The fixture has 25 by 17.

Controls 3 and 4 are `core/src/layout/tests/shapes.rs` and the refusals at
the end of the fixture.
