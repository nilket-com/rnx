# Implementation plan 0508: A plot adapter draws pages and charts to SVG and PNG

Plan: plans/adr/0508_a_plot_adapter_draws_pages_and_charts_to_svg_and_png.md.

## Steps

1. The core: fonts, pages, the two renderers, then scales, layout, marks,
   statistics and series. The first cases are the fixed examples below.
2. The words in `rune/page.rn` and `rune/chart.rn`, and `rune/matrix.rn`
   as a complete example.
3. The reader in `src/`: one reader for legacy values and for the trees
   of the execution engine, with the same limits. Register `text_width`
   and `svg` as tree functions and `png` as a tree producer whose
   certificate is a `Result` of bytes.
4. The rows of the three registrations and of the executable in the
   routing inventory, and the four fonts in `ci/data_consumers.json`. The
   notices, from both lockfiles, by a shell script, since no Python file
   may be added.
5. The file fixtures on both engines and the REPL tests.
6. The final: the catalog, the selection, the admission order, the count
   that host mode accepts, the downloads of a clean run, and the
   witnesses, edited from this plan and not from the tool's output.
7. The controls, then Results.

## Fixed examples

Inner origin (0, 0), y downward, positions within 0.001 page unit.

1. Line, 440 x 440, domains [2, 46] and [0, 44]: (44, 2), (4, 22),
   (24, 42) visit (420, 420), (20, 220), (220, 20).
2. Bars, 440 x 440, domain [0, 88]: (A, a, 80), (A, z, 60), (B, a, 20),
   (B, z, 40) have width 99, left edges 5.5, 115.5, 225.5, 335.5 and
   heights 400, 300, 100, 200. Rows in the order B/z, A/a, B/a, A/z give
   B then A and z then a, with heights 200, 100, 300, 400.
3. Scatter, 480 x 240, domains [0, 48] and [0, 24]: (4, 22), (24, 12),
   (44, 2) lie at (40, 20), (240, 120), (440, 220).
4. Log line, 600 x 300, x in [1, 1000], y in [0, 100]: (1, 0), (10, 50),
   (100, 100), (1000, 50) visit (0, 300), (200, 150), (400, 0),
   (600, 150). Log bars 1, 10, 100, 1000 with bounds [1, 1000] have
   lengths 0, 100, 200, 300.
5. Stack, 400 x 200, bar width 0.8, bounds [-5, 15], A = (3, -2, 4): the
   segments run from y = 150 to 120, 150 to 170 and 120 to 80. Shares of
   (1e308, 0, 1e308) and of (5e-324, 0, 5e-324) split exactly at 50%.

## Results

Outcome: done on strix (i9-14900K) in eleven steps, each with a draft
record and a review by the other author, and put together as this record
afterwards. The plan above was therefore written after the code. Claude
wrote the core, the words and the examples. Codex wrote the reader and
its tests, and planned the packed columns and the stacks.

- On ADR 0507, with this code: 439 root library tests, the module, REPL,
  worker and session tests, 29 kernel tests, 96 core and 13 adapter
  tests, the file harness with its million-row cases on both engines,
  Clippy for the core and the adapter, and the development preflight on
  the staged tree pass.
- Planted faults, to show that the comparisons can fail: a name that the
  gate forbids stops the preflight, another version in the notices stops
  their check, points 1% larger and one other color change 10 of 26
  drawings, and one space after the SVG on one engine stops the file
  harness.
- Control 1. The file fixtures and the REPL tests check over 200
  refusals with their paths on both engines, and the core has tests for
  its limits. The limit of segments in a glyph has none, since no font
  at hand reaches it. At 1,000 columns, 2,000,000 cells or 16 MiB of
  strings over two charts the reader goes on to the third item, and one
  more stops at the second.
- Control 2. The fixed examples hold within 0.001 page unit, in tests.
- Control 3. Done on both scales, with the full positive range of `f64`
  and subnormal ranges.
- Control 3, the sweep: every pair of numbers gives bins, ticks or a
  chart, or an error, in 2 seconds. On the code before the review the
  same tests fail: with a panic in a debug build, and in a release build
  with "no end" after 10 seconds.
- Control 4. Texts stay inside and apart at 88 widths, each with a
  linear and a logarithmic chart. Charts that refuse to draw are
  skipped.
- Control 5. Equal in every bit to matplotlib 3.11.2 with numpy 2.5.5 on
  1,000 random sets.
- Control 6. In tests, for both formats.
- Control 7. By hand with resvg 0.51.0 at 2x. At most 105 of 1,024,000
  pixels (about 0.010%) differ by more than 16 of 255 in the charts of
  rnx-bench, and 0.004% in the poster. Without system fonts both files
  are the same.
- Control 8. The fixtures assert the engine and compare the bytes.
- Control 9. 200 prefixes and 400 changed files did not crash the
  parser.
- Control 10. The maintainer approved the 24 chart files and the poster.
  At 1600 x 1238, 0.49% of the poster's pixels differ from the original
  by more than 16 of 255, since its line ends are round and ours are
  flat. The 24 chart files keep their bytes on ADR 0507, and so does the
  poster.
