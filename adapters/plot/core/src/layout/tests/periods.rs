//! Bars and bins that cover periods of a calendar.
use super::times::{moment, paris, range, rows, time};
use super::*;
use crate::Reach;
use crate::calendar::DAY;

const MONTHS: [&str; 5] = [
	"2027-01-01T00:00:00Z",
	"2027-02-14T09:30:00Z",
	"2027-03-31T23:59:59Z",
	"2027-04-01T00:00:00Z",
	"2027-05-20T00:00:00Z",
];
const DAYS: [f64; 5] = [31.0, 28.0, 31.0, 30.0, 31.0];

fn set(c: &mut Chart, change: impl FnOnce(&mut Mark)) {
	let Part::Mark(mark) = &mut c.figure[0] else {
		unreachable!("a mark")
	};
	change(mark);
}
/// Bars with values from 1, at these moments.
fn bars(kind: Kind, at: &[f64], every: &str, axis: Axis) -> Chart {
	let values: Vec<f64> = (1..=at.len()).map(|v| v as f64).collect();
	let mut c = chart(kind, None, vec![nums("x", at), nums("y", &values)]);
	set(&mut c, |mark| mark.every = Some(every.into()));
	c.figure.push(Part::XAxis(axis));
	c
}
/// Without an axis on y, so that its texts are not in the way.
fn plain(mut c: Chart) -> Chart {
	c.figure.push(Part::YAxis(Axis {
		hide: true,
		..Axis::default()
	}));
	c
}
fn months() -> Chart {
	bars(BAR, &MONTHS.map(moment), "1 month", time())
}
/// The same with the axes exchanged.
fn across(mut c: Chart) -> Chart {
	set(&mut c, |mark| std::mem::swap(&mut mark.x, &mut mark.y));
	let Part::XAxis(axis) = c.figure.remove(1) else {
		unreachable!("an axis")
	};
	c.figure.insert(1, Part::YAxis(axis));
	c
}
/// The middle of each label in the first row below the plot.
fn middles(c: &Chart) -> Vec<(String, f64)> {
	let [own, _] = rows(c);
	let out = whole(c).unwrap();
	let texts = out.iter().filter_map(|s| match s {
		Shape::Text(t) if own.contains(&t.text) => Some((t.text.clone(), t.x)),
		_ => None,
	});
	texts.collect()
}

#[test]
fn a_bar_is_as_wide_as_its_month() {
	let c = months();
	assert_eq!(
		range(&c, 0),
		(
			moment("2027-01-01T00:00:00Z"),
			moment("2027-06-01T00:00:00Z")
		)
	);
	let bars = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!(bars.len(), 5);
	let mut before = 0.0;
	for (i, (bar, days)) in bars.iter().zip(DAYS).enumerate() {
		let band = days / 151.0 * 440.0;
		near(bar.width, 0.9 * band);
		near(bar.x, before + 0.05 * band);
		near(bar.height, (i + 1) as f64 / 5.0 * 440.0 / 1.1);
		before += band;
	}
	// upright time goes up, so the first month is at the bottom
	let turned = rects(&marks(&across(c), SQUARE).unwrap());
	for (a, b) in bars.iter().zip(turned) {
		near(a.width, b.height);
		near(a.height, b.width);
		near(a.x, 440.0 - b.y - b.height);
		near(b.x, 0.0);
	}
}

