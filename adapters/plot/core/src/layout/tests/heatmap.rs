//! ADR 0518 C, for the core.
use super::*;
use crate::Middle;

const PLAIN: Kind = Kind::Heatmap { middle: None };
const ZERO: Kind = Kind::Heatmap {
	middle: Some(Middle::Zero),
};
fn around(v: f64) -> Kind {
	Kind::Heatmap {
		middle: Some(Middle::At(v)),
	}
}

type Row<'a> = (&'a str, &'a str, Option<f64>);
fn grid(kind: Kind, rows: &[Row]) -> Chart {
	let x: Vec<&str> = rows.iter().map(|r| r.0).collect();
	let y: Vec<&str> = rows.iter().map(|r| r.1).collect();
	let v = Column {
		name: "v".into(),
		values: Values::Numbers(rows.iter().map(|r| r.2).collect()),
	};
	let mut c = chart(kind, None, vec![strs("x", &x), strs("y", &y), v]);
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.value = Some("v".into());
	c
}
/// Values for the cells of a row, from the left.
fn row(kind: Kind, values: &[f64]) -> Chart {
	let names = ["a", "b", "c", "d", "e"];
	let rows: Vec<Row> = names
		.iter()
		.zip(values)
		.map(|(name, v)| (*name, "y", Some(*v)))
		.collect();
	grid(kind, &rows)
}
/// The rectangles between the ends of the clip.
fn cells(shapes: &[Shape]) -> Vec<Rect> {
	let from = shapes.iter().position(|s| matches!(s, Shape::Clip(_)));
	let to = shapes.iter().position(|s| *s == Shape::Unclip);
	rects(&shapes[from.unwrap()..to.unwrap()])
}
fn fills(c: &Chart) -> Vec<Color> {
	let shapes = whole(c).unwrap();
	cells(&shapes).iter().map(|r| r.fill.unwrap()).collect()
}
/// The numbers of the key, which are the last texts.
fn key(c: &Chart, n: usize) -> Vec<String> {
	let shapes = whole(c).unwrap();
	let texts = texts(&shapes);
	let from = texts.iter().rposition(|t| *t == "v").unwrap();
	assert_eq!(texts.len(), from + 1 + n, "{texts:?}");
	texts[from + 1..].iter().map(|t| t.to_string()).collect()
}

/// Polariton's own case of three columns and two rows, with the first row of
/// names at the top. Names keep the order of their rows here.
#[test]
fn cells_are_where_polariton_draws_them() {
	let rows = [
		("c0", "row-a", Some(1.0)),
		("c1", "row-b", Some(16.0)),
		("c0", "row-b", Some(8.0)),
		("c2", "row-a", Some(4.0)),
		("c2", "row-b", Some(32.0)),
		("c1", "row-a", Some(2.0)),
	];
	let plot = Inner {
		left: 0.0,
		top: 0.0,
		width: 300.0,
		height: 200.0,
	};
	let got = rects(&marks(&grid(PLAIN, &rows), plot).unwrap());
	let places: Vec<(f64, f64)> = got.iter().map(|r| (r.x, r.y)).collect();
	let want = [
		(0.0, 0.0),
		(100.0, 100.0),
		(0.0, 100.0),
		(200.0, 0.0),
		(200.0, 100.0),
		(100.0, 0.0),
	];
	assert_eq!(places, want);
	for r in &got {
		assert_eq!((r.width, r.height), (100.0, 100.0));
		assert_eq!(r.stroke.unwrap().width, 1.0);
	}
	// an edge leaves small cells their color
	let small = Inner { width: 6.0, ..plot };
	let got = rects(&marks(&grid(PLAIN, &rows), small).unwrap());
	assert_eq!(got[0].stroke.unwrap().width, 0.25);
	let shapes = whole(&grid(PLAIN, &rows)).unwrap();
	let expected = [1.0, 16.0, 8.0, 4.0, 32.0, 2.0].map(|v| ramp(&VIRIDIS, (v - 1.0) / 31.0));
	let colors: Vec<Color> = cells(&shapes).iter().map(|r| r.fill.unwrap()).collect();
	assert_eq!(colors, expected);
}

