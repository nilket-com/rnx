# ADR 0508: A plot adapter draws pages and charts to SVG and PNG

Status: Proposed

Base: published 23aef431 (ADR 0507).

## Problem

1. rnx has no plotting. The scripts of rnx-bench and rnx-utils use
   Matplotlib, headless Chrome or Inkscape for their graphics.
2. A trial drew the source-to-exit graphic of rnx-bench in plain Rune:
   241 lines, 495 elements, 130 timings, on the execution engine. Page
   layout therefore needs no Rust. Missing were the width of a text,
   fonts that travel with the file, and PNG.
3. A chart also needs scales, ticks and margins, which a script should
   not have to work out by hand. Polariton has words for this, such as
   `line("cpu", "ms").stroke_width(2)`. They run only in its own host,
   and its export needs iced, Polars and libaryon.
4. Some of its rules suit a live view and not a script. A line joins the
   points on both sides of a missing one, a negative bar is not drawn,
   and the second row for one bar is dropped without a word.
5. The graphic the maintainer likes most is a poster, rnx and Go over a
   polynomial, in rnx-utils. It needs circles, paths, opacity,
   gradients, letter spacing and its own fonts.

## Decision

### Place and layers

1. The adapter is `adapters/plot`, package `rnx-plot`, and is opt-in.
   The built-in CLI gets no new dependency. The user decided this on
   2026-12-26, with the layers below.
   - `core`, package `rnx-plot-core`, measures text, lays charts out and
     draws. It depends on no Rune, rnx, iced, Polars or libaryon.
   - `src` registers the functions, reads the arguments and limits
     input.
   - `rune/page.rn` and `rune/chart.rn` are words that return plain
     objects. Put them beside a script and declare `mod page;` or `mod
     chart;`. The words are a convenience: plain objects give the same
     output.
2. Three functions return a `Result` with a string error. A script
   writes the output with `fs::write`.
   - `plot::text_width(text, font, size)` is an `f64` in page units, of
     the face, weight and size that the drawing uses.
   - `plot::svg(page)` is a string.
   - `plot::png(page, "2x")` is bytes, at two pixels to a page unit. The
     scale is a positive decimal integer followed by `x`, and is checked
     before pixels are allocated. The execution REPL refuses this byte
     producer. Files on both engines and the legacy REPL run it.
   - `text` and `scale` are strings by signature. Another type there ends
     the program with the engine's error, and is no `Result`.
3. An unknown field, a wrong type, a number that is not finite, a cycle
   and a cut tree are errors that name the path, such as
   `items[3].width` or `items[0].figure[2].tick_step`. The engine can
   refuse an argument before the adapter sees it.
   - Of several unknown fields, the one that sorts first is named.
   - The execution engine marks a cycle and the error says `cycle`. The
     legacy reader says so for a list in itself and for a page as its own
     item. For any other cycle it names the wrong type or the unknown
     field that it meets inside. Its depth is that of the schema, so it
     always ends.
   - On the legacy engine a callback can run while its list is written,
     and the error says so.
4. Limits. `core/src/lib.rs` has those of a page (items, text bytes,
   sides, pixels, output bytes, fonts and their bytes, columns, cells,
   string bytes of columns, shapes, category slots), of a figure
   (parts), of an axis (ticks) and of a chart (series). Two more are
   beside their code: 1,000 bins, or 100 by default, and 100,000
   segments in a glyph.
   - Among them are 32 parts, 2,000,000 cells, 16 MiB of strings with
     the column names, 1,048,576 shapes and vertices, and 64 MiB of
     output.
   - Check each before the allocation it bounds. Count a column again
     each time a page uses it, and the strings of figures by themselves.
   - The execution engine copies the input before the adapter can count
     it, with 100 to 140 bytes for each value, also for input that is
     then refused (measured with lists of integers). A packed column is
     one value, though its bytes can be copied. A limit on the values
     that a host function takes belongs to the engine and is a later
     record.
   - Bins and ticks are multiples of a step. The number of a multiple is
     checked before it becomes an integer: from 2^53 on, the step is too
     small and an error. So are two neighboring multiples that are one
     `f64`.

### Pages

5. A page is an object with `width`, `height`, `background`, `items` and
   optionally `fonts`. Items are painted in order: `rect`, `line`,
   `text`, `circle`, `path`, `gradient` and `chart`.
   - A rectangle has rounded corners, a fill, an outline or both.
   - A path is a list of points, open or closed, with a fill, a stroke
     or both. `marker` in `page.rn` makes the shapes of Decision 21 from
     circles, rectangles and paths.
   - A gradient is a rectangle whose color changes along a line between
     two points, given as fractions of its sides.
   - `opacity`, from 0 to 1, is a field of every item but a chart. It
     applies to the fill and to the stroke, each by itself. The default
     is 1.
   - `track` on a text adds page units after each letter but the last,
     and counts in its width.
