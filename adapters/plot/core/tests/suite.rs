//! ADR 0508, Controls 1, 6 and 7, for the core.
use rnx_plot_core::*;

const INK: Color = Color([0xe8, 0xee, 0xf6]);
const BLUE: Color = Color([0x3b, 0x9e, 0xff]);
const DARK: Color = Color([7, 11, 18]);

fn page(items: Vec<Item>) -> Page {
	Page {
		fonts: vec![],
		width: 100.0,
		height: 50.0,
		background: DARK,
		items,
	}
}
fn rect() -> Rect {
	Rect {
		x: 10.0,
		y: 10.0,
		width: 20.0,
		height: 10.0,
		radius: 0.0,
		fill: Some(BLUE),
		stroke: None,
	}
}
fn text(s: &str) -> Text {
	Text {
		track: 0.0,
		x: 50.0,
		y: 30.0,
		text: s.into(),
		font: Face::Sans,
		size: 10.0,
		fill: INK,
		anchor: Anchor::Start,
	}
}
fn pixels(page: &Page, scale: u32) -> (u32, u32, Vec<u8>) {
	let bytes = png(page, scale).unwrap();
	let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
		.read_info()
		.unwrap();
	let mut data = vec![0; reader.output_buffer_size().unwrap()];
	let info = reader.next_frame(&mut data).unwrap();
	(info.width, info.height, data)
}
fn at(p: &(u32, u32, Vec<u8>), x: u32, y: u32) -> [u8; 3] {
	let i = (y * p.0 + x) as usize * 4;
	[p.2[i], p.2[i + 1], p.2[i + 2]]
}
fn path(result: Result<impl Sized, Error>) -> String {
	result.err().expect("an error").path
}

#[test]
fn items_are_drawn_in_order_at_the_scale() {
	let mut over = rect();
	over.x = 20.0;
	over.fill = Some(INK);
	let p = pixels(&page(vec![Item::Rect(rect()), Item::Rect(over)]), 2);
	assert_eq!((p.0, p.1), (200, 100));
	assert_eq!(at(&p, 19, 25), DARK.0);
	assert_eq!(at(&p, 21, 25), BLUE.0);
	assert_eq!(at(&p, 41, 25), INK.0);
}

#[test]
fn a_width_is_the_sum_of_the_advances() {
	// DejaVu Sans Mono advances 1233 of 2048 units for every glyph
	let one = 10.0 * 1233.0 / 2048.0;
	assert_eq!(text_width("0", Face::Mono, 10.0).unwrap(), one);
	assert_eq!(text_width("12.5★", Face::Mono, 10.0).unwrap(), 5.0 * one);
	assert_eq!(text_width("", Face::Sans, 10.0).unwrap(), 0.0);
	assert!(
		text_width("rnx", Face::SansBold, 10.0).unwrap()
			> text_width("rnx", Face::Sans, 10.0).unwrap()
	);
}

#[test]
fn an_anchor_places_the_ink() {
	let columns = |anchor| {
		let mut t = text("MMM");
		t.anchor = anchor;
		let p = pixels(&page(vec![Item::Text(t)]), 1);
		let inked = |x: &u32| (0..p.1).any(|y| at(&p, *x, y) != DARK.0);
		let mut all = (0..p.0).filter(inked);
		let first = all.next().unwrap();
		(first, all.next_back().unwrap())
	};
	assert!(columns(Anchor::Start).0 >= 50);
	assert!(columns(Anchor::End).1 <= 50);
	let (a, b) = columns(Anchor::Middle);
	assert!(a < 50 && b > 50);
	assert!((50 - a).abs_diff(b - 50) <= 1, "{a} {b}");
}

#[test]
fn a_glyph_is_defined_once_and_a_label_is_escaped() {
	let s = svg(&page(vec![
		Item::Text(text("a<b & \"a\" > 'a'")),
		Item::Text(text("aa")),
	]))
	.unwrap();
	assert!(s.contains("aria-label=\"a&lt;b &amp; &quot;a&quot; &gt; 'a'\""));
	assert_eq!(s.matches("href=\"#g0\"").count(), 5);
	assert_eq!(s.matches("id=\"g0\"").count(), 1);
	assert!(!s.contains("font-family"));
}

