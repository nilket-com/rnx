//! ADR 0508. Positions before either encoder, at a 400 by 200 inner rectangle.
use super::*;

fn example(up: bool, percent: bool, values: [f64; 5]) -> Chart {
	let (cat, value) = if up { ("x", "y") } else { ("y", "x") };
	let [a, b, c, d, e] = values;
	chart(
		Kind::Bar {
			stacked: true,
			inside: None,
			percent,
			bar_width: 0.8,
			category_gap: 0.0,
			labels: Some(3),
		},
		Some("s"),
		vec![
			strs(cat, &["A", "A", "A", "B", "B", "B"]),
			strs("s", &["red", "blue", "green", "green", "blue", "red"]),
			Column {
				name: value.into(),
				values: Values::Numbers(vec![Some(a), Some(b), Some(c), Some(d), None, Some(e)]),
			},
		],
	)
}

fn signed(up: bool, high: f64) -> Vec<Rect> {
	let mut c = example(up, false, [3., -2., 4., 2., 1.]);
	let axis = Axis {
		bounds: Some((-5., high)),
		..Axis::default()
	};
	c.figure.push(if up {
		Part::YAxis(axis)
	} else {
		Part::XAxis(axis)
	});
	rects(&marks(&c, wide(400., 200.)).unwrap())
}

#[test]
fn segments_follow_the_legend_in_both_directions() {
	let check = |bars: Vec<Rect>, want: [[f64; 4]; 5]| {
		assert_eq!(bars.len(), want.len());
		for ((r, coords), s) in bars.iter().zip(want).zip([0, 1, 2, 0, 2]) {
			assert_eq!(r.fill, Some(ON_LIGHT[s]));
			for (got, expected) in [r.x, r.y, r.width, r.height].into_iter().zip(coords) {
				near(got, expected);
			}
		}
	};
	check(
		signed(true, 15.),
		[
			[20., 120., 160., 30.],
			[20., 150., 160., 20.],
			[20., 80., 160., 40.],
			[220., 140., 160., 10.],
			[220., 120., 160., 20.],
		],
	);
	check(
		signed(false, 15.),
		[
			[100., 10., 60., 80.],
			[60., 10., 40., 80.],
			[160., 10., 80., 80.],
			[100., 110., 20., 80.],
			[120., 110., 40., 80.],
		],
	);
	let cut = signed(true, 5.);
	near(cut[2].y, 0.);
	near(cut[2].height, 40.);
	assert_eq!(signed(false, 3.).len(), 4);
}

#[test]
fn shares_end_at_one_hundred_even_for_extreme_values() {
	let tiny = f64::from_bits(1);
	for (a, b, join) in [(1., 3., 150.), (1e308, 1e308, 100.), (tiny, tiny, 100.)] {
		let mut c = example(true, true, [a, 0., b, 0., 0.]);
		c.figure.push(Part::Rule(Rule {
			on_x: false,
			value: 25.,
			label: None,
		}));
		let inner = wide(400., 200.);
		let bars = rects(&marks(&c, inner).unwrap());
		assert_eq!(bars.len(), 2);
		near(bars[0].y, join);
		near(bars[0].height, 200. - join);
		near(bars[1].height, join);
		assert_eq!(bars[1].y, 0.);
		let at = Paths { item: 0, chart: &c };
		let parts = parts(&at).unwrap();
		let plan = plan(&at, &parts, &mut Budget::new(0, 0)).unwrap();
		let fonts = Fonts::new(&[]).unwrap();
		let got = rules(
			&at,
			&parts,
			&plan,
			&Measure { fonts: &fonts },
			color(0),
			inner,
			&mut 1000,
		)
		.unwrap();
		let Shape::Path(points, _) = &got[0].0 else {
			panic!()
		};
		near(points[0].unwrap().1, 150.);
	}
}

#[test]
fn label_only_the_last_segment_on_each_nonempty_side() {
	for up in [true, false] {
		for (percent, values, want) in [
			(false, [3., -2., 4., -2., -1.], vec!["-2", "7", "-3"]),
			(true, [1., 0., 3., 0., 0.], vec!["100"]),
			(false, [0.; 5], vec![]),
		] {
			let mut c = example(up, percent, values);
			let axis = Axis {
				hide: true,
				..Axis::default()
			};
			c.figure.push(if up {
				Part::YAxis(axis)
			} else {
				Part::XAxis(axis)
			});
			let shapes = whole(&c).unwrap();
			let labels: Vec<_> = texts(&shapes)
				.into_iter()
				.filter(|s| s.parse::<f64>().is_ok())
				.collect();
			assert_eq!(labels, want);
		}
	}
}