6. Four faces are bundled: DejaVu Sans and Sans Mono, regular and bold,
   with their license. The adapter's `THIRD-PARTY-NOTICES.md` holds it
   beside those of the locked packages. Both outputs draw glyph
   outlines, so no font has to be installed. The SVG keeps each text as
   a label for screen readers. A character without a glyph is an error
   that names it, and so is one that XML does not allow, whether the font
   has a glyph or not. There is no shaping and no kerning.
7. A page can bring fonts: a name, the bytes of a TrueType or OpenType
   file and an optional weight for a variable font. The script reads the
   file, so the adapter needs no access to files. A taken name and bytes
   that are no font are errors. A font file is trusted as the script is.
   A damaged file does not crash the parser, but one made for that
   purpose could keep it busy. Fonts of strangers need a process with a
   time limit.

### Charts

8. A chart is a page item with `x`, `y`, `width`, `height`, `data` and
   `figure`. Its rectangle includes the axes, title and legend. `data`
   is an object of columns of equal length. `figure` is a list of parts,
   each with a `kind`. In `chart.rn` a method returns a changed copy, so
   a part can be used again, and the same option set twice has its last
   value.
9. A column holds numbers (`i64` or `f64`, read as `f64`) or strings,
   and `()` and `None` are missing. The type, the length and the limits
   hold for every column. The rules of a mark hold for the columns it
   names: NaN, infinities and a missing category or series key are
   errors at the cell, such as `items[0].data.ms[4]`, also on a row that
   is left out.
10. A column of numbers can be packed, beside others that are not: `#{
    kind: "f64_le", bytes }`, eight Bytes a row, little-endian binary64
    without a header. Partial rows are an error, and no bytes are no
    rows.
    - The optional `validity` has exactly ceil(rows / 8) Bytes, the
      lowest bit first. Unused high bits are ignored. Without it all
      rows are present.
    - A clear bit gives a missing value and its payload is ignored, even
      a NaN. Rows, missing values and errors are then those of a vector.
    - A million rows cross as two buffers and not as two million nodes.
11. The marks are `line`, `bar`, `scatter`, `histogram` and `box`.
    `x_rule` and `y_rule` are no marks. They draw a dashed line across
    the plot at a value of a numeric axis, with an optional label.
    - A figure has at least one mark. The marks share the data and the
      axes and are painted in order. An axis holds numbers for all of
      them or names for all of them.
    - It has at most one of each other part, except rules, and at most
      one histogram.
12. Line and scatter keep the input order and duplicates in each series.
    A missing coordinate breaks the line of its series or leaves out its
    point. A line takes strings on x, and a scatter on both axes. A
    stroke has 2 page units and a point a radius of 3, and each takes a
    factor from 0.25 to 8. `.point_size` draws the points of a line,
    also one without neighbors.
13. A bar takes one column of strings and one of numbers, and numbers on
    x make it horizontal. On a linear axis it starts at zero in both
    directions. Decision 18 has the logarithmic one.
    - Bars and boxes of all marks share the slots of a category, one for
      each series. The slots divide the band less `category_gap`, 0 by
      default, and a mark fills `bar_width` of its slot, 0.9 for a bar.
    - A missing value leaves its slot empty. Two rows for one category
      and series are an error that names both rows, or across marks the
      later cell and the earlier part, also if a value is missing.
    - `.labels(digits)` writes the value beyond the end of each bar with
      1 to 17 significant digits. A missing bar gets none and a zero bar
      gets 0. An automatic range grows until the labels fit. Labels
      without room in explicit bounds and labels that overlap are
      errors.
    - `.stacked()` puts the series of a category on one slot, in the
      order of the legend, positive values outward from zero on one side
      and negative ones on the other. It needs a series field and a
      linear axis, and allows no second bar or box. A sum that is not
      finite is an error at the cell that makes it. Both ends are
      clipped after the sums. Labels show the total of each side that is
      not empty.
    - `.stacked().percent()` shows shares of each category, on an axis
      in percentage points, by default with the label `share (%)`. Lines
      and rules beside it are in those units. A negative value is an
      error, and a category without a positive one stays empty. Each
      other stack ends at exactly 100, also where the plain sum would
      overflow. Percent without stacked is an error, whatever the order
      of the methods.
