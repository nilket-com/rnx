//! ADR 0518 M, for the core.
use super::*;

const PIE: Kind = Kind::Pie {
	inside: None,
	percent: false,
};
fn written(percent: bool) -> Kind {
	Kind::Pie {
		inside: Some(3),
		percent,
	}
}
fn pie(kind: Kind, parts: &[(&str, f64)]) -> Chart {
	let data = vec![
		strs("x", &parts.iter().map(|p| p.0).collect::<Vec<_>>()),
		nums("y", &parts.iter().map(|p| p.1).collect::<Vec<_>>()),
	];
	let mut c = chart(kind, None, data);
	c.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	c
}
/// The slices with their color, and the first and the last place on the rim.
type Seen = (Color, (f64, f64), (f64, f64));
fn slices(shapes: &[Shape]) -> Vec<Seen> {
	let of = |s: &Shape| match s {
		Shape::Polygon(p, color) => Some((*color, p[1], p[p.len() - 1])),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
fn same(a: (f64, f64), b: (f64, f64)) {
	near(a.0, b.0);
	near(a.1, b.1);
}

#[test]
fn slices_go_clockwise_from_the_right() {
	// the chart is 400 by 300, so the radius is 120
	let c = pie(PIE, &[("a", 1.0), ("b", 1.0), ("none", 0.0), ("c", 2.0)]);
	let shapes = whole(&c).unwrap();
	let got = slices(&shapes);
	assert_eq!(got.len(), 3);
	let (right, below, left) = ((320.0, 150.0), (200.0, 270.0), (80.0, 150.0));
	same(got[0].1, right);
	same(got[0].2, below);
	same(got[1].1, below);
	same(got[1].2, left);
	same(got[2].1, left);
	same(got[2].2, right);
	// a slice without a value keeps its color in the legend
	let colors = [ON_LIGHT[0], ON_LIGHT[1], ON_LIGHT[3]];
	assert_eq!([got[0].0, got[1].0, got[2].0], colors);
	// a line of the page between two slices
	let ends: Vec<_> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Line(l) => Some((l.x2, l.y2, l.stroke.color)),
			_ => None,
		})
		.collect();
	assert_eq!(ends.len(), 3);
	assert_eq!(ends[0].2, color(0xffffff));
	same((ends[1].0, ends[1].1), below);
	// each vertex is on the circle, and no side is far from it
	for shape in &shapes {
		let Shape::Polygon(p, _) = shape else {
			continue;
		};
		same(p[0], (200.0, 150.0));
		for pair in p[1..].windows(2) {
			let half = ((pair[0].0 + pair[1].0) / 2.0, (pair[0].1 + pair[1].1) / 2.0);
			let away = |p: (f64, f64)| (p.0 - 200.0).hypot(p.1 - 150.0);
			near(away(pair[0]), 120.0);
			assert!(away(half) > 119.979, "{}", away(half));
		}
	}

	let mut c = c.clone();
	let names = ["c", "none", "b", "a"].map(String::from);
	c.figure.push(Part::SeriesOrder(names.to_vec()));
	let got = slices(&whole(&c).unwrap());
	same(got[0].1, right);
	same(got[0].2, left);
	assert_eq!(got[0].0, ON_LIGHT[0]);
}

#[test]
fn one_slice_is_a_circle() {
	for parts in [&[("a", 3.0)][..], &[("a", 0.0), ("b", 3.0), ("c", 0.0)]] {
		let shapes = whole(&pie(PIE, parts)).unwrap();
		let got = slices(&shapes);
		assert_eq!(got.len(), 1);
		same(got[0].1, got[0].2);
		assert!(!shapes.iter().any(|s| matches!(s, Shape::Line(_))));
	}
	let shapes = whole(&pie(written(false), &[("a", 3.0)])).unwrap();
	let Some(Shape::Text(t)) = shapes.last() else {
		panic!("a text")
	};
	same((t.x, t.y), (200.0, 150.0 + MIDDLE * TICK));
	assert!(slices(&whole(&pie(PIE, &[])).unwrap()).is_empty());
	// the sum of these is not finite, or too small to be divided
	for v in [1.7e308, 5e-324] {
		let shapes = whole(&pie(written(true), &[("a", v), ("b", v)])).unwrap();
		same(slices(&shapes)[0].2, (80.0, 150.0));
		assert_eq!(texts(&shapes), ["50%", "50%"]);
	}
}

