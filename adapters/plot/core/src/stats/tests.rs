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
