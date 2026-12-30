//! ADR 0518 E, for the core.
use super::*;
use crate::Reach;

fn holes(name: &str, values: &[Option<f64>]) -> Column {
	Column {
		name: name.into(),
		values: Values::Numbers(values.to_vec()),
	}
}
/// The mark gets error bars from a column `e`, or from `low` and `high`.
fn with(mut c: Chart, columns: Vec<Column>) -> Chart {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.error = Some(match columns.len() {
		1 => Reach::By("e".into()),
		_ => Reach::Between("low".into(), "high".into()),
	});
	c.data.extend(columns);
	c
}
fn axis() -> Axis {
	Axis {
		bounds: Some((0.0, 10.0)),
		..Axis::default()
	}
}
fn points(kind: Kind) -> Chart {
	let of = [2.5, 5.0, 7.5];
	let mut c = chart(kind, None, vec![nums("x", &of), nums("y", &of)]);
	c.figure.push(Part::XAxis(axis()));
	c.figure.push(Part::YAxis(axis()));
	c
}
/// The caps and the line of an error bar.
fn upright(x: f64, [low, high]: [f64; 2], cap: f64) -> Vec<Option<(f64, f64)>> {
	vec![
		Some((x - cap, low)),
		Some((x + cap, low)),
		None,
		Some((x, low)),
		Some((x, high)),
		None,
		Some((x - cap, high)),
		Some((x + cap, high)),
	]
}
fn turned(path: &[Option<(f64, f64)>]) -> Vec<Option<(f64, f64)>> {
	path.iter().map(|p| p.map(|(x, y)| (y, x))).collect()
}
fn same(got: &[Option<(f64, f64)>], want: &[Option<(f64, f64)>]) {
	assert_eq!(got.len(), want.len());
	for (a, b) in got.iter().zip(want) {
		assert_eq!(a.is_some(), b.is_some());
		if let (Some(a), Some(b)) = (a, b) {
			near(a.0, b.0);
			near(a.1, b.1);
		}
	}
}

#[test]
fn a_point_has_its_error_bar_under_it() {
	let errors = || vec![holes("e", &[Some(1.0), None, Some(0.0)])];
	let shapes = marks(&with(points(SCATTER), errors()), SQUARE).unwrap();
	let got = lines(&shapes);
	assert_eq!(got.len(), 2);
	same(&got[0], &upright(110.0, [374.0, 286.0], 4.0));
	// one without length is still there
	same(&got[1], &upright(330.0, [110.0, 110.0], 4.0));
	assert!(matches!(shapes[0], Shape::Path(..)));
	assert!(matches!(
		shapes[2..],
		[Shape::Circle(..), Shape::Circle(..), Shape::Circle(..)]
	));
	let on_line = lines(&marks(&with(points(LINE), errors()), SQUARE).unwrap());
	assert_eq!(on_line.len(), 3);
	assert_eq!(on_line[..2], got[..]);
	// both ends by themselves
	let ends = vec![
		nums("low", &[2.0, 5.0, 7.0]),
		nums("high", &[4.0, 5.0, 9.0]),
	];
	let got = lines(&marks(&with(points(SCATTER), ends), SQUARE).unwrap());
	same(&got[0], &upright(110.0, [352.0, 264.0], 4.0));
}

#[test]
fn error_bars_follow_the_axis_of_the_values() {
	let c = chart(SCATTER, None, vec![nums("x", &[5.0]), strs("y", &["a"])]);
	let mut c = with(c, vec![nums("e", &[2.5])]);
	c.figure.push(Part::XAxis(axis()));
	let got = lines(&marks(&c, SQUARE).unwrap());
	same(&got[0], &turned(&upright(220.0, [110.0, 330.0], 4.0)));

	for lying in [false, true] {
		let names = strs(if lying { "y" } else { "x" }, &["a", "b"]);
		let values = nums(if lying { "x" } else { "y" }, &[5.0, -5.0]);
		let mut c = with(
			chart(BARS, None, vec![names, values]),
			vec![nums("e", &[2.5; 2])],
		);
		let bounds = Axis {
			bounds: Some((-10.0, 10.0)),
			..Axis::default()
		};
		c.figure.push(if lying {
			Part::XAxis(bounds)
		} else {
			Part::YAxis(bounds)
		});
		let shapes = marks(&c, SQUARE).unwrap();
		// each one lies over its bar
		assert!(matches!(
			shapes[..],
			[
				Shape::Rect(_),
				Shape::Path(..),
				Shape::Rect(_),
				Shape::Path(..)
			]
		));
		let got = lines(&shapes);
		if lying {
			same(&got[0], &turned(&upright(110.0, [275.0, 385.0], 4.0)));
		} else {
			same(&got[0], &upright(110.0, [165.0, 55.0], 4.0));
			same(&got[1], &upright(330.0, [385.0, 275.0], 4.0));
		}
	}
}

