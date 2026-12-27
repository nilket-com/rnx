//! From the columns and the parts of a figure to marks on two axes. Nothing
//! here depends on the size of the chart.
use super::{Budget, charge, spend};
use crate::scale::{Domain, Step, significant};
use crate::stats::{Bins, Summary};
use crate::{
	Axis, Chart, Color, Error, Kind, Legend, MAX_SERIES, MAX_SLOTS, Mark, Part, Rule, Scale, Title,
	Values,
};
use std::collections::{BTreeMap, HashMap};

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
	pub palette: Option<(usize, &'a [Color])>,
	pub legend: bool,
	/// Whether the legend is all there is.
	pub only: bool,
	pub markers: bool,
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
				let two = matches!(m.kind, Kind::Histogram { .. })
					&& marks
						.iter()
						.any(|(_, m): &(usize, &Mark)| matches!(m.kind, Kind::Histogram { .. }));
				marks.push((k, m));
				(two, "histogram")
			}
			Part::Rule(r) => {
				rules.push((k, r));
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
	if marks.is_empty() {
		return Err(Error::new(
			at.item("figure"),
			"must have a mark: line, bar, scatter, histogram or box",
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
		palette,
		legend: legend.is_none_or(|(_, l)| !l.hide),
		only: legend.is_some_and(|(_, l)| l.only),
		markers: markers.is_some(),
		order,
		focus,
		panel,
	})
}

const FIELDS: [&str; 2] = ["x", "y"];

/// The name of a category and the cell of its first row.
pub(crate) struct Name<'a> {
	pub text: &'a str,
	pub column: &'a str,
	pub row: usize,
}
/// Names in the order of their first row.
#[derive(Default)]
pub(crate) struct Names<'a> {
	pub list: Vec<Name<'a>>,
	index: HashMap<&'a str, usize>,
}
impl<'a> Names<'a> {
	fn add(&mut self, text: &'a str, column: &'a str, row: usize) -> usize {
		*self.index.entry(text).or_insert_with(|| {
			self.list.push(Name { text, column, row });
			self.list.len() - 1
		})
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
	/// Its place among the bars and boxes of a category.
	slot: Option<usize>,
}

pub(crate) struct Bar {
	pub category: usize,
	pub series: usize,
	/// The baseline or the previous total, in data units.
	pub start: f64,
	pub value: f64,
	/// The value as it is written at the bar.
	pub label: Option<String>,
}
pub(crate) enum Marks {
	/// Rows in input order: a series, and a point if both places are there.
	Points {
		rows: Vec<(usize, Option<(f64, f64)>)>,
		series: Vec<usize>,
	},
	Bars(Vec<Bar>),
	/// A category, a series and the summary of its values.
	Boxes(Vec<(usize, usize, Summary)>),
	/// The bins, and the color of the histogram.
	Bins(Bins, usize),
}
pub(crate) struct Layer<'a> {
	pub mark: &'a Mark,
	pub marks: Marks,
}
/// A figure that passed every check that does not depend on its layout.
pub(crate) struct Plan<'a> {
	pub layers: Vec<Layer<'a>>,
	pub series: Vec<Series<'a>>,
	/// Whether each series is in the focus of the figure.
	pub focus: Vec<bool>,
	/// Whether each series has a shape of its own.
	pub markers: bool,
	/// How many series share the band of a category.
	pub slots: usize,
	pub x: Along<'a>,
	pub y: Along<'a>,
}
impl Plan<'_> {
	pub fn slot(&self, series: usize) -> usize {
		self.series[series].slot.expect("a series of bars")
	}
	/// Whether bars and boxes stand on the x axis.
	pub fn upright(&self) -> bool {
		matches!(self.x, Along::Names(_))
	}
}

pub(crate) fn is_log(part: Option<(usize, &Axis)>) -> bool {
	part.is_some_and(|(_, axis)| axis.scale == Some(Scale::Log))
}
/// Every number of a column is checked, also in a row that is not drawn.
fn numbers(at: &Paths, name: &str, values: &Values, log: bool) -> Result<(), Error> {
	let Values::Numbers(list) = values else {
		return Ok(());
	};
	if let Some(row) = list.iter().position(|v| v.is_some_and(|v| !v.is_finite())) {
		return Err(Error::new(at.cell(name, row), "must be a finite number"));
	}
	if log && let Some(row) = list.iter().position(|v| v.is_some_and(|v| v <= 0.0)) {
		return Err(Error::new(
			at.cell(name, row),
			"must be positive on a logarithmic axis",
		));
	}
	Ok(())
}
fn number(values: &Values, row: usize) -> Option<f64> {
	match values {
		Values::Numbers(list) => list[row],
		_ => None,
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
		Kind::Scatter { point_size } => factor("point_size", point_size),
		Kind::Bar {
			bar_width,
			category_gap,
			labels,
			stacked,
			percent,
		} => {
			check("percent", !percent || stacked, "requires a stacked bar")?;
			let digits = labels.unwrap_or(1);
			check("labels", (1..=17).contains(&digits), "must be from 1 to 17")?;
			slot(bar_width, category_gap)
		}
		Kind::Box {
			bar_width,
			category_gap,
		} => slot(bar_width, category_gap),
		Kind::Histogram { bin_width } => check(
			"bin_width",
			bin_width.is_none_or(|w| w > 0.0 && w.is_finite()),
			"must be a positive finite number",
		),
	}
}

