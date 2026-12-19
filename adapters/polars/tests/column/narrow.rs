//! Cross the physical boundary in the core, the joined worker and the script API.
use super::{options, prepare, script};
use crate::{
	morsels::{Scan, compile, opt, reference},
	narrow_probe::{KINDS, fixture, integers, range},
};
use ColumnType::*;
use polars::prelude::{NamedFrom, Series};
use rnx::{
	column::{self as host, Kernel, Limits, Mode},
	rune::{Hash, execution::column::*},
};
use rnx_polars::column::{self, Error};

const ABS: &str = "pub fn map(x) { if x < 0 { -x } else { x } }";
const ID: &str = "pub fn map(x) { x }";

#[test]
fn typed_range_answers() {
	let program = compile(ID);
	let fun = program.function(Hash::type_hash(["map"])).unwrap();
	let wide = PreparedColumn::prepare(&program, fun, &[I64], I64, Limits::default()).unwrap();
	for ty in KINDS {
		let make = |out| PreparedColumn::prepare(&program, fun, &[ty], out, Limits::default());
		let p = make(I64).unwrap();
		assert!(p.matches(&program, fun) && wide.matches(&program, fun));
		assert_ne!(p.input_types(), wide.input_types());
		assert_eq!(p.output_type(), I64);
		for bad in [ty, F64, Bool] {
			assert_eq!(make(bad).unwrap_err(), ColumnRefusal::Type);
		}
		for n in [0, 3] {
			let (lo, hi) = range(ty);
			let owner = integers(ty, [lo, 0, hi].into_iter(), None);
			let (values, valid) = owner.parts(0, n).unwrap();
			let chunks = [ColumnChunk::new(values, valid).unwrap()];
			for wrong in KINDS.into_iter().chain([I64]).filter(|&t| t != ty) {
				assert!(matches!(
					Column::new(wrong, &chunks),
					Err(ColumnRefusal::Type)
				));
			}
			let col = Column::new(ty, &chunks).unwrap();
			assert!(matches!(
				wide.execute(&[col], opt(n), || panic!()),
				ColumnOutcome::Replay {
					reason: ColumnRefusal::Type,
					fault: None
				}
			));
		}
		for pred in [false, true] {
			for split in [false, true] {
				for masked in [false, true] {
					let (x, p) = fixture(ty, pred, false, split, masked, 8209);
					let (y, q) = fixture(ty, pred, true, split, masked, 8209);
					let expect = reference(&y, &q);
					let twin = Scan::default()
						.call::<true>(&y, &q, 0, 8209, 8226, || false)
						.unwrap();
					let whole = Scan::default()
						.call::<true>(&x, &p, 0, 8209, 8226, || false)
						.unwrap();
					assert_eq!(whole.path, twin.path);
					for i in 0..8209 {
						assert_eq!(whole.array.row(i), expect.array.row(i));
					}
					let mut scan = Scan::default();
					let mut left = 8226;
					for a in (0..8209).step_by(1024) {
						let n = 1024.min(8209 - a);
						let o = scan.call::<true>(&x, &p, a, n, left, || false).unwrap();
						for i in 0..n {
							assert_eq!(o.array.row(i), expect.array.row(a + i))
						}
						left -= o.valid;
						assert_eq!(left, o.left);
					}
					assert_eq!(left, expect.left);
				}
			}
		}
	}
}

#[test]
fn failure_boundaries() {
	for ty in KINDS {
		let mut k = prepare(ID, &[ty], I64);
		let owner = integers(ty, (0..1025).map(|_| 1), None);
		let (values, validity) = owner.parts(0, 1025).unwrap();
		let chunks = [host::Chunk { values, validity }];
		let input = host::Input {
			ty,
			chunks: &chunks,
		};
		for (reason, invalid) in [
			("input type", host::Input { ty: I64, ..input }),
			(
				"chunk type",
				host::Input {
					ty,
					chunks: &[host::Chunk {
						values: ColumnSlice::I64(&[]),
						validity: None,
					}],
				},
			),
			(
				"validity length",
				host::Input {
					ty,
					chunks: &[host::Chunk {
						values,
						validity: Some(BitSlice::new(&[], 0, 0).unwrap()),
					}],
				},
			),
		] {
			let e = k
				.map(&[invalid], options(Mode::Auto), || panic!())
				.err()
				.unwrap();
			assert!(matches!(e.cause,host::Cause::Invalid(s) if s==reason));
			assert_eq!((e.remaining_work, k.last_path().attempts), (100000, 0));
		}
		for mode in [Mode::Reference, Mode::Portable, Mode::Auto] {
			for stop in [1, 2, 3] {
				let mut calls = 0;
				let e = k
					.map(&[input], options(mode), || {
						calls += 1;
						calls == stop
					})
					.err()
					.unwrap();
				assert!(matches!(e.cause, host::Cause::Canceled));
				assert_eq!(
					(e.remaining_work, k.last_path().replays),
					(
						100000 - usize::from(mode == Mode::Reference && stop == 3),
						0
					)
				);
			}
			let e = k
				.map(
					&[input],
					host::Options {
						work: 1024,
						..options(mode)
					},
					|| false,
				)
				.err()
				.unwrap();
			assert_eq!((e.row, e.remaining_work), (Some(1024), 0));
			assert!(matches!(e.cause, host::Cause::Core(_)));
		}
	}
}

