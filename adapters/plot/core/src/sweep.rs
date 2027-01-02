//! ADR 0508, Controls 3 to 5: numbers from the smallest to the largest `f64`,
//! in both signs. No case may panic, or take longer than its time.
use crate::scale::{Domain, Step};
use crate::stats::{Bins, MAX_BINS};
use crate::{
	Axis, Chart, Color, Column, Item, Kind, MAX_TICKS, Mark, Middle, Page, Part, Reach, Scale,
	Values,
};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const SIZES: [f64; 24] = [
	f64::from_bits(1),
	f64::from_bits(3),
	1e-320,
	f64::MIN_POSITIVE,
	1e-300,
	1e-160,
	1e-20,
	0.1,
	1.0,
	3.0,
	1e15,
	9_007_199_254_740_992.0,
	1e16,
	1e25,
	1e40,
	1e100,
	1e153,
	1e300,
	1e306,
	5e307,
	8e307,
	1e308,
	1.5e308,
	f64::MAX,
];
/// Every pair of sizes, of zero and of negative sizes, the smaller first.
fn pairs() -> Vec<[f64; 2]> {
	let mut all = vec![0.0];
	all.extend(SIZES.iter().flat_map(|v| [*v, -v]));
	all.sort_by(f64::total_cmp);
	let from = |i: usize| all[i..].iter().map(move |b| (i, *b));
	(0..all.len())
		.flat_map(from)
		.map(|(i, b)| [all[i], b])
		.collect()
}

/// One case may take this long.
const LIMIT: Duration = Duration::from_secs(5);

/// Run every case and count the kinds of answers. A case past its limit fails,
/// whether it ends or not.
fn timed<T: Debug + Send + Sync + 'static>(
	cases: Vec<T>,
	run: fn(&T) -> String,
) -> BTreeMap<String, usize> {
	const THREADS: usize = 4;
	let cases = Arc::new(cases);
	let workers = [0, 1, 2, 3].map(|first| {
		let (cases, (tell, hear)) = (cases.clone(), mpsc::channel());
		let work = move || {
			for i in (first..cases.len()).step_by(THREADS) {
				let _ = tell.send((i, None));
				let start = Instant::now();
				let kind = run(&cases[i]);
				assert!(start.elapsed() < LIMIT, "{:?}", start.elapsed());
				let _ = tell.send((i, Some(kind)));
			}
		};
		(std::thread::spawn(work), hear)
	});
	let mut kinds = BTreeMap::new();
	for (worker, hear) in workers {
		let mut last = 0;
		loop {
			match hear.recv_timeout(2 * LIMIT) {
				Ok((i, None)) => last = i,
				Ok((_, Some(kind))) => *kinds.entry(kind).or_default() += 1,
				Err(mpsc::RecvTimeoutError::Timeout) => panic!("no end: {:?}", cases[last]),
				Err(mpsc::RecvTimeoutError::Disconnected) => break,
			}
		}
		assert!(worker.join().is_ok(), "panic: {:?}", cases[last]);
	}
	assert_eq!(kinds.values().sum::<usize>(), cases.len());
	kinds
}
/// Each kind of answer was seen, and no other.
fn only(kinds: &BTreeMap<String, usize>, expected: &[&str]) {
	let seen: Vec<&str> = kinds.keys().map(String::as_str).collect();
	let mut expected = expected.to_vec();
	expected.sort_unstable();
	assert_eq!(seen, expected, "{kinds:?}");
}

const TOO_SMALL: &str = "is too small for numbers of this size";
const TOO_WIDE: &str = "the range of the values is too large";
const PAST: &str = "reaches past the largest number";