#[test]
fn a_label_stands_under_the_middle_of_its_bar() {
	let c = plain(months());
	assert_eq!(
		rows(&c),
		[vec!["Jan", "Feb", "Mar", "Apr", "May"], vec!["2027", "x"]]
			.map(|row| row.into_iter().map(String::from).collect::<Vec<_>>())
	);
	let out = whole(&c).unwrap();
	for ((_, x), bar) in middles(&c).iter().zip(rects(&out)) {
		near(*x, bar.x + bar.width / 2.0);
	}
	// as with names, no line of the grid goes up through a bar
	let upright = |out: &[Shape]| {
		let upright = |s: &&Shape| matches!(s, Shape::Line(l) if l.x1 == l.x2);
		out.iter().filter(upright).count()
	};
	assert_eq!(upright(&out), 0);
	// a tick that begins no month keeps its place and its line
	let weeks: Vec<f64> = (0..30)
		.map(|i| moment(MONTHS[0]) + f64::from(i) * 7.0 * DAY)
		.collect();
	let weeks = bars(BAR, &weeks, "1 week", time());
	assert!(upright(&whole(&weeks).unwrap()) > 0);
	let mut few = plain(months());
	few.width = 110.0;
	assert_eq!(rows(&few)[0], ["Jan", "Apr"]);
	// January begins before this axis, and its middle is on it
	let mut later = plain(months());
	let Part::XAxis(axis) = &mut later.figure[1] else {
		unreachable!("an axis")
	};
	axis.bounds = Some((moment("2027-01-10T00:00:00Z"), moment(MONTHS[3])));
	assert_eq!(rows(&later)[0], ["Jan", "Feb", "Mar"]);
	// a month whose middle is out of sight has no label and no value
	let mut cut = months();
	let Part::XAxis(axis) = &mut cut.figure[1] else {
		unreachable!("an axis")
	};
	axis.bounds = Some((
		moment("2027-01-20T00:00:00Z"),
		moment("2027-04-20T00:00:00Z"),
	));
	set(&mut cut, |mark| {
		mark.kind = Kind::Bar {
			bar_width: 0.9,
			category_gap: 0.0,
			labels: Some(2),
			inside: None,
			stacked: false,
			percent: false,
		}
	});
	let out = whole(&cut).unwrap();
	let found = texts(&out);
	assert!(
		!found.contains(&"Jan") && found.contains(&"Apr"),
		"{found:?}"
	);
	assert_eq!(rects(&marks(&cut, SQUARE).unwrap()).len(), 4);
	// each number is also a tick on y
	let times = |v: &str| found.iter().filter(|t| **t == v).count();
	assert_eq!([times("4"), times("5")], [2, 1], "{found:?}");
}

/// A year begins at its tick, and its label is no name of the bar of January.
#[test]
fn a_label_that_names_no_bar_stands_at_its_moment() {
	let months: Vec<f64> = (0..60)
		.map(|i| moment(&format!("{}-{:02}-15T00:00:00Z", 2027 + i / 12, i % 12 + 1)))
		.collect();
	let c = plain(bars(BAR, &months, "1 month", time()));
	// the last one is where the axis ends
	let years = ["2027", "2028", "2029", "2030", "2031", "2032"];
	assert_eq!(rows(&c)[0], years);
	let out = whole(&c).unwrap();
	let grid: Vec<f64> = out
		.iter()
		.filter_map(|s| match s {
			Shape::Line(l) if l.x1 == l.x2 => Some(l.x1),
			_ => None,
		})
		.collect();
	let labels: Vec<f64> = middles(&c).into_iter().map(|m| m.1).collect();
	assert_eq!(grid, labels);
	assert!(grid[1] < rects(&out)[12].x);
	// a step of a script follows the same rule
	let set_step = |step: &str| {
		let mut c = plain(bars(BAR, &months[..12], "1 month", time()));
		let Part::XAxis(axis) = &mut c.figure[1] else {
			unreachable!("an axis")
		};
		axis.tick_every = Some(step.into());
		c.width = 2000.0;
		(middles(&c), rects(&whole(&c).unwrap()))
	};
	let (quarters, drawn) = set_step("3 months");
	assert_eq!(quarters.len(), 4);
	for (i, (_, x)) in quarters.iter().enumerate() {
		near(*x, drawn[3 * i].x + drawn[3 * i].width / 2.0);
	}
	assert_eq!(set_step("10 days").0.len(), 37);
}

/// Bars and bins share the labels of one period, and with two periods the
/// ticks stay at their moments.
#[test]
fn bars_and_bins_lie_on_one_axis() {
	let mut c = plain(months());
	let mut bins = c.figure[0].clone();
	let Part::Mark(mark) = &mut bins else {
		unreachable!("a mark")
	};
	mark.kind = Kind::Histogram { bin_width: None };
	c.figure.insert(1, bins);
	c.figure.push(Part::Legend(Legend {
		hide: true,
		only: false,
	}));
	assert_eq!(rows(&c)[0], ["Jan", "Feb", "Mar", "Apr", "May"]);
	let bar = rects(&whole(&c).unwrap())[0];
	near(middles(&c)[0].1, bar.x + bar.width / 2.0);
	assert_eq!(rects(&marks(&c, SQUARE).unwrap()).len(), 10);
	let Part::Mark(mark) = &mut c.figure[1] else {
		unreachable!("a mark")
	};
	mark.every = Some("1 week".into());
	// the first week begins in December
	assert_eq!(range(&c, 0).0, moment("2026-12-28T00:00:00Z"));
	let bar = rects(&marks(&c, SQUARE).unwrap())[0];
	assert!(bar.x > 0.0);
	let out = whole(&c).unwrap();
	let lines = out
		.iter()
		.filter(|s| matches!(s, Shape::Line(l) if l.x1 == l.x2));
	assert_eq!(lines.count(), rows(&c)[0].len());
}

