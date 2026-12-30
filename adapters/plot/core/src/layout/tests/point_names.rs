//! ADR 0518 I, for the core.
use super::*;

fn holes(name: &str, values: &[Option<&str>]) -> Column {
	Column {
		name: name.into(),
		values: Values::Strings(values.iter().map(|v| v.map(String::from)).collect()),
	}
}
fn set(c: &mut Chart, change: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	change(mark);
}
/// Points between 0 and 10 with names.
fn named(points: &[(f64, f64)], names: &[Option<&str>]) -> Chart {
	let mut c = plain(points);
	c.data.push(holes("n", names));
	set(&mut c, |mark| mark.names = Some("n".into()));
	c
}
fn plain(points: &[(f64, f64)]) -> Chart {
	let of = |i: fn(&(f64, f64)) -> f64| points.iter().map(i).collect::<Vec<_>>();
	let data = vec![nums("x", &of(|p| p.0)), nums("y", &of(|p| p.1))];
	let mut c = chart(SCATTER, None, data);
	let axis = Axis {
		bounds: Some((0.0, 10.0)),
		..Axis::default()
	};
	c.figure.push(Part::XAxis(axis.clone()));
	c.figure.push(Part::YAxis(axis));
	c
}
fn circles(shapes: &[Shape]) -> Vec<(f64, f64, f64)> {
	let of = |s: &Shape| match s {
		Shape::Circle(x, y, r, _) | Shape::Bubble(x, y, r, _) => Some((*x, *y, *r)),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
/// The place of a name: its left end and its baseline.
fn find(shapes: &[Shape], text: &str) -> Option<(f64, f64)> {
	shapes.iter().find_map(|s| match s {
		Shape::Text(t) if t.text == text => Some((t.x, t.y)),
		_ => None,
	})
}
fn wide(text: &str) -> f64 {
	let fonts = Fonts::new(&[]).unwrap();
	fonts.width(text, Face::Sans, TICK).unwrap()
}

#[test]
fn a_name_stands_beside_its_point() {
	let points = [(5.0, 5.0), (9.9, 2.0), (1.0, 1.0), (3.0, 8.0)];
	let c = named(&points, &[Some("one"), Some("two"), None, Some("")]);
	let shapes = whole(&c).unwrap();
	let at = circles(&shapes);
	let one = find(&shapes, "one").unwrap();
	near(one.0, at[0].0 + 7.0);
	near(one.1, at[0].1 + MIDDLE * TICK);
	// there is no room on the right
	let two = find(&shapes, "two").unwrap();
	near(two.0, at[1].0 - 7.0 - wide("two"));
	assert!(find(&shapes, "").is_none());
	// a point outside the bounds has no name in the plot
	let c = named(&[(5.0, 5.0), (12.0, 5.0)], &[Some("in"), Some("out")]);
	let shapes = whole(&c).unwrap();
	assert!(find(&shapes, "in").is_some() && find(&shapes, "out").is_none());
}

#[test]
fn names_keep_clear_of_each_other() {
	// one point four times: right, left, above, below, and then no place
	let c = named(
		&[(5.0, 5.0); 5],
		&[Some("aa"), Some("bb"), Some("cc"), Some("dd"), Some("ee")],
	);
	let shapes = whole(&c).unwrap();
	let (x, y, _) = circles(&shapes)[0];
	near(find(&shapes, "aa").unwrap().0, x + 7.0);
	near(find(&shapes, "bb").unwrap().0, x - 7.0 - wide("bb"));
	let (over, under) = (find(&shapes, "cc").unwrap(), find(&shapes, "dd").unwrap());
	near(over.0, x - wide("cc") / 2.0);
	near(over.1, y - 7.0 - 0.24 * TICK);
	near(under.1, y + 7.0 + 0.73 * TICK);
	assert!(find(&shapes, "ee").is_none());
	// a named point on the right turns the name to the left
	let c = named(&[(5.0, 5.0), (5.4, 5.0)], &[Some("first"), Some("next")]);
	let shapes = whole(&c).unwrap();
	assert!(find(&shapes, "first").unwrap().0 < circles(&shapes)[0].0);
	// a bubble keeps its name outside of its circle
	let mut c = named(&[(5.0, 5.0), (2.0, 2.0)], &[Some("big"), None]);
	c.data.push(nums("s", &[2.0, 1.0]));
	set(&mut c, |mark| {
		mark.kind = Kind::Bubble { point_size: 1.0 };
		mark.size = Some("s".into());
	});
	c.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	let shapes = whole(&c).unwrap();
	near(
		find(&shapes, "big").unwrap().0,
		circles(&shapes)[0].0 + 34.0,
	);
}

fn trends(c: &Chart) -> Vec<Line> {
	let of = |s: &Shape| match s {
		Shape::Line(l) => Some(*l),
		_ => None,
	};
	marks(c, SQUARE).unwrap().iter().filter_map(of).collect()
}

#[test]
fn a_trend_has_the_least_squares() {
	// y = 1.4 x + 0.5 for 1 to 4, by hand
	let mut c = plain(&[(1.0, 2.0), (2.0, 3.0), (3.0, 5.0), (4.0, 6.0)]);
	set(&mut c, |mark| mark.trend = true);
	let got = trends(&c);
	assert_eq!(got.len(), 1);
	near(got[0].x1, 44.0);
	near(got[0].y1, 440.0 - 1.9 * 44.0);
	near(got[0].x2, 176.0);
	near(got[0].y2, 440.0 - 6.1 * 44.0);
	assert_eq!(got[0].stroke.color, ON_LIGHT[0]);
	// the bounds hide points and do not change the line
	c.figure[1] = Part::XAxis(Axis {
		bounds: Some((2.0, 3.0)),
		..Axis::default()
	});
	let cut = trends(&c)[0];
	let slope = (cut.y2 - cut.y1) / (cut.x2 - cut.x1);
	near(slope, -1.4 * 44.0 / 440.0);

	// a line for each series that has two places on x
	let mut c = plain(&[(1.0, 1.0), (3.0, 3.0), (2.0, 5.0), (2.0, 7.0), (4.0, 4.0)]);
	c.data.push(strs("s", &["a", "a", "b", "b", "c"]));
	set(&mut c, |mark| {
		mark.trend = true;
		mark.series = Some("s".into());
	});
	assert_eq!(trends(&c).len(), 1);

	// on logarithmic axes, a power is a straight line
	let mut c = plain(&[(1.0, 1.0), (10.0, 100.0), (100.0, 10_000.0)]);
	let axis = |high: f64| Axis {
		scale: Some(crate::Scale::Log),
		bounds: Some((1.0, high)),
		..Axis::default()
	};
	c.figure[1] = Part::XAxis(axis(100.0));
	c.figure[2] = Part::YAxis(axis(10_000.0));
	set(&mut c, |mark| mark.trend = true);
	let got = trends(&c)[0];
	near(got.x1, 0.0);
	near(got.y1, 440.0);
	near(got.x2, 440.0);
	near(got.y2, 0.0);
}

#[test]
fn names_and_trends_refuse_what_they_cannot_show() {
	let mut c = named(&[(5.0, 5.0)], &[Some("a")]);
	c.data[2] = nums("n", &[1.0]);
	assert_eq!(path(&c), "items[0].figure[0].names");
	let many = |n: usize| {
		let mut c = named(&vec![(5.0, 5.0); n], &vec![Some("a"); n]);
		// two more points without a name are fine
		for (column, value) in [(0, 5.0), (1, 5.0)] {
			if let Values::Numbers(list) = &mut c.data[column].values {
				list.extend([Some(value); 2]);
			}
		}
		if let Values::Strings(list) = &mut c.data[2].values {
			list.extend([None, Some(String::new())]);
		}
		c
	};
	assert!(whole(&many(500)).is_ok());
	assert_eq!(path(&many(501)), "items[0].figure[0].names");
	let waterfall = Kind::Waterfall {
		bar_width: 0.9,
		category_gap: 0.0,
		labels: None,
	};
	for (field, kind) in [
		("names", LINE),
		("trend", LINE),
		("trend", BARS),
		("names", waterfall),
		("trend", waterfall),
	] {
		let mut c = plain(&[(1.0, 1.0)]);
		set(&mut c, |mark| {
			mark.kind = kind;
			mark.trend = field == "trend";
			mark.names = (field == "names").then(|| "x".into());
		});
		if kind != LINE {
			c.data[0] = strs("x", &["a"]);
			c.figure.remove(1);
		}
		assert_eq!(path(&c), format!("items[0].figure[0].{field}"));
	}
	let mut c = chart(SCATTER, None, vec![strs("x", &["a"]), nums("y", &[1.0])]);
	set(&mut c, |mark| mark.trend = true);
	assert_eq!(path(&c), "items[0].figure[0].trend");
}
