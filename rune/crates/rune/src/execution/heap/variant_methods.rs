//! C17a Option and Result methods over owned variant payloads.
use super::{FormatLimits, Payload, Store};
use crate::alloc::{Box, String};
use crate::execution::error::{Error, ErrorKind, Result, TypeName};
use crate::execution::value::{Type, Value};
use crate::function::variant::{Family, Method};

/// What a certified Option or Result method produced. A panic carries its
/// complete stock message; every other failure is an ordinary error.
pub(crate) enum VariantOutcome {
	Value(Value),
	Panic(Box<str>),
}

impl Store {
	pub(crate) fn is_readable(&self, value: Value) -> Result<bool> {
		let Value::Heap(h) = value else {
			return Ok(true);
		};
		let entry = self.entry(h)?;
		let payload = entry
			.payload
			.as_ref()
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "readable value"))?;
		if payload.is_utf8_error() {
			return Ok(!self.utf8_error_taken(h)?);
		}
		Ok(entry.readers != super::sorting::EXCLUSIVE && !matches!(payload, Payload::Moved(_)))
	}

	/// Whether nothing reads or holds `value`, which has not moved.
	pub(crate) fn is_writable(&self, value: Value) -> Result<bool> {
		let free = match value {
			Value::Heap(h) => self.entry(h)?.readers == 0,
			_ => true,
		};
		Ok(free && self.is_readable(value)?)
	}

	/// Check the conversion at the native callback boundary without invalidating aliases.
	pub(crate) fn check_callback_conversion(
		&self,
		value: Value,
		expected: crate::execution::error::TypeName,
	) -> Result<()> {
		use crate::execution::error::{Detail, MovedAccess};
		let found = self
			.diagnostic_type(value)
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "callback operand"))?;
		if found != expected {
			return Err(
				super::err(ErrorKind::Type).with_detail(Detail::ExpectedType { expected, found })
			);
		}
		if let Value::Heap(h) = value {
			let entry = self.entry(h)?;
			if entry.readers != 0 {
				return Err(super::sorting::conflict(
					super::sorting::Access::Take,
					entry,
				));
			}
			if !self.is_readable(value)? {
				return Err(
					super::err(ErrorKind::AccessConflict).with_detail(Detail::Moved {
						access: MovedAccess::Take,
					}),
				);
			}
		}
		Ok(())
	}

	/// Runs `method` on an evaluated receiver. `message` is the `expect` argument.
	/// Unwrapping retains and returns the payload handle itself, never a copy.
	/// The error of a method of a variant on a receiver that cannot be read: a
	/// type without the method is named first.
	#[cold]
	#[inline(never)]
	pub(super) fn unread_variant(
		&self,
		unread: Error,
		receiver: Value,
		method: crate::Hash,
		has_method: impl Fn(Family) -> bool,
	) -> Result<Error> {
		let family = match self.diagnostic_type(receiver) {
			Some(TypeName::Option) => Some(Family::Option),
			Some(TypeName::Result) => Some(Family::Result),
			_ => None,
		};
		if family.is_some_and(has_method) {
			Ok(unread)
		} else {
			self.text_missing(receiver, method)
		}
	}
	#[cold]
	#[inline(never)]
	pub(crate) fn variant_method(
		&mut self,
		method: Method,
		receiver: Value,
		message: Option<Value>,
		limits: &FormatLimits,
	) -> Result<VariantOutcome> {
		let parts = match receiver {
			Value::Heap(h) => match self.payload(h) {
				Ok(Payload::Variant {
					tag,
					success,
					payload,
				}) => match tag {
					Type::Option => Some((Family::Option, *success, *payload)),
					Type::Result => Some((Family::Result, *success, *payload)),
					_ => None,
				},
				Ok(_) => None,
				Err(unread) => {
					let has_method = |family| method.provided_by(family);
					return Err(self.unread_variant(
						unread,
						receiver,
						method.hash(),
						has_method,
					)?);
				}
			},
			_ => None,
		};
		let Some((family, success, payload)) =
			parts.filter(|(family, ..)| method.provided_by(*family))
		else {
			return Err(self.text_missing(receiver, method.hash())?);
		};
		let flag = |value: bool| Ok(VariantOutcome::Value(Value::Bool(value)));
		match method {
			Method::IsSome | Method::IsOk => return flag(success),
			Method::IsNone | Method::IsErr => return flag(!success),
			Method::Unwrap | Method::Expect => (),
		}
		if success {
			let value = payload.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "variant"))?;
			self.retain(value)?;
			return Ok(VariantOutcome::Value(value));
		}
		let mut text = match (method, message) {
			(Method::Expect, Some(message)) => {
				self.format_value_with_limits(message, false, limits)?
			}
			(Method::Unwrap, None) => String::try_from(match family {
				Family::Option => "Called `Option::unwrap()` on a `None` value",
				Family::Result => "Called `Result::unwrap()` on an `Err` value: ",
			})?,
			_ => {
				return Err(Error::new(
					ErrorKind::InvalidCode,
					"variant method operands",
				))
			}
		};
		if family == Family::Result {
			let error = payload.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "variant"))?;
			let debug = self.format_error(error, limits)?;
			if method == Method::Expect {
				text.try_push_str(": ")?;
			}
			text.try_push_str(&debug)?;
		}
		if text.len() > limits.bytes {
			return Err(Error::new(ErrorKind::FormatLimit, "variant panic message"));
		}
		Ok(VariantOutcome::Panic(Box::try_from(text.as_str())?))
	}
}
