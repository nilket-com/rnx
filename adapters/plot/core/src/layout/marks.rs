//! From marks on two axes to shapes in a plot.
use super::plan::{Along, Band, Bar, Candles, Cells, Layer, Marks, Paths, Plan, Shown};
use super::{Area, Budget, Measure, Shape, line, radius, spend};
use crate::{Color, Error, Kind, Mark, Rect, Stroke};
use std::collections::BTreeMap;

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
	pub fn area(self) -> Area {
		[self.left, self.top, self.right(), self.bottom()]
	}
}

/// A line may leave the plot by this many plot sides before it is cut. The
/// clip hides the cut.
const BEYOND: f64 = 1.0;
/// A point may be this many plot sides away. Further out, a cut would no
/// longer be exact.
pub(super) const FARTHEST: f64 = 1e9;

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

/// The part of its slot that a candle fills, as in Polariton.
const CANDLE: f64 = 0.7;
/// The width of the wicks and of the outline of a candle.
const WICK: f64 = 1.5;

/// The part of a polygon inside a box, side by side.
pub(super) fn cut(
	mut points: Vec<(f64, f64)>,
	low: (f64, f64),
	high: (f64, f64),
) -> Vec<(f64, f64)> {
	type Of = fn((f64, f64)) -> f64;
	let sides: [(Of, f64, f64); 4] = [
		(|p| p.0, low.0, 1.0),
		(|p| p.0, high.0, -1.0),
		(|p| p.1, low.1, 1.0),
		(|p| p.1, high.1, -1.0),
	];
	for (of, edge, sign) in sides {
		let depth = |p| (of(p) - edge) * sign;
		if points.iter().all(|p| depth(*p) >= 0.0) {
			continue;
		}
		let mut kept = Vec::with_capacity(points.len());
		for i in 0..points.len() {
			let (a, b) = (points[i], points[(i + 1) % points.len()]);
			let (from, to) = (depth(a), depth(b));
			if from >= 0.0 {
				kept.push(a);
			}
			if (from >= 0.0) != (to >= 0.0) {
				let t = from / (from - to);
				kept.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
			}
		}
		points = kept;
	}
	points
}

