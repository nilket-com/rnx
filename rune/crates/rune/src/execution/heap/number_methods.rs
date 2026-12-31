//! C17c numeric providers: stock `FromValue` operand conversion and the stock
//! result for every value.
use super::super::error::{Detail, HostCause, IntTarget, IntValue, TypeName};
use super::*;
use crate::function::number::{Method, Operand, Pair, Receiver};

/// A converted operand.
#[derive(Clone, Copy)]
enum Number {
	I64(i64),
	U64(u64),
	F64(f64),
	Char(char),
	U32(u32),
	I32(i32),
}

/// The longest `f64` Display is a negative subnormal: `-0.`, 323 zeros and
/// at most 17 digits (343 bytes); integers need at most 20.
const TEXT: usize = 352;

struct Text {
	bytes: [u8; TEXT],
	len: usize,
}

impl core::fmt::Write for Text {
	fn write_str(&mut self, s: &str) -> core::fmt::Result {
		let end = self.len.checked_add(s.len()).ok_or(core::fmt::Error)?;
		self.bytes
			.get_mut(self.len..end)
			.ok_or(core::fmt::Error)?
			.copy_from_slice(s.as_bytes());
		self.len = end;
		Ok(())
	}
}

fn coercion(value: IntValue, arg: u8, to: IntTarget) -> Error {
	err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
		cause: HostCause::IntegerCoercion,
		arg,
		value,
		to,
	})
}

/// The functions of `char` that ask what a character is.
#[inline(never)]
fn char_is(method: Method, c: char) -> Option<bool> {
	Some(match method {
		Method::IsAlphabetic => c.is_alphabetic(),
		Method::IsAlphanumeric => c.is_alphanumeric(),
		Method::IsControl => c.is_control(),
		Method::IsLowercase => c.is_lowercase(),
		Method::IsNumeric => c.is_numeric(),
		Method::IsUppercase => c.is_uppercase(),
		Method::IsWhitespace => c.is_whitespace(),
		_ => return None,
	})
}

/// The functions of one `f64` that give an `f64`.
#[inline(never)]
fn float_function(method: Method, x: f64) -> Option<f64> {
	Some(match method {
		Method::Acos => x.acos(),
		Method::Asin => x.asin(),
		Method::Atan => x.atan(),
		Method::Cbrt => x.cbrt(),
		Method::Cos => x.cos(),
		Method::Exp2 => x.exp2(),
		Method::Log2 => x.log2(),
		Method::Log10 => x.log10(),
		Method::Sin => x.sin(),
		Method::Tan => x.tan(),
		Method::ToDegrees => x.to_degrees(),
		Method::ToRadians => x.to_radians(),
		_ => return None,
	})
}

/// The questions about one `f64`.
#[inline(never)]
fn float_is(method: Method, x: f64) -> Option<bool> {
	Some(match method {
		Method::IsFinite => x.is_finite(),
		Method::IsInfinite => x.is_infinite(),
		Method::IsNan => x.is_nan(),
		Method::IsNormal => x.is_normal(),
		Method::IsSubnormal => x.is_subnormal(),
		_ => return None,
	})
}

/// `f64::clamp`, which panics in Rust for limits in the wrong order.
#[inline(never)]
fn clamp(x: f64, min: f64, max: f64) -> Result<Value> {
	if min <= max {
		return Ok(Value::F64(x.clamp(min, max)));
	}
	Err(err(ErrorKind::Panic).with_detail(Detail::Reduction("clamp: min > max, or either was NaN")))
}

impl Store {
	fn number_type(&self, value: Value) -> Result<TypeName> {
		self.diagnostic_type(value)
			.ok_or_else(|| err(ErrorKind::InvalidCode))
	}

	/// Converts operand `arg` as the stock native parameter of type `operand`.
	fn number_operand(&self, value: Value, operand: Operand, arg: u8) -> Result<Number> {
		let expected = match operand {
			Operand::F64 => match value {
				Value::F64(v) => return Ok(Number::F64(v)),
				_ => TypeName::F64,
			},
			Operand::Char => match value {
				Value::Char(v) => return Ok(Number::Char(v)),
				_ => TypeName::Char,
			},
			Operand::Text => return Err(err(ErrorKind::InvalidCode)),
			Operand::I64 | Operand::U64 | Operand::U32 | Operand::I32 => {
				let int = self.integer_operand(value, arg)?;
				let wide = int.wide();
				let (converted, to) = match operand {
					Operand::I64 => (i64::try_from(wide).ok().map(Number::I64), IntTarget::I64),
					Operand::U64 => (u64::try_from(wide).ok().map(Number::U64), IntTarget::U64),
					Operand::U32 => (u32::try_from(wide).ok().map(Number::U32), IntTarget::U32),
					_ => (i32::try_from(wide).ok().map(Number::I32), IntTarget::I32),
				};
				return converted.ok_or_else(|| coercion(int, arg, to));
			}
		};
		Err(self.operand_type(value, expected, arg)?)
	}

