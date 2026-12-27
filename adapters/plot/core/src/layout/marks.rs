//! From marks on two axes to shapes in a plot.
use super::plan::{Layer, Marks, Paths, Plan};
use super::{Shape, line, spend};
use crate::{Color, Error, Kind, Rect, Stroke};

/// The inner rectangle, where the marks are.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Inner {
	pub left: f64,
	pub top: f64,
	pub width: f64,
	pub height: f64,
}
impl Inner {
	pub fn right(self) -> f64 {
		self.left + self.width
	}
	pub fn bottom(self) -> f64 {
		self.top + self.height
	}
}

/// A line may leave the plot by this many plot sides before it is cut. The
/// clip hides the cut.
const BEYOND: f64 = 1.0;
/// A point may be this many plot sides away. Further out, a cut would no
/// longer be exact.
const FARTHEST: f64 = 1e9;

/// The part of a segment inside a box, as two fractions of its length.
fn inside(a: (f64, f64), b: (f64, f64), low: (f64, f64), high: (f64, f64)) -> Option<(f64, f64)> {
	let (mut from, mut to) = (0.0f64, 1.0f64);
	for (a, b, low, high) in [(a.0, b.0, low.0, high.0), (a.1, b.1, low.1, high.1)] {
		let d = b - a;
		if d == 0.0 {
			if a < low || a > high {
				return None;
			}
			continue;
		}
		let (enter, leave) = ((low - a) / d, (high - a) / d);
		from = from.max(enter.min(leave));
		to = to.min(enter.max(leave));
	}
	(from <= to).then_some((from, to))
}

/// Where a bar or a box starts along the axis of names, and how thick it is.
struct Slots {
	band: f64,
	cluster: f64,
	slot: f64,
	thick: f64,
}
impl Slots {
	fn start(&self, category: usize, slot: usize) -> f64 {
		(category as f64 + 0.5) * self.band - self.cluster / 2.0 + (slot as f64 + 0.5) * self.slot
			- self.thick / 2.0
	}
}

/// The point of a series: a circle, or the shape of that number. All shapes
/// have about the area of a circle with this radius.
pub(crate) fn marker(shape: usize, x: f64, y: f64, r: f64, color: Color) -> Shape {
	let (a, b) = (0.42 * r, 1.25 * r);
	let plus = [
		(-a, -b),
		(a, -b),
		(a, -a),
		(b, -a),
		(b, a),
		(a, a),
		(a, b),
		(-a, b),
		(-a, a),
		(-b, a),
		(-b, -a),
		(-a, -a),
	];
	let (tip, base, side) = (1.3 * r, 0.8 * r, 1.25 * r);
	let half = 0.89 * r;
	let turn = std::f64::consts::FRAC_1_SQRT_2;
	let points: Vec<(f64, f64)> = match shape {
		1 => vec![(-half, -half), (half, -half), (half, half), (-half, half)],
		2 => vec![(0.0, -b), (b, 0.0), (0.0, b), (-b, 0.0)],
		3 => vec![(0.0, -tip), (side, base), (-side, base)],
		4 => vec![(0.0, tip), (side, -base), (-side, -base)],
		5 => plus.to_vec(),
		6 => plus
			.iter()
			.map(|(x, y)| ((x - y) * turn, (x + y) * turn))
			.collect(),
		7 => vec![(-tip, 0.0), (base, -side), (base, side)],
		_ => return Shape::Circle(x, y, r, color),
	};
	let points = points.into_iter().map(|p| (x + p.0, y + p.1)).collect();
	Shape::Polygon(points, color)
}

fn filled(x: f64, y: f64, width: f64, height: f64, color: Color) -> Rect {
	Rect {
		x,
		y,
		width,
		height,
		radius: 0.0,
		fill: Some(color),
		stroke: None,
	}
}

