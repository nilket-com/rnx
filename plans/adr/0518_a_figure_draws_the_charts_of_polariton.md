# ADR 0518: A figure draws the charts of Polariton

Status: Proposed

Base: main at b138b93f (ADR 0517).

## Problem

ADR 0508 gave a figure lines, bars, scatters, histograms and boxes. A
script draws everything else by hand: it computes a density or a total,
lays out axes and builds polygons. Polariton has most of these charts,
with rules that were worked out one by one.

This record joins sixteen steps that were made and reviewed one after the
other. The rules named "Polariton's" are those of its `plot/kernels` at
ket 11fe0b7d, and PRODUCT numbers are its records. Where a chart differs,
the text says so. Polariton has no error bars, ranges, waterfall, trend or
values in bars, so sections E to I set rules of their own.

## Decision

### For all marks

1. Rows, names, series, colors, order, facets and refusals stay those of
   ADR 0508. A row without a number that its mark needs is left out, where
   Polariton refuses the row. Exceptions are named below. A number that is
   not finite is an error with its cell, also in a row that is left out.
2. A field that a mark does not use is an error, in the core as well as in
   a script. The core now also refuses sizes and colors on a mark that has
   none, which it passed over before. It still passes over the names x and
   y where a mark has no such column: y of a histogram, and both of a radar
   and of parallel columns. A script cannot set these.
3. Each shape counts against the limit of the page, by its rows or its
   points, before it is built.
4. A mark that leaves the plot is cut one plot side outside of it, and the
   clip hides the cut. A place more than a thousand million plot sides away
   is an error.
5. `facets` refuses marks whose scale would differ from chart to chart,
   since equal colors or shapes would not mean equal numbers: hexbin,
   heatmap, bubble, a scatter with `.color`, waterfall, parallel columns,
   and a radar without bounds.

### A. `violin(x, y)`

1. Names on one axis and numbers on the other, as for a box, whose slots,
   series and options it shares. `.bar_width` is 0.8 by default. The axis
   of the numbers is linear.
2. The drawing is Polariton's: the density to both sides, an edge of 2.5
   and a median line of 4 as long as the violin is wide there. The widest
   place of all violins of a figure has the full width.
3. The core computes the density. PRODUCT-0108 forbids that to a renderer,
   since Toron does it. Rnx has no relation before the chart, and ADR 0508
   already put bins and quartiles into the core.
4. The formula is Toron's: a Gaussian kernel with a bandwidth of 0.9 times
   the spread times n to the power of -0.2. The spread is the distance of
   the quartiles over 1.349, or of the outer tenths over 2.563 if that is
   zero, or else the standard deviation. The quartiles are exact, where
   Toron's come from a random sketch.
5. A group of equal values is a median line, half as long as the widest
   violin. Toron gives no curve then. A violin ends at its lowest and
   highest value, where Polariton draws one range for all groups.
6. A curve has two places to a bandwidth, from 128 to 1,024, and one at the
   median. A value counts up to 9 bandwidths away. If the range has more
   than 512 bandwidths, the middle is a spike with its true width at the
   median.

### B. `hexbin(x, y)`

1. Points are counted in regular hexagons, with numbers on both axes. It is
   the only mark of its figure. The grid, its start and the order of ties
   are Polariton's (PRODUCT-0143). `.radius(r)` goes from 1 to 10,000 page
   units, 10 by default; Polariton has 10 only. Rules, bounds, labels and a
   panel go with it.
2. The count happens when the plot has its final size. A point outside the
   bounds does not count, a hexagon at the edge is cut, and one without
   points is not drawn. The edge is 0.5 wide. The hexagons have a fixed
   order, so that two runs give the same bytes.
3. The color goes in equal steps from 0 to the largest count over the ramp
   `Viridis`, or over 2 to 8 colors of `palette`. An edge is a tenth darker
   than its color.
4. A key right of the plot has a bar of 15 by 145, or down to 28 in a low
   plot, and an error below that. It gets room for the digits of the number
   of all points, so that the plot does not depend on the count. If no
   point is in sight, the room stays and the key is not drawn.
   `legend().hide()` leaves out both.

### C. `heatmap(x, y, value)`

1. Names on both axes and a cell for each row, the first row at the top. It
   is the only mark of its figure (PRODUCT-0092).
2. As in PRODUCT-0088, two rows for a cell are an error, and so is a
   missing name. A cell without a value or a row stays empty and gives its
   names to the axes. Names keep the order of their rows, where Polariton
   sorts them.
