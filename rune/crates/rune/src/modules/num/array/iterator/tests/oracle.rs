//! Reproduce the frozen ADR 0448 stock VM stream before testing either checked path.
use super::*;
use std::{collections::BTreeSet, fmt::Write, format, vec::Vec as Rows};

fn bits(v: f64, raw: bool) -> u64 {
	if !raw && v.is_nan() {
		0x7ff8000000000000
	} else {
		v.to_bits()
	}
}

pub(crate) fn generate() -> (String, String, Rows<u8>) {
	let mut outputs = Rows::with_capacity(622_163_280);
	let mut index = String::new();
	let mut sources = String::new();
	let mut lengths = BTreeSet::from([
		0usize, 1, 2, 7, 8, 9, 999999, 1000000, 1000001, 1048575, 1048576, 1048577,
	]);
	for n in [1024, 4096, 8192, 12288, 16384, 32768, 65536, 131072, 262144] {
		lengths.extend([n - 1, n, n + 1]);
	}
	let mut offset = 0;
	let chains = [
		("identity","x.iter()"),
		("single","x.iter().map(|a| a * 0.5 + c)"),
		("dot","x.iter().zip(y.iter()).map(|(a,b)|a*b)"),
		("direct","x.iter().zip(y).map(|(a,b)|a*b+a)"),
		("self","x.iter().zip(x.iter()).map(|(a,b)|a*b)"),
		("compound","x.iter().zip(y.iter()).map(|(a,b)|a*b+0.5*a-b)"),
		("two","x.iter().map(|a|a+c).map(|v|v*v)"),
		("three","x.iter().map(|a|a*0.5).map(|v|v-c).map(|v|-v)"),
		("four","x.iter().zip(y).map(|(a,b)|a/b).map(|v|-v).map(|v|v*c).map(|v|v+v)"),
		("limits","x.iter().map(|v|v+c+d+e+f+g+h+i+j).map(|v|v-c-d-e-f-g-h-i-j).map(|v|v+c+d+e+f+g+h+i+j).map(|v|v-c-d-e-f-g-h-i-j)"),
	];
	for (name, chain) in chains {
		let text=format!("pub fn main(x,y){{let c=0.75;let d=1.5;let e=2.0;let f=3.0;let g=4.0;let h=5.0;let i=6.0;let j=7.0;({chain}.sum(),{chain}.collect())}}");
		writeln!(sources, "{name}\t{text}").unwrap();
		let mut vm = stock(&text);
		for &n in &lengths {
			for pattern in 0..3 {
				if pattern > 0 && n > 4097 {
					continue;
				}
				let xs = [
					1e16,
					1.,
					-1e16,
					1.,
					-0.,
					0.,
					f64::from_bits(1),
					-7.25,
					4.0,
					1.0000000000000002,
				];
				let ys = [
					-0.5,
					0.25,
					1.5,
					-1.,
					0.,
					-0.,
					3.,
					-2.5,
					7.,
					-1.0000000000000002,
				];
				let special = [
					-0.,
					0.,
					f64::NEG_INFINITY,
					f64::INFINITY,
					f64::from_bits(0x7ff8000000000042),
					f64::from_bits(0xfff0000000000013),
					f64::from_bits(1),
					-f64::from_bits(1),
					-1.,
					1.,
				];
				let x = (0..n)
					.map(|i| match pattern {
						0 => xs[i % 10],
						1 => special[i % 10],
						_ => -0.,
					})
					.collect::<Rows<_>>();
				let y = (0..n)
					.map(|i| {
						if pattern == 1 {
							special[(i + 3) % 10]
						} else {
							ys[i % 10]
						}
					})
					.collect::<Rows<_>>();
				let result = vm.call(["main"], (array(&x), array(&y))).unwrap();
				let (s, a): (f64, Value) = crate::from_value(result).unwrap();
				let guard = a.borrow_ref::<Array>().unwrap();
				let values = input(&guard, RECEIVER).unwrap();
				assert_eq!(values.len(), n);
				use crate::packed_array::reduction_reference::reference;
				same(s, reference(values, None));
				match name {
					"identity" => {
						same(s, reference(&x, None));
						assert!(values
							.iter()
							.zip(&x)
							.all(|(a, b)| a.to_bits() == b.to_bits()));
					}
					"dot" => same(s, reference(&x, Some(&y))),
					"self" => same(s, reference(&x, Some(&x))),
					_ => {}
				}
				writeln!(
					index,
					"{name}\t{n}\t{pattern}\t{:016x}\t{offset}",
					bits(s, false)
				)
				.unwrap();
				for &v in values {
					outputs.extend_from_slice(&bits(v, name == "identity").to_le_bytes());
				}
				offset += n * 8;
			}
		}
	}
	(sources, index, outputs)
}
