//! ADR 0508: turn a chart into shapes that both outputs draw.
mod marks;
mod plan;

use crate::font::{Face, Fonts};
use crate::scale::{Domain, LogTicks, Step, Tick, ends};
use crate::{
	Anchor, Axis, Chart, Color, Error, Kind, Line, MAX_SERIES, MAX_SHAPES, MAX_SLOTS,
	MAX_TEXT_BYTES, Rect, Stroke, Text, Title,
};
use marks::{Draw, Inner, marker};
use plan::{Along, Marks, Names, Parts, Paths, Plan, parts, plan, step};

/// What a chart is drawn with. Scripts reach the last three through a chart
/// only.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
	Rect(Rect),
	Line(Line),
	Text(Text),
	/// `None` breaks the line. A point between two breaks draws nothing.
	Path(Vec<Option<(f64, f64)>>, Stroke),
	Circle(f64, f64, f64, Color),
	Polygon(Vec<(f64, f64)>, Color),
	/// Shapes up to `Unclip` are drawn inside this rectangle only.
	Clip(Rect),
	Unclip,
}

/// What the charts of a page may still use.
pub(crate) struct Budget {
	pub text: usize,
	pub shapes: usize,
	pub slots: usize,
}
impl Budget {
	pub fn new(text_used: usize, points_used: usize) -> Self {
		Self {
			text: MAX_TEXT_BYTES.saturating_sub(text_used),
			shapes: MAX_SHAPES.saturating_sub(points_used),
			slots: MAX_SLOTS,
		}
	}
}
fn charge(left: &mut usize, n: usize, path: &str, limit: String) -> Result<(), Error> {
	*left = left
		.checked_sub(n)
		.ok_or_else(|| Error::new(path, format!("the page has more than {limit}")))?;
	Ok(())
}

fn spend(shapes: &mut usize, n: usize, at: &Paths) -> Result<(), Error> {
	let limit = format!("{MAX_SHAPES} shapes and points");
	charge(shapes, n, &at.item("data"), limit)
}

const LABEL: f64 = 12.0;
const TICK: f64 = 11.0;
/// From the baseline to the middle of a digit, as a part of the size.
const MIDDLE: f64 = 0.365;
/// The least distance between two labels of one axis.
const APART: f64 = 8.0;
const TICK_ROW: f64 = 14.0;
/// Between a tick label and the plot.
const GAP: f64 = 8.0;
/// The least width and height of the plot inside its labels.
const MIN_PLOT: f64 = 16.0;
const SWATCH: f64 = 10.0;

struct Theme {
	paper: Color,
	ink: Color,
	quiet: Color,
	axis: Color,
	grid: Color,
	series: [Color; MAX_SERIES],
}
const fn color(hex: u32) -> Color {
	Color([(hex >> 16) as u8, (hex >> 8) as u8, hex as u8])
}
/// Checked against #ffffff and #191919 for readers with a color vision
/// deficiency. The order is part of that check: it holds for neighbors.
const ON_LIGHT: [Color; MAX_SERIES] = [
	color(0x257de0),
	color(0xf47230),
	color(0x00b894),
	color(0xf2a600),
	color(0xee7fac),
	color(0x008a17),
	color(0x6a4ce2),
	color(0xec4647),
];
const ON_DARK: [Color; MAX_SERIES] = [
	color(0x338ced),
	color(0xe76624),
	color(0x00a888),
	color(0xd28e05),
	color(0xe24d8b),
	color(0x0aac23),
	color(0x9887ef),
	color(0xeb6263),
];
impl Theme {
	fn on(background: Color) -> Self {
		let linear = |v: u8| {
			let v = f64::from(v) / 255.0;
			if v <= 0.04045 {
				v / 12.92
			} else {
				((v + 0.055) / 1.055).powf(2.4)
			}
		};
		let [r, g, b] = background.0;
		let light = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
		// where black and white text have the same contrast
		let (ink, series) = if light > 0.179 {
			(color(0x191919), ON_LIGHT)
		} else {
			(color(0xefefef), ON_DARK)
		};
		let mix = |part: f64| {
			Color(std::array::from_fn(|i| {
				let (from, to) = (f64::from(background.0[i]), f64::from(ink.0[i]));
				(from + (to - from) * part).round() as u8
			}))
		};
		Self {
			paper: background,
			ink,
			quiet: mix(0.7),
			axis: mix(0.4),
			grid: mix(0.12),
			series,
		}
	}
}

