//! ADR 0508, Controls 1 to 4, for the core.
mod area;
mod band;
mod bubble;
mod candles;
mod dial;
mod error_bars;
mod funnel;
mod heatmap;
mod hexbin;
mod order;
mod periods;
mod pie;
mod point_names;
mod range_bars;
mod shapes;
mod stack;
mod times;
mod violin;
mod waterfall;
mod wide;
use super::*;
use crate::{Column, Item, Legend, Mark, Page, Rule, Scale, Values};

const SQUARE: Inner = Inner {
	left: 0.0,
	top: 0.0,
	width: 440.0,
	height: 440.0,
};
const LINE: Kind = Kind::Line {
	stroke_width: 1.0,
	point_size: None,
};
const SCATTER: Kind = Kind::Scatter { point_size: 1.0 };
const BAR: Kind = Kind::Bar {
	stacked: false,
	inside: None,
	percent: false,
	bar_width: 0.9,
	category_gap: 0.0,
	labels: None,
};

fn title(text: impl Into<String>) -> Part {
	Part::Title(Title {
		text: text.into(),
		font_size: 16.0,
	})
}
fn nums(name: &str, v: &[f64]) -> Column {
	Column {
		name: name.into(),
		values: Values::Numbers(v.iter().map(|v| Some(*v)).collect()),
	}
}
fn strs(name: &str, v: &[&str]) -> Column {
	Column {
		name: name.into(),
		values: Values::Strings(v.iter().map(|v| Some(v.to_string())).collect()),
	}
}
fn chart(kind: Kind, series: Option<&str>, data: Vec<Column>) -> Chart {
	Chart {
		x: 0.0,
		y: 0.0,
		width: 400.0,
		height: 300.0,
		data,
		figure: vec![Part::Mark(Mark {
			kind,
			x: "x".into(),
			y: "y".into(),
			series: series.map(Into::into),
			value: None,
			size: None,
			error: None,
			from: None,
			every: None,
			totals: Vec::new(),
			lower: None,
			middle: None,
			body: None,
			names: None,
			trend: false,
			columns: Vec::new(),
			maximum: None,
		})],
	}
}
fn marks(chart: &Chart, inner: Inner) -> Result<Vec<Shape>, Error> {
	let at = Paths { item: 0, chart };
	let parts = parts(&at)?;
	let plan = plan(&at, &parts, &mut Budget::new(0, 0))?;
	let fonts = Fonts::new(&[]).unwrap();
	let mut draw = Draw {
		measure: &Measure { fonts: &fonts },
		at: &at,
		plan: &plan,
		inner,
		colors: &ON_LIGHT,
		paper: color(0xffffff),
		ink: color(0x191919),
		out: Vec::new(),
		labeled: Vec::new(),
		filled: Vec::new(),
		named: Vec::new(),
		most: 0,
	};
	draw.draw(&mut Budget::new(0, 0))?;
	Ok(draw.out)
}
fn whole(chart: &Chart) -> Result<Vec<Shape>, Error> {
	layout(
		0,
		chart,
		color(0xffffff),
		&Fonts::new(&[]).unwrap(),
		&mut Budget::new(0, 0),
	)
}
fn error(chart: &Chart) -> (String, String) {
	let e = whole(chart).expect_err("an error");
	(e.path, e.message)
}
fn path(chart: &Chart) -> String {
	error(chart).0
}
fn near(a: f64, b: f64) {
	assert!((a - b).abs() < 0.001, "{a} is not {b}");
}
fn lines(shapes: &[Shape]) -> Vec<Vec<Option<(f64, f64)>>> {
	let points = |s: &Shape| match s {
		Shape::Path(p, _) => Some(p.clone()),
		_ => None,
	};
	shapes.iter().filter_map(points).collect()
}
fn rects(shapes: &[Shape]) -> Vec<Rect> {
	// `layout` draws no rectangle without length
	let rect = |s: &Shape| match s {
		Shape::Rect(r) if r.width > 0.0 && r.height > 0.0 => Some(*r),
		_ => None,
	};
	shapes.iter().filter_map(rect).collect()
}
fn texts(shapes: &[Shape]) -> Vec<&str> {
	shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Text(t) => Some(t.text.as_str()),
			_ => None,
		})
		.collect()
}

/// No text leaves the chart or meets another.
fn readable(c: &Chart, shapes: &[Shape], what: &str) {
	let fonts = Fonts::new(&[]).unwrap();
	let mut boxes: Vec<(f64, f64, f64)> = Vec::new();
	for shape in shapes {
		let Shape::Text(t) = shape else { continue };
		let w = fonts.width(&t.text, t.font, t.size).unwrap();
		let left = match t.anchor {
			Anchor::Start => t.x,
			Anchor::Middle => t.x - w / 2.0,
			Anchor::End => t.x - w,
		};
		assert!(left >= c.x - 1e-6, "{what} {t:?}");
		assert!(left + w <= c.x + c.width + 1e-6, "{what} {t:?}");
		assert!(t.y - t.size * 0.76 >= c.y && t.y + t.size * 0.24 <= c.y + c.height);
		for (l, r, y) in &boxes {
			let apart = left >= *r || left + w <= *l || (t.y - y).abs() >= 11.0;
			assert!(apart, "{what} {t:?}");
		}
		boxes.push((left, left + w, t.y));
	}
}

#[test]
fn a_line_is_where_polariton_draws_it() {
	let data = vec![nums("x", &[44.0, 4.0, 24.0]), nums("y", &[2.0, 22.0, 42.0])];
	let got = lines(&marks(&chart(LINE, None, data), SQUARE).unwrap());
	assert_eq!(got.len(), 1);
	for (p, want) in got[0]
		.iter()
		.zip([(420.0, 420.0), (20.0, 220.0), (220.0, 20.0)])
	{
		near(p.unwrap().0, want.0);
		near(p.unwrap().1, want.1);
	}
}

#[test]
fn bars_are_where_polariton_draws_them() {
	let of = |keys: &[&str], series: &[&str], v: &[f64]| {
		let data = vec![strs("x", keys), strs("s", series), nums("y", v)];
		let mut got = rects(&marks(&chart(BAR, Some("s"), data), SQUARE).unwrap());
		got.sort_by(|a, b| a.x.total_cmp(&b.x));
		got
	};
	let check = |got: Vec<Rect>, heights: [f64; 4]| {
		assert_eq!(got.len(), 4);
		for ((r, left), height) in got.iter().zip([5.5, 115.5, 225.5, 335.5]).zip(heights) {
			near(r.x, left);
			near(r.width, 99.0);
			near(r.height, height);
			near(r.y + r.height, 440.0);
		}
		assert_eq!(got[0].fill, Some(ON_LIGHT[0]));
		assert_eq!(got[1].fill, Some(ON_LIGHT[1]));
	};
	let sorted = of(
		&["A", "A", "B", "B"],
		&["a", "z", "a", "z"],
		&[80.0, 60.0, 20.0, 40.0],
	);
	check(sorted, [400.0, 300.0, 100.0, 200.0]);
	let shuffled = of(
		&["B", "A", "B", "A"],
		&["z", "a", "a", "z"],
		&[40.0, 80.0, 20.0, 60.0],
	);
	check(shuffled, [200.0, 100.0, 300.0, 400.0]);
}

#[test]
fn points_are_where_polariton_draws_them() {
	let data = vec![
		nums("x", &[4.0, 24.0, 44.0, 24.0]),
		nums("y", &[22.0, 12.0, 2.0, 12.0]),
	];
	let inner = Inner {
		width: 480.0,
		height: 240.0,
		..SQUARE
	};
	let got = marks(&chart(SCATTER, None, data), inner).unwrap();
	assert_eq!(got.len(), 4);
	let want = [(40.0, 20.0), (240.0, 120.0), (440.0, 220.0), (240.0, 120.0)];
	for (shape, want) in got.iter().zip(want) {
		let Shape::Circle(x, y, r, _) = shape else {
			panic!("{shape:?}")
		};
		near(*x, want.0);
		near(*y, want.1);
		assert_eq!(*r, 3.0);
	}
}

