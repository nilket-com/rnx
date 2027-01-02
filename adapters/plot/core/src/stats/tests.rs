//! ADR 0508, Control 5.
use super::*;

/// `boxplot_stats` of matplotlib 3.11.2 with numpy 2.5.5.
#[test]
fn summaries_equal_those_of_matplotlib() {
	let cases: [(&[f64], [f64; 5], &[f64]); 6] = [
		(&[3.0], [3.0, 3.0, 3.0, 3.0, 3.0], &[]),
		(&[2.0, 1.0], [1.0, 1.25, 1.5, 1.75, 2.0], &[]),
		(&[4.0, 1.0, 3.0, 2.0], [1.0, 1.75, 2.5, 3.25, 4.0], &[]),
		(
			&[1.0, 2.0, 3.0, 4.0, 100.0],
			[1.0, 2.0, 3.0, 4.0, 4.0],
			&[100.0],
		),
		(
			&[
				-50.0, 1.0, 2.0, 2.0, 3.0, 4.0, 4.0, 5.0, 6.0, 7.0, 30.0, 31.0,
			],
			[1.0, 2.0, 4.0, 6.25, 7.0],
			&[-50.0, 30.0, 31.0],
		),
		(
			&[2.0, 2.0, 2.0, 2.0, 9.0],
			[2.0, 2.0, 2.0, 2.0, 2.0],
			&[9.0],
		),
	];
	for (values, [low, q1, q2, q3, high], outliers) in cases {
		let want = Summary {
			low,
			quartiles: [q1, q2, q3],
			high,
			outliers: outliers.to_vec(),
		};
		assert_eq!(Summary::new(values.to_vec()), Some(want));
	}
	assert_eq!(Summary::new(vec![]), None);
	let wide = Summary::new(vec![-f64::MAX, f64::MAX]).unwrap();
	assert!(wide.quartiles.iter().all(|q| q.is_finite()));
}

#[test]
fn equal_values_are_their_own_quartiles() {
	for v in [
		f64::from_bits(1),
		f64::from_bits(3),
		-f64::MAX,
		f64::MAX,
		0.1,
	] {
		for n in 1..=5 {
			let summary = Summary::new(vec![v; n]).unwrap();
			assert_eq!(summary.quartiles, [v; 3], "{n} times {v:e}");
			assert_eq!((summary.low, summary.high), (v, v));
			assert_eq!(summary.outliers, []);
		}
	}
}

fn random(seed: u64) -> impl FnMut() -> f64 {
	let mut state = seed;
	move || {
		state = state
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1);
		(state >> 11) as f64 / (1u64 << 53) as f64
	}
}

#[test]
fn bins_have_exact_edges() {
	let of = |v: &[f64], width| Bins::new(v.to_vec(), Some(width)).unwrap();
	// 0.3 / 0.1 is below 3, and the value 0.3 is in the bin that starts there
	let bins = of(&[0.0, 0.1, 0.25, 0.3], 0.1);
	assert_eq!(bins.edges, [0.0, 0.1, 0.2, 0.3, 0.4]);
	assert_eq!(bins.counts, [1, 1, 1, 1]);
	let bins = of(&[-3.0, -0.5, 0.0, 4.0], 2.0);
	assert_eq!(bins.edges, [-4.0, -2.0, 0.0, 2.0, 4.0, 6.0]);
	assert_eq!(bins.counts, [1, 1, 1, 0, 1]);
	assert_eq!(of(&[7.0, 7.0], 5.0).counts, [2]);
	assert_eq!(Bins::new(vec![], None).unwrap().counts, [0]);
	assert_eq!(
		Bins::new(vec![5.0; 9], None)
			.unwrap()
			.counts
			.iter()
			.sum::<usize>(),
		9
	);
	assert_eq!(of(&[0.0, 999.0], 1.0).counts.len(), MAX_BINS);
	assert!(Bins::new(vec![0.0, 1000.0], Some(1.0)).is_err());
	assert!(Bins::new(vec![1e18], Some(1.0)).is_err());
	assert!(Bins::new(vec![-f64::MAX, f64::MAX], None).is_err());
	assert!(Bins::new(vec![f64::MAX], None).is_err());
}