/// A part of a year without its middle has labels of months, and room for the
/// year below them.
#[test]
fn a_part_of_a_bar_has_labels_too() {
	let low = moment(MONTHS[0]);
	let mut c = bars(BAR, &[low], "1 year", time());
	assert_eq!(rows(&plain(c.clone()))[0], ["2027"]);
	let Part::XAxis(axis) = &mut c.figure[1] else {
		unreachable!("an axis")
	};
	axis.bounds = Some((low, low + 120.0 * DAY));
	readable(&c, &whole(&c).unwrap(), "a part of a year");
	assert_eq!(rows(&plain(c))[1], ["2027", "x"]);
}

#[test]
fn series_share_a_period_and_stacks_fill_it() {
	let at = [MONTHS[0], MONTHS[0], MONTHS[1], MONTHS[1]].map(moment);
	let mut c = bars(BAR, &at, "1 month", time());
	c.data.push(strs("s", &["a", "b", "a", "b"]));
	set(&mut c, |mark| mark.series = Some("s".into()));
	let [a, b, second, _] = rects(&marks(&c, SQUARE).unwrap())[..] else {
		panic!("four bars")
	};
	let band = 31.0 / 59.0 * 440.0;
	near(a.width, 0.45 * band);
	near(a.x, 0.025 * band);
	near(b.x, 0.525 * band);
	near(second.x, band + 0.025 * (440.0 - band));
	set(&mut c, |mark| {
		mark.kind = Kind::Bar {
			bar_width: 0.9,
			category_gap: 0.0,
			labels: None,
			inside: None,
			stacked: true,
			percent: true,
		}
	});
	let [a, b, ..] = rects(&marks(&c, SQUARE).unwrap())[..] else {
		panic!("four bars")
	};
	assert_eq!((a.x, a.width), (b.x, b.width));
	near(a.height + b.height, 440.0);
	near(a.width, 0.9 * band);
	assert!(texts(&whole(&c).unwrap()).contains(&"share (%)"));
	assert!(texts(&whole(&across(c)).unwrap()).contains(&"share (%)"));
}

/// The values of bars at the edges of the plot stay inside it, and the bounds
/// of a script leave no chart without a width that is large enough.
#[test]
fn a_value_of_a_part_of_a_bar_stays_in_the_plot() {
	let at = [MONTHS[0], MONTHS[1], MONTHS[3]].map(moment);
	let fonts = Fonts::new(&[]).unwrap();
	let mut seen = [0, 0];
	let mut check = |c: &Chart, i: usize, note: &str| {
		let out = whole(c).unwrap_or_else(|e| panic!("{note}: {e:?}"));
		let clip = out.iter().position(|s| matches!(s, Shape::Clip(_)));
		let Shape::Clip(plot) = out[clip.unwrap()] else {
			unreachable!("the plot")
		};
		let end = out.iter().position(|s| matches!(s, Shape::Unclip));
		for s in &out[end.unwrap()..] {
			let Shape::Text(t) = s else { continue };
			let width = fonts.width(&t.text, Face::Sans, TICK).unwrap();
			let left = match t.anchor {
				Anchor::Start => t.x,
				Anchor::Middle => t.x - width / 2.0,
				Anchor::End => t.x - width,
			};
			let (right, top) = (left + width, t.y - 0.73 * TICK);
			assert!(left > plot.x - 0.01, "{note}: {}", t.text);
			assert!(right < plot.x + plot.width + 0.01, "{note}: {}", t.text);
			assert!(top > plot.y - 0.01, "{note}: {}", t.text);
			assert!(t.y < plot.y + plot.height + 0.01, "{note}: {}", t.text);
			seen[i] += 1;
		}
	};
	for series in [1, 2, 4] {
		let rows = 3 * series;
		let x: Vec<f64> = (0..rows).map(|i| at[i / series]).collect();
		let names: Vec<&str> = (0..rows)
			.map(|i| ["a", "b", "c", "d"][i % series])
			.collect();
		for stacked in [false, true] {
			let kind = Kind::Bar {
				stacked,
				inside: stacked.then_some(4),
				percent: false,
				bar_width: 0.9,
				category_gap: 0.0,
				labels: Some(4),
			};
			let mut c = bars(kind, &x, "1 month", time());
			c.data.push(strs("s", &names));
			c.width = 1600.0;
			c.height = 900.0;
			set(&mut c, |mark| mark.series = Some("s".into()));
			// half a day after each other, over the first and the last month
			for half in 0..60 {
				let by = f64::from(half) * DAY / 2.0;
				let (low, high) = (at[0] + by, moment("2027-05-01T00:00:00Z") - by);
				let Part::XAxis(axis) = &mut c.figure[1] else {
					unreachable!("an axis")
				};
				axis.bounds = Some((low, high));
				let note = format!("{series} {stacked} {half}");
				check(&c, usize::from(stacked), &note);
				check(&across(c.clone()), usize::from(stacked), &note);
			}
		}
	}
	// the bar of February, which has room, always has its values
	assert!(seen[0] > 2 * 60 * 7 && seen[1] > 2 * 60 * 14, "{seen:?}");
}

