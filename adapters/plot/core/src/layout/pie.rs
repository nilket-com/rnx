//! ADR 0518 M: a pie, which has no axes.
use super::plan::{Paths, Slice};
use super::{MIDDLE, MIN_PLOT, Measure, Shape, TICK, Theme, Writer, line, no_room, spend};
use crate::font::Face;
use crate::{Anchor, Color, Error};
use std::f64::consts::{PI, TAU};

/// The part of the room that a pie or a funnel fills, as in Polariton.
pub(super) const PART: f64 = 0.8;
/// The most that a side of the polygon is away from the circle.
const BEND: f64 = 0.02;
/// The place of a text on its way to the rim.
const OUT: f64 = 0.65;

/// How many sides stand for a whole circle.
pub(super) fn sides(r: f64) -> f64 {
	TAU / (8.0 * BEND / r).sqrt()
}

/// The width and the height of what is left of a chart below `top`.
pub(super) fn room(at: &Paths, top: f64) -> Result<(f64, f64), Error> {
	let chart = at.chart;
	let (width, height) = (chart.width, chart.y + chart.height - top);
	for (field, side, whole) in [("height", height, chart.height), ("width", width, width)] {
		if side < MIN_PLOT {
			let need = whole + MIN_PLOT - side;
			return Err(Error::new(at.item(field), no_room("texts", need)));
		}
	}
	Ok((width, height))
}

/// Draw the slices in the room of a chart below `top`.
pub(super) fn draw(
	write: &mut Writer,
	measure: &Measure,
	slices: &[Slice],
	colors: &[Color],
	paper: Color,
	top: f64,
) -> Result<(), Error> {
	let at = write.at;
	let chart = at.chart;
	let (width, height) = room(at, top)?;
	let r = width.min(height) / 2.0 * PART;
	let center = (chart.x + width / 2.0, top + height / 2.0);
	let on = |angle: f64, r: f64| (center.0 + r * angle.cos(), center.1 + r * angle.sin());
	let sides = sides(r);
	let seen = || slices.iter().filter(|s| s.to > s.from);
	for slice in seen() {
		let n = ((slice.to - slice.from) / TAU * sides).ceil().max(1.0) as usize;
		spend(&mut write.budget.shapes, n + 2, at)?;
		let mut points = vec![center];
		points.extend((0..=n).map(|i| {
			let part = i as f64 / n as f64;
			on(slice.from + (slice.to - slice.from) * part, r)
		}));
		write.out.push(Shape::Polygon(points, colors[slice.series]));
	}
	// one slice is the whole circle
	if seen().count() > 1 {
		for slice in seen() {
			spend(&mut write.budget.shapes, 1, at)?;
			let end = on(slice.from, r);
			write
				.out
				.push(line(center.0, center.1, end.0, end.1, paper, 1.0));
		}
	}
	for slice in seen() {
		let Some(text) = &slice.text else {
			continue;
		};
		let half = (measure.digits(text) / 2.0 + 2.0, 0.73 * TICK / 2.0 + 2.0);
		// the whole circle has its text in the center
		let out = if slice.to - slice.from < TAU {
			OUT
		} else {
			0.0
		};
		let middle = on((slice.from + slice.to) / 2.0, r * out);
		let away = (middle.0 - center.0, middle.1 - center.1);
		if !holds(slice, r, away, half) {
			continue;
		}
		spend(&mut write.budget.shapes, 1, at)?;
		write.text(
			middle.0,
			middle.1 + MIDDLE * TICK,
			text,
			Face::Sans,
			TICK,
			Theme::on(colors[slice.series]).ink,
			Anchor::Middle,
		)?;
	}
	Ok(())
}

/// Whether a box lies in a slice. Its middle is given from the center of the
/// pie, and its size by half its sides.
fn holds(slice: &Slice, r: f64, middle: (f64, f64), half: (f64, f64)) -> bool {
	let open = slice.to - slice.from;
	// if the center is outside, the box is in the slice if its corners are
	if open < TAU && middle.0.abs() <= half.0 && middle.1.abs() <= half.1 {
		return false;
	}
	let bisector = (slice.from + slice.to) / 2.0;
	[(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
		.into_iter()
		.all(|(x, y)| {
			let corner = (middle.0 + x * half.0, middle.1 + y * half.1);
			let turn = (corner.1.atan2(corner.0) - bisector).rem_euclid(TAU);
			let turn = if turn > PI { TAU - turn } else { turn };
			corner.0.hypot(corner.1) <= r && turn <= open / 2.0
		})
}
