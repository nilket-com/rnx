//! ADR 0518 A, for the core.
use super::*;
use crate::stats::Density;

const VIOLIN: Kind = Kind::Violin {
	bar_width: 0.8,
	category_gap: 0.0,
};
const VALUES: [f64; 5] = [1.0, 2.0, 3.0, 4.0, 10.0];

fn bounded() -> Axis {
	Axis {
		bounds: Some((0.0, 11.0)),
		..Axis::default()
	}
}
fn areas(shapes: &[Shape]) -> Vec<(Vec<(f64, f64)>, Color)> {
	let of = |s: &Shape| match s {
		Shape::Polygon(points, color) => Some((points.clone(), *color)),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}

/// `kernels/violin.rs` at ket 7cdf5e6d, in a plot of 440 by 440 with one
/// category in each 220 and values from 0 to 11: the center of the band less
/// the width of the curve, then back on the other side.
fn polariton(curve: &[(f64, f64)], center: f64, peak: f64) -> Vec<(f64, f64)> {
	let width_scale = 220.0 * 0.4;
	let y = |value: f64| 440.0 - value / 11.0 * 440.0;
	let down = curve
		.iter()
		.map(|(v, d)| (center - d / peak * width_scale, y(*v)));
	let up = curve
		.iter()
		.rev()
		.map(|(v, d)| (center + d / peak * width_scale, y(*v)));
	down.chain(up).collect()
}

#[test]
fn violins_are_where_polariton_draws_them() {
	let narrow = [5.0, 5.5, 6.0, 6.5, 7.0];
	let data = vec![
		strs("x", &["a", "a", "a", "a", "a", "b", "b", "b", "b", "b"]),
		nums("y", &[VALUES, narrow].concat()),
	];
	let mut c = chart(VIOLIN, None, data);
	c.figure.push(Part::YAxis(bounded()));
	let got = marks(&c, SQUARE).unwrap();
	let curves = [VALUES, narrow].map(|v| Density::new(v.to_vec(), 10.0).unwrap());
	// one scale for the figure: the narrow group has the peak
	let peak = curves[1].peak();
	assert!(curves[0].peak() < peak);
	let (areas, edges) = (areas(&got), lines(&got));
	assert_eq!((areas.len(), edges.len()), (2, 2));
	for (i, center) in [110.0, 330.0].into_iter().enumerate() {
		let want = polariton(&curves[i].curve, center, peak);
		assert_eq!(areas[i].0.len(), want.len());
		for (a, b) in areas[i].0.iter().zip(&want) {
			near(a.0, b.0);
			near(a.1, b.1);
		}
		// the edge goes around the area and ends where it starts
		assert_eq!(edges[i].len(), want.len() + 1);
		assert_eq!(edges[i].first(), edges[i].last());
		let Shape::Line(median) = &got[3 * i + 2] else {
			panic!("{:?}", got[3 * i + 2]);
		};
		let reach = curves[i].at_median / peak * 88.0;
		near(median.x1, center - reach);
		near(median.x2, center + reach);
		near(median.y1, 440.0 - curves[i].median * 40.0);
		near(median.y2, median.y1);
	}
}

#[test]
fn a_violin_ends_at_its_values_and_can_lie_down() {
	let data = vec![nums("x", &VALUES), strs("y", &["a"; 5])];
	let mut c = chart(VIOLIN, None, data);
	c.figure.push(Part::XAxis(bounded()));
	let got = areas(&marks(&c, SQUARE).unwrap());
	let points = &got[0].0;
	let ends = |of: fn(&(f64, f64)) -> f64| {
		let all = points.iter().map(of);
		(
			all.clone().fold(f64::MAX, f64::min),
			all.fold(f64::MIN, f64::max),
		)
	};
	let (left, right) = ends(|p| p.0);
	near(left, 40.0);
	near(right, 400.0);
	let (top, bottom) = ends(|p| p.1);
	assert!(top >= 44.0 && bottom <= 396.0 && bottom - top > 340.0);
	near(top + bottom, 440.0);
	assert!(whole(&c).is_ok());
}

#[test]
fn groups_of_a_violin_stand_as_those_of_a_box() {
	let data = vec![
		strs("x", &["b", "a", "b", "b", "a", "b", "b"]),
		nums("y", &[1.0, 7.0, 2.0, 5.0, 7.0, 6.0, 9.0]),
		strs("s", &["p", "p", "p", "q", "p", "q", "q"]),
	];
	let mut c = chart(VIOLIN, Some("s"), data);
	c.figure.push(Part::YAxis(bounded()));
	let got = marks(&c, SQUARE).unwrap();
	// b/p, b/q and a/p, whose values are equal and have a line only
	let areas = areas(&got);
	assert_eq!(areas.len(), 2);
	for (area, (center, color)) in areas
		.iter()
		.zip([(55.0, ON_LIGHT[0]), (165.0, ON_LIGHT[1])])
	{
		assert_eq!(area.1, color);
		near((area.0[0].0 + area.0[area.0.len() - 1].0) / 2.0, center);
	}
	let Some(Shape::Line(equal)) = got.last() else {
		panic!()
	};
	near(equal.x1, 275.0 - 22.0);
	near(equal.x2, 275.0 + 22.0);
	near(equal.y1, 160.0);
	// a group without a value keeps its place
	c.data[1].values = Values::Numbers(vec![Some(1.0), None, Some(2.0), None, None, None, None]);
	assert_eq!(marks(&c, SQUARE).unwrap().len(), 3);
	assert!(texts(&whole(&c).unwrap()).contains(&"a"));
}

#[test]
fn violins_of_two_marks_share_one_scale() {
	let after = [5.0, 5.5, 6.0, 6.5, 7.0];
	let data = vec![
		strs("x", &["a"; 5]),
		nums("before", &VALUES),
		nums("after", &after),
	];
	let mut c = chart(VIOLIN, None, data);
	let Some(Part::Mark(first)) = c.figure.first_mut() else {
		panic!()
	};
	first.y = "before".into();
	also(&mut c, VIOLIN, "x", "after", None);
	c.figure.push(Part::YAxis(bounded()));
	let areas = areas(&marks(&c, SQUARE).unwrap());
	let curves = [&VALUES, &after].map(|v| Density::new(v.to_vec(), 10.0).unwrap());
	let peak = curves[1].peak();
	assert_eq!(areas.len(), 2);
	// two slots of 220, side by side, and the first is not as wide
	for ((area, _), (curve, center)) in areas.iter().zip(curves.iter().zip([110.0, 330.0])) {
		let left = area.iter().map(|p| p.0).fold(f64::MAX, f64::min);
		near(left, center - 88.0 * curve.peak() / peak);
	}
}

#[test]
fn violins_refuse_what_they_cannot_draw() {
	let data = vec![strs("x", &["a", "a"]), nums("y", &[1.0, 2.0])];
	let fails = |kind: Kind, data: &[Column], part: Option<Part>| {
		let mut c = chart(kind, None, data.to_vec());
		c.figure.extend(part);
		path(&c)
	};
	let log = Part::YAxis(log(None));
	assert_eq!(fails(VIOLIN, &data, Some(log)), "items[0].figure[1].scale");
	let both = [nums("x", &[1.0]), nums("y", &[1.0])];
	assert_eq!(fails(VIOLIN, &both, None), "items[0].figure[0].x");
	for (bar_width, category_gap, field) in [
		(0.0, 0.0, "bar_width"),
		(1.1, 0.0, "bar_width"),
		(0.5, 1.0, "category_gap"),
	] {
		let kind = Kind::Violin {
			bar_width,
			category_gap,
		};
		assert_eq!(
			fails(kind, &data, None),
			format!("items[0].figure[0].{field}")
		);
	}
	// a violin and a box of one category and series would cover each other
	let mut c = chart(VIOLIN, None, data);
	also(&mut c, BOX, "x", "y", None);
	assert_eq!(path(&c), "items[0].data.x[0]");
}
