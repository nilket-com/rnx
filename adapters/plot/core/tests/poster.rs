//! ADR 0508, Controls 1, 7 and 9, for the core.
use rnx_plot_core::*;

const WHITE: Color = Color([255; 3]);
const BLACK: Color = Color([0; 3]);
const RED: Color = Color([200, 0, 0]);
const BLUE: Color = Color([0, 0, 200]);
const SANS: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");

fn page(fonts: Vec<Font>, items: Vec<Item>) -> Page {
	Page {
		width: 100.0,
		height: 50.0,
		background: WHITE,
		fonts,
		items,
	}
}
fn text(s: &str, font: Face) -> Text {
	Text {
		x: 50.0,
		y: 30.0,
		text: s.into(),
		font,
		size: 10.0,
		fill: BLACK,
		anchor: Anchor::Start,
		track: 0.0,
	}
}
fn own(bytes: &[u8]) -> Font {
	Font {
		name: "mine".into(),
		bytes: bytes.into(),
		weight: None,
	}
}
fn dot(fill: Color) -> Item {
	Item::Circle(Circle {
		x: 20.0,
		y: 20.0,
		radius: 10.0,
		fill: Some(fill),
		stroke: None,
	})
}
fn square(closed: bool, fill: Option<Color>, stroke: Option<Stroke>) -> Item {
	Item::Path(Path {
		points: vec![(60.0, 10.0), (80.0, 10.0), (80.0, 30.0), (60.0, 30.0)],
		closed,
		fill,
		stroke,
	})
}
fn band(from: (f64, f64), to: (f64, f64)) -> Gradient {
	Gradient {
		x: 0.0,
		y: 0.0,
		width: 100.0,
		height: 50.0,
		radius: 0.0,
		from,
		to,
		colors: [BLACK, WHITE],
	}
}
struct Image(u32, Vec<u8>);
impl Image {
	fn new(page: &Page) -> Self {
		let bytes = png(page, 1).unwrap();
		let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
			.read_info()
			.unwrap();
		let mut data = vec![0; reader.output_buffer_size().unwrap()];
		let info = reader.next_frame(&mut data).unwrap();
		assert!(data.chunks(4).all(|p| p[3] == 255), "every pixel is opaque");
		Self(info.width, data)
	}
	fn at(&self, x: u32, y: u32) -> [u8; 3] {
		let i = ((y * self.0 + x) * 4) as usize;
		[self.1[i], self.1[i + 1], self.1[i + 2]]
	}
}
fn error(page: &Page) -> String {
	let a = svg(page).expect_err("an error");
	assert_eq!(png(page, 1).expect_err("an error"), a);
	a.path
}

#[test]
fn circles_and_paths_are_where_they_should_be() {
	let line = Stroke {
		color: BLUE,
		width: 2.0,
	};
	let p = page(vec![], vec![dot(RED), square(true, Some(RED), Some(line))]);
	let image = Image::new(&p);
	assert_eq!(image.at(20, 20), RED.0);
	assert_eq!(image.at(12, 12), WHITE.0);
	assert_eq!(image.at(70, 20), RED.0);
	// the left side is there only if the path is closed
	assert_eq!(image.at(60, 20), BLUE.0);
	let open = page(vec![], vec![square(false, None, Some(line))]);
	let image = Image::new(&open);
	assert_eq!(image.at(60, 20), WHITE.0);
	assert_eq!(image.at(80, 20), BLUE.0);
	let doc = svg(&p).unwrap();
	assert!(doc.contains("<circle cx=\"20\" cy=\"20\" r=\"10\" fill=\"#c80000\"/>"));
	assert!(doc.contains("<polygon points=\"60,10 80,10 80,30 60,30\" fill=\"#c80000\""));
	assert!(svg(&open).unwrap().contains("<polyline points=\"60,10 "));
}

#[test]
fn an_opacity_mixes_with_what_is_below() {
	let half = |item| Item::Faded(0.5, Box::new(item));
	let image = Image::new(&page(
		vec![],
		vec![half(dot(BLACK)), square(true, Some(RED), None)],
	));
	let [r, g, b] = image.at(20, 20);
	assert!(r == g && g == b && r.abs_diff(128) <= 1, "{r}");
	// the next item is not faded
	assert_eq!(image.at(70, 20), RED.0);
	let clear = Item::Faded(0.0, Box::new(dot(BLACK)));
	assert_eq!(Image::new(&page(vec![], vec![clear])).at(20, 20), WHITE.0);
	// a text and a stroke have it too
	let line = Stroke {
		color: BLUE,
		width: 2.0,
	};
	let items = vec![
		half(Item::Text(text("a", Face::Sans))),
		half(square(true, Some(RED), Some(line))),
		dot(RED),
	];
	let doc = svg(&page(vec![], items)).unwrap();
	assert_eq!(doc.matches("fill-opacity=\"0.5\"").count(), 2);
	assert_eq!(doc.matches("stroke-opacity=\"0.5\"").count(), 1);
	for bad in [-0.1, 1.1, f64::NAN] {
		let item = Item::Faded(bad, Box::new(dot(RED)));
		assert_eq!(error(&page(vec![], vec![item])), "items[0].opacity");
	}
	let twice = half(half(dot(RED)));
	assert_eq!(error(&page(vec![], vec![twice])), "items[0].opacity");
}