#[test]
fn bars_far_from_each_other_are_still_seen() {
	let low = moment("2027-01-01T00:00:00Z");
	let c = bars(BAR, &[low, low + 9000.0 * DAY], "1 day", time());
	let bars = rects(&marks(&c, SQUARE).unwrap());
	assert_eq!([bars[0].width, bars[1].width], [1.0, 1.0]);
	// one bar alone has its one label, and one without rows a day
	let alone = plain(self::bars(BAR, &[low + 40.0 * DAY], "1 month", time()));
	assert_eq!(rows(&alone)[0], ["Feb"]);
	let none = self::bars(BAR, &[], "1 month", time());
	assert_eq!(range(&none, 0), (0.0, DAY));
	whole(&none).unwrap();
}

#[test]
fn bars_can_start_at_a_number_and_have_error_bars() {
	let mut c = months();
	c.data
		.extend([nums("low", &[0.5; 5]), nums("by", &[0.25; 5])]);
	set(&mut c, |mark| {
		mark.from = Some("low".into());
		mark.error = Some(Reach::By("by".into()));
	});
	for c in [c.clone(), across(c)] {
		let out = marks(&c, SQUARE).unwrap();
		let (bars, errors) = (rects(&out), lines(&out));
		assert_eq!((bars.len(), errors.len()), (5, 5));
		for (bar, error) in bars.iter().zip(errors) {
			let (x, y) = error[3].unwrap();
			let (middle, place) = if c.figure[1] == Part::XAxis(time()) {
				(bar.x + bar.width / 2.0, x)
			} else {
				(bar.y + bar.height / 2.0, y)
			};
			near(place, middle);
		}
	}
}

#[test]
fn bins_cover_periods() {
	let at: Vec<f64> = MONTHS.iter().map(|m| moment(m)).collect();
	let of = |every: Option<&str>, axis: Axis| {
		let mut c = chart(
			Kind::Histogram { bin_width: None },
			None,
			vec![nums("x", &at)],
		);
		set(&mut c, |mark| mark.every = every.map(Into::into));
		c.figure.push(Part::XAxis(axis));
		plain(c)
	};
	let c = of(Some("1 month"), time());
	let found = rects(&marks(&c, SQUARE).unwrap());
	for (bin, days) in found.iter().zip(DAYS) {
		near(bin.width, days / 151.0 * 440.0 - 1.0);
	}
	assert_eq!(rows(&c)[0], ["Jan", "Feb", "Mar", "Apr", "May"]);
	assert_eq!(rows(&of(Some("1 month"), paris()))[0].len(), 5);
	let week = range(&of(Some("1 week"), time()), 0);
	assert_eq!(week.0, moment("2026-12-28T00:00:00Z"));
	assert_eq!(week.1, moment("2027-05-24T00:00:00Z"));
	whole(&of(None, time())).unwrap();
}