#[derive(Clone, Copy, PartialEq)]
enum Holds {
	Numbers,
	Names,
}
fn is_barlike(kind: Kind) -> bool {
	matches!(kind, Kind::Bar { .. } | Kind::Box { .. })
}
/// A mark with its columns. A histogram has none on y.
struct Source<'a> {
	k: usize,
	mark: &'a Mark,
	columns: [Option<&'a Values>; 2],
}
impl<'a> Source<'a> {
	fn new(at: &Paths<'a>, k: usize, mark: &'a Mark) -> Result<Self, Error> {
		options(at, k, mark.kind)?;
		let x = at.column(k, "x", &mark.x)?;
		let y = match mark.kind {
			Kind::Histogram { .. } => None,
			_ => Some(at.column(k, "y", &mark.y)?),
		};
		Ok(Self {
			k,
			mark,
			columns: [Some(x), y],
		})
	}
	fn name(&self, axis: usize) -> &'a str {
		[&self.mark.x, &self.mark.y][axis]
	}
	/// What the two columns put on the axes, where they decide it.
	fn wants(&self, at: &Paths) -> Result<[Option<Holds>; 2], Error> {
		let held = self.columns.map(|values| match values {
			Some(Values::Strings(_)) => Some(Holds::Names),
			Some(Values::Numbers(_)) => Some(Holds::Numbers),
			_ => None,
		});
		let must_be_numbers = |axis: usize| {
			if held[axis] == Some(Holds::Names) {
				return Err(Error::new(
					at.part(self.k, FIELDS[axis]),
					format!("the column {:?} must hold numbers", self.name(axis)),
				));
			}
			Ok(Some(Holds::Numbers))
		};
		match self.mark.kind {
			Kind::Line { .. } => Ok([held[0], must_be_numbers(1)?]),
			Kind::Scatter { .. } => Ok(held),
			Kind::Histogram { .. } => Ok([must_be_numbers(0)?, Some(Holds::Numbers)]),
			Kind::Bar { .. } | Kind::Box { .. } => match held {
				[Some(a), Some(b)] if a == b => Err(self.needs_both(at)),
				[Some(Holds::Numbers), _] | [_, Some(Holds::Names)] => {
					Ok([Some(Holds::Numbers), Some(Holds::Names)])
				}
				[None, None] => Ok(held),
				_ => Ok([Some(Holds::Names), Some(Holds::Numbers)]),
			},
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
fn axes_hold(at: &Paths, sources: &[Source]) -> Result<[Holds; 2], Error> {
	let mut found: [Option<Holds>; 2] = [None; 2];
	for source in sources {
		for (axis, want) in source.wants(at)?.into_iter().enumerate() {
			if let (Some(a), Some(b)) = (found[axis], want)
				&& a != b
			{
				let held = if a == Holds::Names {
					"names"
				} else {
					"numbers"
				};
				return Err(Error::new(
					at.part(source.k, FIELDS[axis]),
					format!("this axis holds {held} for the marks before it"),
				));
			}
			found[axis] = found[axis].or(want);
		}
	}
	// columns without values fit any axis, and bars without values stand
	let bars = sources.iter().find(|s| is_barlike(s.mark.kind));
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
		let kind = parts.marks[0].1.kind;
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
			self.list[series].slot = Some(if stacked { 0 } else { self.slots });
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
	let log = is_log(part);
	let Some((low, high)) = axis.bounds else {
		if zero && log {
			return Err(wrong(
				"is missing: bars on a logarithmic axis start at its low bound",
			));
		}
		return Ok(None);
	};
	if log {
		return Domain::log_bounds(low, high).map(Some).map_err(wrong);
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
		Some(_) if is_log(part) => Err(Error::new(
			at.part(k, "tick_step"),
			"a logarithmic axis chooses its own ticks",
		)),
		Some(step) if step.is_finite() && step > 0.0 => Ok(Some(Step::exact(step))),
		Some(_) => Err(Error::new(
			at.part(k, "tick_step"),
			"must be a positive finite number",
		)),
		None => Ok(None),
	}
}

/// An axis while the marks are read.
struct Building<'a> {
	names: Option<Names<'a>>,
	log: bool,
	bounds: Option<Domain>,
	/// The automatic range so far. It is not computed if there are bounds.
	range: Option<Domain>,
}
impl<'a> Building<'a> {
	/// The place of a row: the index of its name, or its number.
	fn place(
		&mut self,
		at: &Paths,
		column: &'a str,
		values: &'a Values,
		row: usize,
	) -> Result<Option<f64>, Error> {
		Ok(match &mut self.names {
			Some(names) => Some(names.add(name(at, column, values, row)?, column, row) as f64),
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
		let domain = if self.log {
			Domain::log_points(values, pad)
		} else {
			Domain::points(values, pad)
		};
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
		let grown = if self.log {
			Domain::log_points(both, 0.05)
		} else {
			Domain::points(both, 0.05)
		}?;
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
	fn finish(self, at: &Paths) -> Result<Along<'a>, Error> {
		if let Some(names) = self.names {
			return Ok(Along::Names(names));
		}
		let empty = if self.log { Domain::LOG } else { Domain::UNIT };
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

fn places(budget: &mut Budget, n: usize, at: &Paths) -> Result<(), Error> {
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
			stacked |= matches!(mark.kind, Kind::Bar { stacked: true, .. });
			if has_slots && stacked {
				return Err(Error::new(
					at.item(&format!("figure[{k}]")),
					"a stack cannot share slots with another bar or box",
				));
			}
			if stacked && mark.series.is_none() {
				return Err(Error::new(
					at.part(*k, "series"),
					"a stacked bar requires a series",
				));
			}
			has_slots = true;
		}
		sources.push(Source::new(at, *k, mark)?);
	}
	let holds = axes_hold(at, &sources)?;
	// bars start at zero, so an axis that carries their length holds it
	let zero = |axis: usize| {
		holds[axis] == Holds::Numbers
			&& sources.iter().any(|s| match s.mark.kind {
				Kind::Bar { .. } => true,
				Kind::Histogram { .. } => axis == 1,
				_ => false,
			})
	};
	let mut axes = Vec::with_capacity(2);
	for axis in 0..2 {
		let part = parts.axes[axis];
		let numbers = holds[axis] == Holds::Numbers;
		if !numbers {
			no_numbers(at, part)?;
		} else if stacked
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
				"a stack starts at zero and needs a linear axis",
			));
		}
		axes.push(Building {
			names: (!numbers).then(Names::default),
			log: is_log(part),
			bounds: if numbers {
				bounds(at, part, zero(axis))?
			} else {
				None
			},
			range: None,
		});
	}
	let mut series = SeriesList::new(at, parts)?;
	let mut taken = HashMap::new();
	let mut layers = Vec::with_capacity(sources.len());
	for source in &sources {
		let marks = read(
			at,
			parts,
			source,
			rows,
			&mut axes,
			&mut series,
			&mut taken,
			budget,
		)?;
		layers.push(Layer {
			mark: source.mark,
			marks,
		});
	}
	if has_slots && !stacked {
		let before = series.slots;
		series.order_slots();
		let names = axes.iter().filter_map(|a| a.names.as_ref());
		let names: usize = names.map(|n| n.list.len()).sum();
		places(budget, names * series.slots.saturating_sub(before), at)?;
	}
	for (k, rule) in &parts.rules {
		let axis = &mut axes[usize::from(!rule.on_x)];
		let wrong = |e: &str| Err(Error::new(at.part(*k, "value"), e));
		if axis.names.is_some() {
			return wrong("this axis has categories and no numbers");
		}
		if !rule.value.is_finite() {
			return wrong("must be a finite number");
		}
		if axis.log && rule.value <= 0.0 {
			return wrong("must be positive on a logarithmic axis");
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
		slots: if stacked { 1 } else { series.slots.max(1) },
		series: series.list,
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
	axes: &mut [Building<'a>],
	series: &mut SeriesList<'a>,
	// the part and the row of the first bar of a category and a series
	taken: &mut HashMap<(usize, usize), (usize, usize)>,
	budget: &mut Budget,
) -> Result<Marks, Error> {
	let (k, mark) = (source.k, source.mark);
	let histogram = matches!(mark.kind, Kind::Histogram { .. });
	if histogram && mark.series.is_some() {
		return Err(Error::new(
			at.part(k, "series"),
			"a histogram has one series",
		));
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
			numbers(at, source.name(axis), values, axes[axis].log)?;
		}
	}
	spend(&mut budget.shapes, rows, at)?;
	// a mark without a series field is a series by itself
	let field = if histogram || axes[1].names.is_some() {
		"x"
	} else {
		"y"
	};
	let own = if field == "x" { &mark.x } else { &mark.y };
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
			&& axes[0].log
		{
			return Err(Error::new(
				at.part(k, "scale"),
				"the bins of a histogram need a linear axis",
			));
		}
		let column = source.columns[0].expect("a column on x");
		let values = (0..rows).filter_map(|row| number(column, row)).collect();
		let path = || match bin_width {
			Some(_) => at.part(k, "bin_width"),
			None => data(&mark.x),
		};
		let bins = Bins::new(values, bin_width).map_err(|e| Error::new(path(), e))?;
		spend(&mut budget.shapes, bins.counts.len(), at)?;
		if axes[0].bounds.is_none() {
			let whole = Domain::bounds(bins.edges[0], bins.edges[bins.edges.len() - 1]);
			axes[0].cover(whole.map_err(|e| Error::new(path(), e))?);
		}
		let counts = bins.counts.iter().map(|n| *n as f64);
		axes[1].bars(counts, || data(&mark.x))?;
		return Ok(Marks::Bins(bins, series_of(series, 0)?));
	}

	let columns = source.columns.map(|c| c.expect("a column on each axis"));
	if !is_barlike(mark.kind) {
		let mut points = Vec::with_capacity(rows);
		let mut here = Vec::new();
		for row in 0..rows {
			let s = series_of(series, row)?;
			if !here.contains(&s) {
				here.push(s);
			}
			let x = axes[0].place(at, &mark.x, columns[0], row)?;
			let y = axes[1].place(at, &mark.y, columns[1], row)?;
			points.push((s, x.zip(y)));
		}
		let pad = if matches!(mark.kind, Kind::Line { .. }) {
			0.05
		} else {
			0.1
		};
		let there = || points.iter().filter_map(|p| p.1);
		axes[0].points(there().map(|p| p.0), pad, || data(&mark.x))?;
		axes[1].points(there().map(|p| p.1), pad, || data(&mark.y))?;
		for axis in axes.iter() {
			if let Some(names) = &axis.names {
				places(budget, names.list.len(), at)?;
			}
		}
		return Ok(Marks::Points {
			rows: points,
			series: here,
		});
	}

	// the axis of names, and that of the length
	let (key, length) = if axes[0].names.is_some() {
		(0, 1)
	} else {
		(1, 0)
	};
	let (keys, values) = (source.name(key), source.name(length));
	let mut bars = Vec::new();
	let stacked = matches!(mark.kind, Kind::Bar { stacked: true, .. });
	let percent = matches!(mark.kind, Kind::Bar { percent: true, .. });
	let start = axes[length].bounds.map_or(0.0, |d| d.base());
	let mut groups: BTreeMap<(usize, usize), Vec<f64>> = BTreeMap::new();
	for row in 0..rows {
		let place = axes[key].place(at, keys, columns[key], row)?;
		let category = place.expect("a name has a place") as usize;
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
			return Err(Error::new(
				at.cell(keys, row),
				format!("is the same bar as row {first}"),
			));
		}
		if let Some(value) = value {
			if let Some(low) = axes[length].bounds.filter(|d| d.log).map(|d| d.low)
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
			bars.push(Bar {
				start,
				category,
				series: s,
				value,
				label: labels
					.filter(|_| !stacked)
					.map(|digits| significant(value, digits as usize)),
			});
		}
	}
	let names = axes[key].names.as_ref().expect("names").list.len();
	places(budget, names * series.slots.max(1), at)?;
	if let Kind::Bar { labels, .. } = mark.kind {
		if stacked {
			stack(&mut bars, percent, labels, |bar| {
				at.cell(values, taken[&(bar.category, bar.series)].1)
			})?;
		}
		if percent {
			axes[length].cover(Domain::linear(0.0, 100.0));
		} else {
			axes[length].bars(bars.iter().map(|b| b.value), || data(values))?;
		}
		return Ok(Marks::Bars(bars));
	}
	axes[length].points(groups.values().flatten().copied(), 0.05, || data(values))?;
	// a box, a median and two whiskers. Its rows have paid for the circles
	spend(&mut budget.shapes, 4 * groups.len(), at)?;
	let boxes = groups
		.into_iter()
		.map(|((c, s), v)| (c, s, Summary::new(v).expect("a value made the group")))
		.collect();
	Ok(Marks::Boxes(boxes))
}

/// ADR 0508. Each (category, series) has at most one present, nonzero
/// segment. Use legend order even when a later category reverses its rows.
fn stack(
	bars: &mut [Bar],
	percent: bool,
	labels: Option<u32>,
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
