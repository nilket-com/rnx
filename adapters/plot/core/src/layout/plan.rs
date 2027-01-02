//! From the columns and the parts of a figure to marks on two axes. Nothing
//! here depends on the size of the chart.
use super::shapes::{Placed, place};
use super::{BLUE_WHITE_RED, Budget, VIRIDIS, charge, spend};
use crate::calendar::{Calendar, Every, FIRST, LAST, NO_PERIOD};
use crate::scale::{Domain, Step, significant};
use crate::stats::{Bins, Density, Summary};
use crate::{
	Axis, Chart, Color, Error, Kind, Legend, MAX_ACROSS, MAX_SERIES, MAX_SLOTS, Mark, Middle, Part,
	Place, Reach, Rule, Scale, Shapes, Title, Values,
};
use jiff::tz::TimeZone;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

pub(crate) struct Paths<'a> {
	pub item: usize,
	pub chart: &'a Chart,
}
impl<'a> Paths<'a> {
	pub fn item(&self, field: &str) -> String {
		format!("items[{}].{field}", self.item)
	}
	pub fn part(&self, part: usize, field: &str) -> String {
		format!("items[{}].figure[{part}].{field}", self.item)
	}
	pub fn cell(&self, column: &str, row: usize) -> String {
		format!("items[{}].data.{column}[{row}]", self.item)
	}
	fn column(&self, part: usize, field: &str, name: &str) -> Result<&'a Values, Error> {
		self.chart
			.data
			.iter()
			.find(|c| c.name == name)
			.map(|c| &c.values)
			.ok_or_else(|| {
				Error::new(
					self.part(part, field),
					format!("there is no column {name:?}"),
				)
			})
	}
}

/// The parts of a figure with their indices.
pub(crate) struct Parts<'a> {
	pub title: Option<(usize, &'a Title)>,
	/// The x axis and the y axis.
	pub axes: [Option<(usize, &'a Axis)>; 2],
	pub marks: Vec<(usize, &'a Mark)>,
	pub rules: Vec<(usize, &'a Rule)>,
	pub shapes: Vec<(usize, &'a Shapes)>,
	pub palette: Option<(usize, &'a [Color])>,
	pub legend: bool,
	/// Whether the legend is all there is.
	pub only: bool,
	pub markers: bool,
	/// The colors that show numbers, unless a palette gives them.
	pub ramp: Option<&'static [Color]>,
	pub order: Option<(usize, &'a [String])>,
	pub focus: Option<(usize, &'a [String])>,
	pub panel: Option<Color>,
}
pub(crate) fn parts<'a>(at: &Paths<'a>) -> Result<Parts<'a>, Error> {
	let (mut title, mut x, mut y) = (None, None, None);
	let (mut palette, mut legend) = (None, None);
	let (mut markers, mut focus, mut panel) = (None, None, None);
	let mut order = None;
	let (mut marks, mut rules) = (Vec::new(), Vec::new());
	let mut shapes = Vec::new();
	for (k, part) in at.chart.figure.iter().enumerate() {
		let (again, what) = match part {
			Part::Title(t) => (title.replace((k, t)).is_some(), "title"),
			Part::XAxis(a) => (x.replace((k, a)).is_some(), "x_axis"),
			Part::YAxis(a) => (y.replace((k, a)).is_some(), "y_axis"),
			Part::Palette(c) => (palette.replace((k, c.as_slice())).is_some(), "palette"),
			Part::Legend(l) => (legend.replace((k, l)).is_some(), "legend"),
			Part::Markers => (markers.replace(()).is_some(), "markers"),
			Part::Focus(names) => (focus.replace((k, names.as_slice())).is_some(), "focus"),
			Part::SeriesOrder(names) => (
				order.replace((k, names.as_slice())).is_some(),
				"series_order",
			),
			Part::Panel(c) => (panel.replace(*c).is_some(), "panel"),
			Part::Mark(m) => {
				let alone = |m: &Mark| match m.kind {
					Kind::Histogram { .. } => "histogram",
					Kind::Bubble { .. } => "bubble",
					Kind::Candle => "candlestick",
					_ => "",
				};
				let what = alone(m);
				let two = marks.iter().any(|(_, m): &(usize, &Mark)| alone(m) == what);
				marks.push((k, m));
				(two && !what.is_empty(), what)
			}
			Part::Rule(r) => {
				rules.push((k, r));
				(false, "")
			}
			Part::Shapes(s) => {
				shapes.push((k, s));
				(false, "")
			}
		};
		if again {
			return Err(Error::new(
				at.item(&format!("figure[{k}]")),
				format!("the figure has a {what} already"),
			));
		}
	}
	if marks.is_empty() && shapes.is_empty() {
		return Err(Error::new(
			at.item("figure"),
			"must have a mark: line, fill_between, area, bar, scatter, bubble, histogram, box, violin, candlestick, pie, funnel, dial, radar, parallel, hexbin or heatmap, or a shape: path, polygon, text or points",
		));
	}
	if let Some((k, what)) = marks.iter().find_map(|m| Some((m.0, bare(m.1.kind)?))) {
		let wrong = |k: usize, e: String| Err(Error::new(at.item(&format!("figure[{k}]")), e));
		if marks.len() > 1 {
			return wrong(k, format!("a {what} must be the only mark of its figure"));
		}
		let stray = |part: &Part| {
			matches!(
				part,
				Part::XAxis(_) | Part::YAxis(_) | Part::Rule(_) | Part::Shapes(_) | Part::Panel(_)
			)
		};
		if let Some(k) = at.chart.figure.iter().position(stray) {
			return wrong(k, format!("a {what} has no axes, rules, shapes or panel"));
		}
	}
	let ramped = marks.iter().find_map(|(k, m)| match m.kind {
		Kind::Hexbin { .. } => Some((*k, "hexbin", VIRIDIS.as_slice())),
		Kind::Heatmap { middle: None } => Some((*k, "heatmap", VIRIDIS.as_slice())),
		Kind::Heatmap { .. } => Some((*k, "heatmap", BLUE_WHITE_RED.as_slice())),
		Kind::Scatter { .. } | Kind::Bubble { .. } if m.value.is_some() => {
			Some((*k, "mark with a column of colors", VIRIDIS.as_slice()))
		}
		_ => None,
	});
	if let Some((k, what, _)) = ramped
		&& marks.len() > 1
	{
		return Err(Error::new(
			at.item(&format!("figure[{k}]")),
			format!("a {what} must be the only mark of its figure"),
		));
	}
	if let (Some((_, what, _)), Some((k, Legend { only: true, .. }))) = (ramped, legend) {
		return Err(Error::new(
			at.part(k, "only"),
			format!("a {what} has a key of its colors and no legend"),
		));
	}
	if let Some((
		k,
		Legend {
			hide: true,
			only: true,
		},
	)) = legend
	{
		return Err(Error::new(
			at.part(k, "only"),
			"a hidden legend cannot be all there is",
		));
	}
	Ok(Parts {
		title,
		axes: [x, y],
		marks,
		rules,
		shapes,
		palette,
		legend: legend.is_none_or(|(_, l)| !l.hide),
		only: legend.is_some_and(|(_, l)| l.only),
		markers: markers.is_some(),
		ramp: ramped.map(|(_, _, ramp)| ramp),
		order,
		focus,
		panel,
	})
}

const FIELDS: [&str; 2] = ["x", "y"];

/// Where a name was found.
pub(crate) enum Cell<'a> {
	Column(&'a str),
	/// The path of the positions of a shape.
	Shape(String),
}
/// A name of an axis, with its first row.
pub(crate) struct Name<'a> {
	pub text: &'a str,
	cell: Cell<'a>,
	row: usize,
}
impl Name<'_> {
	pub fn path(&self, at: &Paths) -> String {
		match &self.cell {
			Cell::Column(column) => at.cell(column, self.row),
			Cell::Shape(path) => format!("{path}[{}]", self.row),
		}
	}
}
/// Names in the order of their first row.
#[derive(Default)]
pub(crate) struct Names<'a> {
	pub list: Vec<Name<'a>>,
	index: HashMap<&'a str, usize>,
}
impl<'a> Names<'a> {
	fn add(&mut self, text: &'a str, cell: Cell<'a>, row: usize) -> usize {
		*self.index.entry(text).or_insert_with(|| {
			self.list.push(Name { text, cell, row });
			self.list.len() - 1
		})
	}
}

/// The periods of a calendar that bars stand on, in the order of their first
/// row.
pub(crate) struct Periods {
	every: Every,
	calendar: Calendar,
	pub list: Vec<(f64, f64)>,
	/// The index of each first moment.
	index: BTreeMap<i64, usize>,
}
impl Periods {
	/// The index of the period that a moment lies in.
	fn add(&mut self, moment: f64) -> Option<usize> {
		let ms = moment.floor() as i64;
		if let Some((_, &i)) = self.index.range(..=ms).next_back()
			&& moment < self.list[i].1
		{
			return Some(i);
		}
		let (start, end) = self.calendar.period(self.every, ms)?;
		self.list.push((start as f64, end as f64));
		self.index.insert(start, self.list.len() - 1);
		Some(self.list.len() - 1)
	}
}

/// What lies along an axis. A place on an axis of names is the index of a
/// name, and a place on the other kind is a number.
pub(crate) enum Along<'a> {
	Numbers(Domain),
	Names(Names<'a>),
}
impl Along<'_> {
	pub fn domain(&self) -> Option<Domain> {
		match self {
			Along::Numbers(domain) => Some(*domain),
			Along::Names(_) => None,
		}
	}
	/// From 0 to 1, in the direction in which names are read.
	pub fn at(&self, place: f64) -> f64 {
		match self {
			Along::Numbers(domain) => domain.at(place),
			Along::Names(names) => (place + 0.5) / names.list.len().max(1) as f64,
		}
	}
	/// From the bottom of a plot to its top.
	pub fn up(&self, place: f64) -> f64 {
		match self {
			Along::Numbers(_) => self.at(place),
			Along::Names(_) => 1.0 - self.at(place),
		}
	}
}

/// A series of the figure, with its color as the index in the list.
pub(crate) struct Series<'a> {
	pub name: &'a str,
	/// The field or the cell that names it.
	pub path: String,
	/// The kind of its first mark, for the legend.
	pub kind: Kind,
	/// Its place among the bars, boxes and violins of a category.
	slot: Option<usize>,
}

pub(crate) struct Bar {
	/// The index of a name, or that of a period.
	pub category: usize,
	pub series: usize,
	/// The baseline or the previous total, in data units.
	pub start: f64,
	pub value: f64,
	/// Whether it goes from its start to larger numbers.
	pub up: bool,
	/// The value as it is written at the bar.
	pub label: Option<String>,
	/// The value or the share of a segment, as it is written inside it.
	pub inside: Option<String>,
	/// Both ends of its error bar.
	pub error: Option<(f64, f64)>,
}
impl Bar {
	/// The end of the bar, or that of its error bar beyond it.
	pub fn end(&self) -> f64 {
		match self.error {
			Some((_, high)) if self.up => high,
			Some((low, _)) => low,
			None => self.value,
		}
	}
}
/// The candles of a mark, and the least distance between two of them.
pub(crate) struct Candles {
	pub series: usize,
	pub apart: f64,
	/// An x, and the opening, highest, lowest and closing number.
	pub rows: Vec<(f64, [f64; 4])>,
}
/// A part of a pie between two angles, which grow clockwise from the right.
pub(crate) struct Slice {
	pub series: usize,
	pub from: f64,
	pub to: f64,
	/// The value or the share, as it is written in the slice.
	pub text: Option<String>,
}
/// A stage of a funnel.
pub(crate) struct Stage {
	pub series: usize,
	/// Its number as a part of the first one.
	pub part: f64,
	pub text: Option<String>,
}
/// Rows of many columns.
pub(crate) struct Rows<'a> {
	/// Each column with its smallest and its largest number, if it has any.
	pub columns: Vec<(&'a str, Option<(f64, f64)>)>,
	/// The numbers that all columns share, if a script gives them.
	pub domain: Option<Domain>,
	/// A series, and the place of each number between the two of its column.
	pub list: Vec<(usize, Vec<f64>)>,
}
/// What a mark without axes is called.
fn bare(kind: Kind) -> Option<&'static str> {
	match kind {
		Kind::Pie { .. } => Some("pie"),
		Kind::Funnel { .. } => Some("funnel"),
		Kind::Dial { .. } => Some("dial"),
		Kind::Radar { .. } => Some("radar"),
		Kind::Parallel => Some("figure of parallel columns"),
		_ => None,
	}
}
/// A band without a gap.
pub(crate) struct Band {
	pub series: usize,
	/// A row, its x, and its lower, upper and middle number.
	pub rows: Vec<(usize, f64, [f64; 3])>,
}
impl Band {
	/// The rows with their x and one of their three numbers.
	pub fn side(&self, i: usize) -> impl Iterator<Item = (usize, Option<(f64, f64)>)> {
		self.rows.iter().map(move |r| (r.0, Some((r.1, r.2[i]))))
	}
}
/// The values that a color or a size shows.
#[derive(Clone, Copy)]
pub(crate) struct Span {
	pub low: f64,
	pub high: f64,
	/// The value with the color in the middle, if the script asks for one and
	/// it lies between the others.
	pub middle: Option<f64>,
}
impl Span {
	/// The span of a column with this name, or of nothing.
	fn new(at: &Paths, name: &str, values: impl Iterator<Item = f64>) -> Result<Self, Error> {
		let ends = values.fold(None, |ends: Option<(f64, f64)>, v| {
			Some(ends.map_or((v, v), |(low, high)| (low.min(v), high.max(v))))
		});
		let (low, high) = ends.unwrap_or((0.0, 0.0));
		if !(high - low).is_finite() {
			return Err(Error::new(
				at.item(&format!("data.{name}")),
				"the range of the values is too large",
			));
		}
		Ok(Self {
			low,
			high,
			middle: None,
		})
	}
	/// Whether the values differ, so that their colors do.
	pub fn differ(&self) -> bool {
		self.low < self.high
	}
	/// The place of a value on the ramp, from 0 to 1. Each side of the middle
	/// has half of the ramp. One value alone is at the start.
	pub fn part(&self, value: f64) -> f64 {
		if !self.differ() {
			return 0.0;
		}
		match self.middle {
			None => (value - self.low) / (self.high - self.low),
			Some(m) if value <= m => 0.5 * ((value - self.low) / (m - self.low)),
			Some(m) => 0.5 + 0.5 * ((value - m) / (self.high - m)),
		}
	}
}
/// The cells of a heatmap that have a value: a column, a row and the value.
pub(crate) struct Cells {
	pub list: Vec<(usize, usize, f64)>,
	pub span: Span,
}
/// A column of numbers that points show, and the span of those in sight.
pub(crate) struct Shown<'a> {
	values: &'a Values,
	pub span: Span,
}
impl Shown<'_> {
	/// The place of a row in the span. A point is there if its number is.
	pub fn part(&self, row: usize) -> f64 {
		number(self.values, row).map_or(0.0, |v| self.span.part(v))
	}
}
pub(crate) enum Marks<'a> {
	/// Rows in input order: a series, and a point if all its numbers are
	/// there.
	Points {
		rows: Vec<(usize, Option<(f64, f64)>)>,
		series: Vec<usize>,
		size: Option<Shown<'a>>,
		color: Option<Shown<'a>>,
		/// Both ends of the error bar of a row, for each row or for none.
		errors: Vec<Option<(f64, f64)>>,
		/// The column of the names beside the points, and its values.
		names: Option<(&'a str, &'a [Option<String>])>,
	},
	Bars(Vec<Bar>),
	Bands(Vec<Band>),
	Slices(Vec<Slice>),
	Stages(Vec<Stage>),
	/// The rings of a dial, from the outside.
	Rings(Vec<Stage>),
	Rows(Rows<'a>),
	/// The areas from below, and how many lie on each other.
	Areas(Vec<Band>, usize),
	Candles(Candles),
	/// A category, a series and the summary of its values.
	Boxes(Vec<(usize, usize, Summary)>),
	/// A category, a series and the density of its values.
	Violins(Vec<(usize, usize, Density)>),
	/// The bins, and the color of the histogram.
	Bins(Bins, usize),
	Cells(Cells),
}
pub(crate) struct Layer<'a> {
	/// The index of its part in the figure.
	pub part: usize,
	pub mark: &'a Mark,
	pub marks: Marks<'a>,
}
/// A figure that passed every check that does not depend on its layout.
pub(crate) struct Plan<'a> {
	pub layers: Vec<Layer<'a>>,
	/// In the order of the figure, as the layers are.
	pub shapes: Vec<Placed<'a>>,
	pub series: Vec<Series<'a>>,
	/// Whether each series is in the focus of the figure.
	pub focus: Vec<bool>,
	/// Whether each series has a shape of its own.
	pub markers: bool,
	/// How many series share the band of a category.
	pub slots: usize,
	/// Whether bars and boxes stand on the x axis.
	pub upright: bool,
	/// The periods where the bars stand, if they stand at moments.
	pub periods: Option<Vec<(f64, f64)>>,
	/// The period that all bars and bins share, if they have one.
	pub every: Option<Every>,
	pub x: Along<'a>,
	pub y: Along<'a>,
}
impl Plan<'_> {
	pub fn slot(&self, series: usize) -> usize {
		self.series[series].slot.expect("a series of bars")
	}
	/// Where the period of a bar lies, from 0 to 1 from the left or from the
	/// top. `None` if bars stand on names.
	pub fn period(&self, category: usize) -> Option<(f64, f64)> {
		let (start, end) = self.periods.as_ref()?[category];
		Some(if self.upright {
			(self.x.at(start), self.x.at(end))
		} else {
			(1.0 - self.y.at(end), 1.0 - self.y.at(start))
		})
	}
	/// Whether a part of the band of a bar is inside the plot.
	pub fn in_sight(&self, category: usize) -> bool {
		let period = self.period(category);
		period.is_none_or(|(from, to)| from < 1.0 && to > 0.0)
	}
	/// Whether a part of its band is outside, as the bounds of a script can
	/// have it.
	pub fn is_cut(&self, category: usize) -> bool {
		let period = self.period(category);
		period.is_some_and(|(from, to)| from < 0.0 || to > 1.0)
	}
}

