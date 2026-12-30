//! ADR 0518 L, for the core.
use super::*;

const AREA: Kind = Kind::Area { percent: false };
const SHARES: Kind = Kind::Area { percent: true };

/// Rows of an x, a number and a series.
fn area(kind: Kind, rows: &[(f64, Option<f64>, &str)]) -> Chart {
	let data = vec![
		nums("x", &rows.iter().map(|r| r.0).collect::<Vec<_>>()),
		Column {
			name: "y".into(),
			values: Values::Numbers(rows.iter().map(|r| r.1).collect()),
		},
		strs("s", &rows.iter().map(|r| r.2).collect::<Vec<_>>()),
	];
	let mut c = chart(kind, Some("s"), data);
	c.figure.push(Part::YAxis(Axis {
		bounds: Some((0.0, if kind == AREA { 10.0 } else { 100.0 })),
		..Axis::default()
	}));
	c.figure.push(Part::XAxis(Axis {
		bounds: Some((0.0, 4.0)),
		..Axis::default()
	}));
	c
}
/// The upper sides of the areas as numbers, with their color and the number
/// of their vertices.
fn tops(c: &Chart) -> Vec<(Color, Vec<f64>, usize)> {
	let of = |s: &Shape| match s {
		Shape::Polygon(p, color) => {
			let top = p[..p.len() / 2].iter().map(|p| 440.0 - p.1).collect();
			Some((*color, top, p.len()))
		}
		_ => None,
	};
	marks(c, SQUARE).unwrap().iter().filter_map(of).collect()
}
fn same(got: &[f64], want: &[f64]) {
	assert_eq!(got.len(), want.len(), "{got:?}");
	for (a, b) in got.iter().zip(want) {
		near(*a, *b);
	}
}

#[test]
fn each_series_lies_on_the_one_before() {
	// in no order of x, and b has no row at 2
	let rows = [
		(4.0, Some(3.0), "a"),
		(0.0, Some(1.0), "a"),
		(2.0, Some(2.0), "a"),
		(0.0, Some(4.0), "b"),
		(4.0, Some(2.0), "b"),
	];
	let c = area(AREA, &rows);
	let got = marks(&c, SQUARE).unwrap();
	let Shape::Polygon(first, _) = &got[0] else {
		panic!("the lowest area comes first")
	};
	let want = [
		(0.0, 396.0),
		(220.0, 352.0),
		(440.0, 308.0),
		(440.0, 440.0),
		(220.0, 440.0),
		(0.0, 440.0),
	];
	assert_eq!(first.len(), want.len());
	for (a, b) in first.iter().zip(want) {
		near(a.0, b.0);
		near(a.1, b.1);
	}
	let areas = tops(&c);
	assert_eq!((areas[0].0, areas[1].0), (ON_LIGHT[0], ON_LIGHT[1]));
	same(&areas[1].1, &[220.0, 88.0, 220.0]);
	// a line of the paper on all but the top one
	let Shape::Path(path, stroke) = &got[2] else {
		panic!("a line between the areas")
	};
	assert_eq!((path.len(), stroke.color), (3, color(0xffffff)));
	assert_eq!(got.len(), 3);
	// where nothing lies on an area, it has no line
	let above = [0.0, 1.0, 0.0, 0.0, 0.0, 2.0].iter().enumerate();
	let mut rows: Vec<_> = (0..6).map(|i| (f64::from(i), Some(1.0), "a")).collect();
	rows.extend(above.map(|(i, v)| (i as f64, Some(*v), "b")));
	let drawn = lines(&marks(&area(AREA, &rows), SQUARE).unwrap());
	assert_eq!(drawn.len(), 1);
	let xs: Vec<_> = drawn[0].iter().map(|p| p.map(|p| p.0)).collect();
	let mut want = [0.0, 110.0, 220.0, 0.0, 440.0, 550.0].map(Some);
	want[3] = None;
	assert_eq!(xs, want);
	// the order of the series is the order of the areas
	let mut c = c.clone();
	c.figure
		.push(Part::SeriesOrder(vec!["b".into(), "a".into()]));
	let areas = tops(&c);
	same(&areas[0].1, &[176.0, 0.0, 88.0]);
	same(&areas[1].1, &[220.0, 88.0, 220.0]);
	assert_eq!(areas[0].0, ON_LIGHT[0]);
}