#[test]
fn a_missing_value_breaks_its_own_series_only() {
	let mut data = vec![
		nums("x", &[1.0, 1.0, 2.0, 2.0, 3.0, 3.0]),
		nums("y", &[1.0, 2.0, 1.0, 2.0, 1.0, 2.0]),
		strs("s", &["a", "b", "a", "b", "a", "b"]),
	];
	data[1].values = Values::Numbers(vec![
		Some(1.0),
		Some(2.0),
		None,
		Some(2.0),
		Some(1.0),
		Some(2.0),
	]);
	let got = lines(&marks(&chart(LINE, Some("s"), data.clone()), SQUARE).unwrap());
	let there = |i: usize| got[i].iter().map(Option::is_some).collect::<Vec<_>>();
	assert_eq!(there(0), [true, false, true]);
	assert_eq!(there(1), [true, true, true]);
	assert_eq!(
		marks(&chart(SCATTER, Some("s"), data), SQUARE)
			.unwrap()
			.len(),
		5
	);
}

#[test]
fn a_domain_counts_drawn_rows_only() {
	let mut c = chart(
		LINE,
		None,
		vec![nums("x", &[0.0, 10.0, 0.0]), nums("y", &[0.0, 10.0, 0.0])],
	);
	c.data[0].values = Values::Numbers(vec![Some(0.0), Some(10.0), None]);
	c.data[1].values = Values::Numbers(vec![Some(0.0), Some(10.0), Some(1e6)]);
	let got = lines(&marks(&c, SQUARE).unwrap());
	near(got[0][1].unwrap().1, 20.0);
}

#[test]
fn bars_go_both_ways_from_zero_and_lie_down() {
	let c = chart(
		BAR,
		None,
		vec![strs("x", &["a", "b", "c"]), nums("y", &[10.0, -10.0, 0.0])],
	);
	let got = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.len(), 2);
	near(got[0].y + got[0].height, 220.0);
	near(got[1].y, 220.0);
	near(got[0].height, 200.0);
	near(got[1].height, 200.0);
	// numbers on x: horizontal, the first category at the top
	let c = chart(
		BAR,
		None,
		vec![nums("x", &[10.0, 5.0]), strs("y", &["a", "b"])],
	);
	let got = rects(&marks(&c, SQUARE).unwrap());
	near(got[0].x, 0.0);
	near(got[0].width, 400.0);
	near(got[1].width, 200.0);
	assert!(got[0].y < got[1].y);
}

#[test]
fn a_missing_bar_keeps_its_place() {
	let mut c = chart(
		BAR,
		None,
		vec![strs("x", &["a", "b"]), nums("y", &[1.0, 1.0])],
	);
	c.data[1].values = Values::Numbers(vec![None, Some(1.0)]);
	let got = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.len(), 1);
	near(got[0].x, 231.0);
	assert!(texts(&whole(&c).unwrap()).contains(&"a"));
	c.data[1].values = Values::Missing(2);
	assert!(rects(&whole(&c).unwrap()).is_empty());
}

#[test]
fn empty_charts_have_axes_from_0_to_1() {
	for kind in [LINE, SCATTER, BAR] {
		let c = chart(
			kind,
			None,
			vec![
				Column {
					name: "x".into(),
					values: Values::Missing(0),
				},
				Column {
					name: "y".into(),
					values: Values::Missing(0),
				},
			],
		);
		let shapes = whole(&c).unwrap();
		assert!(texts(&shapes).contains(&"0.2"), "{kind:?}");
	}
}

#[test]
fn a_line_far_outside_its_bounds_is_cut() {
	let mut c = chart(
		LINE,
		None,
		vec![nums("x", &[-1e6, 1e6]), nums("y", &[-1e6, 1e6])],
	);
	for part in [Part::XAxis as fn(Axis) -> Part, Part::YAxis] {
		c.figure.push(part(Axis {
			bounds: Some((0.0, 1.0)),
			..Axis::default()
		}));
	}
	let got = lines(&marks(&c, SQUARE).unwrap());
	let drawn: Vec<_> = got[0]
		.split(Option::is_none)
		.filter(|r| r.len() > 1)
		.collect();
	assert_eq!(drawn.len(), 1);
	let (a, b) = (drawn[0][0].unwrap(), drawn[0][1].unwrap());
	near(a.0, -440.0);
	near(a.1, 880.0);
	near(b.0, 880.0);
	near(b.1, -440.0);
	c.data[0] = nums("x", &[-1e6, 1e300]);
	assert_eq!(path(&c), "items[0].data.x[1]");
	// points and bars have nothing to cut, so they may be anywhere
	c.figure[0] = chart(SCATTER, None, vec![]).figure.remove(0);
	assert!(marks(&c, SQUARE).unwrap().is_empty());
}

#[test]
fn bounds_replace_a_range_that_is_too_large() {
	let data = vec![nums("x", &[0.0, 1.79e308]), nums("y", &[1.0, 2.0])];
	let mut c = chart(SCATTER, None, data.clone());
	assert_eq!(path(&c), "items[0].data.x");
	let bounds = Part::XAxis(Axis {
		bounds: Some((0.0, 1.0)),
		..Axis::default()
	});
	c.figure.push(bounds.clone());
	assert_eq!(marks(&c, SQUARE).unwrap().len(), 1);
	let mut c = chart(LINE, None, data);
	c.figure.push(bounds);
	assert_eq!(path(&c), "items[0].data.x[1]");
}

#[test]
fn very_small_ranges_have_ticks() {
	for high in [1e-310, f64::from_bits(1), f64::from_bits(7)] {
		let c = chart(
			LINE,
			None,
			vec![nums("x", &[0.0, high]), nums("y", &[0.0, 1.0])],
		);
		assert!(whole(&c).is_ok(), "{high:e}: {:?}", whole(&c));
	}
}

#[test]
fn errors_name_their_place() {
	let line = |x: &[f64], y: &[f64]| chart(LINE, None, vec![nums("x", x), nums("y", y)]);
	let good = line(&[1.0, 2.0], &[1.0, 2.0]);
	assert!(whole(&good).is_ok());
	assert_eq!(
		path(&line(&[1.0, f64::NAN], &[1.0, 2.0])),
		"items[0].data.x[1]"
	);
	assert_eq!(
		path(&line(&[1.0, 2.0], &[f64::INFINITY, 2.0])),
		"items[0].data.y[0]"
	);
	assert_eq!(path(&line(&[1.0, 2.0], &[1.0])), "items[0].data.y");
	assert_eq!(
		path(&line(&[-f64::MAX, f64::MAX], &[1.0, 2.0])),
		"items[0].data.x"
	);

	let with = |part: Part| {
		let mut c = good.clone();
		c.figure.insert(0, part);
		c
	};
	let axis = |axis: Axis| with(Part::XAxis(axis));
	let bounds = |low, high| {
		axis(Axis {
			bounds: Some((low, high)),
			..Axis::default()
		})
	};
	let step = |v| {
		axis(Axis {
			tick_step: Some(v),
			..Axis::default()
		})
	};
	assert_eq!(path(&bounds(2.0, 1.0)), "items[0].figure[0].bounds");
	for v in [0.0, -1.0, f64::NAN, 1e-9, 1e9] {
		assert_eq!(path(&step(v)), "items[0].figure[0].tick_step", "{v}");
	}
	assert!(whole(&step(0.5)).is_ok());
	let mut twice = with(title("a"));
	twice.figure.push(title("b"));
	assert_eq!(path(&twice), "items[0].figure[2]");
	let mut none = good.clone();
	none.figure = vec![title("t")];
	assert_eq!(path(&none), "items[0].figure");
	assert_eq!(
		path(&with(title("w".repeat(100)))),
		"items[0].figure[0].text"
	);
	assert_eq!(path(&with(title("漢"))), "items[0].figure[0].text");

	let mut other = good.clone();
	other.data[0].name = "z".into();
	assert_eq!(path(&other), "items[0].figure[0].x");
	for f in [0.2, 8.1, f64::NAN] {
		let c = chart(
			Kind::Line {
				stroke_width: f,
				point_size: None,
			},
			None,
			good.data.clone(),
		);
		assert_eq!(path(&c), "items[0].figure[0].stroke_width");
		let c = chart(Kind::Scatter { point_size: f }, None, good.data.clone());
		assert_eq!(path(&c), "items[0].figure[0].point_size");
	}
}

