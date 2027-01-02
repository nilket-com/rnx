//! Axes of moments.
use super::*;
use crate::calendar::DAY;
use crate::{Each, Form, Place, Reach, Shapes};
use jiff::tz::TimeZone;

pub(super) fn moment(text: &str) -> f64 {
	let moment: jiff::Timestamp = text.parse().unwrap();
	moment.as_millisecond() as f64
}
pub(super) fn time() -> Axis {
	Axis {
		scale: Some(Scale::Time),
		..Axis::default()
	}
}
pub(super) fn paris() -> Axis {
	Axis {
		zone: Some(TimeZone::get("Europe/Paris").unwrap()),
		..time()
	}
}
fn every(axis: Axis, interval: &str) -> Axis {
	Axis {
		tick_every: Some(interval.into()),
		..axis
	}
}
/// A line between two moments on an axis without room at its ends.
fn between(low: f64, high: f64, axis: Axis) -> Chart {
	let data = vec![nums("x", &[low, high]), nums("y", &[0.0, 1.0])];
	let mut c = chart(LINE, None, data);
	c.figure.push(Part::XAxis(Axis {
		bounds: Some((low, high)),
		label: Some(String::new()),
		..axis
	}));
	c.figure.push(Part::YAxis(Axis {
		hide: true,
		..Axis::default()
	}));
	c
}
fn column(name: &str, values: [Option<f64>; 2]) -> Column {
	Column {
		name: name.into(),
		values: Values::Numbers(values.to_vec()),
	}
}
/// The texts of the two rows below the plot.
pub(super) fn rows(c: &Chart) -> [Vec<String>; 2] {
	let out = whole(c).unwrap();
	let list: Vec<_> = out
		.iter()
		.filter_map(|s| match s {
			Shape::Text(t) => Some((t.y, t.text.clone())),
			_ => None,
		})
		.collect();
	let first = list.iter().map(|t| t.0).fold(f64::INFINITY, f64::min);
	let (own, shared): (Vec<_>, Vec<_>) = list.into_iter().partition(|t| t.0 == first);
	[own, shared].map(|row| row.into_iter().map(|t| t.1).collect())
}
pub(super) fn range(c: &Chart, axis: usize) -> (f64, f64) {
	let at = Paths { item: 0, chart: c };
	let plan = plan(&at, &parts(&at).unwrap(), &mut Budget::new(0, 0)).unwrap();
	let domain = [&plan.x, &plan.y][axis].domain().unwrap();
	(domain.low, domain.high)
}

#[test]
fn labels_say_what_differs_and_below_it_what_is_shared() {
	for (low, high, axis, own, shared) in [
		(
			"1999-06-01T00:00:00Z",
			"2026-06-01T00:00:00Z",
			time(),
			&["2000", "2005", "2010", "2015", "2020", "2025"][..],
			&[][..],
		),
		(
			"2026-11-20T00:00:00Z",
			"2027-04-10T00:00:00Z",
			time(),
			&["Dec", "Jan", "Feb", "Mar", "Apr"],
			&["2026", "2027"],
		),
		(
			"2026-12-27T00:00:00Z",
			"2027-01-04T12:00:00Z",
			time(),
			&["Dec 27", "Dec 29", "Dec 31", "Jan 2", "Jan 4"],
			&["2026", "2027"],
		),
		(
			"2027-01-01T20:30:00Z",
			"2027-01-02T01:10:00Z",
			paris(),
			&["22:00", "23:00", "00:00", "01:00", "02:00"],
			&["Jan 1, 2027", "Jan 2, 2027"],
		),
		// one hour is there twice
		(
			"2027-10-30T23:30:00Z",
			"2027-10-31T03:30:00Z",
			paris(),
			&["02:00", "02:00", "03:00", "04:00"],
			&["Oct 31, 2027"],
		),
		(
			"2027-01-01T23:59:58.990Z",
			"2027-01-02T00:00:00.010Z",
			every(time(), "500 ms"),
			&["59.000", "59.500", "00.000"],
			&["Jan 1, 2027 23:59", "Jan 2, 2027 00:00"],
		),
	] {
		let c = between(moment(low), moment(high), axis);
		let [a, b] = rows(&c);
		assert_eq!(a, own);
		assert_eq!(b, shared);
	}
}