pub(crate) fn scale(part: Option<(usize, &Axis)>) -> Scale {
	part.and_then(|(_, axis)| axis.scale)
		.unwrap_or(Scale::Linear)
}
/// Whether an axis has a place for a finite number.
fn allowed(scale: Scale, value: f64) -> Result<(), &'static str> {
	match scale {
		Scale::Log if value <= 0.0 => Err("must be positive on a logarithmic axis"),
		Scale::Time if !(FIRST..=LAST).contains(&value) => {
			Err("must be a moment of the years -9999 to 9999, in milliseconds since 1970")
		}
		_ => Ok(()),
	}
}
/// The range of points on an axis, with `pad` of its length on both sides.
fn range(
	scale: Scale,
	values: impl Iterator<Item = f64>,
	pad: f64,
) -> Result<Domain, &'static str> {
	match scale {
		Scale::Linear => Domain::points(values, pad),
		Scale::Log => Domain::log_points(values, pad),
		Scale::Time => Domain::moments(values, pad),
	}
}
/// Every number of a column is checked, also in a row that is not drawn.
fn numbers(at: &Paths, name: &str, values: &Values, scale: Scale) -> Result<(), Error> {
	let Values::Numbers(list) = values else {
		return Ok(());
	};
	if let Some(row) = list.iter().position(|v| v.is_some_and(|v| !v.is_finite())) {
		return Err(Error::new(at.cell(name, row), "must be a finite number"));
	}
	for (row, value) in list.iter().enumerate() {
		if let Some(Err(e)) = value.map(|v| allowed(scale, v)) {
			return Err(Error::new(at.cell(name, row), e));
		}
	}
	Ok(())
}
fn number(values: &Values, row: usize) -> Option<f64> {
	match values {
		Values::Numbers(list) => list[row],
		_ => None,
	}
}
/// A column whose numbers a field of a mark shows.
fn measured<'a>(at: &Paths<'a>, k: usize, field: &str, name: &str) -> Result<&'a Values, Error> {
	let values = at.column(k, field, name)?;
	if matches!(values, Values::Strings(_)) {
		return Err(Error::new(
			at.part(k, field),
			format!("the column {name:?} must hold numbers"),
		));
	}
	numbers(at, name, values, Scale::Linear)?;
	Ok(values)
}
/// ADR 0518 E. The columns of error bars, and the axis that they lie on.
struct Errors<'a> {
	names: [&'a str; 2],
	values: [&'a Values; 2],
	/// Whether they are the ends, and not the distance to them.
	ends: bool,
	scale: Scale,
}
impl<'a> Errors<'a> {
	fn new(at: &Paths<'a>, k: usize, reach: &'a Reach, scale: Scale) -> Result<Self, Error> {
		let (names, fields, ends) = match reach {
			Reach::By(name) => ([name.as_str(); 2], ["error"; 2], false),
			Reach::Between(low, high) => (
				[low.as_str(), high.as_str()],
				["error_low", "error_high"],
				true,
			),
		};
		let values = [
			measured(at, k, fields[0], names[0])?,
			measured(at, k, fields[1], names[1])?,
		];
		// the ends are moments, and a distance to them is not
		if ends && scale == Scale::Time {
			numbers(at, names[0], values[0], scale)?;
			numbers(at, names[1], values[1], scale)?;
		}
		Ok(Self {
			names,
			values,
			ends,
			scale,
		})
	}
	/// Both ends in a row with this value, if it has them.
	fn row(&self, at: &Paths, row: usize, value: f64) -> Result<Option<(f64, f64)>, Error> {
		let [Some(a), Some(b)] = self.values.map(|values| number(values, row)) else {
			return Ok(None);
		};
		let wrong = |side: usize, e: &str| Err(Error::new(at.cell(self.names[side], row), e));
		if !self.ends && a < 0.0 {
			return wrong(0, "must not be negative");
		}
		let (low, high) = if self.ends {
			(a, b)
		} else {
			(value - a, value + b)
		};
		if low > value {
			return wrong(
				0,
				"is above the value, where the error bar must end below it",
			);
		}
		if high < value {
			return wrong(
				1,
				"is below the value, where the error bar must end above it",
			);
		}
		if !low.is_finite() || !high.is_finite() {
			return wrong(0, "is too large");
		}
		if self.scale == Scale::Log && low <= 0.0 {
			return wrong(0, "the error bar must end above zero on a logarithmic axis");
		}
		if self.scale == Scale::Time
			&& let Some(side) = [low, high]
				.iter()
				.position(|&end| allowed(self.scale, end).is_err())
		{
			return wrong(side, "the error bar must end in the years -9999 to 9999");
		}
		Ok(Some((low, high)))
	}
}
/// The name in a row of a category or series column, which must have one.
fn name<'a>(at: &Paths, column: &str, values: &'a Values, row: usize) -> Result<&'a str, Error> {
	match values {
		Values::Strings(list) => list[row].as_deref(),
		_ => None,
	}
	.ok_or_else(|| Error::new(at.cell(column, row), "is missing"))
}

