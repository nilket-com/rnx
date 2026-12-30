//! ADR 0518 O, for the core.
use super::*;

const RADAR: Kind = Kind::Radar { bounds: None };
const TEN: Kind = Kind::Radar {
	bounds: Some((0.0, 10.0)),
};

/// Rows of numbers, with the columns a, b and so on.
fn wide(kind: Kind, rows: &[&[f64]]) -> Chart {
	let names = ["a", "b", "c", "d", "e"];
	let n = rows[0].len();
	let data = (0..n)
		.map(|i| nums(names[i], &rows.iter().map(|r| r[i]).collect::<Vec<_>>()))
		.collect();
	let mut c = chart(kind, None, data);
	set(&mut c, |mark| {
		mark.columns = names[..n].iter().map(|n| String::from(*n)).collect();
	});
	c
}
fn set(c: &mut Chart, change: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	change(mark);
}
fn shapes_of(c: &Chart) -> Vec<Vec<(f64, f64)>> {
	let of = |s: &Shape| match s {
		Shape::Area(p, _) => Some(p.clone()),
		_ => None,
	};
	whole(c).unwrap().iter().filter_map(of).collect()
}
/// The lines of the rows, which are 1.5 wide.
fn across(shapes: &[Shape]) -> Vec<Vec<(f64, f64)>> {
	let of = |s: &Shape| match s {
		Shape::Path(p, stroke) if stroke.width >= 1.5 => {
			Some(p.iter().map(|p| p.unwrap()).collect())
		}
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
/// The ends of the axes.
fn axes(shapes: &[Shape]) -> Vec<[f64; 4]> {
	let of = |s: &Shape| match s {
		Shape::Line(l) => Some([l.x1, l.y1, l.x2, l.y2]),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}

#[test]
fn a_radar_goes_clockwise_from_the_top() {
	let c = wide(TEN, &[&[10.0, 5.0, 0.0, 10.0]]);
	let shapes = whole(&c).unwrap();
	let rim = axes(&shapes);
	let [x, y, _, top] = rim[0];
	near(x, 200.0);
	near(y, 150.0);
	// the name above has the height of its letters and 10 below it
	let r = y - top;
	near(r, 150.0 - 10.0 - 12.0);
	near(rim[1][2], 200.0 + r);
	let got = &shapes_of(&c)[0];
	let want = [
		(200.0, 150.0 - r),
		(200.0 + r / 2.0, 150.0),
		(200.0, 150.0),
		(200.0 - r, 150.0),
	];
	for (a, b) in got.iter().zip(want) {
		near(a.0, b.0);
		near(a.1, b.1);
	}
	// the numbers of the scale, and no ranges
	assert_eq!(
		texts(&shapes),
		["0", "2", "4", "6", "8", "10", "a", "b", "c", "d"]
	);
}

#[test]
fn a_column_has_a_range_of_its_own() {
	let c = wide(
		RADAR,
		&[&[1.0, 500.0, 7.0], &[3.0, 100.0, 7.0], &[2.0, 300.0, 7.0]],
	);
	let shapes = whole(&c).unwrap();
	let r = 150.0 - axes(&shapes)[0][3];
	let got = shapes_of(&c);
	let out = |p: (f64, f64)| (p.0 - 200.0).hypot(p.1 - 150.0) / r;
	// a tenth of the range beyond both ends, on 0.8 of the way from 0.15
	let [low, middle, high] = [0.1, 0.6, 1.1].map(|p| 0.15 + 0.8 * p / 1.2);
	for (row, want) in got.iter().zip([[low, high], [high, low], [middle, middle]]) {
		near(out(row[0]), want[0]);
		near(out(row[1]), want[1]);
		// all numbers of the third column are the same
		near(out(row[2]), middle);
	}
	let shown = texts(&shapes);
	assert_eq!(shown, ["a", "1 to 3", "b", "100 to 500", "c", "7 to 7"]);

	let shapes = whole(&wide(Kind::Parallel, &[&[1.0, 500.0], &[3.0, 100.0]])).unwrap();
	let axis = axes(&shapes);
	assert_eq!(axis.len(), 2);
	let [left, top, _, bottom] = axis[0];
	let right = axis[1][0];
	assert_eq!(
		across(&shapes),
		[
			[(left, bottom), (right, top)],
			[(left, top), (right, bottom)]
		]
	);
	assert_eq!(texts(&shapes), ["a", "3", "1", "b", "500", "100"]);
	// very large ranges and very small ones
	for (low, high) in [(-1.7e308, 1.7e308), (0.0, 5e-324)] {
		let list: [&[f64]; 2] = [&[low, high, low], &[high, low, high]];
		let got = across(&whole(&wide(Kind::Parallel, &list)).unwrap());
		assert_eq!([got[0][0].1, got[0][1].1], [bottom, top]);
		assert_eq!(shapes_of(&wide(RADAR, &list)).len(), 2);
	}
}

#[test]
fn names_have_room() {
	let mut c = wide(RADAR, &[&[1.0; 5], &[2.0; 5]]);
	for (width, height) in [(400.0, 300.0), (120.0, 300.0), (300.0, 110.0)] {
		(c.width, c.height) = (width, height);
		for [left, top, right, bottom] in boxes(&whole(&c).unwrap()) {
			assert!(left > -0.01 && right < width + 0.01);
			assert!(top > -0.01 && bottom < height + 0.01);
		}
	}
	(c.width, c.height) = (40.0, 300.0);
	assert_eq!(path(&c), "items[0].width");
	(c.width, c.height) = (300.0, 40.0);
	assert_eq!(path(&c), "items[0].height");
	let mut c = wide(Kind::Parallel, &[&[1.0; 5], &[2.0; 5]]);
	(c.width, c.height) = (30.0, 300.0);
	assert_eq!(path(&c), "items[0].width");
	(c.width, c.height) = (300.0, 50.0);
	assert_eq!(path(&c), "items[0].height");
}

/// The boxes of the names and ranges.
fn boxes(shapes: &[Shape]) -> Vec<[f64; 4]> {
	let fonts = Fonts::new(&[]).unwrap();
	let of = |s: &Shape| match s {
		Shape::Text(t) => {
			let wide = fonts.width(&t.text, t.font, t.size).unwrap();
			let left = match t.anchor {
				Anchor::Start => t.x,
				Anchor::Middle => t.x - wide / 2.0,
				Anchor::End => t.x - wide,
			};
			Some([left, t.y - 0.73 * t.size, left + wide, t.y])
		}
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}

#[test]
fn names_do_not_touch_each_other() {
	for n in 3..=12 {
		let names: Vec<_> = (0..n).map(|i| format!("column {i:02}")).collect();
		let list = [18_000.0, 72_000.0];
		let data = names.iter().map(|name| nums(name, &list)).collect();
		let mut c = chart(RADAR, None, data);
		set(&mut c, |mark| mark.columns = names.clone());
		// the sizes that the errors ask for are enough, and just so
		(c.width, c.height) = (100.0, 100.0);
		let mut asked = 0;
		while let Err(e) = whole(&c) {
			let need: f64 = e.message.rsplit(' ').next().unwrap().parse().unwrap();
			match e.path.as_str() {
				"items[0].width" => c.width = need,
				"items[0].height" => c.height = need,
				path => panic!("{path}: {}", e.message),
			}
			asked += 1;
			assert!(asked <= 3, "{n} columns: {}", e.message);
		}
		assert!(asked > 0);
		for (width, height) in [(c.width, c.height), (c.width + 9.0, 900.0), (900.0, 700.0)] {
			(c.width, c.height) = (width, height);
			let boxes = boxes(&whole(&c).unwrap());
			assert_eq!(boxes.len(), 2 * n);
			for (i, a) in boxes.iter().enumerate() {
				assert!(a[0] > -0.01 && a[2] < width + 0.01, "{n}: {a:?}");
				for b in &boxes[..i] {
					let free = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
					assert!(free, "{n} columns: {a:?} {b:?}");
				}
			}
		}
	}
}

#[test]
fn a_row_needs_each_number() {
	for kind in [RADAR, TEN, Kind::Parallel] {
		let mut c = wide(
			kind,
			&[&[1.0, 2.0, 3.0], &[2.0, 3.0, 4.0], &[3.0, 4.0, 5.0]],
		);
		let Values::Numbers(list) = &mut c.data[1].values else {
			unreachable!("numbers")
		};
		list[1] = None;
		c.data.push(strs("s", &["x", "y", "z"]));
		set(&mut c, |mark| mark.series = Some("s".into()));
		c.figure.push(Part::Focus(vec!["x".into()]));
		let shapes = whole(&c).unwrap();
		let got = across(&shapes);
		assert_eq!(got.len(), 2);
		// the row in focus is painted last, and its line is heavier
		let widths: Vec<_> = shapes
			.iter()
			.filter_map(|s| match s {
				Shape::Path(_, stroke) if stroke.width >= 1.5 => Some(stroke.width),
				_ => None,
			})
			.collect();
		near(widths[1], widths[0] * 1.6);
		// no row at all
		let mut c = wide(kind, &[&[1.0, 2.0, 3.0]]);
		for column in &mut c.data {
			column.values = Values::Missing(1);
		}
		let shapes = whole(&c).unwrap();
		assert!(across(&shapes).is_empty() && texts(&shapes).contains(&"a"));
	}
}

#[test]
fn rows_refuse_what_they_cannot_show() {
	let columns = "items[0].figure[0].columns";
	assert_eq!(path(&wide(RADAR, &[&[1.0, 2.0]])), columns);
	assert_eq!(path(&wide(Kind::Parallel, &[&[1.0]])), columns);
	let base = || wide(Kind::Parallel, &[&[1.0, 2.0, 3.0]]);
	for names in [["a", "b", "a"], ["a", "b", "z"]] {
		let mut c = base();
		set(&mut c, |mark| {
			mark.columns = names.map(String::from).to_vec()
		});
		assert_eq!(path(&c), columns);
	}
	let mut c = base();
	c.data[2] = strs("c", &["no"]);
	assert_eq!(path(&c), columns);
	assert_eq!(path(&wide(TEN, &[&[1.0, 11.0, 3.0]])), "items[0].data.b[0]");
	let kind = Kind::Radar {
		bounds: Some((1.0, 1.0)),
	};
	assert_eq!(
		path(&wide(kind, &[&[1.0, 1.0, 1.0]])),
		"items[0].figure[0].bounds"
	);
	let mut c = base();
	c.figure.push(Part::Panel(color(0xeeeeee)));
	assert_eq!(path(&c), "items[0].figure[1]");
	let mut c = base();
	set(&mut c, |mark| {
		mark.kind = LINE;
		(mark.x, mark.y) = ("a".into(), "b".into());
	});
	assert_eq!(path(&c), columns);
}
