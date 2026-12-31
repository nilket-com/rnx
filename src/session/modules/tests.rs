use super::super::domain_session::DomainSession;
use super::*;

/// A directory of module files, and both sessions reading from it. The
/// sessions of a process share its directory, so these name it instead.
struct Files(PathBuf);
impl Files {
	fn new(name: &str) -> Self {
		let root =
			std::env::temp_dir().join(format!("rnx-session-modules-{}-{name}", std::process::id()));
		let _ = std::fs::remove_dir_all(&root);
		std::fs::create_dir_all(&root).unwrap();
		Self(root)
	}
	fn write(&self, name: &str, text: &str) -> &Self {
		let path = self.0.join(name);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(path, text).unwrap();
		self
	}
	fn both(&self) -> Both {
		Both {
			vm: Session::new(context()).unwrap().in_directory(&self.0),
			execution: DomainSession::new(context(), DEFAULT_CEILING)
				.unwrap()
				.in_directory(&self.0),
		}
	}
}
impl Drop for Files {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.0);
	}
}
fn context() -> Context {
	let mut context = Context::with_default_modules().unwrap();
	crate::install_core(&mut context).unwrap();
	context
}
struct Both {
	vm: Session,
	execution: DomainSession,
}
impl Both {
	/// The value of an input as text, the same on both engines.
	fn shows(&mut self, input: &str, expected: &str) {
		let limits = crate::format::Limits::default();
		let vm = self.vm.eval(input).unwrap_or_else(|e| panic!("{e}"));
		assert_eq!(
			crate::format::render(&vm, Some(&self.vm.fields()), &limits),
			expected
		);
		let execution = self
			.execution
			.eval_rendered(input, &limits)
			.unwrap_or_else(|e| panic!("{e}"));
		assert_eq!(execution.as_deref().unwrap_or("()"), expected);
	}
	/// The failure of an input on each engine.
	fn fails(&mut self, input: &str) -> [String; 2] {
		[
			self.vm.eval(input).unwrap_err().to_string(),
			self.execution.eval(input).unwrap_err().to_string(),
		]
	}
	fn fails_with(&mut self, input: &str, parts: &[&str]) {
		for text in self.fails(input) {
			for part in parts {
				assert!(text.contains(part), "`{part}` is not in: {text}");
			}
		}
	}
}