#[test]
fn a_text_stands_in_its_slice() {
	let parts = [("a", 6.0), ("b", 0.1), ("c", 1.9), ("d", 0.0)];
	let shapes = whole(&pie(written(false), &parts)).unwrap();
	// there is no room in the second one, and nothing to see of the last
	assert_eq!(texts(&shapes), ["6", "1.9"]);
	let shapes = whole(&pie(written(true), &parts)).unwrap();
	assert_eq!(texts(&shapes), ["75%", "23.8%"]);
	let Some(Shape::Text(t)) = shapes.iter().find(|s| matches!(s, Shape::Text(_))) else {
		panic!("a text")
	};
	// three quarters have their middle at three eighths
	let turn = 0.375 * std::f64::consts::TAU;
	near(t.x, 200.0 + 0.65 * 120.0 * turn.cos());
	near(t.y, 150.0 + 0.65 * 120.0 * turn.sin() + MIDDLE * TICK);
	// all of it is in its slice, as it is with ten equal parts of a small pie
	let mut c = pie(written(false), &[("a", 1.0), ("b", 1.0), ("c", 1e9)]);
	assert_eq!(texts(&whole(&c).unwrap()), ["1e9"]);
	c.width = 40.0;
	c.height = 40.0;
	assert!(texts(&whole(&c).unwrap()).is_empty());
}

#[test]
fn a_pie_refuses_what_is_no_part() {
	let one = [("a", 1.0), ("b", 2.0)];
	assert_eq!(
		path(&pie(PIE, &[("a", 1.0), ("b", -1.0)])),
		"items[0].data.y[1]"
	);
	assert_eq!(
		path(&pie(PIE, &[("a", 1.0), ("a", 1.0)])),
		"items[0].data.x[1]"
	);
	assert_eq!(path(&pie(PIE, &[("a", 0.0)])), "items[0].data.y");
	let mut c = pie(PIE, &one);
	c.data[1] = Column {
		name: "y".into(),
		values: Values::Numbers(vec![Some(1.0), None]),
	};
	assert_eq!(path(&c), "items[0].data.y[1]");
	let names: Vec<String> = (0..9).map(|i| i.to_string()).collect();
	let many: Vec<_> = names.iter().map(|n| (n.as_str(), 1.0)).collect();
	assert_eq!(path(&pie(PIE, &many)), "items[0].figure[0].x");

	for part in [
		Part::XAxis(Axis::default()),
		Part::YAxis(Axis::default()),
		Part::Panel(color(0xeeeeee)),
	] {
		let mut c = pie(PIE, &one);
		c.figure.push(part);
		assert_eq!(path(&c), "items[0].figure[2]");
	}
	let mut c = pie(PIE, &one);
	also(&mut c, BARS, "x", "y", None);
	assert_eq!(path(&c), "items[0].figure[0]");
	let mut c = pie(PIE, &one);
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.series = Some("x".into());
	assert_eq!(path(&c), "items[0].figure[0].series");
	let c = pie(
		Kind::Pie {
			inside: None,
			percent: true,
		},
		&one,
	);
	assert_eq!(path(&c), "items[0].figure[0].percent");
	let mut c = pie(PIE, &one);
	c.height = 10.0;
	assert_eq!(path(&c), "items[0].height");
	c.height = 100.0;
	c.width = 10.0;
	assert_eq!(path(&c), "items[0].width");
}