/// The options of a mark.
fn options(at: &Paths, k: usize, kind: Kind) -> Result<(), Error> {
	let check = |field: &str, ok: bool, rule: &str| {
		if ok {
			Ok(())
		} else {
			Err(Error::new(at.part(k, field), rule))
		}
	};
	let factor =
		|field: &str, f: f64| check(field, (0.25..=8.0).contains(&f), "must be from 0.25 to 8");
	let slot = |width: f64, gap: f64| {
		check(
			"bar_width",
			width > 0.0 && width <= 1.0,
			"must be more than 0 and at most 1",
		)?;
		check(
			"category_gap",
			(0.0..1.0).contains(&gap),
			"must be at least 0 and less than 1",
		)
	};
	match kind {
		Kind::Line {
			stroke_width,
			point_size,
		} => {
			factor("stroke_width", stroke_width)?;
			point_size.map_or(Ok(()), |f| factor("point_size", f))
		}
		Kind::Scatter { point_size } | Kind::Bubble { point_size } => {
			factor("point_size", point_size)
		}
		Kind::Bar {
			bar_width,
			category_gap,
			labels,
			inside,
			stacked,
			percent,
		} => {
			check(
				"inside",
				inside.is_none() || stacked,
				"requires a stacked bar",
			)?;
			let digits = inside.unwrap_or(1);
			check("inside", (1..=17).contains(&digits), "must be from 1 to 17")?;
			check("percent", !percent || stacked, "requires a stacked bar")?;
			let digits = labels.unwrap_or(1);
			check("labels", (1..=17).contains(&digits), "must be from 1 to 17")?;
			slot(bar_width, category_gap)
		}
		Kind::Waterfall {
			bar_width,
			category_gap,
			labels,
		} => {
			let digits = labels.unwrap_or(1);
			check("labels", (1..=17).contains(&digits), "must be from 1 to 17")?;
			slot(bar_width, category_gap)
		}
		Kind::Box {
			bar_width,
			category_gap,
		}
		| Kind::Violin {
			bar_width,
			category_gap,
		} => slot(bar_width, category_gap),
		Kind::Histogram { bin_width } => check(
			"bin_width",
			bin_width.is_none_or(|w| w > 0.0 && w.is_finite()),
			"must be a positive finite number",
		),
		Kind::Radar {
			bounds: Some((low, high)),
		} => Domain::bounds(low, high)
			.map(|_| ())
			.map_err(|e| Error::new(at.part(k, "bounds"), e)),
		Kind::Band
		| Kind::Area { .. }
		| Kind::Candle
		| Kind::Radar { bounds: None }
		| Kind::Parallel => Ok(()),
		Kind::Pie { inside, percent }
		| Kind::Funnel { inside, percent }
		| Kind::Dial { inside, percent } => {
			let digits = inside.unwrap_or(1);
			check("inside", (1..=17).contains(&digits), "must be from 1 to 17")?;
			check(
				"percent",
				!percent || inside.is_some(),
				"requires the number of digits inside",
			)
		}
		Kind::Hexbin { radius } => check(
			"radius",
			(1.0..=10_000.0).contains(&radius),
			"must be from 1 to 10000",
		),
		Kind::Heatmap { middle } => check(
			"diverging_at",
			!matches!(middle, Some(Middle::At(v)) if !v.is_finite()),
			"must be a finite number",
		),
	}
}

#[derive(Clone, Copy, PartialEq)]
enum Holds {
	Numbers,
	Names,
}
fn is_barlike(kind: Kind) -> bool {
	matches!(
		kind,
		Kind::Bar { .. } | Kind::Waterfall { .. } | Kind::Box { .. } | Kind::Violin { .. }
	)
}
/// A mark with its columns. A histogram has none on y.
struct Source<'a> {
	k: usize,
	mark: &'a Mark,
	columns: [Option<&'a Values>; 2],
	/// The period of its bars or bins.
	every: Option<Every>,
}
impl<'a> Source<'a> {
	fn new(at: &Paths<'a>, k: usize, mark: &'a Mark) -> Result<Self, Error> {
		options(at, k, mark.kind)?;
		let wrong = |e: String| Error::new(at.part(k, "every"), e);
		if mark.every.is_some() && !matches!(mark.kind, Kind::Bar { .. } | Kind::Histogram { .. }) {
			return Err(wrong("only a bar and a histogram have it".into()));
		}
		let every = mark.every.as_deref().map(Every::period);
		let every = every.transpose().map_err(wrong)?;
		if matches!(mark.kind, Kind::Radar { .. } | Kind::Parallel) {
			return Ok(Self {
				k,
				mark,
				columns: [None, None],
				every,
			});
		}
		let x = at.column(k, "x", &mark.x)?;
		let y = match mark.kind {
			Kind::Histogram { .. } => None,
			Kind::Band => Some(at.column(k, "upper", &mark.y)?),
			Kind::Candle => Some(at.column(k, "high", &mark.y)?),
			_ => Some(at.column(k, "y", &mark.y)?),
		};
		Ok(Self {
			k,
			mark,
			columns: [Some(x), y],
			every,
		})
	}
	/// Whether its bars stand at moments, and not on names.
	fn at_moments(&self) -> bool {
		matches!(self.mark.kind, Kind::Bar { .. }) && self.every.is_some()
	}
	/// The axis where its bars stand at moments, or the bins lie.
	fn time_axis(&self, at: &Paths, times: [bool; 2]) -> Result<Option<usize>, Error> {
		let wrong = |field: &str, e: &str| Err(Error::new(at.part(self.k, field), e));
		match (self.mark.kind, self.every) {
			(Kind::Histogram { bin_width }, every) => match (times[0], every, bin_width) {
				(false, Some(_), _) => wrong("every", "needs an axis of moments on x"),
				(true, _, Some(_)) => wrong(
					"bin_width",
					"an axis of moments has every, such as \"1 month\"",
				),
				_ => Ok(times[0].then_some(0)),
			},
			(Kind::Bar { .. }, Some(_)) => match times {
				[true, true] => wrong(
					"every",
					"needs one axis of moments and one of numbers, and not two of moments",
				),
				[false, false] => wrong("every", "needs an axis of moments"),
				[x, _] => Ok(Some(usize::from(!x))),
			},
			_ => Ok(None),
		}
	}
	fn name(&self, axis: usize) -> &'a str {
		[&self.mark.x, &self.mark.y][axis]
	}
	/// The field with the column of an axis.
	fn field(&self, axis: usize) -> &'static str {
		match self.mark.kind {
			Kind::Band => ["x", "upper"][axis],
			Kind::Candle => ["x", "high"][axis],
			_ => FIELDS[axis],
		}
	}
	/// What the two columns put on the axes, where they decide it.
	fn wants(&self, at: &Paths, times: [bool; 2]) -> Result<[Option<Holds>; 2], Error> {
		let held = self.columns.map(|values| match values {
			Some(Values::Strings(_)) => Some(Holds::Names),
			Some(Values::Numbers(_)) => Some(Holds::Numbers),
			_ => None,
		});
		let must_be_names = |axis: usize| {
			if held[axis] == Some(Holds::Numbers) {
				return Err(Error::new(
					at.part(self.k, self.field(axis)),
					format!("the column {:?} must hold strings", self.name(axis)),
				));
			}
			Ok(Some(Holds::Names))
		};
		let must_be_numbers = |axis: usize| {
			if held[axis] == Some(Holds::Names) {
				return Err(Error::new(
					at.part(self.k, self.field(axis)),
					format!("the column {:?} must hold numbers", self.name(axis)),
				));
			}
			Ok(Some(Holds::Numbers))
		};
		match self.mark.kind {
			Kind::Line { .. } | Kind::Band | Kind::Area { .. } | Kind::Candle => {
				Ok([held[0], must_be_numbers(1)?])
			}
			Kind::Scatter { .. } | Kind::Bubble { .. } | Kind::Radar { .. } | Kind::Parallel => {
				Ok(held)
			}
			Kind::Hexbin { .. } => Ok([must_be_numbers(0)?, must_be_numbers(1)?]),
			Kind::Heatmap { .. } => Ok([must_be_names(0)?, must_be_names(1)?]),
			Kind::Pie { .. } | Kind::Funnel { .. } | Kind::Dial { .. } => {
				Ok([must_be_names(0)?, must_be_numbers(1)?])
			}
			Kind::Histogram { .. } => Ok([must_be_numbers(0)?, Some(Holds::Numbers)]),
			Kind::Bar { .. } if self.every.is_some() => {
				Ok([must_be_numbers(0)?, must_be_numbers(1)?])
			}
			Kind::Bar { .. } | Kind::Waterfall { .. } | Kind::Box { .. } | Kind::Violin { .. } => {
				match held {
					[Some(Holds::Numbers), Some(Holds::Numbers)]
						if matches!(self.mark.kind, Kind::Bar { .. }) && times[0] != times[1] =>
					{
						Err(Error::new(
							at.part(self.k, "every"),
							"is missing: a bar at a moment covers a period, such as \"1 month\"",
						))
					}
					[Some(a), Some(b)] if a == b => Err(self.needs_both(at)),
					[Some(Holds::Numbers), _] | [_, Some(Holds::Names)] => {
						Ok([Some(Holds::Numbers), Some(Holds::Names)])
					}
					[None, None] => Ok(held),
					_ => Ok([Some(Holds::Names), Some(Holds::Numbers)]),
				}
			}
		}
	}
	fn needs_both(&self, at: &Paths) -> Error {
		Error::new(
			at.part(self.k, "x"),
			"needs a column of strings on one axis and a column of numbers on the other",
		)
	}
}
/// What each axis holds for all marks together.
fn axes_hold(
	at: &Paths,
	sources: &[Source],
	shapes: &[(usize, &Shapes)],
	times: [bool; 2],
) -> Result<[Holds; 2], Error> {
	let mut found: [Option<Holds>; 2] = [None; 2];
	for source in sources {
		for (axis, want) in source.wants(at, times)?.into_iter().enumerate() {
			if let (Some(a), Some(b)) = (found[axis], want)
				&& a != b
			{
				let held = if a == Holds::Names {
					"names"
				} else {
					"numbers"
				};
				return Err(Error::new(
					at.part(source.k, source.field(axis)),
					format!("this axis holds {held} for the marks before it"),
				));
			}
			found[axis] = found[axis].or(want);
		}
	}
	// the first position of a shape decides where no mark does
	for (axis, found) in found.iter_mut().enumerate() {
		let places = shapes.iter().flat_map(|(_, s)| [&s.x, &s.y][axis]);
		let mut held = places.flatten().filter_map(|place| match place {
			Place::Number(_) => Some(Holds::Numbers),
			Place::Name(..) => Some(Holds::Names),
			Place::Part(_) => None,
		});
		*found = found.or_else(|| held.next());
	}
	// columns without values fit any axis, and bars without values stand
	let mut bars = sources.iter().filter(|s| is_barlike(s.mark.kind));
	let bars = bars.find(|s| !s.at_moments());
	let opposite = |held| match held {
		Some(Holds::Names) => Holds::Numbers,
		_ => Holds::Names,
	};
	let x = found[0].unwrap_or(match bars {
		Some(_) => opposite(found[1]),
		None => Holds::Numbers,
	});
	let y = found[1].unwrap_or(match bars {
		Some(_) => opposite(Some(x)),
		None => Holds::Numbers,
	});
	match bars {
		Some(bars) if x == y => Err(bars.needs_both(at)),
		_ => Ok([x, y]),
	}
}

/// The series of all marks.
#[derive(Default)]
struct SeriesList<'a> {
	list: Vec<Series<'a>>,
	/// Whether a mark has used each of them.
	used: Vec<bool>,
	/// How many of them have a slot.
	slots: usize,
	/// Whether they share one slot, since each name has one series only.
	one_slot: bool,
	/// Whether a script gave the names, so that no other can join.
	closed: bool,
}
impl<'a> SeriesList<'a> {
	/// The series in the order of a script, or none.
	fn new(at: &Paths, parts: &Parts<'a>) -> Result<Self, Error> {
		let mut series = Self::default();
		let Some((k, names)) = parts.order else {
			return Ok(series);
		};
		let Some((_, Mark { kind, .. })) = parts.marks.first() else {
			return Ok(series);
		};
		let kind = *kind;
		for (i, name) in names.iter().enumerate() {
			let path = || at.part(k, &format!("names[{i}]"));
			if series.list.iter().any(|s| s.name == name) {
				return Err(Error::new(path(), "is there twice"));
			}
			series.add(name, kind, path, || at.part(k, "names"))?;
		}
		series.used.fill(false);
		series.closed = true;
		Ok(series)
	}
	fn add(
		&mut self,
		name: &'a str,
		kind: Kind,
		path: impl Fn() -> String,
		limit: impl Fn() -> String,
	) -> Result<usize, Error> {
		// a short list, and most rows repeat a recent name
		if let Some(s) = self.list.iter().position(|s| s.name == name) {
			if !self.used[s] {
				self.used[s] = true;
				self.list[s].kind = kind;
			}
			return Ok(s);
		}
		if self.closed {
			return Err(Error::new(path(), "is not in the series order"));
		}
		if self.list.len() == MAX_SERIES {
			return Err(Error::new(
				limit(),
				format!("the figure has more than {MAX_SERIES} series"),
			));
		}
		self.list.push(Series {
			name,
			path: path(),
			kind,
			slot: None,
		});
		self.used.push(true);
		Ok(self.list.len() - 1)
	}
	/// A series of bars has a slot even where it has no values.
	fn give_slot(&mut self, series: usize, stacked: bool) {
		if self.list[series].slot.is_none() {
			self.list[series].slot = Some(if stacked || self.one_slot {
				0
			} else {
				self.slots
			});
			self.slots += 1;
		}
	}
	/// Put the slots in the order of a script. A name that no mark uses keeps
	/// its slot, and one that only lines or points use has none.
	fn order_slots(&mut self) {
		if !self.closed {
			return;
		}
		self.slots = 0;
		for (series, used) in self.list.iter_mut().zip(&self.used) {
			if series.slot.is_some() || !used {
				series.slot = Some(self.slots);
				self.slots += 1;
			}
		}
	}
}

