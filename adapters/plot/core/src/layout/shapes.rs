//! Shapes of a script at positions of the axes, under and over the marks.
use super::marks::{Draw, FARTHEST, cut, marker};
use super::plan::{Building, Paths, places};
use super::{Budget, DASH, MIDDLE, SPACE, Shape, charge, spend};
use crate::font::Face;
use crate::{
	Anchor, Color, Each, Error, Form, MAX_TEXT_BYTES, Place, Rect, Shapes, Stroke, Text,
	coordinate, length,
};
use std::ops::Range;

/// A position that fits its axis.
#[derive(Clone, Copy)]
pub(crate) enum Spot {
	/// A place of the axis.
	Value(f64),
	/// A part of the plot, from its left or lower edge.
	Part(f64),
}
/// The shapes of a part with their positions.
pub(crate) struct Placed<'a> {
	pub part: usize,
	shapes: &'a Shapes,
	/// The two axes of each position, or a gap.
	spots: Vec<Option<[Spot; 2]>>,
}
impl Placed<'_> {
	/// The rows of each piece.
	fn pieces(&self) -> impl Iterator<Item = Range<usize>> {
		let mut from = 0;
		let runs = self.spots.split(Option::is_none).map(move |run| {
			let piece = from..from + run.len();
			from += run.len() + 1;
			piece
		});
		runs.filter(|piece| !piece.is_empty())
	}
}

