//! Regression tests for calls with no local factory and results owned by the wrapper.
use super::*;
use crate as rune;
use crate::execution::error::Refusal;
use crate::runtime::{Bytes, Value as Native};

type Returned<T> = core::result::Result<T, std::string::String>;

fn compile(files: &FileModules, context: &Context, src: &str) -> Result<FileProgram> {
	let mut sources = Sources::new();
	sources.insert(crate::Source::memory(src).unwrap()).unwrap();
	files.compile(
		&mut sources,
		context,
		&mut Diagnostics::new(),
		1,
		&mut crate::compile::NoopSourceLoader::default(),
	)
}

fn run(files: &FileModules, context: &Context, src: &str, native: bool) -> FileOutcome {
	let FileProgram::Checked(main) = compile(files, context, src).unwrap() else {
		panic!("expected checked file for {src}")
	};
	let mut vm = main.prepare(&[], Limits::default(), native).unwrap();
	let outcome = vm.drive(10000, |_| true, || false).unwrap();
	vm.close().unwrap();
	outcome
}

#[test]
fn builtin_results_do_not_intercept_file_operators() {
	use crate::modules::collections::VecDeque;
	use crate::packed_array::{Array, Kind};

	let mut m = Module::with_crate("fixture").unwrap();
	m.function("numbers", || std::vec![4i64, 7])
		.build()
		.unwrap();
	m.function("text", || std::string::String::from("ok"))
		.build()
		.unwrap();
	m.function("raw_array", || Array::reserve(Kind::I64, 0).unwrap())
		.build()
		.unwrap();
	m.function("raw_deque", VecDeque::default).build().unwrap();
	m.file_typed_calls().unwrap();
	let mut context = Context::with_default_modules().unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();

	// These builtins have dedicated constructors. Returning their raw Any
	// payloads from a custom function does not enroll an opaque receiver.
	for hash in [
		Hash::type_hash(crate::item!(::fixture::raw_array)),
		Hash::type_hash(crate::item!(::fixture::raw_deque)),
	] {
		assert!(context.lookup_function(hash).is_some());
		assert!(!files.readers.iter().any(|reader| reader.hash == hash));
	}

	for (make, check) in [
		(
			"std::num::Array::from_i64_vec(fixture::numbers())",
			"x[0] == 4",
		),
		(
			"std::collections::VecDeque::from::<Vec>(fixture::numbers())",
			"x[1] == 7",
		),
		("fixture::text()", r#"x == "ok""#),
		("fixture::numbers()", "x[1] == 7"),
	] {
		let src = std::format!(
			r#"pub fn main(args) {{
			let x = {make};
			let v = [0];
			let i = 0;
			v[0] = 1;
			i += 1;
			if v[0] != 1 || i != 1 || !({check}) {{ panic!("wrong result"); }}
		}}"#
		);
		for native in [false, true] {
			assert!(
				matches!(run(&files, &context, &src, native), FileOutcome::Complete),
				"native={native}, {src}"
			);
		}
	}
}