14. `histogram(x)` counts the numbers of a column and ignores missing
    ones. Bins hold their low edge and not their high edge, and edges
    are multiples of the width. `.bin_width(w)` sets it. The default is
    the rule of Freedman and Diaconis, or of Sturges if the quartiles
    are equal, moved to 1, 2 or 5 times a power of ten. A series and a
    logarithmic x axis are errors.
    - A histogram alone has by default the label `count` and, on a
      linear axis, ticks at whole numbers. The script can set another
      label or step.
    - A logarithmic count axis needs bounds, and counts are clipped at
      its low end.
15. `box(x, y)` summarizes the numbers of each category, in either
    direction and in the slots of Decision 13, 0.6 of its slot wide.
    Quantiles interpolate between ranks as numpy does by default, and a
    line marks the median. Whiskers reach the outermost values within
    1.5 times the range between the quartiles, and each value beyond is
    a circle. Its range need not hold zero, and a logarithmic axis needs
    no bounds. A slot without values stays empty.

### Axes

16. An axis takes a label, bounds, a tick step and a scale. An axis of
    names refuses bounds, a step and any explicit scale. The label is by
    default the field, if all marks agree on it, and else none. An empty
    one removes it. Ranges come from complete observations before
    clipping, over all marks and rules.
    - A line and a box pad each end by 5% of the span and a scatter by
      10%. Linear bars and counts hold zero and get 10% on an end that
      is not zero. A percent stack adds 0 to 100 without padding, before
      other marks, rules and labels, and a histogram the range of its
      bins on x.
    - A constant gets max(1, 5% of its magnitude) on each side. A span
      below 1e-12 of its magnitude counts as constant. No values and
      bars of zero give 0 to 1.
    - Explicit bounds replace the automatic range, which is then not
      computed. They are finite, increasing and not nearly equal, and
      hold zero for linear bars. Marks are clipped to the plot, with
      their strokes and circles. A rule outside of them is an error.
    - A line vertex more than 1e9 plot sides outside is an error at its
      cell.
17. An automatic linear step is 1, 2 or 5 times a power of ten, the one
    nearest by ratio to a fifth of the span, and the larger on a tie. An
    explicit one is finite and positive and stays as it is. Ticks are
    its multiples inside the closed range, with decimal ends such as 0.3
    at 0.1, distinct labels and no negative zero.
18. `.log()` makes an axis of numbers logarithmic in base ten. A value
    that is not positive is an error at its cell, also outside of the
    bounds and on a row whose other value is missing. Values, bounds and
    labels are in the original units. Padding is in log space, with a
    decade on each side of a constant, and no values give 1 to 10.
    - Bars on it need explicit bounds, also without data, and the low
      bound is their baseline. A value below it is an error, one equal
      to it has no length, and one above the high bound is clipped.
      There is no smallest painted length.
    - Ticks are powers of ten if there are four or more, else multiples
      of 1, 2 and 5, else linear steps, else the two ends. If they
      crowd, powers alone and then every second, third and later tick
      are tried. An explicit step is an error. An explicit `linear`
      scale draws what no scale draws.
19. Labels are measured with the bundled faces. If they do not fit, an
    automatic axis tries coarser ticks, down to two. Explicit steps,
    categories and font sizes stay as they are. What still does not fit
    is an error that names the side that needs room, so the script
    decides what gives. The y label is horizontal and above the plot.
20. `.hide()` on an axis leaves out ticks, labels and grid. The rule
    where bars start stays, with the bounds and the scale.
    `.hide_labels()` keeps the grid, for charts that share an axis.
    `.hide()` wins. A title has 16 page units, or from 6 to 96 by
    `.font_size(size)`.

### Series

21. Categories and series keep the order of their first row, mark after
    mark, from left to right or from the top. A series name has one
    color in all marks. In a figure with several marks, one without a
    series field is a series with the name of its column of numbers. Two
    or more series get a legend.
    - There are eight fixed colors, in a light and a dark set that the
      background selects. A ninth series is an error. Text never takes a
      series color.
    - `palette(colors)` replaces them with 1 to 8 others. Too few for
      the series is an error.
    - `markers()` gives the points and the legend a shape by the place
      of the series: circle, square, diamond, triangle, triangle down,
      plus, cross, triangle left. Without it the points are circles. In
      the legend a line keeps its line and a bar or box its rectangle,
      and shapes are added for scatters and for lines with points.
    - `focus(names)` draws the lines and points of some series over the
      others of their mark, 1.6 times as wide and 1.3 times as large.
      Bars, boxes and histograms stay as they are, and so do order and
      colors. An unknown name is an error, and a repeated one counts
      once.
    - `panel(color)` fills the plot. What is in the plot takes its ink
      from it, also the line where bars start if it is between the edges
      of the plot. At an edge, and around the plot, the page gives it.
    - `series_order(names)` fixes order, colors, shapes and slots before
      a row is read. A series that it does not list is an error at its
      cell. A listed one without rows keeps its color, its slot and its
      place in the legend. One that only lines and points use has no
      slot.
    - `legend().hide()` leaves the legend out and `legend().only()`
      draws nothing but the title and the legend.
