//! ADR 0508: turn a chart into shapes that both outputs draw.
mod dial;
mod funnel;
mod marks;
mod pie;
mod plan;
mod shapes;
mod wide;

use crate::calendar::{Calendar, Every, Unit};
use crate::font::{Face, Fonts};
use crate::scale::{Domain, LogTicks, Step, Tick, ends, ln_ratio, significant};
use crate::{
	Anchor, Axis, Chart, Color, Error, Kind, Line, MAX_SERIES, MAX_SHAPES, MAX_SLOTS,
	MAX_TEXT_BYTES, MAX_TICKS, Mark, Part, Rect, Stroke, Text, Title,
};
use marks::{Draw, Inner, Named, marker, ramp};
use plan::{
	Along, Cells, Layer, Marks, Names, Parts, Paths, Plan, Shown, calendar, parts, plan, step,
};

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
	/// A circle that others are seen through, with an edge of its color.
	Bubble(f64, f64, f64, Color),
	/// A polygon that others are seen through.
	Area(Vec<(f64, f64)>, Color),
	Polygon(Vec<(f64, f64)>, Color),
	/// An area with an edge, or one of the two.
	Outline(crate::Path),
	/// A shape with an opacity. It is no clip, bubble or area.
	Faded(f64, Box<Shape>),
	/// Shapes up to `Unclip` are drawn inside this rectangle only.
	Clip(Rect),
	Unclip,
}

/// The opacity of a bubble and of its edge, and the width of the edge, as in
/// Polariton.
pub(crate) const BUBBLE: (f64, f64, f64) = (0.7, 0.9, 1.0);
/// The opacity of a band.
pub(crate) const AREA: f64 = 0.3;
/// The radius of a bubble at a place from 0 to 1 between the least and the
/// largest value, as in Polariton.
fn radius(part: f64) -> f64 {
	2.0 + 28.0 * part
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
/// The colors of counts, from 0 to the largest, and of values: the ramp
/// `Viridis` of Polariton.
static VIRIDIS: [Color; 5] = [
	color(0x440154),
	color(0x3b528b),
	color(0x21918d),
	color(0x5ec962),
	color(0xfde725),
];
/// The colors around a middle: the ramp `BlueWhiteRed` of Polariton.
static BLUE_WHITE_RED: [Color; 3] = [color(0x053075), color(0xffffff), color(0xb30326)];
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
	/// A second line of text and its width: the date or the year of moments,
	/// at the first one and where it changes.
	under: Option<(String, f64)>,
}
impl Label {
	/// Leave the line only.
	fn clear(&mut self) {
		self.label.clear();
		self.width = 0.0;
		self.under = None;
	}
	/// Half of the room that it needs along a level axis.
	fn half(&self) -> f64 {
		let under = self.under.as_ref().map_or(0.0, |u| u.1);
		self.width.max(under) / 2.0
	}
}
/// A tick of an axis of moments.
#[derive(Clone, Copy)]
struct Moment {
	ms: i64,
	/// From 0 to 1 along the axis.
	at: f64,
	line: bool,
}
/// The ticks of a step. `None` if there are too many. Where each tick begins
/// a period of the bars or bins and its label names that, the label stands at
/// the middle of it, as names do, and without a line.
fn moments(
	calendar: &Calendar,
	domain: Domain,
	every: Every,
	period: Option<Every>,
) -> Option<Vec<Moment>> {
	let named = period.filter(|period| every.unit.names(period.unit));
	let middles = named.and_then(|period| {
		// the first period can begin before the axis
		let low = calendar.period(period, domain.low.floor() as i64)?.0 as f64;
		let ticks = calendar.ticks(every, low, domain.high, MAX_TICKS)?;
		let middle = |ms: i64| {
			let (start, end) = calendar.period(period, ms)?;
			let at = (domain.at(start as f64) + domain.at(end as f64)) / 2.0;
			(start == ms).then_some(Moment {
				ms,
				at,
				line: false,
			})
		};
		let all: Option<Vec<_>> = ticks.into_iter().map(middle).collect();
		let mut all = all?;
		all.retain(|tick| (0.0..=1.0).contains(&tick.at));
		Some(all)
	});
	middles.or_else(|| {
		let ticks = calendar.ticks(every, domain.low, domain.high, MAX_TICKS)?;
		let tick = |ms| Moment {
			ms,
			at: domain.at(ms as f64),
			line: true,
		};
		Some(ticks.into_iter().map(tick).collect())
	})
}
/// Whether the labels below a plot of this width stay apart.
fn stay_apart(marks: &[Label], width: f64) -> bool {
	let apart = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0) * width >= (a.1 + b.1) / 2.0 + APART;
	let under: Vec<_> = marks
		.iter()
		.filter_map(|m| Some((m.at, m.under.as_ref()?.1)))
		.collect();
	marks
		.windows(2)
		.all(|m| apart((m[0].at, m[0].width), (m[1].at, m[1].width)))
		&& under.windows(2).all(|u| apart(u[0], u[1]))
}