/// A label at a place from 0 to 1 along its axis.
struct Label {
	at: f64,
	label: String,
	width: f64,
	/// Where a line of the grid is drawn: for numbers, not for categories.
	line: bool,
}
impl Label {
	/// Leave the line only.
	fn clear(&mut self) {
		self.label.clear();
		self.width = 0.0;
	}
}

struct Measure<'a> {
	fonts: &'a Fonts<'a>,
}
impl Measure<'_> {
	fn width(
		&self,
		path: impl FnOnce() -> String,
		text: &str,
		face: Face,
		size: f64,
	) -> Result<f64, Error> {
		self.fonts
			.width(text, face, size)
			.map_err(|e| Error::new(path(), e))
	}
	/// The width of a number in a tick label or at a bar.
	fn digits(&self, text: &str) -> f64 {
		self.fonts
			.width(text, Face::Sans, TICK)
			.expect("the font has every digit")
	}
	fn ticks(&self, domain: Domain, ticks: Vec<Tick>) -> Vec<Label> {
		ticks
			.into_iter()
			.map(|t| Label {
				at: domain.at(t.value),
				width: self.digits(&t.label),
				label: t.label,
				line: true,
			})
			.collect()
	}
	/// The labels of an axis, with the smallest automatic step for which
	/// `fits` returns a value. With `whole`, there are ticks at whole numbers
	/// only.
	fn numbers<T>(
		&self,
		at: &Paths,
		part: Option<usize>,
		side: &str,
		domain: Domain,
		(step, whole): (Option<Step>, bool),
		fits: impl Fn(&[Label]) -> Option<T>,
	) -> Result<(Vec<Label>, T), Error> {
		let field = |field| part.map_or_else(|| at.item(side), |k| at.part(k, field));
		let crowded = || {
			Error::new(
				at.item(side),
				format!("the tick labels do not fit side by side; use a larger {side}"),
			)
		};
		if let Some(step) = step {
			let ticks = step
				.ticks(domain)
				.map_err(|e| Error::new(field("tick_step"), e))?;
			if ticks.is_empty() {
				return Err(Error::new(
					field("tick_step"),
					"has no multiple inside the axis",
				));
			}
			let marks = self.ticks(domain, ticks);
			let fit = fits(&marks).ok_or_else(crowded)?;
			return Ok((marks, fit));
		}
		if domain.log
			&& let Some(ticks) = LogTicks::new(domain)
		{
			for set in ticks.sets() {
				let marks = self.ticks(domain, set);
				if let Some(fit) = fits(&marks) {
					return Ok((marks, fit));
				}
			}
			return Err(crowded());
		}
		let mut step = Step::nearest(domain.span());
		if whole && !step.larger_than(0.99) {
			step = Step::exact(1.0);
		}
		let mut tried = false;
		loop {
			// a coarser step cures a step that is too small for the numbers
			let ticks = step.ticks(domain).unwrap_or_default();
			if ticks.len() < 2 && (tried || step.larger_than(domain.span())) {
				if domain.log && !tried {
					let marks = self.ticks(domain, ends(domain));
					let fit = fits(&marks).ok_or_else(crowded)?;
					return Ok((marks, fit));
				}
				return Err(if tried {
					crowded()
				} else {
					Error::new(
						at.item("figure"),
						format!("no two ticks fit the range of the {side}"),
					)
				});
			}
			if ticks.len() >= 2 {
				tried = true;
				let marks = self.ticks(domain, ticks);
				if let Some(fit) = fits(&marks) {
					return Ok((marks, fit));
				}
			}
			step = step.coarser();
		}
	}
}

/// `need` is the side that would do. Beside a tick at the very edge it can be
/// larger than any side.
fn no_room(what: &str, need: f64) -> String {
	let mut text = format!("the {what} leave no room for the plot");
	if need <= crate::MAX_COORDINATE {
		text.push_str(&format!("; it needs {}", need.ceil()));
	}
	text
}

