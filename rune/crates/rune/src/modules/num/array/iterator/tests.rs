use super::*;
use crate::runtime::{Vec as List, Vm};
use crate::{Context, Source, Sources};
use std::{format, string::String};

fn stock(text: &str) -> Vm {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	crate::prepare(&mut sources)
		.with_context(&context)
		.build_vm()
		.unwrap_or_else(|e| panic!("{text}: {e:?}"))
}

fn array(data: &[f64]) -> Value {
	let mut a = Array::reserve(Kind::F64, data.len()).unwrap();
	for &v in data {
		a.append(Some(Element::F64(v))).unwrap();
	}
	Value::new(a).unwrap()
}

fn float(v: &Value) -> f64 {
	let Some(Inline::Float(n)) = v.as_inline() else {
		panic!("{v:?}")
	};
	*n
}

fn same(a: f64, b: f64) {
	assert!(
		a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
		"{a:?} != {b:?}"
	);
}

#[test]
fn identities_and_copy() {
	let lengths: &[usize] = if cfg!(miri) {
		&[0, 1, 2, 7, 8, 9]
	} else {
		&[
			0, 1, 2, 7, 8, 9, 4095, 4096, 4097, 12289, 16383, 16384, 16385,
		]
	};
	identities(lengths);
}

#[test]
fn threshold_identities() {
	identities(&[999999, 1000000, 1000001, 1048575, 1048576, 1048577]);
}

fn identities(lengths: &[usize]) {
	let mut vm = stock(
		r#"
	pub fn sum(x){x.iter().sum()}
	pub fn dot(x,y){x.iter().zip(y.iter()).map(|(a,b)|a*b).sum()}
	pub fn plain(x){x.sum()}
	pub fn product(x,y){x.dot(y)}
	pub fn copy(x){x.iter().collect()}
	"#,
	);
	let finite = [
		1e16,
		1.0,
		-1e16,
		1.0,
		-0.0,
		0.0,
		f64::from_bits(1),
		-7.25,
		4.0,
	];
	let exceptional = [
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::from_bits(0x7ff8_0000_0000_0042),
		f64::from_bits(0xfff0_0000_0000_0013),
	];
	for &n in lengths {
		let x = finite
			.into_iter()
			.cycle()
			.take(n)
			.collect::<std::vec::Vec<_>>();
		for data in [x.as_slice(), &[-0.0; 9], &exceptional] {
			let a = array(data);
			let y = std::vec![-0.5; data.len()];
			let b = array(&y);
			let sum = float(&vm.call(["sum"], (a.clone(),)).unwrap());
			let dot = float(&vm.call(["dot"], (a.clone(), b.clone())).unwrap());
			same(sum, float(&vm.call(["plain"], (a.clone(),)).unwrap()));
			same(dot, float(&vm.call(["product"], (a.clone(), b)).unwrap()));
			#[cfg(feature = "execution")]
			{
				use crate::packed_array::reduction_reference::reference;
				same(sum, reference(data, None));
				same(dot, reference(data, Some(&y)));
			}
			let copy = vm.call(["copy"], (a.clone(),)).unwrap();
			let mut dst = copy.borrow_mut::<Array>().unwrap();
			let bits = |s: &[f64]| s.iter().map(|v| v.to_bits()).collect::<std::vec::Vec<_>>();
			assert_eq!(bits(input(&dst, RECEIVER).unwrap()), bits(data));
			if !data.is_empty() {
				assert!(dst.set_element(0, Some(Element::F64(99.0))).is_ok());
			}
			assert_eq!(
				bits(input(&a.borrow_ref::<Array>().unwrap(), RECEIVER).unwrap()),
				bits(data)
			);
		}
	}
}

fn source(body: &str) -> String {
	format!("fn pass(it){{it}} fn bump(a){{a + 1.0}} pub fn main(mark){{let x=std::num::Array::from_f64_vec([1.0,2.0]);let y=std::num::Array::filled(2,3.0);let empty=std::num::Array::filled(0,0.0);{body}}}")
}

fn refused(text: &str) {
	#[cfg(feature = "execution")]
	{
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		let Err(e) = crate::experimental_core::frontend::compile_file(
			&mut sources,
			&Context::with_default_modules().unwrap(),
			&mut crate::Diagnostics::new(),
			1,
		) else {
			panic!("admitted {text}")
		};
		assert!(e.refusal.is_some(), "{text}: {e:?}");
	}
	#[cfg(not(feature = "execution"))]
	let _ = text;
}

