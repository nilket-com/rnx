//! ADR 0518 D, for the core.
use super::*;

const BUBBLE: Kind = Kind::Bubble { point_size: 1.0 };

fn change(c: &mut Chart, set: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	set(mark);
}
fn axis() -> Axis {
	Axis {
		bounds: Some((0.0, 10.0)),
		..Axis::default()
	}
}
/// Bubbles between fixed bounds, with the sizes of a column `s`.
fn bubbles(points: &[(f64, f64)], sizes: &[Option<f64>]) -> Chart {
	let of = |i: fn(&(f64, f64)) -> f64| points.iter().map(i).collect::<Vec<_>>();
	let size = Column {
		name: "s".into(),
		values: Values::Numbers(sizes.to_vec()),
	};
	let data = vec![nums("x", &of(|p| p.0)), nums("y", &of(|p| p.1)), size];
	let mut c = chart(BUBBLE, None, data);
	change(&mut c, |mark| mark.size = Some("s".into()));
	c.figure.push(Part::XAxis(axis()));
	c.figure.push(Part::YAxis(axis()));
	c
}
/// Colors by a column `c`.
fn colored(mut c: Chart, values: &[Option<f64>]) -> Chart {
	c.data.push(Column {
		name: "c".into(),
		values: Values::Numbers(values.to_vec()),
	});
	change(&mut c, |mark| mark.value = Some("c".into()));
	c
}
fn found(shapes: &[Shape]) -> Vec<(f64, f64, f64, Color)> {
	let of = |s: &Shape| match s {
		Shape::Bubble(x, y, r, color) => Some((*x, *y, *r, *color)),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}
fn wide(shapes: &[Shape]) -> f64 {
	let of = |s: &Shape| match s {
		Shape::Clip(r) => Some(r.width),
		_ => None,
	};
	shapes.iter().find_map(of).unwrap()
}
const THREE: [(f64, f64); 3] = [(2.5, 2.5), (5.0, 5.0), (7.5, 7.5)];

#[test]
fn a_bubble_has_the_radius_of_polariton() {
	let c = bubbles(&THREE, &[Some(10.0), Some(30.0), Some(20.0)]);
	let got = found(&marks(&c, SQUARE).unwrap());
	let want = [
		(110.0, 330.0, 2.0, ON_LIGHT[0]),
		(220.0, 220.0, 30.0, ON_LIGHT[0]),
		(330.0, 110.0, 16.0, ON_LIGHT[0]),
	];
	assert_eq!(got, want);
	let mut c = c;
	change(&mut c, |mark| mark.kind = Kind::Bubble { point_size: 0.5 });
	let radii = |c: &Chart| -> Vec<f64> {
		let shapes = marks(c, SQUARE).unwrap();
		found(&shapes).iter().map(|b| b.2).collect()
	};
	assert_eq!(radii(&c), [1.0, 15.0, 8.0]);
	// equal sizes are the least, as there
	assert_eq!(radii(&bubbles(&THREE, &[Some(4.0); 3])), [2.0; 3]);
}

#[test]
fn a_row_needs_all_its_numbers() {
	let c = bubbles(&THREE, &[Some(10.0), None, Some(20.0)]);
	let got = found(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.iter().map(|b| b.2).collect::<Vec<_>>(), [2.0, 30.0]);
	// the span of the sizes is that of the rows that are drawn
	let c = colored(c, &[None, Some(1.0), Some(2.0)]);
	let got = found(&marks(&c, SQUARE).unwrap());
	assert_eq!(got.iter().map(|b| b.2).collect::<Vec<_>>(), [2.0]);
	let none = bubbles(&THREE, &[None; 3]);
	assert!(found(&whole(&none).unwrap()).is_empty());
	assert!(!texts(&whole(&none).unwrap()).contains(&"s"));
}

#[test]
fn colors_show_a_column() {
	let values = [Some(-1.0), Some(1.0), Some(0.0)];
	let c = colored(bubbles(&THREE, &[Some(1.0); 3]), &values);
	let shapes = whole(&c).unwrap();
	let colors: Vec<Color> = found(&shapes).iter().map(|b| b.3).collect();
	assert_eq!(colors[..3], [VIRIDIS[0], VIRIDIS[4], VIRIDIS[2]]);
	let mut c = c;
	change(&mut c, |mark| {
		mark.kind = SCATTER;
		mark.size = None;
	});
	let shapes = whole(&c).unwrap();
	let dots: Vec<(f64, Color)> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Circle(_, _, r, color) => Some((*r, *color)),
			_ => None,
		})
		.collect();
	assert_eq!(
		dots,
		[(3.0, VIRIDIS[0]), (3.0, VIRIDIS[4]), (3.0, VIRIDIS[2])]
	);
	let texts = texts(&shapes);
	assert_eq!(texts[texts.len() - 3..], ["c", "1", "-1"]);
	// one value alone has nothing to compare it with
	let same = colored(bubbles(&THREE, &[Some(1.0); 3]), &[Some(5.0); 3]);
	assert!(!self::texts(&whole(&same).unwrap()).contains(&"c"));
}