/// Left and right margins that hold the labels below a plot, if neighbors
/// stay apart.
fn margins(marks: &[Label], total: f64, left: f64) -> Option<(f64, f64)> {
	let (mut l, mut r) = (left, 0.0f64);
	for _ in 0..4 {
		for m in marks {
			// one unit more, since the plot is moved to whole units
			let half = m.width / 2.0 + 1.0;
			if m.at < 1.0 {
				l = l.max((half - m.at * (total - r)) / (1.0 - m.at));
			}
			if m.at > 0.0 {
				r = r.max((half - (1.0 - m.at) * (total - l)) / m.at);
			}
		}
	}
	let inner = total - l - r;
	// a plot without room is reported as such, and not as crowded labels
	let apart = inner < MIN_PLOT
		|| marks.windows(2).all(|m| {
			(m[1].at - m[0].at) * (inner - 2.0) >= (m[0].width + m[1].width) / 2.0 + APART
		});
	apart.then_some((l, r))
}

/// Lay out a chart that is item `item` of a page.
pub(crate) fn layout(
	item: usize,
	chart: &Chart,
	background: Color,
	fonts: &Fonts,
	budget: &mut Budget,
) -> Result<Vec<Shape>, Error> {
	let at = Paths { item, chart };
	let measure = Measure { fonts };
	let theme = Theme::on(background);
	let parts = parts(&at)?;
	// what lies on the panel is read against its color
	let inside = Theme::on(parts.panel.unwrap_or(background));
	let mut plan = plan(&at, &parts, budget)?;
	let [x_part, y_part] = parts.axes;
	let x_step = step(&at, x_part)?;
	let y_step = step(&at, y_part)?;
	let counts = plan
		.layers
		.iter()
		.all(|l| matches!(l.marks, Marks::Bins(..)));
	let colors = palette(&at, &parts, &inside, plan.series.len().max(1))?;
	let hidden = |part: Option<(usize, &Axis)>| part.is_some_and(|(_, axis)| axis.hide);
	let (x_hidden, y_hidden) = (hidden(x_part), hidden(y_part));
	let quiet = |part: Option<(usize, &Axis)>| part.is_some_and(|(_, a)| a.hide || a.hide_labels);
	let (x_quiet, y_quiet) = (quiet(x_part), quiet(y_part));
	let mut values = Vec::new();
	for layer in &plan.layers {
		if let Marks::Bars(bars) = &layer.marks {
			values.extend(bars.iter().filter_map(|bar| {
				let text = bar.label.clone()?;
				Some(Value {
					value: bar.value,
					width: measure.digits(&text),
					text,
				})
			}));
		}
	}
	let mut write = Writer {
		at: &at,
		budget,
		out: Vec::new(),
	};

	// texts over the whole width, from the top
	let mut top = chart.y;
	if let Some((k, title)) = parts.title {
		let path = at.part(k, "text");
		let Title {
			text,
			font_size: size,
		} = title;
		if !(6.0..=96.0).contains(size) {
			return Err(Error::new(at.part(k, "font_size"), "must be from 6 to 96"));
		}
		let width = measure.width(|| path.clone(), text, Face::SansBold, *size)?;
		write.fits(&path, width)?;
		write.text(
			chart.x,
			top + size,
			text,
			Face::SansBold,
			*size,
			theme.ink,
			Anchor::Start,
		)?;
		top += size + 12.0;
	}
	if parts.legend && plan.series.len() > 1 {
		let mut x = 0.0;
		for (s, series) in plan.series.iter().enumerate() {
			let (name, path) = (series.name, series.path.as_str());
			// a line with a marker needs some length on both sides of it
			let (swatch, shape) = match series.kind {
				_ if !parts.markers => (SWATCH, None),
				Kind::Line { point_size, .. } => {
					point_size.map_or((SWATCH, None), |_| (22.0, Some(s)))
				}
				Kind::Scatter { .. } => (SWATCH, Some(s)),
				_ => (SWATCH, None),
			};
			let width =
				swatch + 6.0 + measure.width(|| path.to_string(), name, Face::Sans, LABEL)?;
			write.fits(path, width)?;
			if x > 0.0 && x + width > chart.width {
				x = 0.0;
				top += 18.0;
			}
			let color = colors[s];
			let (left, middle) = (chart.x + x, top + 8.0);
			let half = SWATCH / 2.0;
			let center = left + swatch / 2.0;
			write.out.push(match series.kind {
				Kind::Line { .. } => line(left, middle, left + swatch, middle, color, 2.0),
				Kind::Scatter { .. } => marker(shape.unwrap_or(0), center, middle, 4.0, color),
				_ => Shape::Rect(Rect {
					x: left,
					y: middle - half,
					width: SWATCH,
					height: SWATCH,
					radius: 2.0,
					fill: Some(color),
					stroke: None,
				}),
			});
			if let (Kind::Line { .. }, Some(shape)) = (series.kind, shape) {
				write.out.push(marker(shape, center, middle, 4.0, color));
			}
			let base = middle + MIDDLE * LABEL;
			write.text(
				left + swatch + 6.0,
				base,
				name,
				Face::Sans,
				LABEL,
				theme.quiet,
				Anchor::Start,
			)?;
			x += width + 16.0;
		}
		top += 24.0;
	}
	if parts.only {
		// the title, and up to 15 shapes and vertices for each series
		spend(&mut write.budget.shapes, 15 * plan.series.len() + 1, &at)?;
		if top > chart.y + chart.height + 8.0 {
			return Err(Error::new(
				at.item("height"),
				format!("the legend needs {}", top - chart.y - 8.0),
			));
		}
		return Ok(write.out);
	}
	// a label is the name of the column if all marks agree on it
	let label = |axis: usize| {
		if let Some((k, Axis { label: Some(l), .. })) = parts.axes[axis] {
			return (at.part(k, "label"), l.clone());
		}
		let mut names = parts.marks.iter().map(|(_, m)| match (axis, m.kind) {
			(_, Kind::Bar { percent: true, .. }) if axis == usize::from(plan.upright()) => {
				"share (%)"
			}
			(0, _) => m.x.as_str(),
			(_, Kind::Histogram { .. }) => "count",
			_ => m.y.as_str(),
		});
		let first = names.next().unwrap_or_default();
		let agreed = if names.all(|name| name == first) {
			first
		} else {
			""
		};
		(
			at.part(parts.marks[0].0, ["x", "y"][axis]),
			agreed.to_string(),
		)
	};
	let (path, text) = label(1);
	if !text.is_empty() && !y_quiet {
		let width = measure.width(|| path.clone(), &text, Face::Sans, LABEL)?;
		write.fits(&path, width)?;
		write.text(
			chart.x,
			top + LABEL,
			&text,
			Face::Sans,
			LABEL,
			theme.quiet,
			Anchor::Start,
		)?;
		top += LABEL + 6.0;
	}
	let mut bottom = chart.y + chart.height;
	let (path, text) = label(0);
	let x_label = if text.is_empty() || x_quiet {
		None
	} else {
		let width = measure.width(|| path.clone(), &text, Face::Sans, LABEL)?;
		write.fits(&path, width)?;
		let base = bottom - 4.0;
		bottom -= LABEL + 6.0;
		Some((text, width, base))
	};
	// half of a tick label reaches over the plot, and a row of them lies below it
	let top = (top + TICK_ROW / 2.0).ceil();
	let row = if x_quiet { 0.0 } else { TICK_ROW + GAP };
	let bottom = (bottom - row).floor();
	let height = bottom - top;
	if height < MIN_PLOT {
		let need = chart.height + MIN_PLOT - height;
		return Err(Error::new(at.item("height"), no_room("texts", need)));
	}

	// the y axis depends on the height only, and the x axis on both
	let categories = |names: &Names| -> Result<Vec<Label>, Error> {
		let n = names.list.len() as f64;
		let mut marks = Vec::with_capacity(names.list.len());
		for (c, name) in names.list.iter().enumerate() {
			let path = || at.cell(name.column, name.row);
			marks.push(Label {
				at: (c as f64 + 0.5) / n,
				width: measure.width(path, name.text, Face::Sans, TICK)?,
				label: name.text.to_string(),
				line: false,
			});
		}
		Ok(marks)
	};
	let stacked = |marks: &[Label]| {
		marks
			.windows(2)
			.all(|m| (m[1].at - m[0].at) * height >= TICK_ROW)
			.then_some(())
	};
	if let Along::Numbers(domain) = &mut plan.y
		&& !values.is_empty()
	{
		*domain = room(&at, y_part, "height", *domain, &values, height, |_| {
			VALUE_HIGH
		})?;
	}
	let mut y_marks = match &plan.y {
		_ if y_hidden => Vec::new(),
		Along::Numbers(domain) => {
			let domain = *domain;
			measure
				.numbers(
					&at,
					y_part.map(|p| p.0),
					"height",
					domain,
					(y_step, counts),
					stacked,
				)?
				.0
		}
		Along::Names(names) => {
			let mut marks = categories(names)?;
			if stacked(&marks).is_none() {
				let need = chart.height - height + TICK_ROW * marks.len() as f64;
				return Err(Error::new(
					at.item("height"),
					format!("the {} categories need {}", marks.len(), need.ceil()),
				));
			}
			// the first category is at the top
			for m in &mut marks {
				m.at = 1.0 - m.at;
			}
			marks
		}
	};
	if y_quiet {
		y_marks.iter_mut().for_each(Label::clear);
	}
	let widest = y_marks.iter().map(|m| m.width).fold(0.0, f64::max);
	let labels = if widest > 0.0 { widest + GAP } else { 0.0 };
	let below = |marks: &[Label]| margins(marks, chart.width, labels);
	let along_x = |plan: &Plan| -> Result<(Vec<Label>, (f64, f64)), Error> {
		match &plan.x {
			_ if x_hidden => Ok((Vec::new(), (labels, 0.0))),
			Along::Numbers(domain) => measure.numbers(
				&at,
				x_part.map(|p| p.0),
				"width",
				*domain,
				(x_step, false),
				below,
			),
			Along::Names(names) => {
				let marks = categories(names)?;
				let sides = below(&marks).ok_or_else(|| {
					Error::new(
						at.item("width"),
						"the categories do not fit side by side; use a larger width, shorter names or horizontal bars",
					)
				})?;
				Ok((marks, sides))
			}
		}
	};
	let (mut x_marks, (mut l, mut r)) = along_x(&plan)?;
	if let Along::Numbers(first) = plan.x
		&& !values.is_empty()
	{
		// the margins depend on the ticks, and the ticks on the room for values
		for _ in 0..3 {
			let length = chart.width - l - r - 2.0;
			let domain = room(&at, x_part, "width", first, &values, length, |w| {
				w + VALUE_GAP
			})?;
			plan.x = Along::Numbers(domain);
			(x_marks, (l, r)) = along_x(&plan)?;
		}
	}
	if x_quiet {
		x_marks.iter_mut().for_each(Label::clear);
		(l, r) = (labels, 0.0);
	}
	let left = (chart.x + l).ceil();
	let right = (chart.x + chart.width - r).floor();
	let width = right - left;
	if width < MIN_PLOT {
		let need = chart.width + MIN_PLOT - width;
		return Err(Error::new(at.item("width"), no_room("labels", need)));
	}
	let inner = Inner {
		left,
		top,
		width,
		height,
	};

	// a line and a label for each tick, a swatch and a name for each series,
	// and the title, two axis labels, the axis and both ends of the clip
	let others = 2 * (y_marks.len() + x_marks.len()) + 15 * plan.series.len() + 7;
	spend(&mut write.budget.shapes, others, &at)?;
	if let Some(color) = parts.panel {
		write.out.push(Shape::Rect(Rect {
			x: left,
			y: top,
			width,
			height,
			radius: 0.0,
			fill: Some(color),
			stroke: None,
		}));
	}
	for m in &y_marks {
		let y = bottom - m.at * height;
		if m.line {
			write.out.push(line(left, y, right, y, inside.grid, 1.0));
		}
		if m.label.is_empty() {
			continue;
		}
		let base = y + MIDDLE * TICK;
		write.text(
			left - GAP,
			base,
			&m.label,
			Face::Sans,
			TICK,
			theme.quiet,
			Anchor::End,
		)?;
	}
	for m in &x_marks {
		let x = left + m.at * width;
		if m.line {
			write.out.push(line(x, top, x, bottom, inside.grid, 1.0));
		}
		if m.label.is_empty() {
			continue;
		}
		let base = bottom + GAP + 0.8 * TICK;
		write.text(
			x,
			base,
			&m.label,
			Face::Sans,
			TICK,
			theme.quiet,
			Anchor::Middle,
		)?;
	}
	if let Some((text, width_of, base)) = x_label {
		// under the middle of the plot, but inside the chart
		let half = width_of / 2.0;
		let x = (left + width / 2.0)
			.min(chart.x + chart.width - half)
			.max(chart.x + half);
		write.text(
			x,
			base,
			&text,
			Face::Sans,
			LABEL,
			theme.quiet,
			Anchor::Middle,
		)?;
	}
	write.out.push(Shape::Clip(Rect {
		x: left,
		y: top,
		width,
		height,
		radius: 0.0,
		fill: None,
		stroke: None,
	}));
	let mut draw = Draw {
		at: &at,
		plan: &plan,
		inner,
		colors,
		paper: inside.paper,
		out: Vec::new(),
		labeled: Vec::new(),
	};
	draw.draw(&mut write.budget.shapes)?;
	let Draw { out, labeled, .. } = draw;
	write.out.extend(out);
	let labels = value_labels(&at, &plan, parts.axes, &values, &labeled, inner)?;
	let rules = rules(
		&at,
		&parts,
		&plan,
		&measure,
		inside.quiet,
		inner,
		&mut write.budget.shapes,
	)?;
	let mut rule_labels = Vec::new();
	for (path, label) in rules {
		write.out.push(path);
		rule_labels.extend(label);
	}
	write.out.push(Shape::Unclip);
	spend(&mut write.budget.shapes, labels.len(), &at)?;
	for (x, y, anchor, text) in labels {
		write.text(x, y, text, Face::Sans, TICK, inside.ink, anchor)?;
	}
	for (x, y, text, anchor) in rule_labels {
		write.text(x, y, text, Face::Sans, TICK, inside.quiet, anchor)?;
	}
	// where the bars start, or the bottom of the plot
	let has = |what: fn(&Marks) -> bool| plan.layers.iter().any(|l| what(&l.marks));
	let bars = has(|m| matches!(m, Marks::Bars(_)));
	let bins = has(|m| matches!(m, Marks::Bins(..)));
	// between the edges of the plot it is on the panel
	let axis = |v: f64, edges: [f64; 2]| {
		if edges.contains(&v) {
			theme.axis
		} else {
			inside.axis
		}
	};
	write.out.push(match (&plan.x, &plan.y) {
		(Along::Numbers(x), Along::Names(_)) if bars => {
			let x = left + x.at(x.base()) * width;
			line(x, top, x, bottom, axis(x, [left, right]), 1.0)
		}
		(_, Along::Numbers(y)) if bars || bins => {
			let y = bottom - y.at(y.base()) * height;
			line(left, y, right, y, axis(y, [top, bottom]), 1.0)
		}
		_ => line(left, bottom, right, bottom, theme.axis, 1.0),
	});
	Ok(write.out)
}