#[test]
fn a_tiny_size_keeps_its_glyph_scale() {
	let mut t = text("a");
	t.size = 1e-9;
	let s = svg(&page(vec![Item::Text(t)])).unwrap();
	let scale = s.split("scale(").nth(1).unwrap().split(' ').next().unwrap();
	let scale: f64 = scale.parse().unwrap();
	assert!((scale * 2048.0 / 1e-9 - 1.0).abs() < 1e-8, "{scale}");
}

#[test]
fn a_character_without_a_glyph_is_named() {
	for (bad, shown) in [("a漢", "漢"), ("a\nb", "\\n"), ("\0", "\\0")] {
		let p = page(vec![Item::Rect(rect()), Item::Text(text(bad))]);
		for e in [svg(&p).unwrap_err(), png(&p, 1).unwrap_err()] {
			assert_eq!(e.path, "items[1].text");
			assert!(e.message.contains(shown), "{e}");
		}
	}
}

#[test]
fn a_bad_number_names_its_field() {
	for v in [f64::NAN, f64::INFINITY, -1.0, MAX_COORDINATE * 1.01] {
		let mut r = rect();
		r.width = v;
		assert_eq!(path(svg(&page(vec![Item::Rect(r)]))), "items[0].width");
		let mut t = text("a");
		t.size = v;
		assert_eq!(path(png(&page(vec![Item::Text(t)]), 1)), "items[0].size");
	}
	let stroke = Stroke {
		color: INK,
		width: -1.0,
	};
	let line = Line {
		x1: 0.0,
		y1: 0.0,
		x2: 1.0,
		y2: 1.0,
		stroke,
	};
	assert_eq!(
		path(svg(&page(vec![Item::Line(line)]))),
		"items[0].stroke_width"
	);
}

#[test]
fn each_limit_holds_at_its_edge() {
	let mut p = page(vec![]);
	p.width = MAX_SIDE;
	assert!(svg(&p).is_ok());
	p.width = MAX_SIDE + 1.0;
	assert_eq!(path(svg(&p)), "width");
	p.width = MIN_SIDE;
	assert!(svg(&p).unwrap().contains("width=\"1\""));
	for low in [0.99999, 0.00001, 0.0, -1.0, f64::NAN] {
		p.width = low;
		assert_eq!(path(svg(&p)), "width");
		assert_eq!(path(png(&p, 1)), "width");
	}

	let mut p = page(vec![Item::Rect(rect()); MAX_ITEMS]);
	assert!(p.check().is_ok());
	p.items.push(Item::Rect(rect()));
	assert_eq!(path(p.check()), "items");

	let half = text(&"a".repeat(MAX_TEXT_BYTES / 2));
	let mut p = page(vec![Item::Text(half.clone()), Item::Text(half)]);
	assert!(p.check().is_ok());
	p.items.push(Item::Text(text("a")));
	assert_eq!(path(p.check()), "items[2].text");

	// 8192 x 4096 is the limit exactly
	let mut p = page(vec![]);
	(p.width, p.height) = (8192.0, 4096.0);
	assert!(png(&p, 1).is_ok());
	p.height = 4097.0;
	assert_eq!(path(png(&p, 1)), "scale");
	assert_eq!(path(png(&p, u32::MAX)), "scale");
}

#[test]
fn the_output_limit_stops_a_large_svg() {
	// each glyph takes more than 64 bytes, so a full text budget is past 64 MiB
	let p = page(vec![Item::Text(text(&"a".repeat(MAX_TEXT_BYTES)))]);
	let e = svg(&p).unwrap_err();
	assert!(e.message.contains("the SVG is larger"), "{e}");
}

#[test]
fn a_scale_is_a_positive_whole_number_and_x() {
	assert_eq!(parse_scale("2x"), Ok(2));
	assert_eq!(parse_scale("4294967295x"), Ok(u32::MAX));
	for bad in [
		"",
		"x",
		"2",
		"0x",
		"02x",
		"+2x",
		"-1x",
		"1.5x",
		"2X",
		" 2x",
		"4294967296x",
	] {
		assert_eq!(path(parse_scale(bad)), "scale", "{bad:?}");
	}
}