/// Whatever the period, the number of bars and the width, the labels can be
/// read.
#[test]
fn bars_of_every_period_can_be_read() {
	let low = moment("2026-11-30T22:00:00Z");
	for (every, length) in [
		("1 ms", 1.0),
		("15 seconds", 15e3),
		("1 hour", 3.6e6),
		("7 hours", 7.0 * 3.6e6),
		("1 day", DAY),
		("2 weeks", 14.0 * DAY),
		("1 month", 31.0 * DAY),
		("4 months", 123.0 * DAY),
		("1 year", 366.0 * DAY),
		("30 years", 30.0 * 366.0 * DAY),
	] {
		for n in [1, 2, 7, 12, 24, 31, 90] {
			let at: Vec<f64> = (0..n).map(|i| low + f64::from(i) * length).collect();
			for width in [200.0, 384.0, 900.0] {
				let axis = if n % 2 == 0 { time() } else { paris() };
				let mut c = bars(BAR, &at, every, axis);
				c.width = width;
				let what = format!("{every} {n} {width}");
				let out = whole(&c).unwrap_or_else(|e| panic!("{what}: {e}"));
				readable(&c, &out, &what);
				assert!(!rows(&plain(c.clone()))[0].is_empty(), "{what}");
				let c = across(c);
				let out = whole(&c).unwrap_or_else(|e| panic!("{what} across: {e}"));
				readable(&c, &out, &what);
			}
		}
	}
}

#[test]
fn bars_without_a_useful_period_are_refused() {
	whole(&months()).unwrap();
	let with = |change: &dyn Fn(&mut Chart)| {
		let mut c = months();
		change(&mut c);
		error(&c)
	};
	let mark = |change: fn(&mut Mark)| with(&|c| set(c, change));
	let interval = |every: &str| with(&|c| set(c, |mark| mark.every = Some(every.into())));
	for (found, at, says) in [
		(mark(|m| m.every = None), "figure[0].every", "1 month"),
		(interval("month"), "figure[0].every", "weeks"),
		(interval("0 days"), "figure[0].every", "from 1"),
		(
			with(&|c| {
				c.figure.pop();
			}),
			"figure[0].every",
			"needs an axis of moments",
		),
		(
			with(&|c| c.figure.push(Part::YAxis(time()))),
			"figure[0].every",
			"one of numbers",
		),
		(mark(|m| m.kind = LINE), "figure[0].every", "only a bar"),
		(
			with(&|c| c.data[0] = strs("x", &["a", "b", "c", "d", "e"])),
			"figure[0].x",
			"must hold numbers",
		),
		(
			with(&|c| {
				let mut at = MONTHS.map(moment);
				at[3] -= 1.0;
				c.data[0] = nums("x", &at);
			}),
			"data.x[3]",
			"the period of row 2",
		),
		(
			with(&|c| {
				let Values::Numbers(x) = &mut c.data[0].values else {
					unreachable!("moments")
				};
				x[2] = None;
			}),
			"data.x[2]",
			"is missing",
		),
		(
			with(&|c| c.data[0] = nums("x", &[crate::calendar::LAST, 0.0, 1.0, 2.0, 3.0])),
			"data.x[0]",
			"not whole",
		),
		(
			with(&|c| {
				let mut other = c.figure[0].clone();
				let Part::Mark(mark) = &mut other else {
					unreachable!("a mark")
				};
				mark.every = Some("1 day".into());
				c.figure.push(other);
			}),
			"figure[2].every",
			"another period",
		),
		(
			with(&|c| {
				c.data.push(strs("k", &["a"; 5]));
				let mut other = c.figure[0].clone();
				let Part::Mark(mark) = &mut other else {
					unreachable!("a mark")
				};
				(mark.every, mark.x) = (None, "k".into());
				c.figure.push(other);
			}),
			"figure[2].x",
			"holds numbers",
		),
		(
			mark(|m| {
				(m.kind, m.every) = (
					Kind::Histogram {
						bin_width: Some(5.0),
					},
					None,
				);
			}),
			"figure[0].bin_width",
			"every",
		),
		(
			with(&|c| {
				set(c, |m| m.kind = Kind::Histogram { bin_width: None });
				c.figure.pop();
			}),
			"figure[0].every",
			"on x",
		),
	] {
		assert_eq!(found.0, format!("items[0].{at}"), "{}", found.1);
		assert!(found.1.contains(says), "{at}: {}", found.1);
	}
}