/// The bounds of an axis, if a script sets them.
fn bounds(at: &Paths, part: Option<(usize, &Axis)>, zero: bool) -> Result<Option<Domain>, Error> {
	let Some((k, axis)) = part else {
		return Ok(None);
	};
	let wrong = |e: &str| Error::new(at.part(k, "bounds"), e);
	let scale = scale(part);
	let Some((low, high)) = axis.bounds else {
		if zero && scale == Scale::Log {
			return Err(wrong(
				"is missing: bars on a logarithmic axis start at its low bound",
			));
		}
		return Ok(None);
	};
	if scale == Scale::Log {
		return Domain::log_bounds(low, high).map(Some).map_err(wrong);
	}
	if scale == Scale::Time {
		for value in [low, high] {
			if value.is_finite() {
				allowed(scale, value).map_err(wrong)?;
			}
		}
	}
	let domain = Domain::bounds(low, high).map_err(wrong)?;
	if zero && !(low..=high).contains(&0.0) {
		return Err(wrong("must include 0, where the bars start"));
	}
	Ok(Some(domain))
}
/// An axis of names has no scale, bounds or steps.
fn no_numbers(at: &Paths, part: Option<(usize, &Axis)>) -> Result<(), Error> {
	let Some((k, axis)) = part else {
		return Ok(());
	};
	let field = match (axis.scale, axis.bounds, axis.tick_step) {
		(Some(Scale::Time), _, _) => {
			return Err(Error::new(
				at.part(k, "scale"),
				"this axis has names and no moments; time::parse gives the moment of a text",
			));
		}
		(Some(_), _, _) => "scale",
		(_, Some(_), _) => "bounds",
		(_, _, Some(_)) => "tick_step",
		_ => return Ok(()),
	};
	Err(Error::new(
		at.part(k, field),
		"this axis has categories and no numbers",
	))
}
/// The step that a script sets for an axis of numbers.
pub(crate) fn step(at: &Paths, part: Option<(usize, &Axis)>) -> Result<Option<Step>, Error> {
	let Some((k, axis)) = part else {
		return Ok(None);
	};
	match axis.tick_step {
		Some(_) if scale(part) == Scale::Log => Err(Error::new(
			at.part(k, "tick_step"),
			"a logarithmic axis chooses its own ticks",
		)),
		Some(_) if scale(part) == Scale::Time => Err(Error::new(
			at.part(k, "tick_step"),
			"an axis of moments has tick_every, such as \"3 months\"",
		)),
		Some(step) if step.is_finite() && step > 0.0 => Ok(Some(Step::exact(step))),
		Some(_) => Err(Error::new(
			at.part(k, "tick_step"),
			"must be a positive finite number",
		)),
		None => Ok(None),
	}
}

/// The calendar of an axis of moments, and the step that a script sets for it.
pub(crate) fn calendar(
	at: &Paths,
	part: Option<(usize, &Axis)>,
) -> Result<Option<(Calendar, Option<Every>)>, Error> {
	let Some((k, axis)) = part else {
		return Ok(None);
	};
	if scale(part) != Scale::Time {
		for (field, there) in [
			("zone", axis.zone.is_some()),
			("tick_every", axis.tick_every.is_some()),
		] {
			if there {
				return Err(Error::new(at.part(k, field), "needs an axis of moments"));
			}
		}
		return Ok(None);
	}
	let every = axis.tick_every.as_deref().map(Every::parse).transpose();
	let every = every.map_err(|e| Error::new(at.part(k, "tick_every"), e))?;
	let zone = axis.zone.clone().unwrap_or(TimeZone::UTC);
	Ok(Some((Calendar::new(zone), every)))
}

/// An axis while the marks are read.
pub(super) struct Building<'a> {
	names: Option<Names<'a>>,
	scale: Scale,
	bounds: Option<Domain>,
	/// The automatic range so far. It is not computed if there are bounds.
	range: Option<Domain>,
	/// The periods of bars that stand at moments of this axis.
	periods: Option<Periods>,
}
impl<'a> Building<'a> {
	/// Whether bars stand on this axis.
	fn stands(&self) -> bool {
		self.names.is_some() || self.periods.is_some()
	}
	/// How many names or periods bars stand on.
	fn bands(&self) -> usize {
		let periods = self.periods.as_ref().map(|p| p.list.len());
		periods.or(self.count()).unwrap_or(0)
	}
	/// The index of the name or of the period where the bar of a row stands.
	fn band(
		&mut self,
		at: &Paths,
		column: &'a str,
		values: &'a Values,
		row: usize,
	) -> Result<usize, Error> {
		if let Some(periods) = &mut self.periods {
			let wrong = |e: &str| Error::new(at.cell(column, row), e);
			let moment = number(values, row).ok_or_else(|| wrong("is missing"))?;
			return periods.add(moment).ok_or_else(|| wrong(NO_PERIOD));
		}
		let place = self.place(at, column, values, row)?;
		Ok(place.expect("a name has a place") as usize)
	}
	/// The place of a row: the index of its name, or its number.
	fn place(
		&mut self,
		at: &Paths,
		column: &'a str,
		values: &'a Values,
		row: usize,
	) -> Result<Option<f64>, Error> {
		Ok(match &mut self.names {
			Some(names) => {
				let text = name(at, column, values, row)?;
				Some(names.add(text, Cell::Column(column), row) as f64)
			}
			None => number(values, row),
		})
	}
	fn cover(&mut self, domain: Domain) {
		self.range = Some(match self.range {
			None => domain,
			Some(range) => Domain {
				low: range.low.min(domain.low),
				high: range.high.max(domain.high),
				..range
			},
		});
	}
	/// Cover the values of a mark, with `pad` of their span at both ends.
	fn points(
		&mut self,
		values: impl Iterator<Item = f64>,
		pad: f64,
		path: impl Fn() -> String,
	) -> Result<(), Error> {
		let mut values = values.peekable();
		if self.names.is_some() || self.bounds.is_some() || values.peek().is_none() {
			return Ok(());
		}
		let domain = range(self.scale, values, pad);
		self.cover(domain.map_err(|e| Error::new(path(), e))?);
		Ok(())
	}
	fn bars(
		&mut self,
		values: impl Iterator<Item = f64>,
		path: impl Fn() -> String,
	) -> Result<(), Error> {
		if self.bounds.is_none() {
			self.cover(Domain::bars(values).map_err(|e| Error::new(path(), e))?);
		}
		Ok(())
	}
	/// Grow to hold a rule, with some room beyond it.
	fn hold(&mut self, value: f64) -> Result<(), &'static str> {
		let (low, high) = self.range.map_or((value, value), |r| (r.low, r.high));
		if self.range.is_some() && (low..=high).contains(&value) {
			return Ok(());
		}
		let both = [low.min(value), high.max(value)].into_iter();
		let grown = range(self.scale, both, 0.05)?;
		// the end that already held its marks stays where it is
		self.range = Some(match self.range {
			None => grown,
			Some(range) if value > range.high => Domain {
				high: grown.high,
				..range
			},
			Some(range) => Domain {
				low: grown.low,
				..range
			},
		});
		Ok(())
	}
	/// How many names an axis of names has so far.
	pub(super) fn count(&self) -> Option<usize> {
		self.names.as_ref().map(|n| n.list.len())
	}
	/// The index of a name that a shape gives. It must be there already if the
	/// names are `known`.
	pub(super) fn name(
		&mut self,
		name: &'a str,
		path: String,
		row: usize,
		known: bool,
	) -> Result<usize, String> {
		let Some(names) = &mut self.names else {
			return Err("this axis has numbers and no names".into());
		};
		if name.is_empty() {
			return Err("must not be empty".into());
		}
		if known && !names.index.contains_key(name) {
			return Err(format!("{name:?} is no name of this axis"));
		}
		Ok(names.add(name, Cell::Shape(path), row))
	}
	/// Whether a shape can lie at this number.
	pub(super) fn takes(&self, value: f64) -> Result<(), &'static str> {
		if self.names.is_some() {
			return Err("this axis has names and no numbers");
		}
		if !value.is_finite() {
			return Err("must be a finite number");
		}
		allowed(self.scale, value)
	}
	/// Grow to hold the positions of shapes.
	pub(super) fn widen(&mut self, low: f64, high: f64) -> Result<(), &'static str> {
		if self.bounds.is_some() {
			return Ok(());
		}
		if self.range.is_some() {
			self.hold(low)?;
			return self.hold(high);
		}
		let both = [low, high].into_iter();
		self.cover(range(self.scale, both, 0.05)?);
		Ok(())
	}
	fn finish(self, at: &Paths) -> Result<Along<'a>, Error> {
		if let Some(names) = self.names {
			return Ok(Along::Names(names));
		}
		let empty = match self.scale {
			Scale::Linear => Domain::UNIT,
			Scale::Log => Domain::LOG,
			Scale::Time => Domain::DAY,
		};
		let domain = self.bounds.or(self.range).unwrap_or(empty);
		if domain.span().is_finite() {
			Ok(Along::Numbers(domain))
		} else {
			Err(Error::new(
				at.item("figure"),
				"the range of the marks together is too large",
			))
		}
	}
}

/// More names than this cannot be read, and each is compared with the others.
const MAX_NAMED: usize = 500;

/// The vertices of an error bar: a line and a cap at each end.
const ERROR_POINTS: usize = 6;

pub(super) fn places(budget: &mut Budget, n: usize, at: &Paths) -> Result<(), Error> {
	let limit = format!("{MAX_SLOTS} places for categories");
	charge(&mut budget.slots, n, &at.item("data"), limit)
}