22. `facets(area, columns, data, field, figure)` in `chart.rn` returns a
    Result with one chart for each name in the column `field`, in the
    order of the first rows, in a grid. Each has the name as its title,
    in the size of the figure's title. All have the same series colors,
    with one legend above unless the figure hides it. Each keeps its own
    range unless the figure sets bounds. The columns are vectors, not
    packed. No rows give no items.

### Checks

23. The final builds and checks the package. Its selection refuses a
    change to a package that it does not know, and every later record
    can change what the adapter stands on.
    - There are eight new stages, so it has 123: a fetch, the tests, the
      format and Clippy, for the adapter and for its core, which is a
      workspace of its own. They stand beside those of the file provider
      and deny warnings, since there is no baseline to compare with. The
      adapter's Clippy leaves out rnx, which has its own.
    - A change to a file of either selects the checks of both. Any other
      record's complete final runs them too.
    - The other 115 stages keep their commands and their order. The
      witnesses change by a successor that names this record, and
      `witness/selection-0425.txt` keeps its bytes.
    - The notices are compared with the lockfiles by a test of the
      adapter, as the root package does with its own.

### Not in this record

24. Time scales, other bases, a second y axis, areas, densities,
    sampling, marks with data of their own, a style for one series, text
    on two lines, pictures in a notebook, a catalog entry for `:dep
    plot`, and any change to the engine, to Polariton or to rnx-bench.

## Controls

1. Each refusal has a test with its path, on both file engines. The
   limits of input and layout are tested at the limit and one past it,
   over several charts where they are shared.
2. Positions at a fixed inner rectangle, for each mark, both directions
   and both signs. Line, bar and scatter equal Polariton's mark geometry
   at `ket` 11fe0b7d.
3. 10,000 random ranges on each scale. A linear one gives 2 to 12 and a
   logarithmic one 2 or more distinct increasing ticks inside the range,
   with labels that read back as their values. Constant, empty, zero,
   signed, subnormal and very large ranges are tested by themselves.
   Bins, ticks and whole charts are tested over all pairs of 49 numbers
   from the smallest to the largest `f64` in both signs: the bins with
   25 widths and without one, the ticks with 24 steps and the automatic
   one, the charts with automatic ones. The tests have overflow checks
   and a limit of 5 seconds for each case.
4. Labels stay inside the chart and apart over a range of sizes, or the
   chart is refused.
5. Quartiles, whiskers and outliers equal those of numpy and matplotlib
   on 1,000 random sets. Every value is in exactly one bin.
6. A mark that leaves its bounds changes no pixel outside of the plot,
   in either format. A later item is drawn outside the clip.
7. SVG and PNG agree: rasterized by resvg at the size of the PNG, at
   most 0.1% of the pixels differ by more than 16 of 255. The files are
   the same with and without system fonts. A text with `<`, `&`, quotes
   or control characters gives well-formed XML or an error.
8. Both file engines give the same bytes for each fixture, packed
   columns the bytes of vectors, words the bytes of plain objects, and
   an explicit linear scale, `stacked: false` and `percent: false` those
   of their absence. A part stays as it was after a copy of it is
   changed. `run --debug-engine` confirms the engine. Both REPLs give
   the width and the SVG, and the execution REPL refuses the PNG.
9. Damaged fonts are refused or drawn and never crash: prefixes of a
   file in steps, and random changed bytes.
10. A person approves the charts of rnx-bench, light and dark, and the
    poster beside its original. The approved files keep their bytes.
11. The matrix has 130 timings and two dashes without bars. Changing
    LuaJIT Fib from 2.29 to 99.99 moves the star to Bun and rnx from
    fifth to fourth. A planted label that is too long is refused. It
    runs without Python.
12. The dependency tree of the built-in CLI is the same before and
    after. The notices file is that of the lockfiles.
13. In the final, a planted failing test, a planted lint and a planted
    format fault fail the stage of their name, in the adapter and in the
    core. A package version changed in the notices fails the adapter's
    tests. A path of either package selects exactly the six checks
    beside those of every change.
14. Reported without a limit: the size of the executable, and time and
    peak memory of the matrix and of up to a million rows.
