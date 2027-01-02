//! ADR 0518 B, for the core.
use super::marks::{hexagon, ramp};
use super::*;

const HEXBIN: Kind = Kind::Hexbin { radius: 10.0 };

fn axis(low: f64, high: f64) -> Axis {
	Axis {
		bounds: Some((low, high)),
		..Axis::default()
	}
}
/// A chart of points between fixed bounds.
fn bounded(points: &[(f64, f64)], high: f64) -> Chart {
	let of = |i: fn(&(f64, f64)) -> f64| points.iter().map(i).collect::<Vec<_>>();
	let data = vec![nums("x", &of(|p| p.0)), nums("y", &of(|p| p.1))];
	let mut c = chart(HEXBIN, None, data);
	c.figure.push(Part::XAxis(axis(0.0, high)));
	c.figure.push(Part::YAxis(axis(0.0, high)));
	c
}
fn cells(shapes: &[Shape]) -> Vec<(Vec<(f64, f64)>, Color)> {
	let of = |s: &Shape| match s {
		Shape::Polygon(points, color) => Some((points.clone(), *color)),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
fn clip(shapes: &[Shape]) -> Rect {
	let of = |s: &Shape| match s {
		Shape::Clip(r) => Some(*r),
		_ => None,
	};
	shapes.iter().find_map(of).unwrap()
}
/// `center_for_axial` of Polariton at ket 7cdf5e6d, for a radius of 1.
fn center((q, r): (i32, i32)) -> (f64, f64) {
	(
		3.0f64.sqrt() * (f64::from(q) + f64::from(r) / 2.0),
		1.5 * f64::from(r),
	)
}

#[test]
fn a_point_is_in_the_hexagon_with_the_nearest_center() {
	let mut state = 9u64;
	let mut next = || {
		state = state
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1);
		(state >> 11) as f64 / (1u64 << 53) as f64 * 40.0
	};
	for _ in 0..10_000 {
		let (x, y) = (next(), next());
		let far = |cell| {
			let (a, b) = center(cell);
			(a - x).hypot(b - y)
		};
		let (q, r) = hexagon(x, y, 1.0);
		let found = far((q, r));
		assert!(found <= 1.0 + 1e-12, "{x} {y}");
		for (dq, dr) in [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)] {
			assert!(found <= far((q + dq, r + dr)) + 1e-12, "{x} {y}");
		}
	}
	// Polariton's own case: between two centers, the even place
	assert_eq!(hexagon(10.0 * 3.0f64.sqrt() / 2.0, 0.0, 10.0), (0, 0));
	// corners, where the order of the arithmetic decides
	for (y, radius, want) in [
		(10.0, 10.0, (-1, 1)),
		(37.75, 25.0, (-1, 1)),
		(7.0, 7.0, (-1, 1)),
		(4.75, 3.0, (0, 1)),
	] {
		assert_eq!(hexagon(0.0, y, radius), want, "{y} {radius}");
	}
}

#[test]
fn hexagons_are_where_polariton_draws_them() {
	// near the center of q = 7 and r = 9, and in the left upper corner
	let got = marks(&bounded(&[(200.0, 304.0), (0.0, 440.0)], 440.0), SQUARE).unwrap();
	let cells = cells(&got);
	assert_eq!(cells.len(), 2);
	for ((points, _), at) in cells.iter().zip([(0, 0), (7, 9)]) {
		let (x, y) = center(at);
		let half = 10.0 * 3.0f64.sqrt() / 2.0;
		let want = [
			(half, -5.0),
			(half, 5.0),
			(0.0, 10.0),
			(-half, 5.0),
			(-half, -5.0),
			(0.0, -10.0),
		];
		assert_eq!(points.len(), 6);
		for (p, corner) in points.iter().zip(want) {
			near(p.0, 10.0 * x + corner.0);
			near(p.1, 10.0 * y + corner.1);
		}
	}
	let edges = lines(&got);
	assert_eq!(edges.len(), 2);
	assert_eq!((edges[0].len(), edges[0][0]), (7, edges[0][6]));
}

#[test]
fn colors_go_from_zero_to_the_largest_count() {
	assert_eq!(ramp(&VIRIDIS, 0.0), VIRIDIS[0]);
	assert_eq!(ramp(&VIRIDIS, 1.0), VIRIDIS[4]);
	assert_eq!(ramp(&[color(0), color(0xffffff)], 0.5), color(0x808080));
	// four points, one, and one outside of the bounds
	let points = [
		(1.0, 1.0),
		(1.0, 1.0),
		(1.0, 1.0),
		(1.0, 1.0),
		(9.0, 9.0),
		(11.0, 1.0),
	];
	let mut c = bounded(&points, 10.0);
	let shapes = whole(&c).unwrap();
	let mut colors: Vec<Color> = cells(&shapes).iter().map(|c| c.1).collect();
	colors.sort_by_key(|c| c.0);
	assert_eq!(colors, [VIRIDIS[1], VIRIDIS[4]]);
	let texts = texts(&shapes);
	let n = texts.len();
	assert_eq!(texts[n - 3..], ["count", "4", "0"]);
	c.figure
		.push(Part::Palette(vec![color(0), color(0xff0000)]));
	let colors: Vec<Color> = cells(&whole(&c).unwrap()).iter().map(|c| c.1).collect();
	assert!(colors.contains(&color(0xff0000)) && colors.contains(&color(0x400000)));
}