#[test]
fn the_first_date_gives_way_to_a_change_soon_after_it() {
	let low = moment("2027-01-01T22:30:00Z");
	let [own, shared] = rows(&between(low, low + 8.0 * 3.6e6, every(time(), "1 hour")));
	assert_eq!(own.len(), 8);
	assert_eq!(shared, ["Jan 2, 2027"]);
}

#[test]
fn an_upright_axis_has_one_line_for_each_tick() {
	let data = vec![
		nums("x", &[0.0, 1.0]),
		nums(
			"y",
			&[
				moment("2026-11-10T00:00:00Z"),
				moment("2027-02-20T00:00:00Z"),
			],
		),
	];
	let mut c = chart(LINE, None, data);
	c.figure.push(Part::YAxis(every(time(), "1 month")));
	c.figure.push(Part::XAxis(Axis {
		hide: true,
		..Axis::default()
	}));
	assert_eq!(
		texts(&whole(&c).unwrap()),
		["y", "2026 Dec", "2027 Jan", "Feb"]
	);
	c.data[1] = nums("y", &[moment("2027-01-01T12:30:05Z"); 2]);
	c.figure[1] = Part::YAxis(Axis {
		bounds: Some((
			moment("2027-01-01T12:30:05Z"),
			moment("2027-01-01T12:30:05.020Z"),
		)),
		..every(time(), "10 ms")
	});
	assert_eq!(
		texts(&whole(&c).unwrap()),
		["y", "Jan 1, 2027 12:30:05.000", "05.010", "05.020"]
	);
}

/// Whatever the range and the width, there are ticks and they can be read.
#[test]
fn every_range_has_ticks_that_can_be_read() {
	let ends = ["2027-03-28T00:59:59.999Z", "2026-12-31T23:10:00Z"].map(moment);
	let spans = (0..56).map(|i| 3.0 * 1.7f64.powi(i)).filter(|s| *s < 1e14);
	for (i, span) in spans.enumerate() {
		for width in [180, 220, 300, 384, 500, 700, 900] {
			let axis = if i % 2 == 0 { paris() } else { time() };
			let mut c = between(ends[i % 2], ends[i % 2] + span, axis);
			c.width = f64::from(width);
			let out = whole(&c).unwrap_or_else(|e| panic!("{span} {width}: {e}"));
			readable(&c, &out, &format!("{span} {width}"));
			let least = if width < 300 { 2 } else { 3 };
			let [own, shared] = rows(&c);
			assert!(own.len() >= least, "{span} {width}: {own:?}");
			// only years stand alone
			assert!(own.len() <= 24 && (!shared.is_empty() || own[0].len() >= 4));
		}
	}
}

#[test]
fn marks_lie_where_they_do_on_an_axis_of_numbers() {
	let low = moment("2027-01-01T00:00:00Z");
	let c = between(low, low + 10.0 * DAY, time());
	let mut plain = c.clone();
	let Part::XAxis(axis) = &mut plain.figure[1] else {
		unreachable!("an axis")
	};
	axis.scale = None;
	assert_eq!(marks(&c, SQUARE), marks(&plain, SQUARE));
}

#[test]
fn a_range_without_length_is_a_day_on_both_sides() {
	let low = moment("2027-01-01T00:00:00Z");
	let at = |x: &[f64]| {
		let mut c = chart(
			LINE,
			None,
			vec![nums("x", x), nums("y", &vec![1.0; x.len()])],
		);
		c.figure.push(Part::XAxis(time()));
		whole(&c).unwrap();
		range(&c, 0)
	};
	assert_eq!(at(&[low]), (low - DAY, low + DAY));
	assert_eq!(at(&[low, low + 100.0]), (low - 5.0, low + 105.0));
	assert_eq!(at(&[]), (0.0, DAY));
	// room beyond the calendar has no ticks
	let (first, last) = (crate::calendar::FIRST, crate::calendar::LAST);
	assert!(at(&[first, last]).1 > last);
}

