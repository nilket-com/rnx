//! ADR 0518 O: rows of many columns, around a center or across a page.
use super::pie::room;
use super::plan::Rows;
use super::{
	APART, GAP, LABEL, Label, MIDDLE, MIN_PLOT, Measure, Shape, TICK, TICK_ROW, Theme, Writer,
	line, margins, no_room, spend,
};
use crate::font::Face;
use crate::scale::{Step, significant};
use crate::{Anchor, Color, Error, Stroke};
use std::f64::consts::TAU;

/// The colors of the page and of the series, and which of these are in focus.
pub(super) struct Look<'a> {
	pub theme: &'a Theme,
	pub colors: &'a [Color],
	pub focus: &'a [bool],
}

/// The rings of a radar whose columns have ranges of their own.
const RINGS: usize = 8;
/// Between the rim and a name.
const AWAY: f64 = 10.0;
/// The digits of the ends of a range.
const DIGITS: usize = 4;

/// The rows with those in focus last.
fn ordered<'a>(rows: &'a Rows, look: &Look) -> Vec<&'a (usize, Vec<f64>)> {
	let mut list: Vec<_> = rows.list.iter().collect();
	list.sort_by_key(|row| look.focus[row.0]);
	list
}

/// A name, and below it the range of its column.
struct Name<'a> {
	text: &'a str,
	range: Option<String>,
	width: f64,
	height: f64,
}

/// The least radius of a radar whose names do not touch each other.
fn apart(names: &[Name]) -> f64 {
	let n = names.len() as f64;
	// where a side of a name lies: a part of the way out, and its ends
	let across = |i: usize| {
		let (sin, wide) = ((TAU * i as f64 / n).sin(), names[i].width);
		match sin {
			_ if sin.abs() < 0.01 => (0.0, -wide / 2.0, wide / 2.0),
			_ if sin > 0.0 => (sin, 0.0, wide),
			_ => (sin, -wide, 0.0),
		}
	};
	let down = |i: usize| {
		let (part, high) = (-(TAU * i as f64 / n).cos(), names[i].height);
		match part {
			_ if part.abs() < 0.01 => (0.0, -high / 2.0, high / 2.0),
			_ if part > 0.0 => (part, 0.0, high),
			_ => (part, -high, 0.0),
		}
	};
	// how far out the two sides stop to share a place
	let clear = |a: (f64, f64, f64), b: (f64, f64, f64), gap: f64| {
		let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
		let lack = a.2 + gap - b.1;
		if lack <= 0.0 {
			0.0
		} else if b.0 - a.0 < 1e-9 {
			f64::INFINITY
		} else {
			lack / (b.0 - a.0)
		}
	};
	let mut least: f64 = 0.0;
	for i in 0..names.len() {
		for j in 0..i {
			let x = clear(across(i), across(j), APART);
			let y = clear(down(i), down(j), 0.0);
			least = least.max(x.min(y) - AWAY);
		}
	}
	least
}