#[test]
fn errors_of_bars_and_series_name_their_place() {
	let data = vec![
		strs("x", &["a", "b", "a"]),
		nums("y", &[1.0, 2.0, 3.0]),
		strs("s", &["p", "p", "q"]),
	];
	let good = chart(BAR, Some("s"), data);
	assert!(whole(&good).is_ok());
	let mut twice = good.clone();
	twice.data[2] = strs("s", &["p", "p", "p"]);
	let (path_of, message) = error(&twice);
	assert_eq!(path_of, "items[0].data.x[2]");
	assert_eq!(message, "is the same bar as row 0");
	// even if the value is missing
	twice.data[1].values = Values::Missing(3);
	assert_eq!(path(&twice), "items[0].data.x[2]");

	let mut c = good.clone();
	c.data[2].values = Values::Strings(vec![Some("p".into()), None, Some("q".into())]);
	assert_eq!(path(&c), "items[0].data.s[1]");
	c.data[2] = nums("s", &[1.0, 2.0, 3.0]);
	assert_eq!(path(&c), "items[0].figure[0].series");
	let mut c = good.clone();
	c.data[0].values = Values::Strings(vec![Some("a".into()), None, Some("b".into())]);
	assert_eq!(path(&c), "items[0].data.x[1]");
	c.data[0] = nums("x", &[1.0, 2.0, 3.0]);
	assert_eq!(path(&c), "items[0].figure[0].x");

	let mut c = good.clone();
	c.figure.push(Part::XAxis(Axis {
		tick_step: Some(1.0),
		..Axis::default()
	}));
	assert_eq!(path(&c), "items[0].figure[1].tick_step");
	c.figure[1] = Part::YAxis(Axis {
		bounds: Some((1.0, 5.0)),
		..Axis::default()
	});
	assert_eq!(path(&c), "items[0].figure[1].bounds");
	for (w, g, field) in [
		(0.0, 0.0, "bar_width"),
		(1.1, 0.0, "bar_width"),
		(0.5, 1.0, "category_gap"),
	] {
		let kind = Kind::Bar {
			stacked: false,
			inside: None,
			percent: false,
			bar_width: w,
			category_gap: g,
			labels: None,
		};
		let c = chart(kind, Some("s"), good.data.clone());
		assert_eq!(path(&c), format!("items[0].figure[0].{field}"));
	}

	let names: Vec<String> = (0..9).map(|i| format!("s{i}")).collect();
	let names: Vec<&str> = names.iter().map(String::as_str).collect();
	let eight = |n: usize| {
		chart(
			LINE,
			Some("s"),
			vec![
				nums("x", &vec![1.0; n]),
				nums("y", &vec![1.0; n]),
				strs("s", &names[..n]),
			],
		)
	};
	assert!(whole(&eight(8)).is_ok());
	assert_eq!(path(&eight(9)), "items[0].figure[0].series");
}

#[test]
fn labels_retry_and_then_fail() {
	let of = |width: f64, height: f64| {
		let mut c = chart(
			LINE,
			None,
			vec![nums("x", &[0.0, 1000.0]), nums("y", &[0.0, 1000.0])],
		);
		(c.width, c.height) = (width, height);
		c
	};
	let shown = |c: &Chart| texts(&whole(c).unwrap()).len();
	assert!(shown(&of(120.0, 300.0)) < shown(&of(400.0, 300.0)));
	assert!(shown(&of(400.0, 100.0)) < shown(&of(400.0, 300.0)));
	assert_eq!(path(&of(60.0, 300.0)), "items[0].width");
	assert_eq!(path(&of(400.0, 40.0)), "items[0].height");
	// an explicit step is not changed
	let mut c = of(120.0, 300.0);
	c.figure.push(Part::XAxis(Axis {
		tick_step: Some(100.0),
		..Axis::default()
	}));
	assert_eq!(path(&c), "items[0].width");
	// the size an error asks for is enough
	let (_, message) = error(&of(400.0, 60.0));
	let need: f64 = message.rsplit(' ').next().unwrap().parse().unwrap();
	assert!(shown(&of(400.0, need)) > 0);
}

#[test]
fn texts_stay_inside_the_chart_and_apart() {
	for (width, scale) in (90..700)
		.step_by(7)
		.flat_map(|w| [(w, None), (w, Some(Scale::Log))])
	{
		for kind in [LINE, SCATTER, BAR] {
			let x = if kind == BAR {
				strs("x", &["LuaJIT", "Node", "rnx"])
			} else {
				nums("x", &[-12345.0, 0.0, 99999.0])
			};
			let mut c = chart(kind, None, vec![x, nums("y", &[0.001, 5.0, 12.0])]);
			(c.x, c.y, c.width) = (10.3, 20.7, f64::from(width));
			if scale.is_some() && kind != BAR {
				c.data = vec![nums("x", &[0.38, 4.0, 5e4]), nums("y", &[0.002, 5.0, 12.0])];
				c.height = f64::from(width) / 2.0 + 60.0;
				c.figure.push(Part::XAxis(log(None)));
				c.figure.push(Part::YAxis(log(None)));
			}
			let Ok(shapes) = whole(&c) else { continue };
			readable(&c, &shapes, &format!("{width} {kind:?}"));
		}
	}
	assert!(
		whole(&chart(
			LINE,
			None,
			vec![nums("x", &[1.0]), nums("y", &[1.0])]
		))
		.is_ok()
	);
}

#[test]
fn charts_share_the_limits_of_a_page() {
	let page = |charts: Vec<Chart>| Page {
		fonts: vec![],
		width: 400.0,
		height: 300.0,
		background: color(0xffffff),
		items: charts
			.into_iter()
			.map(|c| Item::Chart(Box::new(c)))
			.collect(),
	};
	let fonts = Fonts::new(&[]).unwrap();
	let c = chart(
		SCATTER,
		None,
		vec![nums("x", &[1.0, 2.0]), nums("y", &[1.0, 2.0])],
	);
	let run = |budget: &mut Budget| {
		layout(0, &c, color(0xffffff), &fonts, budget)?;
		layout(1, &c, color(0xffffff), &fonts, budget)
	};
	let used = {
		let mut budget = Budget::new(0, 0);
		run(&mut budget).unwrap();
		crate::MAX_SHAPES - budget.shapes
	};
	let shapes = |shapes| Budget {
		shapes,
		..Budget::new(0, 0)
	};
	assert!(run(&mut shapes(used)).is_ok());
	assert_eq!(
		run(&mut shapes(used - 1)).unwrap_err().path,
		"items[1].data"
	);
	let used = {
		let mut b = Budget::new(0, 0);
		let full = b.text;
		run(&mut b).unwrap();
		full - b.text
	};
	assert!(
		run(&mut Budget {
			text: used,
			..Budget::new(0, 0)
		})
		.is_ok()
	);
	let e = run(&mut Budget {
		text: used - 1,
		..Budget::new(0, 0)
	})
	.unwrap_err();
	assert_eq!(e.path, "items[1].figure");

	let bars = chart(
		BAR,
		Some("s"),
		vec![
			strs("x", &["a", "b"]),
			nums("y", &[1.0, 1.0]),
			strs("s", &["p", "q"]),
		],
	);
	let slots = |n| {
		layout(
			0,
			&bars,
			color(0xffffff),
			&fonts,
			&mut Budget {
				slots: n,
				..Budget::new(0, 0)
			},
		)
	};
	assert!(slots(4).is_ok());
	assert_eq!(slots(3).unwrap_err().path, "items[0].data");

	let wide = |n: usize| {
		let mut c = c.clone();
		c.data
			.extend((2..n).map(|i| nums(&format!("c{i}"), &[1.0, 1.0])));
		c
	};
	assert!(page(vec![wide(500), wide(500)]).check().is_ok());
	assert_eq!(
		page(vec![wide(500), wide(501)]).check().unwrap_err().path,
		"items[1].data"
	);
	let long = |n: usize| {
		let mut c = c.clone();
		c.data = vec![Column {
			name: "x".into(),
			values: Values::Missing(n),
		}];
		c
	};
	assert!(page(vec![long(crate::MAX_CELLS)]).check().is_ok());
	assert_eq!(
		page(vec![long(crate::MAX_CELLS + 1)])
			.check()
			.unwrap_err()
			.path,
		"items[0].data"
	);
	let heavy = |n: usize| {
		let mut c = c.clone();
		c.data = vec![strs("x", &["a".repeat(n - 1).as_str()])];
		c
	};
	assert!(page(vec![heavy(crate::MAX_DATA_BYTES)]).check().is_ok());
	assert_eq!(
		page(vec![heavy(crate::MAX_DATA_BYTES + 1)])
			.check()
			.unwrap_err()
			.path,
		"items[0].data"
	);
}