#[test]
fn raw_overflow_reports_the_original_row_after_sorting() {
	for n in [1e308, -1e308] {
		let c = example(true, false, [1., 2., 3., n, n]);
		assert_eq!(path(&c), "items[0].data.y[3]");
	}
}

#[test]
fn one_visible_slot_still_costs_all_category_series_pairs() {
	let c = example(true, false, [1., 0., 2., 0., 0.]);
	let at = Paths { item: 0, chart: &c };
	let parts = parts(&at).unwrap();
	let mut budget = Budget::new(0, 0);
	budget.slots = 6;
	assert_eq!(plan(&at, &parts, &mut budget).unwrap().slots, 1);
	assert_eq!(budget.slots, 0);
}

/// The texts inside the bars: where they are, and their color.
fn inside(shapes: &[Shape]) -> Vec<(f64, f64, String, Color)> {
	let bars = rects(shapes);
	let of = |s: &Shape| match s {
		Shape::Text(t) => {
			let holds = |r: &Rect| {
				(r.x..r.x + r.width).contains(&t.x) && (r.y..r.y + r.height).contains(&t.y)
			};
			bars.iter()
				.any(holds)
				.then(|| (t.x, t.y, t.text.clone(), t.fill))
		}
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}

#[test]
fn a_segment_holds_its_own_value() {
	for up in [true, false] {
		for percent in [false, true] {
			let values = if percent {
				[3., 2., 5., 0.02, 4.98]
			} else {
				[3., -2., 4., 0.02, 1.]
			};
			let mut c = example(up, percent, values);
			let Part::Mark(mark) = &mut c.figure[0] else {
				unreachable!("a mark")
			};
			let Kind::Bar {
				inside: digits,
				labels,
				..
			} = &mut mark.kind
			else {
				unreachable!("a bar")
			};
			(*digits, *labels) = (Some(2), None);
			let shapes = whole(&c).unwrap();
			let got = inside(&shapes);
			let texts: Vec<_> = got.iter().map(|t| t.2.as_str()).collect();
			// the segment of 0.02 has no room
			let want: &[&str] = if percent {
				&["30", "20", "50", "100"]
			} else {
				&["3", "-2", "4", "1"]
			};
			assert_eq!(texts, want, "{up}");
			// after the three swatches of the legend
			let bars = &rects(&shapes)[3..];
			for ((x, y, _, ink), i) in got.iter().zip(0..) {
				near(*x, bars[i].x + bars[i].width / 2.0);
				near(*y, bars[i].y + bars[i].height / 2.0 + MIDDLE * TICK);
				assert_eq!(*ink, Theme::on(bars[i].fill.unwrap()).ink);
			}
		}
	}
	let mut c = example(true, false, [1.; 5]);
	if let Part::Mark(mark) = &mut c.figure[0] {
		mark.kind = Kind::Bar {
			stacked: false,
			inside: Some(3),
			percent: false,
			bar_width: 0.8,
			category_gap: 0.0,
			labels: None,
		};
	}
	assert_eq!(path(&c), "items[0].figure[0].inside");
}

#[test]
fn a_series_of_the_names_gives_colors_only() {
	let data = || vec![strs("x", &["a", "b", "c"]), nums("y", &[1.0, 2.0, 3.0])];
	let plain = rects(&marks(&chart(BARS, None, data()), SQUARE).unwrap());
	let colored = rects(&marks(&chart(BARS, Some("x"), data()), SQUARE).unwrap());
	assert_eq!(colored.len(), 3);
	for (i, (a, b)) in plain.iter().zip(&colored).enumerate() {
		assert_eq!((a.x, a.y, a.width, a.height), (b.x, b.y, b.width, b.height));
		assert_eq!(b.fill, Some(ON_LIGHT[i]));
	}
	// a script can still set the order of the colors
	let mut c = chart(BARS, Some("x"), data());
	let order = ["c", "b", "a"].map(String::from).to_vec();
	c.figure.push(Part::SeriesOrder(order));
	let ordered = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!(ordered[0].fill, Some(ON_LIGHT[2]));
	assert_eq!(
		(ordered[0].x, ordered[0].width),
		(plain[0].x, plain[0].width)
	);
	// beside other bars, each series has its slot as before
	let mut c = chart(BARS, Some("x"), data());
	c.data.push(nums("z", &[1.0; 3]));
	also(&mut c, BARS, "x", "z", None);
	let four = rects(&marks(&c, SQUARE).unwrap());
	near(four[0].width, plain[0].width / 4.0);
}