#[test]
fn a_cell_without_a_value_stays_empty() {
	let rows = [
		("a", "u", None),
		("b", "v", Some(5.0)),
		("c", "u", Some(7.0)),
	];
	let c = grid(PLAIN, &rows);
	assert_eq!(fills(&c), [VIRIDIS[0], VIRIDIS[4]]);
	assert_eq!(key(&c, 2), ["7", "5"]);
	// its names have their places
	let shapes = whole(&c).unwrap();
	for name in ["a", "b", "c", "u", "v"] {
		assert!(texts(&shapes).contains(&name), "{name}");
	}
	for rows in [&[("a", "u", None)][..], &[]] {
		for kind in [PLAIN, ZERO, around(3.0)] {
			let c = grid(kind, rows);
			assert!(fills(&c).is_empty());
			assert!(!texts(&whole(&c).unwrap()).contains(&"v"));
		}
	}
}

#[test]
fn colors_go_from_the_lowest_to_the_highest_value() {
	assert_eq!(
		fills(&row(PLAIN, &[-50.0, 100.0, 25.0])),
		[VIRIDIS[0], VIRIDIS[4], VIRIDIS[2]]
	);
	// one value has the first color, and nothing to compare it with
	for kind in [PLAIN, ZERO] {
		let same = row(kind, &[3.0, 3.0]);
		let first = if kind == PLAIN {
			VIRIDIS[0]
		} else {
			BLUE_WHITE_RED[0]
		};
		assert_eq!(fills(&same), [first; 2]);
		assert!(!texts(&whole(&same).unwrap()).contains(&"v"));
	}
	let mut c = row(PLAIN, &[0.0, 1.0]);
	c.figure
		.push(Part::Palette(vec![color(0), color(0xff0000)]));
	assert_eq!(fills(&c), [color(0), color(0xff0000)]);
}

/// The places on the ramp are those of `ContinuousColorScale` in Polariton.
#[test]
fn a_middle_has_half_of_the_colors_on_each_side() {
	let [low, white, high] = BLUE_WHITE_RED;
	let values = [-50.0, 0.0, 100.0, -25.0, 50.0];
	let quarters = [0.25, 0.75].map(|part| ramp(&BLUE_WHITE_RED, part));
	let want = [low, white, high, quarters[0], quarters[1]];
	let c = row(ZERO, &values);
	assert_eq!(fills(&c), want);
	assert_eq!(key(&c, 3), ["100", "-50", "0"]);
	let c = row(around(10.0), &values);
	assert_eq!(fills(&c)[0], low);
	assert_eq!(fills(&c)[1], ramp(&BLUE_WHITE_RED, 0.5 * (50.0 / 60.0)));
	assert_eq!(key(&c, 3), ["100", "-50", "10"]);
	// zero is not between these, so white is halfway
	for values in [[10.0, 50.0, 30.0], [0.0, 4.0, 2.0], [-4.0, 0.0, -2.0]] {
		let c = row(ZERO, &values);
		assert_eq!(fills(&c), [low, high, white]);
		assert_eq!(key(&c, 2).len(), 2);
	}
}

#[test]
fn the_numbers_of_a_key_differ() {
	assert_eq!(key(&row(PLAIN, &[0.1234, 98.76]), 2), ["98.8", "0.123"]);
	assert_eq!(key(&row(PLAIN, &[1000.1, 1000.2]), 2), ["1000.2", "1000.1"]);
	let next = f64::from_bits(1.0f64.to_bits() + 1);
	let ends = key(&row(PLAIN, &[1.0, next]), 2);
	assert_ne!(ends[0], ends[1]);
}