fn reject(types: &[ColumnType], out: ColumnType, source: &str, entry: &str, reason: &str) {
	let error = Kernel::prepare(source, entry, types, out, Limits::default())
		.err()
		.unwrap();
	assert_eq!((error.row, error.remaining_work), (None, 0));
	let text = error.to_string();
	assert!(text.contains(reason), "{text}");
	let spell = |t: &ColumnType| format!("{t:?}").to_lowercase();
	let inputs: Vec<_> = types.iter().map(spell).collect();
	let output = spell(&out);
	let actual = script(&format!(
		r#"pub fn main() {{ match polars::column_kernel({source:?},{entry:?},{inputs:?},{output:?}) {{ Ok(_) => "unexpected admission", Err(e) => e }} }}"#
	));
	assert_eq!(actual, text);
}

fn check_events(_wide: bool, _core: usize) {
	// Check the synchronous operation in the isolated build.
}

fn positive() {
	let mut k = prepare(ABS, &[I64], I64);
	assert!(k.row_charge().is_none());
	let input = Series::new("x".into(), [-3i64, 0, 4]);
	for reuse in [false, true] {
		if reuse {
			k = prepare(ABS, &[I64], I64);
		}
		let answer = apply(&mut k, &input, reuse, Mode::Auto);
		assert_eq!(answer.i64().unwrap().cont_slice().unwrap(), [3, 0, 4]);
		assert_eq!(k.last_path().attempts, 0);
		check_events(true, 0);
		#[cfg(feature = "test-support")]
		{
			let result = script_map(ABS, I64, input.clone(), reuse, 100000)
				.unwrap()
				.unwrap();
			assert_eq!(result.i64().unwrap().cont_slice().unwrap(), [3, 0, 4]);
			check_events(true, 0);
		}
	}
}
#[test]
fn joined_preparation_and_scalar_routing() {
	positive();
	for ty in KINDS {
		for (sig, out, src) in [
			(vec![ty], ty, ID),
			(vec![I64], ty, ID),
			(vec![ty], F64, ID),
			(vec![ty, F64], F64, "pub fn map(x,y) { x + y }"),
		] {
			reject(&sig, out, src, "map", "Refused(Type)");
		}
		for (sig, src) in [
			(vec![ty], ABS),
			(
				vec![I64, ty],
				"pub fn map(x,y) { if x < 0 { -x } else { x } }",
			),
			(
				vec![F64, ty],
				"pub fn map(x,y) { if x < 0.0 { 0.0 } else { x } }",
			),
		] {
			reject(&sig, I64, src, "map", "Refused(Unsupported)");
		}
		reject(&[ty], I64, ID, "absent", "MissingEntryHash");
		reject(
			&[ty],
			I64,
			"pub fn map(x,y) { x }",
			"map",
			"BadArgumentCount",
		);
		reject(
			&[ty],
			I64,
			"pub struct Empty; pub fn touch() { Empty }",
			"Empty",
			"MissingFunction",
		);
		// Exercise isolated preparation failures here.
		let mut k = prepare(ID, &[ty], I64);
		assert_eq!(k.input_types(), [ty]);
		assert_eq!(k.row_charge(), Some(1));
		let o = integers(ty, [1, 2, 3].into_iter(), None);
		let mut chunks = vec![
			host::Chunk {
				values: o.parts(0, 0).unwrap().0,
				validity: None
			};
			512
		];
		chunks.push(host::Chunk {
			values: o.parts(0, 3).unwrap().0,
			validity: None,
		});
		let inp = host::Input {
			ty,
			chunks: &chunks,
		};
		let extra = k.limits().bytes - k.retained_bytes() - 513 * size_of::<ColumnChunk>() - 263;
		for mode in [Mode::Reference, Mode::Auto, Mode::Portable] {
			let r = k
				.map(
					&[inp],
					host::Options {
						adapter_bytes: extra,
						..options(mode)
					},
					|| false,
				)
				.unwrap();
			assert!(matches!(r.values,ColumnValues::I64(v) if v==[1,2,3]));
			assert_eq!(r.remaining_work, 99997);
			let obs = k.last_path();
			let attempts = usize::from(mode != Mode::Reference);
			assert_eq!(
				(obs.attempts, obs.replays, obs.refusal),
				(
					attempts,
					attempts,
					(attempts == 1).then_some(ColumnRefusal::Memory)
				)
			);
			check_events(false, 3);
		}
	}
}
fn previous(n: usize) -> Series {
	Series::from_arrow(
		"prior".into(),
		Box::new(polars_arrow::array::PrimitiveArray::from_vec(vec![
			11.0f64;
			n
		])),
	)
	.unwrap()
}
fn apply(k: &mut Kernel, x: &Series, reuse: bool, mode: Mode) -> Series {
	if reuse {
		column::apply_reusing(k, &[x], options(mode), previous(x.len()), || false)
	} else {
		column::apply(k, &[x], options(mode), || false)
	}
	.unwrap()
	.series
}