- Control 11. By hand on the report of 2026-12-12, 495 elements. The
  planted name needs 296.2 units and has 190.
- Control 12. Unchanged, 474 lines. `third-party-notices.sh --check`
  passes. Eleven packages of rnx's own graph ship no text and are
  listed.
- Control 13. Each of the six stage commands of the catalog passes and,
  with its planted fault, fails with exit 101, or 1 for the format. So
  does the adapter's test command with png 0.18.2 in the notices. These
  ran as commands and not under the final's controller, here and again
  on nano, where each of the six faults failed the stage of its name.
  The final ran the six clean stages. The selection is a test in
  `tools/final/tests/selection_policy.rs`.
- The tests of `tools/final`: 455 pass and 3 fail, and the same 3 fail
  on ADR 0507 on this machine: a runs directory with too long a path, no
  Valgrind, and `controller-controls`. On nano all 458 pass. Before the
  witnesses of the lock inventory had the adapter's lock, 2 tests of
  `cross.rs` failed too.
- Control 14. The executable has 30 MB. The matrix takes 14 ms and 19
  MiB as SVG, 67 ms and 40 MiB as PNG. A million rows, packed, on the
  execution engine, as median time and largest peak memory:

  | Mark | Format | ms | MiB | Output bytes |
  | --- | --- | ---: | ---: | ---: |
  | line | svg | 488 | 137 | 17,678,602 |
  | line | png | 280 | 254 | 8,171 |
  | scatter | svg | 709 | 265 | 58,726,690 |
  | scatter | png | 1,892 | 268 | 78,297 |

  The times are from the steps that added each part, and were not taken
  again on this commit. A column of 10,000,000 integers, which is
  refused, takes 1,254 MiB at its peak on the execution engine, and 274
  MiB without the call. The review measured 3,817 MB for 30,000,000, and
  569 MB on the legacy engine.

### Found by the reviews

Each is fixed and has a test, unless it says otherwise.

- A page 0.00001 wide was written as width 0. A side is at least 1 now.
- Bounds did not help data whose own range is too large. Cut line
  segments, dashes and ticks were not charged to the limit of shapes.
- A subnormal range had one tick, and a rounded step skipped two of six.
- The quartiles of equal subnormal values were 0.
- The label of an upright rule could leave the plot on the left.
- Texts on a light panel in a dark page could not be read.
- The shared legend of `facets` had all rows, so bars of different
  charts were refused as duplicates.

The review of the finished package by two other models found:

- A histogram over a range near the largest `f64`, or with a width far
  too small for its numbers, never ended in a release build. No limit
  of the engine ends a host function.
- U+FFFF has a glyph in the bundled fonts, and the SVG with it was not
  well formed.
- Labeled bars of 1e306 were refused, a margin could ask for a chart of
  infinite width, the two ends of a gradient could be one point in the
  files, the line where bars start did not follow the panel, and an
  outline of a damaged font could have points that are not numbers.
- The legacy reader called a list that is being written a wrong type.
- Near the smallest numbers an automatic histogram could have 101 bins,
  since each edge is rounded by itself. Codex found this in the repairs.
- What it says about cycles, about a wrong type for `text` or `scale`,
  and about the engine's copy of the input is in Decisions 2 to 4 now.

### Departures

- No tolerance was set before the matrix was compared in both formats,
  so its 21 of 5,188,160 pixels are an observation and not a pass. The
  0.1% of Control 7 came with the charts.
- Controls 10 to 12 and the comparison with resvg were run by hand and
  are not tests.
- The two million-row files are read inside of the timed run.
- A histogram, a box, a stack and a figure with several marks have not
  been approved one by one.
- A change to `adapters/plot/src/lib.rs` alone selects neither the stage
  `inventory` nor the root tests, though the routing inventory holds the
  text of its registrations. The root tests and a complete final do
  compare them. The Candle adapter has the same gap, and a later record
  closes both. The two packages are not in the comparison of test
  inventories yet, since there was no base to compare with.

### On nano, before the final

The engine, its helper and rnx are the same bytes as those of ADR 0507
(SHA-256 458b7b44, 7fff618d and a4649bae), so no program and no prompt
starts slower: `42` takes 31,545,375 instructions on both. The root
suites passed 845, 773 and 784 tests, as on ADR 0507. The gate passed
all 32 per-record and all 32 cumulative rows, and the run on the signed
commit in the final's mode gave the same 64 rows.

### The final

FINAL-v1 on the signed 3f62e7b9 is the one complete final. It passed all
123 checks in 4,274.4 s (RESULT 5a6514a2). The six stages of the two
plot packages took 273.6 s together, and two more fetch their crates.
Its gate (RESULT e4b6e52a) gave the same 64 rows again. It started with
231.2 GB free by its own record and ended with 172.2 GB. The lowest was
161.2 GB, read every 5 s; the start less the peak of the build is 159.3
GB. The user's history file is unchanged: SHA-256 24fab795.