/// Between the end of a bar and its value.
const VALUE_GAP: f64 = 5.0;
/// The room that a value needs above or below a bar.
const VALUE_HIGH: f64 = 4.0 + TICK;

/// The value of a bar as it is written, and its width.
struct Value {
	value: f64,
	text: String,
	width: f64,
}
/// Grow an automatic range until every value fits beyond its bar. `need` is
/// the room for a value of some width, and `length` that of the axis.
fn room(
	at: &Paths,
	part: Option<(usize, &Axis)>,
	side: &str,
	domain: Domain,
	values: &[Value],
	length: f64,
	need: impl Fn(f64) -> f64,
) -> Result<Domain, Error> {
	if values.is_empty() || part.is_some_and(|(_, axis)| axis.bounds.is_some()) {
		return Ok(domain);
	}
	let mut grown = domain;
	// each end moves the other, by less each time
	for _ in 0..16 {
		for v in values {
			let need = need(v.width) + 0.5;
			let left = length - need;
			if left <= MIN_PLOT / 2.0 {
				return Err(Error::new(
					at.item(side),
					format!("leaves no room for the values of the bars; use a larger {side}"),
				));
			}
			// of the range up to the value, so that no product overflows
			let part = need / left;
			if v.value >= 0.0 {
				grown.high = grown.high.max(v.value + (v.value - grown.low) * part);
			} else {
				grown.low = grown.low.min(v.value + (v.value - grown.high) * part);
			}
		}
	}
	if grown.span().is_finite() {
		Ok(grown)
	} else {
		Err(Error::new(
			at.item("figure"),
			"the range of the values is too large",
		))
	}
}