#[test]
fn a_gradient_goes_from_one_color_to_the_other() {
	let across = band((0.0, 0.0), (1.0, 0.0));
	let image = Image::new(&page(vec![], vec![Item::Gradient(across)]));
	for (x, want) in [(0u32, 1u8), (25, 65), (50, 129), (99, 254)] {
		let [r, ..] = image.at(x, 25);
		assert!(r.abs_diff(want) <= 2, "{r} at {x}, not {want}");
	}
	// in units of the box, so its middle has the middle color
	let slanted = band((0.0, 0.0), (1.0, 1.0));
	let image = Image::new(&page(vec![], vec![Item::Gradient(slanted)]));
	assert!(image.at(50, 25)[0].abs_diff(129) <= 2);
	assert!(image.at(99, 0)[0].abs_diff(127) <= 3);
	let same = band((0.5, 0.0), (0.5, 0.0));
	assert_eq!(
		error(&page(vec![], vec![Item::Gradient(same)])),
		"items[0].to"
	);
	// one point in the numbers of both files
	let close = band((0.0, 0.0), (0.0, f64::from_bits(1)));
	assert_eq!(
		error(&page(vec![], vec![Item::Gradient(close)])),
		"items[0].to"
	);
	let outside = band((-0.1, 0.0), (1.0, 0.0));
	let p = page(vec![], vec![Item::Gradient(outside)]);
	assert_eq!(error(&p), "items[0].from");
}

fn lefts(page: &Page) -> Vec<f64> {
	let doc = svg(page).unwrap();
	let places = doc.split("translate(").skip(1);
	places
		.map(|p| p.split(' ').next().unwrap().parse().unwrap())
		.collect()
}
#[test]
fn letters_are_tracked_between_and_not_after() {
	let one = |anchor, track| {
		let text = Text {
			anchor,
			track,
			..text("abc", Face::Sans)
		};
		lefts(&page(vec![], vec![Item::Text(text)]))
	};
	let plain = one(Anchor::Start, 0.0);
	let start = one(Anchor::Start, 2.0);
	let end = one(Anchor::End, 2.0);
	let plain_end = one(Anchor::End, 0.0);
	for i in 0..3 {
		assert!((start[i] - plain[i] - 2.0 * i as f64).abs() < 2e-4);
		// the last letter ends where it did
		assert!((plain_end[i] - end[i] - 2.0 * (2 - i) as f64).abs() < 2e-4);
	}
}

#[test]
fn a_font_of_the_page_draws_like_a_bundled_one() {
	let with = |font, fonts| page(fonts, vec![Item::Text(text("Ag é 1", font))]);
	let bundled = with(Face::Sans, vec![]);
	let mine = with(Face::Own(0), vec![own(SANS)]);
	assert_eq!(svg(&bundled), svg(&mine));
	assert_eq!(png(&bundled, 2), png(&mine, 2));
	assert_eq!(
		own(SANS).text_width("Ag é 1", 10.0),
		text_width("Ag é 1", Face::Sans, 10.0)
	);
	let missing = page(vec![own(SANS)], vec![Item::Text(text("漢", Face::Own(0)))]);
	let e = svg(&missing).unwrap_err();
	assert_eq!(e.path, "items[0].text");
	assert!(e.message.contains("\"mine\""), "{e}");
}

#[test]
fn a_bad_font_names_its_field() {
	let fails = |fonts| error(&page(fonts, vec![]));
	let named = |name: &str| Font {
		name: name.into(),
		..own(SANS)
	};
	assert_eq!(fails(vec![named("")]), "fonts[0].name");
	assert_eq!(fails(vec![named(&"n".repeat(65))]), "fonts[0].name");
	assert_eq!(fails(vec![named("mono")]), "fonts[0].name");
	assert_eq!(fails(vec![named("a"), named("a")]), "fonts[1].name");
	assert_eq!(fails(vec![own(b"no font")]), "fonts[0].bytes");
	let many = (0..=MAX_FONTS).map(|i| Font {
		name: i.to_string(),
		..own(b"")
	});
	assert_eq!(fails(many.collect()), "fonts");
	let large = vec![own(&vec![0; MAX_FONT_BYTES + 1])];
	assert_eq!(fails(large), "fonts[0].bytes");
	for weight in [0.0, 1001.0, f64::NAN, 700.0] {
		let font = Font {
			weight: Some(weight),
			..own(SANS)
		};
		assert_eq!(fails(vec![font]), "fonts[0].weight", "{weight}");
	}
	let absent = page(vec![], vec![Item::Text(text("a", Face::Own(0)))]);
	assert_eq!(error(&absent), "items[0].font");
}

#[test]
fn a_damaged_font_never_crashes() {
	let items = vec![Item::Text(text("Agé1&Ǻ", Face::Own(0)))];
	let mut p = page(vec![own(SANS)], items);
	let (mut drawn, mut refused) = (0, 0);
	let mut draw = |p: &Page| match svg(p) {
		Ok(_) => drawn += 1,
		Err(_) => refused += 1,
	};
	for cut in 0..200 {
		p.fonts[0].bytes = SANS[..SANS.len() * cut / 200].to_vec();
		draw(&p);
	}
	let mut state = 9u64;
	let mut next = |n: usize| {
		state = state
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1);
		((state >> 33) as usize) % n
	};
	for round in 0..400 {
		p.fonts[0].bytes = SANS.to_vec();
		for _ in 0..1 + round % 50 {
			// half of the changes are in the directory and the first tables
			let end = if round % 2 == 0 { 4_096 } else { SANS.len() };
			p.fonts[0].bytes[next(end)] = next(256) as u8;
		}
		draw(&p);
	}
	assert!(drawn > 0 && refused > 0, "{drawn} drawn, {refused} refused");
}