#[test]
fn the_key_has_its_room_before_the_counts() {
	let inside = whole(&bounded(&[(1.0, 1.0), (2.0, 2.0)], 10.0)).unwrap();
	let outside = whole(&bounded(&[(11.0, 1.0), (12.0, 2.0)], 10.0)).unwrap();
	assert!(texts(&inside).contains(&"count"));
	assert!(!texts(&outside).contains(&"count"));
	assert_eq!(clip(&inside), clip(&outside));
	// more points need more digits
	let many = whole(&bounded(&[(1.0, 1.0); 1_000], 10.0)).unwrap();
	assert!(clip(&many).width < clip(&inside).width);
	let c = bounded(&[(1.0, 1.0)], 10.0);
	for s in whole(&c).unwrap() {
		if let Shape::Rect(r) = s {
			assert!(r.x + r.width <= c.x + c.width && r.y + r.height <= c.y + c.height);
		}
	}
	let mut hidden = c.clone();
	hidden.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	let hidden = whole(&hidden).unwrap();
	assert!(!texts(&hidden).contains(&"count"));
	assert!(clip(&hidden).width > clip(&inside).width);
	let mut low = c;
	low.height = 100.0;
	let (at, message) = error(&low);
	assert_eq!(at, "items[0].height");
	assert!(message.contains("the key of the colors"), "{message}");
}

#[test]
fn a_hexbin_refuses_what_it_cannot_draw() {
	let fails = |change: fn(&mut Chart)| {
		let mut c = bounded(&[(1.0, 1.0)], 10.0);
		change(&mut c);
		path(&c)
	};
	let first = "items[0].figure[0]";
	assert_eq!(
		fails(|c| c.data[0] = strs("x", &["a"])),
		format!("{first}.x")
	);
	assert_eq!(
		fails(|c| c.data[1] = strs("y", &["a"])),
		format!("{first}.y")
	);
	assert_eq!(
		fails(|c| c.figure = chart(HEXBIN, Some("x"), vec![]).figure),
		format!("{first}.series")
	);
	for radius in [0.0, 0.9, 1e5, f64::NAN] {
		let mut c = bounded(&[(1.0, 1.0)], 10.0);
		c.figure = chart(Kind::Hexbin { radius }, None, vec![]).figure;
		assert_eq!(path(&c), format!("{first}.radius"), "{radius}");
	}
	assert_eq!(fails(|c| also(c, DOTS, "x", "y", None)), first);
	assert_eq!(
		fails(|c| c.figure[1] = Part::XAxis(log(None))),
		"items[0].figure[1].scale"
	);
	assert_eq!(
		fails(|c| c.figure.push(Part::Palette(vec![color(0)]))),
		"items[0].figure[3].colors"
	);
	assert_eq!(
		fails(|c| {
			c.figure.push(Part::Legend(Legend {
				hide: false,
				only: true,
			}));
		}),
		"items[0].figure[3].only"
	);
}

#[test]
fn a_hexbin_pays_for_its_hexagons() {
	// one point in each of 100 by 100 places, 4.4 radii apart
	let points: Vec<(f64, f64)> = (0..10_000)
		.map(|i| (f64::from(i % 100) + 0.5, f64::from(i / 100) + 0.5))
		.collect();
	let mut c = bounded(&points, 100.0);
	c.figure[0] = Part::Mark(Mark {
		kind: Kind::Hexbin { radius: 1.0 },
		x: "x".into(),
		y: "y".into(),
		series: None,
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
	});
	let left = |shapes: usize| {
		let mut draw_budget = Budget::new(0, 0);
		draw_budget.shapes = shapes;
		let at = Paths { item: 0, chart: &c };
		let parts = parts(&at).unwrap();
		let plan = plan(&at, &parts, &mut Budget::new(0, 0)).unwrap();
		let fonts = Fonts::new(&[]).unwrap();
		let mut draw = Draw {
			measure: &Measure { fonts: &fonts },
			at: &at,
			plan: &plan,
			inner: SQUARE,
			colors: &VIRIDIS,
			paper: color(0xffffff),
			ink: color(0x191919),
			out: Vec::new(),
			labeled: Vec::new(),
			filled: Vec::new(),
			named: Vec::new(),
			most: 0,
		};
		draw.draw(&mut draw_budget)
			.map(|()| (draw_budget.shapes, draw.most))
	};
	assert_eq!(left(130_000).unwrap(), (0, 1));
	assert!(left(129_999).is_err());
}
