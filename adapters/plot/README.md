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

Keep `rune/chart.rn` beside the notebook:

```rune
mod chart;
```

```rune
let orders = #{ day: [1, 2, 3, 4, 5], count: [12, 18, 15, 22, 30] };
let pic = plot::show(chart::sheet(640, 360, "#ffffff", orders, chart::figure([
    chart::title("Orders per day"),
    chart::x_axis().label("Day").tick_step(1),
    chart::y_axis().label("Orders"),
    chart::line("day", "count"),
])))?;
pic
```

This shows a 1280 by 720 PNG at 640 by 360 page units. Enter `pic` in
another cell to display it again. Run the `mod chart;` cell again after an
edit of `chart.rn`. The REPL prints `<plot 640x360>`.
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

Copy `rune/page.rn` beside the script:

```rune
mod page;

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

`rune/chart.rn` has words for lines, bars, points, histograms and boxes. Put it beside a script and declare `mod chart;`.

```rust
mod chart;
use chart::{figure, line, sheet, title, x_axis, y_axis};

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
| `x_axis()`, `y_axis()` | `.label(text)`, `.bounds(low, high)`, `.tick_step(step)`, `.log()`, `.hide()`, `.hide_labels()` |
| `line(x, y)` | `.series(field)`, `.stroke_width(0.25 to 8)`, `.point_size(0.25 to 8)` |
| `bar(x, y)` | `.series(field)`, `.bar_width(above 0, to 1)`, `.category_gap(0 to below 1)`, `.labels(digits)`, `.stacked()`, `.percent()` |
| `scatter(x, y)` | `.series(field)`, `.point_size(0.25 to 8)` |
| `histogram(x)` | `.bin_width(width)` |
| `box(x, y)` | `.series(field)`, `.bar_width(above 0, to 1)`, `.category_gap(0 to below 1)` |
| `x_rule(value)`, `y_rule(value)` | `.label(text)` |
| `palette(colors)` | |
| `legend()` | `.hide()`, `.only()` |
| `markers()`, `focus(names)`, `panel(color)`, `series_order(names)` | |

- `markers()` gives each series a shape, `focus(names)` draws some series heavier and over the others, and
  `panel(color)` fills the plot. `.hide_labels()` keeps the grid, for charts that share an axis.
- A figure can hold several marks and rules. They share the data, the axes and the colors, and are painted in order.
- `place(x, y, width, height, data, figure)` is a chart as one item of a page. `sheet` is a page with one chart.
- `data` is an object of columns of equal length. A column holds numbers or strings. `()` and `None` are missing:
  a line breaks, and a point or a bar is left out. NaN, infinities and a missing category or series are errors.
- A bar has strings on one axis and numbers on the other. Numbers on x make it horizontal. Bars start at zero.
  Two rows for one bar are an error, so sum or average them first.
- `.log()` makes an axis of numbers logarithmic. Its values must be positive: zero is an error, and `()` leaves a gap.
  It chooses its own ticks. Bars on it need `.bounds(low, high)` and start at the low bound. That bound decides how
  long the bars look, so name it in the axis label.
- Categories and series keep the order of their first row. A chart has at most eight series. In a scatter, readers
  with a color vision deficiency can tell the first three colors apart, but not all eight.
- The labels and the page background choose the margins, inks and colors. Labels that do not fit are an error.

- A column can be packed `f64` values: `f64_le(fs::read_bytes("speed.bin")?)`, or `f64_le_masked` with a bit per row.

- `.stacked()` puts the series of a category on one bar, and `.stacked().percent()` shows their shares.
- `facets([x, y, width, height], columns, data, field, figure)?` gives page items: one chart for each name in the
  column `field`, with the same series colors in all of them and one legend above. Each chart has its own range
  unless the figure sets `.bounds`.

There are no time scales yet.

## Posters

`rune/page.rn` has the words for a page that a script lays out by itself: `rect`, `outline`, `line`, `path`, `polygon`,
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
