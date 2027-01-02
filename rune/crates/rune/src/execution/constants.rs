//! Reading constants for the lowering.
use super::{
	error::{Error, ErrorKind, Result},
	value::Value,
};
use crate as rune;
use crate::alloc::String;
use crate::runtime::{ConstNodeKind, ConstValue, Inline};

pub(crate) enum Scalar {
	Primitive(Value),
	Text(String),
}

pub(crate) fn read(value: &ConstValue) -> Result<Scalar> {
	Ok(match value.kind() {
		ConstNodeKind::Inline(value) => Scalar::Primitive(match *value {
			Inline::Unit => Value::Unit,
			Inline::Bool(v) => Value::Bool(v),
			Inline::Char(v) => Value::Char(v),
			Inline::Ordering(v) => Value::Ordering(v),
			Inline::Signed(v) => Value::I64(v),
			Inline::Unsigned(v) => Value::U64(v),
			Inline::Float(v) => Value::F64(v),
			_ => return Err(refused()),
		}),
		ConstNodeKind::String(v) => Scalar::Text(String::try_from(v.as_ref())?),
		_ => return Err(refused()),
	})
}

fn refused() -> Error {
	Error::new(ErrorKind::Unsupported, "restricted scalar constant")
}

// Validate before lowering allocates slots or emits any payload instructions.
pub(crate) fn option_shape(value: &ConstValue) -> Result<Option<bool>> {
	use crate::runtime::TypeHash;
	let ConstNodeKind::Instance {
		hash,
		variant_hash,
		fields,
	} = value.kind()
	else {
		return Ok(None);
	};
	let some = crate::Hash::type_hash(crate::item!(::std::option::Option::Some));
	let none = crate::Hash::type_hash(crate::item!(::std::option::Option::None));
	if *hash != Option::<crate::runtime::Value>::HASH
		&& *variant_hash != some
		&& *variant_hash != none
	{
		return Ok(None);
	}
	let success = *variant_hash == some;
	if *hash != Option::<crate::runtime::Value>::HASH
		|| (*variant_hash != some && *variant_hash != none)
		|| *fields != u32::from(success)
	{
		return Err(Error::new(
			ErrorKind::InvalidCode,
			"malformed Option constant",
		));
	}
	Ok(Some(success))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::runtime::ConstValueBuf;
	#[test]
	fn option_shapes() {
		use crate::runtime::TypeHash;
		let some = crate::Hash::type_hash(crate::item!(::std::option::Option::Some));
		let none = crate::Hash::type_hash(crate::item!(::std::option::Option::None));
		let family = Option::<crate::runtime::Value>::HASH;
		for (hash, variant, count) in [
			(family, some, 0),
			(family, none, 1),
			(family, crate::Hash::EMPTY, 0),
			(crate::runtime::Vec::HASH, some, 1),
			(family, some, 2),
		] {
			let fields = (0..count)
				.map(|_| ConstValueBuf::from(Inline::Signed(1)))
				.collect::<rust_alloc::vec::Vec<_>>();
			let value = ConstValueBuf::instance(hash, variant, fields.iter()).unwrap();
			assert_eq!(
				option_shape(&value).unwrap_err().kind,
				ErrorKind::InvalidCode
			);
		}
		let value =
			ConstValueBuf::instance(family, some, [ConstValueBuf::string("abc").unwrap()]).unwrap();
		assert_eq!(option_shape(&value).unwrap(), Some(true));
		let empty =
			ConstValueBuf::instance(family, none, core::iter::empty::<&ConstValue>()).unwrap();
		assert_eq!(option_shape(&empty).unwrap(), Some(false));
	}
}
