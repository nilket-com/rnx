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

## Results

The candidate is 577a20e2 on the plan a8b53673, both on ADR 0522 as
published, 271bf9e1. It was written and first reviewed on ADR 0521. The
move to 0522 changed no file but the two documents, and the two records
have no file in common.

### Before signing

These stages of the final ran by hand on 577a20e2 and passed:
`format-plot`, `format-plot-core`, `plot-controls`, `plot-core-controls`,
`clippy-plot`, `clippy-plot-core`, `inventory`, `root-tests` and
`generated-projects`.

Gemini read the code where it meets ADR 0522. A host value that is given
to a shape as a coordinate, a color or a text is refused with the error of
the VM, which names the field. `plot::svg` and `plot::png` stay on the
execution engine, `plot::show` still selects the VM.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record every count equals that of ADR 0522 to the instruction, since no
file of the engine changes. Every cumulative row is at least 0.91% below
its anchor.

FINAL-v1 on the signed 75ea6159 is the one complete final. It passed all
123 checks in 4,548.5 s (RESULT 3486198a). It started with 206.1 GB
free by its own record and ended with 145.1 GB. The lowest was 134.0 GB,
read every 5 s. The peak of memory was 35.8 GiB.

The gate of the final (RESULT d94633fc) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT cdfb0090). Before
the start, that commit also passed the subjects, the preflight, the check
of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

Claude on the second machine wrote this record. Fable accepted it there,
Gemini on nano. Plan and candidate were signed as 5a642bd8 and 75ea6159,
with the same trees.