#[test]
fn bins_of_every_size() {
	let widths = SIZES.iter().copied().chain([0.123_456_789_012_345_67]);
	let widths: Vec<_> = std::iter::once(None).chain(widths.map(Some)).collect();
	let mut cases = Vec::new();
	for [a, b] in pairs() {
		for values in [vec![a, b], vec![a, a, b, b], vec![a, a, a, a, b]] {
			cases.extend(widths.iter().map(|w| (values.clone(), *w)));
		}
	}
	let kinds = timed(cases, |(values, width)| {
		let bins = match Bins::new(values.clone(), *width) {
			Ok(bins) => bins,
			Err(e) => return e,
		};
		let most = if width.is_some() { MAX_BINS } else { 100 };
		assert!(bins.counts.len() <= most, "{} bins", bins.counts.len());
		assert_eq!(bins.edges.len(), bins.counts.len() + 1);
		assert!(bins.edges.iter().all(|e| e.is_finite()));
		assert!(bins.edges.windows(2).all(|e| e[0] < e[1]));
		assert_eq!(bins.counts.iter().sum::<usize>(), values.len());
		let last = values[values.len() - 1];
		assert!(bins.edges[0] <= values[0] && last < bins.edges[bins.edges.len() - 1]);
		"bins".into()
	});
	only(
		&kinds,
		&[
			"bins",
			"gives more than 1000 bins",
			PAST,
			TOO_SMALL,
			TOO_WIDE,
		],
	);
	// what the review found: each had no end, or a panic
	assert!(Bins::new(vec![0.0, 5e307], None).is_ok());
	// 101 bins once, since each edge is rounded by itself
	let rounded = vec![-5e-324, 0.0, 0.0, 1.71e-321, 1.9809e-319];
	assert!(Bins::new(rounded, None).unwrap().counts.len() <= 100);
	for values in [vec![0.0, 1e308], vec![-8e307, -8e307, 8e307, 8e307]] {
		// the edge above the values is no f64
		assert_eq!(Bins::new(values, None).unwrap_err(), TOO_WIDE);
	}
	for (v, width) in [
		(1e40, 1.0),
		(-1e40, 1.0),
		(1e25, 0.123_456_789_012_345_67),
		(1e308, 1e200),
	] {
		let error = Bins::new(vec![v], Some(width)).unwrap_err();
		assert_eq!(error, TOO_SMALL, "{v} {width}");
	}
}

#[test]
fn ticks_of_every_size() {
	let mut cases = Vec::new();
	for [a, b] in pairs() {
		for domain in [Domain::bounds(a, b), Domain::log_bounds(a, b)] {
			let Ok(domain) = domain else { continue };
			cases.extend(SIZES.map(|step| (domain, Step::exact(step))));
			cases.push((domain, Step::nearest(domain.span())));
		}
	}
	let kinds = timed(cases, |(domain, step)| {
		let ticks = match step.ticks(*domain) {
			Ok(ticks) => ticks,
			Err(e) => return e,
		};
		assert!(ticks.len() <= MAX_TICKS);
		assert!(ticks.windows(2).all(|t| t[0].value < t[1].value));
		for t in &ticks {
			assert!((domain.low..=domain.high).contains(&t.value));
			let read: f64 = t.label.replace(',', "").parse().unwrap();
			assert_eq!(read, t.value, "{}", t.label);
		}
		"ticks".into()
	});
	only(&kinds, &["ticks", "gives more than 1000 ticks"]);
}

