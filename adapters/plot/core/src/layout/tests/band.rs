//! ADR 0518 J, for the core.
use super::*;

/// The rows are x, lower, middle and upper.
fn band(rows: &[[f64; 4]], middle: bool) -> Chart {
	let of = |i: usize| rows.iter().map(|r| r[i]).collect::<Vec<_>>();
	let data = vec![
		nums("x", &of(0)),
		nums("y", &of(3)),
		nums("l", &of(1)),
		nums("m", &of(2)),
	];
	let mut c = chart(Kind::Band, None, data);
	set(&mut c, |mark| {
		mark.lower = Some("l".into());
		mark.middle = middle.then(|| "m".into());
	});
	c
}
fn set(c: &mut Chart, change: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	change(mark);
}
fn within(c: &mut Chart, x: (f64, f64), y: (f64, f64)) {
	let axis = |bounds| Axis {
		bounds: Some(bounds),
		..Axis::default()
	};
	c.figure.push(Part::XAxis(axis(x)));
	c.figure.push(Part::YAxis(axis(y)));
}
fn hide(c: &mut Chart, column: usize, row: usize) {
	let Values::Numbers(list) = &mut c.data[column].values else {
		unreachable!("numbers")
	};
	list[row] = None;
}
fn areas(shapes: &[Shape]) -> Vec<(Vec<(f64, f64)>, Color)> {
	let of = |s: &Shape| match s {
		Shape::Area(points, color) => Some((points.clone(), *color)),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
fn same(got: &[(f64, f64)], want: &[(f64, f64)]) {
	assert_eq!(got.len(), want.len(), "{got:?}");
	for (a, b) in got.iter().zip(want) {
		near(a.0, b.0);
		near(a.1, b.1);
	}
}
const THREE: [[f64; 4]; 3] = [
	[0.0, 1.0, 2.0, 3.0],
	[5.0, 2.0, 2.0, 6.0],
	[10.0, 4.0, 8.0, 8.0],
];

#[test]
fn an_area_goes_along_the_upper_side_and_back() {
	let mut c = band(&THREE, true);
	within(&mut c, (0.0, 10.0), (0.0, 10.0));
	let got = marks(&c, SQUARE).unwrap();
	let want = [
		(0.0, 308.0),
		(220.0, 176.0),
		(440.0, 88.0),
		(440.0, 264.0),
		(220.0, 352.0),
		(0.0, 396.0),
	];
	let area = areas(&got);
	assert_eq!(area.len(), 1);
	same(&area[0].0, &want);
	assert_eq!(area[0].1, ON_LIGHT[0]);
	// the middle lies over the area, in its color
	let Shape::Path(path, stroke) = &got[1] else {
		panic!("the middle comes after the area")
	};
	let path: Vec<_> = path.iter().map(|p| p.unwrap()).collect();
	same(&path, &[(0.0, 352.0), (220.0, 352.0), (440.0, 88.0)]);
	assert_eq!((stroke.color, stroke.width), (ON_LIGHT[0], 2.5));
	let without = band(&THREE, false);
	assert!(lines(&marks(&without, SQUARE).unwrap()).is_empty());
	// the axis has the name of the middle, or of both sides
	assert!(texts(&whole(&band(&THREE, true)).unwrap()).contains(&"m"));
	assert!(texts(&whole(&without).unwrap()).contains(&"l / y"));
}

#[test]
fn a_gap_and_a_series_divide_the_area() {
	let row = |x: f64| [x, 1.0, 2.0, 3.0];
	let rows = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(row);
	for column in 0..4 {
		let mut c = band(&rows, true);
		hide(&mut c, column, 2);
		let sizes: Vec<_> = areas(&marks(&c, SQUARE).unwrap())
			.iter()
			.map(|a| a.0.len())
			.collect();
		assert_eq!(sizes, [4, 6], "without column {column}");
	}
	// a piece of one row has no area
	let mut c = band(&rows, true);
	hide(&mut c, 2, 1);
	let got = marks(&c, SQUARE).unwrap();
	assert_eq!((areas(&got).len(), lines(&got).len()), (1, 1));

	// the rows of the series may be mixed, and a gap belongs to its own
	let mut c = band(&[0.0, 0.0, 1.0, 1.0, 2.0, 2.0].map(row), false);
	c.data.push(strs("s", &["a", "b", "a", "b", "a", "b"]));
	set(&mut c, |mark| mark.series = Some("s".into()));
	let got = areas(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.len(), 2);
	assert_eq!((got[0].1, got[1].1), (ON_LIGHT[0], ON_LIGHT[1]));
	hide(&mut c, 1, 2);
	assert_eq!(areas(&marks(&c, SQUARE).unwrap()).len(), 1);
}

#[test]
fn an_area_is_cut_far_outside_the_plot() {
	let mut c = band(&[[0.0, 0.0, 0.0, 10.0], [1e6, 0.0, 0.0, 10.0]], false);
	within(&mut c, (0.0, 10.0), (0.0, 10.0));
	let got = areas(&marks(&c, SQUARE).unwrap());
	// one plot side more
	same(
		&got[0].0,
		&[(0.0, 0.0), (880.0, 0.0), (880.0, 440.0), (0.0, 440.0)],
	);
	// out of sight on one side
	let mut c = band(&[[50.0, 0.0, 0.0, 1.0], [60.0, 0.0, 0.0, 1.0]], false);
	within(&mut c, (0.0, 10.0), (0.0, 10.0));
	assert!(areas(&marks(&c, SQUARE).unwrap()).is_empty());
	// the plot is inside the area, and no vertex is in it
	let mut c = band(
		&[[-50.0, -90.0, 0.0, 90.0], [60.0, -90.0, 0.0, 90.0]],
		false,
	);
	within(&mut c, (0.0, 10.0), (0.0, 10.0));
	let got = areas(&marks(&c, SQUARE).unwrap());
	let (xs, ys): (Vec<f64>, Vec<f64>) = got[0].0.iter().copied().unzip();
	let low = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
	let high = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
	assert_eq!(
		[low(&xs), high(&xs), low(&ys), high(&ys)],
		[-440.0, 880.0, -440.0, 880.0]
	);
	// too far for a cut
	let mut c = band(&[[0.0, 0.0, 0.0, 10.0], [1e300, 0.0, 0.0, 10.0]], false);
	within(&mut c, (0.0, 1e-300), (0.0, 10.0));
	assert!(path(&c).starts_with("items[0].data.x["));
}

#[test]
fn a_band_refuses_what_is_no_band() {
	let wrong = |row: [f64; 4]| path(&band(&[THREE[0], row, THREE[2]], true));
	assert_eq!(wrong([0.0, 1.0, 2.0, 3.0]), "items[0].data.x[1]");
	assert_eq!(wrong([5.0, 4.0, 3.5, 3.0]), "items[0].data.l[1]");
	assert_eq!(wrong([5.0, 1.0, 0.5, 3.0]), "items[0].data.m[1]");
	assert_eq!(wrong([5.0, 1.0, 3.5, 3.0]), "items[0].data.m[1]");
	// a side may touch the other one
	assert!(whole(&band(&[THREE[0], [5.0, 3.0, 3.0, 3.0]], true)).is_ok());
	// x goes on after a gap
	let mut c = band(&[THREE[1], THREE[0], THREE[0]], false);
	hide(&mut c, 1, 1);
	assert_eq!(path(&c), "items[0].data.x[2]");

	let mut c = band(&THREE, true);
	c.figure.push(Part::YAxis(Axis {
		scale: Some(crate::Scale::Log),
		..Axis::default()
	}));
	assert!(whole(&c).is_ok());
	c.data[2] = nums("l", &[0.0, 1.0, 1.0]);
	assert_eq!(path(&c), "items[0].data.l[0]");

	let mut c = band(&THREE, true);
	set(&mut c, |mark| mark.lower = None);
	assert_eq!(path(&c), "items[0].figure[0].lower");
	for (column, field) in [(1, "upper"), (2, "lower"), (3, "middle")] {
		let mut c = band(&THREE, true);
		let name = c.data[column].name.clone();
		c.data[column] = strs(&name, &["a", "b", "c"]);
		assert_eq!(path(&c), format!("items[0].figure[0].{field}"));
	}
	let waterfall = Kind::Waterfall {
		bar_width: 0.9,
		category_gap: 0.0,
		labels: None,
	};
	for (field, kind) in [
		("lower", LINE),
		("middle", LINE),
		("lower", waterfall),
		("middle", waterfall),
		("size", LINE),
		("value", LINE),
		("size", waterfall),
		("value", waterfall),
	] {
		let mut c = band(&THREE, false);
		if kind != LINE {
			c.data[0] = strs("x", &["a", "b", "c"]);
		}
		set(&mut c, |mark| {
			mark.kind = kind;
			mark.lower = (field == "lower").then(|| "l".into());
			mark.middle = (field == "middle").then(|| "m".into());
			mark.size = (field == "size").then(|| "m".into());
			mark.value = (field == "value").then(|| "m".into());
		});
		assert_eq!(path(&c), format!("items[0].figure[0].{field}"));
	}
}
