//! ADR 0518 G, for the core.
use super::*;

const PLAIN: Kind = Kind::Waterfall {
	bar_width: 0.5,
	category_gap: 0.0,
	labels: None,
};
const LABELED: Kind = Kind::Waterfall {
	bar_width: 0.5,
	category_gap: 0.0,
	labels: Some(3),
};
fn steps(kind: Kind, lying: bool, values: &[Option<f64>], totals: &[&str]) -> Chart {
	let names: Vec<String> = (0..values.len()).map(|i| format!("k{i}")).collect();
	let names: Vec<&str> = names.iter().map(String::as_str).collect();
	let (key, length) = if lying { ("y", "x") } else { ("x", "y") };
	let changes = Column {
		name: length.into(),
		values: Values::Numbers(values.to_vec()),
	};
	let mut c = chart(kind, None, vec![strs(key, &names), changes]);
	if let Part::Mark(mark) = &mut c.figure[0] {
		mark.totals = totals.iter().map(|t| t.to_string()).collect();
	}
	c
}
fn within(mut c: Chart, lying: bool, low: f64, high: f64) -> Chart {
	let axis = Axis {
		bounds: Some((low, high)),
		..Axis::default()
	};
	c.figure.push(if lying {
		Part::XAxis(axis)
	} else {
		Part::YAxis(axis)
	});
	c
}
const RISE: Color = ON_LIGHT[0];
const FALL: Color = ON_LIGHT[1];
const TOTAL: Color = ON_LIGHT[2];

#[test]
fn each_bar_starts_where_the_one_before_it_ends() {
	// 0 to 5, 5 to -5, a total of -5, and -5 to -3
	let values = [Some(5.0), Some(-10.0), None, Some(2.0)];
	let c = within(steps(PLAIN, false, &values, &["k2"]), false, -10.0, 10.0);
	let shapes = marks(&c, SQUARE).unwrap();
	let got = rects(&shapes);
	let want = [
		(27.5, 110.0, 110.0, RISE),
		(137.5, 110.0, 220.0, FALL),
		(247.5, 220.0, 110.0, TOTAL),
		(357.5, 286.0, 44.0, RISE),
	];
	assert_eq!(got.len(), want.len());
	for (r, (x, y, height, color)) in got.iter().zip(want) {
		near(r.x, x);
		near(r.y, y);
		near(r.width, 55.0);
		near(r.height, height);
		assert_eq!(r.fill, Some(color));
	}
	// each line lies at the total between two bars
	let links: Vec<_> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Line(l) => Some((l.x1, l.x2, l.y1, l.y2)),
			_ => None,
		})
		.collect();
	assert_eq!(links.len(), 3);
	for (i, y) in [110.0, 330.0, 330.0].into_iter().enumerate() {
		near(links[i].0, 82.5 + 110.0 * i as f64);
		near(links[i].1, 137.5 + 110.0 * i as f64);
		near(links[i].2, y);
		near(links[i].3, y);
	}

	let c = within(steps(PLAIN, true, &values, &["k2"]), true, -10.0, 10.0);
	let got = rects(&marks(&c, SQUARE).unwrap());
	near(got[1].x, 110.0);
	near(got[1].width, 220.0);
	near(got[1].y, 137.5);
	assert_eq!(got[2].fill, Some(TOTAL));
}

#[test]
fn a_total_starts_or_sums() {
	// the first row can bring a total, and a change can be missing
	let values = [Some(8.0), None, Some(-3.0), None];
	let c = within(
		steps(PLAIN, false, &values, &["k0", "k3"]),
		false,
		0.0,
		10.0,
	);
	let shapes = marks(&c, SQUARE).unwrap();
	let got = rects(&shapes);
	assert_eq!(got.len(), 3);
	near(got[0].height, 352.0);
	near(got[1].y, 88.0);
	near(got[1].height, 132.0);
	near(got[2].height, 220.0);
	// the line crosses the empty place
	let link = shapes.iter().find_map(|s| match s {
		Shape::Line(l) => Some((l.x1, l.x2)),
		_ => None,
	});
	near(link.unwrap().0, 82.5);
	near(link.unwrap().1, 247.5);
	// the colors stay, whatever happens first
	let falls = steps(PLAIN, false, &[Some(-1.0), Some(2.0)], &[]);
	let shapes = whole(&falls).unwrap();
	let fills: Vec<_> = rects(&shapes).iter().filter_map(|r| r.fill).collect();
	assert_eq!(fills, [RISE, FALL, FALL, RISE]);
	assert_eq!(texts(&shapes)[..2], ["increase", "decrease"]);
}

