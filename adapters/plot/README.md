# rnx-plot

ADR 0508: draws a page of rectangles, lines and text to SVG and PNG from a Rune script. It is opt-in. The
built-in CLI does not contain it.

## Get it

At the prompt of an `rnx` installed from a revision with ADR 0513 or later, enter `:dep plot`. Cargo fetches and builds the adapter, then rnx restarts the
session with `plot` available. It needs Rust, Git and native build tools, and the network the first time. The
restart loses the bindings, so begin with it. `:dep plot polars` gives both.

```text
[1] > :dep plot
[1] > plot::text_width("hello", "sans", 12)
[1] Ok(28.998046875)
```

The words for charts and pages come with it as `plot::chart` and `plot::page`. `:help plot::chart::line` shows how one is called.

A script needs a project. With an `rnx.toml` that declares the runtime and the script as its entry:

```sh
rnx project add --manifest rnx.toml plot
rnx project lock --manifest rnx.toml
rnx project build --manifest rnx.toml
rnx project run --manifest rnx.toml
```

A project with both Candle and Polars and nothing else runs its files in the embedded file engine. With `plot` beside them it runs
them as other projects with adapters do, so adding `plot` changes which engine runs the files.

## The calls

- `plot::text_width(text, font, size)`: the width in page units.
- `plot::svg(page)`: the page as a string.
- `plot::png(page, "2x")`: the page as bytes, with two pixels to a page unit.

Each returns a `Result`. Write the output with `fs::write`. The execution REPL refuses `plot::png`; files on
either engine and the legacy REPL run it.

## Show a plot in a notebook

Use a matching `rnx-jupyter` kernel with `rnx-plot` as its worker. On
either engine, end a cell with the picture and no semicolon after it:
`plot::show(page)?` shows it, and `plot::show(page)?;` shows nothing.

```rune
let orders = #{ day: [1, 2, 3, 4, 5], count: [12, 18, 15, 22, 30] };
let pic = plot::show(plot::chart::sheet(640, 360, "#ffffff", orders, plot::chart::figure([
    plot::chart::title("Orders per day"),
    plot::chart::x_axis().label("Day").tick_step(1),
    plot::chart::y_axis().label("Orders"),
    plot::chart::line("day", "count"),
])))?;
pic
```

This shows a 1280 by 720 PNG at 640 by 360 page units. Enter `pic` in
another cell to display it again. The REPL prints `<plot 640x360>`.
The notebook keeps that label when the PNG exceeds 1 MiB. Use
`plot::png` in a file to save a larger image.

A mistake in the page is an error that names the field. After
`plot::show(page)?`, only the execution engine prints it:

```text
error: width: must be from 1 to 20000
```

The legacy engine, which is the default, says this for every error that
a `?` takes out of a cell:

```text
Expected type `std::tuple::Tuple` but found `std::result::Result`
```

There, enter `plot::show(page)` without the `?` to read the error:

```text
Err("width: must be from 1 to 20000")
```

The execution engine refuses that form.

On the execution engine a picture can have a name, be shown and be
formatted with `{}`, and nothing else: a function cannot return it, and
a vector or an object cannot hold it. Let the function return the page,
and call `plot::show` in the cell, as in `plot::show(draw(data))?`.

## Draw a page

The words for a page are in `plot::page`:

```rune
use plot::page;

pub fn main(_args) {
	let title = page::style("sans-bold", 24.0, "#e8eef6");
	let sheet = page::page(320, 120, "#070b12", [
		page::text(20, 40, "Elapsed time", title),
		page::rect(20, 60, 200, 16, "#3b9eff", 3),
		page::line(20, 90, 300, 90, "#1c2636", 1),
	]);
	fs::write("page.svg", plot::svg(sheet)?)?;
	fs::write("page.png", plot::png(sheet, "2x")?)?;
	Ok(())
}
```

```sh
cargo run --release --locked -- run script.rn
```

`rune/matrix.rn` is a complete example. It draws the source-to-exit graphic of rnx-bench from its report.

## Charts

`plot::chart` has words for lines, bars, points, bubbles, histograms, boxes, violins, hexagonal bins and heatmaps. A script and the files beside it use it by its path, with nothing to copy.