#[test]
fn shares_end_at_a_hundred() {
	let rows = |scale: f64| {
		[
			(0.0, Some(scale), "a"),
			(0.0, Some(3.0 * scale), "b"),
			(4.0, Some(scale), "a"),
			(4.0, Some(0.0), "b"),
		]
	};
	for scale in [1.0, 0.1, 5e-324, 5e307] {
		let areas = tops(&area(SHARES, &rows(scale)));
		same(&areas[0].1, &[110.0, 440.0]);
		assert_eq!(areas[1].1, [440.0, 440.0], "{scale}");
	}
	let mut c = area(SHARES, &rows(1.0));
	c.figure.remove(1);
	assert!(texts(&whole(&c).unwrap()).contains(&"share (%)"));
	// nothing has no shares
	let rows = [
		(0.0, Some(1.0), "a"),
		(1.0, Some(2.0), "a"),
		(2.0, Some(0.0), "a"),
		(3.0, Some(1.0), "a"),
		(4.0, Some(1.0), "a"),
	];
	assert_eq!(tops(&area(SHARES, &rows)).len(), 2);
	assert_eq!(tops(&area(AREA, &rows)).len(), 1);
}

#[test]
fn an_x_without_a_number_divides_the_areas() {
	let rows = |b: Option<f64>| {
		[
			(0.0, Some(1.0), "a"),
			(1.0, Some(1.0), "a"),
			(2.0, None, "a"),
			(3.0, Some(1.0), "a"),
			(4.0, Some(1.0), "a"),
			(2.0, b, "b"),
		]
	};
	// one series is zero there, as the other one has a number
	let areas = tops(&area(AREA, &rows(Some(2.0))));
	assert_eq!(areas.len(), 2);
	same(&areas[0].1, &[44.0, 44.0, 0.0, 44.0, 44.0]);
	same(&areas[1].1, &[44.0, 44.0, 88.0, 44.0, 44.0]);
	let areas = tops(&area(AREA, &rows(None)));
	assert_eq!(areas.iter().map(|a| a.2).collect::<Vec<_>>(), [4; 4]);
	// one x has no area
	assert!(tops(&area(AREA, &[(1.0, Some(1.0), "a")])).is_empty());
	assert!(whole(&area(AREA, &[])).is_ok());

	// names have the order of the axis, and the range starts at zero
	let mut c = area(AREA, &rows(None)[..2]);
	c.data[0] = strs("x", &["Mon", "Tue"]);
	c.figure.truncate(1);
	let shapes = whole(&c).unwrap();
	let shown = texts(&shapes);
	assert!(shown.contains(&"Mon") && shown.contains(&"0"), "{shown:?}");
}

#[test]
fn an_area_refuses_what_it_cannot_stack() {
	let c = area(AREA, &[(0.0, Some(1.0), "a"), (1.0, Some(-1.0), "a")]);
	assert_eq!(path(&c), "items[0].data.y[1]");
	// the zeros are one x
	let c = area(
		AREA,
		&[
			(1.0, Some(1.0), "a"),
			(0.0, Some(1.0), "a"),
			(0.0, Some(1.0), "b"),
			(-0.0, None, "a"),
			(1.0, Some(1.0), "a"),
		],
	);
	assert_eq!(
		error(&c),
		(
			"items[0].data.x[3]".into(),
			"has the x and the series of row 1".into()
		)
	);
	let c = area(AREA, &[(0.0, Some(1e308), "a"), (0.0, Some(1e308), "b")]);
	assert_eq!(path(&c), "items[0].data.y[1]");
	let mut c = area(AREA, &[(0.0, Some(1.0), "a")]);
	c.figure[1] = Part::YAxis(Axis {
		scale: Some(crate::Scale::Log),
		..Axis::default()
	});
	assert_eq!(path(&c), "items[0].figure[1].scale");
	c.figure[1] = Part::YAxis(Axis {
		bounds: Some((0.5, 2.0)),
		..Axis::default()
	});
	assert_eq!(path(&c), "items[0].figure[1].bounds");
	let mut c = area(AREA, &[(0.0, Some(1.0), "a")]);
	c.data[1] = strs("y", &["a"]);
	assert_eq!(path(&c), "items[0].figure[0].y");
}