fn check(body: &str, expected: Result<f64, &str>, trace: &[f64]) {
	let text = source(body);
	let mark = Value::new(List::new()).unwrap();
	let result = stock(&text).call(["main"], (mark.clone(),));
	match expected {
		Ok(v) => same(
			float(&result.unwrap_or_else(|e| panic!("{body}: {e:?}"))),
			v,
		),
		Err(reason) => {
			let error = result.unwrap_err();
			let message = format!("{}", error.error().kind());
			assert!(message.contains(reason), "{body}: {message}");
		}
	}
	let marks = mark.borrow_ref::<List>().unwrap();
	assert_eq!(
		marks.iter().map(float).collect::<std::vec::Vec<_>>(),
		trace,
		"{body}"
	);

	#[cfg(feature = "execution")]
	if include_str!("routes.tsv")
		.lines()
		.chain(include_str!("guards.tsv").lines())
		.any(|l| l.rsplit_once('\t').unwrap().1 == body)
	{
		use crate::experimental_core::{
			execute::Executor,
			frontend,
			heap::{Limits, Store},
			value::{Scalar, Type},
		};
		let text = if body.ends_with(".collect()") {
			refused(&text);
			source(&format!("{body}.len()"))
		} else {
			text.clone()
		};
		let mut sources = Sources::new();
		sources.insert(Source::memory(&text).unwrap()).unwrap();
		let (p, _) = frontend::compile_file(
			&mut sources,
			&Context::with_default_modules().unwrap(),
			&mut crate::Diagnostics::new(),
			1,
		)
		.unwrap_or_else(|e| panic!("{body} {e:?}"));
		let f = p.function(crate::Hash::type_hash(["main"])).unwrap();
		for native in [false, true] {
			let mut store = Store::new(Limits::default()).unwrap();
			let arg = store.root_list(Type::Vec, &[]).unwrap();
			let mut exec = Executor::new().unwrap();
			exec.set_native_enabled(native);
			let out = exec.invoke(&p, &mut store, f, &[&arg], 10000);
			match expected {
				Ok(n) => {
					let out = out.unwrap_or_else(|e| panic!("{body} {e:?}"));
					let Some(Scalar::F64(v)) = store.root_scalar(&out).unwrap() else {
						panic!("expected f64")
					};
					same(v, n);
					store.root_release(out).unwrap();
				}
				Err(m) => {
					let e = out.unwrap_err();
					assert!(format!("{}", e.message(&p)).contains(m), "{body} {m} {e:?}");
				}
			}
			assert_eq!(store.root_len(&arg).unwrap(), trace.len());
			for (i, &n) in trace.iter().enumerate() {
				let v = store.root_get(&arg, i).unwrap();
				assert_eq!(store.root_scalar(&v).unwrap(), Some(Scalar::F64(n)));
				store.root_release(v).unwrap();
			}
			store.root_release(arg).unwrap();
		}
		return;
	}
	refused(&text);
}