pub(crate) fn plan<'a>(
	at: &Paths<'a>,
	parts: &Parts<'a>,
	budget: &mut Budget,
) -> Result<Plan<'a>, Error> {
	let rows = at.chart.data.first().map_or(0, |c| c.values.len());
	for (i, column) in at.chart.data.iter().enumerate() {
		let path = || at.item(&format!("data.{}", column.name));
		if column.values.len() != rows {
			return Err(Error::new(
				path(),
				format!(
					"has {} rows, but {} has {rows}",
					column.values.len(),
					at.chart.data[0].name
				),
			));
		}
		if at.chart.data[..i].iter().any(|c| c.name == column.name) {
			return Err(Error::new(path(), "is there twice"));
		}
	}
	let mut sources = Vec::with_capacity(parts.marks.len());
	let mut stacked = false;
	let mut has_slots = false;
	for (k, mark) in &parts.marks {
		if is_barlike(mark.kind) {
			let waterfall = matches!(mark.kind, Kind::Waterfall { .. });
			stacked |= waterfall || matches!(mark.kind, Kind::Bar { stacked: true, .. });
			if has_slots && stacked {
				return Err(Error::new(
					at.item(&format!("figure[{k}]")),
					"a stack or a waterfall cannot share slots with another bar, box or violin",
				));
			}
			if stacked && !waterfall && mark.series.is_none() {
				return Err(Error::new(
					at.part(*k, "series"),
					"a stacked bar requires a series",
				));
			}
			has_slots = true;
		}
		sources.push(Source::new(at, *k, mark)?);
	}
	let times = parts.axes.map(|part| scale(part) == Scale::Time);
	let holds = axes_hold(at, &sources, &parts.shapes, times)?;
	// where the bars stand that stand at moments, and for how long. All bars
	// of the figure stand there, since `axes_hold` refuses them together with
	// bars and boxes on names
	let mut stand: Option<(usize, Every)> = None;
	for source in &sources {
		let axis = source.time_axis(at, times)?;
		let Some((axis, every)) = axis.zip(source.every).filter(|_| source.at_moments()) else {
			continue;
		};
		if stand.is_some_and(|(_, other)| other != every) {
			return Err(Error::new(
				at.part(source.k, "every"),
				"the bars before it have another period",
			));
		}
		stand = Some((axis, every));
	}
	let stands = |axis: usize| stand.is_some_and(|(stand, _)| stand == axis);
	// bars start at zero, so an axis that carries their length holds it,
	// unless a column says where they start
	let zero = |axis: usize| {
		holds[axis] == Holds::Numbers
			&& sources.iter().any(|s| match s.mark.kind {
				Kind::Bar { .. } => s.mark.from.is_none() && !stands(axis),
				Kind::Waterfall { .. } => true,
				Kind::Histogram { .. } | Kind::Area { .. } => axis == 1,
				_ => false,
			})
	};
	// these count or start at zero, which is no useful moment
	for (axis, part) in parts.axes.iter().enumerate() {
		let Some((k, _)) = part.filter(|_| scale(*part) == Scale::Time) else {
			continue;
		};
		let wrong = |e: &str| Err(Error::new(at.part(k, "scale"), e));
		if zero(axis) {
			return wrong(
				"a bar without from, a histogram, a waterfall or an area starts at zero, and not at a moment",
			);
		}
		let labeled = sources.iter().find(|s| {
			holds[axis] == Holds::Numbers
				&& !stands(axis)
				&& matches!(
					s.mark.kind,
					Kind::Bar {
						labels: Some(_),
						..
					}
				)
		});
		if let Some(source) = labeled {
			return Err(Error::new(
				at.part(source.k, "labels"),
				"the bars end at moments and not at numbers",
			));
		}
	}
	let has_area = sources
		.iter()
		.any(|s| matches!(s.mark.kind, Kind::Area { .. }));
	let mut axes = Vec::with_capacity(2);
	for axis in 0..2 {
		let part = parts.axes[axis];
		let numbers = holds[axis] == Holds::Numbers;
		if !numbers {
			no_numbers(at, part)?;
		} else if (stacked || (axis == 1 && has_area))
			&& let Some((
				k,
				Axis {
					scale: Some(Scale::Log),
					..
				},
			)) = part
		{
			return Err(Error::new(
				at.part(k, "scale"),
				"a stack, an area or a waterfall starts at zero and needs a linear axis",
			));
		}
		axes.push(Building {
			names: (!numbers).then(Names::default),
			scale: scale(part),
			bounds: if numbers {
				bounds(at, part, zero(axis))?
			} else {
				None
			},
			range: None,
			periods: match stand.filter(|_| stands(axis)) {
				Some((_, every)) => calendar(at, part)?.map(|(calendar, _)| Periods {
					every,
					calendar,
					list: Vec::new(),
					index: BTreeMap::new(),
				}),
				None => None,
			},
		});
	}
	// the densities of all violins are compared, so they have one unit
	let violins = sources
		.iter()
		.filter(|s| matches!(s.mark.kind, Kind::Violin { .. }));
	let unit = violins
		.flat_map(|s| s.columns)
		.filter_map(|values| match values {
			Some(Values::Numbers(list)) => Some(list.iter().flatten()),
			_ => None,
		})
		.flatten()
		.fold(0.0, |unit: f64, v| unit.max(v.abs()));
	let mut series = SeriesList::new(at, parts)?;
	// a series column that is the column of the names only gives the colors
	let mut barlike = sources.iter().filter(|s| is_barlike(s.mark.kind));
	if let (Some(bars), None) = (barlike.next(), barlike.next()) {
		let names = usize::from(holds[0] != Holds::Names);
		series.one_slot = bars.mark.series.as_deref() == Some(bars.name(names));
	}
	let mut taken = HashMap::new();
	let mut layers = Vec::with_capacity(sources.len());
	let mut periods: Vec<Every> = stand.iter().map(|s| s.1).collect();
	for source in &sources {
		let marks = read(
			at,
			parts,
			source,
			rows,
			unit,
			&mut axes,
			&mut series,
			&mut taken,
			&mut periods,
			budget,
		)?;
		layers.push(Layer {
			part: source.k,
			mark: source.mark,
			marks,
		});
	}
	if has_slots && !stacked && !series.one_slot {
		let before = series.slots;
		series.order_slots();
		let names: usize = axes.iter().map(Building::bands).sum();
		places(budget, names * series.slots.saturating_sub(before), at)?;
	}
	let shapes = place(at, &parts.shapes, &mut axes, budget)?;
	for (k, rule) in &parts.rules {
		let axis = &mut axes[usize::from(!rule.on_x)];
		let wrong = |e: &str| Err(Error::new(at.part(*k, "value"), e));
		if axis.names.is_some() {
			return wrong("this axis has categories and no numbers");
		}
		if !rule.value.is_finite() {
			return wrong("must be a finite number");
		}
		if let Err(e) = allowed(axis.scale, rule.value) {
			return wrong(e);
		}
		match axis.bounds {
			Some(d) if !(d.low..=d.high).contains(&rule.value) => {
				return wrong("is outside the bounds of its axis");
			}
			Some(_) => {}
			None => axis
				.hold(rule.value)
				.map_err(|e| Error::new(at.part(*k, "value"), e))?,
		}
	}
	let [x, y] = <[Building; 2]>::try_from(axes).unwrap_or_else(|_| unreachable!("two axes"));
	let upright = x.stands();
	let [on_x, on_y] = [&x, &y].map(|axis| axis.periods.as_ref().map(|p| p.list.clone()));
	let every = periods.first().copied();
	let mut focus = vec![false; series.list.len()];
	if let Some((k, names)) = parts.focus {
		for (i, name) in names.iter().enumerate() {
			let found = series.list.iter().position(|s| s.name == name);
			focus[found.ok_or_else(|| {
				Error::new(
					at.part(k, &format!("names[{i}]")),
					"the figure has no such series",
				)
			})?] = true;
		}
	}
	Ok(Plan {
		focus,
		markers: parts.markers,
		layers,
		shapes,
		slots: if stacked || series.one_slot {
			1
		} else {
			series.slots.max(1)
		},
		series: series.list,
		upright,
		periods: on_x.or(on_y),
		every: every.filter(|every| periods.iter().all(|p| p == every)),
		x: x.finish(at)?,
		y: y.finish(at)?,
	})
}