#[test]
fn a_chart_pays_for_everything_it_draws() {
	// every segment crosses the plot, so it is cut at both ends
	let x: Vec<f64> = (0..100)
		.map(|i| if i % 2 == 0 { -5.0 } else { 5.0 })
		.collect();
	let y: Vec<f64> = (0..100).map(f64::from).collect();
	let mut c = chart(LINE, None, vec![nums("x", &x), nums("y", &y)]);
	c.figure.push(title("t"));
	c.figure.push(Part::XAxis(Axis {
		bounds: Some((0.0, 1.0)),
		..Axis::default()
	}));
	let mut budget = Budget::new(0, 0);
	let shapes = layout(
		0,
		&c,
		color(0xffffff),
		&Fonts::new(&[]).unwrap(),
		&mut budget,
	)
	.unwrap();
	let vertices: usize = lines(&shapes).iter().flatten().flatten().count();
	assert!(vertices >= 198);
	assert!(vertices + shapes.len() - 1 <= crate::MAX_SHAPES - budget.shapes);
}

fn log(bounds: Option<(f64, f64)>) -> Axis {
	Axis {
		scale: Some(Scale::Log),
		bounds,
		..Axis::default()
	}
}
fn wide(width: f64, height: f64) -> Inner {
	Inner {
		width,
		height,
		..SQUARE
	}
}

#[test]
fn log_lines_and_points_are_where_the_plan_puts_them() {
	let x = nums("x", &[1.0, 10.0, 100.0, 1000.0]);
	let mut c = chart(LINE, None, vec![x, nums("y", &[0.0, 50.0, 100.0, 50.0])]);
	c.figure.push(Part::XAxis(log(Some((1.0, 1000.0)))));
	c.figure.push(Part::YAxis(Axis {
		bounds: Some((0.0, 100.0)),
		..Axis::default()
	}));
	let got = lines(&marks(&c, wide(600.0, 300.0)).unwrap());
	let want = [(0.0, 300.0), (200.0, 150.0), (400.0, 0.0), (600.0, 150.0)];
	assert_eq!(got[0].len(), 4);
	for (p, want) in got[0].iter().zip(want) {
		near(p.unwrap().0, want.0);
		near(p.unwrap().1, want.1);
	}
	// zero is refused also in a row that is not drawn
	c.data[0] = nums("x", &[1.0, 10.0, 0.0, 1000.0]);
	c.data[1].values = Values::Numbers(vec![Some(0.0), Some(50.0), None, Some(50.0)]);
	assert_eq!(path(&c), "items[0].data.x[2]");

	let data = vec![nums("x", &[10.0, 100.0]), nums("y", &[1.0, 10.0])];
	let mut c = chart(SCATTER, None, data);
	c.figure.push(Part::XAxis(log(Some((1.0, 1000.0)))));
	c.figure.push(Part::YAxis(log(Some((0.1, 10.0)))));
	let got = marks(&c, wide(600.0, 300.0)).unwrap();
	for (shape, want) in got.iter().zip([(200.0, 150.0), (400.0, 0.0)]) {
		let Shape::Circle(x, y, ..) = shape else {
			panic!("{shape:?}")
		};
		near(*x, want.0);
		near(*y, want.1);
	}
}

#[test]
fn log_bars_start_at_the_low_bound() {
	let bars = |values: &[f64], upright: bool, bounds| {
		let keys = &["A", "B", "C", "D"][..values.len()];
		let (data, axis) = if upright {
			(
				vec![strs("x", keys), nums("y", values)],
				Part::YAxis(log(bounds)),
			)
		} else {
			(
				vec![nums("x", values), strs("y", keys)],
				Part::XAxis(log(bounds)),
			)
		};
		let mut c = chart(BAR, None, data);
		c.figure.push(axis);
		c
	};
	let bounds = Some((1.0, 1000.0));
	for last in [1000.0, 2000.0] {
		let values = [1.0, 10.0, 100.0, last];
		let up = rects(&marks(&bars(&values, true, bounds), wide(600.0, 300.0)).unwrap());
		let along = rects(&marks(&bars(&values, false, bounds), wide(600.0, 300.0)).unwrap());
		// the bar at the low bound has no length
		assert_eq!((up.len(), along.len()), (3, 3));
		for (i, (u, a)) in up.iter().zip(&along).enumerate() {
			near(u.height, 100.0 * (i + 1) as f64);
			near(u.y + u.height, 300.0);
			near(a.width, 200.0 * (i + 1) as f64);
			near(a.x, 0.0);
		}
	}
	for upright in [true, false] {
		let column = if upright { "y" } else { "x" };
		assert_eq!(
			path(&bars(&[0.5, 10.0], upright, bounds)),
			format!("items[0].data.{column}[0]")
		);
		assert_eq!(
			path(&bars(&[1.0], upright, None)),
			"items[0].figure[1].bounds"
		);
		assert_eq!(path(&bars(&[], upright, None)), "items[0].figure[1].bounds");
		assert!(whole(&bars(&[2.0, 30.0], upright, bounds)).is_ok());
	}
}

#[test]
fn log_axes_refuse_what_they_cannot_draw() {
	let data = vec![nums("x", &[1.0, 2.0]), nums("y", &[1.0, 2.0])];
	let with = |axis: Axis| {
		let mut c = chart(LINE, None, data.clone());
		c.figure.push(Part::YAxis(axis));
		c
	};
	assert!(whole(&with(log(None))).is_ok());
	assert_eq!(
		path(&with(log(Some((0.0, 5.0))))),
		"items[0].figure[1].bounds"
	);
	let step = Axis {
		tick_step: Some(1.0),
		..log(None)
	};
	assert_eq!(path(&with(step)), "items[0].figure[1].tick_step");
	for bad in [0.0, -0.0, -1.0] {
		let mut c = with(log(None));
		c.data[1] = nums("y", &[1.0, bad]);
		assert_eq!(path(&c), "items[0].data.y[1]");
		// the other axis is linear
		c.data.swap(0, 1);
		(c.data[0].name, c.data[1].name) = ("x".into(), "y".into());
		assert!(whole(&c).is_ok());
	}
	let mut c = with(log(None));
	c.data[1] = nums("y", &[1.0, f64::MAX]);
	assert_eq!(path(&c), "items[0].data.y");
	c.figure[1] = Part::YAxis(log(Some((1.0, 100.0))));
	assert!(whole(&c).is_ok());

	for scale in [Scale::Linear, Scale::Log] {
		let axis = Axis {
			scale: Some(scale),
			..Axis::default()
		};
		let mut c = chart(BAR, None, vec![strs("x", &["a"]), nums("y", &[1.0])]);
		c.figure.push(Part::XAxis(axis));
		assert_eq!(path(&c), "items[0].figure[1].scale");
	}
	let linear = Axis {
		scale: Some(Scale::Linear),
		..Axis::default()
	};
	assert_eq!(
		whole(&with(linear)).unwrap(),
		whole(&with(Axis::default())).unwrap()
	);
}

