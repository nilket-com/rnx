//! ADR 0518 K, for the core.
use super::*;

/// The rows are x, open, high, low and close.
fn candles(rows: &[[f64; 5]]) -> Chart {
	let of = |i: usize| rows.iter().map(|r| r[i]).collect::<Vec<_>>();
	let data = vec![
		nums("x", &of(0)),
		nums("o", &of(1)),
		nums("y", &of(2)),
		nums("l", &of(3)),
		nums("c", &of(4)),
	];
	let mut c = chart(Kind::Candle, None, data);
	set(&mut c, |mark| {
		mark.lower = Some("l".into());
		mark.body = Some(("o".into(), "c".into()));
	});
	c
}
fn set(c: &mut Chart, change: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	change(mark);
}
fn within(c: &mut Chart, y: (f64, f64)) {
	c.figure.push(Part::YAxis(Axis {
		bounds: Some(y),
		..Axis::default()
	}));
}
fn strokes(shapes: &[Shape]) -> Vec<[f64; 4]> {
	let of = |s: &Shape| match s {
		Shape::Line(l) => Some([l.x1, l.y1, l.x2, l.y2]),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
fn all_near(got: [f64; 4], want: [f64; 4]) {
	for (a, b) in got.into_iter().zip(want) {
		near(a, b);
	}
}

#[test]
fn a_candle_shows_four_numbers() {
	// four slots of 110, and the third is empty
	let mut c = candles(&[
		[1.0, 2.0, 8.0, 1.0, 6.0],
		[2.0, 6.0, 7.0, 3.0, 4.0],
		[4.0, 5.0, 9.0, 1.0, 5.0],
	]);
	within(&mut c, (0.0, 10.0));
	let got = marks(&c, SQUARE).unwrap();
	let bodies = rects(&got);
	assert_eq!(bodies.len(), 2);
	// hollow, and as large as a filled one with its outline
	let up = bodies[0];
	assert!(up.fill.is_none());
	assert_eq!(up.stroke.unwrap().color, ON_LIGHT[0]);
	all_near(
		[up.x, up.y, up.width, up.height],
		[16.5 + 0.75, 176.0 + 0.75, 77.0 - 1.5, 176.0 - 1.5],
	);
	let down = bodies[1];
	assert_eq!((down.fill, down.stroke), (Some(ON_LIGHT[0]), None));
	all_near(
		[down.x, down.y, down.width, down.height],
		[126.5, 176.0, 77.0, 88.0],
	);
	let got = strokes(&got);
	let want = [
		[55.0, 88.0, 55.0, 176.0],
		[55.0, 352.0, 55.0, 396.0],
		[165.0, 132.0, 165.0, 176.0],
		[165.0, 264.0, 165.0, 308.0],
		// the same number at both ends: one line across
		[385.0, 44.0, 385.0, 220.0],
		[385.0, 220.0, 385.0, 396.0],
		[346.5, 220.0, 423.5, 220.0],
	];
	assert_eq!(got.len(), want.len());
	for (a, b) in got.into_iter().zip(want) {
		all_near(a, b);
	}
}

#[test]
fn a_small_body_is_filled_and_seen() {
	let mut c = candles(&[[1.0, 5.0, 6.0, 4.0, 5.001], [2.0, 5.0, 6.0, 4.0, 5.05]]);
	within(&mut c, (0.0, 10.0));
	let got = rects(&marks(&c, SQUARE).unwrap());
	near(got[0].height, 1.0);
	near(got[1].height, 2.2);
	assert!(got.iter().all(|r| r.fill.is_some()));
	// a thousand candles are at least one unit wide
	let rows: Vec<_> = (0..1000)
		.map(|i| [f64::from(i), 1.0, 4.0, 0.0, 3.0])
		.collect();
	let got = rects(&marks(&candles(&rows), SQUARE).unwrap());
	assert_eq!(got.len(), 1000);
	assert!(got.iter().all(|r| r.width == 1.0 && r.fill.is_some()));
}

#[test]
fn candles_stand_on_numbers_or_names() {
	let row = |x: f64| [x, 2.0, 4.0, 1.0, 3.0];
	// a single one has the whole plot
	for x in [0.0, 5.0, -1e300] {
		let got = rects(&marks(&candles(&[row(x)]), SQUARE).unwrap());
		assert_eq!(got.len(), 1, "{x}");
	}
	let mut c = candles(&[row(1.0), row(2.0)]);
	c.data[0] = strs("x", &["Mon", "Tue"]);
	let got = rects(&marks(&c, SQUARE).unwrap());
	near(got[0].x, 33.0 + 0.75);
	near(got[1].x, 220.0 + 33.0 + 0.75);
	// a row without a number has no candle, and its x does not count
	for column in 0..5 {
		let mut c = candles(&[row(1.0), row(1.0), row(2.0)]);
		let Values::Numbers(list) = &mut c.data[column].values else {
			unreachable!("numbers")
		};
		list[1] = None;
		assert_eq!(rects(&marks(&c, SQUARE).unwrap()).len(), 2, "{column}");
	}
	// out of sight, and partly in sight
	let mut c = candles(&[row(1.0), row(2.0), row(1e200)]);
	c.figure.push(Part::XAxis(Axis {
		bounds: Some((2.0, 3.0)),
		..Axis::default()
	}));
	let got = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.len(), 1);
	assert!(got[0].x < 0.0);

	// a slot far wider than the plot, whose end is no finite place
	for (xs, bounds) in [
		([0.4e308, 0.7e308], (-1e308, 0.7e308)),
		([0.0, 1e6], (0.0, 10.0)),
		([0.0, 1e6], (1000.0, 1010.0)),
	] {
		let mut c = candles(&xs.map(row));
		c.figure.push(Part::XAxis(Axis {
			bounds: Some(bounds),
			..Axis::default()
		}));
		let got = rects(&marks(&c, SQUARE).unwrap());
		assert!(!got.is_empty(), "{bounds:?}");
		for r in got {
			assert!(r.x >= -440.0 && r.x + r.width <= 880.0, "{r:?}");
		}
	}

	// an average goes over the candles
	let mut c = candles(&[row(1.0), row(2.0)]);
	c.data.push(nums("mean", &[2.5, 2.6]));
	also(&mut c, LINE, "x", "mean", None);
	let shapes = whole(&c).unwrap();
	let shown = texts(&shapes);
	assert!(shown.contains(&"c") && shown.contains(&"mean"));
	let alone = whole(&candles(&[row(1.0)])).unwrap();
	assert!(texts(&alone).contains(&"o / y / l / c"));
}

#[test]
fn a_candlestick_refuses_what_is_no_candle() {
	let first = [1.0, 2.0, 4.0, 1.0, 3.0];
	let wrong = |row: [f64; 5]| path(&candles(&[first, row]));
	assert_eq!(wrong([1.0, 2.0, 4.0, 1.0, 3.0]), "items[0].data.x[1]");
	assert_eq!(wrong([2.0, 2.0, 4.0, 2.5, 3.0]), "items[0].data.l[1]");
	assert_eq!(wrong([2.0, 3.0, 4.0, 2.5, 2.0]), "items[0].data.l[1]");
	assert_eq!(wrong([2.0, 2.0, 2.5, 1.0, 3.0]), "items[0].data.y[1]");
	assert_eq!(wrong([2.0, 3.0, 2.5, 1.0, 2.0]), "items[0].data.y[1]");
	assert!(whole(&candles(&[[1.0; 5]])).is_ok());

	let part = |field: &str| format!("items[0].figure[0].{field}");
	let base = || candles(&[first]);
	for (column, field) in [(1, "open"), (2, "high"), (3, "low"), (4, "close")] {
		let mut c = base();
		let name = c.data[column].name.clone();
		c.data[column] = strs(&name, &["a"]);
		assert_eq!(path(&c), part(field));
	}
	let mut c = base();
	set(&mut c, |mark| mark.lower = None);
	assert_eq!(path(&c), part("low"));
	let mut c = base();
	set(&mut c, |mark| mark.body = None);
	assert_eq!(path(&c), part("open"));
	let mut c = base();
	c.data.push(strs("s", &["a"]));
	set(&mut c, |mark| mark.series = Some("s".into()));
	assert_eq!(path(&c), part("series"));
	let mut c = base();
	set(&mut c, |mark| mark.middle = Some("c".into()));
	assert_eq!(path(&c), part("middle"));
	let mut c = base();
	set(&mut c, |mark| {
		mark.kind = LINE;
		mark.lower = None;
	});
	assert_eq!(path(&c), part("body"));

	let log = || Axis {
		scale: Some(crate::Scale::Log),
		..Axis::default()
	};
	let mut c = base();
	c.figure.push(Part::XAxis(log()));
	assert_eq!(path(&c), "items[0].figure[1].scale");
	let mut c = base();
	c.figure.push(Part::YAxis(log()));
	assert!(whole(&c).is_ok());
	c.data[3] = nums("l", &[0.0]);
	assert_eq!(path(&c), "items[0].data.l[0]");
	let mut c = base();
	c.figure.push(c.figure[0].clone());
	assert_eq!(path(&c), "items[0].figure[1]");
}