#[test]
fn rules_and_shapes_widen_an_axis_of_moments() {
	let low = moment("2027-01-01T00:00:00Z");
	let mut c = chart(SCATTER, None, vec![nums("x", &[low]), nums("y", &[1.0])]);
	c.figure.push(Part::XAxis(time()));
	c.figure.push(Part::Rule(Rule {
		on_x: true,
		value: low + 19.0 * DAY,
		label: None,
	}));
	// a twentieth of the range from the low end
	assert_eq!(range(&c, 0), (low - DAY, low + 20.0 * DAY));
	c.figure = vec![
		Part::XAxis(time()),
		Part::Shapes(Shapes {
			form: Form::Points {
				shape: 0,
				size: 1.0,
			},
			x: vec![
				Some(Place::Number(low)),
				Some(Place::Number(low + 20.0 * DAY)),
			],
			y: vec![Some(Place::Number(1.0)); 2],
			color: Some(Each::All(Color([0, 0, 0]))),
			opacity: 1.0,
		}),
	];
	assert_eq!(range(&c, 0), (low - DAY, low + 21.0 * DAY));
	let Part::Shapes(shapes) = &mut c.figure[1] else {
		unreachable!("shapes")
	};
	shapes.x[1] = Some(Place::Number(1e15));
	assert_eq!(path(&c), "items[0].figure[1].x[1]");
}

#[test]
fn bars_go_from_a_start_to_an_end() {
	let low = moment("2027-01-04T00:00:00Z");
	let data = vec![
		nums("x", &[low + 5.0 * DAY, low + 20.0 * DAY]),
		strs("y", &["a", "b"]),
		nums("start", &[low, low + 4.0 * DAY]),
	];
	let mut c = chart(BAR, None, data);
	c.figure.push(Part::XAxis(time()));
	let message = "a bar without from, a histogram, a waterfall or an area starts at zero, and not at a moment";
	assert_eq!(
		error(&c),
		("items[0].figure[1].scale".into(), message.into())
	);
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.from = Some("start".into());
	assert_eq!(range(&c, 0), (low - DAY, low + 21.0 * DAY));
	assert_eq!(rects(&marks(&c, SQUARE).unwrap()).len(), 2);
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.kind = Kind::Bar {
		labels: Some(3),
		stacked: false,
		inside: None,
		percent: false,
		bar_width: 0.9,
		category_gap: 0.0,
	};
	assert_eq!(path(&c), "items[0].figure[0].labels");
}

#[test]
fn other_marks_take_moments() {
	let low = moment("2027-01-01T00:00:00Z");
	let days: Vec<f64> = (0..8).map(|i| low + f64::from(i * i) * DAY).collect();
	let (bar_width, category_gap) = (0.6, 0.0);
	for kind in [
		Kind::Box {
			bar_width,
			category_gap,
		},
		Kind::Violin {
			bar_width,
			category_gap,
		},
		Kind::Hexbin { radius: 10.0 },
	] {
		let numbers = matches!(kind, Kind::Hexbin { .. });
		let y = if numbers {
			nums("y", &[1.0, 2.0, 3.0, 4.0, 4.0, 3.0, 2.0, 1.0])
		} else {
			strs("y", &["a"; 8])
		};
		let mut c = chart(kind, None, vec![nums("x", &days), y]);
		c.figure.push(Part::XAxis(time()));
		let out = whole(&c).unwrap();
		readable(&c, &out, &format!("{kind:?}"));
		assert!(texts(&out).contains(&"2027"), "{kind:?}");
	}
}