#[test]
fn every_value_is_in_one_bin() {
	let mut next = random(3);
	for i in 0..1_000 {
		let scale = 10f64.powf(next() * 40.0 - 20.0);
		let n = 1 + (next() * 300.0) as usize;
		let values: Vec<f64> = (0..n)
			.map(|_| match i % 3 {
				0 => (next() - 0.5) * scale,
				1 => (next() * 6.0).floor() * scale,
				// a few values far away
				_ => scale / (next() + 1e-4),
			})
			.collect();
		let bins = Bins::new(values.clone(), None).unwrap();
		assert_eq!(bins.edges.len(), bins.counts.len() + 1);
		assert!(bins.counts.len() <= 101, "{}", bins.counts.len());
		assert!(bins.edges.windows(2).all(|e| e[0] < e[1]));
		for (edges, count) in bins.edges.windows(2).zip(&bins.counts) {
			let inside = values.iter().filter(|v| edges[0] <= **v && **v < edges[1]);
			assert_eq!(inside.count(), *count);
		}
		assert_eq!(bins.counts.iter().sum::<usize>(), n);
	}
}

#[test]
fn moments_are_counted_in_periods() {
	use crate::calendar::{Calendar, Every};
	let zone = jiff::tz::TimeZone::get("Europe/Paris").unwrap();
	let calendar = Calendar::new(zone);
	let low = 1_798_000_000_123.0;
	let mut next = random(4);
	for i in 0..300 {
		let span = 10f64.powf(next() * 13.0);
		let n = 1 + (next() * 300.0) as usize;
		let values: Vec<f64> = (0..n).map(|_| low + next() * span).collect();
		let (bins, every) = Bins::moments(values.clone(), &calendar, None).unwrap();
		assert!(bins.counts.len() <= 100, "{i}: {}", bins.counts.len());
		for (edges, count) in bins.edges.windows(2).zip(&bins.counts) {
			let inside = values.iter().filter(|v| edges[0] <= **v && **v < edges[1]);
			assert_eq!(inside.count(), *count, "{i}");
			let period = calendar.period(every, edges[0] as i64).unwrap();
			assert_eq!((period.0 as f64, period.1 as f64), (edges[0], edges[1]));
		}
		assert!(bins.counts[0] > 0 && *bins.counts.last().unwrap() > 0);
		assert_eq!(bins.counts.iter().sum::<usize>(), n);
	}
	let of = |values: &[f64], every: &str| {
		let every = Every::period(every).unwrap();
		Bins::moments(values.to_vec(), &calendar, Some(every)).map(|b| b.0.counts.len())
	};
	let day = crate::calendar::DAY;
	// twice the range of the middle half by the cube root of their number:
	// 37 days, 2 days and 18 hours
	for (n, span, period) in [
		(1000, 365.0, "1 month"),
		(1000, 20.0, "2 days"),
		(64, 3.0, "1 day"),
	] {
		let values = (0..n).map(|i| low + f64::from(i) / f64::from(n) * span * day);
		let found = Bins::moments(values.collect(), &calendar, None).unwrap().1;
		assert_eq!(found, Every::period(period).unwrap());
	}
	// close together, now and where the calendar ends
	for (at, by) in [
		(1_798_761_600_000.0, 1.0),
		(1_798_761_600_000.0, 100.0),
		(253_244_448_000_000.0, 100.0),
		(-377_600_000_000_000.0, 300.0),
	] {
		let (bins, every) = Bins::moments(vec![at, at + by], &calendar, None).unwrap();
		assert_eq!(every.unit, crate::calendar::Unit::Millisecond, "{by}");
		assert!(bins.counts.len() > 1, "{by}");
	}
	// at most a thousand, and a moment on an edge begins a bin
	let first = calendar
		.period(Every::period("1 day").unwrap(), low as i64)
		.unwrap()
		.0 as f64;
	assert_eq!(of(&[first, first + 20.0 * day - 1.0], "1 day"), Ok(20));
	assert_eq!(of(&[first, first + 20.0 * day], "1 day"), Ok(21));
	assert_eq!(of(&[low, low + 998.0 * 60_000.0], "1 minute"), Ok(999));
	assert!(
		of(&[low, low + 1001.0 * 60_000.0], "1 minute")
			.unwrap_err()
			.contains("1000 bins")
	);
	assert!(of(&[crate::calendar::LAST], "1 year").is_err());
	// one moment alone fills a day, and none shows an empty one
	let one = Bins::moments(vec![low], &calendar, None).unwrap().0;
	assert_eq!((one.edges[1] - one.edges[0], one.counts), (day, vec![1]));
	assert_eq!(
		Bins::moments(vec![], &calendar, None).unwrap().0.counts,
		[0]
	);
}