```rust
use plot::chart::{figure, line, sheet, title, x_axis, y_axis};

pub fn main(_args) {
	let data = #{
		threads: [1, 2, 4, 1, 2, 4],
		speed: [37.9, 54.5, 63.3, 39.2, 53.2, 80.7],
		kernel: ["axpy", "axpy", "axpy", "fused", "fused", "fused"],
	};
	let bandwidth = figure([
		title("Memory bandwidth"),
		x_axis().label("Threads").tick_step(1),
		y_axis().label("GB/s"),
		line("threads", "speed").series("kernel"),
	]);
	fs::write("chart.svg", plot::svg(sheet(640, 400, "#ffffff", data, bandwidth))?)?;
	Ok(())
}
```

| Word | Methods |
| --- | --- |
| `title(text)` | `.font_size(6 to 96)` |
| `x_axis()`, `y_axis()` | `.label(text)`, `.bounds(low, high)`, `.tick_step(step)`, `.log()`, `.time()`, `.zone(name)`, `.tick_every(interval)`, `.hide()`, `.hide_labels()` |
| `line(x, y)` | `.series(field)`, `.stroke_width(0.25 to 8)`, `.point_size(0.25 to 8)`, error bars |
| `fill_between(x, lower, upper)` | `.middle(field)`, `.series(field)` |
| `area(x, y)` | `.series(field)`, `.percent()` |
| `pie(names, values)`, `funnel(names, values)`, `dial(names, values, maxima)` | `.inside(digits)`, `.percent()` |
| `radar(columns)` | `.series(field)`, `.bounds(low, high)` |
| `parallel(columns)` | `.series(field)` |
| `candlestick(x, open, high, low, close)` | |
| `bar(x, y)` | `.series(field)`, `.bar_width(above 0, to 1)`, `.category_gap(0 to below 1)`, `.labels(digits)`, `.from(field)`, `.stacked()`, `.percent()`, `.inside(digits)`, `.every(interval)`, error bars |
| `waterfall(x, y)` | `.totals(names)`, `.bar_width(above 0, to 1)`, `.category_gap(0 to below 1)`, `.labels(digits)` |
| `scatter(x, y)` | `.series(field)` or `.color(field)`, `.point_size(0.25 to 8)`, `.names(field)`, `.trend()`, error bars |
| `bubble(x, y, size)` | `.series(field)` or `.color(field)`, `.point_size(0.25 to 8)`, `.names(field)`, `.trend()` |
| `histogram(x)` | `.bin_width(width)`, or `.every(interval)` on an axis of moments |
| `box(x, y)` | `.series(field)`, `.bar_width(above 0, to 1)`, `.category_gap(0 to below 1)` |
| `violin(x, y)` | `.series(field)`, `.bar_width(above 0, to 1)`, `.category_gap(0 to below 1)` |
| `hexbin(x, y)` | `.radius(1 to 10000)` |
| `heatmap(x, y, value)` | `.diverging()`, `.diverging_at(number)` |
| `x_rule(value)`, `y_rule(value)` | `.label(text)` |
| `path(x, y)`, `segments(x1, y1, x2, y2)` | `.width(units)`, `.dashed()`, `.arrow()`, `.color(color)`, `.opacity(0 to 1)` |
| `polygon(x, y)`, `rects(x1, y1, x2, y2)`, `x_span(low, high)`, `y_span(low, high)` | `.edge(color, width)`, `.hollow()`, `.color(color)`, `.opacity(0 to 1)` |
| `text(x, y, text)` | `.font_size(units)`, `.bold()`, `.anchor(name)`, `.shift(dx, dy)`, `.arrow()`, `.color(color)`, `.opacity(0 to 1)` |
| `points(x, y)` | `.shape(name)`, `.point_size(factor)`, `.color(color)`, `.opacity(0 to 1)` |
| `palette(colors)` | |
| `legend()` | `.hide()`, `.only()` |
| `markers()`, `focus(names)`, `panel(color)`, `series_order(names)` | |

- `markers()` gives each series a shape, `focus(names)` draws some series heavier and over the others, and
  `panel(color)` fills the plot. `.hide_labels()` keeps the grid, for charts that share an axis.
- A figure can hold several marks and rules. They share the data, the axes and the colors, and are painted in order.
- `place(x, y, width, height, data, figure)` is a chart as one item of a page. `sheet` is a page with one chart.
- `data` is an object of columns of equal length. A column holds numbers or strings. `()` and `None` are missing:
  a line breaks, and a point or a bar is left out. NaN, infinities and a missing category or series are errors.