3. The colors go from the lowest to the highest value, over `Viridis` or 2
   to 8 colors of `palette`, as in B. If all are equal, the cells have the
   first color and there is no key. A range that is not finite is an error.
4. `.diverging()` and `.diverging_at(v)` put the middle of the ramp
   `BlueWhiteRed` at zero or `v`, with half of the colors on each side
   (PRODUCT-0089, 0091). If zero is not between the values, the middle is
   halfway. A `v` that is not between them is an error, unless there are no
   values, and so are both words together.
5. The edge of a cell is a tenth darker than its color and 1 wide, or an
   eighth of a side below 8. It tells a white cell from an empty one.
6. The key has the name of the value column, where Polariton writes
   "Value", the two ends, and the middle of `.diverging`. Its numbers have
   three digits, or as many as they need to differ, where Polariton writes
   one decimal. Names that do not fit are an error that advises to hide the
   axis. As in ADR 0508, an axis of names has no scale, bounds or rule.

### D. `bubble(x, y, size)` and `.color(field)`

1. The radius goes in equal steps from 2 to 30 page units, from the lowest
   to the highest size, and is 2 if all are equal, as in Polariton.
   `.point_size(f)` is a factor from 0.25 to 8.
2. `.color(field)` colors the points of a bubble or a scatter by numbers,
   with the ramp and key of C. Polariton requires it. Here a bubble can
   have the color of its series instead. Both together are an error.
3. A circle has an opacity of 0.7 and an edge of 1 with 0.9. Circles are
   painted in the order of the rows, and series over each other. A scatter
   stays opaque, also with colors.
4. The spans are those of the rows that are drawn. A span that is not
   finite is an error.
5. A key of the sizes has three circles, above the key of the colors. If
   all are equal it has one, where Polariton draws three. A plot too low
   for both is an error that says the height it needs.
6. A mark with `.color` is the only one of its figure. A figure has one
   bubble mark, and others can go with it. `markers()` does not change a
   bubble, and `focus` leaves its sizes.

### E. Error bars

1. A line, a scatter and a bar take `.error(field)`, a distance to both
   sides, or `.error_between(low, high)`, the ends. They lie along the axis
   of the values. A scatter of two names has none.
2. A distance must not be negative, and the ends must lie around the value
   or on it, exactly. So a script that swaps them gets an error and no
   wrong chart, at the cost of intervals that leave out their value. On a
   logarithmic axis the lower end must be above zero. A row without a
   distance or an end has no error bar.
3. Automatic ranges hold them, and `.labels` stand beyond them.
4. The line is 1.5 wide with caps of 8, or half of the bar if that is less.
   On points it has their color and lies under them, over the series
   before; on a bar it has the ink of the plot and lies over it. `focus`
   makes only the first kind heavier.
5. A stack and all other marks refuse them. The README asks the script to
   say what they are.

### F. `bar(x, y).from(field)`

1. Each bar starts at the number of this column and ends at its value.
   Either can be larger, and the chart does not show which is the start. A
   bar without length is not drawn. An error bar lies around the value.
2. Its axis need not hold zero, an automatic range has a twentieth at both
   ends, and a logarithmic axis needs no bounds, unless the range leaves no
   room at the smallest or largest number. If another bar starts at zero,
   its rule holds. The line of the axis is then at the bottom.
3. `.labels` writes the value beyond its end of the bar, above or below. A
   row without a start keeps its place. A stack refuses `from`.

### G. `waterfall(x, y)`

1. Each number is a change, and its bar goes from the total before it to
   the one after it, in the order of the rows. Names on y make it
   horizontal. Each name is there once, in the order of its axis.
2. `.totals(names)` lists names whose bars show the total from zero. A
   value there is an error, but for the first row, which the next ones then
   start from. A name without a row and a name twice are errors. A script
   can list eight; the core has no such limit of its own.
3. A missing change leaves its place empty and the total as it is. A total
   that is not finite is an error.
4. Its series are `increase`, `decrease` and, with totals, `total`, in this
   order. They are series like any other: after a mark with series they
   take the next colors, `series_order` must name them, and a series of the
   same name is the same one. Their colors do not depend on what comes
   first in the data. A change of zero is an increase without a rectangle.