#[test]
fn the_keys_stand_below_each_other() {
	let sizes = [Some(10.0), Some(30.0), Some(20.0)];
	let mut c = colored(bubbles(&THREE, &sizes), &[Some(0.0), Some(1.0), Some(2.0)]);
	c.height = 400.0;
	let shapes = whole(&c).unwrap();
	let texts = texts(&shapes);
	assert_eq!(
		texts[texts.len() - 7..],
		["s", "10", "20", "30", "c", "2", "0"]
	);
	// the samples have the sizes that the plot has
	let key = &found(&shapes)[3..];
	assert_eq!(
		key.iter().map(|b| b.2).collect::<Vec<_>>(),
		[2.0, 16.0, 30.0]
	);
	for pair in key.windows(2) {
		assert_eq!(pair[0].0, pair[1].0);
		assert!(pair[1].1 - pair[0].1 >= pair[0].2 + pair[1].2 + 4.0);
	}
	let bottom = key[2].1 + key[2].2;
	for s in &shapes {
		if let Shape::Rect(r) = s {
			assert!(r.y >= bottom);
			assert!(r.x + r.width <= c.width && r.y + r.height <= c.height);
		}
	}
	let mut hidden = c.clone();
	hidden.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	let hidden = whole(&hidden).unwrap();
	assert_eq!(found(&hidden).len(), 3);
	assert!(wide(&hidden) > wide(&shapes));
	for (height, what) in [(150.0, "the sizes"), (220.0, "the colors")] {
		c.height = height;
		let (at, message) = error(&c);
		assert_eq!(at, "items[0].height");
		assert!(message.contains(what), "{message}");
		// the height that it names is enough for this key
		let need = message.split("needs ").nth(1).unwrap();
		let need: f64 = need.split(',').next().unwrap().parse().unwrap();
		c.height = need;
		let still = whole(&c).err().map(|e| e.message).unwrap_or_default();
		assert!(!still.contains(what), "{still}");
	}
}

#[test]
fn series_have_their_colors_and_a_legend() {
	let sizes = [Some(10.0), Some(30.0), Some(20.0)];
	let mut c = bubbles(&THREE, &sizes);
	c.data.push(strs("g", &["a", "b", "a"]));
	change(&mut c, |mark| mark.series = Some("g".into()));
	let shapes = whole(&c).unwrap();
	let colors: Vec<Color> = found(&shapes).iter().map(|b| b.3).collect();
	assert_eq!(colors[..3], [ON_LIGHT[0], ON_LIGHT[0], ON_LIGHT[1]]);
	assert_eq!(texts(&shapes)[..2], ["a", "b"]);
	// a focus paints its series last, and leaves the sizes
	c.figure.push(Part::Focus(vec!["a".into()]));
	let got = found(&whole(&c).unwrap());
	let radii: Vec<f64> = got[..3].iter().map(|b| b.2).collect();
	assert_eq!(radii, [30.0, 2.0, 16.0]);
	// and another mark can go with it
	also(&mut c, LINE, "x", "y", None);
	assert!(whole(&c).is_ok());
}

#[test]
fn points_refuse_what_they_cannot_show() {
	let first = "items[0].figure[0]";
	let start = || {
		colored(
			bubbles(&THREE, &[Some(1.0), Some(2.0), Some(3.0)]),
			&[Some(1.0), Some(2.0), Some(3.0)],
		)
	};
	let fails = |change: fn(&mut Chart)| {
		let mut c = start();
		change(&mut c);
		path(&c)
	};
	assert_eq!(
		fails(|c| c.data[2] = strs("s", &["a"; 3])),
		format!("{first}.size")
	);
	assert_eq!(
		fails(|c| c.data[3] = strs("c", &["a"; 3])),
		format!("{first}.color")
	);
	assert_eq!(
		fails(|c| c.data[2] = nums("s", &[1.0, f64::NAN, 2.0])),
		"items[0].data.s[1]"
	);
	assert_eq!(
		fails(|c| c.data[3] = nums("c", &[-f64::MAX, f64::MAX, 2.0])),
		"items[0].data.c"
	);
	assert_eq!(
		fails(|c| change(c, |mark| mark.size = None)),
		format!("{first}.size")
	);
	assert_eq!(
		fails(|c| change(c, |mark| mark.size = Some("z".into()))),
		format!("{first}.size")
	);
	assert_eq!(
		fails(|c| change(c, |mark| mark.series = Some("g".into()))),
		format!("{first}.series")
	);
	assert_eq!(
		fails(|c| change(c, |mark| mark.kind = Kind::Bubble { point_size: 9.0 })),
		format!("{first}.point_size")
	);
	// a color column needs the figure for itself, and a size needs its key
	assert_eq!(fails(|c| also(c, LINE, "x", "y", None)), first);
	let mut c = bubbles(&THREE, &[Some(1.0); 3]);
	let again = c.figure[0].clone();
	c.figure.push(again);
	assert_eq!(path(&c), "items[0].figure[3]");
}