fn labeled(upright: bool, values: &[f64], bounds: Option<(f64, f64)>) -> Chart {
	let kind = Kind::Bar {
		stacked: false,
		inside: None,
		percent: false,
		bar_width: 0.9,
		category_gap: 0.0,
		labels: Some(3),
	};
	let keys: Vec<String> = (0..values.len()).map(|i| format!("k{i}")).collect();
	let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
	let axis = Axis {
		bounds,
		..Axis::default()
	};
	let (data, axis) = if upright {
		(vec![strs("x", &keys), nums("y", values)], Part::YAxis(axis))
	} else {
		(vec![nums("x", values), strs("y", &keys)], Part::XAxis(axis))
	};
	let mut c = chart(kind, None, data);
	c.figure.push(axis);
	c
}

#[test]
fn values_stand_beyond_their_bars() {
	for upright in [true, false] {
		let c = labeled(upright, &[2.0, -1.5, 0.0], None);
		let shapes = whole(&c).unwrap();
		let find = |text: &str| {
			let found = shapes.iter().rev().find_map(|s| match s {
				Shape::Text(t) if t.text == text => Some(t.clone()),
				_ => None,
			});
			found.unwrap_or_else(|| panic!("{text}"))
		};
		let bars = rects(&shapes);
		let empty = |s: &Shape| matches!(s, Shape::Rect(r) if r.width == 0.0 || r.height == 0.0);
		assert!(!shapes.iter().any(empty));
		// the zero bar has a value and no rectangle
		assert_eq!(bars.len(), 2);
		let (two, minus, zero) = (find("2"), find("-1.5"), find("0"));
		if upright {
			near(two.y, bars[0].y - 4.0);
			near(two.x, bars[0].x + bars[0].width / 2.0);
			assert!(minus.y - 0.73 * TICK >= bars[1].y + bars[1].height + 3.9);
			assert!(zero.y < bars[1].y);
		} else {
			near(two.x, bars[0].x + bars[0].width + VALUE_GAP);
			near(minus.x, bars[1].x - VALUE_GAP);
			assert_eq!((two.anchor, minus.anchor), (Anchor::Start, Anchor::End));
			near(zero.x, bars[0].x + VALUE_GAP);
		}
	}
}

#[test]
fn values_make_room_or_fail() {
	let mut drawn = 0;
	for upright in [true, false] {
		for size in (60..400).step_by(9) {
			for values in [
				&[1.0, 2.0, 3.0][..],
				&[123456.0, -98765.0],
				&[-1.0, -2.0],
				&[0.0],
			] {
				let mut c = labeled(upright, values, None);
				(c.width, c.height) = (f64::from(size), f64::from(size) * 0.8);
				// value_labels checks that each value is in the plot and free
				match whole(&c) {
					Ok(shapes) => {
						drawn += 1;
						assert!(texts(&shapes).len() >= values.len());
					}
					Err(e) => assert!(
						["items[0].width", "items[0].height"].contains(&e.path.as_str()),
						"{e}"
					),
				}
			}
		}
		// bounds are not moved for a value
		assert_eq!(
			path(&labeled(upright, &[5.0], Some((0.0, 5.0)))),
			"items[0].figure[1].bounds"
		);
		assert_eq!(
			path(&labeled(upright, &[9.0], Some((0.0, 5.0)))),
			"items[0].figure[1].bounds"
		);
		assert!(whole(&labeled(upright, &[5.0], Some((0.0, 9.0)))).is_ok());
	}
	assert!(drawn > 150, "{drawn}");
	let many: Vec<f64> = (0..60).map(|i| 1000.0 + f64::from(i)).collect();
	let mut c = labeled(true, &many, None);
	c.figure.push(Part::XAxis(Axis {
		hide: true,
		..Axis::default()
	}));
	assert_eq!(path(&c), "items[0].width");
	for digits in [0, 18] {
		let mut c = labeled(true, &[1.0], None);
		let Part::Mark(mark) = &mut c.figure[0] else {
			panic!()
		};
		mark.kind = Kind::Bar {
			stacked: false,
			inside: None,
			percent: false,
			bar_width: 0.9,
			category_gap: 0.0,
			labels: Some(digits),
		};
		assert_eq!(path(&c), "items[0].figure[0].labels");
	}
}

#[test]
fn a_line_shows_its_points() {
	let kind = Kind::Line {
		stroke_width: 1.0,
		point_size: Some(2.0),
	};
	let mut c = chart(
		kind,
		None,
		vec![nums("x", &[1.0, 2.0, 3.0]), nums("y", &[1.0, 2.0, 3.0])],
	);
	c.data[1].values = Values::Numbers(vec![Some(1.0), None, Some(3.0)]);
	let shapes = marks(&c, SQUARE).unwrap();
	let circles: Vec<_> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Circle(x, y, r, _) => Some((*x, *y, *r)),
			_ => None,
		})
		.collect();
	assert_eq!(circles.len(), 2);
	assert_eq!(circles[0].2, 6.0);
	near(circles[0].0, 20.0);
	near(circles[1].0, 420.0);
	assert!(whole(&c).is_ok());
}

#[test]
fn names_are_places_on_an_axis() {
	let c = chart(
		LINE,
		None,
		vec![strs("x", &["b", "a", "b"]), nums("y", &[0.0, 1.0, 2.0])],
	);
	let got = lines(&marks(&c, SQUARE).unwrap());
	let x: Vec<f64> = got[0].iter().map(|p| p.unwrap().0).collect();
	assert_eq!(x, [110.0, 330.0, 110.0]);
	assert!(texts(&whole(&c).unwrap()).contains(&"a"));

	let c = chart(
		SCATTER,
		None,
		vec![nums("x", &[0.0, 1.0]), strs("y", &["a", "b"])],
	);
	let ys: Vec<f64> = marks(&c, SQUARE)
		.unwrap()
		.iter()
		.map(|s| match s {
			Shape::Circle(_, y, ..) => *y,
			_ => panic!(),
		})
		.collect();
	assert_eq!(ys, [110.0, 330.0]);
	assert!(whole(&c).is_ok());
	// a line goes along x
	let c = chart(LINE, None, c.data);
	assert_eq!(path(&c), "items[0].figure[0].y");

	let mut c = chart(
		SCATTER,
		None,
		vec![strs("x", &["a", "b"]), nums("y", &[0.0, 1.0])],
	);
	c.data[0].values = Values::Strings(vec![Some("a".into()), None]);
	assert_eq!(path(&c), "items[0].data.x[1]");
	c.data[0] = strs("x", &["a", "b"]);
	c.figure.push(Part::XAxis(log(None)));
	assert_eq!(path(&c), "items[0].figure[1].scale");
}

#[test]
fn a_script_chooses_colors_and_hides_parts() {
	let data = vec![
		nums("x", &[1.0, 2.0]),
		nums("y", &[1.0, 2.0]),
		strs("s", &["p", "q"]),
	];
	let red = color(0xff0000);
	let c = |parts: Vec<Part>| {
		let mut c = chart(SCATTER, Some("s"), data.clone());
		c.figure.extend(parts);
		c
	};
	let shapes = whole(&c(vec![Part::Palette(vec![red, color(0xff)])])).unwrap();
	let red_ones = |s: &&Shape| matches!(s, Shape::Circle(_, _, _, c) if *c == red);
	// one in the legend and one in the plot
	assert_eq!(shapes.iter().filter(red_ones).count(), 2);
	assert_eq!(
		path(&c(vec![Part::Palette(vec![red])])),
		"items[0].figure[1].colors"
	);
	assert_eq!(
		path(&c(vec![Part::Palette(vec![red; 9])])),
		"items[0].figure[1].colors"
	);

	let hide = Axis {
		hide: true,
		..Axis::default()
	};
	let all = c(vec![
		Part::Legend(Legend {
			hide: true,
			only: false,
		}),
		Part::XAxis(hide.clone()),
		Part::YAxis(hide),
	]);
	let shapes = whole(&all).unwrap();
	assert!(texts(&shapes).is_empty());
	assert_eq!(shapes.len(), 5); // the clip, two points, its end and the bottom line
	assert_eq!(
		path(&c(vec![Part::Legend(Legend::default()); 2])),
		"items[0].figure[2]"
	);
	let big = Part::Title(Title {
		text: "t".into(),
		font_size: 97.0,
	});
	assert_eq!(path(&c(vec![big])), "items[0].figure[1].font_size");
}

