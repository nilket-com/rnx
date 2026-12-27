use super::*;
use crate::function::text::parse::Target;
use core::char::ParseCharError;
use core::num::{ParseFloatError, ParseIntError};

/// A built-in leaf with the stock native identity and no adapter payload.
#[derive(Debug)]
pub(super) enum ParseError {
	Integer(ParseIntError),
	Float(ParseFloatError),
	Char(ParseCharError),
	/// `FromUtf8Error`. No script can reach the bytes or the position. Every
	/// operation but a second take still works on it after it was taken, so the
	/// entry stays and records that instead of becoming a moved value.
	Utf8 {
		taken: bool,
	},
}

impl Store {
	#[cold]
	#[inline(never)]
	pub(crate) fn parse_number(&mut self, input: Value, target: Target) -> Result<Value> {
		let Ok(text) = self.text(input) else {
			return Err(self.no_text_receiver(input, target.hash())?);
		};
		let parsed = match target {
			Target::I64 => text.parse().map(Value::I64).map_err(ParseError::Integer),
			Target::F64 => text.parse().map(Value::F64).map_err(ParseError::Float),
			Target::Char => text.parse().map(Value::Char).map_err(ParseError::Char),
		};
		self.parsed(parsed)
	}

	/// The script value of what a parse gave. Inlined because a call of its own
	/// costs every `String::parse` 20 instructions.
	#[inline(always)]
	pub(super) fn parsed(
		&mut self,
		parsed: core::result::Result<Value, ParseError>,
	) -> Result<Value> {
		match parsed {
			Ok(value) => self.variant(Type::Result, true, Some(value)),
			Err(error) => self.number_parse_error(error),
		}
	}

	fn number_parse_error(&mut self, error: ParseError) -> Result<Value> {
		let (target, name) = match &error {
			ParseError::Integer(_) => (Target::I64, "std::num::ParseIntError"),
			ParseError::Float(_) => (Target::F64, "std::num::ParseFloatError"),
			ParseError::Char(_) => (Target::Char, "std::char::ParseCharError"),
			ParseError::Utf8 { .. } => return Err(err(ErrorKind::InvalidCode)),
		};
		let host = host_value::HostValue::from_parse_error(error);
		self.host_room(host.bytes, 1)?;
		let nominal = super::super::nominal::intern(target.error_hash().into_inner(), name)?;
		let child = self.admit(Payload::Host {
			tag: Type::Host(nominal),
			value: Box::try_new(host).map_err(crate::alloc::Error::from)?,
		})?;
		let result = self.variant(Type::Result, false, Some(child));
		match (result, self.release(child)) {
			(Ok(result), Ok(())) => Ok(result),
			(Ok(result), Err(error)) => {
				let _ = self.release(result);
				Err(error)
			}
			(Err(error), _) => Err(error),
		}
	}
}

#[cfg(test)]
#[test]
fn numeric_parse_rolls_back_an_unpublished_error() {
	for target in Target::ALL {
		// Leave room for the input and its native error, but no Result parent.
		let mut store = Store::new(Limits {
			entries: 2,
			..Limits::default()
		})
		.unwrap();
		let input = store.string("malformed").unwrap();
		let before = store.payload_bytes();
		let error = store.parse_number(input, target).unwrap_err();
		assert_eq!(error.kind, ErrorKind::StoreCapacity);
		assert_eq!((store.live_entries(), store.payload_bytes()), (1, before));
		store.release(input).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[cfg(test)]
#[test]
fn numeric_parse_errors_are_not_adapter_values() {
	use crate as rune;

	#[derive(crate::Any)]
	#[rune(item = ::parse_test)]
	struct AdapterLeaf;

	let mut store = Store::new(Limits::default()).unwrap();
	let descriptor =
		crate::function::host::opaque::Descriptor::new::<AdapterLeaf>(|_| 0, None).unwrap();
	let native = crate::runtime::Value::new(AdapterLeaf).unwrap();
	let adapted = store.host_value(&native, descriptor).unwrap();
	assert!(store.plain_host_child(adapted).is_err());
	let input = store.string("bad").unwrap();
	for target in Target::ALL {
		let before = store.payload_bytes();
		let result = store.parse_number(input, target).unwrap();
		let (tag, success, Some(error)) = store.variant_parts(result).unwrap() else {
			panic!("missing parse error");
		};
		assert_eq!((tag, success), (Type::Result, false));
		assert_eq!(
			store.payload_bytes() - before,
			size_of::<host_value::HostValue>() + size_of::<Value>()
		);
		assert!(store.plain_host_child(result).is_ok());
		assert!(store.plain_host_child(error).is_ok());
		assert_eq!(
			store.host_snapshot(error).unwrap_err().kind,
			ErrorKind::Type
		);
		store.release(result).unwrap();
		assert_eq!(store.payload_bytes(), before);
	}
	store.release(input).unwrap();
	store.release(adapted).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}