/// More bars or bins than this are not all named.
const MAX_LABELED: f64 = 24.0;
/// The first step that an axis of moments tries: the period of its bars and
/// bins if they are few and one has its middle in sight, and otherwise one for
/// some ticks.
fn first_step(calendar: &Calendar, domain: Domain, period: Option<Every>) -> Every {
	let few = |p: &Every| {
		domain.span() <= (MAX_LABELED + 0.5) * p.length()
			&& moments(calendar, domain, *p, period).is_some_and(|ticks| !ticks.is_empty())
	};
	period
		.filter(few)
		.unwrap_or_else(|| Every::within(domain.span()))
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
				under: None,
			})
			.collect()
	}
	/// The labels of moments. Below a plot, what neighbors share is a second
	/// line, and beside it stands before the first line.
	fn dates(&self, calendar: &Calendar, unit: Unit, ticks: &[Moment], below: bool) -> Vec<Label> {
		let mut shared = String::new();
		let label = |&Moment { ms, at, line }: &Moment| {
			let (mut label, rest) = calendar.label(unit, ms);
			let mut under = None;
			if rest != shared {
				if below {
					under = Some((rest.clone(), self.digits(&rest)));
				} else {
					// 05.240 goes on with the minute before it
					let gap = if unit == Unit::Millisecond { ":" } else { " " };
					label = format!("{rest}{gap}{label}");
				}
				shared = rest;
			}
			Label {
				at,
				width: self.digits(&label),
				label,
				line,
				under,
			}
		};
		ticks.iter().map(label).collect()
	}
	/// The labels of an axis of moments, with the first automatic step for
	/// which `fits` returns a value.
	#[allow(clippy::too_many_arguments)]
	fn moments<T>(
		&self,
		at: &Paths,
		part: Option<usize>,
		side: &str,
		domain: Domain,
		(calendar, every): &(Calendar, Option<Every>),
		period: Option<Every>,
		fits: impl Fn(&[Label]) -> Option<T>,
	) -> Result<(Vec<Label>, T), Error> {
		let below = side == "width";
		let ticks = |every| moments(calendar, domain, every, period);
		// where the date changes soon after the first tick, the first one has no
		// room for its own
		let fit = |mut marks: Vec<Label>| {
			if let Some(fit) = fits(&marks) {
				return Some((marks, fit));
			}
			let second = marks.iter().skip(1).any(|m| m.under.is_some());
			marks.first_mut().filter(|_| second)?.under = None;
			let fit = fits(&marks)?;
			Some((marks, fit))
		};
		let crowded = || {
			let error = format!("the tick labels do not fit side by side; use a larger {side}");
			Error::new(at.item(side), error)
		};
		if let Some(every) = *every {
			let wrong = |e: String| {
				let path = part.map_or_else(|| at.item(side), |k| at.part(k, "tick_every"));
				Error::new(path, e)
			};
			let ticks =
				ticks(every).ok_or_else(|| wrong(format!("gives more than {MAX_TICKS} ticks")))?;
			if ticks.is_empty() {
				return Err(wrong("has no tick inside the axis".into()));
			}
			return fit(self.dates(calendar, every.unit, &ticks, below)).ok_or_else(crowded);
		}
		let mut step = Some(first_step(calendar, domain, period));
		// the ticks of the largest step that has two
		let mut last = None;
		while let Some(every) = step {
			// one bar alone has one label
			let least = if period == Some(every) { 1 } else { 2 };
			let Some(ticks) = ticks(every).filter(|ticks| ticks.len() >= least) else {
				break;
			};
			if let Some(fit) = fit(self.dates(calendar, every.unit, &ticks, below)) {
				return Ok(fit);
			}
			last = Some((every.unit, ticks));
			step = every.coarser();
		}
		let Some((unit, ticks)) = last else {
			let bounds = part.filter(|k| {
				let (Part::XAxis(axis) | Part::YAxis(axis)) = &at.chart.figure[*k] else {
					return false;
				};
				axis.bounds.is_some()
			});
			return Err(Error::new(
				bounds.map_or_else(|| at.item("figure"), |k| at.part(k, "bounds")),
				"the range of the moments has less than two whole milliseconds",
			));
		};
		// no step is left, so leave out some of its ticks
		for by in 2..ticks.len() {
			let some: Vec<Moment> = ticks.iter().copied().step_by(by).collect();
			if let Some(fit) = fit(self.dates(calendar, unit, &some, below)) {
				return Ok(fit);
			}
		}
		Err(crowded())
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
			let half = m.half() + 1.0;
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
	let apart = inner < MIN_PLOT || stay_apart(marks, inner - 2.0);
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
	let times = [calendar(&at, x_part)?, calendar(&at, y_part)?];
	let counts = !plan.layers.is_empty()
		&& plan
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
			let bars = bars.iter().filter(|bar| plan.in_sight(bar.category));
			values.extend(bars.filter_map(|bar| {
				let text = bar.label.clone()?;
				Some(Value {
					up: bar.up,
					end: bar.end(),
					width: measure.digits(&text),
					text,
					cut: plan.is_cut(bar.category),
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
				Kind::Line { .. } | Kind::Parallel => {
					line(left, middle, left + swatch, middle, color, 2.0)
				}
				Kind::Scatter { .. } | Kind::Bubble { .. } => {
					marker(shape.unwrap_or(0), center, middle, 4.0, color)
				}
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
	match plan.layers.first().map(|layer| &layer.marks) {
		Some(Marks::Slices(slices)) => {
			pie::draw(&mut write, &measure, slices, colors, background, top)?;
			return Ok(write.out);
		}
		Some(Marks::Stages(stages)) => {
			let ink = theme.ink;
			funnel::draw(&mut write, &measure, stages, colors, [background, ink], top)?;
			return Ok(write.out);
		}
		Some(Marks::Rings(rings)) => {
			dial::draw(&mut write, &measure, rings, colors, &theme, top)?;
			return Ok(write.out);
		}
		Some(Marks::Rows(rows)) => {
			let look = wide::Look {
				theme: &theme,
				colors,
				focus: &plan.focus,
			};
			let round = matches!(plan.layers[0].mark.kind, Kind::Radar { .. });
			let draw = if round { wide::radar } else { wide::parallel };
			draw(&mut write, &measure, rows, &look, top)?;
			return Ok(write.out);
		}
		_ => {}
	}
	// a label is the name of the column if all marks agree on it
	let label = |axis: usize| {
		if let Some((k, Axis { label: Some(l), .. })) = parts.axes[axis] {
			return (at.part(k, "label"), l.clone());
		}
		// shapes have no columns
		let Some((first_mark, _)) = parts.marks.first() else {
			return (String::new(), String::new());
		};
		// a band goes with the name of the marks beside it
		let is_band = |m: &Mark| matches!(m.kind, Kind::Band);
		let all = parts.marks.iter().all(|m| is_band(m.1));
		let voices = parts
			.marks
			.iter()
			.filter(|m| all || axis == 0 || !is_band(m.1));
		let between: Vec<String> = voices
			.clone()
			.map(|(_, m)| match (&m.lower, &m.middle) {
				(_, Some(middle)) => middle.clone(),
				(Some(low), _) if let Some((open, close)) = &m.body => {
					format!("{open} / {} / {low} / {close}", m.y)
				}
				(Some(lower), _) => format!("{lower} / {}", m.y),
				_ => String::new(),
			})
			.collect();
		let mut names = voices
			.zip(&between)
			.map(|((_, m), between)| match (axis, m.kind) {
				(_, Kind::Bar { percent: true, .. }) if axis == usize::from(plan.upright) => {
					"share (%)"
				}
				(0, _) => m.x.as_str(),
				(_, Kind::Area { percent: true }) => "share (%)",
				(_, Kind::Histogram { .. }) => "count",
				(_, Kind::Band | Kind::Candle) => between.as_str(),
				_ => m.y.as_str(),
			});
		let first = names.next().unwrap_or_default();
		let agreed = if names.all(|name| name == first) {
			first
		} else {
			""
		};
		(at.part(*first_mark, ["x", "y"][axis]), agreed.to_string())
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
	let mut row = if x_quiet { 0.0 } else { TICK_ROW + GAP };
	// the period of bars and bins is for the axis where they lie
	let periods = [
		plan.every
			.filter(|_| plan.periods.is_none() || plan.upright),
		plan.every
			.filter(|_| plan.periods.is_some() && !plan.upright),
	];
	if let (Some((calendar, every)), Along::Numbers(domain), false) = (&times[0], &plan.x, x_quiet)
	{
		let every = every.unwrap_or_else(|| first_step(calendar, *domain, periods[0]));
		if every.unit < Unit::Year {
			row += TICK_ROW;
		}
	}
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
			let path = || name.path(&at);
			marks.push(Label {
				at: (c as f64 + 0.5) / n,
				width: measure.width(path, name.text, Face::Sans, TICK)?,
				label: name.text.to_string(),
				line: false,
				under: None,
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
		&& plan.upright
		&& !values.is_empty()
	{
		*domain = room(&at, y_part, "height", *domain, &values, height, |_| {
			VALUE_HIGH
		})?;
	}
	let mut y_marks = match &plan.y {
		_ if y_hidden => Vec::new(),
		Along::Numbers(domain) if let Some(time) = &times[1] => {
			let part = y_part.map(|p| p.0);
			measure
				.moments(&at, part, "height", *domain, time, periods[1], stacked)?
				.0
		}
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
	// the keys of sizes and colors stand beside the plot
	let sizes = Sizes::fit(&at, &parts, &plan, &measure, height)?;
	let used = sizes.as_ref().map_or(0.0, |sizes| sizes.high + KEY_GAP);
	let key = Key::fit(&at, &parts, &plan, &measure, height - used)?;
	let beside = f64::max(
		sizes.as_ref().map_or(0.0, |sizes| sizes.width),
		key.as_ref().map_or(0.0, |key| key.width),
	);
	let total = chart.width - beside;
	let below = |marks: &[Label]| margins(marks, total, labels);
	let along_x = |plan: &Plan| -> Result<(Vec<Label>, (f64, f64)), Error> {
		match &plan.x {
			_ if x_hidden => Ok((Vec::new(), (labels, 0.0))),
			Along::Numbers(domain) if let Some(time) = &times[0] => {
				let part = x_part.map(|p| p.0);
				measure.moments(&at, part, "width", *domain, time, periods[0], below)
			}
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
					// without numbers on y, there are no bars to turn
					let other = match &plan.y {
						Along::Numbers(_) => "horizontal bars",
						Along::Names(_) => "a hidden axis",
					};
					Error::new(
						at.item("width"),
						format!(
							"the categories do not fit side by side; use a larger width, shorter names or {other}"
						),
					)
				})?;
				Ok((marks, sides))
			}
		}
	};
	let (mut x_marks, (mut l, mut r)) = along_x(&plan)?;
	if let Along::Numbers(first) = plan.x
		&& !plan.upright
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
	let right = (chart.x + total - r).floor();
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
	let under = x_marks.iter().filter(|m| m.under.is_some()).count();
	let others = 2 * (y_marks.len() + x_marks.len()) + under + 15 * plan.series.len() + 7;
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
		let under = m.under.as_ref().map(|u| (base + TICK_ROW, u.0.as_str()));
		for (base, text) in [Some((base, m.label.as_str())), under]
			.into_iter()
			.flatten()
		{
			write.text(x, base, text, Face::Sans, TICK, theme.quiet, Anchor::Middle)?;
		}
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
	write.out.push(inner.clip());
	let mut draw = Draw {
		measure: &measure,
		at: &at,
		plan: &plan,
		inner,
		colors,
		paper: inside.paper,
		ink: inside.ink,
		out: Vec::new(),
		labeled: Vec::new(),
		filled: Vec::new(),
		named: Vec::new(),
		most: 0,
	};
	draw.draw(write.budget)?;
	let Draw {
		out,
		labeled,
		filled,
		named,
		most,
		..
	} = draw;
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
	let plot = inner.area();
	for (r, text, color) in &filled {
		// a value that does not fit is left out, since most stacks have some
		let (width, height) = (measure.digits(text) + 4.0, 0.73 * TICK + 4.0);
		if width > r.width || height > r.height {
			continue;
		}
		let middle = r.x + r.width / 2.0;
		let [half, tall] = [width / 2.0, height / 2.0];
		let level = r.y + r.height / 2.0;
		// nor does one at the middle of a bar that the bounds cut
		if !within(
			[middle - half, level - tall, middle + half, level + tall],
			plot,
		) {
			continue;
		}
		spend(&mut write.budget.shapes, 1, &at)?;
		let base = level + MIDDLE * TICK;
		let ink = Theme::on(*color).ink;
		write.text(middle, base, text, Face::Sans, TICK, ink, Anchor::Middle)?;
	}
	names(&mut write, &measure, named, inner, inside.ink)?;
	for (x, y, text, anchor) in rule_labels {
		write.text(x, y, text, Face::Sans, TICK, inside.quiet, anchor)?;
	}
	let aside = chart.x + chart.width - beside + KEY_GAP;
	if let Some(sizes) = &sizes {
		sizes.draw(&mut write, (aside, top), &theme)?;
	}
	// without a point in the plot there is nothing to read from a key
	if let Some(key) = &key {
		let counts = [(1.0, most.to_string()), (0.0, "0".to_string())];
		let numbers = match key.numbers.as_slice() {
			[] if most == 0 => None,
			[] => Some(counts.as_slice()),
			numbers => Some(numbers),
		};
		if let Some(numbers) = numbers {
			key.draw(&mut write, (aside, top + used), numbers, colors, &theme)?;
		}
	}
	// where the bars start, or the bottom of the plot
	let has = |what: fn(&Layer) -> bool| plan.layers.iter().any(what);
	let bars = has(|l| matches!(l.marks, Marks::Bars(_)) && l.mark.from.is_none());
	let bins = has(|l| matches!(l.marks, Marks::Bins(..)));
	// between the edges of the plot it is on the panel
	let axis = |v: f64, edges: [f64; 2]| {
		if edges.contains(&v) {
			theme.axis
		} else {
			inside.axis
		}
	};
	write.out.push(match (&plan.x, &plan.y) {
		(Along::Numbers(x), _) if bars && !plan.upright => {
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

/// Between the plot and the key of its colors.
const KEY_GAP: f64 = 16.0;
const KEY_BAR: f64 = 15.0;
/// Between the bar of the key and its numbers.
const KEY_TEXT: f64 = 5.0;
const KEY_HIGH: f64 = 145.0;
const KEY_STRIPS: usize = 50;

/// What the sizes of the bubbles mean: the least and the largest one, and one
/// halfway between them.
struct Sizes<'a> {
	/// With the gap before it.
	width: f64,
	high: f64,
	title: &'a str,
	/// A radius and its number.
	samples: Vec<(f64, String)>,
}
impl<'a> Sizes<'a> {
	/// Between two circles.
	const GAP: f64 = 4.0;
	/// The height of a sample, which has room for its number.
	fn row(radius: f64) -> f64 {
		TICK_ROW.max(2.0 * radius) + Self::GAP
	}
	/// The key beside a plot of this height, if there are bubbles.
	fn fit(
		at: &Paths<'a>,
		parts: &Parts,
		plan: &Plan<'a>,
		measure: &Measure,
		height: f64,
	) -> Result<Option<Self>, Error> {
		let layers = plan.layers.iter().zip(&parts.marks);
		let found = layers.filter_map(|(layer, (k, _))| match (layer.mark.kind, &layer.marks) {
			(Kind::Bubble { point_size }, Marks::Points { rows, size, .. })
				if parts.legend && rows.iter().any(|p| p.1.is_some()) =>
			{
				Some((*k, layer.mark, point_size, size.as_ref()?.span))
			}
			_ => None,
		});
		let Some((k, mark, factor, span)) = { found }.next() else {
			return Ok(None);
		};
		let places: &[f64] = if span.differ() {
			&[0.0, 0.5, 1.0]
		} else {
			&[0.0]
		};
		let numbers = places
			.iter()
			.map(|part| span.low + (span.high - span.low) * part);
		let texts = apart(&numbers.collect::<Vec<_>>());
		let widest = texts.iter().map(|t| measure.digits(t)).fold(0.0, f64::max);
		let radii = places.iter().map(|part| factor * radius(*part));
		let samples: Vec<(f64, String)> = radii.zip(texts).collect();
		let high = TICK_ROW + samples.iter().map(|s| Self::row(s.0)).sum::<f64>();
		if high > height {
			let need = at.chart.height + high - height;
			return Err(Error::new(
				at.item("height"),
				format!(
					"leaves no room for the key of the sizes; it needs {}, or a hidden legend",
					need.ceil()
				),
			));
		}
		let title = mark.size.as_deref().unwrap_or_default();
		let title_width = measure.width(|| at.part(k, "size"), title, Face::Sans, TICK)?;
		let largest = samples.iter().map(|s| s.0).fold(0.0, f64::max);
		Ok(Some(Self {
			width: KEY_GAP + title_width.max(2.0 * largest + KEY_TEXT + widest),
			high,
			title,
			samples,
		}))
	}
	fn draw(
		&self,
		write: &mut Writer,
		(left, top): (f64, f64),
		theme: &Theme,
	) -> Result<(), Error> {
		// the title, and a circle and a number for each sample
		let shapes = 1 + 2 * self.samples.len();
		spend(&mut write.budget.shapes, shapes, write.at)?;
		let mut text = |x: f64, y: f64, text: &str| {
			write.text(x, y, text, Face::Sans, TICK, theme.quiet, Anchor::Start)
		};
		let largest = self.samples.iter().map(|s| s.0).fold(0.0, f64::max);
		text(left, top + 0.73 * TICK, self.title)?;
		let mut y = top + TICK_ROW;
		let mut circles = Vec::with_capacity(self.samples.len());
		for (radius, number) in &self.samples {
			let middle = y + (Self::row(*radius) - Self::GAP) / 2.0;
			circles.push(Shape::Bubble(left + largest, middle, *radius, theme.quiet));
			let beside = left + 2.0 * largest + KEY_TEXT;
			text(beside, middle + MIDDLE * TICK, number)?;
			y += Self::row(*radius);
		}
		write.out.extend(circles);
		Ok(())
	}
}

/// What the colors of a mark mean, if they show numbers.
struct Key<'a> {
	/// With the gap before it.
	width: f64,
	bar: f64,
	title: &'a str,
	/// Places on the ramp, from 0 to 1, and their numbers. There are none for
	/// a hexbin: its largest count is known when the plot has its size, and
	/// the size depends on the key. So its key has room for the number of all
	/// points.
	numbers: Vec<(f64, String)>,
}
impl<'a> Key<'a> {
	/// The key beside a plot of this height, if its colors need one.
	fn fit(
		at: &Paths<'a>,
		parts: &Parts,
		plan: &Plan<'a>,
		measure: &Measure,
		height: f64,
	) -> Result<Option<Self>, Error> {
		if !parts.legend {
			return Ok(None);
		}
		// one of these is the only mark of its figure
		let Some(Layer { mark, marks, .. }) = plan.layers.first() else {
			return Ok(None);
		};
		let (title, path, numbers, widest) = match (mark.kind, marks) {
			(Kind::Hexbin { .. }, Marks::Points { rows, .. }) => {
				let points = rows.iter().filter(|p| p.1.is_some()).count();
				if points == 0 {
					return Ok(None);
				}
				let digit = ('0'..='9')
					.map(|d| measure.digits(&d.to_string()))
					.fold(0.0, f64::max);
				let widest = digit * points.to_string().len() as f64;
				("count", String::new(), Vec::new(), widest)
			}
			(
				kind,
				Marks::Cells(Cells { span, .. })
				| Marks::Points {
					color: Some(Shown { span, .. }),
					..
				},
			) if span.differ() => {
				let mut values = vec![(1.0, span.high), (0.0, span.low)];
				values.extend(span.middle.map(|v| (0.5, v)));
				let texts = apart(&values.iter().map(|v| v.1).collect::<Vec<_>>());
				let widest = texts.iter().map(|t| measure.digits(t)).fold(0.0, f64::max);
				let numbers = values.iter().map(|v| v.0).zip(texts).collect();
				let title = mark.value.as_deref().unwrap_or_default();
				let field = if matches!(kind, Kind::Heatmap { .. }) {
					"value"
				} else {
					"color"
				};
				(title, at.part(parts.marks[0].0, field), numbers, widest)
			}
			_ => return Ok(None),
		};
		let bar = (height - TICK_ROW).min(KEY_HIGH);
		// each number has a line of its own
		let least = numbers.len().max(2) as f64 * TICK_ROW;
		if bar < least {
			let need = at.chart.height + TICK_ROW + least - height;
			return Err(Error::new(
				at.item("height"),
				format!(
					"leaves no room for the key of the colors; it needs {}, or a hidden legend",
					need.ceil()
				),
			));
		}
		let title_width = measure.width(|| path, title, Face::Sans, TICK)?;
		Ok(Some(Self {
			width: KEY_GAP + title_width.max(KEY_BAR + KEY_TEXT + widest),
			bar,
			title,
			numbers,
		}))
	}
	fn draw(
		&self,
		write: &mut Writer,
		(left, top): (f64, f64),
		numbers: &[(f64, String)],
		colors: &[Color],
		theme: &Theme,
	) -> Result<(), Error> {
		// the strips, a frame, the title and the numbers
		let shapes = KEY_STRIPS + 2 + numbers.len();
		spend(&mut write.budget.shapes, shapes, write.at)?;
		let bar = Rect {
			x: left,
			y: top + TICK_ROW,
			width: KEY_BAR,
			height: self.bar,
			radius: 0.0,
			fill: None,
			stroke: None,
		};
		for i in 0..KEY_STRIPS {
			// each covers the rest of the bar, so that there are no seams
			let down = self.bar * i as f64 / KEY_STRIPS as f64;
			let part = 1.0 - i as f64 / (KEY_STRIPS - 1) as f64;
			write.out.push(Shape::Rect(Rect {
				y: bar.y + down,
				height: self.bar - down,
				fill: Some(ramp(colors, part)),
				..bar
			}));
		}
		write.out.push(Shape::Rect(Rect {
			stroke: Some(Stroke {
				color: theme.axis,
				width: 1.0,
			}),
			..bar
		}));
		let mut text = |x: f64, y: f64, text: &str| {
			write.text(x, y, text, Face::Sans, TICK, theme.quiet, Anchor::Start)
		};
		text(left, top + 0.73 * TICK, self.title)?;
		for (part, number) in numbers {
			// digits end at the top of the bar, at its bottom, or between them
			let y = bar.y + self.bar * (1.0 - part) + 0.73 * TICK * part;
			text(left + KEY_BAR + KEY_TEXT, y, number)?;
		}
		Ok(())
	}
}
/// Numbers with three digits, or with as many as they need to differ.
fn apart(values: &[f64]) -> Vec<String> {
	let write = |digits: usize| -> Vec<String> {
		let texts = values.iter().map(|v| significant(*v, digits));
		texts.collect()
	};
	let differ = |texts: &Vec<String>| (1..texts.len()).all(|i| !texts[..i].contains(&texts[i]));
	(3..17).map(write).find(differ).unwrap_or_else(|| write(17))
}

/// Between the end of a bar and its value.
const VALUE_GAP: f64 = 5.0;
/// The room that a value needs above or below a bar.
const VALUE_HIGH: f64 = 4.0 + TICK;

/// The value of a bar as it is written, and its width.
struct Value {
	/// Whether it stands beyond the end of larger numbers.
	up: bool,
	/// Where the bar ends, or its error bar beyond it.
	end: f64,
	text: String,
	width: f64,
	/// Whether the bounds cut its bar. Then it is left out where it has no
	/// room, since no larger chart may have any.
	cut: bool,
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
			if grown.log {
				// the same, for the logarithms
				let beyond = |v: f64, other: f64| v * (ln_ratio(v, other) * part).exp();
				if v.up {
					grown.high = grown.high.max(beyond(v.end, grown.low));
				} else {
					grown.low = grown.low.min(beyond(v.end, grown.high));
				}
			} else if v.up {
				grown.high = grown.high.max(v.end + (v.end - grown.low) * part);
			} else {
				grown.low = grown.low.min(v.end + (v.end - grown.high) * part);
			}
		}
	}
	if grown.span().is_finite() && !(grown.log && grown.low <= 0.0) {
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

fn within([left, top, right, bottom]: Area, plot: Area) -> bool {
	left >= plot[0] - 1e-6
		&& top >= plot[1] - 1e-6
		&& right <= plot[2] + 1e-6
		&& bottom <= plot[3] + 1e-6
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
	let (upright, plot) = (plan.upright, inner.area());
	// the side where a bar begins along the axis of names
	let start = if upright { 0 } else { 1 };
	let mut labels = Vec::with_capacity(values.len());
	let mut areas: Vec<(Area, Area)> = Vec::with_capacity(values.len());
	for (v, r) in values.iter().zip(bars) {
		let (label, area) = if upright {
			let x = r.x + r.width / 2.0;
			// digits reach 0.73 of the size above the baseline
			let (top, bottom) = if v.up {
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
			let (left, x, anchor) = if v.up {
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
		let fits = area[start] >= plot[start] && area[start + 2] <= plot[start + 2];
		if v.cut && !fits {
			continue;
		}
		labels.push((label.0, label.1, label.2, v.text.as_str()));
		areas.push((area, [r.x, r.y, r.x + r.width, r.y + r.height]));
	}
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

/// ADR 0518 I. Each name stands right of its point, or else left, above or
/// below it, where it is in the plot and meets no name before it and no other
/// point with a name. One without such a place is left out.
fn names(
	write: &mut Writer,
	measure: &Measure,
	points: Vec<Named>,
	inner: Inner,
	ink: Color,
) -> Result<(), Error> {
	let plot = inner.area();
	let disc = |p: &Named| [p.at.0 - p.r, p.at.1 - p.r, p.at.0 + p.r, p.at.1 + p.r];
	let discs: Vec<Area> = points.iter().map(disc).collect();
	let mut taken: Vec<Area> = Vec::with_capacity(points.len());
	for (i, p) in points.iter().enumerate() {
		let width = measure.width(|| p.path.clone(), &p.text, Face::Sans, TICK)?;
		let ((x, y), away) = (p.at, p.r + NAME_GAP);
		let half = width / 2.0;
		// digits reach 0.73 of the size above the baseline, and some letters
		// 0.24 below it
		let (above, below) = (0.73 * TICK, 0.24 * TICK);
		let middle = y + MIDDLE * TICK;
		let places = [
			(x + away, middle),
			(x - away - width, middle),
			(x - half, y - away - below),
			(x - half, y + away + above),
		];
		let free = places.into_iter().find_map(|(left, base)| {
			let area = [left, base - above, left + width, base + below];
			let within = area[0] >= plot[0]
				&& area[1] >= plot[1]
				&& area[2] <= plot[2]
				&& area[3] <= plot[3];
			let others = discs.iter().enumerate().filter(|(j, _)| *j != i);
			let clear = !taken
				.iter()
				.chain(others.map(|o| o.1))
				.any(|a| meet(area, *a));
			(within && clear).then_some((left, base, area))
		});
		if let Some((left, base, area)) = free {
			spend(&mut write.budget.shapes, 1, write.at)?;
			write.text(left, base, &p.text, Face::Sans, TICK, ink, Anchor::Start)?;
			taken.push(area);
		}
	}
	Ok(())
}
/// Between a point and its name.
const NAME_GAP: f64 = 4.0;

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
		return Ok(parts.ramp.unwrap_or(&theme.series));
	};
	let wrong = |message| Err(Error::new(at.part(k, "colors"), message));
	if !(1..=MAX_SERIES).contains(&colors.len()) {
		return wrong(format!("must have 1 to {MAX_SERIES} colors"));
	}
	if parts.ramp.is_some() && colors.len() < 2 {
		return wrong("must have at least 2 colors, from the lowest to the highest".into());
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