const BOX: Kind = Kind::Box {
	bar_width: 0.6,
	category_gap: 0.0,
};

#[test]
fn a_histogram_is_where_its_bins_are() {
	let kind = Kind::Histogram {
		bin_width: Some(1.0),
	};
	let mut c = chart(kind, None, vec![nums("x", &[0.5, 1.0, 1.5, 3.5])]);
	c.data[0].values = Values::Numbers(vec![Some(0.5), None, Some(1.0), Some(1.5), Some(3.5)]);
	let got = rects(&marks(&c, SQUARE).unwrap());
	// four bins of 110, with a gap of 1. The range is 2.2 high
	assert_eq!(got.len(), 3);
	for (r, (x, height)) in got
		.iter()
		.zip([(0.5, 200.0), (110.5, 400.0), (330.5, 200.0)])
	{
		near(r.x, x);
		near(r.width, 109.0);
		near(r.height, height);
		near(r.y + r.height, 440.0);
	}
	let shapes = whole(&c).unwrap();
	for text in ["count", "x", "0", "4"] {
		assert!(texts(&shapes).contains(&text), "{text}");
	}
	let fails = |part: Part| {
		let mut c = c.clone();
		c.figure.push(part);
		path(&c)
	};
	assert_eq!(fails(Part::XAxis(log(None))), "items[0].figure[1].scale");
	assert_eq!(fails(Part::YAxis(log(None))), "items[0].figure[1].bounds");
	let mut other = c.clone();
	other.figure = chart(kind, Some("x"), vec![]).figure;
	assert_eq!(path(&other), "items[0].figure[0].series");
	for width in [0.0, -1.0, f64::NAN, 1e-9] {
		let kind = Kind::Histogram {
			bin_width: Some(width),
		};
		let c = chart(kind, None, c.data.clone());
		assert_eq!(path(&c), "items[0].figure[0].bin_width", "{width}");
	}
	let c = chart(kind, None, vec![strs("x", &["a"])]);
	assert_eq!(path(&c), "items[0].figure[0].x");
}

#[test]
fn boxes_are_where_their_values_are() {
	// quartiles 2, 3 and 4, whiskers 1 and 4, and 10 beyond them
	let values = [1.0, 2.0, 3.0, 4.0, 10.0];
	let bounds = Axis {
		bounds: Some((0.0, 11.0)),
		..Axis::default()
	};
	for upright in [true, false] {
		let names = strs("x", &["a"; 5]);
		let mut c = if upright {
			chart(BOX, None, vec![names, nums("y", &values)])
		} else {
			let mut names = names;
			names.name = "y".into();
			chart(BOX, None, vec![nums("x", &values), names])
		};
		c.figure.push(if upright {
			Part::YAxis(bounds.clone())
		} else {
			Part::XAxis(bounds.clone())
		});
		let got = marks(&c, SQUARE).unwrap();
		assert_eq!(got.len(), 5);
		let r = rects(&got)[0];
		let Shape::Circle(x, y, ..) = got[4] else {
			panic!()
		};
		let ends: Vec<[f64; 4]> = got
			.iter()
			.filter_map(|s| match s {
				Shape::Line(l) => Some([l.x1, l.y1, l.x2, l.y2]),
				_ => None,
			})
			.collect();
		if upright {
			for (a, b) in [
				(r.x, 88.0),
				(r.width, 264.0),
				(r.y, 280.0),
				(r.height, 80.0),
			] {
				near(a, b);
			}
			assert_eq!(
				ends,
				[
					[220.0, 400.0, 220.0, 360.0],
					[220.0, 280.0, 220.0, 280.0],
					[88.0, 320.0, 352.0, 320.0]
				]
			);
			near(x, 220.0);
			near(y, 40.0);
		} else {
			for (a, b) in [(r.x, 80.0), (r.width, 80.0), (r.y, 88.0), (r.height, 264.0)] {
				near(a, b);
			}
			for (a, b) in ends[2].iter().zip([120.0, 88.0, 120.0, 352.0]) {
				near(*a, b);
			}
			near(x, 400.0);
			near(y, 220.0);
		}
		assert!(whole(&c).is_ok());
	}
}

#[test]
fn boxes_have_groups_logs_and_gaps() {
	let data = vec![
		strs("x", &["a", "a", "b", "a"]),
		nums("y", &[1.0, 10.0, 100.0, 1000.0]),
		strs("s", &["p", "q", "p", "q"]),
	];
	let mut c = chart(BOX, Some("s"), data);
	assert_eq!(rects(&marks(&c, SQUARE).unwrap()).len(), 1);
	c.figure.push(Part::YAxis(log(None)));
	assert!(texts(&whole(&c).unwrap()).contains(&"1000"));
	c.data[1].values = Values::Numbers(vec![None, Some(10.0), None, Some(20.0)]);
	assert!(texts(&whole(&c).unwrap()).contains(&"b"));
	c.data[1].values = Values::Numbers(vec![None, Some(0.0), None, Some(20.0)]);
	assert_eq!(path(&c), "items[0].data.y[1]");
}

fn also(chart: &mut Chart, kind: Kind, x: &str, y: &str, series: Option<&str>) {
	chart.figure.push(Part::Mark(Mark {
		kind,
		x: x.into(),
		y: y.into(),
		series: series.map(Into::into),
		value: None,
		size: None,
		error: None,
		from: None,
		every: None,
		totals: Vec::new(),
		lower: None,
		middle: None,
		body: None,
		names: None,
		trend: false,
		columns: Vec::new(),
		maximum: None,
	}));
}
const DOTS: Kind = Kind::Scatter { point_size: 1.0 };
const BARS: Kind = Kind::Bar {
	stacked: false,
	inside: None,
	percent: false,
	bar_width: 1.0,
	category_gap: 0.0,
	labels: None,
};

#[test]
fn marks_share_axes_series_and_colors() {
	let data = vec![
		nums("x", &[0.0, 10.0]),
		nums("y", &[0.0, 10.0]),
		nums("z", &[5.0, 40.0]),
	];
	let mut c = chart(LINE, None, data);
	also(&mut c, DOTS, "x", "z", None);
	let got = marks(&c, SQUARE).unwrap();
	let Shape::Path(_, stroke) = &got[0] else {
		panic!("the first mark is painted first")
	};
	assert_eq!(stroke.color, ON_LIGHT[0]);
	let circles: Vec<_> = got
		.iter()
		.filter_map(|s| match s {
			Shape::Circle(_, y, _, color) => Some((*y, *color)),
			_ => None,
		})
		.collect();
	assert_eq!(circles.len(), 2);
	assert!(circles.iter().all(|c| c.1 == ON_LIGHT[1]));
	// both marks are inside of the automatic range
	assert!(circles.iter().all(|c| (0.0..=440.0).contains(&c.0)));
	let shapes = whole(&c).unwrap();
	let found = texts(&shapes);
	// a legend with the names of the columns, and no label on y
	assert_eq!(found.iter().filter(|t| **t == "y").count(), 1);
	assert_eq!(found.iter().filter(|t| **t == "z").count(), 1);
	assert_eq!(found.iter().filter(|t| **t == "x").count(), 1);
}

#[test]
fn a_series_name_has_one_color_in_all_marks() {
	let data = vec![
		nums("x", &[0.0, 1.0, 2.0, 3.0]),
		nums("y", &[1.0, 2.0, 3.0, 4.0]),
		strs("s", &["p", "q", "p", "q"]),
	];
	let mut c = chart(LINE, Some("s"), data);
	also(&mut c, DOTS, "x", "y", Some("s"));
	let got = marks(&c, SQUARE).unwrap();
	let lines = got.iter().filter_map(|s| match s {
		Shape::Path(_, stroke) => Some(stroke.color),
		_ => None,
	});
	assert_eq!(lines.collect::<Vec<_>>(), &ON_LIGHT[..2]);
	let dots = got.iter().filter_map(|s| match s {
		Shape::Circle(.., color) => Some(*color),
		_ => None,
	});
	let (a, b) = (ON_LIGHT[0], ON_LIGHT[1]);
	assert_eq!(dots.collect::<Vec<_>>(), [a, a, b, b]);
}