#[test]
fn an_axis_of_moments_refuses_what_it_cannot_show() {
	let low = moment("2027-01-01T00:00:00Z");
	let good = between(low, low + 10.0 * DAY, time());
	whole(&good).unwrap();
	let with = |change: &dyn Fn(&mut Axis)| {
		let mut c = good.clone();
		let Part::XAxis(axis) = &mut c.figure[1] else {
			unreachable!("an axis")
		};
		change(axis);
		path(&c)
	};
	for (field, change) in [
		(
			"tick_step",
			&(|a: &mut Axis| a.tick_step = Some(1.0)) as &dyn Fn(&mut Axis),
		),
		("tick_every", &|a| a.tick_every = Some("1 week".into())),
		("tick_every", &|a| a.tick_every = Some("1 ms".into())),
		("tick_every", &|a| a.tick_every = Some("7 years".into())),
		("bounds", &|a| a.bounds = Some((0.0, 1e15))),
		("bounds", &|a| a.bounds = Some((f64::NAN, 1.0))),
		("bounds", &|a| a.bounds = Some((low, low))),
		("bounds", &|a| a.bounds = Some((0.25, 0.75))),
		// without moments there is no zone
		("zone", &|a| {
			(a.scale, a.zone) = (None, Some(TimeZone::UTC));
		}),
		("tick_every", &|a| {
			(a.scale, a.tick_every) = (Some(Scale::Log), Some("1 day".into()));
		}),
	] {
		assert_eq!(with(change), format!("items[0].figure[1].{field}"));
	}

	let mut c = good.clone();
	c.data[0] = nums("x", &[low, 1e15]);
	assert_eq!(path(&c), "items[0].data.x[1]");
	c.data[0] = strs("x", &["2027-01-01", "2027-01-02"]);
	let (at, message) = error(&c);
	assert_eq!(at, "items[0].figure[1].scale");
	assert!(message.contains("time::parse"));

	// a rule, and the ends of error bars
	let mut c = good.clone();
	c.figure.push(Part::Rule(Rule {
		on_x: true,
		value: -1e15,
		label: None,
	}));
	assert_eq!(path(&c), "items[0].figure[3].value");
	let mut c = chart(
		SCATTER,
		None,
		vec![nums("x", &[1.0]), nums("y", &[low]), nums("by", &[DAY])],
	);
	c.figure.push(Part::YAxis(time()));
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	mark.error = Some(Reach::By("by".into()));
	assert_eq!(range(&c, 1), (low - 1.2 * DAY, low + 1.2 * DAY));

	// a distance reaches past the calendar, and an end is no moment
	c.data[2] = nums("by", &[1e15]);
	let (at, message) = error(&c);
	assert_eq!(at, "items[0].data.by[0]");
	assert!(message.contains("must end in the years"), "{message}");
	for bars in [false, true] {
		let ends = |a, b| [Some(a), Some(b)];
		for (lows, highs, cell) in [
			(ends(-1e15, low), ends(low, low), "low[0]"),
			(ends(low, low), ends(1e15, low), "high[0]"),
			// the second row has no value and is not drawn
			(ends(low, -1e15), ends(low, low), "low[1]"),
			(ends(low, low), ends(low, 1e15), "high[1]"),
		] {
			let mut c = if bars {
				chart(
					BAR,
					None,
					vec![column("x", [Some(low), None]), strs("y", &["a", "b"])],
				)
			} else {
				chart(
					SCATTER,
					None,
					vec![nums("x", &[1.0, 2.0]), column("y", [Some(low), None])],
				)
			};
			c.data.extend([
				column("low", lows),
				column("high", highs),
				nums("from", &[low - DAY; 2]),
			]);
			c.figure.push(if bars {
				Part::XAxis(time())
			} else {
				Part::YAxis(time())
			});
			let Part::Mark(mark) = &mut c.figure[0] else {
				unreachable!("a mark")
			};
			mark.error = Some(Reach::Between("low".into(), "high".into()));
			mark.from = bars.then(|| "from".into());
			let (at, message) = error(&c);
			assert_eq!(at, format!("items[0].data.{cell}"), "bars: {bars}");
			assert!(message.starts_with("must be a moment"), "{message}");
		}
	}

	for kind in [
		Kind::Histogram { bin_width: None },
		Kind::Area { percent: false },
	] {
		for upright in [false, true] {
			let data = vec![nums("x", &[low, low + DAY]), nums("y", &[1.0, 2.0])];
			let mut c = chart(kind, None, data);
			c.figure.push(if upright {
				Part::YAxis(time())
			} else {
				Part::XAxis(time())
			});
			if !upright {
				whole(&c).unwrap();
			} else {
				assert_eq!(path(&c), "items[0].figure[1].scale", "{kind:?} {upright}");
			}
		}
	}
}
