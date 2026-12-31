use super::sum_if::{cases, freeze, mixed, predicate};
use super::*;

#[test]
fn stock_values() {
	let mut programs = std::collections::BTreeMap::new();
	cases(|_, xs, op, rev, t| {
		let vm = programs.entry((String::from(op), rev)).or_insert_with(|| {
			stock(&format!(
				"pub fn main(x,t){{x.iter().sum_if(|a|{})}}",
				predicate(op, rev, "t")
			))
		});
		let (expected, _) = sum_if::reference(xs, op, rev, t);
		same(float(&vm.call(["main"], (array(xs), t)).unwrap()), expected);
	});
}

#[test]
fn equivalence() {
	for chain in [
		"x.iter()",
		"x.iter().map(|v|v+0.25)",
		"x.iter().zip(x).map(|(a,b)|a*b)",
	] {
		let mut vm=stock(&format!("pub fn main(x){{{chain}.sum_if(|_|true)}} pub fn plain(x){{{chain}.sum()}} pub fn pos(x){{{chain}.sum_if(|a|a>=0.0)}} pub fn appended(x){{{chain}.map(|a|if a>=0.0 {{a}} else {{-0.0}}).sum()}}"));
		for xs in [
			sum_if::pattern("irregular", 4097),
			sum_if::pattern("special", 33),
			std::vec![-0.;9],
		] {
			let x = array(&xs);
			for (left, right) in [("main", "plain"), ("pos", "appended")] {
				same(
					float(&vm.call([left], (x.clone(),)).unwrap()),
					float(&vm.call([right], (x.clone(),)).unwrap()),
				);
			}
		}
	}
}

fn checked(text: &str, expected: &str) {
	run_case(text, expected, true, &[]);
}

fn run_case(text: &str, expected: &str, fused: bool, trace: &[f64]) {
	use crate::execution::{
		execute::Executor,
		frontend,
		heap::{Limits, Store},
		value::{Scalar, Type},
	};
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	let (p, _) = frontend::compile_file(
		&mut sources,
		&Context::with_default_modules().unwrap(),
		&mut crate::Diagnostics::new(),
		1,
	)
	.unwrap_or_else(|e| panic!("{text} {e:?}"));
	let f = p.function(crate::Hash::type_hash(["main"])).unwrap();
	if fused {
		assert!(
			p.code
				.function(f)
				.unwrap()
				.iter_sites
				.iter()
				.any(|s| s.predicate().is_some()),
			"{text}"
		);
	}
	for native in [false, true] {
		let mut store = Store::new(Limits::default()).unwrap();
		let arg = store.root_list(Type::Vec, &[]).unwrap();
		let mut exec = Executor::new().unwrap();
		exec.set_native_enabled(native);
		let out = exec.invoke(&p, &mut store, f, &[&arg], 3_000_000);
		if let Ok(v) = expected.parse::<f64>() {
			let root = out.unwrap_or_else(|e| panic!("{text} {e:?}"));
			let Some(Scalar::F64(n)) = store.root_scalar(&root).unwrap() else {
				panic!()
			};
			same(n, v);
			store.root_release(root).unwrap();
		} else {
			let error = out.unwrap_err();
			let msg = format!("{}", error.message(&p));
			assert!(msg.contains(expected), "{text} {msg} != {expected}");
			assert!(error.cleanup_error.is_none());
		}
		assert_eq!(store.root_len(&arg).unwrap(), trace.len(), "{text}");
		for (i, &n) in trace.iter().enumerate() {
			let v = store.root_get(&arg, i).unwrap();
			assert_eq!(store.root_scalar(&v).unwrap(), Some(Scalar::F64(n)));
			store.root_release(v).unwrap();
		}
		store.root_release(arg).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn routes() {
	for line in freeze::ROUTES.lines() {
		let f = line.split('\t').collect::<std::vec::Vec<_>>();
		let text = source(f[3]);
		let mark = Value::new(List::new()).unwrap();
		let v = stock(&text).call(["main"], (mark.clone(),));
		if let Ok(expected) = f[1].parse::<f64>() {
			same(
				float(&v.unwrap_or_else(|e| panic!("{line}: {e:?}"))),
				expected,
			);
		} else {
			let msg = format!("{}", v.unwrap_err().error().kind());
			assert!(msg.contains(f[1]), "{line}: {msg}");
		}
		let trace = f[2]
			.split(',')
			.filter(|s| *s != "-")
			.map(|v| v.parse::<f64>().unwrap())
			.collect::<std::vec::Vec<_>>();
		assert_eq!(
			mark.borrow_ref::<List>()
				.unwrap()
				.iter()
				.map(float)
				.collect::<std::vec::Vec<_>>(),
			trace,
			"{line}"
		);
		run_case(&text, f[1], f[0] == "checked", &trace);
	}
}

#[test]
fn mixed_errors() {
	use crate::packed_array::reduce::parallel::testing;
	for line in mixed().lines() {
		let fields = line.split('\t').collect::<std::vec::Vec<_>>();
		let pred = predicate(fields[0], fields[1] == "true", "t");
		for n in [0, 1048576] {
			let text=format!("pub fn main(_){{let x=std::num::Array::filled({n},1.0);let t={};x.iter().sum_if(|a|{pred})}}",fields[2]);
			let expected = if n == 0 { "0.0" } else { fields[3] };
			let out = stock(&text).call(["main"], ((),));
			if n == 0 {
				same(float(&out.unwrap()), 0.);
			} else {
				assert_eq!(format!("{}", out.unwrap_err().error().kind()), expected);
			}
			testing::reset();
			checked(&text, expected);
			assert_eq!(testing::checks(), 0);
		}
	}
}

#[test]
fn literals() {
	for op in sum_if::OPS {
		for rev in [false, true] {
			for literal in ["0.0", "-0.0", "1.0", "-1.0", "5.0e-324", "-5.0e-324"] {
				let t = literal.parse::<f64>().unwrap();
				let text = source(&format!(
					"x.iter().sum_if(|a|{})",
					predicate(op, rev, literal)
				));
				let (expected, _) = sum_if::reference(&[1., 2.], op, rev, t);
				let v = stock(&text).call(["main"], ((),)).unwrap();
				same(float(&v), expected);
				checked(&text, &format!("{expected}"));
			}
		}
	}
}