#[test]
fn bars_of_two_marks_stand_side_by_side() {
	let data = vec![
		strs("x", &["a", "b"]),
		nums("y", &[1.0, 2.0]),
		nums("z", &[2.0, 1.0]),
	];
	let mut c = chart(BARS, None, data);
	also(&mut c, BARS, "x", "z", None);
	let got = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.len(), 4);
	// two bands of 220, with two slots of 110 each
	for (r, x) in got.iter().zip([0.0, 220.0, 110.0, 330.0]) {
		near(r.x, x);
		near(r.width, 110.0);
	}
	// the same column twice is the same series twice
	let mut c = chart(BARS, None, c.data.clone());
	also(&mut c, BARS, "x", "y", None);
	assert_eq!(path(&c), "items[0].data.x[0]");
	// a line over bars uses the categories and takes no slot
	let mut c = chart(BARS, None, c.data.clone());
	also(&mut c, LINE, "x", "z", None);
	let got = marks(&c, SQUARE).unwrap();
	near(rects(&got)[0].width, 220.0);
	let Some(Shape::Path(points, _)) = got.last() else {
		panic!()
	};
	near(points[0].unwrap().0, 110.0);
	near(points[1].unwrap().0, 330.0);
}

#[test]
fn marks_that_do_not_fit_together_are_errors() {
	let data = vec![
		nums("x", &[0.0, 1.0]),
		nums("y", &[1.0, 2.0]),
		strs("n", &["a", "b"]),
	];
	let mut c = chart(LINE, None, data.clone());
	also(&mut c, BARS, "n", "y", None);
	assert_eq!(path(&c), "items[0].figure[1].x");
	let histogram = Kind::Histogram { bin_width: None };
	let mut c = chart(histogram, None, data.clone());
	also(&mut c, histogram, "y", "", None);
	assert_eq!(path(&c), "items[0].figure[1]");
	let mut c = chart(LINE, None, data);
	c.figure.remove(0);
	assert_eq!(path(&c), "items[0].figure");
}

#[test]
fn rules_are_where_their_values_are() {
	let data = vec![nums("x", &[0.0, 10.0]), nums("y", &[0.0, 10.0])];
	let rule = |on_x, value, label: Option<&str>| {
		Part::Rule(Rule {
			on_x,
			value,
			label: label.map(Into::into),
		})
	};
	let bounds = Part::YAxis(Axis {
		bounds: Some((0.0, 10.0)),
		..Axis::default()
	});
	let mut c = chart(LINE, None, data.clone());
	c.figure.push(bounds.clone());
	c.figure.push(rule(false, 5.0, Some("limit")));
	let at = Paths { item: 0, chart: &c };
	let parts_ = parts(&at).unwrap();
	let plan_ = plan(&at, &parts_, &mut Budget::new(0, 0)).unwrap();
	let fonts = Fonts::new(&[]).unwrap();
	let measure = Measure { fonts: &fonts };
	let got = rules(&at, &parts_, &plan_, &measure, color(0), SQUARE, &mut {
		1000
	})
	.unwrap();
	let few = &mut { 100 };
	assert!(rules(&at, &parts_, &plan_, &measure, color(0), SQUARE, few).is_err());
	assert_eq!(*few, 100);
	let (Shape::Path(points, _), Some(label)) = &got[0] else {
		panic!()
	};
	assert!(points.iter().flatten().all(|p| (p.1 - 220.0).abs() < 1e-9));
	near(points[0].unwrap().0, 0.0);
	assert!(points.iter().flatten().all(|p| p.0 <= 440.0));
	near(label.0, 436.0);
	near(label.1, 216.0);
	assert!(texts(&whole(&c).unwrap()).contains(&"limit"));

	// an automatic range grows to the value, and only at that end
	let mut c = chart(LINE, None, data.clone());
	c.figure.push(rule(false, 100.0, None));
	let at = Paths { item: 0, chart: &c };
	let parts_ = parts(&at).unwrap();
	let plan_ = plan(&at, &parts_, &mut Budget::new(0, 0)).unwrap();
	let y = plan_.y.domain().unwrap();
	assert!(y.high > 100.0 && y.high < 120.0, "{}", y.high);
	near(y.low, -0.5);

	let fails = |parts: Vec<Part>, data: Vec<Column>, kind| {
		let mut c = chart(kind, None, data);
		c.figure.extend(parts);
		path(&c)
	};
	let outside = vec![bounds, rule(false, 11.0, None)];
	assert_eq!(
		fails(outside, data.clone(), LINE),
		"items[0].figure[2].value"
	);
	for value in [f64::NAN, f64::INFINITY] {
		let parts = vec![rule(true, value, None)];
		assert_eq!(fails(parts, data.clone(), LINE), "items[0].figure[1].value");
	}
	let positive = vec![nums("x", &[1.0, 2.0]), nums("y", &[1.0, 2.0])];
	let parts = vec![Part::YAxis(log(None)), rule(false, 0.0, None)];
	assert_eq!(fails(parts, positive, LINE), "items[0].figure[2].value");
	let names = vec![strs("x", &["a"]), nums("y", &[1.0])];
	let parts = vec![rule(true, 1.0, None)];
	assert_eq!(fails(parts, names, BARS), "items[0].figure[1].value");
	let long = "wide ".repeat(100);
	let parts = vec![rule(false, 5.0, Some(&long))];
	assert_eq!(fails(parts, data, LINE), "items[0].figure[1].label");
}

#[test]
fn an_upright_rule_has_its_label_on_a_side_with_room() {
	let label = |value: f64, text: &str| {
		let mut c = chart(
			LINE,
			None,
			vec![nums("x", &[0.0, 10.0]), nums("y", &[0.0, 1.0])],
		);
		c.width = 240.0;
		c.height = 180.0;
		c.figure.push(Part::Rule(Rule {
			on_x: true,
			value,
			label: Some(text.into()),
		}));
		whole(&c).map(|shapes| {
			let found = shapes.iter().find_map(|s| match s {
				Shape::Text(t) if t.text == text => Some((t.x, t.anchor)),
				_ => None,
			});
			found.unwrap()
		})
	};
	assert_eq!(label(1.0, "a limit").unwrap().1, Anchor::Start);
	assert_eq!(label(9.0, "a limit").unwrap().1, Anchor::End);
	let e = label(5.0, "a label of some length").unwrap_err();
	assert_eq!(e.path, "items[0].figure[1].label");
}

#[test]
fn counts_have_ticks_at_whole_numbers() {
	let kind = Kind::Histogram {
		bin_width: Some(1.0),
	};
	for values in [&[][..], &[0.5], &[0.5, 0.6, 1.5]] {
		let mut c = chart(kind, None, vec![nums("x", values)]);
		c.figure.push(Part::XAxis(Axis {
			bounds: Some((0.0, 10.0)),
			..Axis::default()
		}));
		let shapes = whole(&c).unwrap();
		let found = texts(&shapes);
		assert!(found.contains(&"1"), "{found:?}");
		assert!(found.iter().all(|t| !t.contains('.')), "{found:?}");
	}
}

fn seven() -> Chart {
	let names: Vec<String> = (0..16).map(|i| format!("s{}", i % 8)).collect();
	let names: Vec<&str> = names.iter().map(String::as_str).collect();
	let x: Vec<f64> = (0..16).map(|i| f64::from(i / 8)).collect();
	let y: Vec<f64> = (0..16).map(f64::from).collect();
	let kind = Kind::Line {
		stroke_width: 1.0,
		point_size: Some(1.0),
	};
	let data = vec![nums("x", &x), nums("y", &y), strs("s", &names)];
	let mut c = chart(kind, Some("s"), data);
	c.width = 640.0;
	c
}

