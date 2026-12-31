//! Modules in Rune that a native module brings, see `Module::script`.

use std::format;
use std::string::{String, ToString};
use std::vec::Vec;

use crate::compile::ContextError;
use crate::sync::Arc;
use crate::{Context, Diagnostics, Module, Source, Sources, Vm};

const SQUARE: &str = "\
struct Square { side }
impl Square {
	fn area(self) { self.side * self.side }
	fn wider(self, by) { Square { side: self.side + by } }
}
pub fn square(side) { Square { side } }
pub fn doubled(side) { super::double(side) }
fn hidden() {}
";
const CUBE: &str = "pub fn volume(side) { side * shapes::square::square(side).area() }";

fn shapes() -> Module {
	let mut module = Module::with_crate("shapes").unwrap();
	module.host_function("double", |n: i64| n * 2).unwrap();
	module.script("square", SQUARE).unwrap();
	module.script("cube", CUBE).unwrap();
	module
}

fn context() -> Context {
	let mut context = Context::with_default_modules().unwrap();
	context.install(shapes()).unwrap();
	context
}

fn sources(source: &str) -> Sources {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	sources
}

fn names(sources: &Sources) -> Vec<String> {
	let mut names: Vec<_> = sources.scripts().iter().map(|i| i.to_string()).collect();
	names.sort();
	names
}

/// Both compilers take the source, and the value is that of `main`.
#[track_caller]
fn gives(source: &str, expected: i64, loaded: &[&str]) {
	let context = context();
	let mut vm_sources = sources(source);
	let unit = crate::prepare(&mut vm_sources)
		.with_context(&context)
		.build()
		.unwrap_or_else(|e| panic!("{source}: {e}"));
	let runtime = Arc::try_new(context.runtime().unwrap()).unwrap();
	let mut vm = Vm::new(runtime, Arc::try_new(unit).unwrap());
	let value: i64 = crate::from_value(vm.call(["main"], ()).unwrap()).unwrap();
	assert_eq!(value, expected, "{source}");
	assert_eq!(names(&vm_sources), loaded, "{source}");

	let mut sources = sources(source);
	let mut diagnostics = Diagnostics::new();
	let program = crate::execution::frontend::compile(&mut sources, &context, &mut diagnostics, 1)
		.unwrap_or_else(|e| panic!("{source}: {e:?}"));
	assert_eq!(names(&sources), loaded, "{source}");
	// The program keeps the text of each source that it has.
	assert_eq!(program.sources().len(), 1 + loaded.len(), "{source}");
}

const ONE: &[&str] = &["::shapes::square"];
const BOTH: &[&str] = &["::shapes::cube", "::shapes::square"];

#[test]
fn every_way_to_name_a_module_loads_it() {
	for source in [
		"pub fn main() { shapes::square::square(3).area() }",
		"pub fn main() { ::shapes::square::square(3).area() }",
		"use shapes::square; pub fn main() { square::square(3).area() }",
		"use ::shapes::square::square; pub fn main() { square(3).area() }",
		"use shapes::square::*; pub fn main() { square(3).area() }",
		"use shapes::square as s; pub fn main() { s::square(3).area() }",
		"use shapes::{double, square}; pub fn main() { square::square(3).area() }",
		"use shapes::{\n\tdouble,\n\t// this one\n\tsquare::square,\n}; pub fn main() { square(3).area() }",
		"mod inner { pub fn n() { shapes::square::square(3).area() } } pub fn main() { inner::n() }",
		"pub fn main() { shapes :: square::square(3).area() }",
		"pub fn main() { shapes::\n\t\tsquare::square(3).area() }",
		"pub fn main() { shapes::/* here */square::square(3).area() }",
		"pub fn main() { let f = shapes::square::square; f(3).area() }",
		"pub fn main() { let s = `${shapes::square::square(3).area()}`; s.parse::<i64>()? }",
		"pub fn main() { let s = format!(\"{}\", shapes::square::square(3).area()); s.parse::<i64>()? }",
	] {
		gives(source, 9, ONE);
	}
}

#[test]
fn an_import_of_the_crate_loads_all_of_its_modules() {
	for source in [
		"use shapes::*; pub fn main() { square::square(3).area() }",
		"use shapes as s; pub fn main() { s::square::square(3).area() }",
		"use shapes::{square, cube}; pub fn main() { square::square(3).area() }",
	] {
		gives(source, 9, BOTH);
	}
}

#[test]
fn a_module_can_use_its_crate_and_the_other_modules() {
	gives("pub fn main() { shapes::square::doubled(4) }", 8, ONE);
	gives("pub fn main() { shapes::cube::volume(3) }", 27, BOTH);
}

#[test]
fn a_program_that_names_no_module_loads_none() {
	for source in [
		"pub fn main() { shapes::double(2) }",
		"pub fn main() { let square = 4; square }",
		"// shapes::square\npub fn main() { \"shapes::square\"; 4 }",
		"mod square { pub fn square(n) { n * n } } pub fn main() { square::square(shapes::double(1)) }",
		"struct S { square } pub fn main() { let shapes = S { square: 4 }; shapes.square }",
	] {
		gives(source, 4, &[]);
	}
}