/// Left, top, right and bottom.
type Area = [f64; 4];
fn meet(a: Area, b: Area) -> bool {
	a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Where the values of the bars go, if they fit.
fn value_labels<'a>(
	at: &Paths,
	plan: &Plan,
	[x_part, y_part]: [Option<(usize, &Axis)>; 2],
	values: &'a [Value],
	bars: &[Rect],
	inner: Inner,
) -> Result<Vec<(f64, f64, Anchor, &'a str)>, Error> {
	let upright = plan.upright();
	let mut labels = Vec::with_capacity(values.len());
	let mut areas: Vec<(Area, Area)> = Vec::with_capacity(values.len());
	for (v, r) in values.iter().zip(bars) {
		let (label, area) = if upright {
			let x = r.x + r.width / 2.0;
			// digits reach 0.73 of the size above the baseline
			let (top, bottom) = if v.value >= 0.0 {
				(r.y - 4.0 - 0.73 * TICK, r.y - 4.0)
			} else {
				let end = r.y + r.height;
				(end + 4.0, end + 4.0 + 0.73 * TICK)
			};
			let half = v.width / 2.0;
			(
				(x, bottom, Anchor::Middle),
				[x - half, top, x + half, bottom],
			)
		} else {
			let y = r.y + r.height / 2.0;
			let (left, x, anchor) = if v.value >= 0.0 {
				let x = r.x + r.width + VALUE_GAP;
				(x, x, Anchor::Start)
			} else {
				let x = r.x - VALUE_GAP;
				(x - v.width, x, Anchor::End)
			};
			let half = MIDDLE * TICK;
			(
				(x, y + half, anchor),
				[left, y - half, left + v.width, y + half],
			)
		};
		labels.push((label.0, label.1, label.2, v.text.as_str()));
		areas.push((area, [r.x, r.y, r.x + r.width, r.y + r.height]));
	}
	let plot = [
		inner.left,
		inner.top,
		inner.left + inner.width,
		inner.top + inner.height,
	];
	let (part, side, across) = if upright {
		(y_part, "height", "width")
	} else {
		(x_part, "width", "height")
	};
	for (a, _) in &areas {
		let (ends, sides) = if upright {
			([1, 3], [0, 2])
		} else {
			([0, 2], [1, 3])
		};
		if a[ends[0]] < plot[ends[0]] - 1e-6 || a[ends[1]] > plot[ends[1]] + 1e-6 {
			let path = match part {
				Some((
					k,
					Axis {
						bounds: Some(_), ..
					},
				)) => at.part(k, "bounds"),
				_ => at.item(side),
			};
			return Err(Error::new(
				path,
				"leaves no room for the values of the bars",
			));
		}
		if a[sides[0]] < plot[sides[0]] - 1e-6 || a[sides[1]] > plot[sides[1]] + 1e-6 {
			return Err(Error::new(
				at.item(across),
				"is too small for the values of the bars",
			));
		}
	}
	// only neighbors along the axis of names can meet
	let start = if upright { 0 } else { 1 };
	areas.sort_by(|a, b| a.0[start].total_cmp(&b.0[start]));
	let longest = areas
		.iter()
		.flat_map(|(a, b)| [a[start + 2] - a[start], b[start + 2] - b[start]])
		.fold(0.0, f64::max);
	for (i, (label, bar)) in areas.iter().enumerate() {
		for (next, next_bar) in &areas[i + 1..] {
			if next[start] > label[start] + 2.0 * longest {
				break;
			}
			if meet(*label, *next) || meet(*label, *next_bar) || meet(*bar, *next) {
				return Err(Error::new(
					at.item(across),
					"is too small for the values of the bars, which overlap",
				));
			}
		}
	}
	Ok(labels)
}

