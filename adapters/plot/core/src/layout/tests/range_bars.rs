//! ADR 0518 F, for the core.
use super::*;

const LABELED: Kind = Kind::Bar {
	stacked: false,
	inside: None,
	percent: false,
	bar_width: 1.0,
	category_gap: 0.0,
	labels: Some(3),
};

/// Bars from the first number of a pair to the second, on x or on y.
fn ranges(lying: bool, kind: Kind, pairs: &[(f64, f64)], axis: Axis) -> Chart {
	let keys: Vec<String> = (0..pairs.len()).map(|i| format!("k{i}")).collect();
	let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
	let of = |i: fn(&(f64, f64)) -> f64| pairs.iter().map(i).collect::<Vec<_>>();
	let (names, values) = if lying { ("y", "x") } else { ("x", "y") };
	let data = vec![
		strs(names, &keys),
		nums(values, &of(|p| p.1)),
		nums("f", &of(|p| p.0)),
	];
	let mut c = chart(kind, None, data);
	change(&mut c, |mark| mark.from = Some("f".into()));
	c.figure.push(if lying {
		Part::XAxis(axis)
	} else {
		Part::YAxis(axis)
	});
	c
}
fn change(c: &mut Chart, set: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	set(mark);
}
fn within(low: f64, high: f64) -> Axis {
	Axis {
		bounds: Some((low, high)),
		..Axis::default()
	}
}
fn log() -> Axis {
	Axis {
		scale: Some(crate::Scale::Log),
		..Axis::default()
	}
}

#[test]
fn a_bar_goes_from_one_number_to_another() {
	// the second goes down, the third is cut and the fourth has no length
	let pairs = [(2.0, 4.0), (8.0, 6.0), (9.0, 20.0), (5.0, 5.0)];
	let got = rects(&marks(&ranges(false, BARS, &pairs, within(0.0, 10.0)), SQUARE).unwrap());
	let want = [(264.0, 88.0), (88.0, 88.0), (0.0, 44.0)];
	assert_eq!(got.len(), 3);
	for (r, (y, height)) in got.iter().zip(want) {
		near(r.y, y);
		near(r.height, height);
	}
	let got = rects(&marks(&ranges(true, BARS, &pairs, within(0.0, 10.0)), SQUARE).unwrap());
	near(got[0].x, 88.0);
	near(got[1].x, 264.0);
	near(got[1].width, 88.0);
}

#[test]
fn the_axis_need_not_hold_zero() {
	let pairs = [(100.0, 120.0), (110.0, 105.0)];
	let c = ranges(false, BARS, &pairs, Axis::default());
	let got = rects(&marks(&c, SQUARE).unwrap());
	// the whole range, with a twentieth of it at both ends
	near(got[0].height, 440.0 / 1.1);
	// bounds without zero are fine too, and the axis is the edge of the plot
	let shapes = whole(&ranges(false, BARS, &pairs, within(90.0, 130.0))).unwrap();
	let Some(Shape::Line(axis)) = shapes.last() else {
		panic!("the axis is drawn last")
	};
	let clip = shapes.iter().find_map(|s| match s {
		Shape::Clip(r) => Some(*r),
		_ => None,
	});
	let clip = clip.unwrap();
	near(axis.y1, clip.y + clip.height);
	// with a bar from zero in the figure, the axis holds zero again
	let mut c = ranges(false, BARS, &pairs, within(90.0, 130.0));
	c.data.push(strs("s", &["own", "own"]));
	also(&mut c, BARS, "x", "f", Some("s"));
	assert_eq!(path(&c), "items[0].figure[1].bounds");
}

