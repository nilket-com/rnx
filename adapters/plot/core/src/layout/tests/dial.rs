//! ADR 0518 P, for the core.
use super::*;

fn dial(inside: Option<u32>, percent: bool, rings: &[(&str, f64, f64)]) -> Chart {
	let data = vec![
		strs("x", &rings.iter().map(|p| p.0).collect::<Vec<_>>()),
		nums("y", &rings.iter().map(|p| p.1).collect::<Vec<_>>()),
		nums("m", &rings.iter().map(|p| p.2).collect::<Vec<_>>()),
	];
	let mut c = chart(Kind::Dial { inside, percent }, None, data);
	set(&mut c, |mark| mark.maximum = Some("m".into()));
	c.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	c
}
fn set(c: &mut Chart, change: impl Fn(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	change(mark);
}
fn rings(c: &Chart) -> Vec<(Color, Vec<(f64, f64)>)> {
	let of = |s: &Shape| match s {
		Shape::Polygon(p, color) => Some((*color, p.clone())),
		_ => None,
	};
	whole(c).unwrap().iter().filter_map(of).collect()
}

#[test]
fn a_ring_fills_from_the_left() {
	// the chart is 400 by 300, so the radius is 200 around (200, 240)
	let got = rings(&dial(
		None,
		false,
		&[("a", 1.0, 2.0), ("b", 3.0, 3.0), ("c", 0.0, 9.0)],
	));
	// the last ring has a track only
	assert_eq!(got.len(), 5);
	let thick = 190.0 / 3.0;
	for (at, outer, end) in [
		(0, 200.0, (400.0, 240.0)),
		(1, 200.0, (200.0, 40.0)),
		(2, 195.0 - thick, (395.0 - thick, 240.0)),
		(3, 195.0 - thick, (395.0 - thick, 240.0)),
		(4, thick, (200.0 + thick, 240.0)),
	] {
		let points = &got[at].1;
		let half = points.len() / 2;
		let away = |p: (f64, f64)| (p.0 - 200.0).hypot(p.1 - 240.0);
		near(points[0].0, 200.0 - outer);
		near(points[0].1, 240.0);
		near(points[half - 1].0, end.0);
		near(points[half - 1].1, end.1);
		assert!(
			points[..half]
				.iter()
				.all(|p| (away(*p) - outer).abs() < 1e-9)
		);
		assert!(
			points[half..]
				.iter()
				.all(|p| (away(*p) - (outer - thick)).abs() < 1e-9)
		);
		assert!(points.iter().all(|p| p.1 < 240.0 + 1e-9));
	}
	assert_eq!([got[1].0, got[3].0], [ON_LIGHT[0], ON_LIGHT[1]]);
	assert!(got[0].0 == got[2].0 && got[0].0 == got[4].0);
	// the order of the series is that from the outside
	let mut c = dial(None, false, &[("b", 1.0, 1.0), ("a", 1.0, 2.0)]);
	c.figure
		.push(Part::SeriesOrder(vec!["a".into(), "b".into()]));
	let got = rings(&c);
	let points = &got[1].1;
	near(points[points.len() / 2 - 1].0, 200.0);
	assert!(rings(&dial(None, false, &[])).is_empty());
	// eight rings have room in the smallest chart
	let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
	let mut c = dial(Some(3), false, &names.map(|n| (n, 1.0, 1.0)));
	(c.width, c.height) = (MIN_PLOT, MIN_PLOT);
	assert_eq!(rings(&c).len(), 16);
	assert!(texts(&whole(&c).unwrap()).is_empty());
}

#[test]
fn a_number_stands_below_its_ring() {
	let list = [("a", 1.0, 3.0), ("b", 1200.0, 1200.0)];
	let shapes = whole(&dial(Some(3), true, &list)).unwrap();
	assert_eq!(texts(&shapes), ["33.3%", "100%"]);
	let got: Vec<_> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Text(t) => Some(t.x),
			_ => None,
		})
		.collect();
	near(got[0], 97.5 / 2.0);
	near(got[1], 102.5 + 97.5 / 2.0);
	let mut c = dial(Some(3), false, &list);
	assert_eq!(texts(&whole(&c).unwrap()), ["1", "1200"]);
	// no text leaves the chart, whatever its width is
	for width in 60..200 {
		c.width = f64::from(width);
		for shape in &whole(&c).unwrap() {
			if let Shape::Text(t) = shape {
				let wide = Fonts::new(&[]).unwrap().width(&t.text, t.font, t.size);
				assert!(t.x - wide.unwrap() / 2.0 > -0.01, "{width}: {t:?}");
			}
		}
	}
	c.width = 400.0;
	// no room below, though the rings are wide enough
	c.height = 60.0;
	assert!(texts(&whole(&c).unwrap()).is_empty());
}

#[test]
fn a_dial_refuses_what_is_no_part() {
	let part = |list: &[(&str, f64, f64)]| path(&dial(None, false, list));
	assert_eq!(
		part(&[("a", 2.0, 3.0), ("b", 4.0, 3.0)]),
		"items[0].data.y[1]"
	);
	assert_eq!(part(&[("a", -1.0, 3.0)]), "items[0].data.y[0]");
	assert_eq!(part(&[("a", 0.0, 0.0)]), "items[0].data.m[0]");
	assert_eq!(
		part(&[("a", 1.0, 3.0), ("a", 1.0, 3.0)]),
		"items[0].data.x[1]"
	);
	let base = || dial(None, false, &[("a", 1.0, 2.0)]);
	let mut c = base();
	c.data[2].values = Values::Missing(1);
	assert_eq!(path(&c), "items[0].data.m[0]");
	let maximum = "items[0].figure[0].maximum";
	let mut c = base();
	set(&mut c, |mark| mark.maximum = None);
	assert_eq!(path(&c), maximum);
	set(&mut c, |mark| mark.maximum = Some("x".into()));
	assert_eq!(path(&c), maximum);
	set(&mut c, |mark| {
		mark.kind = Kind::Pie {
			inside: None,
			percent: false,
		};
		mark.maximum = Some("m".into());
	});
	assert_eq!(path(&c), maximum);
	let mut c = base();
	c.figure.push(Part::YAxis(Axis::default()));
	assert_eq!(path(&c), "items[0].figure[2]");
}