const DASH: f64 = 6.0;
const SPACE: f64 = 4.0;
type Written<'a> = (f64, f64, &'a str, Anchor);

/// A dashed line for each rule, and its label.
fn rules<'a>(
	at: &Paths,
	parts: &Parts<'a>,
	plan: &Plan,
	measure: &Measure,
	color: Color,
	inner: Inner,
	budget: &mut usize,
) -> Result<Vec<(Shape, Option<Written<'a>>)>, Error> {
	let mut out = Vec::with_capacity(parts.rules.len());
	for (k, rule) in &parts.rules {
		let place = if rule.on_x {
			inner.left + plan.x.at(rule.value) * inner.width
		} else {
			inner.bottom() - plan.y.at(rule.value) * inner.height
		};
		let (from, to) = if rule.on_x {
			(inner.top, inner.bottom())
		} else {
			(inner.left, inner.right())
		};
		// two ends and a gap for each dash, the rule and its label
		let dashes = ((to - from) / (DASH + SPACE)).ceil().max(0.0) as usize;
		spend(budget, 3 * dashes + 2, at)?;
		let mut path = Vec::with_capacity(3 * dashes);
		for dash in 0..dashes {
			let start = from + dash as f64 * (DASH + SPACE);
			for end in [start, (start + DASH).min(to)] {
				path.push(Some(if rule.on_x {
					(place, end)
				} else {
					(end, place)
				}));
			}
			path.push(None);
		}
		let label = match rule.label.as_deref().filter(|l| !l.is_empty()) {
			None => None,
			Some(text) => {
				let width = measure.width(|| at.part(*k, "label"), text, Face::Sans, TICK)?;
				let fits = |space: f64| width + 4.0 <= space;
				let room = if rule.on_x {
					fits(inner.right() - place) || fits(place - inner.left)
				} else {
					width + 8.0 <= inner.width
				};
				if !room {
					return Err(Error::new(at.part(*k, "label"), "does not fit in the plot"));
				}
				Some(if !rule.on_x {
					// above the line, or below it at the top of the plot
					let above = place - 4.0;
					let below = place + 4.0 + 0.76 * TICK;
					let y = if above - TICK < inner.top {
						below
					} else {
						above
					};
					(inner.right() - 4.0, y, text, Anchor::End)
				} else if fits(inner.right() - place) {
					(place + 4.0, inner.top + TICK, text, Anchor::Start)
				} else {
					(place - 4.0, inner.top + TICK, text, Anchor::End)
				})
			}
		};
		out.push((Shape::Path(path, Stroke { color, width: 1.5 }), label));
	}
	Ok(out)
}