#[test]
fn the_value_stands_at_the_end_of_its_bar() {
	for (axis, down) in [(Axis::default(), (90.0, 30.0)), (log(), (900.0, 3.0))] {
		for lying in [false, true] {
			let c = ranges(lying, LABELED, &[(20.0, 80.5), down], axis.clone());
			let shapes = whole(&c).unwrap();
			let find = |text: &str| {
				let found = shapes.iter().rev().find_map(|s| match s {
					Shape::Text(t) if t.text == text => Some((t.x, t.y)),
					_ => None,
				});
				found.unwrap_or_else(|| panic!("{text}"))
			};
			let bars = rects(&shapes);
			let (up, down) = (find("80.5"), find(&down.1.to_string()));
			if lying {
				near(up.0, bars[0].x + bars[0].width + VALUE_GAP);
				near(down.0, bars[1].x - VALUE_GAP);
			} else {
				near(up.1, bars[0].y - 4.0);
				near(down.1, bars[1].y + bars[1].height + 4.0 + 0.73 * TICK);
			}
		}
	}
}

#[test]
fn a_range_near_the_smallest_number_has_its_value() {
	let small = f64::from_bits(1);
	let bounds = Axis {
		bounds: Some((small, 1.0)),
		..log()
	};
	for lying in [false, true] {
		// nothing lies below the smallest number, so there is no room for the
		// end of the axis, unless a script says where that is
		let c = ranges(lying, LABELED, &[(small, 1e-300)], log());
		let field = if lying { "x" } else { "y" };
		assert_eq!(
			error(&c),
			(
				format!("items[0].data.{field}"),
				"the range of the values leaves no room at its ends; set bounds".into()
			)
		);
		for (pair, axis) in [
			((small, 1e-300), &bounds),
			((1e-290, 1e-300), &log()),
			((1e-300, 1e-290), &log()),
		] {
			let shapes = whole(&ranges(lying, LABELED, &[pair], axis.clone())).unwrap();
			let bars = rects(&shapes);
			assert_eq!(bars.len(), 1);
			assert!(bars[0].width > 0.0 && bars[0].height > 0.0);
			let value = crate::scale::significant(pair.1, 3);
			let of = |s: &Shape| match s {
				Shape::Text(t) if t.text == value => Some((t.x, t.y)),
				_ => None,
			};
			let (x, y) = shapes.iter().rev().find_map(of).unwrap();
			assert!((0.0..=400.0).contains(&x) && (0.0..=300.0).contains(&y));
		}
	}
}

#[test]
fn a_range_refuses_what_it_cannot_show() {
	let pairs = [(1.0, 2.0), (3.0, 4.0)];
	let start = |axis: Axis| ranges(false, BARS, &pairs, axis);
	// a row without a start is left out, as one without a value
	let mut c = start(within(0.0, 10.0));
	c.data[2].values = Values::Numbers(vec![None, Some(3.0)]);
	assert_eq!(rects(&marks(&c, SQUARE).unwrap()).len(), 1);

	c.data[2] = strs("f", &["a", "b"]);
	assert_eq!(path(&c), "items[0].figure[0].from");
	c.data[2] = nums("f", &[1.0, f64::NAN]);
	assert_eq!(path(&c), "items[0].data.f[1]");
	let mut c = start(log());
	c.data[2] = nums("f", &[1.0, 0.0]);
	assert_eq!(path(&c), "items[0].data.f[1]");
	let mut c = start(Axis::default());
	c.data.push(strs("s", &["a", "b"]));
	change(&mut c, |mark| {
		mark.series = Some("s".into());
		mark.kind = Kind::Bar {
			stacked: true,
			inside: None,
			percent: false,
			bar_width: 1.0,
			category_gap: 0.0,
			labels: None,
		};
	});
	assert_eq!(path(&c), "items[0].figure[0].from");
	// the other marks have none, whoever makes the chart
	for kind in [SCATTER, LINE, Kind::Hexbin { radius: 10.0 }] {
		let mut c = chart(kind, None, vec![nums("x", &[1.0]), nums("y", &[1.0])]);
		change(&mut c, |mark| mark.from = Some("y".into()));
		assert_eq!(path(&c), "items[0].figure[0].from", "{kind:?}");
	}
	// on a logarithmic axis with bounds, a bar can start below them
	let mut c = start(log());
	c.figure[1] = Part::YAxis(Axis {
		bounds: Some((2.5, 10.0)),
		..log()
	});
	assert_eq!(rects(&marks(&c, SQUARE).unwrap()).len(), 1);
}