/// The marks of a plan in a plot of some place and size.
pub(crate) struct Draw<'a> {
	pub at: &'a Paths<'a>,
	pub plan: &'a Plan<'a>,
	pub inner: Inner,
	pub colors: &'a [Color],
	/// The page, for a median that is cut out of its box.
	pub paper: Color,
	pub out: Vec<Shape>,
	/// The bars that have a label, also those without length.
	pub labeled: Vec<Rect>,
}
impl Draw<'_> {
	pub fn draw(&mut self, budget: &mut usize) -> Result<(), Error> {
		let plan = self.plan;
		for layer in &plan.layers {
			match &layer.marks {
				Marks::Points { rows, series } => self.points(layer, rows, series, budget)?,
				Marks::Bars(_) => self.bars(layer),
				Marks::Boxes(_) => self.boxes(layer),
				Marks::Bins(..) => self.bins(layer),
			}
		}
		Ok(())
	}
	/// Push a rectangle, unless it has no length.
	fn rect(&mut self, r: Rect) {
		if r.width > 0.0 && r.height > 0.0 {
			self.out.push(Shape::Rect(r));
		}
	}
	fn slots(&self, width: f64, gap: f64) -> Slots {
		let (names, along) = if self.plan.upright() {
			(&self.plan.x, self.inner.width)
		} else {
			(&self.plan.y, self.inner.height)
		};
		let super::plan::Along::Names(names) = names else {
			unreachable!("bars stand on names")
		};
		let band = along / names.list.len().max(1) as f64;
		let cluster = band * (1.0 - gap);
		let slot = cluster / self.plan.slots as f64;
		Slots {
			band,
			cluster,
			slot,
			thick: slot * width,
		}
	}

	fn bins(&mut self, layer: &Layer) {
		let Marks::Bins(bins, series) = &layer.marks else {
			return;
		};
		let (inner, plan) = (self.inner, self.plan);
		let base = plan.y.domain().expect("counts").base();
		for (edges, n) in bins.edges.windows(2).zip(&bins.counts) {
			let [from, to] = [edges[0], edges[1]]
				.map(|e| inner.left + plan.x.at(e).clamp(-1.0, 2.0) * inner.width);
			// a gap between bins that are wide enough for one
			let gap = if to - from >= 4.0 { 0.5 } else { 0.0 };
			let [low, high] =
				[base, (*n as f64).max(base)].map(|v| plan.y.at(v).clamp(0.0, 1.0) * inner.height);
			self.rect(filled(
				from + gap,
				inner.bottom() - high,
				to - from - 2.0 * gap,
				high - low,
				self.colors[*series],
			));
		}
	}

	fn bars(&mut self, layer: &Layer) {
		let (
			Marks::Bars(bars),
			Kind::Bar {
				bar_width,
				category_gap,
				..
			},
		) = (&layer.marks, layer.mark.kind)
		else {
			return;
		};
		let (inner, plan) = (self.inner, self.plan);
		let upright = plan.upright();
		let slots = self.slots(bar_width, category_gap);
		let numbers = if upright { &plan.y } else { &plan.x };
		let domain = numbers.domain().expect("a numeric axis");
		for bar in bars {
			let start = slots.start(bar.category, plan.slot(bar.series));
			// a bar is cut exactly at an edge of the plot
			let (a, b) = (domain.at(bar.start), domain.at(bar.value));
			let (low, high) = (a.min(b).clamp(0.0, 1.0), a.max(b).clamp(0.0, 1.0));
			let color = self.colors[bar.series];
			let r = if upright {
				filled(
					inner.left + start,
					inner.bottom() - high * inner.height,
					slots.thick,
					(high - low) * inner.height,
					color,
				)
			} else {
				filled(
					inner.left + low * inner.width,
					inner.top + start,
					(high - low) * inner.width,
					slots.thick,
					color,
				)
			};
			if bar.label.is_some() {
				self.labeled.push(r);
			}
			self.rect(r);
		}
	}

	fn boxes(&mut self, layer: &Layer) {
		let (
			Marks::Boxes(boxes),
			Kind::Box {
				bar_width,
				category_gap,
			},
		) = (&layer.marks, layer.mark.kind)
		else {
			return;
		};
		let (inner, plan) = (self.inner, self.plan);
		let upright = plan.upright();
		let slots = self.slots(bar_width, category_gap);
		let thick = slots.thick;
		let numbers = if upright { &plan.y } else { &plan.x };
		// a point at a value, and across from the start of the band
		let point = |value: f64, across: f64| {
			let v = numbers.at(value).clamp(-1.0, 2.0);
			if upright {
				(inner.left + across, inner.bottom() - v * inner.height)
			} else {
				(inner.left + v * inner.width, inner.top + across)
			}
		};
		let stroke = |from: (f64, f64), to: (f64, f64), color, width| {
			line(from.0, from.1, to.0, to.1, color, width)
		};
		for (category, series, b) in boxes {
			let start = slots.start(*category, plan.slot(*series));
			let middle = start + thick / 2.0;
			let color = self.colors[*series];
			let [q1, q2, q3] = b.quartiles;
			let whiskers = [(b.low, q1), (q3, b.high)];
			for (from, to) in whiskers {
				self.out
					.push(stroke(point(from, middle), point(to, middle), color, 1.5));
			}
			let (one, two) = (point(q1, start), point(q3, start + thick));
			let (width, height) = ((two.0 - one.0).abs(), (two.1 - one.1).abs());
			self.rect(filled(
				one.0.min(two.0),
				one.1.min(two.1),
				width,
				height,
				color,
			));
			// in a box that is too thin, the median would hide the box
			let thin = if upright { height } else { width } < 4.0;
			let ink = if thin { color } else { self.paper };
			self.out
				.push(stroke(point(q2, start), point(q2, start + thick), ink, 2.0));
			for v in &b.outliers {
				if (-0.5..=1.5).contains(&numbers.at(*v)) {
					let (x, y) = point(*v, middle);
					self.out.push(Shape::Circle(x, y, 2.5, color));
				}
			}
		}
	}

	/// The points of one series, where any part of them can be seen.
	fn circles(
		&mut self,
		rows: &[(usize, Option<(f64, f64)>)],
		series: usize,
		r: f64,
		budget: &mut usize,
	) -> Result<(), Error> {
		let inner = self.inner;
		let shape = if self.plan.markers { series } else { 0 };
		let r = if self.plan.focus[series] { 1.3 * r } else { r };
		for p in rows.iter().filter(|p| p.0 == series).filter_map(|p| p.1) {
			let (x, y) = self.place(p);
			if x + r >= inner.left
				&& x - r <= inner.right()
				&& y + r >= inner.top
				&& y - r <= inner.bottom()
			{
				let marker = marker(shape, x, y, r, self.colors[series]);
				if let Shape::Polygon(points, _) = &marker {
					spend(budget, points.len(), self.at)?;
				}
				self.out.push(marker);
			}
		}
		Ok(())
	}
	/// The series of a mark, with those in focus last.
	fn order(&self, series: &[usize]) -> Vec<usize> {
		let mut order = series.to_vec();
		order.sort_by_key(|s| self.plan.focus[*s]);
		order
	}
	fn place(&self, p: (f64, f64)) -> (f64, f64) {
		(
			self.inner.left + self.plan.x.at(p.0) * self.inner.width,
			self.inner.bottom() - self.plan.y.up(p.1) * self.inner.height,
		)
	}

	fn points(
		&mut self,
		layer: &Layer,
		rows: &[(usize, Option<(f64, f64)>)],
		series: &[usize],
		budget: &mut usize,
	) -> Result<(), Error> {
		let (inner, plan, mark) = (self.inner, self.plan, layer.mark);
		let (stroke_width, point_size) = match mark.kind {
			Kind::Scatter { point_size } => {
				for s in self.order(series) {
					self.circles(rows, s, 3.0 * point_size, budget)?;
				}
				return Ok(());
			}
			Kind::Line {
				stroke_width,
				point_size,
			} => (stroke_width, point_size),
			_ => unreachable!("points belong to a line or a scatter"),
		};
		let margin = (inner.width * BEYOND, inner.height * BEYOND);
		let low = (inner.left - margin.0, inner.top - margin.1);
		let high = (inner.right() + margin.0, inner.bottom() + margin.1);
		for s in self.order(series) {
			let mut path: Vec<Option<(f64, f64)>> = Vec::new();
			let mut last: Option<(f64, f64)> = None;
			for (row, p) in rows.iter().enumerate().filter(|(_, p)| p.0 == s) {
				let Some(p) = p.1 else {
					path.push(None);
					last = None;
					continue;
				};
				for (column, far) in [(&mark.x, plan.x.at(p.0)), (&mark.y, plan.y.up(p.1))] {
					if far.is_nan() || far.abs() > FARTHEST {
						return Err(Error::new(
							self.at.cell(column, row),
							"is too far outside the bounds of its axis",
						));
					}
				}
				let b = self.place(p);
				match last {
					None => path.push(Some(b)),
					Some(a) => match inside(a, b, low, high) {
						Some((from, to)) => {
							let on = |t: f64| Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
							if from > 0.0 {
								// each row paid for one vertex, and this is a second one
								spend(budget, 1, self.at)?;
								path.push(None);
								path.push(on(from));
							}
							path.push(if to < 1.0 { on(to) } else { Some(b) });
							if to < 1.0 {
								path.push(None);
							}
						}
						None => path.push(None),
					},
				}
				last = Some(b);
			}
			self.out.push(Shape::Path(
				path,
				Stroke {
					color: self.colors[s],
					width: 2.0 * stroke_width * if self.plan.focus[s] { 1.6 } else { 1.0 },
				},
			));
			if let Some(size) = point_size {
				spend(budget, rows.iter().filter(|p| p.0 == s).count(), self.at)?;
				self.circles(rows, s, 3.0 * size, budget)?;
			}
		}
		Ok(())
	}
}