/// Read the rows of a mark.
#[allow(clippy::too_many_arguments)]
fn read<'a>(
	at: &Paths<'a>,
	parts: &Parts,
	source: &Source<'a>,
	rows: usize,
	unit: f64,
	axes: &mut [Building<'a>],
	series: &mut SeriesList<'a>,
	// the part and the row of the first bar of a category and a series
	taken: &mut HashMap<(usize, usize), (usize, usize)>,
	// the periods of the bars and bins so far
	periods: &mut Vec<Every>,
	budget: &mut Budget,
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	let simple = matches!(
		mark.kind,
		Kind::Line { .. } | Kind::Scatter { .. } | Kind::Bar { stacked: false, .. }
	);
	if mark.error.is_some() && !simple {
		return Err(Error::new(
			at.part(k, "error"),
			"only a line, a scatter and a bar without a stack have error bars",
		));
	}
	if mark.from.is_some() && !matches!(mark.kind, Kind::Bar { stacked: false, .. }) {
		return Err(Error::new(
			at.part(k, "from"),
			"only a bar without a stack can start at a number of its own",
		));
	}
	let dots = matches!(mark.kind, Kind::Scatter { .. } | Kind::Bubble { .. });
	let is_band = matches!(mark.kind, Kind::Band);
	let is_candle = matches!(mark.kind, Kind::Candle);
	let bubble = matches!(mark.kind, Kind::Bubble { .. });
	let cells = matches!(mark.kind, Kind::Heatmap { .. });
	let points = "only a scatter and a bubble have it";
	let area = "only fill_between has it";
	for (field, stray, message) in [
		("names", mark.names.is_some() && !dots, points),
		("trend", mark.trend && !dots, points),
		(
			"lower",
			mark.lower.is_some() && !is_band && !is_candle,
			"only fill_between and candlestick have it",
		),
		(
			"body",
			mark.body.is_some() && !is_candle,
			"only candlestick has it",
		),
		("middle", mark.middle.is_some() && !is_band, area),
		(
			"columns",
			!mark.columns.is_empty() && !matches!(mark.kind, Kind::Radar { .. } | Kind::Parallel),
			"only a radar and parallel columns have it",
		),
		(
			"maximum",
			mark.maximum.is_some() && !matches!(mark.kind, Kind::Dial { .. }),
			"only a dial has it",
		),
		(
			"size",
			mark.size.is_some() && !bubble,
			"only a bubble has it",
		),
		(
			"value",
			mark.value.is_some() && !dots && !cells,
			"only a scatter, a bubble and a heatmap have it",
		),
	] {
		if stray {
			return Err(Error::new(at.part(k, field), message));
		}
	}
	// a waterfall leaves here: a field that it must refuse is checked above
	if let Kind::Waterfall { labels, .. } = mark.kind {
		return waterfall(at, source, labels, rows, axes, series, budget);
	}
	if is_candle {
		if mark.series.is_some() {
			return Err(Error::new(
				at.part(k, "series"),
				"a candlestick has one series",
			));
		}
		if let Some((k, _)) = parts.axes[0].filter(|_| axes[0].scale == Scale::Log) {
			return Err(Error::new(
				at.part(k, "scale"),
				"the candles need a linear axis on x",
			));
		}
	}
	if !mark.totals.is_empty() {
		return Err(Error::new(
			at.part(k, "totals"),
			"only a waterfall has totals",
		));
	}
	let histogram = matches!(mark.kind, Kind::Histogram { .. });
	if histogram && mark.series.is_some() {
		return Err(Error::new(
			at.part(k, "series"),
			"a histogram has one series",
		));
	}
	if let Kind::Heatmap { middle } = mark.kind {
		return heatmap(at, source, middle, rows, axes, series, taken, budget);
	}
	if matches!(mark.kind, Kind::Hexbin { .. }) {
		if mark.series.is_some() {
			return Err(Error::new(
				at.part(k, "series"),
				"a hexbin counts all points together",
			));
		}
		for (axis, part) in axes.iter().zip(parts.axes) {
			if let Some((k, _)) = part.filter(|_| axis.scale == Scale::Log) {
				return Err(Error::new(
					at.part(k, "scale"),
					"the hexagons of a hexbin need a linear axis",
				));
			}
		}
	}
	let group = match &mark.series {
		None => None,
		Some(column) => {
			let values = at.column(k, "series", column)?;
			if matches!(values, Values::Numbers(_)) {
				return Err(Error::new(
					at.part(k, "series"),
					format!("the column {column:?} must hold strings"),
				));
			}
			Some((column.as_str(), values))
		}
	};
	for (axis, values) in source.columns.iter().enumerate() {
		if let Some(values) = values {
			numbers(at, source.name(axis), values, axes[axis].scale)?;
		}
	}
	spend(&mut budget.shapes, rows, at)?;
	// a mark without a series field is a series by itself
	let field = if histogram || axes[1].stands() {
		"x"
	} else {
		"y"
	};
	let own = match (&mark.middle, &mark.body, field) {
		(_, _, "x") => &mark.x,
		(Some(middle), ..) => middle,
		(_, Some((_, close)), _) => close,
		_ => &mark.y,
	};
	let alone = parts.marks.len() == 1;
	let series_of = |series: &mut SeriesList<'a>, row: usize| -> Result<usize, Error> {
		match group {
			Some((column, values)) => series.add(
				name(at, column, values, row)?,
				mark.kind,
				|| at.cell(column, row),
				|| at.part(k, "series"),
			),
			None => {
				let name = if alone { "" } else { own.as_str() };
				series.add(name, mark.kind, || at.part(k, field), || at.part(k, field))
			}
		}
	};
	let data = |column: &str| at.item(&format!("data.{column}"));

	if let Kind::Histogram { bin_width } = mark.kind {
		if let Some((k, _)) = parts.axes[0]
			&& axes[0].scale == Scale::Log
		{
			return Err(Error::new(
				at.part(k, "scale"),
				"the bins of a histogram need a linear axis",
			));
		}
		let column = source.columns[0].expect("a column on x");
		let values = (0..rows).filter_map(|row| number(column, row)).collect();
		let path = || match (bin_width, &mark.every) {
			(Some(_), _) => at.part(k, "bin_width"),
			(_, Some(_)) => at.part(k, "every"),
			_ => data(&mark.x),
		};
		let time = calendar(at, parts.axes[0])?;
		let bins = if let Some((calendar, _)) = time {
			let bins = Bins::moments(values, &calendar, source.every);
			bins.map(|(bins, every)| {
				periods.push(every);
				bins
			})
		} else {
			Bins::new(values, bin_width)
		};
		let bins = bins.map_err(|e| Error::new(path(), e))?;
		spend(&mut budget.shapes, bins.counts.len(), at)?;
		if axes[0].bounds.is_none() {
			let (low, high) = (bins.edges[0], bins.edges[bins.edges.len() - 1]);
			// moments are whole numbers, and none are too close to each other
			let whole = match axes[0].scale {
				Scale::Time => Ok(Domain::linear(low, high)),
				_ => Domain::bounds(low, high),
			};
			axes[0].cover(whole.map_err(|e| Error::new(path(), e))?);
		}
		let counts = bins.counts.iter().map(|n| *n as f64);
		axes[1].bars(counts, || data(&mark.x))?;
		return Ok(Marks::Bins(bins, series_of(series, 0)?));
	}

	if matches!(mark.kind, Kind::Radar { .. } | Kind::Parallel) {
		return wide(at, source, rows, budget, |row| series_of(series, row));
	}
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	if matches!(mark.kind, Kind::Band) {
		// with the one above, a vertex on both sides and one of the middle
		spend(&mut budget.shapes, 2 * rows, at)?;
		return band(at, source, rows, axes, budget, |row| series_of(series, row));
	}
	if let (
		Some(what),
		Kind::Pie { inside, percent }
		| Kind::Funnel { inside, percent }
		| Kind::Dial { inside, percent },
	) = (bare(mark.kind), mark.kind)
	{
		if mark.series.is_some() {
			return Err(Error::new(
				at.part(k, "series"),
				format!("the names of a {what} are its series"),
			));
		}
		let parts = shares(at, source, what, rows, series)?;
		return match mark.kind {
			Kind::Pie { .. } => slices(at, source, inside, percent, &parts),
			Kind::Funnel { .. } => stages(at, source, inside, percent, &parts),
			_ => rings(at, source, inside, percent, &parts),
		};
	}
	if let Kind::Area { percent } = mark.kind {
		return areas(at, source, percent, rows, axes, budget, |row| {
			series_of(series, row)
		});
	}
	if is_candle {
		// with the one above, two wicks and a body
		spend(&mut budget.shapes, 2 * rows, at)?;
		let s = series_of(series, 0)?;
		return candles(at, source, rows, s, axes, budget);
	}
	if !is_barlike(mark.kind) {
		if bubble && mark.size.is_none() {
			return Err(Error::new(at.part(k, "size"), "is missing"));
		}
		if dots && mark.value.is_some() && mark.series.is_some() {
			return Err(Error::new(
				at.part(k, "series"),
				"the colors show the numbers of a column already",
			));
		}
		let shown = |field: &str, name: &'a Option<String>, wanted: bool| {
			let name = name.as_deref().filter(|_| wanted);
			name.map(|name| Ok((name, measured(at, k, field, name)?)))
				.transpose()
		};
		let size = shown("size", &mark.size, bubble)?;
		let color = shown("color", &mark.value, dots)?;
		// the values are on y, unless only x has numbers
		let along = usize::from(axes[1].names.is_none());
		let whiskers = match &mark.error {
			Some(reach) => {
				if axes[along].names.is_some() {
					return Err(Error::new(
						at.part(k, "error"),
						"an error bar needs an axis of numbers",
					));
				}
				spend(&mut budget.shapes, ERROR_POINTS * rows, at)?;
				Some(Errors::new(at, k, reach, axes[along].scale)?)
			}
			None => None,
		};
		if mark.trend && axes.iter().any(|axis| axis.names.is_some()) {
			return Err(Error::new(
				at.part(k, "trend"),
				"a trend needs numbers on both axes",
			));
		}
		let names = match &mark.names {
			Some(name) => match at.column(k, "names", name)? {
				Values::Numbers(_) => {
					return Err(Error::new(
						at.part(k, "names"),
						format!("the column {name:?} must hold strings"),
					));
				}
				Values::Missing(_) => None,
				Values::Strings(list) => {
					if list.iter().flatten().filter(|n| !n.is_empty()).count() > MAX_NAMED {
						return Err(Error::new(
							at.part(k, "names"),
							format!("more than {MAX_NAMED} rows of this mark have a name"),
						));
					}
					Some((name.as_str(), list.as_slice()))
				}
			},
			None => None,
		};
		let mut errors = Vec::new();
		let mut points = Vec::with_capacity(rows);
		let mut here = Vec::new();
		for row in 0..rows {
			let s = series_of(series, row)?;
			if !here.contains(&s) {
				here.push(s);
			}
			let x = axes[0].place(at, &mark.x, columns[0], row)?;
			let y = axes[1].place(at, &mark.y, columns[1], row)?;
			let there = |shown: Option<(&str, &Values)>| {
				shown.is_none_or(|(_, values)| number(values, row).is_some())
			};
			let point = x.zip(y).filter(|_| there(size) && there(color));
			if let Some(whiskers) = &whiskers {
				errors.push(match point {
					Some((x, y)) => whiskers.row(at, row, [x, y][along])?,
					None => None,
				});
			}
			points.push((s, point));
		}
		let pad = if matches!(mark.kind, Kind::Line { .. }) {
			0.05
		} else {
			0.1
		};
		let there = || points.iter().filter_map(|p| p.1);
		let ends = |axis: usize| {
			let ends = errors.iter().flatten().flat_map(|e| [e.0, e.1]);
			ends.filter(move |_| axis == along)
		};
		axes[0].points(there().map(|p| p.0).chain(ends(0)), pad, || data(&mark.x))?;
		axes[1].points(there().map(|p| p.1).chain(ends(1)), pad, || data(&mark.y))?;
		for axis in axes.iter() {
			if let Some(names) = &axis.names {
				places(budget, names.list.len(), at)?;
			}
		}
		let span = |shown: Option<(&str, &'a Values)>| {
			let Some((name, values)) = shown else {
				return Ok(None);
			};
			let drawn = points.iter().enumerate().filter(|(_, p)| p.1.is_some());
			let drawn = drawn.filter_map(|(row, _)| number(values, row));
			let span = Span::new(at, name, drawn)?;
			Ok(Some(Shown { values, span }))
		};
		let (size, color) = (span(size)?, span(color)?);
		return Ok(Marks::Points {
			rows: points,
			series: here,
			size,
			color,
			errors,
			names,
		});
	}

	// the axis of names or periods, and that of the length
	let (key, length) = if axes[0].stands() { (0, 1) } else { (1, 0) };
	let violin = matches!(mark.kind, Kind::Violin { .. });
	if violin
		&& axes[length].scale == Scale::Log
		&& let Some((k, _)) = parts.axes[length]
	{
		return Err(Error::new(
			at.part(k, "scale"),
			"the density of a violin needs a linear axis",
		));
	}
	let (keys, values) = (source.name(key), source.name(length));
	let mut bars = Vec::new();
	let stacked = matches!(mark.kind, Kind::Bar { stacked: true, .. });
	let percent = matches!(mark.kind, Kind::Bar { percent: true, .. });
	let start = axes[length].bounds.map_or(0.0, |d| d.base());
	let from = match &mark.from {
		Some(name) => {
			let from = measured(at, k, "from", name)?;
			numbers(at, name, from, axes[length].scale)?;
			Some(from)
		}
		None => None,
	};
	let whiskers = match &mark.error {
		Some(reach) => {
			spend(&mut budget.shapes, ERROR_POINTS * rows, at)?;
			Some(Errors::new(at, k, reach, axes[length].scale)?)
		}
		None => None,
	};
	let mut groups: BTreeMap<(usize, usize), Vec<f64>> = BTreeMap::new();
	for row in 0..rows {
		let category = axes[key].band(at, keys, columns[key], row)?;
		let s = series_of(series, row)?;
		let value = number(columns[length], row);
		series.give_slot(s, stacked);
		let labels = match mark.kind {
			Kind::Bar { labels, .. } => Some(labels),
			_ => None,
		};
		let (first_k, first) = *taken.entry((category, s)).or_insert((k, row));
		if first_k != k {
			return Err(Error::new(
				at.cell(keys, row),
				format!("figure[{first_k}] has this category and series already"),
			));
		}
		let Some(labels) = labels else {
			if let Some(value) = value {
				groups.entry((category, s)).or_default().push(value);
			}
			continue;
		};
		if first != row {
			let error = if axes[key].periods.is_some() {
				format!("lies in the period of row {first}, and a series has one bar there")
			} else {
				format!("is the same bar as row {first}")
			};
			return Err(Error::new(at.cell(keys, row), error));
		}
		let start = from.map_or(Some(start), |from| number(from, row));
		if let Some((value, start)) = value.zip(start) {
			if from.is_none()
				&& let Some(low) = axes[length].bounds.filter(|d| d.log).map(|d| d.low)
				&& value < low
			{
				return Err(Error::new(
					at.cell(values, row),
					"is below the low bound, where the bars start",
				));
			}
			if percent && value < 0.0 {
				return Err(Error::new(
					at.cell(values, row),
					"a percentage requires nonnegative values",
				));
			}
			if stacked && value == 0.0 {
				continue;
			}
			let error = match &whiskers {
				Some(whiskers) => whiskers.row(at, row, value)?,
				None => None,
			};
			bars.push(Bar {
				error,
				inside: None,
				start,
				category,
				series: s,
				value,
				up: value >= if from.is_some() { start } else { 0.0 },
				label: labels
					.filter(|_| !stacked)
					.map(|digits| significant(value, digits as usize)),
			});
		}
	}
	let bands = axes[key].bands();
	places(budget, bands * series.slots.max(1), at)?;
	if let Some(periods) = &axes[key].periods
		&& axes[key].bounds.is_none()
		&& !periods.list.is_empty()
	{
		let low = periods
			.list
			.iter()
			.map(|p| p.0)
			.fold(f64::INFINITY, f64::min);
		let high = periods
			.list
			.iter()
			.map(|p| p.1)
			.fold(f64::NEG_INFINITY, f64::max);
		axes[key].cover(Domain::linear(low, high));
	}
	if let Kind::Bar { labels, inside, .. } = mark.kind {
		if stacked {
			stack(&mut bars, percent, [labels, inside], |bar| {
				at.cell(values, taken[&(bar.category, bar.series)].1)
			})?;
		}
		if percent {
			axes[length].cover(Domain::linear(0.0, 100.0));
		} else {
			let ends = bars.iter().filter_map(|b| b.error);
			let ends = ends.flat_map(|e| [e.0, e.1]);
			let ends = bars.iter().map(|b| b.value).chain(ends);
			if from.is_some() {
				let ends = ends.chain(bars.iter().map(|b| b.start));
				axes[length].points(ends, 0.05, || data(values))?;
			} else {
				axes[length].bars(ends, || data(values))?;
			}
		}
		return Ok(Marks::Bars(bars));
	}
	axes[length].points(groups.values().flatten().copied(), 0.05, || data(values))?;
	if violin {
		let mut violins = Vec::with_capacity(groups.len());
		for ((c, s), v) in groups {
			let density = Density::new(v, unit).expect("a value made the group");
			// both sides of the area and of its edge, and the median
			spend(&mut budget.shapes, 4 * density.curve.len() + 4, at)?;
			violins.push((c, s, density));
		}
		return Ok(Marks::Violins(violins));
	}
	// a box, a median and two whiskers. Its rows have paid for the circles
	spend(&mut budget.shapes, 4 * groups.len(), at)?;
	let boxes = groups
		.into_iter()
		.map(|((c, s), v)| (c, s, Summary::new(v).expect("a value made the group")))
		.collect();
	Ok(Marks::Boxes(boxes))
}