#[test]
fn names_round_trip() {
	for face in Face::ALL {
		assert_eq!(Face::parse(face.name()), Some(face));
	}
	assert_eq!(Face::parse("Sans"), None);
	assert_eq!(Color::parse("#3b9eff"), Some(BLUE));
	assert_eq!(BLUE.to_string(), "#3b9eff");
	for bad in ["3b9eff", "#3b9ef", "#3b9eff0", "#3b9eg0", "#ééé", "blue"] {
		assert_eq!(Color::parse(bad), None, "{bad}");
	}
}

/// ADR 0508, Control 6: marks that leave their bounds stay in the plot, and
/// the next item does not.
#[test]
fn a_clip_holds_the_marks_and_nothing_else() {
	let white = Color([255; 3]);
	let chart = |kind: Kind, drawn: bool| {
		let numbers = |v: [f64; 2]| Values::Numbers(v.map(|v| drawn.then_some(v)).to_vec());
		let axis = Axis {
			bounds: Some((0.0, 1.0)),
			..Axis::default()
		};
		let mark = Mark {
			kind,
			x: "x".into(),
			y: "y".into(),
			series: None,
			value: None,
			size: None,
			error: None,
			from: None,
			every: None,
			totals: Vec::new(),
			lower: None,
			middle: None,
			body: None,
			names: None,
			trend: false,
			columns: Vec::new(),
			maximum: None,
		};
		Item::Chart(Box::new(Chart {
			x: 0.0,
			y: 0.0,
			width: 200.0,
			height: 150.0,
			data: vec![
				Column {
					name: "x".into(),
					values: numbers([-0.001, 1.001]),
				},
				Column {
					name: "y".into(),
					values: numbers([-0.001, 1.001]),
				},
			],
			figure: vec![
				Part::XAxis(axis.clone()),
				Part::YAxis(axis),
				Part::Mark(mark),
			],
		}))
	};
	let page = |items| Page {
		fonts: vec![],
		width: 200.0,
		height: 150.0,
		background: white,
		items,
	};
	for kind in [
		Kind::Line {
			stroke_width: 8.0,
			point_size: None,
		},
		Kind::Scatter { point_size: 8.0 },
	] {
		let with = pixels(&page(vec![chart(kind, true)]), 2);
		let without = pixels(&page(vec![chart(kind, false)]), 2);
		let mut changed: Vec<(u32, u32)> = Vec::new();
		for y in 0..with.1 {
			for x in 0..with.0 {
				if at(&with, x, y) != at(&without, x, y) {
					changed.push((x, y));
				}
			}
		}
		assert!(changed.len() > 500, "{kind:?}");
		// the plot of this chart, read from the clip of its SVG
		let text = svg(&page(vec![chart(kind, true)])).unwrap();
		let clip = text.split("<clipPath id=\"c0\"><rect ").nth(1).unwrap();
		let side = |name: &str| -> u32 {
			let value = clip.split(&format!("{name}=\"")).nth(1).unwrap();
			value.split('"').next().unwrap().parse().unwrap()
		};
		let (l, t) = (side("x") * 2, side("y") * 2);
		let (r, b) = (l + side("width") * 2, t + side("height") * 2);
		for (x, y) in changed {
			assert!((l..r).contains(&x) && (t..b).contains(&y), "{x} {y}");
		}
	}
	let over = Rect {
		x: 0.0,
		y: 0.0,
		width: 5.0,
		height: 5.0,
		radius: 0.0,
		fill: Some(BLUE),
		stroke: None,
	};
	let both = page(vec![
		chart(
			Kind::Line {
				stroke_width: 1.0,
				point_size: None,
			},
			true,
		),
		Item::Rect(over),
	]);
	assert_eq!(at(&pixels(&both, 1), 2, 2), BLUE.0);
	let text = svg(&both).unwrap();
	let after = text.rsplit("</g>").next().unwrap();
	assert!(after.contains("<rect x=\"0\" y=\"0\" width=\"5\""));
}
