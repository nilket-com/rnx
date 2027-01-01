//! Shapes of a script at positions of the axes.
use super::*;
use crate::{Each, Form, Place, Shapes};

const RED: Color = Color([255, 0, 0]);
const BLUE: Color = Color([0, 0, 255]);
const PATH: Form = Form::Path {
	width: 1.5,
	dashed: false,
	arrow: false,
};
const POINTS: Form = Form::Points {
	shape: 0,
	size: 1.0,
};
const AREA: Form = Form::Polygon {
	filled: true,
	edge: None,
};

fn at(list: &[f64]) -> Vec<Option<Place>> {
	let place = |v: &f64| (!v.is_nan()).then_some(Place::Number(*v));
	list.iter().map(place).collect()
}
fn shapes(form: Form, x: Vec<Option<Place>>, y: Vec<Option<Place>>) -> Shapes {
	Shapes {
		form,
		x,
		y,
		color: Some(Each::All(RED)),
		opacity: 1.0,
	}
}
fn text(texts: &[&str]) -> Form {
	Form::Text {
		texts: texts.iter().map(|t| t.to_string()).collect(),
		size: 11.0,
		bold: false,
		anchor: Anchor::Middle,
		shift: (0.0, 0.0),
		arrow: false,
	}
}
fn axis(low: f64, high: f64) -> Axis {
	Axis {
		bounds: Some((low, high)),
		..Axis::default()
	}
}
/// A figure without marks, with both axes from 0 to 10.
fn ten(list: Vec<Shapes>) -> Chart {
	let mut c = chart(LINE, None, Vec::new());
	c.figure = vec![Part::XAxis(axis(0.0, 10.0)), Part::YAxis(axis(0.0, 10.0))];
	c.figure.extend(list.into_iter().map(Part::Shapes));
	c
}
fn range(c: &Chart) -> [Option<(f64, f64)>; 2] {
	let at = Paths { item: 0, chart: c };
	let plan = plan(&at, &parts(&at).unwrap(), &mut Budget::new(0, 0)).unwrap();
	[&plan.x, &plan.y].map(|along| along.domain().map(|d| (d.low, d.high)))
}
fn red_paths(out: &[Shape]) -> Vec<&Vec<Option<(f64, f64)>>> {
	let mut red = Vec::new();
	for shape in out {
		if let Shape::Path(points, Stroke { color: RED, .. }) = shape {
			red.push(points);
		}
	}
	red
}
fn near(a: (f64, f64), b: (f64, f64)) -> bool {
	(a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

#[test]
fn a_shape_lies_at_numbers_of_the_axes_without_a_mark() {
	let gap = f64::NAN;
	let line = shapes(
		PATH,
		at(&[0.0, 5.0, gap, 10.0, 10.0]),
		at(&[0.0, 10.0, 3.0, 0.0, 5.0]),
	);
	let out = marks(&ten(vec![line]), SQUARE).unwrap();
	let paths = red_paths(&out);
	// a gap makes another piece, and y grows upward
	assert_eq!(paths.len(), 1);
	assert_eq!(
		*paths[0],
		[
			Some((0.0, 440.0)),
			Some((220.0, 0.0)),
			None,
			Some((440.0, 440.0)),
			Some((440.0, 220.0))
		]
	);
	assert!(whole(&ten(vec![shapes(POINTS, at(&[1.0]), at(&[1.0]))])).is_ok());
}

#[test]
fn shapes_are_under_and_over_the_marks_as_in_the_figure() {
	let mut c = chart(
		LINE,
		None,
		vec![nums("x", &[1.0, 2.0]), nums("y", &[1.0, 2.0])],
	);
	let dot = |color| {
		let mut dot = shapes(POINTS, at(&[1.5]), at(&[1.5]));
		dot.color = Some(Each::All(color));
		Part::Shapes(dot)
	};
	c.figure.insert(0, dot(RED));
	c.figure.push(dot(BLUE));
	let order: Vec<&str> = marks(&c, SQUARE)
		.unwrap()
		.iter()
		.map(|s| match s {
			Shape::Circle(.., RED) => "under",
			Shape::Circle(.., BLUE) => "over",
			Shape::Path(..) => "line",
			other => panic!("{other:?}"),
		})
		.collect();
	assert_eq!(order, ["under", "line", "over"]);
}

#[test]
fn positions_widen_a_range_and_parts_of_the_plot_do_not() {
	let mut c = chart(
		LINE,
		None,
		vec![nums("x", &[1.0, 2.0]), nums("y", &[1.0, 2.0])],
	);
	let before = range(&c);
	let part = |part| Some(Place::Part(part));
	c.figure.push(Part::Shapes(shapes(
		AREA,
		at(&[1.2, 1.8, 1.5]),
		vec![part(0.0), part(1.0), part(1.0)],
	)));
	assert_eq!(range(&c), before);
	c.figure
		.push(Part::Shapes(shapes(POINTS, at(&[1.5]), at(&[9.0]))));
	let after = range(&c);
	assert_eq!(after[0], before[0]);
	let ((low, high), (lowest, _)) = (after[1].unwrap(), before[1].unwrap());
	assert!(low == lowest && high > 9.0 && high < 10.0, "{after:?}");
	// bounds of a script stay
	c.figure.push(Part::YAxis(axis(0.0, 3.0)));
	assert_eq!(range(&c)[1], Some((0.0, 3.0)));
}

#[test]
fn names_come_from_marks_or_else_from_shapes() {
	let name = |name: &str, shift| Some(Place::Name(name.into(), shift));
	let bars = vec![strs("x", &["Mon", "Tue"]), nums("y", &[1.0, 2.0])];
	let mut c = chart(BAR, None, bars);
	c.figure.push(Part::Shapes(shapes(
		PATH,
		vec![name("Mon", -0.5), name("Tue", 0.5)],
		at(&[0.0, 0.0]),
	)));
	let out = marks(&c, SQUARE).unwrap();
	assert_eq!(
		*red_paths(&out)[0],
		[Some((0.0, 440.0)), Some((440.0, 440.0))]
	);
	c.figure.push(Part::Shapes(shapes(
		POINTS,
		vec![name("Wed", 0.0)],
		at(&[0.0]),
	)));
	let e = error(&c);
	assert_eq!(
		e,
		(
			"items[0].figure[2].x[0]".into(),
			"\"Wed\" is no name of this axis".into()
		)
	);

	// names of shapes alone, downward on a y axis
	let mut c = chart(LINE, None, Vec::new());
	c.figure = vec![
		Part::XAxis(axis(0.0, 10.0)),
		Part::Shapes(shapes(
			PATH,
			at(&[0.0, 10.0]),
			vec![name("a", 0.0), name("b", 0.5)],
		)),
	];
	let out = marks(&c, SQUARE).unwrap();
	assert_eq!(
		*red_paths(&out)[0],
		[Some((0.0, 110.0)), Some((440.0, 440.0))]
	);
	assert!(whole(&c).is_ok());
}

#[test]
fn an_arrow_ends_at_its_position() {
	let arrow = |to: f64| {
		let form = Form::Path {
			width: 1.0,
			dashed: false,
			arrow: true,
		};
		marks(
			&ten(vec![shapes(form, at(&[0.0, to]), at(&[5.0, 5.0]))]),
			SQUARE,
		)
		.unwrap()
	};
	let out = arrow(5.0);
	// the line ends where the head of 8 units begins
	assert_eq!(
		*red_paths(&out)[0],
		[Some((0.0, 220.0)), Some((212.0, 220.0))]
	);
	let Shape::Polygon(head, RED) = &out[1] else {
		panic!("{out:?}")
	};
	assert!(near(head[0], (220.0, 220.0)));
	assert!(
		near(head[1], (212.0, 223.2)) && near(head[2], (212.0, 216.8)),
		"{head:?}"
	);
	// a shorter line is a smaller head, and one without length has none
	let out = arrow(0.1);
	let Some(Shape::Polygon(head, RED)) = out.last() else {
		panic!("{out:?}")
	};
	assert!(near(head[0], (4.4, 220.0)) && head[1].0.abs() < 1e-9);
	assert!(!arrow(0.0).iter().any(|s| matches!(s, Shape::Polygon(..))));
}

#[test]
fn dashes_go_on_around_a_corner() {
	let form = Form::Path {
		width: 1.0,
		dashed: true,
		arrow: false,
	};
	let mut c = ten(vec![shapes(
		form,
		at(&[0.0, 8.0, 8.0]),
		at(&[10.0, 10.0, 0.0]),
	)]);
	c.figure[0] = Part::XAxis(axis(0.0, 440.0));
	let out = marks(&c, SQUARE).unwrap();
	let line = red_paths(&out)[0];
	// 6 on, 4 off: the first gap has 2 units before the corner and 2 after it
	assert_eq!(line[..3], [Some((0.0, 0.0)), Some((6.0, 0.0)), None]);
	assert_eq!(line[3..6], [Some((8.0, 2.0)), Some((8.0, 8.0)), None]);
	assert_eq!(line[6], Some((8.0, 12.0)));
}

#[test]
fn a_text_stands_whole_where_its_position_is_in_the_plot() {
	let words = shapes(
		text(&["in", "far", ""]),
		at(&[0.0, 11.0, 5.0]),
		at(&[5.0, 5.0, 5.0]),
	);
	let out = marks(&ten(vec![words]), SQUARE).unwrap_err();
	// the chart of these tests begins where its plot does
	assert_eq!(out.message, "does not fit in the chart");
	let words = shapes(
		text(&["in", "far", ""]),
		at(&[5.0, 11.0, 5.0]),
		at(&[5.0, 5.0, 5.0]),
	);
	let out = whole(&ten(vec![words])).unwrap();
	let red: Vec<_> = out
		.iter()
		.filter_map(|s| match s {
			Shape::Text(t) if t.fill == RED => Some(t.text.as_str()),
			_ => None,
		})
		.collect();
	assert_eq!(red, ["in"]);
	// no clip cuts it, and later marks have one again
	let at = |f: fn(&Shape) -> bool| out.iter().rposition(f).unwrap();
	let text = at(|s| matches!(s, Shape::Text(t) if t.fill == RED));
	assert!(matches!(out[text - 1], Shape::Unclip));
	assert!(matches!(out[text + 1], Shape::Clip(_)));
}

#[test]
fn a_moved_text_points_to_its_position() {
	let moved = |by: (f64, f64)| {
		let Form::Text { texts, .. } = text(&["note"]) else {
			unreachable!()
		};
		let form = Form::Text {
			texts,
			size: 11.0,
			bold: true,
			anchor: Anchor::Middle,
			shift: by,
			arrow: true,
		};
		whole(&ten(vec![shapes(form, at(&[5.0]), at(&[5.0]))])).unwrap()
	};
	let out = moved((0.0, -60.0));
	let head = out.iter().find_map(|s| match s {
		Shape::Polygon(head, RED) => Some(head[0]),
		_ => None,
	});
	let word = out.iter().find_map(|s| match s {
		Shape::Text(t) if t.fill == RED => Some((t.x, t.y)),
		_ => None,
	});
	let (head, word) = (head.unwrap(), word.unwrap());
	// the tip is 3 units above the position, and the text 60
	assert!((head.0 - word.0).abs() < 1e-9);
	assert!((head.1 + 3.0 - (word.1 - MIDDLE * 11.0 + 60.0)).abs() < 1e-9);
	assert!(red_paths(&moved((0.0, 0.0))).is_empty());
}

#[test]
fn shapes_take_one_color_or_one_for_each_and_an_opacity() {
	let gap = f64::NAN;
	let mut two = shapes(
		AREA,
		at(&[0.0, 1.0, 1.0, gap, 5.0, 6.0, 6.0]),
		at(&[0.0, 0.0, 1.0, gap, 5.0, 5.0, 6.0]),
	);
	two.color = Some(Each::One(vec![RED, BLUE]));
	two.opacity = 0.5;
	let out = marks(&ten(vec![two.clone()]), SQUARE).unwrap();
	let fills: Vec<_> = out
		.iter()
		.map(|s| match s {
			Shape::Faded(0.5, inner) => match &**inner {
				Shape::Outline(p) => p.fill.unwrap(),
				other => panic!("{other:?}"),
			},
			other => panic!("{other:?}"),
		})
		.collect();
	assert_eq!(fills, [RED, BLUE]);
	two.color = Some(Each::One(vec![RED]));
	let e = error(&ten(vec![two]));
	assert_eq!(
		e,
		(
			"items[0].figure[2].color".into(),
			"has 1 colors for 2 pieces".into()
		)
	);
	let mut dots = shapes(POINTS, at(&[1.0, 2.0]), at(&[1.0, 2.0]));
	dots.color = Some(Each::One(vec![RED]));
	assert_eq!(error(&ten(vec![dots])).1, "has 1 colors for 2 positions");
}

#[test]
fn geometry_far_outside_is_cut() {
	let far = shapes(PATH, at(&[-1e6, 1e6]), at(&[5.0, 5.0]));
	let out = marks(&ten(vec![far]), SQUARE).unwrap();
	// a point without another one is not drawn
	let line = red_paths(&out)[0];
	let run = line.split(Option::is_none).find(|run| run.len() > 1);
	let run: Vec<_> = run.unwrap().iter().flatten().collect();
	assert!(near(*run[0], (-440.0, 220.0)) && run.len() == 2);
	assert!((run[1].0 - 880.0).abs() < 1e-6, "{run:?}");
	let square = shapes(
		AREA,
		at(&[-1e6, 1e6, 1e6, -1e6]),
		at(&[-1e6, -1e6, 1e6, 1e6]),
	);
	let out = marks(&ten(vec![square]), SQUARE).unwrap();
	let Shape::Outline(p) = &out[0] else {
		panic!("{out:?}")
	};
	assert!(
		p.points
			.iter()
			.all(|p| p.0.abs() <= 880.0 && p.1.abs() <= 880.0)
	);
	let gone = shapes(POINTS, at(&[1e12]), at(&[5.0]));
	assert_eq!(
		error(&ten(vec![gone])),
		(
			"items[0].figure[2].x[0]".into(),
			"is too far outside the bounds of its axis".into()
		)
	);
}

#[test]
fn wrong_shapes_are_refused_where_they_are_wrong() {
	let one = || at(&[1.0]);
	let refuse = |shapes: Shapes, field: &str, message: &str| {
		let path = format!("items[0].figure[2].{field}");
		assert_eq!(error(&ten(vec![shapes])), (path, message.into()));
	};
	let y = "has 1 positions, but x has 2";
	refuse(shapes(PATH, at(&[1.0, 2.0]), one()), "y", y);
	refuse(
		shapes(text(&["a", "b"]), one(), one()),
		"text",
		"has 2 texts, but x has 1",
	);
	refuse(
		shapes(PATH, one(), at(&[f64::INFINITY])),
		"y[0]",
		"must be a finite number",
	);
	let part = |v| vec![Some(Place::Part(v))];
	refuse(
		shapes(PATH, part(1.5), one()),
		"x[0]",
		"a fraction must be from 0 to 1",
	);
	let name = |shift| vec![Some(Place::Name("a".into(), shift))];
	let mut c = ten(vec![shapes(PATH, name(0.6), one())]);
	c.figure[0] = title("");
	assert_eq!(error(&c).1, "must stay in its band, from -0.5 to 0.5");
	let c = ten(vec![
		shapes(PATH, one(), one()),
		shapes(PATH, one(), name(0.0)),
	]);
	let e = "this axis has numbers and no names";
	assert_eq!(error(&c), ("items[0].figure[3].y[0]".into(), e.into()));
	let mut faint = shapes(PATH, one(), one());
	faint.opacity = 1.5;
	refuse(faint, "opacity", "must be from 0 to 1");
	let thin = Form::Path {
		width: -1.0,
		dashed: false,
		arrow: false,
	};
	refuse(shapes(thin, one(), one()), "width", "must not be negative");

	let mut c = ten(vec![shapes(POINTS, at(&[0.0]), one())]);
	c.figure[0] = Part::XAxis(Axis {
		scale: Some(Scale::Log),
		..Axis::default()
	});
	assert_eq!(error(&c).1, "must be positive on a logarithmic axis");
}

#[test]
fn shapes_go_with_a_heatmap_and_not_with_a_pie() {
	let data = || {
		vec![
			strs("x", &["a", "b"]),
			strs("y", &["c", "d"]),
			nums("v", &[1.0, 2.0]),
		]
	};
	let mut c = chart(Kind::Heatmap { middle: None }, None, data());
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!()
	};
	mark.value = Some("v".into());
	let name = |n: &str| vec![Some(Place::Name(n.into(), 0.0))];
	c.figure
		.push(Part::Shapes(shapes(text(&["1"]), name("a"), name("c"))));
	assert!(whole(&c).is_ok());
	let pie = Kind::Pie {
		inside: None,
		percent: false,
	};
	let mut c = chart(pie, None, vec![strs("x", &["a"]), nums("y", &[1.0])]);
	c.figure
		.push(Part::Shapes(shapes(POINTS, at(&[1.0]), at(&[1.0]))));
	assert_eq!(
		error(&c),
		(
			"items[0].figure[1]".into(),
			"a pie has no axes, rules, shapes or panel".into()
		)
	);
}

#[test]
fn shapes_spend_the_budget_of_the_page() {
	let n = crate::MAX_SHAPES + 1;
	let line = shapes(PATH, vec![None; n], vec![None; n]);
	assert!(error(&ten(vec![line])).1.contains("shapes"));
}