/// ADR 0518 J, after `fill_between` of Polariton. A row without one of its
/// numbers ends a piece of its series.
fn band<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	rows: usize,
	axes: &mut [Building<'a>],
	budget: &mut Budget,
	mut series_of: impl FnMut(usize) -> Result<usize, Error>,
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	let Some(lower_name) = mark.lower.as_deref() else {
		return Err(Error::new(at.part(k, "lower"), "is missing"));
	};
	let column = |field: &str, name: &str| -> Result<&'a Values, Error> {
		let values = measured(at, k, field, name)?;
		numbers(at, name, values, axes[1].scale)?;
		Ok(values)
	};
	let lower = column("lower", lower_name)?;
	let middle = match &mark.middle {
		Some(name) => Some((name, column("middle", name)?)),
		None => None,
	};
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	let mut bands: Vec<Band> = Vec::new();
	// for each series its last x, and its piece if that goes on
	let mut last: HashMap<usize, (f64, Option<usize>)> = HashMap::new();
	for row in 0..rows {
		let s = series_of(row)?;
		let x = axes[0].place(at, &mark.x, columns[0], row)?;
		let center = middle.map(|(name, values)| (name, number(values, row)));
		let numbers = (x, number(lower, row), number(columns[1], row));
		let (Some(x), Some(low), Some(high)) = numbers else {
			last.entry(s).and_modify(|l| l.1 = None);
			continue;
		};
		if matches!(center, Some((_, None))) {
			last.entry(s).and_modify(|l| l.1 = None);
			continue;
		}
		let wrong = |column: &str, e: &str| Err(Error::new(at.cell(column, row), e));
		let before = last.get(&s).copied();
		if before.is_some_and(|b| x <= b.0) {
			return wrong(&mark.x, "must come after the x before it in its series");
		}
		if low > high {
			return wrong(lower_name, "is above the upper number");
		}
		let center = match center {
			Some((name, Some(v))) if !(low..=high).contains(&v) => {
				return wrong(name, "is not between the lower and the upper number");
			}
			Some((_, v)) => v,
			None => None,
		};
		let piece = before.and_then(|b| b.1).unwrap_or_else(|| {
			bands.push(Band {
				series: s,
				rows: Vec::new(),
			});
			bands.len() - 1
		});
		let point = (row, x, [low, high, center.unwrap_or(low)]);
		bands[piece].rows.push(point);
		last.insert(s, (x, Some(piece)));
	}
	let there = || bands.iter().flat_map(|b| &b.rows);
	let data = |column: &str| at.item(&format!("data.{column}"));
	axes[0].points(there().map(|r| r.1), BAND_PAD, || data(&mark.x))?;
	let ends = there().flat_map(|r| [r.2[0], r.2[1]]);
	axes[1].points(ends, BAND_PAD, || data(&mark.y))?;
	if let Some(names) = &axes[0].names {
		places(budget, names.list.len(), at)?;
	}
	Ok(Marks::Bands(bands))
}
/// The room beyond a band, as in Polariton: it ends at the edge of the plot.
const BAND_PAD: f64 = 0.001;

/// ADR 0518 O, after the rows that the radar and the parallel axes of Polariton
/// share. A row without one of its numbers is not drawn.
fn wide<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	rows: usize,
	budget: &mut Budget,
	mut series_of: impl FnMut(usize) -> Result<usize, Error>,
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	let (least, domain) = match mark.kind {
		Kind::Radar { bounds } => {
			let bounds = bounds.map(|(low, high)| Domain::bounds(low, high));
			// options() has checked them
			(3, bounds.and_then(Result::ok))
		}
		_ => (2, None),
	};
	let wrong = |e: String| Err(Error::new(at.part(k, "columns"), e));
	if !(least..=MAX_ACROSS).contains(&mark.columns.len()) {
		return wrong(format!("must be from {least} to {MAX_ACROSS} names"));
	}
	let mut columns = Vec::with_capacity(mark.columns.len());
	for (i, name) in mark.columns.iter().enumerate() {
		if mark.columns[..i].contains(name) {
			return wrong(format!("the column {name:?} is there twice"));
		}
		columns.push(measured(at, k, "columns", name)?);
	}
	// an area and its edge, or a line
	spend(&mut budget.shapes, 2 * (columns.len() + 1) * rows, at)?;
	let mut list: Vec<(usize, Vec<f64>)> = Vec::new();
	for row in 0..rows {
		let s = series_of(row)?;
		let values: Option<Vec<f64>> = columns.iter().map(|c| number(c, row)).collect();
		let Some(values) = values else {
			continue;
		};
		if let Some(domain) = domain
			&& let Some(i) = values
				.iter()
				.position(|v| !(domain.low..=domain.high).contains(v))
		{
			return Err(Error::new(
				at.cell(&mark.columns[i], row),
				"is outside the bounds of the radar",
			));
		}
		list.push((s, values));
	}
	let mut ends = Vec::with_capacity(columns.len());
	for i in 0..columns.len() {
		let all = || list.iter().map(|(_, values)| values[i]);
		let low = all().reduce(f64::min);
		let own = low.zip(all().reduce(f64::max));
		let range = domain.map(|d| (d.low, d.high)).or(own);
		ends.push(own);
		for (_, values) in &mut list {
			let (low, high) = range.expect("a row has numbers");
			values[i] = share(values[i], low, high);
		}
	}
	Ok(Marks::Rows(Rows {
		columns: mark.columns.iter().map(String::as_str).zip(ends).collect(),
		domain,
		list,
	}))
}
/// The place of a number between two others, and the middle if they are one.
fn share(v: f64, low: f64, high: f64) -> f64 {
	if low == high {
		return 0.5;
	}
	let span = high - low;
	if span.is_finite() {
		(v - low) / span
	} else {
		(v / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0)
	}
}

/// A series, a row and its number, in the order of the series. A number that
/// is missing is an error, since the other shares would be wrong without a
/// word.
type Share = (usize, usize, f64);
fn shares<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	what: &str,
	rows: usize,
	series: &mut SeriesList<'a>,
) -> Result<Vec<Share>, Error> {
	let (k, mark) = (source.k, source.mark);
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	let mut first: HashMap<usize, usize> = HashMap::new();
	let mut parts = Vec::new();
	for row in 0..rows {
		let wrong = |column: &str, e: &str| Err(Error::new(at.cell(column, row), e));
		let name = name(at, &mark.x, columns[0], row)?;
		let Some(value) = number(columns[1], row) else {
			let e = format!("is missing, and a {what} needs each number");
			return wrong(&mark.y, &e);
		};
		if value < 0.0 {
			return wrong(&mark.y, "must not be negative");
		}
		let s = series.add(
			name,
			mark.kind,
			|| at.cell(&mark.x, row),
			|| at.part(k, "x"),
		)?;
		if let Some(first) = first.insert(s, row) {
			return wrong(&mark.x, &format!("has the name of row {first}"));
		}
		parts.push((s, row, value));
	}
	parts.sort_unstable_by_key(|p| p.0);
	Ok(parts)
}

/// A value, or its share in percent.
fn written(inside: Option<u32>, percent: bool, value: f64, share: f64) -> Option<String> {
	inside.map(|digits| {
		if percent {
			format!("{}%", significant(100.0 * share, digits as usize))
		} else {
			significant(value, digits as usize)
		}
	})
}

/// ADR 0518 P, after the radial dial of Polariton.
fn rings<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	inside: Option<u32>,
	percent: bool,
	parts: &[Share],
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	let Some(field) = &mark.maximum else {
		return Err(Error::new(at.part(k, "maximum"), "is missing"));
	};
	let maxima = measured(at, k, "maximum", field)?;
	let mut rings = Vec::with_capacity(parts.len());
	for (series, row, value) in parts {
		let wrong = |column: &str, e: &str| Err(Error::new(at.cell(column, *row), e));
		let Some(maximum) = number(maxima, *row) else {
			return wrong(field, "is missing, and a dial needs each number");
		};
		if maximum <= 0.0 {
			return wrong(field, "must be above zero");
		}
		if *value > maximum {
			return wrong(&mark.y, "is above its maximum");
		}
		rings.push(Stage {
			series: *series,
			part: value / maximum,
			text: written(inside, percent, *value, value / maximum),
		});
	}
	Ok(Marks::Rings(rings))
}

/// ADR 0518 N, after the funnel of Polariton.
fn stages<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	inside: Option<u32>,
	percent: bool,
	parts: &[Share],
) -> Result<Marks<'a>, Error> {
	let y = &source.mark.y;
	let whole = parts.first().map_or(1.0, |p| p.2);
	if whole == 0.0 {
		return Err(Error::new(
			at.cell(y, parts[0].1),
			"must be above zero, since the other stages are parts of it",
		));
	}
	if let Some(pair) = parts.windows(2).find(|pair| pair[1].2 > pair[0].2) {
		return Err(Error::new(
			at.cell(y, pair[1].1),
			"is above the number of the stage before it",
		));
	}
	let stages = parts.iter().map(|(s, _, value)| Stage {
		series: *s,
		part: value / whole,
		text: written(inside, percent, *value, value / whole),
	});
	Ok(Marks::Stages(stages.collect()))
}

/// ADR 0518 M, after the pie of Polariton.
fn slices<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	inside: Option<u32>,
	percent: bool,
	parts: &[Share],
) -> Result<Marks<'a>, Error> {
	let most = parts.iter().map(|p| p.2).fold(0.0, f64::max);
	if !parts.is_empty() && most == 0.0 {
		return Err(Error::new(
			at.item(&format!("data.{}", source.mark.y)),
			"a pie needs a number above zero",
		));
	}
	// scaled before the sum, as the shares of bars are
	let whole: f64 = parts.iter().map(|p| p.2 / most).sum();
	let last = parts.iter().rposition(|p| p.2 > 0.0);
	let (mut sum, mut from) = (0.0, 0.0);
	let slices = parts.iter().enumerate().map(|(i, (s, _, value))| {
		sum += value / most;
		let to = if last.is_some_and(|last| i >= last) {
			TAU
		} else {
			TAU * (sum / whole)
		};
		let slice = Slice {
			series: *s,
			from,
			to,
			text: written(inside, percent, *value, value / most / whole),
		};
		from = to;
		slice
	});
	Ok(Marks::Slices(slices.collect()))
}

/// ADR 0518 L, after the stacked area of Polariton. A series without a number
/// at an x counts as zero there. An x without any number divides the areas,
/// and so does one whose numbers are all zero if they are shares.
fn areas<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	percent: bool,
	rows: usize,
	axes: &mut [Building<'a>],
	budget: &mut Budget,
	mut series_of: impl FnMut(usize) -> Result<usize, Error>,
) -> Result<Marks<'a>, Error> {
	let mark = source.mark;
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	// an x, a series, a row and its number
	let mut cells: Vec<(f64, usize, usize, Option<f64>)> = Vec::with_capacity(rows);
	for row in 0..rows {
		let s = series_of(row)?;
		let value = number(columns[1], row);
		if value.is_some_and(|v| v < 0.0) {
			return Err(Error::new(at.cell(&mark.y, row), "must not be negative"));
		}
		if let Some(x) = axes[0].place(at, &mark.x, columns[0], row)? {
			// both zeros are one place
			cells.push((x + 0.0, s, row, value));
		}
	}
	cells.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
	if let Some(pair) = cells
		.windows(2)
		.filter(|pair| (pair[0].0, pair[0].1) == (pair[1].0, pair[1].1))
		.min_by_key(|pair| pair[1].2)
	{
		return Err(Error::new(
			at.cell(&mark.x, pair[1].2),
			format!("has the x and the series of row {}", pair[0].2),
		));
	}
	let members: Vec<usize> = cells
		.iter()
		.map(|c| c.1)
		.collect::<BTreeSet<_>>()
		.into_iter()
		.collect();
	let across = cells.chunk_by(|a, b| a.0 == b.0).count();
	// both sides of each area, and the line over it
	spend(&mut budget.shapes, 3 * across * members.len(), at)?;
	let mut areas: Vec<Band> = Vec::new();
	let mut piece: Option<usize> = None;
	let mut highest = 0.0_f64;
	for group in cells.chunk_by(|a, b| a.0 == b.0) {
		let most = group.iter().filter_map(|c| c.3).reduce(f64::max);
		let Some(most) = most.filter(|most| !percent || *most > 0.0) else {
			piece = None;
			continue;
		};
		// scaled before the sum, as the shares of bars are
		let scale = if percent { most } else { 1.0 };
		let whole: f64 = group.iter().filter_map(|c| c.3).map(|v| v / scale).sum();
		let start = *piece.get_or_insert_with(|| {
			areas.extend(members.iter().map(|s| Band {
				series: *s,
				rows: Vec::new(),
			}));
			areas.len() - members.len()
		});
		let (mut sum, mut low, mut rest) = (0.0, 0.0, group.iter().peekable());
		let last = group.iter().rposition(|c| c.3.is_some());
		let mut seen = 0;
		for (area, s) in areas[start..].iter_mut().zip(&members) {
			let mut row = group[0].2;
			if let Some(cell) = rest.next_if(|c| c.1 == *s) {
				row = cell.2;
				sum += cell.3.unwrap_or(0.0) / scale;
				seen += 1;
			}
			let high = if !percent {
				sum
			} else if last.is_some_and(|last| seen > last) {
				100.0
			} else {
				100.0 * (sum / whole)
			};
			if !high.is_finite() {
				return Err(Error::new(
					at.cell(&mark.y, row),
					"the stack total is not finite",
				));
			}
			area.rows.push((row, group[0].0, [low, high, high]));
			low = high;
		}
		highest = highest.max(low);
	}
	let data = |column: &str| at.item(&format!("data.{column}"));
	let xs = areas.iter().flat_map(|a| a.rows.iter().map(|r| r.1));
	axes[0].points(xs, BAND_PAD, || data(&mark.x))?;
	if percent {
		axes[1].cover(Domain::linear(0.0, 100.0));
	} else {
		axes[1].bars(std::iter::once(highest), || data(&mark.y))?;
	}
	if let Some(names) = &axes[0].names {
		places(budget, names.list.len(), at)?;
	}
	Ok(Marks::Areas(areas, members.len()))
}

