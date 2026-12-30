//! ADR 0518 N: a funnel, which has no axes.
use super::pie::{PART, room};
use super::plan::Stage;
use super::{MIDDLE, Measure, NAME_GAP, Shape, TICK, Theme, Writer, line, spend};
use crate::font::Face;
use crate::{Anchor, Color, Error};

/// Draw the stages from the top of the room below `top` to its bottom. A
/// text without room in its stage stands right of it.
pub(super) fn draw(
	write: &mut Writer,
	measure: &Measure,
	stages: &[Stage],
	colors: &[Color],
	[paper, ink]: [Color; 2],
	top: f64,
) -> Result<(), Error> {
	let at = write.at;
	let (width, height) = room(at, top)?;
	let center = at.chart.x + width / 2.0;
	let high = height / stages.len().max(1) as f64;
	// a stage ends as wide as the next one starts, and the last one stays
	let ends = |i: usize| {
		let next = stages.get(i + 1).unwrap_or(&stages[i]);
		[stages[i].part * width * PART, next.part * width * PART]
	};
	for (i, stage) in stages.iter().enumerate() {
		let [wide, narrow] = ends(i);
		if wide == 0.0 {
			continue;
		}
		let (from, to) = (top + i as f64 * high, top + (i + 1) as f64 * high);
		spend(&mut write.budget.shapes, 4, at)?;
		write.out.push(Shape::Polygon(
			vec![
				(center - wide / 2.0, from),
				(center + wide / 2.0, from),
				(center + narrow / 2.0, to),
				(center - narrow / 2.0, to),
			],
			colors[stage.series],
		));
		if i > 0 {
			spend(&mut write.budget.shapes, 1, at)?;
			let (left, right) = (center - wide / 2.0, center + wide / 2.0);
			write.out.push(line(left, from, right, from, paper, 1.0));
		}
	}
	for (i, stage) in stages.iter().enumerate() {
		let Some(text) = &stage.text else {
			continue;
		};
		let (long, tall) = (measure.digits(text), 0.73 * TICK + 4.0);
		if tall > high {
			continue;
		}
		let middle = top + (i as f64 + 0.5) * high;
		let base = middle + MIDDLE * TICK;
		// the sides are straight, so the box is widest and narrowest at
		// its upper and its lower edge
		let [wide, narrow] = ends(i);
		let at_edge = |sign: f64| wide + (narrow - wide) * (0.5 + sign * tall / high / 2.0);
		let (x, color, anchor) = if long + 4.0 <= at_edge(1.0) {
			let ink = Theme::on(colors[stage.series]).ink;
			(center, ink, Anchor::Middle)
		} else {
			let left = center + at_edge(-1.0) / 2.0 + NAME_GAP;
			if left + long > at.chart.x + width {
				continue;
			}
			(left, ink, Anchor::Start)
		};
		spend(&mut write.budget.shapes, 1, at)?;
		write.text(x, base, text, Face::Sans, TICK, color, anchor)?;
	}
	Ok(())
}