/// Where the bars or boxes of a band start along their axis, and how thick
/// they are.
struct Slots {
	/// The middle of the band.
	middle: f64,
	cluster: f64,
	slot: f64,
	thick: f64,
}
impl Slots {
	fn start(&self, slot: usize) -> f64 {
		self.middle - self.cluster / 2.0 + (slot as f64 + 0.5) * self.slot - self.thick / 2.0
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

/// The hexagon that holds a point: its place in a row and its row. The rows
/// are 1.5 radii apart, and each starts half a hexagon further to the right
/// than the one above it. The radius divides last, as in Polariton, since the
/// last bit decides about a point on an edge.
pub(crate) fn hexagon(x: f64, y: f64, radius: f64) -> (i32, i32) {
	let across = (3.0f64.sqrt() / 3.0 * x - y / 3.0) / radius;
	let down = (2.0 / 3.0 * y) / radius;
	let third = -across - down;
	let (mut q, mut r) = (across.round_ties_even(), down.round_ties_even());
	let s = third.round_ties_even();
	// the three add up to 0, so the one that was rounded most gives way
	let off = [(q - across).abs(), (r - down).abs(), (s - third).abs()];
	if off[0] >= off[1] && off[0] >= off[2] {
		q = -r - s;
	} else if off[1] >= off[2] {
		r = -q - s;
	}
	(q as i32, r as i32)
}

/// A color between the colors of a ramp, from 0 to 1.
pub(crate) fn ramp(colors: &[Color], part: f64) -> Color {
	let place = part.clamp(0.0, 1.0) * (colors.len() - 1) as f64;
	let from = (place as usize).min(colors.len() - 2);
	between(colors[from], colors[from + 1], place - from as f64)
}
pub(crate) fn between(a: Color, b: Color, part: f64) -> Color {
	Color(std::array::from_fn(|i| {
		let (from, to) = (f64::from(a.0[i]), f64::from(b.0[i]));
		(from + (to - from) * part).round() as u8
	}))
}

/// From the middle of an error bar to the end of its cap.
const CAP: f64 = 4.0;

/// How points look: a radius or a factor of the radius for a size, and a
/// column for the colors in the place of a series.
#[derive(Clone, Copy)]
struct Look<'a> {
	factor: f64,
	size: Option<&'a Shown<'a>>,
	color: Option<&'a Shown<'a>>,
}

/// A point with a name: its place, its radius, and the cell of the name.
pub(crate) struct Named {
	pub at: (f64, f64),
	pub r: f64,
	pub path: String,
	pub text: String,
}

/// The marks of a plan in a plot of some place and size.
pub(crate) struct Draw<'a> {
	pub at: &'a Paths<'a>,
	pub measure: &'a Measure<'a>,
	pub plan: &'a Plan<'a>,
	pub inner: Inner,
	/// One color for each series, or the ramp if the colors show numbers.
	pub colors: &'a [Color],
	/// The page, for a median that is cut out of its box.
	pub paper: Color,
	/// The edge and the median of a violin, the error bar of a bar and the
	/// lines of a waterfall.
	pub ink: Color,
	pub out: Vec<Shape>,
	/// The bars that have a label, also those without length.
	/// Each reaches to the end of its error bar.
	pub labeled: Vec<Rect>,
	/// The segments with a value inside, their values and their colors.
	pub filled: Vec<(Rect, String, Color)>,
	/// The points in sight that have a name.
	pub named: Vec<Named>,
	/// The points in the fullest hexagon.
	pub most: usize,
}
impl Draw<'_> {
	pub fn draw(&mut self, whole: &mut Budget) -> Result<(), Error> {
		let plan = self.plan;
		let mut shapes = plan.shapes.iter().peekable();
		for layer in &plan.layers {
			while let Some(under) = shapes.next_if(|s| s.part < layer.part) {
				self.shapes(under, whole)?;
			}
			let budget = &mut whole.shapes;
			match &layer.marks {
				Marks::Points { rows, series, .. } => self.points(layer, rows, series, budget)?,
				Marks::Bars(_) => self.bars(layer),
				Marks::Candles(candles) => self.candles(candles),
				Marks::Bands(bands) => self.bands(layer, bands, budget)?,
				Marks::Slices(_) | Marks::Stages(_) | Marks::Rings(_) | Marks::Rows(_) => {
					unreachable!("these have no plot between axes")
				}
				Marks::Areas(areas, deep) => self.areas(layer, areas, *deep, budget)?,
				Marks::Boxes(_) => self.boxes(layer),
				Marks::Violins(_) => self.violins(layer),
				Marks::Bins(..) => self.bins(layer),
				Marks::Cells(cells) => self.cells(cells),
			}
		}
		for over in shapes {
			self.shapes(over, whole)?;
		}
		Ok(())
	}
	/// Push a rectangle, unless it has no length.
	fn rect(&mut self, r: Rect) {
		if r.width > 0.0 && r.height > 0.0 {
			self.out.push(Shape::Rect(r));
		}
	}
	fn slots(&self, category: usize, width: f64, gap: f64) -> Slots {
		let (names, along) = if self.plan.upright {
			(&self.plan.x, self.inner.width)
		} else {
			(&self.plan.y, self.inner.height)
		};
		let period = self.plan.period(category);
		let (middle, band) = match (names, period) {
			(_, Some((from, to))) => ((from + to) / 2.0 * along, (to - from) * along),
			(Along::Names(names), _) => {
				let band = along / names.list.len().max(1) as f64;
				((category as f64 + 0.5) * band, band)
			}
			_ => unreachable!("bars stand on names or periods"),
		};
		let cluster = band * (1.0 - gap);
		let slot = cluster / self.plan.slots as f64;
		// many periods can lie between two bars, which are still seen
		let least = if period.is_some() { 1.0 } else { 0.0 };
		Slots {
			middle,
			cluster,
			slot,
			thick: (slot * width).max(least),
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
			}
			| Kind::Waterfall {
				bar_width,
				category_gap,
				..
			},
		) = (&layer.marks, layer.mark.kind)
		else {
			return;
		};
		let (inner, plan) = (self.inner, self.plan);
		let upright = plan.upright;
		let numbers = if upright { &plan.y } else { &plan.x };
		let domain = numbers.domain().expect("a numeric axis");
		for bar in bars.iter().filter(|bar| plan.in_sight(bar.category)) {
			let slots = self.slots(bar.category, bar_width, category_gap);
			let start = slots.start(plan.slot(bar.series));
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
				let end = domain.at(bar.end()).clamp(0.0, 1.0);
				let (low, high) = (low.min(end), high.max(end));
				self.labeled.push(if upright {
					Rect {
						y: inner.bottom() - high * inner.height,
						height: (high - low) * inner.height,
						..r
					}
				} else {
					Rect {
						x: inner.left + low * inner.width,
						width: (high - low) * inner.width,
						..r
					}
				});
			}
			if let Some(text) = &bar.inside {
				self.filled.push((r, text.clone(), color));
			}
			self.rect(r);
			if let Some((low, high)) = bar.error {
				let middle = start + slots.thick / 2.0;
				let ends = [low, high].map(|v| Self::across(plan, inner, v, middle));
				let cap = CAP.min(slots.thick / 4.0);
				self.error(ends, upright, cap, self.ink, 1.0);
			}
		}
		if matches!(layer.mark.kind, Kind::Waterfall { .. }) {
			// the total goes on from each bar to the next one
			for pair in bars.windows(2) {
				let slots = |bar: &Bar| self.slots(bar.category, bar_width, category_gap);
				let [a, b] = [&pair[0], &pair[1]].map(slots);
				let from = Self::across(plan, inner, pair[0].value, a.start(0) + a.thick);
				let to = Self::across(plan, inner, pair[0].value, b.start(0));
				self.out
					.push(line(from.0, from.1, to.0, to.1, self.ink, 1.0));
			}
		}
	}
	/// A line between two ends, with a cap across each of them.
	fn error(&mut self, ends: [(f64, f64); 2], upright: bool, cap: f64, color: Color, bold: f64) {
		let across =
			|(x, y): (f64, f64), by: f64| Some(if upright { (x + by, y) } else { (x, y + by) });
		let [a, b] = ends;
		let points = vec![
			across(a, -cap),
			across(a, cap),
			None,
			Some(a),
			Some(b),
			None,
			across(b, -cap),
			across(b, cap),
		];
		let width = 1.5 * bold;
		self.out.push(Shape::Path(points, Stroke { color, width }));
	}
	/// The error bars of one series of points, where they can be seen.
	fn errors(&mut self, layer: &Layer, series: usize) {
		let Marks::Points {
			rows,
			errors,
			color,
			..
		} = &layer.marks
		else {
			return;
		};
		let (inner, plan) = (self.inner, self.plan);
		let upright = matches!(plan.y, Along::Numbers(_));
		let bold = if plan.focus[series] { 1.6 } else { 1.0 };
		for (row, (point, error)) in rows.iter().zip(errors).enumerate() {
			let ((s, Some((x, y))), Some((low, high))) = (point, error) else {
				continue;
			};
			let place = if upright {
				plan.x.at(*x)
			} else {
				plan.y.up(*y)
			};
			if *s != series || !(-0.5..=1.5).contains(&place) {
				continue;
			}
			let ends = [*low, *high].map(|v| {
				if upright {
					let v = plan.y.at(v).clamp(-1.0, 2.0);
					(
						inner.left + place * inner.width,
						inner.bottom() - v * inner.height,
					)
				} else {
					let v = plan.x.at(v).clamp(-1.0, 2.0);
					(
						inner.left + v * inner.width,
						inner.bottom() - place * inner.height,
					)
				}
			});
			let color = match color {
				Some(color) => ramp(self.colors, color.part(row)),
				None => self.colors[series],
			};
			self.error(ends, upright, CAP, color, bold);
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
		let plan = self.plan;
		let upright = plan.upright;
		let numbers = if upright { &plan.y } else { &plan.x };
		let inner = self.inner;
		let point = |value: f64, across: f64| Self::across(plan, inner, value, across);
		let stroke = |from: (f64, f64), to: (f64, f64), color, width| {
			line(from.0, from.1, to.0, to.1, color, width)
		};
		for (category, series, b) in boxes {
			let slots = self.slots(*category, bar_width, category_gap);
			let (start, thick) = (slots.start(plan.slot(*series)), slots.thick);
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

	/// A point at a value, and across from the start of the band.
	fn across(plan: &Plan, inner: Inner, value: f64, across: f64) -> (f64, f64) {
		if plan.upright {
			let v = plan.y.at(value).clamp(-1.0, 2.0);
			(inner.left + across, inner.bottom() - v * inner.height)
		} else {
			let v = plan.x.at(value).clamp(-1.0, 2.0);
			(inner.left + v * inner.width, inner.top + across)
		}
	}

	fn violins(&mut self, layer: &Layer) {
		let (
			Marks::Violins(violins),
			Kind::Violin {
				bar_width,
				category_gap,
			},
		) = (&layer.marks, layer.mark.kind)
		else {
			return;
		};
		let (inner, plan) = (self.inner, self.plan);
		// one scale for the figure, so that all widths can be compared
		let all = plan.layers.iter().filter_map(|l| match &l.marks {
			Marks::Violins(violins) => Some(violins),
			_ => None,
		});
		let peak = all.flatten().map(|v| v.2.peak()).fold(0.0, f64::max);
		for (category, series, density) in violins {
			let slots = self.slots(*category, bar_width, category_gap);
			let half = slots.thick / 2.0;
			let middle = slots.start(plan.slot(*series)) + half;
			let point = |value: f64, side: f64| Self::across(plan, inner, value, middle + side);
			let curve = &density.curve;
			// values without a spread have no area, but they are there
			let mut reach = half / 2.0;
			if !curve.is_empty() {
				reach = half * (density.at_median / peak);
				let side = |sign: f64| {
					move |(value, d): &(f64, f64)| point(*value, sign * half * (d / peak))
				};
				let mut points: Vec<_> = curve.iter().map(side(-1.0)).collect();
				points.extend(curve.iter().rev().map(side(1.0)));
				let around = points.iter().chain(points.first());
				let edge = around.map(|p| Some(*p)).collect();
				self.out.push(Shape::Polygon(points, self.colors[*series]));
				self.out.push(Shape::Path(
					edge,
					Stroke {
						color: self.ink,
						width: 2.5,
					},
				));
			}
			let (a, b) = (point(density.median, -reach), point(density.median, reach));
			self.out.push(line(a.0, a.1, b.0, b.1, self.ink, 4.0));
		}
	}

	/// The first column is on the left and the first row at the top.
	fn cells(&mut self, cells: &Cells) {
		let (inner, plan) = (self.inner, self.plan);
		let count = |along: &Along| match along {
			Along::Names(names) => names.list.len().max(1) as f64,
			Along::Numbers(_) => unreachable!("cells stand on names"),
		};
		let width = inner.width / count(&plan.x);
		let height = inner.height / count(&plan.y);
		// it hides the seam between two neighbors, and leaves them their color
		let edge = (width.min(height) / 8.0).min(1.0);
		for (x, y, value) in &cells.list {
			let color = ramp(self.colors, cells.span.part(*value));
			self.rect(Rect {
				stroke: Some(Stroke {
					color: between(color, Color([0; 3]), 0.1),
					width: edge,
				}),
				..filled(
					inner.left + *x as f64 * width,
					inner.top + *y as f64 * height,
					width,
					height,
					color,
				)
			});
		}
	}

	/// Count the points of the plot in hexagons. The first has its center in
	/// the left upper corner.
	fn hexagons(
		&mut self,
		rows: &[(usize, Option<(f64, f64)>)],
		radius: f64,
		budget: &mut usize,
	) -> Result<(), Error> {
		let (inner, plan) = (self.inner, self.plan);
		let mut counts: BTreeMap<(i32, i32), usize> = BTreeMap::new();
		for (x, y) in rows.iter().filter_map(|p| p.1) {
			let (x, y) = (plan.x.at(x), plan.y.at(y));
			if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
				let cell = hexagon(x * inner.width, (1.0 - y) * inner.height, radius);
				*counts.entry(cell).or_default() += 1;
			}
		}
		self.most = counts.values().copied().max().unwrap_or(0);
		// the corners, and an edge that ends where it starts
		spend(budget, 13 * counts.len(), self.at)?;
		let corners: [(f64, f64); 6] = std::array::from_fn(|i| {
			let angle = (60.0 * i as f64 - 30.0).to_radians();
			(radius * angle.cos(), radius * angle.sin())
		});
		for ((q, r), n) in counts {
			let x = inner.left + radius * 3.0f64.sqrt() * (f64::from(q) + f64::from(r) / 2.0);
			let y = inner.top + radius * 1.5 * f64::from(r);
			let points = corners.map(|c| (x + c.0, y + c.1)).to_vec();
			let color = ramp(self.colors, n as f64 / self.most as f64);
			let around = points.iter().chain(points.first());
			let edge = around.map(|p| Some(*p)).collect();
			self.out.push(Shape::Polygon(points, color));
			// it hides the seam between two neighbors
			self.out.push(Shape::Path(
				edge,
				Stroke {
					color: between(color, Color([0; 3]), 0.1),
					width: 0.5,
				},
			));
		}
		Ok(())
	}

	/// The points of one series, where any part of them can be seen.
	fn circles(
		&mut self,
		rows: &[(usize, Option<(f64, f64)>)],
		series: usize,
		look: Look,
		budget: &mut usize,
	) -> Result<(), Error> {
		let inner = self.inner;
		let shape = if self.plan.markers { series } else { 0 };
		let focus = if self.plan.focus[series] { 1.3 } else { 1.0 };
		for (row, p) in rows.iter().enumerate().filter(|(_, p)| p.0 == series) {
			let Some(p) = p.1 else {
				continue;
			};
			let (x, y) = self.place(p);
			// a size is a number, so a focus leaves it as it is
			let r = match look.size {
				Some(size) => look.factor * radius(size.part(row)),
				None => focus * look.factor,
			};
			if x + r >= inner.left
				&& x - r <= inner.right()
				&& y + r >= inner.top
				&& y - r <= inner.bottom()
			{
				let color = match look.color {
					Some(color) => ramp(self.colors, color.part(row)),
					None => self.colors[series],
				};
				if look.size.is_some() {
					self.out.push(Shape::Bubble(x, y, r, color));
					continue;
				}
				let marker = marker(shape, x, y, r, color);
				if let Shape::Polygon(points, _) = &marker {
					spend(budget, points.len(), self.at)?;
				}
				self.out.push(marker);
			}
		}
		Ok(())
	}
	/// Note each point with a name whose middle is in the plot.
	fn names(
		&mut self,
		rows: &[(usize, Option<(f64, f64)>)],
		names: &[Option<String>],
		column: &str,
		look: Look,
	) {
		let inner = self.inner;
		for (row, (point, name)) in rows.iter().zip(names).enumerate() {
			let ((series, Some(p)), Some(name)) = (point, name) else {
				continue;
			};
			let at = self.place(*p);
			let sight = (inner.left..=inner.right()).contains(&at.0)
				&& (inner.top..=inner.bottom()).contains(&at.1);
			if !sight || name.is_empty() {
				continue;
			}
			let r = match look.size {
				Some(size) => look.factor * radius(size.part(row)),
				None if self.plan.focus[*series] => 1.3 * look.factor,
				None => look.factor,
			};
			self.named.push(Named {
				at,
				r,
				path: self.at.cell(column, row),
				text: name.clone(),
			});
		}
	}
	/// The way of a line through its points, which are cut far outside the
	/// plot.
	fn route(
		&self,
		[x, y]: [&str; 2],
		points: impl Iterator<Item = (usize, Option<(f64, f64)>)>,
		budget: &mut usize,
	) -> Result<Vec<Option<(f64, f64)>>, Error> {
		let plan = self.plan;
		let points = points.map(|(row, p)| {
			let Some(p) = p else {
				return Ok(None);
			};
			for (column, far) in [(x, plan.x.at(p.0)), (y, plan.y.up(p.1))] {
				if far.is_nan() || far.abs() > FARTHEST {
					return Err(Error::new(
						self.at.cell(column, row),
						"is too far outside the bounds of its axis",
					));
				}
			}
			Ok(Some(self.place(p)))
		});
		self.trace(points, budget)
	}
	/// The same for points of the page.
	pub(super) fn trace(
		&self,
		points: impl Iterator<Item = Result<Option<(f64, f64)>, Error>>,
		budget: &mut usize,
	) -> Result<Vec<Option<(f64, f64)>>, Error> {
		let (low, high) = self.around();
		let mut path: Vec<Option<(f64, f64)>> = Vec::new();
		let mut last: Option<(f64, f64)> = None;
		for p in points {
			let Some(b) = p? else {
				path.push(None);
				last = None;
				continue;
			};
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
		Ok(path)
	}
	/// The plot and a side of it more in each direction.
	pub(super) fn around(&self) -> ((f64, f64), (f64, f64)) {
		let inner = self.inner;
		let margin = (inner.width * BEYOND, inner.height * BEYOND);
		(
			(inner.left - margin.0, inner.top - margin.1),
			(inner.right() + margin.0, inner.bottom() + margin.1),
		)
	}
	/// The upper side of an area and back along the lower one.
	fn outline(&self, band: &Band, [x, lower, upper]: [&str; 3]) -> Result<Vec<(f64, f64)>, Error> {
		// this checks that no place is too far away for a cut
		for (i, column) in [(0, lower), (1, upper)] {
			self.route([x, column], band.side(i), &mut { usize::MAX })?;
		}
		let above = band.rows.iter().map(|r| self.place((r.1, r.2[1])));
		let below = band.rows.iter().rev().map(|r| self.place((r.1, r.2[0])));
		let (low, high) = self.around();
		Ok(cut(above.chain(below).collect(), low, high))
	}
	/// Areas on each other, with a line of the paper between them.
	fn areas(
		&mut self,
		layer: &Layer,
		areas: &[Band],
		deep: usize,
		budget: &mut usize,
	) -> Result<(), Error> {
		let (x, y) = (&layer.mark.x, &layer.mark.y);
		for area in areas.iter().filter(|a| a.rows.len() > 1) {
			let outline = self.outline(area, [x, y, y])?;
			if outline.len() > 2 {
				let color = self.colors[area.series];
				self.out.push(Shape::Polygon(outline, color));
			}
		}
		for piece in areas.chunks(deep.max(1)) {
			let Some((top, parts)) = piece.split_last() else {
				continue;
			};
			for area in parts {
				let pairs = || area.rows.windows(2).zip(top.rows.windows(2));
				// no line where nothing lies on this one
				let covered: Vec<bool> = pairs()
					.map(|(own, top)| own.iter().zip(top).any(|(a, b)| b.2[1] > a.2[1]))
					.collect();
				let mut points = Vec::new();
				for (i, (row, at)) in area.side(1).enumerate() {
					let before = i > 0 && covered[i - 1];
					let after = covered.get(i).copied().unwrap_or(false);
					if after && !before && !points.is_empty() {
						points.push((row, None));
					}
					if before || after {
						points.push((row, at));
					}
				}
				if points.is_empty() {
					continue;
				}
				let path = self.route([x, y], points.into_iter(), budget)?;
				let (color, width) = (self.paper, 1.0);
				self.out.push(Shape::Path(path, Stroke { color, width }));
			}
		}
		Ok(())
	}
	/// Areas that others are seen through, and the lines in them.
	fn bands(&mut self, layer: &Layer, bands: &[Band], budget: &mut usize) -> Result<(), Error> {
		let mark = layer.mark;
		let lower = mark.lower.as_deref().unwrap_or_default();
		let mut order: Vec<&Band> = bands.iter().filter(|b| b.rows.len() > 1).collect();
		order.sort_by_key(|b| (self.plan.focus[b.series], b.series));
		for band in order {
			let color = self.colors[band.series];
			let area = self.outline(band, [&mark.x, lower, &mark.y])?;
			if area.len() > 2 {
				self.out.push(Shape::Area(area, color));
			}
			if let Some(middle) = &mark.middle {
				let path = self.route([&mark.x, middle], band.side(2), budget)?;
				let bold = if self.plan.focus[band.series] {
					1.6
				} else {
					1.0
				};
				let width = 2.5 * bold;
				self.out.push(Shape::Path(path, Stroke { color, width }));
			}
		}
		Ok(())
	}
	/// A body is hollow where the number rises and filled where it falls, so
	/// no color is needed to tell them apart.
	fn candles(&mut self, candles: &Candles) {
		let (inner, plan) = (self.inner, self.plan);
		let color = self.colors[candles.series];
		let half = candles.apart / 2.0 * CANDLE;
		for (x, prices) in &candles.rows {
			// bounds can leave an end so far away that its place is not finite
			let place = |v: f64| {
				let at = plan.x.at(v.clamp(-f64::MAX, f64::MAX));
				inner.left + at.clamp(-BEYOND, 1.0 + BEYOND) * inner.width
			};
			let (from, to) = (place(x - half), place(x + half));
			let wide = (to - from).max(1.0);
			let left = (from + to - wide) / 2.0;
			if left > inner.right() || left + wide < inner.left {
				continue;
			}
			let middle = place(*x);
			let [open, high, low, close] = prices
				.map(|v| inner.bottom() - plan.y.at(v).clamp(-BEYOND, 1.0 + BEYOND) * inner.height);
			let level = prices[0] == prices[3];
			let (mut top, mut bottom) = (open.min(close), open.max(close));
			if !level && bottom - top < 1.0 {
				let center = (top + bottom) / 2.0;
				(top, bottom) = (center - 0.5, center + 0.5);
			}
			for (a, b) in [(high, top), (bottom, low)] {
				if b > a {
					self.out
						.push(line(middle, a, middle, b, color, WICK.min(wide)));
				}
			}
			if level {
				self.out
					.push(line(left, open, left + wide, open, color, WICK));
				continue;
			}
			let body = filled(left, top, wide, bottom - top, color);
			// an outline that would meet itself is a filled body
			let hollow = prices[3] > prices[0] && wide.min(bottom - top) > 2.0 * WICK;
			self.rect(if hollow {
				Rect {
					x: left + WICK / 2.0,
					y: top + WICK / 2.0,
					width: wide - WICK,
					height: bottom - top - WICK,
					radius: 0.0,
					fill: None,
					stroke: Some(Stroke { color, width: WICK }),
				}
			} else {
				body
			});
		}
	}
	/// The line with the least squares of the distances along y, from the
	/// first to the last x of a series. It is computed from the places in the
	/// plot, so it is straight on a logarithmic axis too.
	fn trend(
		&mut self,
		mark: &Mark,
		rows: &[(usize, Option<(f64, f64)>)],
		series: usize,
		colored: bool,
		budget: &mut usize,
	) -> Result<(), Error> {
		let (inner, plan) = (self.inner, self.plan);
		let mut points = Vec::new();
		for (row, p) in rows.iter().enumerate().filter(|(_, p)| p.0 == series) {
			let Some(p) = p.1 else {
				continue;
			};
			let place = (plan.x.at(p.0), plan.y.at(p.1));
			for (column, far) in [(&mark.x, place.0), (&mark.y, place.1)] {
				if far.is_nan() || far.abs() > FARTHEST {
					return Err(Error::new(
						self.at.cell(column, row),
						"is too far outside the bounds of its axis",
					));
				}
			}
			points.push(place);
		}
		let first = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
		let last = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
		// points at one x have no slope
		if first >= last {
			return Ok(());
		}
		let n = points.len() as f64;
		let mean = |of: fn(&(f64, f64)) -> f64| points.iter().map(of).sum::<f64>() / n;
		let middle = (mean(|p| p.0), mean(|p| p.1));
		// in parts of the whole width, so that no square is lost
		let wide = last - first;
		let (mut across, mut both) = (0.0, 0.0);
		for p in &points {
			let x = (p.0 - middle.0) / wide;
			across += x * x;
			both += x * (p.1 - middle.1);
		}
		let slope = both / across;
		let at = |x: f64| {
			let y = middle.1 + slope * ((x - middle.0) / wide);
			(
				inner.left + x * inner.width,
				inner.bottom() - y * inner.height,
			)
		};
		let (a, b) = (at(first), at(last));
		let (low, high) = self.around();
		let Some((from, to)) = inside(a, b, low, high) else {
			return Ok(());
		};
		spend(budget, 1, self.at)?;
		let on = |t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
		let (a, b) = (on(from), on(to));
		let color = if colored {
			self.ink
		} else {
			self.colors[series]
		};
		let width = 2.0 * if plan.focus[series] { 1.6 } else { 1.0 };
		self.out.push(line(a.0, a.1, b.0, b.1, color, width));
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
		let mark = layer.mark;
		let (stroke_width, point_size) = match mark.kind {
			Kind::Scatter { point_size } | Kind::Bubble { point_size } => {
				let Marks::Points {
					size, color, names, ..
				} = &layer.marks
				else {
					unreachable!("a scatter has points")
				};
				let look = Look {
					factor: point_size * if size.is_some() { 1.0 } else { 3.0 },
					size: size.as_ref(),
					color: color.as_ref(),
				};
				for s in self.order(series) {
					self.errors(layer, s);
					self.circles(rows, s, look, budget)?;
					if mark.trend {
						self.trend(mark, rows, s, color.is_some(), budget)?;
					}
				}
				if let Some((column, names)) = names {
					self.names(rows, names, column, look);
				}
				return Ok(());
			}
			Kind::Hexbin { radius } => return self.hexagons(rows, radius, budget),
			Kind::Line {
				stroke_width,
				point_size,
			} => (stroke_width, point_size),
			_ => unreachable!("points belong to a line, a scatter, a bubble or a hexbin"),
		};
		for s in self.order(series) {
			self.errors(layer, s);
			let points = rows.iter().enumerate().filter(|(_, p)| p.0 == s);
			let points = points.map(|(row, p)| (row, p.1));
			let path = self.route([&mark.x, &mark.y], points, budget)?;
			self.out.push(Shape::Path(
				path,
				Stroke {
					color: self.colors[s],
					width: 2.0 * stroke_width * if self.plan.focus[s] { 1.6 } else { 1.0 },
				},
			));
			if let Some(size) = point_size {
				spend(budget, rows.iter().filter(|p| p.0 == s).count(), self.at)?;
				let look = Look {
					factor: 3.0 * size,
					size: None,
					color: None,
				};
				self.circles(rows, s, look, budget)?;
			}
		}
		Ok(())
	}
}