#[test]
fn changes_have_their_sign_and_totals_have_none() {
	let values = [Some(50.0), Some(12.5), Some(-41.0), Some(0.0), None];
	for lying in [false, true] {
		let c = steps(LABELED, lying, &values, &["k0", "k4"]);
		let shapes = whole(&c).unwrap();
		let find = |text: &str| {
			let found = shapes.iter().rev().find_map(|s| match s {
				Shape::Text(t) if t.text == text => Some((t.x, t.y)),
				_ => None,
			});
			found.unwrap_or_else(|| panic!("{text}"))
		};
		// after the three swatches of the legend
		let bars = &rects(&shapes)[3..];
		assert_eq!(bars.len(), 4);
		let (rise, fall) = (find("+12.5"), find("-41"));
		if lying {
			near(rise.0, bars[1].x + bars[1].width + VALUE_GAP);
			near(fall.0, bars[2].x - VALUE_GAP);
		} else {
			near(rise.1, bars[1].y - 4.0);
			near(fall.1, bars[2].y + bars[2].height + 4.0 + 0.73 * TICK);
		}
		find("50");
		find("0");
		find("21.5");
	}
	// without totals too, and a rise that ends below zero is written above it
	let c = steps(LABELED, false, &[Some(5.0), Some(-9.0), Some(3.0)], &[]);
	let shapes = whole(&c).unwrap();
	let rise = shapes.iter().rev().find_map(|s| match s {
		Shape::Text(t) if t.text == "+3" => Some(t.y),
		_ => None,
	});
	assert!(texts(&shapes).contains(&"+5"));
	near(rise.unwrap(), rects(&shapes)[4].y - 4.0);
}

#[test]
fn a_waterfall_refuses_what_does_not_add_up() {
	let of = |values: &[Option<f64>], totals: &[&str]| path(&steps(PLAIN, false, values, totals));
	assert_eq!(of(&[Some(1.0), Some(2.0)], &["k1"]), "items[0].data.y[1]");
	assert_eq!(
		of(&[Some(1.0)], &["k0", "k7"]),
		"items[0].figure[0].totals[1]"
	);
	let twice = of(&[Some(1.0), None], &["k1", "k1"]);
	assert_eq!(twice, "items[0].figure[0].totals[1]");
	assert_eq!(of(&[Some(1e308), Some(1e308)], &[]), "items[0].data.y[1]");
	assert_eq!(of(&[Some(f64::NAN)], &[]), "items[0].data.y[0]");
	let mut twice = steps(PLAIN, false, &[Some(1.0); 3], &[]);
	twice.data[0] = strs("x", &["a", "b", "a"]);
	assert_eq!(path(&twice), "items[0].data.x[2]");
	// its bars start at zero
	let off = within(steps(PLAIN, false, &[Some(3.0)], &[]), false, 1.0, 5.0);
	assert_eq!(path(&off), "items[0].figure[1].bounds");
	let mut log = steps(PLAIN, false, &[Some(3.0)], &[]);
	log.figure.push(Part::YAxis(Axis {
		scale: Some(crate::Scale::Log),
		bounds: Some((1.0, 5.0)),
		..Axis::default()
	}));
	assert_eq!(path(&log), "items[0].figure[1].scale");
	let mut two = steps(PLAIN, false, &[Some(3.0)], &[]);
	also(&mut two, BARS, "x", "y", None);
	assert_eq!(path(&two), "items[0].figure[1]");
	let mut series = steps(PLAIN, false, &[Some(3.0)], &[]);
	let mut bar = steps(BARS, false, &[Some(3.0)], &["k0"]);
	assert_eq!(path(&bar), "items[0].figure[0].totals");
	for (c, field) in [(&mut series, "series"), (&mut bar, "from")] {
		if let Part::Mark(mark) = &mut c.figure[0] {
			mark.kind = PLAIN;
			mark.series = (field == "series").then(|| "x".into());
			mark.from = (field == "from").then(|| "y".into());
		}
		assert_eq!(path(c), format!("items[0].figure[0].{field}"));
	}
	assert!(whole(&steps(LABELED, false, &[], &[])).is_ok());
}