- `fill_between` colors the area between two columns, such as a range around a line, and other marks are seen through it.
  `.middle(field)` adds a line inside the area. In each series x increases from row to row, `lower` is at most `upper`,
  and the middle lies between them. A row without one of its numbers leaves a gap. Give the line and the area the same
  `.series(field)`, and they have the same color.
- `area` fills from zero to y. With `.series(field)` each series lies on the one before it, in the order of
  `series_order`, and `.percent()` shows their shares. The rows can have any order, but only one for each x and series.
  y must not be negative. A series without a number at an x counts as zero there, and an x without any leaves a gap.
- `pie` shows the parts of a total, one for each row and at most 8, clockwise from the right. The legend has their
  names. `.inside(3)` writes the value in each slice that has room for it, and `.inside(3).percent()` its share. Each
  name needs one number that is not negative. A pie is the only mark of its figure and has no axes.
- `funnel` shows what is left from stage to stage, at most 8, from the top. The widths are parts of the first number, and
  no number is above the one before it. `.inside(3)` writes the values and `.inside(3).percent()` the parts of the first
  one, beside a stage that is too narrow. For the rest it is like a pie.
- `dial` shows how much of its own maximum each number reaches, as at most 8 half rings with the first one outside. A
  number may not be above its maximum. Values stand below the left ends of the rings, and are left out where a ring is
  too narrow.
- `radar(["speed", "range", "price"])` draws each row as a shape around a center, with 3 to 12 columns. Each column has a
  range of its own, which stands below its name: its smallest number lies 0.22 of the way to the rim and its largest
  one 0.88. `.bounds(0, 10)` gives all columns one scale from the center to the rim, with its numbers on the rings.
- `parallel(columns)` draws each row as a line across 2 to 12 upright axes. Each goes from the smallest number of its
  column to the largest one, and both stand at its ends.
- In these two a row without one of its numbers is not drawn, and they are the only mark of their figure.
- A candle has a wick from `low` to `high` and a body between `open` and `close`: hollow where the number rises, filled
  where it falls, and a line where both are the same. x increases from row to row, and can be numbers or names such as
  dates. A row without one of its numbers has no candle. Lines, such as an average, go into the same figure.
- A bar has strings on one axis and numbers on the other. Numbers on x make it horizontal. Bars start at zero.
  Two rows for one bar are an error, so sum or average them first.
- `bar(x, y).from(field)` starts each bar at the number in another column, such as the lowest temperature of a month or
  the first day of a task. Either end can be the larger one, and `.labels(digits)` writes the value of the bar and not
  its start. The axis need not hold zero, and a logarithmic one needs no bounds. A row without a start is left out.
- A waterfall shows how a total comes about. Each value is a change, and its bar starts where the one before it ends.
  `.totals(["Profit"])` names the rows that show the total from zero. Their value is missing, `()`, since the chart adds
  it up. Only the first row can be a total with a value, which is what the rows after it start from. Rises, falls and
  totals have a color each, in this order in `palette`. `.labels(digits)` writes a change with its sign. Each name is
  there once. A change that is missing leaves its place empty and the total as it is. `increase`, `decrease` and `total`
  are series like any other: beside a mark that has series, they take the next colors, and `series_order` must name them.
- Error bars go with a line, a scatter and a bar without a stack. `.error(field)` names a column with the distance to both
  sides of the value, and `.error_between(low, high)` two columns with the ends themselves, which must lie around the
  value. They follow the axis of the values, and a row without them has none. The chart does not know what they are, a
  standard error or a range, so say it in the title or the axis label.
- A bubble is a point whose size shows a third number. Its radius goes in equal steps from 2 to 30 page units, from the
  lowest to the highest value of `size`, and `.point_size` is a factor of that. Other circles are seen through
  them. They are painted in the order of their rows, and with series one series after the other. A key beside the plot
  shows three sizes and grows with `.point_size`, so a large factor needs a large chart or a hidden legend. A figure has
  at most one bubble mark.
- `.color(field)` colors the points of a scatter or a bubble by the numbers of a column, with a key. Such a mark is the
  only one of its figure, and `palette(colors)` gives it 2 to 8 other colors. A row without a size or a color is left out.
- `.names(field)` writes the names of a column beside the points of a scatter or a bubble, for at most 500 rows. A name
  that would leave the plot or cover another name or named point is left out, and earlier rows go first. Leave the
  names of the other points missing, `()`, to name only the points that matter.