/// A radar in the room below `top`.
pub(super) fn radar(
	write: &mut Writer,
	measure: &Measure,
	rows: &Rows,
	look: &Look,
	top: f64,
) -> Result<(), Error> {
	let at = write.at;
	let (width, height) = room(at, top)?;
	let center = (at.chart.x + width / 2.0, top + height / 2.0);
	let n = rows.columns.len();
	// the first column is at the top, and the others follow clockwise
	let on = |i: usize, r: f64| {
		let (sin, cos) = (TAU * i as f64 / n as f64).sin_cos();
		(center.0 + r * sin, center.1 - r * cos)
	};
	let mut names = Vec::with_capacity(n);
	for (text, ends) in &rows.columns {
		let path = || at.item(&format!("data.{text}"));
		let mut wide = measure.width(path, text, Face::Sans, LABEL)?;
		let range = ends.filter(|_| rows.domain.is_none()).map(|(low, high)| {
			format!(
				"{} to {}",
				significant(low, DIGITS),
				significant(high, DIGITS)
			)
		});
		if let Some(range) = &range {
			wide = wide.max(measure.width(path, range, Face::Sans, TICK)?);
		}
		names.push(Name {
			text,
			height: LABEL + if range.is_some() { TICK_ROW } else { 0.0 },
			range,
			width: wide,
		});
	}
	// the largest radius that leaves room for each name
	let least = apart(&names).max(MIN_PLOT / 2.0);
	let mut r = width.min(height) / 2.0;
	for (field, side) in [("width", width), ("height", height)] {
		let mut need = 2.0 * least;
		for (i, name) in names.iter().enumerate() {
			let (sin, cos) = (TAU * i as f64 / n as f64).sin_cos();
			let (long, part) = match field {
				"width" => (name.width, sin.abs()),
				_ => (name.height, cos.abs()),
			};
			// straight above, below or beside the center, a name is centered
			if part < 0.01 {
				need = need.max(long);
			} else {
				need = need.max(2.0 * ((least + AWAY) * part + long));
				r = r.min((side / 2.0 - long) / part - AWAY);
			}
		}
		if need > side {
			let whole = if field == "width" {
				width
			} else {
				at.chart.height
			};
			return Err(Error::new(
				at.item(field),
				no_room("names", whole + need - side),
			));
		}
	}
	let theme = look.theme;
	let ring = |r: f64, color: Color| {
		let points = (0..=n).map(|i| Some(on(i % n, r))).collect();
		Shape::Path(points, Stroke { color, width: 1.0 })
	};
	let mut numbers = Vec::new();
	if let Some(domain) = rows.domain {
		let mut step = Step::nearest(domain.span());
		let ticks = loop {
			let ticks = step.ticks(domain).unwrap_or_default();
			let near = |pair: &[crate::scale::Tick]| {
				(domain.at(pair[1].value) - domain.at(pair[0].value)) * r < TICK_ROW
			};
			if !ticks.windows(2).any(near) {
				break ticks;
			}
			step = step.coarser();
		};
		for tick in ticks {
			let part = domain.at(tick.value);
			if part > 0.0 && part < 1.0 {
				spend(&mut write.budget.shapes, n + 1, at)?;
				write.out.push(ring(part * r, theme.grid));
			}
			numbers.push((part * r, tick.label));
		}
	} else {
		for i in 1..RINGS {
			spend(&mut write.budget.shapes, n + 1, at)?;
			write
				.out
				.push(ring(r * i as f64 / RINGS as f64, theme.grid));
		}
	}
	spend(&mut write.budget.shapes, 2 * n + 1, at)?;
	write.out.push(ring(r, theme.grid));
	for i in 0..n {
		let end = on(i, r);
		write
			.out
			.push(line(center.0, center.1, end.0, end.1, theme.axis, 1.0));
	}
	for (series, parts) in ordered(rows, look) {
		let color = look.colors[*series];
		let points: Vec<_> = parts
			.iter()
			.enumerate()
			.map(|(i, part)| {
				// as in Polariton, a range of its own keeps off the center and the rim
				let part = match rows.domain {
					Some(_) => *part,
					None => 0.15 + 0.8 * (0.1 + part) / 1.2,
				};
				on(i, part * r)
			})
			.collect();
		let mut edge: Vec<_> = points.iter().copied().map(Some).collect();
		edge.push(edge[0]);
		write.out.push(Shape::Area(points, color));
		let width = 2.0 * if look.focus[*series] { 1.6 } else { 1.0 };
		write.out.push(Shape::Path(edge, Stroke { color, width }));
	}
	for (r, text) in numbers {
		spend(&mut write.budget.shapes, 1, at)?;
		let (x, y) = (center.0 + 4.0, center.1 - r + MIDDLE * TICK);
		write.text(x, y, &text, Face::Sans, TICK, theme.quiet, Anchor::Start)?;
	}
	for (i, name) in names.iter().enumerate() {
		let (sin, cos) = (TAU * i as f64 / n as f64).sin_cos();
		let (x, y) = on(i, r + AWAY);
		let anchor = match sin {
			_ if sin.abs() < 0.01 => Anchor::Middle,
			_ if sin > 0.0 => Anchor::Start,
			_ => Anchor::End,
		};
		let high = if cos.abs() < 0.01 {
			y - name.height / 2.0
		} else if cos > 0.0 {
			y - name.height
		} else {
			y
		};
		name_at(write, name, (x, high), anchor, theme)?;
	}
	Ok(())
}