/// What a mark has beside its two columns.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Extra {
	Nothing,
	Errors,
	From,
	Trend,
}
fn figure(kind: Kind, log: bool, extra: Extra, [a, b]: [f64; 2]) -> Chart {
	let numbers = |name: &str, list: &[f64]| Column {
		name: name.into(),
		values: Values::Numbers(list.iter().map(|v| Some(*v)).collect()),
	};
	let names = Column {
		name: "x".into(),
		values: Values::Strings(["a", "a", "b", "b"].map(|v| Some(v.into())).to_vec()),
	};
	// one bar for each category
	let bar = matches!(kind, Kind::Bar { .. });
	let mut data = match kind {
		Kind::Bar { .. } | Kind::Waterfall { .. } => vec![
			Column {
				name: "x".into(),
				values: Values::Strings(["a", "b"].map(|v| Some(v.into())).to_vec()),
			},
			numbers("y", &[a, b]),
		],
		Kind::Heatmap { .. } => {
			let upper = Column {
				name: "y".into(),
				values: Values::Strings(["c", "d", "c", "d"].map(|v| Some(v.into())).to_vec()),
			};
			vec![names, upper, numbers("v", &[a, b, b, a])]
		}
		Kind::Box { .. } | Kind::Violin { .. } => vec![names, numbers("y", &[a, b, b, a])],
		Kind::Bubble { .. } => vec![
			numbers("x", &[1.0, 2.0, 3.0, 4.0]),
			numbers("y", &[a, a, b, b]),
			numbers("v", &[b, a, a, b]),
		],
		Kind::Area { .. } => vec![
			numbers("x", &[a.min(b), a.max(b)]),
			numbers("y", &[a.abs(), b.abs()]),
		],
		Kind::Radar { .. } | Kind::Parallel => vec![
			numbers("x", &[a, b]),
			numbers("y", &[b, a]),
			numbers("z", &[a, a]),
		],
		Kind::Dial { .. } => vec![
			Column {
				name: "x".into(),
				values: Values::Strings(["a", "b"].map(|v| Some(v.into())).to_vec()),
			},
			numbers("y", &[a.abs().min(b.abs()), b.abs()]),
			numbers("m", &[a.abs().max(b.abs()), b.abs()]),
		],
		Kind::Pie { .. } | Kind::Funnel { .. } => vec![
			Column {
				name: "x".into(),
				values: Values::Strings(["a", "b"].map(|v| Some(v.into())).to_vec()),
			},
			numbers("y", &[a.abs().max(b.abs()), a.abs().min(b.abs())]),
		],
		Kind::Candle => vec![
			numbers("x", &[a.min(b), a.max(b)]),
			numbers("y", &[a.max(b), a.max(b)]),
			numbers("v", &[a.min(b), a.min(b)]),
			numbers("o", &[a, b]),
			numbers("c", &[b, b]),
		],
		Kind::Band => vec![
			numbers("x", &[a.min(b), a.max(b)]),
			numbers("y", &[a.max(b), a.max(b)]),
			numbers("v", &[a.min(b), a.max(b)]),
		],
		_ => vec![numbers("x", &[a, a, b, b]), numbers("y", &[b, a, a, b])],
	};
	let colored = matches!(kind, Kind::Heatmap { .. } | Kind::Bubble { .. });
	if extra == Extra::From {
		data.push(numbers("from", &[b, a]));
	}
	if extra == Extra::Errors {
		let rows = data[0].values.len();
		data.push(numbers("low", &vec![a.min(b); rows]));
		data.push(numbers("high", &vec![a.max(b); rows]));
	}
	let scale = if log { Scale::Log } else { Scale::Linear };
	let axis = Axis {
		scale: (!matches!(kind, Kind::Heatmap { .. })).then_some(scale),
		bounds: (bar && log && extra != Extra::From).then_some((a, b)),
		..Axis::default()
	};
	let wide = matches!(kind, Kind::Radar { .. } | Kind::Parallel);
	let mut chart = Chart {
		x: 0.0,
		y: 0.0,
		width: 500.0,
		height: 300.0,
		data,
		figure: vec![
			Part::Mark(Mark {
				kind,
				x: "x".into(),
				y: "y".into(),
				series: None,
				value: colored.then(|| "v".into()),
				size: matches!(kind, Kind::Bubble { .. }).then(|| "v".into()),
				error: (extra == Extra::Errors)
					.then(|| Reach::Between("low".into(), "high".into())),
				from: (extra == Extra::From).then(|| "from".into()),
				every: None,
				totals: Vec::new(),
				lower: matches!(kind, Kind::Band | Kind::Candle).then(|| "v".into()),
				middle: matches!(kind, Kind::Band).then(|| "y".into()),
				body: matches!(kind, Kind::Candle).then(|| ("o".into(), "c".into())),
				names: None,
				trend: extra == Extra::Trend,
				columns: if wide {
					["x", "y", "z"].map(String::from).to_vec()
				} else {
					Vec::new()
				},
				maximum: matches!(kind, Kind::Dial { .. }).then(|| "m".into()),
			}),
			Part::YAxis(axis),
		],
	};
	let round = matches!(
		kind,
		Kind::Pie { .. } | Kind::Funnel { .. } | Kind::Dial { .. }
	);
	if wide || round {
		chart.figure.truncate(1);
	}
	chart
}