#[test]
fn a_key_stays_in_its_chart() {
	let c = row(ZERO, &[-1.0, 1.0]);
	for s in whole(&c).unwrap() {
		if let Shape::Rect(r) = s {
			assert!(r.x + r.width <= c.x + c.width && r.y + r.height <= c.y + c.height);
		}
	}
	let mut hidden = c.clone();
	hidden.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	let wide = |c: &Chart| cells(&whole(c).unwrap())[0].width;
	assert!(wide(&hidden) > wide(&c));
	// three numbers need more room than two
	let height = |kind| {
		let low = |height: &f64| {
			let mut c = row(kind, &[-1.0, 1.0]);
			c.height = *height;
			whole(&c).is_ok()
		};
		(20..200).map(f64::from).find(low).unwrap()
	};
	assert_eq!(height(ZERO), height(PLAIN) + 14.0);
	let mut low = c;
	low.height = height(ZERO) - 1.0;
	let (at, message) = error(&low);
	assert_eq!(at, "items[0].height");
	assert!(message.contains("the key of the colors"), "{message}");
}

#[test]
fn a_heatmap_refuses_what_it_cannot_draw() {
	let fails = |change: fn(&mut Chart)| {
		let mut c = row(PLAIN, &[1.0, 2.0]);
		change(&mut c);
		path(&c)
	};
	let first = "items[0].figure[0]";
	assert_eq!(
		fails(|c| c.data[0] = nums("x", &[1.0, 2.0])),
		format!("{first}.x")
	);
	assert_eq!(
		fails(|c| c.data[1] = nums("y", &[1.0, 2.0])),
		format!("{first}.y")
	);
	assert_eq!(
		fails(|c| c.data[2] = strs("v", &["a", "b"])),
		format!("{first}.value")
	);
	assert_eq!(
		fails(|c| c.data[2].name = "w".into()),
		format!("{first}.value")
	);
	assert_eq!(
		fails(|c| c.data[2] = nums("v", &[1.0, f64::NAN])),
		"items[0].data.v[1]"
	);
	assert_eq!(
		fails(|c| c.data[2] = nums("v", &[-f64::MAX, f64::MAX])),
		"items[0].data.v"
	);
	for (axis, name) in [(0, "x"), (1, "y")] {
		let mut c = row(PLAIN, &[1.0, 2.0]);
		c.data[axis].values = Values::Strings(vec![Some("a".into()), None]);
		assert_eq!(path(&c), format!("items[0].data.{name}[1]"));
	}
	// also for equal values, and for none
	for pair in [
		[Some(1.0), Some(9.0)],
		[Some(1.0), Some(1.0)],
		[None, Some(1.0)],
		[None, None],
	] {
		let c = grid(PLAIN, &[("a", "u", pair[0]), ("a", "u", pair[1])]);
		let (at, message) = error(&c);
		assert_eq!(at, "items[0].data.x[1]");
		assert_eq!(message, "is the same cell as row 0");
	}
	for v in [1.0, 2.0, 0.0, 3.0, f64::NAN, f64::INFINITY] {
		let c = row(around(v), &[1.0, 2.0]);
		assert_eq!(path(&c), format!("{first}.diverging_at"), "{v}");
	}
	assert_eq!(
		path(&row(around(1.0), &[1.0, 1.0])),
		format!("{first}.diverging_at")
	);
	assert_eq!(fails(|c| also(c, DOTS, "x", "y", None)), first);
	assert_eq!(
		fails(|c| c.figure.push(Part::XAxis(log(None)))),
		"items[0].figure[1].scale"
	);
	assert_eq!(
		fails(|c| c.figure.push(Part::Palette(vec![color(0)]))),
		"items[0].figure[1].colors"
	);
	assert_eq!(
		fails(|c| {
			c.figure.push(Part::Legend(Legend {
				hide: false,
				only: true,
			}));
		}),
		"items[0].figure[1].only"
	);
	let mut c = row(PLAIN, &[1.0, 2.0]);
	// two names of about 230 units in a chart of 400
	let long = ["n", "o"].map(|letter| letter.repeat(36));
	c.data[0] = strs("x", &[long[0].as_str(), long[1].as_str()]);
	let (at, message) = error(&c);
	assert_eq!(at, "items[0].width");
	assert!(message.ends_with("or a hidden axis"), "{message}");
	let mut c = row(PLAIN, &[1.0, 2.0]);
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.series = Some("x".into());
	assert_eq!(path(&c), format!("{first}.series"));
}