/// The colors of the series, from the script or for the background.
fn palette<'a>(
	at: &Paths,
	parts: &Parts<'a>,
	theme: &'a Theme,
	series: usize,
) -> Result<&'a [Color], Error> {
	let Some((k, colors)) = parts.palette else {
		return Ok(&theme.series);
	};
	let wrong = |message| Err(Error::new(at.part(k, "colors"), message));
	if !(1..=MAX_SERIES).contains(&colors.len()) {
		return wrong(format!("must have 1 to {MAX_SERIES} colors"));
	}
	if colors.len() < series {
		return wrong(format!("has {} colors for {series} series", colors.len()));
	}
	Ok(colors)
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64, color: Color, width: f64) -> Shape {
	Shape::Line(Line {
		x1,
		y1,
		x2,
		y2,
		stroke: Stroke { color, width },
	})
}

struct Writer<'a> {
	at: &'a Paths<'a>,
	budget: &'a mut Budget,
	out: Vec<Shape>,
}
impl Writer<'_> {
	fn fits(&self, path: &str, width: f64) -> Result<(), Error> {
		if width <= self.at.chart.width {
			return Ok(());
		}
		Err(Error::new(
			path,
			format!(
				"needs a width of {}, but the chart has {}",
				width.ceil(),
				self.at.chart.width
			),
		))
	}
	#[allow(clippy::too_many_arguments)]
	fn text(
		&mut self,
		x: f64,
		y: f64,
		text: &str,
		font: Face,
		size: f64,
		fill: Color,
		anchor: Anchor,
	) -> Result<(), Error> {
		charge(
			&mut self.budget.text,
			text.len(),
			&self.at.item("figure"),
			format!("{MAX_TEXT_BYTES} bytes of text"),
		)?;
		self.out.push(Shape::Text(Text {
			x,
			y,
			text: text.into(),
			font,
			size,
			fill,
			anchor,
			track: 0.0,
		}));
		Ok(())
	}
}

#[cfg(test)]
mod tests;