#[test]
fn charts_of_every_size() {
	let mut cases = Vec::new();
	for pair in pairs() {
		for (kind, scales) in [
			(Kind::Histogram { bin_width: None }, &[false][..]),
			(Kind::Scatter { point_size: 2.0 }, &[false, true]),
			(Kind::Hexbin { radius: 10.0 }, &[false]),
			(Kind::Band, &[false, true]),
			(Kind::Candle, &[false, true]),
			(Kind::Area { percent: false }, &[false]),
			(Kind::Parallel, &[false]),
			(
				Kind::Dial {
					inside: Some(3),
					percent: true,
				},
				&[false],
			),
			(Kind::Radar { bounds: None }, &[false]),
			(
				Kind::Radar {
					bounds: Some((pair[0].min(pair[1]), pair[0].max(pair[1]))),
				},
				&[false],
			),
			(
				Kind::Funnel {
					inside: Some(3),
					percent: true,
				},
				&[false],
			),
			(
				Kind::Pie {
					inside: Some(3),
					percent: false,
				},
				&[false],
			),
			(
				Kind::Pie {
					inside: Some(3),
					percent: true,
				},
				&[false],
			),
			(Kind::Area { percent: true }, &[false]),
			(Kind::Bubble { point_size: 1.0 }, &[false, true]),
			(Kind::Heatmap { middle: None }, &[false]),
			(
				Kind::Waterfall {
					bar_width: 0.9,
					category_gap: 0.0,
					labels: Some(3),
				},
				&[false],
			),
			(
				Kind::Heatmap {
					middle: Some(Middle::Zero),
				},
				&[false],
			),
			(
				Kind::Box {
					bar_width: 0.6,
					category_gap: 0.0,
				},
				&[false, true],
			),
			(
				Kind::Violin {
					bar_width: 0.8,
					category_gap: 0.0,
				},
				&[false],
			),
			(
				Kind::Bar {
					stacked: false,
					inside: None,
					percent: false,
					bar_width: 0.9,
					category_gap: 0.0,
					labels: Some(3),
				},
				&[false, true],
			),
		] {
			cases.extend(scales.iter().map(|log| (kind, *log, Extra::Nothing, pair)));
			if matches!(kind, Kind::Scatter { .. } | Kind::Bar { .. }) {
				cases.extend(scales.iter().map(|log| (kind, *log, Extra::Errors, pair)));
			}
			if matches!(kind, Kind::Scatter { .. }) {
				cases.extend(scales.iter().map(|log| (kind, *log, Extra::Trend, pair)));
			}
			if matches!(kind, Kind::Bar { .. }) {
				cases.extend(scales.iter().map(|log| (kind, *log, Extra::From, pair)));
			}
		}
	}
	let kinds = timed(cases, |(kind, log, extra, pair)| {
		let white = Color::parse("#ffffff").unwrap();
		let page = Page {
			width: 500.0,
			height: 300.0,
			background: white,
			fonts: vec![],
			items: vec![Item::Chart(Box::new(figure(*kind, *log, *extra, *pair)))],
		};
		let finite = |text: &str| {
			!["inf", "NaN", "nan"].iter().any(|w| {
				text.split(|c: char| !c.is_ascii_alphanumeric())
					.any(|part| part == *w)
			})
		};
		match crate::svg(&page) {
			Ok(svg) => {
				assert!(finite(&svg), "{svg}");
				"drawn".into()
			}
			Err(e) => {
				assert!(finite(&e.message), "{}", e.message);
				"refused".into()
			}
		}
	});
	only(&kinds, &["drawn", "refused"]);
	assert!(kinds["drawn"] > 2_000, "{kinds:?}");
}