#[test]
fn errors_and_precedence() {
	assert_eq!(RECEIVER, "Array.iter requires an f64 receiver");
	assert_eq!(
		PLAIN,
		"ArrayIter.zip requires an unmapped, unzipped receiver"
	);
	assert_eq!(
		OTHER,
		"ArrayIter.zip requires an Array or an unmapped, unzipped ArrayIter"
	);
	assert_eq!(ARGUMENT, "ArrayIter.zip requires an f64 argument");
	assert_eq!(LENGTH, "ArrayIter.zip requires equal lengths");
	assert_eq!(PAIR, "ArrayIter.zip requires a map before sum or collect");
	assert_eq!(RESULT, "ArrayIter.map must return an f64");
	for (body, why) in [
		(
			"std::num::Array::filled(1,1).iter().zip({mark.push(1.0);y}).sum()",
			RECEIVER,
		),
		("std::num::Array::filled(2,false).iter().sum()", RECEIVER),
		(
			"x.iter().zip(std::num::Array::filled(1,false).iter()).sum()",
			RECEIVER,
		),
		("x.iter().zip(std::num::Array::filled(1,1)).sum()", ARGUMENT),
		("x.iter().zip(empty).map(|(a,b)|a*b).sum()", LENGTH),
		("x.iter().zip(empty.iter()).collect()", LENGTH),
		("x.iter().zip(1).sum()", OTHER),
		("x.iter().zip(y).zip(x).sum()", PLAIN),
		("x.iter().map(|a|a).zip(y.iter()).sum()", PLAIN),
		("x.iter().zip(y.iter().zip(x)).sum()", OTHER),
		("x.iter().zip(y.iter().map(|b|b)).sum()", OTHER),
		("x.iter().zip(y).sum()", PAIR),
		("x.iter().zip(y.iter()).collect()", PAIR),
		("empty.iter().zip(empty.iter()).sum()", PAIR),
		("empty.iter().zip(empty).collect()", PAIR),
		("x.iter().map(|a|1).map(|n|n as f64).collect()", RESULT),
		("let c=42;x.iter().map(|a|c).sum()", RESULT),
		("let it=x.iter();it.sum();it.collect()", "it has been moved"),
		(
			"let it=y.iter();x.iter().zip(it);it.sum()",
			"it has been moved",
		),
		("x.iter().map(|a|{x[0]=2.0;a}).sum()", "it is being read"),
		(
			"x.iter().zip(y).map(|(a,b)|{y[1]=3.0;b}).collect()",
			"it is being read",
		),
	] {
		check(body, Err(why), &[]);
	}
	check(
		"x.iter().zip({mark.push(1.0);empty}).sum()",
		Err(LENGTH),
		&[1.0],
	);
	check(
		"x.iter().map(|a|{mark.push(a);1}).map(|v|{mark.push(3.0);v as f64}).sum()",
		Err(RESULT),
		&[1.0],
	);
}

#[test]
fn handles_effects_and_escaping_chains() {
	for (body, n) in [
		("let it=x.iter();x[1]=8.0;it.sum()", 9.0),
		(
			"let it=x.iter().zip(y);y[0]=4.0;x[1]=5.0;it.map(|(a,b)|a*b).sum()",
			19.0,
		),
		(
			"let it=x.iter();let z=pass(it).collect();z[0]=4.0;x[0]+z[0]",
			5.0,
		),
		(
			"x.iter().zip(x.iter()).map(|(a,b)|a*b).sum()+x.iter().sum()",
			8.0,
		),
		("x.iter().zip(y).map(|p|p.0+p.1).sum()", 9.0),
		("let c=1.0;let s=x.iter().map(|v|v+c).sum();c=2.0;s+c", 7.0),
		("x.iter().map(|a|bump(a)).sum()", 5.0),
		(
			"x.iter().map(|a|a).map(|a|a).map(|a|a).map(|a|a).map(|a|a).sum()",
			3.0,
		),
		("let c=1;empty.iter().map(|a|c).sum()", 0.0),
		("empty.iter().map(|a|{mark.push(a);1}).collect().sum()", 0.0),
	] {
		check(body, Ok(n), &[]);
	}
	check(
		"x.iter().map(|a|{mark.push(a);a+1.0}).map(|v|{mark.push(v);v}).sum()",
		Ok(5.0),
		&[1.0, 2.0, 2.0, 3.0],
	);
	check(
		"x.iter().zip({mark.push(2.0);y}).map(|(a,b)|a*b).sum()",
		Ok(9.0),
		&[2.0],
	);
	check(
		&format!("x.iter().map(|a|a{}).sum()", "+1.0".repeat(33)),
		Ok(69.0),
		&[],
	);
	check("let a=1.0;let b=a;let c=a;let d=a;let e=a;let f=a;let g=a;let h=a;let i=a;x.iter().map(|v|v+a+b+c+d+e+f+g+h+i).sum()",Ok(21.0),&[]);
}

