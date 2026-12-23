//! C17c: provider certificates, the static receiver proof and std constants.
use super::*;
use crate as rune;
use crate::execution::error::Refusal;
use crate::function::number::{Method, PAIRS};

fn compile(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources.insert(crate::Source::memory(source)?).unwrap();
	super::compile(&mut sources, context, &mut Diagnostics::new(), 13)
}

fn refusal(source: &str, context: &Context) -> Option<Refusal> {
	compile(source, context).err().map(|e| e.refusal.unwrap())
}

#[test]
fn default_modules_certify_every_provider() {
	let context = Context::with_default_modules().unwrap();
	for pair in PAIRS {
		assert!(context.number_pair(pair), "{pair:?}");
	}
	for m in Method::ALL {
		assert!(context.number_method(m), "{m:?}");
	}
}

#[test]
fn shared_names_need_a_proven_receiver() {
	let context = Context::with_default_modules().unwrap();
	for source in [
		"pub fn main(){1.0.max(2.0)}",
		"pub fn main(){let x=2;x=x.max(3);x.min(1)}",
		"pub fn main(){let x=1.5;x+=1.0;x.partial_cmp(2.0)}",
		"pub fn main(){(2u64*3u64).max(1u64)}",
		"pub fn main(){let x=1.0;for i in 0..3{x=x.max(2.0).sqrt();}x}",
		"pub fn main(){f64::NAN.max(1.0).floor().round().abs().powi(2).ceil().exp().ln().sqrt().powf(1.0).min(2.0)}",
		"pub fn main(){i64::MAX.min(1).wrapping_add(2).saturating_mul(3).signum()}",
		"pub fn main(){(if true{1}else{2}).max(1)}",
		"pub fn main(){(if false{1u8}else{b'A'}).min(2u64)}",
		"pub fn main(){((if true{(1.0)}else if false{2.0}else{3.0})).partial_cmp(2.0)}",
		"pub fn main(){let v=[1.0];v[0].partial_cmp(2.0)}",
		"pub fn main(){let v=[1];v[0].max(1)}",
		"pub fn main(){let v=[1];if false{v();}2}",
		"pub fn main(){let v=[1];{let v=[2.0];v.push(3.0);}v[0].max(2)}",
	] {
		assert!(compile(source, &context).is_ok(), "{source}");
	}
	for source in [
		"pub fn main(x){x.max(2)}",
		"pub fn main(){let x=2.0;x=[1];x.max([0])}",
		"pub fn main(){let x=2.0;x|=1;x.max(1.0)}",
		"pub fn main(){'a'.max('b')}",
		"pub fn main(){1.partial_cmp(2)}",
		"pub fn main(){1.max::<i64>(2)}",
		"pub fn main(){1.checked_add::<i64>(2)}",
		"pub fn main(){(if true{1}else{2.0}).max(1)}",
		"pub fn main(){(if false{1}else{2.0}).max(1.0)}",
		"pub fn main(){(if true{1}).max(1)}",
		"pub fn main(){let n=if true{1}else{2};n.max(1)}",
		"struct P{x}impl P{fn max(self,v){self.x+v}}pub fn main(){(if true{1}else{2}).max(1)}",
		r#"pub fn main(){let v=[1];let x=v[0].max(2);(v[0])="bad";x}"#,
		"pub fn main(){let v=[1];let x=v[0].max(2);(v[0])+=2.0;x}",
		"pub fn main(){let v=[1];v[0].max(2);if false{v();}2}",
		"pub fn main(){let v=[1];let v=[1,2.0];v[0].max(2)}",
		"pub fn main(){let v=[1];let _=v.len();v[0].max(2)}",
	] {
		assert_eq!(refusal(source, &context), Some(Refusal::Method), "{source}");
	}
	assert_eq!(
		refusal("pub fn main(){1.max()}", &context),
		Some(Refusal::Arity)
	);
	assert!(compile("pub fn main(){let f=f64::sqrt;f(1.0)}", &context).is_ok());

	// The receiver proof cannot stand in for the registered pair.
	let empty = Context::new();
	for source in [
		"pub fn main(){1.max(1)}",
		"pub fn main(){(if true{1}else{2}).max(1)}",
		"pub fn main(){(if true{1}else{2}).max(1.max())}",
		"pub fn main(){let v=[1];v[0].max(1)}",
		"pub fn main(){let v=[1.0];v[0].partial_cmp(2.0)}",
		"pub fn main(){let v=[1];v[0].max(1.max())}",
		r#"pub fn main(){let v=[1];v[{if false{let _=async {1};}0}].max(2)}"#,
	] {
		assert_eq!(refusal(source, &empty), Some(Refusal::Method), "{source}");
	}
	// Once the outer call is admitted, lowering visits its operands even in
	// an untaken arm or an unused function.
	for source in [
		"pub fn main(){(if true{1}else{2}).max(1.max())}",
		"fn f(){(if true{1}else{2}).max(1.max())} pub fn main(){7}",
	] {
		assert_eq!(refusal(source, &context), Some(Refusal::Arity), "{source}");
	}
	assert_eq!(
		refusal(
			r#"pub fn main(){(if true{1}else{let _=async {1};2}).max(1)}"#,
			&context
		),
		Some(Refusal::AsyncBlock)
	);
	// Outer group and If cost two. Thirty arms and literals cost sixty.
	for (tail, expected) in [
		("(1)", None),
		("((1))", Some(Refusal::Method)),
		("(((1)))", Some(Refusal::Method)),
	] {
		let middle = "else if false{1}".repeat(28);
		let source = std::format!("pub fn main(){{(if true{{{tail}}}{middle}else{{1}}).max(1)}}");
		assert_eq!(refusal(&source, &context), expected, "{tail}");
	}

	// A missing pair masks its operands. An admitted pair exposes them.
	for source in [
		"pub fn main(){let v=[1];v[0].max(1.max())}",
		"fn f(){let v=[1];v[0].max(1.max())} pub fn main(){7}",
	] {
		assert_eq!(refusal(source, &context), Some(Refusal::Arity), "{source}");
	}
	assert_eq!(
		refusal(
			r#"pub fn main(){let v=[1];v[{if false{let _=b"B";}0}].max(2)}"#,
			&context
		),
		None
	);
	assert_eq!(
		refusal(
			r#"pub fn main(){let v=[1];v[{if false{let _=async {1};}0}].max(2)}"#,
			&context
		),
		Some(Refusal::AsyncBlock)
	);
	// Grouped writes alone refuse Assignment. After a method they
	// disqualify the proof, so the earlier Method refusal must stand.
	for source in [
		r#"pub fn main(){let v=[1];(v[0])="bad";}"#,
		"pub fn main(){let v=[1];(v[0])+=2.0;}",
	] {
		assert_eq!(
			refusal(source, &context),
			Some(Refusal::Assignment),
			"{source}"
		);
	}
}