/// Write a name and its range from the height `y` down.
fn name_at(
	write: &mut Writer,
	name: &Name,
	(x, y): (f64, f64),
	anchor: Anchor,
	theme: &Theme,
) -> Result<(), Error> {
	spend(&mut write.budget.shapes, 2, write.at)?;
	let base = y + LABEL / 2.0 + MIDDLE * LABEL;
	write.text(x, base, name.text, Face::Sans, LABEL, theme.ink, anchor)?;
	if let Some(range) = &name.range {
		let base = y + LABEL + TICK_ROW / 2.0 + MIDDLE * TICK;
		write.text(x, base, range, Face::Sans, TICK, theme.quiet, anchor)?;
	}
	Ok(())
}

/// Upright axes side by side in the room below `top`, with the largest number
/// of each column above its axis and the smallest one below.
pub(super) fn parallel(
	write: &mut Writer,
	measure: &Measure,
	rows: &Rows,
	look: &Look,
	top: f64,
) -> Result<(), Error> {
	let at = write.at;
	let (width, height) = room(at, top)?;
	let theme = look.theme;
	let last = rows.columns.len() - 1;
	let mut names = Vec::with_capacity(last + 1);
	let mut marks = Vec::with_capacity(last + 1);
	for (i, (text, ends)) in rows.columns.iter().enumerate() {
		let path = || at.item(&format!("data.{text}"));
		let ends = ends.map(|(low, high)| [low, high].map(|v| significant(v, DIGITS)));
		let mut wide = measure.width(path, text, Face::Sans, LABEL)?;
		for end in ends.iter().flatten() {
			wide = wide.max(measure.digits(end));
		}
		marks.push(Label {
			at: i as f64 / last as f64,
			label: String::new(),
			width: wide,
			line: false,
			under: None,
		});
		let [low, high] = match ends {
			Some([low, high]) => [Some(low), Some(high)],
			None => [None, None],
		};
		names.push((
			Name {
				text,
				range: high,
				width: wide,
				height: LABEL + TICK_ROW,
			},
			low,
		));
	}
	let above = LABEL + TICK_ROW + GAP;
	let below = GAP + TICK_ROW;
	let high = height - above - below;
	if high < MIN_PLOT {
		let need = at.chart.height + MIN_PLOT - high;
		return Err(Error::new(at.item("height"), no_room("names", need)));
	}
	let (l, r) = margins(&marks, width, 0.0)
		.filter(|(l, r)| width - l - r >= MIN_PLOT)
		.ok_or_else(|| {
			let widest = marks.iter().map(|m| m.width).fold(0.0, f64::max);
			let need = (last + 1) as f64 * (widest + APART) + 4.0;
			Error::new(at.item("width"), no_room("names", need.max(width + 1.0)))
		})?;
	let x = |i: usize| at.chart.x + l + (width - l - r) * i as f64 / last as f64;
	let (from, to) = (top + above, top + above + high);
	for i in 0..=last {
		spend(&mut write.budget.shapes, 1, at)?;
		write.out.push(line(x(i), from, x(i), to, theme.axis, 1.0));
	}
	for (series, parts) in ordered(rows, look) {
		let points = parts.iter().enumerate();
		let points = points.map(|(i, part)| Some((x(i), to - part * high)));
		let color = look.colors[*series];
		let width = 1.5 * if look.focus[*series] { 1.6 } else { 1.0 };
		write
			.out
			.push(Shape::Path(points.collect(), Stroke { color, width }));
	}
	for (i, (name, low)) in names.iter().enumerate() {
		name_at(write, name, (x(i), top), Anchor::Middle, theme)?;
		if let Some(low) = low {
			spend(&mut write.budget.shapes, 1, at)?;
			let base = to + GAP + TICK_ROW / 2.0 + MIDDLE * TICK;
			let quiet = theme.quiet;
			write.text(x(i), base, low, Face::Sans, TICK, quiet, Anchor::Middle)?;
		}
	}
	Ok(())
}