#[test]
fn direct_and_nested_calls() {
	for (body, expected) in [
		("x.iter().sum()", 3.0),
		("x.iter().collect().sum()", 3.0),
		("x.iter().zip(y.iter()).map(|(a,b)|a*b).sum()", 9.0),
		(
			"let a=x;a.iter().zip(y).map(|(a,b)|a*b+a).collect()[1]",
			8.0,
		),
		(
			"std::num::Array::filled(2,3.0).iter().map(|a|-a/2.0).collect().iter().sum()",
			-3.0,
		),
		(
			"let c=2.0;x.iter().map(|a|a+c).map(|b|b-1.0).map(|v|v/2.0).map(|v|-v).sum()",
			-2.5,
		),
		("empty.iter().collect().len() as f64", 0.0),
		("let c=42;empty.iter().map(|a|a+c).sum()", 0.0),
	] {
		check(body, Ok(expected), &[]);
	}
	check(
		"let c=42;x.iter().map(|a|a+c).sum()",
		Err("Cannot apply"),
		&[],
	);
	check(
		"x.iter().map(|a|{mark.push(a);if a==2.0{1}else{a}}).sum()",
		Err(RESULT),
		&[1.0, 2.0],
	);
	for text in [
		"pub fn main(_){std::num::Array::filled(2,3.0).iter()}",
		"pub fn main(_){let x=std::num::Array::filled(2,3.0);x.iter().map(|a|a)}",
		"pub fn main(_){let x=std::num::Array::filled(2,3.0);x.iter().zip(x)}",
	] {
		let result = stock(text).call(["main"], ((),)).unwrap();
		assert_eq!(result.type_hash(), ArrayIter::HASH);
		refused(text);
	}
}

#[cfg(feature = "execution")]
#[test]
fn unrelated_methods_keep_their_dispatch() {
	use crate::experimental_core::{
		execute::Executor,
		frontend,
		heap::{Limits, Store},
		value::Scalar,
	};
	for (text, expected) in [
		("pub fn main(_) { [1.0,2.0].iter().map(|x|x+1.0).sum::<f64>() }",5.0),
		("struct H {v} impl H {fn iter(self){self} fn map(self, f){H{v:f(self.v)}} fn sum(self){self.v}} pub fn main(_) {H{v:3.0}.iter().map(|x| x+1.0).sum()}",4.0),
	] {
		same(float(&stock(text).call(["main"],((),)).unwrap()),expected);
		let mut sources=Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		let (p,_)=frontend::compile_file(&mut sources,&Context::with_default_modules().unwrap(),&mut crate::Diagnostics::new(),1).unwrap();
		let f=p.function(crate::Hash::type_hash(["main"])).unwrap();
		for native in [false,true] {
			let mut store=Store::new(Limits::default()).unwrap();
			let arg=store.root_unit();
			let mut exec=Executor::new().unwrap();
			exec.set_native_enabled(native);
			let out=exec.invoke(&p,&mut store,f,&[&arg],1000).unwrap();
			let Some(Scalar::F64(v))=store.root_scalar(&out).unwrap() else {panic!("expected f64")};
			same(v,expected);
			store.root_release(out).unwrap();
			store.root_release(arg).unwrap();
		}
	}
}
#[test]
fn extra_guards() {
	for line in include_str!("guards.tsv").lines() {
		let mut fields = line.split('\t');
		let expected = fields.next().unwrap();
		let count = fields.next().unwrap().parse::<usize>().unwrap();
		let body = fields.next().unwrap();
		assert!(fields.next().is_none());
		check(
			body,
			expected.parse::<f64>().map_err(|_| expected),
			&[1.0][..count],
		);
	}
}

#[test]
fn iterator_miri_0448() {
	let a = array(&[-0., 1., 2.]);
	let make = || __rune_fn__iter(a.clone().into_shared::<Array>().unwrap()).unwrap();
	let copy = __rune_fn__collect(make()).unwrap();
	same(input(&copy, RECEIVER).unwrap()[0], -0.);
	same(__rune_fn__sum(make()).unwrap(), 3.);
	let z = __rune_fn__zip(make(), a.clone()).unwrap();
	same(
		__rune_fn__sum(
			__rune_fn__map(z, Function::new(|(x, y): (f64, f64)| x * y).unwrap()).unwrap(),
		)
		.unwrap(),
		5.,
	);
	let bad = Function::new(|v: f64| -> Result<f64, VmError> {
		if v == 1. {
			Err(VmError::panic("callback"))
		} else {
			Ok(v)
		}
	})
	.unwrap();
	assert!(__rune_fn__collect(__rune_fn__map(make(), bad).unwrap()).is_err());
	assert!(__rune_fn__sum(
		__rune_fn__map(make(), Function::new(|_: f64| 42i64).unwrap()).unwrap()
	)
	.is_err());
	let escaped = make();
	drop(a);
	same(__rune_fn__sum(escaped).unwrap(), 3.);
	same(input(&copy, RECEIVER).unwrap()[2], 2.);
}

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
pub(crate) mod oracle;

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
pub(crate) mod sum_if;

#[cfg(all(
	feature = "native-code",
	target_arch = "x86_64",
	target_os = "linux",
	not(miri)
))]
mod terminal_0451;
