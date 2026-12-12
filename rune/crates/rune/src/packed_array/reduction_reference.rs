//! Scalar oracle for the public reduction order. Independent of production kernels.

const CHUNK: usize = 4096;

fn combine(chunks: &[f64]) -> f64 {
	match chunks {
		[] => 0.0,
		[only] => *only,
		_ => {
			let split = (chunks.len() - 1).ilog2();
			let (left, right) = chunks.split_at(1 << split);
			combine(left) + combine(right)
		}
	}
}

fn pairs([a, b, c, d, e, f, g, h]: [f64; 8]) -> f64 {
	((a + b) + (c + d)) + ((e + f) + (g + h))
}

pub(crate) fn reference(x: &[f64], y: Option<&[f64]>) -> f64 {
	if let Some(y) = y {
		assert_eq!(x.len(), y.len());
	}
	let mut chunks = std::vec::Vec::new();
	for (number, chunk) in x.chunks(CHUNK).enumerate() {
		let mut lanes = [-0.0; 8];
		for (j, &value) in chunk.iter().enumerate() {
			let term = match y {
				None => value,
				Some(y) => value * y[number * CHUNK + j],
			};
			lanes[j % 8] += term;
		}
		chunks.push(pairs(lanes));
	}
	combine(&chunks)
}

#[test]
fn reduction_order_rejects_regrouping_and_contraction() {
	let example = [1e16, 1.0, -1e16, 1.0];
	let ones = [1.0; 4];
	let ordered = example.iter().fold(0.0_f64, |total, value| total + value);
	assert_eq!(ordered, 1.0);
	for rhs in [None, Some(ones.as_slice())] {
		assert_eq!(reference(&example, rhs).to_bits(), 0);
	}
	// Plant a cross-lane pairing instead of adjacent pairs.
	let [a, b, c, d] = example;
	assert_ne!((a + c) + (b + d), reference(&example, None));

	let mut x = std::vec![0.0; 4 * CHUNK];
	for (chunk, value) in x.chunks_mut(CHUNK).zip(example) {
		chunk[0] = value;
	}
	let left_fold = x
		.chunks(CHUNK)
		.map(|chunk| reference(chunk, None))
		.fold(0.0, |sum, next| sum + next);
	assert_eq!(left_fold, 1.0);
	assert_eq!(reference(&x, None).to_bits(), 0);
	x.push(1.0);
	assert_eq!(reference(&x, None), 1.0);

	let wrong_seed = pairs([0.0 + -0.0; 8]);
	assert_eq!(wrong_seed.to_bits(), 0);
	assert_eq!(reference(&[-0.0; 8], None).to_bits(), (-0.0_f64).to_bits());
	assert_eq!(reference(&[], None).to_bits(), 0);
	assert_eq!(reference(&[], Some(&[])).to_bits(), 0);

	let mut x = [0.0; 9];
	let mut y = [1.0; 9];
	x[0] = -1.0;
	let delta = 1.0_f64 / 134_217_728.0;
	x[8] = 1.0 + delta;
	y[8] = 1.0 - delta;
	let contracted = x[8].mul_add(y[8], x[0]);
	assert_eq!(contracted, -delta * delta);
	assert_eq!(reference(&x, Some(&y)).to_bits(), 0);
}
