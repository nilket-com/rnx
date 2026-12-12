use crate as rune;
use crate::alloc;
use crate::alloc::prelude::*;
#[cfg(feature = "doc")]
use crate::alloc::{String, Vec};

/// The documentation for a function.
///
/// If the `doc` feature is disabled, this is a zero-sized type.
#[derive(Debug, TryClone)]
pub(crate) struct Docs {
	/// Lines of documentation.
	#[cfg(feature = "doc")]
	docs: Vec<String>,
	/// Names of arguments.
	#[cfg(feature = "doc")]
	arguments: Option<Vec<String>>,
}

impl Docs {
	pub(crate) const EMPTY: Docs = Docs {
		#[cfg(feature = "doc")]
		docs: Vec::new(),
		#[cfg(feature = "doc")]
		arguments: None,
	};

	/// Get arguments associated with documentation.
	#[cfg(feature = "doc")]
	pub(crate) fn args(&self) -> &[String] {
		self.arguments.as_deref().unwrap_or_default()
	}

	/// Get lines of documentation.
	#[cfg(all(feature = "doc", any(feature = "languageserver", feature = "cli")))]
	pub(crate) fn lines(&self) -> &[String] {
		&self.docs
	}

	/// Update documentation.
	#[cfg(feature = "doc")]
	pub(crate) fn set_docs(
		&mut self,
		docs: impl IntoIterator<Item: AsRef<str>>,
	) -> alloc::Result<()> {
		self.docs.clear();

		for line in docs {
			self.docs.try_push(line.as_ref().try_to_owned()?)?;
		}

		Ok(())
	}

	#[cfg(not(feature = "doc"))]
	pub(crate) fn set_docs(&mut self, _: impl IntoIterator<Item: AsRef<str>>) -> alloc::Result<()> {
		Ok(())
	}

	/// Update arguments.
	#[cfg(feature = "doc")]
	pub(crate) fn set_arguments(
		&mut self,
		arguments: impl IntoIterator<Item: AsRef<str>>,
	) -> alloc::Result<()> {
		let mut out = self.arguments.take().unwrap_or_default();
		out.clear();

		for argument in arguments {
			out.try_push(argument.as_ref().try_to_owned()?)?;
		}

		self.arguments = Some(out);
		Ok(())
	}

	#[cfg(not(feature = "doc"))]
	pub(crate) fn set_arguments(
		&mut self,
		_: impl IntoIterator<Item: AsRef<str>>,
	) -> alloc::Result<()> {
		Ok(())
	}
}

impl Default for Docs {
	#[inline]
	fn default() -> Self {
		Self::EMPTY
	}
}

#[cfg(test)]
mod tests {
	use crate as rune;
	use crate::module::TypeSpecification;
	use crate::{Any, Module};

	/// First line.
	///
	#[doc = concat!(" Second", " line.")]
	#[rune::function]
	fn echo(input: i64) -> i64 {
		input
	}

	/// Struct docs.
	#[derive(Any)]
	#[rune(item = ::example)]
	struct Example;

	/// Enum docs.
	#[derive(Any)]
	#[rune(item = ::example)]
	enum Kind {
		/// Variant docs.
		#[rune(constructor)]
		One,
	}

	#[test]
	fn registration_strings_follow_rune_doc() -> rune::support::Result<()> {
		let meta = echo()?.statics;
		let mut module = Module::with_crate("example")?;
		module.function_meta(echo)?;
		module.ty::<Example>()?;
		module.ty::<Kind>()?;
		let Some(TypeSpecification::Enum(en)) = &module.types[1].spec else {
			panic!("missing enum");
		};
		assert_eq!(en.variants[0].name, "One");
		#[cfg(feature = "doc")]
		{
			assert_eq!(meta.docs, [" First line.", "", " Second line."]);
			assert_eq!(meta.arguments, ["input"]);
			let docs = &module.items[0].common.docs;
			assert!(docs
				.docs
				.iter()
				.map(|s| s.as_str())
				.eq(meta.docs.iter().copied()));
			assert_eq!(docs.args()[0].as_str(), "input");
			assert_eq!(
				module.types[0].common.docs.docs[0].as_str(),
				" Struct docs."
			);
			assert_eq!(module.types[1].common.docs.docs[0].as_str(), " Enum docs.");
			assert_eq!(en.variants[0].docs.docs[0].as_str(), " Variant docs.");
		}
		#[cfg(not(feature = "doc"))]
		{
			assert!(meta.docs.is_empty());
			assert!(meta.arguments.is_empty());
			assert_eq!(core::mem::size_of::<super::Docs>(), 0);
		}
		Ok(())
	}
}