#[test]
fn checked_calls_preserve_owners_and_validate_the_reader() {
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Buffer(i64);
	let mut context = Context::with_default_modules().unwrap();
	let mut m = Module::with_crate("fixture").unwrap();
	m.ty::<Buffer>().unwrap();
	m.function("make", Buffer)
		.build_associated::<Buffer>()
		.unwrap();
	m.associated_function("value", |a: &Buffer| a.0).unwrap();
	m.function("limit", || 21i64).build().unwrap();
	m.function("describe", |s: &str, a: &Buffer| std::format!("{s}{}", a.0))
		.build()
		.unwrap();
	m.associated_function("transfer", |a: &mut Buffer, b: &mut Buffer| {
		a.0 += b.0;
		b.0 = 0;
	})
	.unwrap();
	m.associated_function(
		"ordered",
		|_: &Buffer, pair: Option<(Native, Native)>| match pair {
			None => 0,
			Some((a, b)) => {
				a.borrow_ref::<Buffer>().unwrap().0 + b.borrow_ref::<Buffer>().unwrap().0
			}
		},
	)
	.unwrap();

	m.function("shared", || -> Returned<std::vec::Vec<Native>> {
		let child = crate::to_value(std::vec![1i64]).unwrap();
		Ok(std::vec![child.clone(), child])
	})
	.build()
	.unwrap();
	m.function("leak", |v: Native| -> Returned<Native> { Ok(v) })
		.build()
		.unwrap();
	m.function("packet", || -> Returned<Bytes> {
		Ok(Bytes::from_slice(b"abc").unwrap())
	})
	.build()
	.unwrap();
	m.file_group_type::<Buffer>().unwrap();
	m.file_typed_calls().unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let mut files = installer.finish().unwrap();
	for src in [
		"pub fn main(a){let f=fixture::limit; f()}",
		"fn g(){let f=fixture::describe; f(\"a\",fixture::Buffer::make(1))} pub fn main(a){g()}",
	] {
		assert_eq!(
			compile(&files, &context, src).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry),
			"{src}"
		);
	}
	assert!(compile(&files, &context, "pub fn main(a){fixture::limit(1)}").is_err());

	let plain = r#"fn f(){fixture::limit()} pub fn main(a){if f()!=21 {panic!("limit");}}"#;
	let owners = r#"pub fn main(a){
		let source=fixture::Buffer::make(21);
		let dest=fixture::Buffer::make(0);
		dest.transfer(source);
		if source.value()!=0 || fixture::describe("n",dest)!="n21" {panic!("transfer");}
		if dest.ordered(None)!=0 || dest.ordered(Some((dest,dest)))!=42 {panic!("pair");}
	}"#;
	let outputs = r#"pub fn main(a){
		let rows=fixture::shared()?;
		rows[0].push(42);
		if rows[1][1]!=42 {panic!("lost shared child");}
		let bytes=fixture::packet()?;
		if bytes.len()!=3 || bytes[0]!=97u64 {panic!("bytes");}
		Ok(())
	}"#;
	for native in [false, true] {
		for src in [plain, owners, outputs] {
			assert!(
				matches!(run(&files, &context, src, native), FileOutcome::Complete),
				"{src}"
			);
		}
		let alias = "pub fn main(a){let b=fixture::Buffer::make(1); b.transfer(b)}";
		let FileOutcome::Failed { message, .. } = run(&files, &context, alias, native) else {
			panic!("two mutable aliases reached the wrapper")
		};
		assert!(message.contains("Cannot write argument 1"), "{message}");
		let escape = "pub fn main(a){fixture::leak([1])}";
		assert!(
			matches!(run(&files, &context, escape, native), FileOutcome::Failed { error, .. } if error.kind == ErrorKind::AccessConflict)
		);
	}
	let limit = crate::Hash::type_hash(crate::item!(::fixture::limit));
	let reader = files.readers.iter_mut().find(|r| r.hash == limit).unwrap();
	reader.file = reader.session.clone();
	assert_eq!(
		compile(&files, &context, plain).err().unwrap().refusal,
		Some(Refusal::OpaqueEntry)
	);
}

#[test]
fn producer_declarations_do_not_replace_installed_types() {
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Item;
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Block(i64);
	let src = r#"pub fn main(a){
		let b = fixture::block()?;
		if fixture::read(b)!=42 {panic!("block");}
		Ok(())
	}"#;
	for installed in [false, true] {
		let mut context = Context::with_default_modules().unwrap();
		let mut m = Module::with_crate("fixture")
			.unwrap()
			.with_unique("producer");
		m.file_path_constructor("load", |_: &str| Ok(Item), |_: &Item| 0)
			.unwrap();
		m.file_pair_producer(
			"apply",
			|_: &Item, _: &Block| Ok(Block(1)),
			|_, _, _| Ok(Ok(Block(1))),
		)
		.unwrap();
		m.function("block", || -> Returned<Block> { Ok(Block(42)) })
			.build()
			.unwrap();
		m.function("read", |v: &Block| v.0).build().unwrap();
		m.file_typed_calls().unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(m).unwrap();
		if installed {
			let mut other = Module::with_crate("fixture")
				.unwrap()
				.with_unique("argument");
			other.opaque_type::<Block>(|_| 8, |_, _| Ok(())).unwrap();
			installer.install(other).unwrap();
		}
		let files = installer.finish().unwrap();
		if installed {
			for native in [false, true] {
				assert!(matches!(
					run(&files, &context, src, native),
					FileOutcome::Complete
				));
			}
		} else {
			assert_eq!(
				compile(&files, &context, src).err().unwrap().refusal,
				Some(Refusal::Native)
			);
		}
	}
}