#[test]
fn an_automatic_range_holds_the_error_bars() {
	for kind in [SCATTER, LINE, BARS] {
		let x = if kind == BARS {
			strs("x", &["a", "b"])
		} else {
			nums("x", &[1.0, 2.0])
		};
		let c = chart(kind, None, vec![x, nums("y", &[10.0, 12.0])]);
		let c = with(c, vec![nums("e", &[30.0, 1.0])]);
		for p in lines(&marks(&c, SQUARE).unwrap())[0].iter().flatten() {
			assert!(p.1 > 0.0 && p.1 < 440.0, "{kind:?} {p:?}");
		}
	}
}

#[test]
fn the_value_of_a_bar_stands_beyond_its_error_bar() {
	for lying in [false, true] {
		let names = strs(if lying { "y" } else { "x" }, &["a", "b"]);
		let values = nums(if lying { "x" } else { "y" }, &[50.0, -40.0]);
		let kind = Kind::Bar {
			stacked: false,
			inside: None,
			percent: false,
			bar_width: 0.9,
			category_gap: 0.0,
			labels: Some(3),
		};
		let c = with(
			chart(kind, None, vec![names, values]),
			vec![nums("e", &[20.0, 30.0])],
		);
		let shapes = whole(&c).unwrap();
		let label = |text: &str| {
			// a tick can have the same number, and is drawn before it
			let found = shapes.iter().rev().find_map(|s| match s {
				Shape::Text(t) if t.text == text => Some((t.x, t.y)),
				_ => None,
			});
			found.unwrap()
		};
		let ends = lines(&shapes);
		let of = |path: &[Option<(f64, f64)>], i: usize| path[i].unwrap();
		let (plus, minus) = (label("50"), label("-40"));
		if lying {
			near(plus.0, of(&ends[0], 4).0 + 5.0);
			near(minus.0, of(&ends[1], 3).0 - 5.0);
		} else {
			near(plus.1, of(&ends[0], 4).1 - 4.0);
			near(minus.1, of(&ends[1], 3).1 + 4.0 + 0.73 * TICK);
		}
	}
}

#[test]
fn error_bars_refuse_what_they_cannot_show() {
	let three = |name: &str, v: f64| nums(name, &[v; 3]);
	let by = |v: &[f64]| path(&with(points(SCATTER), vec![nums("e", v)]));
	assert_eq!(by(&[1.0, -1.0, 1.0]), "items[0].data.e[1]");
	assert_eq!(by(&[1.0, 1.0, f64::NAN]), "items[0].data.e[2]");
	let large = chart(SCATTER, None, vec![nums("x", &[1.0]), nums("y", &[1e308])]);
	assert_eq!(
		path(&with(large, vec![nums("e", &[1e308])])),
		"items[0].data.e[0]"
	);
	// ends that do not lie around the value, as distances do not
	let between = |low, high| {
		path(&with(
			points(SCATTER),
			vec![three("low", low), three("high", high)],
		))
	};
	assert_eq!(between(3.0, 9.0), "items[0].data.low[0]");
	assert_eq!(between(1.0, 6.0), "items[0].data.high[2]");
	let names = with(points(SCATTER), vec![strs("e", &["a"; 3])]);
	assert_eq!(path(&names), "items[0].figure[0].error");

	let none = chart(SCATTER, None, vec![strs("x", &["a"]), strs("y", &["b"])]);
	let none = with(none, vec![nums("e", &[1.0])]);
	assert_eq!(path(&none), "items[0].figure[0].error");
	let stack = Kind::Bar {
		stacked: true,
		inside: None,
		percent: false,
		bar_width: 0.9,
		category_gap: 0.0,
		labels: None,
	};
	let data = vec![strs("x", &["a"]), nums("y", &[1.0]), strs("s", &["b"])];
	let stack = with(chart(stack, Some("s"), data), vec![nums("e", &[1.0])]);
	assert_eq!(path(&stack), "items[0].figure[0].error");

	// the other marks have none, whoever makes the chart
	let of = |kind: Kind| {
		let data = vec![strs("x", &["a"]), nums("y", &[1.0]), nums("e", &[1.0])];
		let mut c = chart(kind, None, data);
		if !matches!(kind, Kind::Box { .. } | Kind::Violin { .. }) {
			c.data[0] = nums("x", &[1.0]);
		}
		if let Part::Mark(mark) = &mut c.figure[0] {
			mark.size = Some("y".into());
			mark.error = Some(Reach::By("e".into()));
		}
		path(&c)
	};
	let (bar_width, category_gap) = (0.6, 0.0);
	for kind in [
		Kind::Box {
			bar_width,
			category_gap,
		},
		Kind::Violin {
			bar_width,
			category_gap,
		},
		Kind::Bubble { point_size: 1.0 },
		Kind::Histogram { bin_width: None },
		Kind::Hexbin { radius: 10.0 },
	] {
		assert_eq!(of(kind), "items[0].figure[0].error", "{kind:?}");
	}

	let mut log = with(points(SCATTER), vec![nums("e", &[1.0, 5.0, 1.0])]);
	log.figure[2] = Part::YAxis(Axis {
		scale: Some(crate::Scale::Log),
		..Axis::default()
	});
	assert_eq!(path(&log), "items[0].data.e[1]");
}
