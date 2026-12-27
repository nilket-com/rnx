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