#[test]
fn each_series_has_a_shape() {
	let mut c = seven();
	let circles = |shapes: &[Shape]| {
		let round = shapes.iter().filter(|s| matches!(s, Shape::Circle(..)));
		round.count()
	};
	assert_eq!(circles(&marks(&c, SQUARE).unwrap()), 16);
	c.figure.push(Part::Markers);
	let got = marks(&c, SQUARE).unwrap();
	assert_eq!(circles(&got), 2);
	let corners: Vec<usize> = got
		.iter()
		.filter_map(|s| match s {
			Shape::Polygon(points, _) => Some(points.len()),
			_ => None,
		})
		.step_by(2)
		.collect();
	assert_eq!(corners, [4, 4, 3, 3, 12, 12, 3]);
	// and once more in the legend
	assert_eq!(circles(&whole(&c).unwrap()), 3);
	for shape in 1..8 {
		let Shape::Polygon(points, _) = marker(shape, 0.0, 0.0, 1.0, color(0)) else {
			panic!()
		};
		let next = points.iter().cycle().skip(1);
		let twice: f64 = points
			.iter()
			.zip(next)
			.map(|(a, b)| a.0 * b.1 - b.0 * a.1)
			.sum();
		let area = twice.abs() / 2.0;
		assert!((2.6..=3.7).contains(&area), "{shape}: {area}");
	}
}

#[test]
fn a_series_in_focus_is_heavier_and_last() {
	let mut c = seven();
	c.figure.push(Part::Focus(vec!["s1".into(), "s0".into()]));
	let got = marks(&c, SQUARE).unwrap();
	let lines: Vec<(Color, f64)> = got
		.iter()
		.filter_map(|s| match s {
			Shape::Path(_, stroke) => Some((stroke.color, stroke.width)),
			_ => None,
		})
		.collect();
	assert_eq!(lines[0], (ON_LIGHT[2], 2.0));
	assert_eq!(lines[6..], [(ON_LIGHT[0], 3.2), (ON_LIGHT[1], 3.2)]);
	c.figure.push(Part::Focus(vec![]));
	assert_eq!(path(&c), "items[0].figure[2]");
	let mut c = seven();
	c.figure.push(Part::Focus(vec!["s1".into(), "no".into()]));
	assert_eq!(path(&c), "items[0].figure[1].names[1]");
}

#[test]
fn an_axis_can_hide_its_labels_only() {
	let axis = |hide, hide_labels| Axis {
		hide,
		hide_labels,
		..Axis::default()
	};
	let grid = |shapes: &[Shape]| {
		let lines = shapes.iter().filter(|s| matches!(s, Shape::Line(_)));
		// the last one is the axis
		lines.count() - 1
	};
	let draw = |hide, labels| {
		let mut c = seven();
		c.figure.push(Part::Legend(Legend {
			hide: true,
			only: false,
		}));
		c.figure.push(Part::XAxis(axis(hide, labels)));
		c.figure.push(Part::YAxis(axis(hide, labels)));
		whole(&c).unwrap()
	};
	let (shown, quiet, hidden) = (draw(false, false), draw(false, true), draw(true, false));
	assert!(grid(&shown) > 4);
	assert_eq!(grid(&quiet), grid(&shown));
	assert_eq!(grid(&hidden), 0);
	assert!(!texts(&shown).is_empty());
	assert!(texts(&quiet).is_empty() && texts(&hidden).is_empty());
}

#[test]
fn a_panel_is_under_the_grid() {
	let mut c = seven();
	c.figure.push(Part::Panel(BLUE));
	let shapes = whole(&c).unwrap();
	let clip = shapes.iter().find_map(|s| match s {
		Shape::Clip(r) => Some(*r),
		_ => None,
	});
	let first = shapes
		.iter()
		.position(|s| matches!(s, Shape::Rect(_)))
		.unwrap();
	let Shape::Rect(panel) = &shapes[first] else {
		panic!()
	};
	let clip = clip.unwrap();
	assert_eq!(
		(panel.x, panel.y, panel.width),
		(clip.x, clip.y, clip.width)
	);
	assert_eq!(panel.fill, Some(BLUE));
	let grid = shapes[first..]
		.iter()
		.filter(|s| matches!(s, Shape::Line(_)));
	assert!(grid.count() > 4);
}
const BLUE: Color = Color([0, 0, 200]);

#[test]
fn shares_have_a_label_of_their_own() {
	let kind = Kind::Bar {
		bar_width: 0.9,
		category_gap: 0.0,
		labels: None,
		stacked: true,
		inside: None,
		percent: true,
	};
	let names = ["a", "a", "b", "b"];
	let values = [1.0, 3.0, 2.0, 2.0];
	let series = strs("s", &["p", "q", "p", "q"]);
	let upright = vec![strs("x", &names), nums("y", &values), series.clone()];
	let level = vec![nums("x", &values), strs("y", &names), series];
	for (data, other) in [(upright, "x"), (level, "y")] {
		let shapes = whole(&chart(kind, Some("s"), data)).unwrap();
		let found = texts(&shapes);
		assert!(found.contains(&"share (%)") && found.contains(&"100"));
		// the other axis keeps the name of its column
		assert!(found.contains(&other), "{found:?}");
	}
}

#[test]
fn what_lies_on_a_panel_can_be_read_there() {
	let kind = Kind::Bar {
		bar_width: 0.9,
		category_gap: 0.0,
		labels: Some(2),
		stacked: false,
		inside: None,
		percent: false,
	};
	let mut c = chart(
		kind,
		None,
		vec![strs("x", &["a", "b"]), nums("y", &[1.7, 3.0])],
	);
	c.figure.push(Part::Rule(Rule {
		on_x: false,
		value: 2.0,
		label: Some("limit".into()),
	}));
	c.figure.push(Part::Panel(color(0xffffff)));
	let (dark, fonts) = (color(0x070b12), Fonts::new(&[]).unwrap());
	let shapes = layout(0, &c, dark, &fonts, &mut Budget::new(0, 0)).unwrap();
	let ink = |name: &str| {
		let found = shapes.iter().find_map(|s| match s {
			Shape::Text(t) if t.text == name => Some(t.fill.0[0]),
			_ => None,
		});
		found.unwrap()
	};
	// dark on the light panel, and light on the dark page
	assert!(ink("1.7") < 128 && ink("limit") < 128);
	assert!(ink("a") > 128 && ink("x") > 128);
	assert_eq!(rects(&shapes)[1].fill, Some(ON_LIGHT[0]));
}

#[test]
fn values_of_very_large_bars_fit() {
	let labeled = Kind::Bar {
		stacked: false,
		inside: None,
		percent: false,
		bar_width: 0.9,
		category_gap: 0.0,
		labels: Some(3),
	};
	for v in [1e306, -1e306] {
		let c = chart(labeled, None, vec![strs("x", &["a"]), nums("y", &[v])]);
		assert!(texts(&whole(&c).unwrap()).contains(&if v > 0.0 { "1e306" } else { "-1e306" }));
	}
}

#[test]
fn an_error_never_asks_for_an_endless_chart() {
	let mut c = chart(SCATTER, None, vec![nums("x", &[1e299]), nums("y", &[1.0])]);
	c.width = 25.0;
	c.figure.push(Part::XAxis(Axis {
		bounds: Some((-1e-12, 1e300)),
		tick_step: Some(1e299),
		..Axis::default()
	}));
	let (path, message) = error(&c);
	assert_eq!(path, "items[0].width");
	assert_eq!(message, "the labels leave no room for the plot");
}

#[test]
fn a_line_at_zero_takes_its_color_from_the_panel() {
	let dark = color(0x101010);
	for (values, on_panel) in [
		([4.0, 3.0], false),
		([-4.0, -3.0], false),
		([4.0, -3.0], true),
	] {
		for upright in [true, false] {
			let mut c = chart(BAR, None, vec![strs("x", &["a", "b"]), nums("y", &values)]);
			if !upright {
				c = chart(BAR, None, vec![nums("x", &values), strs("y", &["a", "b"])]);
			}
			c.figure.push(Part::Panel(dark));
			let shapes = whole(&c).unwrap();
			let Some(Shape::Line(line)) = shapes.last() else {
				panic!("the axis is drawn last")
			};
			assert_eq!(line.x1 == line.x2, !upright);
			let paper = if on_panel { dark } else { color(0xffffff) };
			let want = Theme::on(paper).axis;
			assert_eq!(line.stroke.color, want, "{values:?} {upright}");
		}
	}
}