/// ADR 0518 K, after the candlestick of Polariton. A row without one of its
/// numbers has no candle.
fn candles<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	rows: usize,
	series: usize,
	axes: &mut [Building<'a>],
	budget: &mut Budget,
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	let Some((open_name, close_name)) = &mark.body else {
		return Err(Error::new(at.part(k, "open"), "is missing"));
	};
	let Some(low_name) = &mark.lower else {
		return Err(Error::new(at.part(k, "low"), "is missing"));
	};
	let scale = axes[1].scale;
	let column = |field: &str, name: &'a str| -> Result<&'a Values, Error> {
		let values = measured(at, k, field, name)?;
		numbers(at, name, values, scale)?;
		Ok(values)
	};
	let open = column("open", open_name)?;
	let low = column("low", low_name)?;
	let close = column("close", close_name)?;
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	let mut list: Vec<(f64, [f64; 4])> = Vec::new();
	let mut apart = f64::INFINITY;
	for row in 0..rows {
		let x = axes[0].place(at, &mark.x, columns[0], row)?;
		let prices = [open, columns[1], low, close].map(|values| number(values, row));
		let (Some(x), [Some(open), Some(high), Some(low), Some(close)]) = (x, prices) else {
			continue;
		};
		let wrong = |column: &str, e: &str| Err(Error::new(at.cell(column, row), e));
		if let Some((before, _)) = list.last() {
			if x <= *before {
				return wrong(&mark.x, "must come after the x before it");
			}
			apart = apart.min(x - before);
		}
		if low > open.min(close) {
			return wrong(low_name, "is above the opening or the closing number");
		}
		if high < open.max(close) {
			return wrong(&mark.y, "is below the opening or the closing number");
		}
		list.push((x, [open, high, low, close]));
	}
	// one candle has the room of one slot
	let apart = if apart.is_finite() { apart } else { 1.0 };
	let data = |column: &str| at.item(&format!("data.{column}"));
	// half a slot beyond the first and the last candle, for their bodies
	let ends = [(list.first(), -0.5), (list.last(), 0.5)]
		.into_iter()
		.filter_map(|(row, half)| Some((row?.0 + half * apart).clamp(-f64::MAX, f64::MAX)));
	axes[0].points(ends, 0.0, || data(&mark.x))?;
	let ends = list.iter().flat_map(|r| [r.1[1], r.1[2]]);
	axes[1].points(ends, BAND_PAD, || data(&mark.y))?;
	if let Some(names) = &axes[0].names {
		places(budget, names.list.len(), at)?;
	}
	Ok(Marks::Candles(Candles {
		series,
		apart,
		rows: list,
	}))
}

/// ADR 0518 G. Each row is a change of the total, or shows the total.
fn waterfall<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	labels: Option<u32>,
	rows: usize,
	axes: &mut [Building<'a>],
	series: &mut SeriesList<'a>,
	budget: &mut Budget,
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	if mark.series.is_some() {
		return Err(Error::new(
			at.part(k, "series"),
			"the colors of a waterfall show what rises and what falls",
		));
	}
	let (key, length) = if axes[0].names.is_some() {
		(0, 1)
	} else {
		(1, 0)
	};
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	let (keys, values) = (source.name(key), source.name(length));
	numbers(at, values, columns[length], Scale::Linear)?;
	// a bar, and a line to the next one
	spend(&mut budget.shapes, 2 * rows, at)?;
	// the same colors in each waterfall, whatever happens first in it
	let all = ["increase", "decrease", "total"];
	let mut found = [0; 3];
	let used = if mark.totals.is_empty() { 2 } else { 3 };
	for (name, s) in all[..used].iter().zip(&mut found) {
		let path = || at.part(k, FIELDS[length]);
		*s = series.add(name, mark.kind, path, path)?;
		series.give_slot(*s, true);
	}
	let [increase, decrease, total] = found;
	let twice = |i: &usize| mark.totals[..*i].contains(&mark.totals[*i]);
	if let Some(i) = (0..mark.totals.len()).find(twice) {
		return Err(Error::new(
			at.part(k, &format!("totals[{i}]")),
			format!("{:?} is there twice", mark.totals[i]),
		));
	}
	let mut seen = vec![false; mark.totals.len()];
	let mut bars = Vec::with_capacity(rows);
	let mut last = None;
	let mut sum = 0.0;
	for row in 0..rows {
		let place = axes[key].place(at, keys, columns[key], row)?;
		let category = place.expect("a name has a place") as usize;
		let wrong = |column: &str, e: &str| Err(Error::new(at.cell(column, row), e));
		if last.is_some_and(|last| category <= last) {
			return wrong(
				keys,
				"a waterfall needs each name once, in the order of its axis",
			);
		}
		last = Some(category);
		let name = name(at, keys, columns[key], row)?;
		let value = number(columns[length], row);
		let listed = mark.totals.iter().position(|t| t == name);
		let is_total = listed.is_some();
		let (start, end, s) = match listed {
			Some(i) => {
				seen[i] = true;
				if let Some(value) = value {
					if row > 0 {
						return wrong(values, "must be missing, since the total is computed");
					}
					sum = value;
				}
				(0.0, sum, total)
			}
			None => {
				// a change that is not known leaves its place empty
				let Some(value) = value else { continue };
				let start = sum;
				sum += value;
				if !sum.is_finite() {
					return wrong(values, "the total is not finite");
				}
				(start, sum, if value < 0.0 { decrease } else { increase })
			}
		};
		let label = labels.map(|digits| {
			let shown = if is_total { end } else { value.unwrap_or(0.0) };
			let text = significant(shown, digits as usize);
			if !is_total && shown > 0.0 {
				format!("+{text}")
			} else {
				text
			}
		});
		bars.push(Bar {
			category,
			series: s,
			start,
			value: end,
			up: if is_total { end >= 0.0 } else { s == increase },
			label,
			inside: None,
			error: None,
		});
	}
	if let Some(i) = seen.iter().position(|seen| !seen) {
		return Err(Error::new(
			at.part(k, &format!("totals[{i}]")),
			format!("there is no {:?} in the column {keys:?}", mark.totals[i]),
		));
	}
	places(
		budget,
		axes[key].names.as_ref().expect("names").list.len(),
		at,
	)?;
	let ends = bars.iter().map(|b| b.value);
	axes[length].bars(ends, || at.item(&format!("data.{values}")))?;
	Ok(Marks::Bars(bars))
}

/// ADR 0518 C. Each row is a cell. One without a value names its column and its
/// row, and is not drawn.
#[allow(clippy::too_many_arguments)]
fn heatmap<'a>(
	at: &Paths<'a>,
	source: &Source<'a>,
	middle: Option<Middle>,
	rows: usize,
	axes: &mut [Building<'a>],
	series: &mut SeriesList<'a>,
	taken: &mut HashMap<(usize, usize), (usize, usize)>,
	budget: &mut Budget,
) -> Result<Marks<'a>, Error> {
	let (k, mark) = (source.k, source.mark);
	if mark.series.is_some() {
		return Err(Error::new(
			at.part(k, "series"),
			"the colors of a heatmap show its values",
		));
	}
	let Some(name) = mark.value.as_deref() else {
		return Err(Error::new(at.part(k, "value"), "is missing"));
	};
	let values = measured(at, k, "value", name)?;
	spend(&mut budget.shapes, rows, at)?;
	series.add(
		"",
		mark.kind,
		|| at.part(k, "value"),
		|| at.part(k, "value"),
	)?;
	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	let mut list = Vec::with_capacity(rows);
	for row in 0..rows {
		let x = axes[0].place(at, &mark.x, columns[0], row)?;
		let y = axes[1].place(at, &mark.y, columns[1], row)?;
		let [x, y] = [x, y].map(|place| place.expect("a name has a place") as usize);
		let (_, first) = *taken.entry((x, y)).or_insert((k, row));
		if first != row {
			return Err(Error::new(
				at.cell(&mark.x, row),
				format!("is the same cell as row {first}"),
			));
		}
		if let Some(value) = number(values, row) {
			list.push((x, y, value));
		}
	}
	for axis in axes.iter() {
		let names = axis.names.as_ref().expect("names");
		places(budget, names.list.len(), at)?;
	}
	let mut span = Span::new(at, name, list.iter().map(|cell| cell.2))?;
	let between = |v: f64| span.low < v && v < span.high;
	span.middle = match middle {
		Some(Middle::At(v)) if !list.is_empty() && !between(v) => {
			return Err(Error::new(
				at.part(k, "diverging_at"),
				"must lie between the lowest and the highest value",
			));
		}
		Some(Middle::At(v)) => Some(v),
		Some(Middle::Zero) => Some(0.0).filter(|v| between(*v)),
		None => None,
	};
	Ok(Marks::Cells(Cells { list, span }))
}

/// ADR 0508. Each (category, series) has at most one present, nonzero
/// segment. Use legend order even when a later category reverses its rows.
fn stack(
	bars: &mut [Bar],
	percent: bool,
	[labels, inside]: [Option<u32>; 2],
	cell: impl Fn(&Bar) -> String,
) -> Result<(), Error> {
	bars.sort_unstable_by_key(|bar| (bar.category, bar.series));
	for group in bars.chunk_by_mut(|a, b| a.category == b.category) {
		// Scale before summing. Equal subnormals and equal large values
		// both split at 50, even when the raw sum would overflow.
		let (scale, total) = if percent {
			let scale = group.iter().map(|b| b.value).fold(0.0, f64::max);
			(scale, group.iter().map(|b| b.value / scale).sum::<f64>())
		} else {
			(1.0, 1.0)
		};
		let mut ends = [0.0; 2];
		let mut last = [None; 2];
		let mut sum = 0.0;
		let n = group.len();
		for (i, bar) in group.iter_mut().enumerate() {
			let side = usize::from(bar.value < 0.0);
			let own = bar.value;
			bar.start = ends[side];
			bar.value = if percent {
				sum += bar.value / scale;
				if i + 1 == n {
					100.0
				} else {
					100.0 * (sum / total)
				}
			} else {
				bar.start + bar.value
			};
			if !bar.value.is_finite() {
				return Err(Error::new(cell(bar), "the stack total is not finite"));
			}
			bar.inside = inside.map(|digits| {
				let shown = if percent { bar.value - bar.start } else { own };
				significant(shown, digits as usize)
			});
			ends[side] = bar.value;
			last[side] = Some(i);
		}
		if let Some(digits) = labels {
			for i in last.into_iter().flatten() {
				group[i].label = Some(significant(group[i].value, digits as usize));
			}
		}
	}
	Ok(())
}
