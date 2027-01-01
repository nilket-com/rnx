//! ADR 0518 N, for the core.
use super::*;

fn funnel(inside: Option<u32>, percent: bool, stages: &[(&str, f64)]) -> Chart {
	let data = vec![
		strs("x", &stages.iter().map(|p| p.0).collect::<Vec<_>>()),
		nums("y", &stages.iter().map(|p| p.1).collect::<Vec<_>>()),
	];
	let mut c = chart(Kind::Funnel { inside, percent }, None, data);
	c.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	c
}
fn stages(shapes: &[Shape]) -> Vec<(Color, Vec<(f64, f64)>)> {
	let of = |s: &Shape| match s {
		Shape::Polygon(p, color) => Some((*color, p.clone())),
		_ => None,
	};
	shapes.iter().filter_map(of).collect()
}

#[test]
fn a_stage_ends_where_the_next_one_starts() {
	// the chart is 400 by 300, and a stage without a number is not drawn
	let c = funnel(None, false, &[("a", 8.0), ("b", 4.0), ("c", 0.0)]);
	let shapes = whole(&c).unwrap();
	let got = stages(&shapes);
	let want = [
		[(40.0, 0.0), (360.0, 0.0), (280.0, 100.0), (120.0, 100.0)],
		[
			(120.0, 100.0),
			(280.0, 100.0),
			(200.0, 200.0),
			(200.0, 200.0),
		],
	];
	assert_eq!(got.len(), 2);
	for ((color, points), (want, own)) in got.iter().zip(want.iter().zip(ON_LIGHT)) {
		assert_eq!(*color, own);
		for (a, b) in points.iter().zip(want) {
			near(a.0, b.0);
			near(a.1, b.1);
		}
	}
	let ends: Vec<_> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Line(l) => Some([l.x1, l.y1, l.x2, l.y2]),
			_ => None,
		})
		.collect();
	assert_eq!(ends, [[120.0, 100.0, 280.0, 100.0]]);
	// the last one keeps its width
	let got = stages(&whole(&funnel(None, false, &[("a", 3.0)])).unwrap());
	assert_eq!(got[0].1[2], (360.0, 300.0));
	assert!(stages(&whole(&funnel(None, false, &[])).unwrap()).is_empty());
	// the order of the series is that of the stages
	let mut c = funnel(None, false, &[("b", 1.0), ("a", 2.0)]);
	assert_eq!(path(&c), "items[0].data.y[1]");
	c.figure
		.push(Part::SeriesOrder(vec!["a".into(), "b".into()]));
	near(stages(&whole(&c).unwrap())[1].1[0].0, 120.0);
}

#[test]
fn a_text_stands_in_or_beside_its_stage() {
	let list = [("a", 1000.0), ("b", 500.0), ("c", 10.0), ("d", 0.0)];
	let shapes = whole(&funnel(Some(3), true, &list)).unwrap();
	assert_eq!(texts(&shapes), ["100%", "50%", "1%", "0%"]);
	let got: Vec<_> = shapes
		.iter()
		.filter_map(|s| match s {
			Shape::Text(t) => Some((t.x, t.y - MIDDLE * TICK, t.anchor)),
			_ => None,
		})
		.collect();
	near(got[0].0, 200.0);
	near(got[0].1, 37.5);
	assert_eq!((got[0].2, got[2].2), (Anchor::Middle, Anchor::Start));
	// 3.2 units wide at its top and nothing at its bottom
	let edge = 3.2 * (0.5 + (0.73 * TICK + 4.0) / 75.0 / 2.0);
	near(got[2].0, 200.0 + edge / 2.0 + 4.0);
	near(got[3].0, 204.0);
	let shapes = whole(&funnel(Some(2), false, &list)).unwrap();
	assert_eq!(texts(&shapes), ["1000", "500", "10", "0"]);
	// too low for a text, or no room beside it
	let mut c = funnel(Some(2), false, &list);
	c.height = 40.0;
	assert!(texts(&whole(&c).unwrap()).is_empty());
	c.height = 300.0;
	c.width = 24.0;
	assert_eq!(texts(&whole(&c).unwrap()), ["0"]);
}

#[test]
fn a_funnel_refuses_what_is_no_stage() {
	let part = |list: &[(&str, f64)]| path(&funnel(None, false, list));
	assert_eq!(part(&[("a", 0.0), ("b", 0.0)]), "items[0].data.y[0]");
	assert_eq!(part(&[("a", 2.0), ("b", -1.0)]), "items[0].data.y[1]");
	assert_eq!(part(&[("a", 2.0), ("a", 1.0)]), "items[0].data.x[1]");
	assert_eq!(
		path(&funnel(None, true, &[("a", 2.0)])),
		"items[0].figure[0].percent"
	);
	let mut c = funnel(None, false, &[("a", 2.0)]);
	c.figure.push(Part::YAxis(Axis::default()));
	assert_eq!(
		error(&c),
		(
			"items[0].figure[2]".into(),
			"a funnel has no axes, rules, shapes or panel".into()
		)
	);
	let c = funnel(None, false, &[("a", 1e308), ("b", 5e-324)]);
	assert_eq!(stages(&whole(&c).unwrap()).len(), 1);
}