	/// The path accepts any value that converts to the registered source
	/// type, including an in-range integer with the other sign.
	pub(super) fn convert_number(&self, value: Value, source: Operand) -> Result<Value> {
		Ok(match self.number_operand(value, source, 0)? {
			Number::I64(n) => Value::F64(n as f64),
			Number::U64(n) => Value::F64(n as f64),
			Number::F64(n) => Value::I64(n as i64),
			_ => return Err(err(ErrorKind::InvalidCode)),
		})
	}

	fn integer_operand(&self, value: Value, arg: u8) -> Result<IntValue> {
		let Some(int) = IntValue::of(value) else {
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
					cause: HostCause::ExpectedNumber,
					arg,
					found: self.number_type(value)?,
				}),
			);
		};
		Ok(int)
	}

	fn operand_type(&self, value: Value, expected: TypeName, arg: u8) -> Result<Error> {
		Ok(
			err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
				cause: HostCause::ExpectedType,
				arg,
				expected,
				found: self.number_type(value)?,
			}),
		)
	}

	/// An argument that a native function takes as `usize`.
	pub(super) fn usize_operand(&self, value: Value, arg: u8) -> Result<usize> {
		let int = self.integer_operand(value, arg)?;
		usize::try_from(int.wide()).map_err(|_| coercion(int, arg, IntTarget::Usize))
	}

	pub(crate) fn qualified_cmp(&self, tag: Type, lhs: Value, rhs: Value) -> Result<Value> {
		let operand = match tag {
			Type::I64 => Operand::I64,
			Type::U64 => Operand::U64,
			Type::F64 => Operand::F64,
			Type::String => {
				if self.diagnostic_type(lhs) != Some(TypeName::String) {
					return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedType {
						expected: TypeName::String,
						found: self.number_type(lhs)?,
					}));
				}
				return self.method_cmp(lhs, rhs);
			}
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		let receiver = match self.number_operand(lhs, operand, 0)? {
			Number::I64(n) => Value::I64(n),
			Number::U64(n) => Value::U64(n),
			Number::F64(n) => Value::F64(n),
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		self.method_cmp(receiver, rhs)
	}

	/// `i64::parse`, `u64::parse` and `f64::parse`.
	#[inline(never)]
	fn parse_as(&mut self, target: Receiver, value: Value) -> Result<Value> {
		use super::parse_number::ParseError;
		if !self.is_string(value)? {
			return Err(self.operand_type(value, TypeName::String, 0)?);
		}
		let text = self.text_argument(value, 0)?;
		let parsed = match target {
			Receiver::I64 => text.parse().map(Value::I64).map_err(ParseError::Integer),
			Receiver::U64 => text.parse().map(Value::U64).map_err(ParseError::Integer),
			Receiver::F64 => text.parse().map(Value::F64).map_err(ParseError::Float),
			Receiver::Char => return Err(err(ErrorKind::InvalidCode)),
		};
		self.parsed(parsed)
	}

	#[inline(never)]
	fn char_digit(&mut self, c: char, radix: u32) -> Result<Value> {
		let reason = match radix {
			37.. => "to_digit: radix is too high (maximum 36)",
			0 | 1 => "to_digit: invalid radix -- radix must be in the range 2 to 36 inclusive",
			_ => return self.number_option(c.to_digit(radix).map(|n| Value::U64(u64::from(n)))),
		};
		Err(err(ErrorKind::Panic).with_detail(Detail::Reduction(reason)))
	}

	fn number_option(&mut self, value: Option<Value>) -> Result<Value> {
		self.variant(Type::Option, value.is_some(), value)
	}

	fn number_text(&mut self, value: &dyn core::fmt::Display) -> Result<Value> {
		let mut text = Text {
			bytes: [0; TEXT],
			len: 0,
		};
		core::fmt::write(&mut text, format_args!("{value}"))
			.map_err(|_| err(ErrorKind::InvalidCode))?;
		let text = core::str::from_utf8(&text.bytes[..text.len])
			.map_err(|_| err(ErrorKind::InvalidCode))?;
		self.string(text)
	}

	/// Calls the stock provider `pair` with `args`, receiver first.
	#[cold]
	#[inline(never)]
	pub(crate) fn number(&mut self, pair: Pair, args: &[Value]) -> Result<Value> {
		use Method as M;
		use Number as N;
		let invalid = || err(ErrorKind::InvalidCode);
		if args.len() != pair.method().arity() as usize {
			return Err(invalid());
		}
		let (own, other) = pair.operands();
		if own == Operand::Text {
			return self.parse_as(pair.receiver(), args[0]);
		}
		let a = self.number_operand(*args.first().ok_or_else(invalid)?, own, 0)?;
		let b = match other {
			Some(operand) => {
				Some(self.number_operand(*args.get(1).ok_or_else(invalid)?, operand, 1)?)
			}
			None => None,
		};
		let overflow = || err(ErrorKind::Overflow);
		let zero = || err(ErrorKind::DivisionByZero);
		macro_rules! option {
			($value:expr, $wrap:path) => {
				return self.number_option($value.map($wrap))
			};
		}
		Ok(match (pair.method(), a, b) {
			(M::Sqrt, N::F64(x), None) => Value::F64(x.sqrt()),
			(M::Floor, N::F64(x), None) => Value::F64(x.floor()),
			(M::Ceil, N::F64(x), None) => Value::F64(x.ceil()),
			(M::Exp, N::F64(x), None) => Value::F64(x.exp()),
			(M::Ln, N::F64(x), None) => Value::F64(x.ln()),
			(M::Powi, N::F64(x), Some(N::I32(n))) => Value::F64(x.powi(n)),
			(M::Atan2, N::F64(x), Some(N::F64(y))) => Value::F64(x.atan2(y)),
			(M::DivEuclid, N::F64(x), Some(N::F64(y))) => Value::F64(x.div_euclid(y)),
			(M::Log, N::F64(x), Some(N::F64(y))) => Value::F64(x.log(y)),
			(M::RemEuclid, N::F64(x), Some(N::F64(y))) => Value::F64(x.rem_euclid(y)),
			(M::Clamp, N::F64(x), Some(N::F64(min))) => {
				let max = *args.get(2).ok_or_else(invalid)?;
				let N::F64(max) = self.number_operand(max, Operand::F64, 2)? else {
					return Err(invalid());
				};
				return clamp(x, min, max);
			}
			(M::Min, N::F64(x), Some(N::F64(y))) => Value::F64(x.min(y)),
			(M::Max, N::F64(x), Some(N::F64(y))) => Value::F64(x.max(y)),
			(M::Min, N::I64(x), Some(N::I64(y))) => Value::I64(Ord::min(x, y)),
			(M::Max, N::I64(x), Some(N::I64(y))) => Value::I64(Ord::max(x, y)),
			(M::Min, N::U64(x), Some(N::U64(y))) => Value::U64(Ord::min(x, y)),
			(M::Max, N::U64(x), Some(N::U64(y))) => Value::U64(Ord::max(x, y)),
			(M::PartialCmp, N::F64(x), Some(N::F64(y))) => {
				option!(x.partial_cmp(&y), Value::Ordering)
			}
			(M::ToString, N::I64(x), None) => return self.number_text(&x),
			(M::ToString, N::U64(x), None) => return self.number_text(&x),
			(M::ToString, N::F64(x), None) => return self.number_text(&x),
			(M::Pow, N::I64(x), Some(N::U32(n))) => {
				Value::I64(x.checked_pow(n).ok_or_else(overflow)?)
			}
			(M::Pow, N::U64(x), Some(N::U32(n))) => {
				Value::U64(x.checked_pow(n).ok_or_else(overflow)?)
			}
			(M::CheckedPow, N::I64(x), Some(N::U32(n))) => option!(x.checked_pow(n), Value::I64),
			(M::CheckedPow, N::U64(x), Some(N::U32(n))) => option!(x.checked_pow(n), Value::U64),
			(M::WrappingPow, N::I64(x), Some(N::U32(n))) => Value::I64(x.wrapping_pow(n)),
			(M::WrappingPow, N::U64(x), Some(N::U32(n))) => Value::U64(x.wrapping_pow(n)),
			(M::SaturatingPow, N::I64(x), Some(N::U32(n))) => Value::I64(x.saturating_pow(n)),
			(M::SaturatingPow, N::U64(x), Some(N::U32(n))) => Value::U64(x.saturating_pow(n)),
			(M::CheckedAdd, N::I64(x), Some(N::I64(y))) => option!(x.checked_add(y), Value::I64),
			(M::CheckedSub, N::I64(x), Some(N::I64(y))) => option!(x.checked_sub(y), Value::I64),
			(M::CheckedMul, N::I64(x), Some(N::I64(y))) => option!(x.checked_mul(y), Value::I64),
			(M::CheckedDiv, N::I64(x), Some(N::I64(y))) => option!(x.checked_div(y), Value::I64),
			(M::CheckedRem, N::I64(x), Some(N::I64(y))) => option!(x.checked_rem(y), Value::I64),
			(M::CheckedAdd, N::U64(x), Some(N::U64(y))) => option!(x.checked_add(y), Value::U64),
			(M::CheckedSub, N::U64(x), Some(N::U64(y))) => option!(x.checked_sub(y), Value::U64),
			(M::CheckedMul, N::U64(x), Some(N::U64(y))) => option!(x.checked_mul(y), Value::U64),
			(M::CheckedDiv, N::U64(x), Some(N::U64(y))) => option!(x.checked_div(y), Value::U64),
			(M::CheckedRem, N::U64(x), Some(N::U64(y))) => option!(x.checked_rem(y), Value::U64),
			(M::WrappingAdd, N::I64(x), Some(N::I64(y))) => Value::I64(x.wrapping_add(y)),
			(M::WrappingSub, N::I64(x), Some(N::I64(y))) => Value::I64(x.wrapping_sub(y)),
			(M::WrappingMul, N::I64(x), Some(N::I64(y))) => Value::I64(x.wrapping_mul(y)),
			(M::WrappingAdd, N::U64(x), Some(N::U64(y))) => Value::U64(x.wrapping_add(y)),
			(M::WrappingSub, N::U64(x), Some(N::U64(y))) => Value::U64(x.wrapping_sub(y)),
			(M::WrappingMul, N::U64(x), Some(N::U64(y))) => Value::U64(x.wrapping_mul(y)),
			(M::WrappingDiv | M::WrappingRem, N::I64(_), Some(N::I64(0)))
			| (M::WrappingDiv | M::WrappingRem, N::U64(_), Some(N::U64(0))) => return Err(zero()),
			(M::WrappingDiv, N::I64(x), Some(N::I64(y))) => Value::I64(x.wrapping_div(y)),
			(M::WrappingRem, N::I64(x), Some(N::I64(y))) => Value::I64(x.wrapping_rem(y)),
			(M::WrappingDiv, N::U64(x), Some(N::U64(y))) => Value::U64(x.wrapping_div(y)),
			(M::WrappingRem, N::U64(x), Some(N::U64(y))) => Value::U64(x.wrapping_rem(y)),
			(M::SaturatingAdd, N::I64(x), Some(N::I64(y))) => Value::I64(x.saturating_add(y)),
			(M::SaturatingSub, N::I64(x), Some(N::I64(y))) => Value::I64(x.saturating_sub(y)),
			(M::SaturatingMul, N::I64(x), Some(N::I64(y))) => Value::I64(x.saturating_mul(y)),
			(M::SaturatingAdd, N::U64(x), Some(N::U64(y))) => Value::U64(x.saturating_add(y)),
			(M::SaturatingSub, N::U64(x), Some(N::U64(y))) => Value::U64(x.saturating_sub(y)),
			(M::SaturatingMul, N::U64(x), Some(N::U64(y))) => Value::U64(x.saturating_mul(y)),
			(M::CheckedAbs, N::I64(x), None) => option!(x.checked_abs(), Value::I64),
			(M::WrappingAbs, N::I64(x), None) => Value::I64(x.wrapping_abs()),
			(M::SaturatingAbs, N::I64(x), None) => Value::I64(x.saturating_abs()),
			(M::Signum, N::I64(x), None) => Value::I64(x.signum()),
			(M::IsNegative, N::I64(x), None) => Value::Bool(x.is_negative()),
			(M::IsPositive, N::I64(x), None) => Value::Bool(x.is_positive()),
			(method, N::F64(x), None) => match float_function(method, x) {
				Some(value) => Value::F64(value),
				None => Value::Bool(float_is(method, x).ok_or_else(invalid)?),
			},
			(M::ToDigit, N::Char(c), Some(N::U32(radix))) => return self.char_digit(c, radix),
			(M::ToI64, N::Char(c), None) => Value::I64(i64::from(u32::from(c))),
			(M::FromI64, N::I64(v), None) => {
				if v < 0 {
					return Err(overflow().with_detail(Detail::Underflow));
				}
				let v = u32::try_from(v).map_err(|_| overflow())?;
				option!(char::from_u32(v), Value::Char)
			}
			(method, N::Char(c), None) => Value::Bool(char_is(method, c).ok_or_else(invalid)?),
			_ => return Err(invalid()),
		})
	}
}