/// Check the shapes and find their positions. They widen an axis without
/// bounds, and only an axis without names of marks takes names from them.
pub(super) fn place<'a>(
	at: &Paths<'a>,
	list: &[(usize, &'a Shapes)],
	axes: &mut [Building<'a>],
	budget: &mut Budget,
) -> Result<Vec<Placed<'a>>, Error> {
	let mut out = Vec::with_capacity(list.len());
	let known: Vec<bool> = axes.iter().map(|a| a.count() > Some(0)).collect();
	let mut ends: [Option<(f64, f64)>; 2] = [None; 2];
	for (k, shapes) in list {
		let (k, shapes) = (*k, *shapes);
		let n = shapes.x.len();
		let wrong = |field: &str, e: String| Err(Error::new(at.part(k, field), e));
		if shapes.y.len() != n {
			return wrong(
				"y",
				format!("has {} positions, but x has {n}", shapes.y.len()),
			);
		}
		if !(0.0..=1.0).contains(&shapes.opacity) {
			return wrong("opacity", "must be from 0 to 1".into());
		}
		let part = || at.item(&format!("figure[{k}]"));
		match &shapes.form {
			Form::Path { width, .. } => length(part, "width", *width)?,
			Form::Polygon { edge, .. } => {
				length(part, "edge_width", edge.map_or(0.0, |edge| edge.width))?;
			}
			Form::Points { size, .. } => length(part, "point_size", *size)?,
			Form::Text {
				texts, size, shift, ..
			} => {
				length(part, "font_size", *size)?;
				coordinate(part, "shift", shift.0)?;
				coordinate(part, "shift", shift.1)?;
				if texts.len() != n {
					return wrong("text", format!("has {} texts, but x has {n}", texts.len()));
				}
			}
		}
		spend(&mut budget.shapes, n, at)?;
		let mut spots = Vec::with_capacity(n);
		for row in 0..n {
			let mut found = [None; 2];
			for (axis, list) in [&shapes.x, &shapes.y].into_iter().enumerate() {
				let Some(place) = &list[row] else {
					continue;
				};
				let field = ["x", "y"][axis];
				let wrong = |e: String| Error::new(at.part(k, &format!("{field}[{row}]")), e);
				let spot = match place {
					Place::Part(part) if (0.0..=1.0).contains(part) => Spot::Part(*part),
					Place::Part(_) => return Err(wrong("a fraction must be from 0 to 1".into())),
					Place::Name(_, shift) if !(-0.5..=0.5).contains(shift) => {
						return Err(wrong("must stay in its band, from -0.5 to 0.5".into()));
					}
					Place::Name(name, shift) => {
						let path = at.part(k, field);
						let index = axes[axis]
							.name(name, path, row, known[axis])
							.map_err(wrong)?;
						Spot::Value(index as f64 + shift)
					}
					Place::Number(v) => {
						axes[axis].takes(*v).map_err(|e| wrong(e.into()))?;
						let (low, high) = ends[axis].unwrap_or((*v, *v));
						ends[axis] = Some((low.min(*v), high.max(*v)));
						Spot::Value(*v)
					}
				};
				found[axis] = Some(spot);
			}
			spots.push(found[0].zip(found[1]).map(|(x, y)| [x, y]));
		}
		let placed = Placed {
			part: k,
			shapes,
			spots,
		};
		if let Some(Each::One(colors)) = &shapes.color {
			let (count, what) = match shapes.form {
				Form::Path { .. } | Form::Polygon { .. } => (placed.pieces().count(), "pieces"),
				_ => (n, "positions"),
			};
			if colors.len() != count {
				let e = format!("has {} colors for {count} {what}", colors.len());
				return wrong("color", e);
			}
		}
		out.push(placed);
	}
	for (axis, ends) in axes.iter_mut().zip(ends) {
		if let Some((low, high)) = ends {
			axis.widen(low, high)
				.map_err(|e| Error::new(at.item("figure"), e))?;
		}
	}
	for (axis, known) in axes.iter().zip(known) {
		if !known && let Some(names) = axis.count() {
			places(budget, names, at)?;
		}
	}
	Ok(out)
}

type Point = (f64, f64);

/// The length of an arrow head at a line of some width.
fn head(width: f64) -> f64 {
	5.0 + 3.0 * width
}
/// The triangle of a head from the middle of its base to its tip.
fn triangle(base: Point, tip: Point) -> Vec<Point> {
	let (dx, dy) = ((tip.0 - base.0) * 0.4, (tip.1 - base.1) * 0.4);
	vec![tip, (base.0 - dy, base.1 + dx), (base.0 + dy, base.1 - dx)]
}
/// Cut the end off a line, where its head goes, and return the head.
fn behead(line: &mut Vec<Point>, size: f64) -> Option<Vec<Point>> {
	let tip = *line.last()?;
	let mut left = size;
	while line.len() > 1 {
		let (a, b) = (line[line.len() - 2], line[line.len() - 1]);
		let step = (b.0 - a.0).hypot(b.1 - a.1);
		if step > left {
			let t = left / step;
			let base = (b.0 + (a.0 - b.0) * t, b.1 + (a.1 - b.1) * t);
			*line.last_mut()? = base;
			return Some(triangle(base, tip));
		}
		left -= step;
		line.pop();
	}
	// a line that is shorter than a head is a small head
	(line[0] != tip).then(|| triangle(line[0], tip))
}

/// The dashes of a line, which go on around its corners.
fn dashes(
	line: &[Option<Point>],
	budget: &mut usize,
	at: &Paths,
) -> Result<Vec<Option<Point>>, Error> {
	let mut out = Vec::new();
	for run in line.split(Option::is_none) {
		let (mut on, mut left) = (true, DASH);
		let points: Vec<Point> = run.iter().flatten().copied().collect();
		out.extend(points.first().map(|p| Some(*p)));
		for pair in points.windows(2) {
			let (a, b) = (pair[0], pair[1]);
			let whole = (b.0 - a.0).hypot(b.1 - a.1);
			let mut done = 0.0;
			while whole - done > left {
				done += left;
				let t = done / whole;
				let p = Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
				spend(budget, 1, at)?;
				if on {
					out.extend([p, None]);
				} else {
					out.push(p);
				}
				on = !on;
				left = if on { DASH } else { SPACE };
			}
			left -= whole - done;
			if on {
				out.push(Some(b));
			}
		}
		out.push(None);
	}
	Ok(out)
}

/// Between a text and the start of its arrow, and between its head and the
/// position.
const ARROW_GAP: f64 = 3.0;

impl Draw<'_> {
	fn spot(&self, placed: &Placed, row: usize) -> Result<Option<Point>, Error> {
		let Some(spots) = placed.spots[row] else {
			return Ok(None);
		};
		let mut parts = [0.0; 2];
		for (axis, spot) in spots.into_iter().enumerate() {
			parts[axis] = match (spot, axis) {
				(Spot::Part(part), _) => part,
				(Spot::Value(v), 0) => self.plan.x.at(v),
				(Spot::Value(v), _) => self.plan.y.up(v),
			};
			if parts[axis].is_nan() || parts[axis].abs() > FARTHEST {
				return Err(Error::new(
					self.at
						.part(placed.part, &format!("{}[{row}]", ["x", "y"][axis])),
					"is too far outside the bounds of its axis",
				));
			}
		}
		Ok(Some((
			self.inner.left + parts[0] * self.inner.width,
			self.inner.bottom() - parts[1] * self.inner.height,
		)))
	}
	fn faded(&mut self, opacity: f64, shape: Shape) {
		self.out.push(if opacity < 1.0 {
			Shape::Faded(opacity, Box::new(shape))
		} else {
			shape
		});
	}
	pub(super) fn shapes(&mut self, placed: &Placed, budget: &mut Budget) -> Result<(), Error> {
		let Shapes {
			form,
			color,
			opacity,
			..
		} = placed.shapes;
		let ink = self.ink;
		let color = |i: usize| match color {
			None => ink,
			Some(Each::All(color)) => *color,
			Some(Each::One(colors)) => colors[i],
		};
		match form {
			Form::Path {
				width,
				dashed,
				arrow,
			} => {
				// neighbors of one color are one path, with their heads over it
				let mut pieces = placed.pieces().enumerate().peekable();
				while let Some((i, _)) = pieces.peek() {
					let own = color(*i);
					let (mut line, mut heads) = (Vec::new(), Vec::new());
					while let Some((_, piece)) = pieces.next_if(|(i, _)| color(*i) == own) {
						let mut points = self.piece(placed, piece)?;
						if *arrow {
							heads.extend(behead(&mut points, head(*width)));
						}
						if !line.is_empty() {
							line.push(None);
						}
						let points = points.into_iter().map(|p| Ok(Some(p)));
						line.extend(self.trace(points, &mut budget.shapes)?);
					}
					if *dashed {
						line = dashes(&line, &mut budget.shapes, self.at)?;
					}
					let width = *width;
					self.faded(*opacity, Shape::Path(line, Stroke { color: own, width }));
					let (low, high) = self.around();
					for head in heads {
						spend(&mut budget.shapes, 3, self.at)?;
						let head = cut(head, low, high);
						if head.len() > 2 {
							self.faded(*opacity, Shape::Polygon(head, own));
						}
					}
				}
			}
			Form::Polygon { filled, edge } => {
				let (low, high) = self.around();
				for (i, piece) in placed.pieces().enumerate() {
					let points = cut(self.piece(placed, piece)?, low, high);
					if points.len() > 2 {
						let outline = Shape::Outline(crate::Path {
							points,
							closed: true,
							fill: filled.then_some(color(i)),
							stroke: *edge,
						});
						self.faded(*opacity, outline);
					}
				}
			}
			Form::Points { shape, size } => {
				let r = 3.0 * size;
				for row in 0..placed.spots.len() {
					let Some(p) = self.spot(placed, row)? else {
						continue;
					};
					// a part of a point can be in sight if its middle is not
					let away =
						|v: f64, low: f64, high: f64| v < low - 2.0 * r || v > high + 2.0 * r;
					let inner = self.inner;
					if away(p.0, inner.left, inner.right()) || away(p.1, inner.top, inner.bottom())
					{
						continue;
					}
					spend(
						&mut budget.shapes,
						if *shape == 0 { 1 } else { 12 },
						self.at,
					)?;
					self.faded(*opacity, marker(*shape, p.0, p.1, r, color(row)));
				}
			}
			Form::Text { texts, .. } => {
				// a text is drawn whole, also where it leaves the plot
				self.out.push(Shape::Unclip);
				for (row, text) in texts.iter().enumerate() {
					let Some(p) = self.spot(placed, row)? else {
						continue;
					};
					if !text.is_empty() && self.inner.holds(p) {
						self.text(placed, (row, text), p, color(row), budget)?;
					}
				}
				self.out.push(self.inner.clip());
			}
		}
		Ok(())
	}
	fn piece(&self, placed: &Placed, rows: Range<usize>) -> Result<Vec<Point>, Error> {
		let mut points = Vec::with_capacity(rows.len());
		for row in rows {
			points.extend(self.spot(placed, row)?);
		}
		Ok(points)
	}
	fn text(
		&mut self,
		placed: &Placed,
		(row, text): (usize, &str),
		p: Point,
		color: Color,
		budget: &mut Budget,
	) -> Result<(), Error> {
		let Form::Text {
			size,
			bold,
			anchor,
			shift,
			arrow,
			..
		} = placed.shapes.form
		else {
			unreachable!("only texts have a text")
		};
		let opacity = placed.shapes.opacity;
		let path = || self.at.part(placed.part, &format!("text[{row}]"));
		let font = if bold { Face::SansBold } else { Face::Sans };
		let width = self.measure.width(path, text, font, size)?;
		let (x, middle) = (p.0 + shift.0, p.1 + shift.1);
		let left = match anchor {
			Anchor::Start => x,
			Anchor::Middle => x - width / 2.0,
			Anchor::End => x - width,
		};
		let half = (width / 2.0, size / 2.0);
		let chart = self.at.chart;
		if left < chart.x
			|| left + width > chart.x + chart.width
			|| middle - half.1 < chart.y
			|| middle + half.1 > chart.y + chart.height
		{
			return Err(Error::new(path(), "does not fit in the chart"));
		}
		let limit = format!("{MAX_TEXT_BYTES} bytes of text");
		charge(&mut budget.text, text.len(), &path(), limit)?;
		spend(&mut budget.shapes, 1, self.at)?;
		if arrow {
			// from the edge of the text toward the position
			let from = (left + half.0, middle);
			let (dx, dy) = (p.0 - from.0, p.1 - from.1);
			let far = dx.hypot(dy);
			let out = f64::min(
				(half.0 + ARROW_GAP) / dx.abs(),
				(half.1 + ARROW_GAP) / dy.abs(),
			);
			let on = |t: f64| (from.0 + dx * t, from.1 + dy * t);
			let end = 1.0 - ARROW_GAP / far;
			// a text at its position has no arrow
			if out < end {
				let mut line = vec![on(out), on(end)];
				let head = behead(&mut line, head(1.0));
				spend(&mut budget.shapes, 5, self.at)?;
				let line = line.into_iter().map(Some).collect();
				self.faded(opacity, Shape::Path(line, Stroke { color, width: 1.0 }));
				if let Some(head) = head {
					self.faded(opacity, Shape::Polygon(head, color));
				}
			}
		}
		self.faded(
			opacity,
			Shape::Text(Text {
				x,
				y: middle + MIDDLE * size,
				text: text.into(),
				font,
				size,
				fill: color,
				anchor,
				track: 0.0,
			}),
		);
		Ok(())
	}
}
impl super::Inner {
	fn holds(self, p: Point) -> bool {
		(self.left - 1e-6..=self.right() + 1e-6).contains(&p.0)
			&& (self.top - 1e-6..=self.bottom() + 1e-6).contains(&p.1)
	}
	pub(super) fn clip(self) -> Shape {
		Shape::Clip(Rect {
			x: self.left,
			y: self.top,
			width: self.width,
			height: self.height,
			radius: 0.0,
			fill: None,
			stroke: None,
		})
	}
}