5. A line of 1 leads from bar to bar, also across an empty place. `.labels`
   writes changes with their sign and totals without a plus. The axis holds
   zero and is linear. A waterfall shares no figure with other bars, boxes
   or violins, and refuses `.series`, `.from`, error bars and `.stacked`.
   Lines, points and rules go with it.

### H. Values and colors of bars

1. A stacked bar takes `.inside(digits)`, 1 to 17: the value of each
   segment, or with `.percent()` its share without a percent sign, in the
   middle of the part in sight. It is left out if the segment is less than
   4 wider or higher than the text, where `.labels` would be an error. A
   bar without a stack refuses it.
2. A text on a color has the ink of a light or a dark page, #191919 or
   #efefef, whichever is read better.
3. If the series of a bar, box or violin is the column of its names, the
   series give colors only and the bars keep their full width, unless
   another such mark is in the figure. Before, they were thin and stood off
   their names. A name of `series_order` without a bar keeps its color and
   its row in the legend, and has no place on the axis.

### I. Names and trends of points

1. A scatter and a bubble take `.names(field)`, a column of strings. A row
   with none or an empty one has no name. A name stands right of its point,
   4 from its edge, or else left, above or below: the first place inside
   the plot that meets no earlier name and no other named point. Without
   one it is left out. It can lie over anything else.
2. At most 500 rows of a mark have a name, in sight or not.
3. `.trend()` draws the line of least squares along y for each series, from
   its lowest to its highest x, 2 wide. Points outside the bounds count,
   and sizes do not. It fits the places in the plot, so logarithms on a
   logarithmic axis. The range does not grow for it, and it is cut at the
   edge. Without two different x there is none. With `.color` it has the
   ink of the plot. `focus` makes it heavier. Both axes hold numbers.

### J. `fill_between(x, lower, upper)`

1. Polariton's rules: x increases in a series, the lower number is at most
   the upper one, and the line of `.middle(field)` lies between them. A row
   that breaks one is an error. The range reaches a thousandth of its
   length beyond, where Polariton takes at least 0.0001.
2. A row without a number ends the area, as it does a line, and the next
   whole row starts another, whose x must still be larger. A piece of one
   row draws nothing. Each series has gaps of its own.
3. The area has an opacity of 0.3, so that the grid and other areas are
   seen. Polariton has one opaque area. The middle is 2.5 wide.
4. The y axis has the name of the marks beside it, or of the middle, or of
   both sides. The legend uses the middle, or else the upper column. Marks
   are painted in the order of the figure, and each series with its middle
   over the one before. `focus` makes the middle heavier. x holds numbers
   or names. Both axes can be logarithmic and then need positive numbers.
   The area is straight between the places in the plot.

### K. `candlestick(x, open, high, low, close)`

1. Polariton's rules: a body is hollow where the number rises, filled where
   it falls, and a line where both are the same. It fills 0.7 of the least
   distance of two candles and is at least 1 by 1. x increases, and the
   lowest and highest number hold the others. A body too small for a hole
   is filled.
2. x holds numbers or names, which all get the same room, and is linear.
   The y axis can be logarithmic, with positive numbers. The range of x
   reaches half a slot beyond the ends, where Polariton cuts the first and
   last body. That of y reaches a thousandth beyond the wicks. One candle
   has a slot of 1.
3. All lines are 1.5 wide. In Polariton the wick has 3 and another color,
   and the outline and the line across have 1. A figure has one
   candlestick, of one color, and other marks go over it. The legend uses
   the column of the last number, and the y axis all four, if no other mark
   names it.

### L. `area(x, y)`

1. Polariton's rules: each series lies on the one before it, from zero;
   rows have any order; a series without a number at an x counts as zero.
   `.percent()` shows shares, from 0 to 100.
2. An x without any number divides the areas, and so does a total of zero
   for shares. Polariton draws zero there.
3. A negative number and two rows for an x and a series are errors.
   Polariton passes over them without a word.
4. The areas are opaque, with a line of the paper of 1 between them where
   something lies on a part. Polariton draws an outline of half a unit in
   another color around each. The y axis has the room of bars, and x
   reaches a thousandth beyond the areas. y is linear and holds zero, also
   with bounds, which Polariton does not ask for: an area without its foot
   looks smaller than it is. x holds numbers or names and can be
   logarithmic. Shares are scaled before the sum, for very small and large
   numbers, and the highest ends at exactly 100. A total that is not finite
   is an error. `focus` changes the colors and not the order. One x alone
   draws nothing.

### M. `pie(names, values)`