const WORDS: &str = "\
struct Part { fields }
impl Part {
	fn set(self, key, value) {
		let fields = self.fields.clone();
		fields.insert(key, value);
		Part { fields }
	}
	fn get(self, key) { self.fields[key] }
}
pub fn part(name) { Part { fields: #{ name } } }
pub fn fails(x) {
	x.missing()
}
";

#[test]
fn a_file_beside_the_session_gives_later_inputs_its_words() {
	let files = Files::new("words");
	files.write("words.rn", WORDS);
	let mut both = files.both();
	both.shows("mod words;", "()");
	both.shows(r#"words::part("a").set("n", 2).get("n")"#, "2");
	// a value made by one input answers to the module's methods in another
	both.shows(r#"let kept = words::part("b");"#, "()");
	both.shows(r#"kept.fields["name"]"#, "\"b\"");
	both.shows(r#"let k = kept; k.get("name")"#, "\"b\"");
	both.shows(r#"kept.get("name")"#, "\"b\"");
	both.shows(r#"kept.set("n", 3).get("n") + 1"#, "4");
	both.shows("kept.get(\"name\")", "\"b\"");
	assert_eq!(both.vm.declaration("words").unwrap().0, "module");
	assert_eq!(both.execution.declaration("words").unwrap().0, "module");
}

#[test]
fn methods_are_found_for_kept_values_and_their_aliases() {
	let files = Files::new("kept");
	files.write(
		"m.rn",
		"pub struct Named { x } pub struct Pair(a, b); pub enum Side { Left { x }, Right(x) }
		impl Named { fn next(self) { Named { x: self.x + 1 } } }
		impl Pair { fn sum(self) { self.0 + self.1 } }
		impl Side { fn side(self) { match self { Side::Left { x } => x, Side::Right(x) => 0 - x } } }",
	);
	let mut both = files.both();
	both.shows(
		"mod m; let n = m::Named { x: 1 }; let p = m::Pair(2, 3); let l = m::Side::Left { x: 4 }; let r = m::Side::Right(5);",
		"()",
	);
	both.shows("n.next().next().x", "3");
	both.shows("p.sum()", "5");
	both.shows("(l.side(), r.side())", "(4, -5)");
	both.shows("let other = n; other.next().x", "2");
	// a binding that an input gives another type is not taken for the old one
	both.shows("n = p;", "()");
	both.shows("n.sum()", "5");
	// the same name can hold another type in a later input
	both.shows("let n = m::Named { x: 7 };", "()");
	both.shows("n.next().x", "8");
}

#[test]
fn an_inline_module_and_the_modules_of_a_module_follow_the_file_rule() {
	let files = Files::new("nested");
	files
		.write("a.rn", "pub mod b; pub fn value() { b::value() + 1 }")
		.write("a/b.rn", "pub fn value() { 40 } // no newline at the end")
		.write("inline/deep.rn", "pub fn value() { 5 }")
		.write("both.rn", "pub fn value() { 0 }")
		.write("both/mod.rn", "pub fn value() { 9 }");
	let mut both = files.both();
	both.shows("mod a; a::value()", "41");
	both.shows(
		"mod inline { pub mod deep; pub fn twice() { deep::value() * 2 } } inline::twice()",
		"10",
	);
	both.shows("mod both; both::value()", "9");
	both.shows("a::b::value() + inline::deep::value()", "45");
}

#[test]
fn the_file_is_read_when_the_declaration_is_entered() {
	let files = Files::new("again");
	files.write("m.rn", "pub fn value() { 1 }");
	let mut both = files.both();
	both.shows("mod m; m::value()", "1");
	files.write("m.rn", "pub fn value() { 2 }");
	both.shows("m::value()", "1");
	both.shows("mod m; m::value()", "2");
	// a file that no longer compiles leaves the words as they were
	files.write("m.rn", "pub fn value() { let = }");
	both.fails_with("mod m;", &["at m.rn, line 1, column 22"]);
	both.shows("m::value()", "2");
	std::fs::remove_file(files.0.join("m.rn")).unwrap();
	both.shows("m::value()", "2");
	both.fails_with(
		"\nmod m;",
		&["File not found", "m.rn", "at input 7, line 2, column 1"],
	);
	both.shows("m::value()", "2");
}

#[test]
fn a_changed_type_needs_a_reset_and_other_words_do_not() {
	let files = Files::new("types");
	files.write("m.rn", "pub struct P { x } pub fn p() { P { x: 1 } }");
	let mut both = files.both();
	both.shows("mod m; let p = m::p(); p.x", "1");
	files.write(
		"m.rn",
		"pub struct P { x } pub struct Q { y } impl P { fn y(self) { self.x + 6 } } pub fn p() { P { x: 1 } }",
	);
	both.shows("mod m; p.y()", "7");
	files.write("m.rn", "pub struct P { x, y } pub struct Q { y }");
	both.fails_with(
		"mod m;",
		&["refused", "`m::P` is a type whose shape changed"],
	);
	files.write("m.rn", "pub struct P { x }");
	both.fails_with("mod m;", &["`m::Q` is a type whose shape changed"]);
	both.fails_with("fn m() { 1 }", &["is a type whose shape changed"]);
	both.shows("p.y()", "7");
	both.vm.reset();
	both.execution.reset();
	files.write("m.rn", "pub struct P { x, y }");
	both.shows("mod m; m::P { x: 1, y: 2 }.y", "2");
}

/// A failed input declares nothing, but a value of its type can stay in a
/// vector of an earlier input.
#[test]
fn a_type_of_a_failed_input_stays_what_it_was() {
	let files = Files::new("failed");
	for (fails, failure) in [
		("panic!(\"stop\")", "Panicked: stop"),
		// the legacy engine names the types here, and not the error
		("Err(\"stop\")?", ""),
	] {
		let mut both = files.both();
		both.shows("let saved = [];", "()");
		// a module that is new, one that is kept, a struct, an enum and a
		// type in a function
		both.shows("mod kept { pub fn n() { 7 } }", "()");
		both.fails_with(
			&format!(
				"mod m {{ pub struct L {{ x }} }} saved.push(m::L {{ x: 1 }});
				mod kept {{ pub fn n() {{ 8 }} pub struct L {{ x }} impl L {{ fn part(self) {{ self.x }} }} }}
				saved.push(kept::L {{ x: 42 }});
				struct S {{ a }} saved.push(S {{ a: 3 }});
				enum E {{ A, B }} saved.push(E::B);
				fn f() {{ struct A {{ x }} A {{ x: 5 }} }} saved.push(f());
				{fails}"
			),
			&[failure],
		);
		both.shows("(kept::n(), saved.len())", "(7, 5)");
		for (changed, path) in [
			("mod m { pub struct L { y } }", "m::L"),
			("mod m { pub enum L { X } }", "m::L"),
			(
				"mod kept { pub fn n() { 9 } pub struct L { y } }",
				"kept::L",
			),
			("struct S { b }", "S"),
			("enum E { B, A }", "E"),
			("fn f() { struct A { y } A { y: 5 } }", "f"),
		] {
			both.fails_with(changed, &["refused", &format!("`{path}` "), ":reset"]);
		}
		// refused inputs did not run, so they hold nothing
		both.shows("(kept::n(), saved.len(), saved[0].x)", "(7, 5, 1)");
		// the same type again is the same type, and holds from now on
		both.shows(
			"mod kept { pub fn n() { 9 } pub struct L { x } impl L { fn part(self) { self.x } } }
			(kept::n(), kept::L { x: 6 }.part(), saved[1].x)",
			"(9, 6, 42)",
		);
		both.fails_with("mod kept { pub fn n() { 9 } }", &["`kept::L` is a type"]);
		both.shows("struct S { a } saved[2].a", "3");
		both.fails_with("struct S { b }", &["`S` is a type whose shape changed"]);
		// a module without the type stays possible, and does not free its path
		both.shows("mod m { pub fn n() { 1 } } m::n()", "1");
		both.fails_with("mod m { pub struct L { y } }", &["`m::L` is a type"]);
		both.vm.reset();
		both.execution.reset();
		both.shows("mod m { pub struct L { y } } m::L { y: 2 }.y", "2");
		both.shows("struct S { b } S { b: 4 }.b", "4");
	}
}

/// An input that does not compile has made no value.
#[test]
fn a_type_of_an_input_that_never_ran_may_change() {
	let files = Files::new("never-ran");
	let mut both = files.both();
	both.fails_with("struct L { x } nowhere", &["nowhere"]);
	both.shows("struct L { y } L { y: 2 }.y", "2");
}

/// What a formatter moves is no part of a type.
#[test]
fn spaces_comments_and_a_last_comma_are_not_a_shape() {
	let files = Files::new("spaces");
	files.write(
		"m.rn",
		"pub struct P{x,y} pub struct Q(a); pub enum E{A,B(v)} pub fn f(){struct T{x} T{x:1}}",
	);
	let mut both = files.both();
	both.shows("mod m; let p = m::P{x:1,y:2}; let t = m::f();", "()");
	files.write(
		"m.rn",
		"// words\npub struct P {\n\tx, // the first\n\ty,\n}\npub struct Q(a,);\npub enum E {\n\tA,\n\tB(v),\n}\npub fn f() {\n\t/* one */\n\tstruct T { x }\n\tT { x: 1 }\n}\n",
	);
	both.shows("mod m; (p.x, p.y, t.x, m::f().x)", "(1, 2, 1, 1)");
	both.shows("struct S{a}", "()");
	both.shows("struct S { a, } /* the same */", "()");
	let others = "pub struct Q(a); pub enum E{A,B(v)} pub fn f(){struct T{x} T{x:1}}";
	for changed in ["P { y, x }", "P { x }", "P { xy }", "P(x, y);"] {
		files.write("m.rn", &format!("pub struct {changed} {others}"));
		both.fails_with(
			"mod m;",
			&["refused", "`m::P` is a type whose shape changed"],
		);
	}
	both.fails_with("struct S(a);", &["`S` is a type whose shape changed"]);
	// the text of a refusal fits a declaration of another kind
	both.shows("fn g() { struct A { x } A { x: 1 } }", "()");
	for other in ["mod g { }", "struct g;", "fn g() { 1 }"] {
		both.fails_with(other, &["`g` was declared with a type in its body; :reset"]);
	}
}

/// A template's literal can spell the tokens of its expression. Here one of
/// two such blocks is the literal, and the other declares the type.
#[test]
fn a_literal_that_spells_a_type_is_not_that_type() {
	let block = |field: &str| {
		format!(
			"{{\nstruct\nL\n{{\n{field}\n}}\ns\n.\npush\n(\nL\n{{\n{field}\n:\n1\n}}\n)\n;\n0\n}}"
		)
	};
	let (x, y) = (block("x"), block("y"));
	let first = format!("fn f() {{ let s = []; let t = `${{{x}}}{y}`; s[0] }}");
	let second = format!("fn f() {{ let s = []; let t = `{x}${{{y}}}`; s[0] }}");
	let files = Files::new("literals");
	for (declared, field, other) in [(&first, "x", &second), (&second, "y", &first)] {
		let mut both = files.both();
		both.shows(declared, "()");
		both.shows(&format!("let old = f(); old.{field}"), "1");
		both.fails_with(other, &["`f` was declared with a type in its body"]);
		both.shows(declared, "()");
		both.shows(&format!("f().{field}"), "1");
	}
}

#[test]
fn every_form_of_a_struct_is_a_shape_of_its_own() {
	let files = Files::new("forms");
	let forms = [
		"pub struct A;",
		"pub struct A {}",
		"pub struct A();",
		"pub struct A { x }",
		"pub struct A(x);",
	];
	for first in forms {
		for second in forms {
			let mut both = files.both();
			files.write("m.rn", first);
			both.shows("mod m;", "()");
			files.write("m.rn", second);
			if first == second {
				both.shows("mod m;", "()");
			} else {
				both.fails_with("mod m;", &["`m::A` is a type whose shape changed"]);
			}
		}
	}
}

/// The path of a type in a body counts the blocks around it, so a change of
/// the body is refused, in a file and for a function of the session itself.
#[test]
fn a_body_with_a_type_in_it_is_kept_as_it_was() {
	let bodies = [
		(
			"f",
			"pub fn f() { struct A { x } A { x: 42 } }",
			"pub fn f() { struct A { y } A { y: 3 } }",
		),
		(
			"f",
			"pub fn f() { enum A { V(x) } A::V(42) }",
			"pub fn f() { enum A { V(x, y) } A::V(3, 4) }",
		),
		(
			"f",
			"pub fn f() { struct A { x } A { x: 42 } }",
			"pub fn f() { 3 }",
		),
		(
			"f",
			"pub fn f() { `${{ struct A { x } A { x: 1 }.x }}` }",
			"pub fn f() { `${{ struct A { y } A { y: 1 }.y }}` }",
		),
	];
	let files = Files::new("bodies");
	for (name, first, second) in bodies {
		let mut both = files.both();
		files.write("m.rn", &format!("{first} pub fn g() {{ 1 }}"));
		both.shows("mod m;", "()");
		let refused = format!("`m::{name}` was declared with a type in its body; :reset");
		files.write("m.rn", second);
		both.fails_with("mod m;", &["refused", &refused]);
		// the rest of the file may change
		files.write("m.rn", &format!("pub fn g() {{ 2 }} {first}"));
		both.shows("mod m; m::g()", "2");
		let (first, second) = (first.replace("pub ", ""), second.replace("pub ", ""));
		both.shows(&first, "()");
		both.shows(&first, "()");
		both.fails_with(
			&second,
			&[&format!("`{name}` was declared with a type in its body")],
		);
	}
	// a function may get a type; a name may not turn into one
	let mut both = files.both();
	both.shows("fn f() { 1 }", "()");
	both.shows("fn f() { struct A { x } A { x: 1 }.x }", "()");
	both.shows("f()", "1");
	both.fails_with(
		"struct f { x }",
		&["`f` was declared with a type in its body"],
	);
	let method = |field: &str| {
		format!("pub struct C {{ v }} impl C {{ pub_ }} impl C {{ fn part(self) {{ struct L {{ {field} }} L {{ {field}: 1 }} }} }}")
			.replace("pub_", "fn other(self) { 1 }")
	};
	files.write("m.rn", &method("x"));
	both.shows("mod m;", "()");
	files.write("m.rn", &method("y"));
	both.fails_with(
		"mod m;",
		&["`impl m::C` was declared with a type in its body"],
	);
}

/// The path of a type in a method starts with that of the receiver. An import
/// can give the name of the receiver to another type while the block, or even
/// its whole file, stays the same.
#[test]
fn a_type_in_a_method_needs_its_receiver_beside_it() {
	let types = "pub struct A { a } pub struct B { b }";
	let local = "fn f(self) { struct L { x } impl L { fn next(self) { self.x } } L { x: 1 } }";
	let files = Files::new("receivers");
	files.write(
		"m/names.rn",
		"pub use super::A as X; pub use super::B as Y;",
	);
	for (imports, block) in [
		("use self::A as X;", format!("impl X {{ {local} }}")),
		(
			"pub mod names; use self::names::X;",
			format!("impl X {{ {local} }}"),
		),
		(
			"pub mod names; use self::names::*;",
			format!("impl X {{ {local} }}"),
		),
		(
			"pub mod names;",
			format!("impl self::names::X {{ {local} }}"),
		),
		(
			"use self::A as X;",
			format!("fn g() {{ impl X {{ {local} }} }}"),
		),
		(
			"use self::A as X;",
			format!("fn g() {{ `${{{{ impl X {{ {local} }} 1 }}}}` }}"),
		),
		("", format!("const C = {{ impl A {{ {local} }} 1 }};")),
	] {
		let mut both = files.both();
		files.write("m.rn", &format!("{types}\n{imports}\n{block}"));
		both.fails_with(
			"mod m;",
			&[
				"refused",
				"declared beside it in the module",
				"m.rn, line 3",
			],
		);
		both.shows("1 + 1", "2");
	}
	let mut both = files.both();
	both.fails_with(
		&format!("fn g() {{ impl crate::m::A {{ {local} }} }}"),
		&["refused", "declared beside it in the module"],
	);
	// beside its type the block is accepted, and stays as it was
	files.write("m.rn", &format!("{types} impl A {{ {local} }}"));
	both.shows("mod m; let v = m::A { a: 1 }.f(); v.next()", "1");
	files.write(
		"m.rn",
		&format!("{types} fn other() {{ 1 }} impl A {{ {local} }}"),
	);
	both.shows("mod m; v.next()", "1");
	files.write("m.rn", &format!("{types} impl B {{ {local} }}"));
	both.fails_with(
		"mod m;",
		&["`impl m::A` was declared with a type in its body"],
	);
	// and so nothing else can take the name of the type
	files.write(
		"m.rn",
		&format!(
			"pub struct A {{ a }} pub mod n {{ pub struct A {{ z }} }} use self::n::A; impl A {{ {local} }}"
		),
	);
	files
		.both()
		.fails_with("mod m;", &["can refer to multiple things"]);
	files.write(
		"m.rn",
		&format!(
			"pub struct A {{ a }} pub mod n {{ pub struct A {{ z }} }} use self::n::*; impl A {{ {local} }}"
		),
	);
	files
		.both()
		.fails_with("mod m;", &["can refer to multiple things"]);
	// an `impl` without a type in it may name its receiver in any way
	let mut both = files.both();
	files.write(
		"m.rn",
		&format!("{types} use self::A as X; impl X {{ fn part(self) {{ self.a }} }}"),
	);
	both.shows("mod m; m::A { a: 4 }.part()", "4");
	// a type after a block is not in it
	files.write(
		"m.rn",
		"pub struct A { a } impl A { fn g(self) {
			struct P { x } impl P { fn part(self) { `${self.x}` } } struct Q { x } P { x: 1 }.part()
		} }",
	);
	files.both().shows("mod m; m::A { a: 1 }.g()", "\"1\"");
}

/// The body of each input has the same path, and so would its types.
#[test]
fn a_type_in_a_statement_is_refused() {
	let files = Files::new("statements");
	let mut both = files.both();
	both.shows("mod m { pub struct A { a } } let a = m::A { a: 1 };", "()");
	let method = "impl m::A { fn f(self) { struct L { x } L { x: 1 } } }";
	for input in [
		&format!("let v = {{ {method} a.f() }}; v.x"),
		&format!("let _ = {{ {method} }}; let w = a.f();"),
		&format!("{{ {method} }}"),
		&format!("{{ {method} a.f() }}.x"),
		"let v = { struct L { x } L { x: 1 } }; v.x",
		"let v = { enum L { V(x) } L::V(1) };",
		"let c = || { struct L { x } L { x: 1 } };",
		"if true { struct L { x } L { x: 1 }.x } else { 2 }",
		"`${{ struct L { x } L { x: 1 }.x }}`",
	] {
		both.fails_with(input, &["refused", "not inside of a statement"]);
	}
	both.shows("struct L { x } let v = L { x: 1 }; v.x", "1");
	both.shows("\"a struct or an enum\"", "\"a struct or an enum\"");
	both.shows("a.a", "1");
}

/// A kept value's fields were stored by an earlier input. What this one, or a
/// function it keeps, stores in the same field says nothing about them.
#[test]
fn the_fields_of_a_kept_value_are_never_guessed() {
	let files = Files::new("kept-fields");
	files.write(
		"m.rn",
		"pub struct Hold { v } pub struct A { x } pub struct B { x }
		impl A { fn next(self) { 11 } } impl B { fn next(self) { 22 } }
		pub fn make() { Hold { v: A { x: 1 } } }",
	);
	for (setup, input, right) in [
		(
			"let kept = m::Hold { v: m::B { x: 7 } };",
			"let fresh = m::Hold { v: m::A { x: 1 } }; (fresh.v.next(), kept.v.next())",
			"(11, 22)",
		),
		(
			"let kept = m::make(); let other = kept; other.v = m::B { x: 1 };",
			"kept.v.next()",
			"22",
		),
		(
			"let kept = m::Hold { v: m::B { x: 7 } };",
			"let other = kept; let fresh = m::make(); other.v.next()",
			"22",
		),
	] {
		let mut both = files.both();
		both.shows("mod m;", "()");
		both.shows(setup, "()");
		both.shows(input, right);
	}
}

/// A closure of an earlier input stores into the values that this one makes,
/// and its body is no part of this program.
#[test]
fn a_kept_closure_changes_fields_that_are_never_guessed() {
	let files = Files::new("kept-closures");
	files.write(
		"m.rn",
		"pub struct Hold { v } pub struct A { x } pub struct B { x }
		impl A { fn next(self) { self.x } } impl B { fn next(self) { 0 - self.x } }",
	);
	let store = "|h| { h.v = m::A { x: 7 }; }";
	for (setup, call) in [
		(format!("let f = {store};"), "f(h)"),
		(format!("let f = [{store}];"), "(f[0])(h)"),
		(format!("let f = ({store}, 1);"), "(f.0)(h)"),
		(
			format!("let f = #{{ go: {store} }};"),
			"{ let go = f[\"go\"]; go(h) }",
		),
		(
			format!("struct Keep {{ go }} let f = Keep {{ go: {store} }};"),
			"{ let go = f.go; go(h) }",
		),
		(
			"fn made() { let h = yield 1; h.v = m::A { x: 7 }; yield 2; } let f = made(); f.resume(());".to_owned(),
			"f.resume(h)",
		),
	] {
		let mut both = files.both();
		both.shows("mod m;", "()");
		both.shows(&setup, "()");
		both.shows(
			&format!("let h = m::Hold {{ v: m::B {{ x: 1 }} }}; {call}; h.v.next()"),
			"7",
		);
	}
	// The callbacks of a `Result` use the same proof, without a module.
	let mut both = files.both();
	both.shows("struct Hold { v }", "()");
	both.shows("let f = |h, x| { h.v = x; };", "()");
	let input =
		|x: &str| format!("let h = Hold {{ v: Ok(1) }}; f(h, {x}); h.v.and_then(|x| Ok(x + 1))");
	both.shows(&input("Ok(7)"), "Ok(8)");
	both.fails(&input("Some(7)"));
}

/// A closure or a generator can be kept and run after a later input, or a
/// closure from one, has stored something else in the field that it reads.
#[test]
fn kept_code_never_guesses_the_fields_it_reads() {
	let files = Files::new("kept-code");
	files.write(
		"m.rn",
		"pub struct Hold { v } pub struct A { x } pub struct B { x }
		impl A { fn next(self) { self.x } } impl B { fn next(self) { 0 - self.x } }",
	);
	let cases: [(&[&str], &str); 3] = [
		(
			&[
				"mod m;",
				"let f = |edit| { let h = m::Hold { v: m::A { x: 1 } }; edit(h); h.v.next() };",
				"f(|h| { h.v = m::B { x: 7 }; })",
			],
			"-7",
		),
		(
			&[
				"mod m;",
				"fn make(s) { let h = m::Hold { v: m::A { x: 1 } }; s.push(h); yield 1; s.push(h.v.next()); yield 2; }
				let s = []; let g = make(s); g.resume(()); s[0].v.x",
				"fn make(s) { 0 } s[0].v = m::B { x: 7 };",
				"g.resume(()); s[1]",
			],
			"-7",
		),
		(
			&[
				"struct Hold { v }",
				"let f = |edit| { let h = Hold { v: Ok(1) }; edit(h); h.v.and_then(|x| Ok(x + 1)) };",
				"f(|h| { h.v = Ok(7); })",
			],
			"Ok(8)",
		),
	];
	for (inputs, right) in cases {
		let mut both = files.both();
		let limits = crate::format::Limits::default();
		let mut last = String::new();
		for input in inputs {
			let value = both.vm.eval(input).unwrap_or_else(|e| panic!("{e}"));
			last = crate::format::render(&value, Some(&both.vm.fields()), &limits);
		}
		assert_eq!(last, right);
		// The execution engine chooses the method from the value it finds.
		let mut last = None;
		for input in inputs {
			last = both.execution.eval_rendered(input, &limits).unwrap();
		}
		assert_eq!(last.as_deref(), Some(right));
	}
}

#[test]
fn an_error_in_a_file_is_placed_in_that_file() {
	let files = Files::new("places");
	files
		.write("words.rn", WORDS)
		.write("outer/inner.rn", "\n\npub fn fails(x) { x.missing() }")
		.write("outer.rn", "pub mod inner;")
		.write("wrong.rn", "pub fn a() { 1 }\npub fn b() { nowhere }");
	let mut both = files.both();
	both.shows("mod words; mod outer;", "()");
	both.fails_with(
		"words::fails(1)",
		&[
			"runtime error at words.rn, line 12, column 2",
			"x.missing()",
		],
	);
	both.fails_with(
		"outer::inner::fails(1)",
		&["at outer/inner.rn, line 3, column 19"],
	);
	both.fails_with(
		"mod wrong;",
		&["at wrong.rn, line 2, column 14", "pub fn b() { nowhere }"],
	);
	// a position in the input that follows a file is still in the input
	both.fails_with("mod outer; 1.missing()", &["at input 5, line 1, column 12"]);
	// both engines name the method from the file's own text
	for text in both.fails("words::fails(1)") {
		assert!(text.contains("missing"), "{text}");
	}
}

#[test]
fn what_a_module_may_hold_is_bounded() {
	let files = Files::new("bounds");
	files.write("big.rn", &format!("// {}", "x".repeat(ALLOWANCE)));
	let mut both = files.both();
	both.fails_with(
		"mod big;",
		&["262144 bytes", "at input 1, line 1, column 1"],
	);
	let deep = format!("{}{}", "mod d { ".repeat(DEPTH + 1), "}".repeat(DEPTH + 1));
	both.fails_with(&deep, &["modules nest deeper than 16"]);
	both.shows("40 + 2", "42");
}

#[test]
fn other_items_are_still_refused() {
	let files = Files::new("others");
	let mut both = files.both();
	for input in ["use std::string::String;", "impl S { fn f(self) {} }"] {
		both.fails_with(
			input,
			&["refused: a session accepts fn, const, struct, enum, and mod"],
		);
	}
}

#[test]
fn a_reset_forgets_the_files() {
	let files = Files::new("reset");
	files.write("words.rn", WORDS);
	let mut both = files.both();
	both.shows("mod words;", "()");
	assert!(both.vm.retained_bytes() > 2 * WORDS.len());
	assert!(both.execution.retained_bytes() > 2 * WORDS.len());
	both.vm.reset();
	both.execution.reset();
	assert_eq!(both.vm.retained_bytes(), 0);
	assert_eq!(both.execution.retained_bytes(), 0);
	both.fails_with("words::part(1)", &["words"]);
}

/// A generator holds the code that made it. Entering its module again, with
/// another body, changes the generators made after that and no earlier one.
#[test]
fn a_generator_of_a_module_is_kept_between_inputs() {
	let files = Files::new("generator");
	files.write(
		"steps.rn",
		"pub struct Step { n }
pub fn count(to) { let n = 0; while n < to { yield n; n += 1; } }
pub fn steps() { yield Step { n: 1 }; yield Step { n: 2 }; }",
	);
	let mut both = files.both();
	both.shows("mod steps;", "()");
	both.shows(
		"let kept = steps::count(5); let made = steps::steps();",
		"()",
	);
	both.shows("kept.next()", "Some(0)");
	both.shows("kept.next()", "Some(1)");
	both.shows("made.next().unwrap().n", "1");

	files.write(
		"steps.rn",
		"pub struct Step { n }
pub fn count(to) { yield to * 10; }
pub fn steps() { yield Step { n: 7 }; }",
	);
	both.shows("mod steps;", "()");
	both.shows("kept.next()", "Some(2)");
	both.shows("made.next().unwrap().n", "2");
	both.shows("made.next().is_none()", "true");
	both.shows("let sum = 0; for n in kept { sum += n; } sum", "7");
	// the loop took it, on both engines
	both.fails_with("kept.next()", &["it has been moved"]);
	both.shows("steps::count(5).next()", "Some(50)");
	both.shows("steps::steps().next().unwrap().n", "7");
}

/// A script method named `next` gives `kept.next()` two meanings. The value
/// decides: a kept generator never takes the script's method.
#[test]
fn a_kept_generator_advances_beside_a_method_of_its_name() {
	let files = Files::new("generator-name");
	files.write(
		"steps.rn",
		"pub fn count(to) { let n = 0; while n < to { yield n; n += 1; } }",
	);
	files.write(
		"other.rn",
		"pub struct Other; impl Other { fn next(self) { 100 } }",
	);
	let mut both = files.both();
	both.shows("mod steps;", "()");
	both.shows("let kept = steps::count(5);", "()");
	both.shows("kept.next()", "Some(0)");
	both.shows("mod other;", "()");
	both.shows("kept.next()", "Some(1)");
	both.shows("other::Other.next()", "100");
	both.shows("let sum = 0; for n in kept { sum += n; } sum", "9");
}

/// A native module that brings one in Rune.
fn with_script() -> Both {
	let context = || {
		let mut context = context();
		let mut module = rune::Module::with_crate("words").unwrap();
		module.host_function("twice", |n: i64| n * 2).unwrap();
		module.script("part", WORDS).unwrap();
		context.install(module).unwrap();
		context
	};
	Both {
		vm: Session::new(context()).unwrap(),
		execution: DomainSession::new(context(), DEFAULT_CEILING).unwrap(),
	}
}

#[test]
fn a_kept_value_of_a_native_modules_script_keeps_its_methods() {
	let mut both = with_script();
	both.shows("words::twice(4)", "8");
	both.shows(r#"let kept = words::part::part("a");"#, "()");
	// None of these names the module.
	both.shows(r#"kept.set("n", 2).get("n")"#, "2");
	both.shows("let list = [kept]; let map = #{ kept: kept };", "()");
	both.shows(r#"list[0].get("name")"#, "\"a\"");
	both.shows(r#"map.kept.set("n", 5).get("n")"#, "5");
	both.shows("fn made(name) { words::part::part(name) }", "()");
	both.shows(r#"made("b").get("name")"#, "\"b\"");
}

#[test]
fn a_failed_input_can_leave_a_value_of_a_script() {
	let mut both = with_script();
	both.shows("let list = [];", "()");
	both.fails_with(
		r#"list.push(words::part::part("a")); list[9]"#,
		&["runtime error"],
	);
	both.shows(r#"list[0].get("name")"#, "\"a\"");
	// One that does not compile made no value and loads nothing.
	let mut both = with_script();
	both.fails_with("words::part::part(1); missing", &["missing"]);
	assert!(both.vm.scripts.is_empty() && both.execution.scripts().is_empty());
}

#[test]
fn a_later_input_that_leaves_out_an_argument_fails() {
	let mut both = with_script();
	both.shows(r#"let kept = words::part::part("a");"#, "()");
	both.fails_with(
		"words::part::part()",
		&["Wrong number of arguments 0, expected 1", "input 2, line 1"],
	);
	both.shows("fn made() { words::part::part() }", "()");
	both.fails_with("made()", &["Wrong number of arguments 0, expected 1"]);
}

#[test]
fn a_reset_forgets_the_scripts() {
	let mut both = with_script();
	both.shows(r#"let kept = words::part::part("a");"#, "()");
	assert_eq!(
		(both.vm.scripts.len(), both.execution.scripts().len()),
		(1, 1)
	);
	both.vm.reset();
	both.execution.reset();
	assert!(both.vm.scripts.is_empty() && both.execution.scripts().is_empty());
	both.shows("1 + 1", "2");
	assert!(both.vm.scripts.is_empty() && both.execution.scripts().is_empty());
	both.shows(r#"words::part::part("b").get("name")"#, "\"b\"");
}

#[test]
fn an_error_in_a_script_is_placed_at_the_call_in_the_input() {
	let mut both = with_script();
	both.fails_with(
		"let a = 1;\n  words::part::fails(a)",
		&["input 1, line 2, column 3", "missing"],
	);
	both.shows("fn calls(x) {\n  words::part::fails(x)\n}", "()");
	both.fails_with("calls(1)", &["input 2, line 2, column 3", "missing"]);
	both.fails_with(
		"words::part::nothing()",
		&["input 4, line 1, column 1", "nothing"],
	);
}

/// `rnx eval` runs one input in a session of its own.
#[test]
fn an_error_in_a_script_is_placed_at_the_call_in_a_one_shot_input() {
	use crate::engine::{EngineChoice, Options};
	for choice in [EngineChoice::Auto, EngineChoice::Legacy] {
		for (input, place) in [
			(
				"let a = 1;\n  words::part::fails(a)",
				"input 1, line 2, column 3",
			),
			(
				"fn calls(x) {\n  words::part::fails(x)\n}\ncalls(1)",
				"input 1, line 2, column 3",
			),
			("let a = 1;\n  a.missing()", "input 1, line 2, column 3"),
		] {
			let options = Options {
				choice,
				debug: false,
				native: false,
			};
			let error = with_script().vm.eval_one_shot(input, options);
			let text = error.err().expect("the input fails").to_string();
			assert!(
				text.contains(place) && text.contains("missing"),
				"{choice:?}: {input}: {text}"
			);
		}
	}
}

/// The offset of the error is one in the module. The input is long enough to
/// have a statement there too.
#[test]
fn a_script_that_does_not_compile_has_no_place_in_the_input() {
	let context = || {
		let mut context = context();
		let mut module = rune::Module::with_crate("words").unwrap();
		let above = "// a line\n".repeat(80);
		let source = format!("{above}pub fn one() {{\n\tunknown_name\n}}\n");
		module.script("part", source.leak()).unwrap();
		context.install(module).unwrap();
		context
	};
	let mut both = Both {
		vm: Session::new(context()).unwrap(),
		execution: DomainSession::new(context(), DEFAULT_CEILING).unwrap(),
	};
	let input = format!("{}words::part::one()", "let a = 1;\n".repeat(200));
	for text in both.fails(&input) {
		assert!(text.contains("unknown_name"), "{text}");
		assert!(text.contains("position not in your input"), "{text}");
	}
}

#[test]
fn a_module_of_the_session_goes_before_the_native_one() {
	let files = Files::new("own");
	files.write("part.rn", "pub fn part(n) { n + 1 }");
	let mut both = with_script();
	both.vm = both.vm.in_directory(&files.0);
	both.execution = both.execution.in_directory(&files.0);
	both.shows("mod part;", "()");
	both.shows("part::part(1)", "2");
	assert!(both.vm.scripts.is_empty() && both.execution.scripts().is_empty());
	both.shows(r#"words::part::part("a").get("name")"#, "\"a\"");
	both.shows("part::part(2)", "3");
}