- `.trend()` draws the straight line of least squares through the points of each series, from its first to its last x.
  Points outside the bounds count too. On a logarithmic axis the line is fitted to the logarithms.
- A violin has strings on one axis and numbers on the other, as a box has. It is wide where many values lie, and it ends at
  the lowest and the highest value of its group. All violins of a chart share one scale, so their widths can be compared.
  The line is the median. A group whose values are all equal is that line only. A violin needs a linear axis.
- A hexbin counts the points in each hexagon of a grid, for more points than a scatter can show. Both columns hold numbers,
  and it is the only mark of its figure. `.radius` is in page units, 10 by default. `palette(colors)` gives 2 to 8 colors
  from 0 to the largest count, and `legend().hide()` leaves out the key. Points outside the bounds are not counted.
  Hexagons at the edge of the plot are cut there.
- A heatmap has strings on both axes and a cell for each row, with the first row of names at the top. Two rows for one
  cell are an error, so sum or average them first. A cell without a value stays empty, as does one without a row. It is
  the only mark of its figure. The colors go from the lowest to the highest value, and a key shows both.
  `.diverging()` puts white at zero, with blue below and red above it, if there are values on both sides.
  `.diverging_at(number)` does so at another number. Each side has half of the colors, so read them against the key.
  `palette(colors)` gives 2 to 8 other colors. A long axis of names needs `.hide()` or a larger chart.
- `.log()` makes an axis of numbers logarithmic. Its values must be positive: zero is an error, and `()` leaves a gap.
  It chooses its own ticks. Bars on it need `.bounds(low, high)` and start at the low bound. That bound decides how
  long the bars look, so name it in the axis label.
- Categories and series keep the order of their first row. A chart has at most eight series. In a scatter, readers
  with a color vision deficiency can tell the first three colors apart, but not all eight.
- The labels and the page background choose the margins, inks and colors. Labels that do not fit are an error.

- A column can be packed `f64` values: `f64_le(fs::read_bytes("speed.bin")?)`, or `f64_le_masked` with a bit per row.

- `.stacked()` puts the series of a category on one bar, and `.stacked().percent()` shows their shares.
  `.inside(digits)` writes the value or the share of each segment inside it, and leaves it out where it does not fit. A
  share has no percent sign here, since the axis says what it is.
- `bar("team", "speed").series("team")` gives each bar a color of its own. The bars keep their full width, as boxes and
  violins do, since each name has one series only. This works for up to eight names.
- `facets([x, y, width, height], columns, data, field, figure)?` gives page items: one chart for each name in the
  column `field`, with the same series colors in all of them and one legend above. Each chart has its own range
  unless the figure sets `.bounds`.

### Axes of moments

```rust
use plot::chart::{line, x_axis};

[x_axis().time(), line("day", "price")]
[x_axis().zone("Europe/Paris").tick_every("3 months"), line("day", "price")]
```

- The numbers of such an axis are milliseconds since 1970, as `time::parse` and `time::now_ms` give them. That is also
  so for its bounds, rules, shapes and error bars. A column of texts such as `"2027-01-03"` is a column of names:
  `time::parse("2027-01-03T00:00:00Z")?` gives the moment. From Polars, cast a column to `Datetime` in milliseconds and
  then to `Int64`.
- Ticks lie at round dates and times, from milliseconds to centuries: a day starts at midnight, and a week on Monday.
  The date or the year is below the first tick, and again where it changes. If that is too soon after the first tick,
  only the change has it.
- `.time()` shows UTC. `.zone(name)` takes the names of `time::format`, and the days are those of the zone. At the end of
  summer time one hour is there twice. With `"local"` the picture depends on the machine.
- `.tick_every(interval)` takes a whole number and ms, seconds, minutes, hours, days, months or years. Months count from
  January, so `"3 months"` gives January, April, July and October. Smaller steps count from 1970. `.tick_step` is for
  numbers.
- `bar("month", "sales").every("1 month")` gives each bar the month that its moment lies in, from its first day to its
  last. The interval is one of `.tick_every`, or weeks, which start on Monday. Two rows of a series in one period are an
  error, so sum them first. Series, stacks, `.from` and the rest are as on an axis of names, and so are the labels: one
  that names a bar stands under its middle, and a year over bars of months stands where it begins. With
  `y_axis().time()` and `bar("sales", "month")` the bars are horizontal, and time goes up. A bar that `.bounds` cuts is
  drawn without its value where there is no room for that at the middle of the bar.