/// The values of a group, and densities at some of its places.
type Case<'a> = (&'a [f64], &'a [(f64, f64)]);

/// The formula of Toron's `exec/density.rs` at ket 7cdf5e6d, with exact
/// quantiles, as Python computes it. Toron gives the last group no curve.
#[test]
fn densities_equal_those_of_the_formula() {
	let mut last = vec![2.0; 12];
	last.push(9.0);
	let cases: [Case; 3] = [
		(
			&[4.0, 1.0, 3.0, 2.0, 10.0],
			&[
				(1.0, 0.1412358215409152),
				(3.0, 0.18890334413801108),
				(10.0, 0.08250371581754709),
			],
		),
		(
			&[2.0, 9.0, 2.0, 1.0, 2.0, 2.0],
			&[
				(1.0, 0.2289957779365432),
				(2.0, 0.3112680829065174),
				(9.0, 0.06773843691492373),
			],
		),
		(
			&last,
			&[(2.0, 0.3663943853179707), (9.0, 0.03053286545382827)],
		),
	];
	for (values, want) in cases {
		for unit in [1.0, 10.0, 1e300] {
			let got = Density::new(values.to_vec(), unit).unwrap();
			assert!(got.curve.windows(2).all(|p| p[0].0 <= p[1].0));
			let places = got.curve.iter().map(|p| p.0);
			assert_eq!(places.clone().next(), want.first().map(|p| p.0));
			assert_eq!(places.clone().next_back(), want.last().map(|p| p.0));
			assert!(places.clone().any(|p| p == got.median));
			for (place, density) in want {
				let found = got.curve.iter().find(|p| p.0 == *place).unwrap().1;
				assert!((found / unit / density - 1.0).abs() < 1e-9, "{found:e}");
			}
		}
	}
}

#[test]
fn a_density_is_there_for_every_group_with_a_spread() {
	assert_eq!(Density::new(vec![], 1.0), None);
	for v in [0.0, 5.0, -f64::MAX, f64::from_bits(1)] {
		for n in 1..4 {
			let got = Density::new(vec![v; n], v.abs()).unwrap();
			assert_eq!((got.median, got.curve.len()), (v, 0));
		}
	}
	// values that are equal beside those of another group
	for unit in [1.0, 1e10] {
		let got = Density::new(vec![1e-320, 2e-320], unit).unwrap();
		assert_eq!((got.at_median, got.curve.len()), (0.0, 0));
	}
	for values in [
		vec![-f64::MAX, f64::MAX],
		vec![0.0, f64::from_bits(1)],
		vec![1.0, 1.0f64.next_up()],
		vec![0.0, 1.0, 1e9],
	] {
		let unit = values.iter().map(|v| v.abs()).fold(0.0, f64::max);
		let got = Density::new(values.clone(), unit).unwrap();
		assert!((129..=1025).contains(&got.curve.len()), "{values:?}");
		assert!(got.curve.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
		assert!(got.at_median > 0.0 && got.at_median <= got.peak());
	}
}