#[test]
fn unproven_receivers_need_an_absence_proof() {
	let context = Context::with_default_modules().unwrap();
	assert!(compile("pub fn main(x){x.sqrt()}", &context).is_ok());
	assert!(compile("pub fn main(x){x.checked_add(1)}", &context).is_ok());
	// C18b3a: script and certified native providers share runtime dispatch.
	assert!(compile(
		"struct P{x} impl P{fn sqrt(self){0}} pub fn main(x){x.sqrt()}",
		&context
	)
	.is_ok());
	// A proven receiver does not need the absence proof.
	assert!(compile(
		"struct P{x} impl P{fn sqrt(self){0}} pub fn main(){4.0.sqrt()}",
		&context
	)
	.is_ok());
	// A host registration of the name on another receiver closes it too.
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::new();
	module
		.associated_function("sqrt", |this: bool| this)
		.unwrap();
	context.install(module).unwrap();
	assert_eq!(
		refusal("pub fn main(x){x.sqrt()}", &context),
		Some(Refusal::Method)
	);
	assert!(compile("pub fn main(){4.0.sqrt()}", &context).is_ok());
	// An unsupported dynamic provider does not close a proven native receiver,
	// even when a script type also defines the name.
	assert!(compile(
		"struct P{x}impl P{fn sqrt(self){self.x}}pub fn main(){4.0.sqrt()}",
		&context
	)
	.is_ok());
}

#[test]
fn std_constants_are_certified_against_the_context() {
	let context = Context::with_default_modules().unwrap();
	assert!(compile(
		"pub fn main(){(i64::MAX,i64::MIN,u64::MAX,f64::NAN,f64::INFINITY,f64::NEG_INFINITY,f64::MAX,f64::MIN,f64::MIN_POSITIVE,f64::EPSILON)}",
		&context
	)
	.is_ok());
	for item in context.certified_number_items() {
		let source = std::format!("pub fn main(){{{item}}}");
		assert!(compile(&source, &context).is_ok(), "{item}");
	}
	assert!(compile("pub fn main(){u64::MIN}", &context).is_ok());
	assert!(compile("pub fn main(){f64::consts::PI}", &context).is_ok());

	for source in [
		"pub fn main(){u64::ABSENT}",
		"pub fn main(){f64::consts::ABSENT}",
	] {
		assert_eq!(
			refusal(source, &context),
			Some(Refusal::FrontendDiagnostic),
			"{source}"
		);
	}

	use crate::runtime::Inline;
	let min = crate::item!(::std::u64::MIN);
	let pi = crate::item!(::std::f64::consts::PI);
	let changed = f64::from_bits(core::f64::consts::PI.to_bits() ^ 1);
	for (item, replacement) in [
		(min, None),
		(min, Some(Inline::Signed(0))),
		(pi, Some(Inline::Float(changed))),
	] {
		let mut context = Context::with_default_modules().unwrap();
		context.replace_number_value(item, replacement);
		let source = std::format!("pub fn main(){{{item}}}");
		assert_eq!(
			refusal(&source, &context),
			Some(Refusal::UnresolvedConstant),
			"{item}"
		);
	}

	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_crate_item("std", ["u64"]).unwrap();
	module.constant("UNLISTED", 0u64).build().unwrap();
	context.install(module).unwrap();
	assert!(compile("pub fn main(){u64::MAX}", &context).is_ok());
	assert_eq!(
		refusal("pub fn main(){u64::UNLISTED}", &context),
		Some(Refusal::UnresolvedConstant)
	);
}