#[cfg(feature = "test-support")]
fn script_map(
	source: &str,
	ty: ColumnType,
	x: Series,
	reuse: bool,
	work: usize,
) -> Result<Result<Series, String>, rnx::rune::runtime::VmError> {
	let method = if reuse {
		"map_reusing([x], y)"
	} else {
		"map([x])"
	};
	let input = format!("{ty:?}").to_lowercase();
	let mut vm = super::script_vm(&format!(
		r#"pub fn main(x,y) {{ let k=polars::column_kernel({source:?},"map",[{input:?}],"i64").unwrap(); k.{method} }}"#
	));
	let y = previous(x.len());
	let args = (column::fixture_value(x), column::fixture_value(y));
	let result = rnx::rune::runtime::budget::with(work, || vm.call(["main"], args)).call()?;
	Ok(rnx::rune::from_value::<Result<_, String>>(result)
		.unwrap()
		.map(column::fixture_result))
}
fn series(ty: ColumnType, n: usize, null: bool) -> Series {
	use crate::morsels::Owner;
	let (lo, hi) = range(ty);
	let o = integers(
		ty,
		(0..n + 2).map(|i| [hi, lo, 0][i % 3]),
		null.then(|| (0..n + 2).map(|_| false).collect()),
	);
	let a: Box<dyn polars_arrow::array::Array> = match o {
		Owner::I8(a) => Box::new(a),
		Owner::I16(a) => Box::new(a),
		Owner::I32(a) => Box::new(a),
		Owner::U8(a) => Box::new(a),
		Owner::U16(a) => Box::new(a),
		Owner::U32(a) => Box::new(a),
		_ => unreachable!(),
	};
	Series::from_arrow("n".into(), a).unwrap().slice(1, n)
}
#[test]
fn borrowed_series_and_reuse() {
	crate::narrow_probe::offline();
	crate::observe_narrow::controls(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.parent()
			.unwrap()
			.parent()
			.unwrap(),
	);
	for ty in KINDS {
		let (lo, hi) = range(ty);
		let mut k = prepare(ID, &[ty], I64);
		let wrong = previous(3);
		assert!(matches!(
			column::apply(&mut k, &[&wrong], options(Mode::Auto), || false),
			Err(Error::Invalid(_))
		));
		assert_eq!(k.last_path().attempts, 0);
		for reuse in [false, true] {
			for (n, null) in [(0, false), (3, true), (3, false)] {
				let x = series(ty, n, null);
				let expected: Vec<_> = (0..n).map(|i| (!null).then_some([lo, 0, hi][i])).collect();
				for mode in [Mode::Reference, Mode::Auto, Mode::Portable] {
					let r = apply(&mut k, &x, reuse, mode);
					assert_eq!(r.i64().unwrap().iter().collect::<Vec<_>>(), expected);
					check_events(
						false,
						if mode == Mode::Reference && !null {
							n
						} else {
							0
						},
					);
				}
				#[cfg(feature = "test-support")]
				{
					let r = script_map(ID, ty, x.clone(), reuse, 100000)
						.unwrap()
						.unwrap();
					assert_eq!(r.i64().unwrap().iter().collect::<Vec<_>>(), expected);
					check_events(false, 0);
				}
				let mut unused = prepare("pub fn map(x,d) { d }", &[ty, F64], F64);
				let y = previous(n);
				for shared in [false, true] {
					let prior = previous(n);
					let keep = shared.then(|| prior.clone());
					let result = column::apply_reusing(
						&mut unused,
						&[&x, &y],
						options(Mode::Auto),
						prior,
						|| false,
					)
					.unwrap();
					assert_eq!(result.series.null_count(), if null { n } else { 0 });
					assert!(
						result
							.series
							.f64()
							.unwrap()
							.iter()
							.all(|v| v == (!null).then_some(11.))
					);
					if let Some(retained) = keep {
						assert_eq!(retained.null_count(), 0);
					}
				}
			}
			#[cfg(feature = "test-support")]
			{
				let x = series(ty, 8192, false);
				assert!(
					script_map(ID, ty, x, reuse, 200)
						.unwrap_err()
						.is_budget_exhausted()
				);
				check_events(false, usize::MAX);
				if ty == U32 {
					assert!(
						script_map(
							"pub fn map(x) { x * x }",
							ty,
							series(ty, 3, false),
							reuse,
							100000
						)
						.unwrap()
						.is_err()
					);
					check_events(false, 3);
				}
			}
		}
	}
}