#[track_caller]
fn refused(source: &str, part: &str) {
	let mut diagnostics = Diagnostics::new();
	let context = context();
	let built = crate::prepare(&mut sources(source))
		.with_context(&context)
		.with_diagnostics(&mut diagnostics)
		.build();
	assert!(built.is_err(), "{source}");
	let text = format!("{:?}", diagnostics.diagnostics());
	assert!(text.contains(part), "`{part}` is not in: {text}");
}

#[test]
fn what_a_module_does_not_give_is_refused() {
	refused("pub fn main() { shapes::square::nothing() }", "nothing");
	refused("pub fn main() { shapes::square::hidden() }", "NotVisible");
	refused("pub fn main() { shapes::circle::circle() }", "circle");
}

#[test]
fn modules_of_an_earlier_build_are_loaded_unnamed() {
	let context = context();
	let mut first = sources("pub fn main() { shapes::square::square(3) }");
	crate::prepare(&mut first)
		.with_context(&context)
		.build()
		.unwrap();
	let source = "pub fn main(kept) { kept.wider(1).area() }";
	let mut later = sources(source).with_scripts(first.scripts()).unwrap();
	let unit = crate::prepare(&mut later)
		.with_context(&context)
		.build()
		.unwrap();
	assert_eq!(names(&later), ONE);
	// Without the module the method is not in the unit.
	let bare = crate::prepare(&mut sources(source))
		.with_context(&context)
		.build()
		.unwrap();
	let runtime = Arc::try_new(context.runtime().unwrap()).unwrap();
	let kept = || {
		let mut first = sources("pub fn main() { shapes::square::square(3) }");
		let unit = crate::prepare(&mut first)
			.with_context(&context)
			.build()
			.unwrap();
		let mut vm = Vm::new(runtime.clone(), Arc::try_new(unit).unwrap());
		vm.call(["main"], ()).unwrap()
	};
	let mut vm = Vm::new(runtime.clone(), Arc::try_new(unit).unwrap());
	let value: i64 = crate::from_value(vm.call(["main"], (kept(),)).unwrap()).unwrap();
	assert_eq!(value, 16);
	let mut vm = Vm::new(runtime.clone(), Arc::try_new(bare).unwrap());
	assert!(vm.call(["main"], (kept(),)).is_err());
}

#[test]
fn a_call_with_a_wrong_number_of_arguments_is_refused_in_any_order() {
	let context = context();
	let runtime = Arc::try_new(context.runtime().unwrap()).unwrap();
	let first = sources("pub fn main() { shapes::square::square(3) }");
	let first = {
		let mut first = first;
		crate::prepare(&mut first)
			.with_context(&context)
			.build()
			.unwrap();
		first
	};
	for (source, scripts) in [
		("pub fn main() { shapes::square::square() }", &[][..]),
		// The module is compiled before the caller.
		("pub fn main() { shapes::square::square() }", first.scripts()),
		("pub fn main() { f(1, 2) } fn f(a, b) { if a == 0 { b } else { f(0) } }", &[]),
		("pub fn main() { f(1, 2) } fn f(a, b) { if a == 0 { b } else { g(0) } } fn g(a) { f(a) }", &[]),
	] {
		let mut sources = sources(source).with_scripts(scripts).unwrap();
		let unit = crate::prepare(&mut sources)
			.with_context(&context)
			.build()
			.unwrap();
		let mut vm = Vm::new(runtime.clone(), Arc::try_new(unit).unwrap());
		let error = vm.call(["main"], ()).unwrap_err().to_string();
		assert!(error.contains("Wrong number of arguments"), "{source}: {error}");
	}
}

#[test]
fn a_module_needs_a_name_of_its_own_in_a_crate() {
	let conflict = |context: &mut Context, module: Module| {
		let error = context.install(module).unwrap_err();
		assert!(
			matches!(error, ContextError::ConflictingScript { .. }),
			"{error}"
		);
	};

	let mut module = shapes();
	module.script("square", "").unwrap();
	conflict(&mut Context::new(), module);

	// A native item, in the same module or in one installed after it.
	let mut module = shapes();
	module.function("cube", || 1).build().unwrap();
	conflict(&mut Context::new(), module);

	let mut native = Module::with_crate_item("shapes", ["cube"]).unwrap();
	native.function("edges", || 12).build().unwrap();
	conflict(&mut context(), native);

	let mut below = Module::with_crate_item("shapes", ["more"]).unwrap();
	below.script("square", SQUARE).unwrap();
	let error = Context::new().install(below).unwrap_err();
	assert!(
		matches!(error, ContextError::ScriptOutsideCrate { .. }),
		"{error}"
	);
}

#[test]
fn a_loaded_module_counts_as_a_source_of_the_program() {
	use crate::execution::error::Refusal;

	let context = context();
	let compile = |more: usize| {
		let mut sources = sources("pub fn main() { shapes::square::square(3).area() }");
		for n in 0..more {
			let source = Source::memory(format!("pub fn f{n}() {{ {n} }}")).unwrap();
			sources.insert(source).unwrap();
		}
		let mut diagnostics = Diagnostics::new();
		crate::execution::frontend::compile(&mut sources, &context, &mut diagnostics, 1)
	};
	// A program has at most 256 sources.
	assert_eq!(compile(254).unwrap().sources().len(), 256);
	let error = compile(255).map(|_| ()).unwrap_err();
	assert_eq!(error.refusal, Some(Refusal::SourceLimit));
}