1. A figure with a pie, a funnel, a dial, a radar or parallel columns has
   no other mark, no axes, no rules and no panel. `markers()` is passed
   over.
2. Polariton's rules: slices go clockwise from the right, in 0.8 of the
   lesser side, divided by a line of the paper of 1. Here it lies between
   slices only, where Polariton draws it around each. A missing or negative
   number, a name with two rows, and only zeros are errors, since the other
   shares would be wrong.
3. The slices are the series, at most 8, in the order of the rows or of
   `series_order`, with the colors of `palette`. Polariton has no limit and
   takes the colors from a ramp.
4. `.inside(digits)` writes the value, and `.percent()` the share with a
   percent sign, at 0.65 of the radius or in the center of a whole circle.
   It is left out if its box, with 2 on each side, is not in the slice.
   Polariton shows both under the mouse only.
5. A side of the polygon is at most 0.02 away from the circle. A slice of
   zero keeps its color and its row in the legend. No rows draw nothing.
   Shares are scaled before the sum, so that no total is too large. In
   `facets` the pies share one legend and the color of each name.

### N. `funnel(names, values)`

1. Polariton's rules: stages of one height, the first 0.8 of the room wide
   and the others parts of it, each ending as wide as the next one starts,
   and the last one keeping its width; a line of the paper, 1 wide, between
   two stages. The first number is above zero and none is above the one
   before, in the order of the series. A stage of zero is not drawn. Names,
   order, limit and errors are those of M.
2. A value, or a share of the first stage with a percent sign, stands in
   its stage, or right of it in the ink of the page if it does not fit, or
   is left out. That of a stage of zero stands where the stage would be.
   Polariton always writes the value in the stage. It also draws an outline
   around the whole, which is not done here.

### O. `radar(columns)` and `parallel(columns)`

1. A row is a closed shape around a center with 3 to 12 columns, or a line
   across 2 to 12 upright axes. `.series(field)` gives the colors.
2. Polariton's rules: the first column at the top and the others clockwise;
   a range for each column, with a tenth at both ends in a radar, from 0.15
   to 0.95 of the radius; 8 rings; an opacity of 0.3, an edge of 2; a
   parallel line of 1.5 from the smallest to the largest number; equal
   numbers in the middle.
3. The range of each column stands below its name, where Polariton writes
   the scale of the first one only. `.bounds(low, high)` gives a radar one
   scale for all, with rings at its ticks. A number outside is an error.
4. The largest and smallest number stand at the ends of a parallel axis.
   Polariton writes ticks beside it, where the lines run. These numbers
   have 4 digits.
5. Names do not touch each other or leave the chart, or the error gives the
   size that is enough.

### P. `dial(names, values, maxima)`

1. Polariton's rules: half rings that fill from the left over the top, the
   first outside, around 0.8 of the height, with a radius of half the width
   or 0.7 of the height, 5 apart and equally thick to the center. Each is
   full at its own maximum, which is above zero and not below the value.
   Other rules are those of M. Polariton sorts by name.
2. `.inside(digits)` and `.percent()` write below the left end of a ring,
   and nothing where it is too narrow. Polariton shows both under the mouse
   only. Gaps shrink in a small chart, where the thickness of Polariton can
   fall below zero. What is left of a ring has the color of the grid, and a
   fixed gray in Polariton.

Not in this record: marks inside a violin, logarithmic or shared scales of
colors, numbers in cells, sizes by area, error bars on both axes, times on
an axis, and the slope of a trend as text.

## Controls

1. For each section, a test computes the places, sizes and colors by hand
   or from Polariton's formulas, upright and lying, on linear and, where
   allowed, logarithmic axes, with rows that lack a number and with none.
2. Densities equal those of a Python program to one part in 10^9, also in
   units up to 1e300. 10,000 random points are in the hexagon with the
   nearest center, and ties go where Polariton puts them.
3. Marks that leave the plot are cut, and texts are left out, moved or
   refused as each section says. Sizes that an error asks for are enough.
4. Each refusal names its field, part or cell. Limits hold at their last
   value and fail one past it.
5. The sweep of ADR 0508 over all pairs of 49 numbers has every mark, with
   its options, and logarithmic axes where they are allowed.
6. Both file engines give the same SVG and PNG bytes and the same refusals
   for a script of each section.
7. The fixtures of ADR 0508 give the same bytes as on the base.
8. A violin and a hexbin of a million rows are drawn. Their times are in
   the results.