- `histogram("seen").every("1 week")` counts the moments of each period, and without `.every` it chooses one.
  The counts are not divided by the length of a period, so February is often a little low.
- A point of a line lies at its moment, which is the left edge of a bar if that is the first of the month. Give the line
  a column with moments in the middle of the periods to draw it through the middle of the bars.
- `bar("end", "task").from("start")` draws tasks over time. Bars whose length is a moment need `.from` and have no
  `.labels`. They, areas and counts cannot start at zero on an axis of moments.
- Candles on an axis of moments have gaps at weekends. On an axis of names they have none.

### Shapes at positions of the axes

`path`, `polygon`, `text` and `points` draw what no mark does: a note, a band behind a line, or a plot type of your
own. They take vectors and not the names of columns, and one part can draw thousands of shapes.

```rust
use plot::chart::{line, path, text, x_span};

[
	x_span(3, 4.5).color("#e0a100").opacity(0.25),
	line("day", "price"),
	path([0, 10], [20, 30]).dashed(),
	text(2, 26, "first peak").shift(70, -34).arrow(),
]
```

- Positions are numbers or names of the axes. `beside("Mon", -0.3)` is a place in the band of a name, whose middle is 0
  and whose ends are -0.5 and 0.5. `fraction(0.5)` is a part of the plot, from its left or lower edge.
  Widths, sizes and `.shift` are in page units, and a shift goes to the right and downward.
- A shape before a mark in the figure is under it, and one after it is over it. A figure needs no mark.
- `()` ends a piece of a path or a polygon, and the next position begins another. `.color` takes one color, or a vector
  with one for each piece, text or point. Without it a shape has the ink of the plot.
- Numbers widen an axis without bounds. Fractions do not. New names are taken only if the marks give the axis none.
  An axis with fractions alone shows numbers from 0 to 1, so give it `.hide()`.
- One place among vectors stands for all rows: `x_span([1, 5], [2, 6])` draws two bands, and `segments(x, 0, x, y)`
  lines from zero.
- Paths, polygons and points are cut at the edge of the plot. A text is whole, or left out if its position is outside
  of the plot. One that would leave the chart is an error: near an edge, shift it inward or use `.anchor("end")`. In
  `facets` the same note has to fit in each chart.
- With `.arrow()` a path has a head at the end of each piece, and a text that `.shift` moves points to its position.
- A pie, a funnel, a dial, a radar and parallel columns have no axes and so no shapes. The legend does not name shapes.

A plot type can be a small file in Rune: `tests/fixtures/shapes/` has contour lines, arrows of a vector field and
events in rows. A script has a limit of work. Contour lines of a grid of 121 by 81 numbers are within it, and those of
241 by 161 need `--budget`.

`plot::chart` is the file `rune/chart.rn`, and `plot::page` is `rune/page.rn`. To change one, copy it beside the
script and declare `mod chart;`: then `chart::line` is of the copy. Do not mix the parts of the copy with those of
`plot::chart`. Only a program that names a module compiles it. A session that named one keeps it until `:reset`,
since the parts it holds need their methods. An error inside of a module names the module and its line in a file,
and in a session the call in the input.

## Posters

`plot::page` has the words for a page that a script lays out by itself: `rect`, `outline`, `line`, `path`, `polygon`,
`circle`, `gradient`, `marker` and the three texts. `fade(item, opacity)` and `track(text, units)` change an item.
`page_with_fonts` takes fonts that the script reads, and `plot::text_width` measures text in them. A font file is
trusted as the script is.

## Rules

- Lengths are in page units, y grows downward, and the `y` of a text is its baseline. A number is an `i64` or
  an `f64`. So is the size given to `text_width`.
- The fonts are `sans`, `sans-bold`, `mono` and `mono-bold`: DejaVu, bundled under `core/fonts/LICENSE.txt`.
  A page can bring its own. Both outputs draw outlines, so no font has to be installed. There is no shaping and no kerning.
- An error names its field, such as `items[3].width`. A character without a glyph is an error.
- The limits are constants in `core/src/lib.rs`.

`core/` does not depend on Rune or rnx.

`THIRD-PARTY-NOTICES.md` has the licences of the fonts and of the locked packages. `scripts/third-party-notices.sh`
writes it, and with `--check` it fails if the file is out of date.
