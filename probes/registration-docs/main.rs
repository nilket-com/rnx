// The caller's doc feature is deliberately opposite to Rune's.
use rune::macros::{MacroContext, TokenStream};
use rune::{Any, ContextError, Module};

/// registration_function_0439
///
#[doc = concat!("registration_", "concat_0439")]
#[rune::function]
fn identity(registration_argument_0439: i64) -> i64 {
	registration_argument_0439
}

/// registration_macro_0439
#[rune::macro_]
fn ordinary(
	_: &mut MacroContext<'_, '_, '_>,
	_: &TokenStream,
) -> rune::compile::Result<TokenStream> {
	Ok(TokenStream::new())
}

/// registration_attribute_0439
#[rune::attribute_macro]
fn attribute(
	_: &mut MacroContext<'_, '_, '_>,
	_: &TokenStream,
	_: &TokenStream,
) -> rune::compile::Result<TokenStream> {
	Ok(TokenStream::new())
}

/// registration_struct_0439
#[derive(Any)]
#[rune(item = ::probe)]
struct Record;

/// registration_enum_0439
#[derive(Any)]
#[rune(item = ::probe)]
enum Choice {
	/// registration_variant_0439
	#[rune(constructor)]
	First,
}

/// registration_module_0439
#[rune::module(::probe)]
fn module() -> Result<Module, ContextError> {
	let mut m = Module::from_meta(module__meta)?;
	m.ty::<Record>()?;
	m.ty::<Choice>()?;
	m.function_meta(identity)?;
	m.macro_meta(ordinary)?;
	m.macro_meta(attribute)?;
	Ok(m)
}

fn main() {
	let f = identity().unwrap().statics;
	let fields = [
		f.docs,
		f.arguments,
		ordinary().unwrap().docs,
		attribute().unwrap().docs,
		module__meta().unwrap().docs,
	];
	for field in fields {
		assert_eq!(field.is_empty(), cfg!(feature = "doc"));
		println!("{field:?}");
	}
	let mut context = rune::Context::new();
	context.install(module().unwrap()).unwrap();
	std::hint::black_box(context);
}
