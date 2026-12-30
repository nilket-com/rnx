//! ADR 0518 P: a dial of half rings, which has no axes.
use super::pie::{room, sides};
use super::plan::Stage;
use super::{GAP, MIDDLE, Measure, Shape, TICK, TICK_ROW, Theme, Writer, spend};
use crate::font::Face;
use crate::{Anchor, Color, Error};
use std::f64::consts::PI;

/// Between two rings, unless they are narrow.
const BETWEEN: f64 = 5.0;

/// Draw the rings in the room of a chart below `top`, the first one outside.
/// They fill from the left over the top to the right.
pub(super) fn draw(
	write: &mut Writer,
	measure: &Measure,
	rings: &[Stage],
	colors: &[Color],
	theme: &Theme,
	top: f64,
) -> Result<(), Error> {
	let at = write.at;
	let (width, height) = room(at, top)?;
	// the center and the radius of Polariton
	let center = (at.chart.x + width / 2.0, top + 0.8 * height);
	let r = (width / 2.0).min(0.7 * height);
	let n = rings.len().max(1) as f64;
	let between = BETWEEN.min(r / n / 2.0);
	let thick = (r - (n - 1.0) * between) / n;
	for (i, ring) in rings.iter().enumerate() {
		let outer = r - i as f64 * (thick + between);
		let inner = (outer - thick).max(0.0);
		for (part, color) in [(1.0, theme.grid), (ring.part, colors[ring.series])] {
			if part == 0.0 {
				continue;
			}
			let steps = (part / 2.0 * sides(outer)).ceil().max(1.0) as usize;
			spend(&mut write.budget.shapes, 2 * steps + 2, at)?;
			let on = |r: f64, step: usize| {
				let angle = PI * (1.0 + part * step as f64 / steps as f64);
				(center.0 + r * angle.cos(), center.1 + r * angle.sin())
			};
			let mut points: Vec<_> = (0..=steps).map(|s| on(outer, s)).collect();
			points.extend((0..=steps).rev().map(|s| on(inner, s)));
			write.out.push(Shape::Polygon(points, color));
		}
		// below the start of the ring, if it has the room
		let Some(text) = &ring.text else {
			continue;
		};
		let bottom = center.1 + GAP + TICK_ROW;
		if measure.digits(text) > thick.min(thick + between - 4.0) || bottom > top + height {
			continue;
		}
		spend(&mut write.budget.shapes, 1, at)?;
		let x = center.0 - (outer + inner) / 2.0;
		let base = center.1 + GAP + TICK_ROW / 2.0 + MIDDLE * TICK;
		write.text(x, base, text, Face::Sans, TICK, theme.ink, Anchor::Middle)?;
	}
	Ok(())
}
