//! Read-only structural comparisons. Sharing is expanded; no identity shortcut.
//! Every Value-level pair counts towards the stock walk limit (root = 1).
use super::{Payload, Store};
use crate::alloc::{String, Vec};
use crate::execution::{
	arithmetic::{self, Binary},
	error::{BinarySymbol, Detail, Error, ErrorKind, Result, TypeName},
	value::{Handle, Type, Value},
};
use core::cmp::Ordering;

#[derive(Clone, Copy)]
enum Item<'a> {
	Value(Value),
	Text(&'a str),
	Pair(&'a str, Value),
}

#[derive(Clone, Copy)]
enum Sequence<'a> {
	Deque(&'a super::collections::Data),
	Values(&'a [Value]),
	Fields(&'a [(String, Value)]),
	Pairs(&'a [(String, Value)]),
	Range(i64, i64),
	UnsignedRange(u64, u64),
	CharRange(char, char),
	One(Option<Value>),
	Pair(&'a str, Value),
	Bounds(Value, Value),
}
impl<'a> Sequence<'a> {
	fn get(self, n: u64) -> Option<Item<'a>> {
		let index = usize::try_from(n).ok();
		Some(match self {
			Self::Deque(d) => Item::Value(d.element(index?)?),
			Self::Values(v) => Item::Value(*v.get(index?)?),
			Self::Fields(v) => Item::Value(v.get(index?)?.1),
			Self::Pairs(v) => {
				let (key, value) = v.get(index?)?;
				Item::Pair(key, *value)
			}
			Self::Range(start, end) => {
				let value = i128::from(start) + i128::from(n);
				if value >= i128::from(end) {
					return None;
				}
				Item::Value(Value::I64(i64::try_from(value).ok()?))
			}
			Self::UnsignedRange(start, end) => {
				let value = u128::from(start) + u128::from(n);
				if value >= u128::from(end) {
					return None;
				}
				Item::Value(Value::U64(u64::try_from(value).ok()?))
			}
			Self::CharRange(start, end) => {
				let mut value = u64::from(start as u32).checked_add(n)?;
				if (start as u32) < 0xd800 && value >= 0xd800 {
					value = value.checked_add(0x800)?;
				}
				if value >= u64::from(end as u32) {
					return None;
				}
				Item::Value(Value::Char(char::from_u32(u32::try_from(value).ok()?)?))
			}
			Self::One(value) if n == 0 => Item::Value(value?),
			Self::Pair(key, _) if n == 0 => Item::Text(key),
			Self::Pair(_, value) if n == 1 => Item::Value(value),
			Self::Bounds(start, _) if n == 0 => Item::Value(start),
			Self::Bounds(_, end) if n == 1 => Item::Value(end),
			_ => return None,
		})
	}
}

enum Task<'a> {
	Pair(Item<'a>, Item<'a>, usize),
	Sequence(Sequence<'a>, Sequence<'a>, u64, usize),
	Table(
		&'a super::collections::Data,
		&'a super::collections::Data,
		usize,
		usize,
	),
	Object(&'a [(String, Value)], &'a Payload, usize, usize),
}

fn error(kind: ErrorKind) -> Error {
	Error::new(kind, "primitive operation")
}

impl Store {
	/// What a comparison reads. A future that has moved still has its type, and
	/// the error names it.
	#[inline(always)]
	fn compared_payload(&self, h: Handle) -> Result<&Payload> {
		match self.entry(h)?.payload.as_ref() {
			Some(Payload::Moved(_)) | None => self.moved_operand(h),
			Some(payload) => Ok(payload),
		}
	}

	#[cold]
	#[inline(never)]
	fn moved_operand(&self, h: Handle) -> Result<&Payload> {
		let entry = self.entry(h)?;
		match &entry.payload {
			Some(moved @ Payload::Moved(Type::Future))
				if entry.readers != super::sorting::EXCLUSIVE =>
			{
				Ok(moved)
			}
			_ => self.payload(h),
		}
	}

	fn nominal_sequence(&self, item: Item<'_>, op: BinarySymbol) -> Result<Sequence<'_>> {
		let Item::Value(Value::Heap(h)) = item else {
			return Err(error(ErrorKind::InvalidCode));
		};
		match self.compared_payload(h)? {
			Payload::List {
				tag: Type::Struct(_),
				values,
			} => Ok(Sequence::Values(values)),
			Payload::Record {
				tag: Type::Struct(_),
				fields,
			} => Ok(Sequence::Fields(fields)),
			// Host and script nominal types share a diagnostic name representation.
			// Only script records and tuples have structurally comparable fields.
			Payload::Host { tag, .. } => {
				let name = TypeName::from_type(*tag);
				Err(error(ErrorKind::Type).with_detail(Detail::Binary {
					op,
					lhs: name,
					rhs: name,
				}))
			}
			_ => Err(error(ErrorKind::InvalidCode)),
		}
	}

	fn item_type(&self, item: Item<'_>) -> Result<TypeName> {
		match item {
			Item::Text(_) => Ok(TypeName::String),
			Item::Pair(..) => Ok(TypeName::Tuple),
			Item::Value(Value::Heap(h)) => {
				if let Payload::Host { tag, value } = self.compared_payload(h)? {
					// Packed storage has a built-in diagnostic type even though
					// it shares the host payload representation.
					if *tag != Type::Array
						&& value.parse_error().is_none()
						&& (self.file_protocols.is_none() || value.adapter_descriptor().is_none())
					{
						return Err(error(ErrorKind::Type));
					}
				}
				self.diagnostic_type(Value::Heap(h))
					.ok_or_else(|| error(ErrorKind::InvalidCode))
			}
			Item::Value(v) => TypeName::primitive(v).ok_or_else(|| error(ErrorKind::InvalidCode)),
		}
	}

	fn unsupported_pair(&self, op: Binary, a: Item<'_>, b: Item<'_>) -> Error {
		match (self.item_type(a), self.item_type(b)) {
			(Ok(lhs), Ok(rhs)) => error(ErrorKind::Type).with_detail(Detail::Binary {
				op: BinarySymbol::from_op(op, false),
				lhs,
				rhs,
			}),
			(Err(e), _) | (_, Err(e)) => e,
		}
	}

	fn expected_pair(&self, expected: TypeName, found: Item<'_>) -> Error {
		match self.item_type(found) {
			Ok(found) => {
				error(ErrorKind::Type).with_detail(Detail::ExpectedType { expected, found })
			}
			Err(error) => error,
		}
	}

	fn item_text<'a>(&'a self, item: Item<'a>) -> Result<Option<&'a str>> {
		Ok(match item {
			Item::Text(text) => Some(text),
			Item::Value(Value::Heap(h)) => match self.compared_payload(h)? {
				Payload::String(text) => Some(text),
				_ => None,
			},
			_ => None,
		})
	}

	fn list_view<'a>(&'a self, item: Item<'a>, tag: Type) -> Result<Option<Sequence<'a>>> {
		Ok(match item {
			Item::Pair(key, value) if tag == Type::Tuple => Some(Sequence::Pair(key, value)),
			Item::Value(Value::Unit) if tag == Type::Tuple => Some(Sequence::Values(&[])),
			Item::Value(Value::Heap(h)) => match self.compared_payload(h)? {
				Payload::Collection(d) if d.tag == Type::VecDeque && tag == d.tag => {
					Some(Sequence::Deque(d))
				}
				Payload::List {
					tag: actual,
					values,
				} if *actual == tag => Some(Sequence::Values(values)),
				_ => None,
			},
			_ => None,
		})
	}

	fn iterable_view<'a>(&'a self, item: Item<'a>) -> Result<Sequence<'a>> {
		match item {
			Item::Pair(key, value) => return Ok(Sequence::Pair(key, value)),
			Item::Value(Value::Unit) => return Ok(Sequence::Values(&[])),
			Item::Value(Value::Heap(h)) => match self.compared_payload(h)? {
				Payload::List {
					tag: Type::Vec | Type::Tuple,
					values,
				} => return Ok(Sequence::Values(values)),
				Payload::Collection(d) if d.tag == Type::VecDeque => return Ok(Sequence::Deque(d)),
				Payload::Object { fields, .. } => return Ok(Sequence::Pairs(fields)),
				Payload::Range { start, end } => return Ok(Sequence::Range(*start, *end)),
				Payload::ValueRange { start, end } => {
					return Ok(match self.range_iteration_bounds(*start, *end)? {
						(Value::I64(a), Value::I64(b)) => Sequence::Range(a, b),
						(Value::U64(a), Value::U64(b)) => Sequence::UnsignedRange(a, b),
						(Value::Char(a), Value::Char(b)) => Sequence::CharRange(a, b),
						_ => return Err(error(ErrorKind::InvalidCode)),
					});
				}

				Payload::Variant {
					tag: Type::Option,
					payload,
					..
				} => return Ok(Sequence::One(*payload)),
				_ => {}
			},
			_ => {}
		}
		Err(error(ErrorKind::Type).with_detail(Detail::MissingIntoIter {
			found: self.item_type(item)?,
		}))
	}

	/// Iterative DFS: a non-equal child decides every enclosing comparison.
	/// Continuations retain only borrowed views; errors leave roots/edges untouched.
	#[inline(always)]
	pub(crate) fn compare(&mut self, op: Binary, a: Value, b: Value) -> Result<Value> {
		let result = match self.compare_order::<false, false>(op, a, b) {
			Ok(result) => result,
			Err(error) => return self.compare_after_error(op, a, b, 1, error),
		};
		arithmetic::compare(
			op,
			result == Some(Ordering::Equal),
			result == Some(Ordering::Less),
			result == Some(Ordering::Greater),
		)
	}

	pub(crate) fn compare_read_only(&self, op: Binary, a: Value, b: Value) -> Result<Value> {
		let result = self.compare_order::<false, false>(op, a, b)?;
		arithmetic::compare(
			op,
			result == Some(Ordering::Equal),
			result == Some(Ordering::Less),
			result == Some(Ordering::Greater),
		)
	}

	/// Associated cmp uses the stock tuple/sequence relation, including unit
	/// as an empty tuple. Binary operators retain their own stricter behavior.
	pub(super) fn method_compare_order(&self, a: Value, b: Value) -> Result<Ordering> {
		self.compare_order::<true, true>(Binary::Lt, a, b)
			.map_err(|mut error| {
				error.operation = "Method";
				error
			})?
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "Method"))
	}

	/// Vec::sort uses Value::cmp recursively, including for the leaves of a
	/// nested sequence. Its inline integer types must match exactly.
	#[cold]
	#[inline(never)]
	pub(crate) fn protocol_cmp(&self, a: Value, b: Value) -> Result<Ordering> {
		self.compare_order::<true, false>(Binary::Lt, a, b)?
			.ok_or_else(|| error(ErrorKind::InvalidCode))
	}

	/// The function `std::ops::eq`, which compares each part with the total
	/// equality of its type.
	pub(super) fn protocol_eq(&self, a: Value, b: Value) -> Result<bool> {
		self.protocol_eq_at(a, b, 0)
	}

	pub(super) fn protocol_eq_at(&self, a: Value, b: Value, parent_depth: usize) -> Result<bool> {
		let order = self.compare_order_at::<true, false>(Binary::Eq, a, b, parent_depth)?;
		Ok(order == Some(Ordering::Equal))
	}

	/// The error of a pair in which a value cannot be read. Its types come
	/// first: only a type that has the comparison reads its values, the left
	/// one before it looks at the type of the right one.
	#[cold]
	#[inline(never)]
	fn unread_pair(&self, op: Binary, a: Item<'_>, b: Item<'_>, unread: Error) -> Error {
		use TypeName as T;
		if !matches!(unread.detail, Detail::Moved { .. } | Detail::ReadExclusive) {
			return unread;
		}
		let (Ok(lhs), Ok(rhs)) = (self.protocol_type(a), self.protocol_type(b)) else {
			return unread;
		};
		let equality = matches!(op, Binary::Eq | Binary::Ne);
		let compares = match lhs {
			T::Struct(_) => matches!(rhs, T::Struct(_)),
			T::Object | T::ControlFlow | T::GeneratorState | T::HashMap | T::HashSet => equality,
			T::String
			| T::Bytes
			| T::Tuple
			| T::Vec
			| T::VecDeque
			| T::Option
			| T::Result
			| T::Range
			| T::RangeFrom
			| T::RangeFull
			| T::RangeTo
			| T::RangeToInclusive
			| T::RangeInclusive => true,
			_ => false,
		};
		if !compares {
			return error(ErrorKind::Type).with_detail(Detail::Binary {
				op: BinarySymbol::from_op(op, false),
				lhs,
				rhs,
			});
		}
		if matches!(lhs, T::Struct(_)) || self.protocol_borrow::<false>(a, None).is_err() {
			return unread;
		}
		if equality && matches!(lhs, T::Vec | T::VecDeque | T::Tuple) {
			let iterates = matches!(
				rhs,
				T::Vec
					| T::VecDeque
					| T::HashMap
					| T::HashSet
					| T::Tuple
					| T::Unit
					| T::Object
					| T::Option
					| T::Range
					| T::RangeFrom
					| T::RangeInclusive
					| T::Generator
			) || rhs
				.builtin_hash()
				.is_some_and(|hash| crate::function::held::ITERATORS.contains(&hash));
			if !iterates {
				return error(ErrorKind::Type).with_detail(Detail::MissingIntoIter { found: rhs });
			}
			return unread;
		}
		Self::protocol_argument_type(lhs, rhs)
			.err()
			.unwrap_or(unread)
	}

	// Stock selects CMP from the type before it borrows a native receiver.
	// Failed dispatch can therefore name a moved or exclusively held value.
	fn protocol_type(&self, item: Item<'_>) -> Result<TypeName> {
		match item {
			Item::Value(value) => self
				.diagnostic_type(value)
				.ok_or_else(|| error(ErrorKind::InvalidCode)),
			_ => self.item_type(item),
		}
	}

	fn protocol_access<const NAMED: bool>(error: Error, arg: Option<u8>) -> Error {
		match (arg, error.detail) {
			(Some(arg), Detail::ReadExclusive) => error.with_detail(Detail::ExclusiveArgument {
				arg,
				access: super::super::error::MovedAccess::Read,
			}),
			(Some(arg), Detail::Moved { access }) if NAMED => {
				error.with_detail(Detail::CmpArgumentAccess { arg, access })
			}
			_ => error,
		}
	}

	fn protocol_borrow<const NAMED: bool>(&self, item: Item<'_>, arg: Option<u8>) -> Result<()> {
		if let Item::Value(Value::Heap(handle)) = item {
			self.compared_payload(handle)
				.map_err(|e| Self::protocol_access::<NAMED>(e, arg))?;
		}
		Ok(())
	}

	fn protocol_text<'a>(&'a self, item: Item<'a>, arg: u8) -> Result<&'a str> {
		self.item_text(item)
			.map_err(|e| Self::protocol_access::<false>(e, Some(arg)))?
			.ok_or_else(|| error(ErrorKind::InvalidCode))
	}

	fn protocol_argument_type(lhs: TypeName, rhs: TypeName) -> Result<()> {
		if lhs != rhs && !(lhs == TypeName::Tuple && rhs == TypeName::Unit) {
			return Err(error(ErrorKind::Type).with_detail(Detail::ExpectedType {
				expected: lhs,
				found: rhs,
			}));
		}
		Ok(())
	}

	fn protocol_arguments<const NAMED: bool>(
		&self,
		a: Item<'_>,
		b: Item<'_>,
		lhs: TypeName,
		rhs: TypeName,
	) -> Result<()> {
		self.protocol_borrow::<NAMED>(a, Some(0))?;
		Self::protocol_argument_type(lhs, rhs)?;
		self.protocol_borrow::<NAMED>(b, Some(1))
	}

	/// Inline values have same-type implementations. Heap sequences that implement
	/// CMP resume the borrowed structural walk; other receivers have no provider.
	fn protocol_leaf(
		&self,
		op: BinarySymbol,
		a: Item<'_>,
		b: Item<'_>,
		lhs: TypeName,
		rhs: TypeName,
	) -> Result<Option<Ordering>> {
		use Item::Value as V;
		if matches!((lhs, rhs), (TypeName::Struct(_), TypeName::Struct(_))) {
			// Dynamic::borrow_ref on both operands precedes the nominal hash check.
			self.protocol_borrow::<false>(a, None)?;
			self.protocol_borrow::<false>(b, None)?;
		}
		let order = match (a, b) {
			(V(Value::Unit), V(Value::Unit)) => Ordering::Equal,
			(V(Value::Bool(x)), V(Value::Bool(y))) => x.cmp(&y),
			(V(Value::Char(x)), V(Value::Char(y))) => x.cmp(&y),
			(V(Value::I64(x)), V(Value::I64(y))) => x.cmp(&y),
			(V(Value::U64(x)), V(Value::U64(y))) => x.cmp(&y),
			(V(Value::Ordering(x)), V(Value::Ordering(y))) => x.cmp(&y),
			(V(Value::Type(x)), V(Value::Type(y))) => type_hash(x)?.cmp(&type_hash(y)?),
			(V(Value::F64(x)), V(Value::F64(y))) => x.partial_cmp(&y).ok_or_else(|| {
				error(ErrorKind::IllegalFloatComparison).with_detail(Detail::FloatComparison {
					lhs_bits: x.to_bits(),
					rhs_bits: y.to_bits(),
				})
			})?,
			_ if lhs == TypeName::String => {
				let left = self.protocol_text(a, 0)?;
				Self::protocol_argument_type(lhs, rhs)?;
				left.cmp(self.protocol_text(b, 1)?)
			}
			_ if matches!(
				lhs,
				TypeName::Bytes
					| TypeName::Tuple
					| TypeName::VecDeque
					| TypeName::Vec
					| TypeName::Result
					| TypeName::Option
					| TypeName::Range
					| TypeName::RangeFrom
					| TypeName::RangeFull
					| TypeName::RangeTo
					| TypeName::RangeToInclusive
					| TypeName::RangeInclusive
			) =>
			{
				self.protocol_arguments::<false>(a, b, lhs, rhs)?;
				return Ok(None);
			}
			_ if matches!(
				lhs,
				TypeName::Object
					| TypeName::ControlFlow
					| TypeName::GeneratorState
					| TypeName::HashMap
					| TypeName::HashSet
			) && op == BinarySymbol::TotalEq =>
			{
				self.protocol_arguments::<false>(a, b, lhs, rhs)?;
				return Ok(None);
			}
			_ if matches!(lhs, TypeName::Struct(_)) && lhs == rhs => return Ok(None),
			_ => {
				return Err(error(ErrorKind::Type).with_detail(Detail::Binary { op, lhs, rhs }));
			}
		};
		Ok(Some(order))
	}

	fn compare_order<const TOTAL: bool, const NAMED: bool>(
		&self,
		op: Binary,
		a: Value,
		b: Value,
	) -> Result<Option<Ordering>> {
		self.compare_order_at::<TOTAL, NAMED>(op, a, b, 0)
	}

	fn compare_order_at<const TOTAL: bool, const NAMED: bool>(
		&self,
		op: Binary,
		a: Value,
		b: Value,
		parent_depth: usize,
	) -> Result<Option<Ordering>> {
		let equality = matches!(op, Binary::Eq | Binary::Ne);
		let total = if equality {
			BinarySymbol::TotalEq
		} else {
			BinarySymbol::Cmp
		};
		let mut stack = Vec::new();
		let mut first = Some(Task::Pair(Item::Value(a), Item::Value(b), parent_depth + 1));
		let mut result = Some(Ordering::Equal);
		while let Some(task) = first.take().or_else(|| stack.pop()) {
			let decided = match task {
				Task::Sequence(a, b, index, depth) => match (a.get(index), b.get(index)) {
					(Some(a_child), Some(b_child)) => {
						stack.try_push(Task::Sequence(a, b, index + 1, depth))?;
						// An inline pair needs no handle lookup or nested walk.
						// At the depth boundary defer to the normal diagnostic.
						if depth < 64 {
							if let (Item::Value(Value::I64(lhs)), Item::Value(Value::I64(rhs))) =
								(a_child, b_child)
							{
								if lhs == rhs {
									continue;
								}
							}
						}
						stack.try_push(Task::Pair(a_child, b_child, depth + 1))?;
						None
					}
					(None, None) => None,
					(None, Some(_)) => Some(Some(Ordering::Less)),
					(Some(_), None) => Some(Some(Ordering::Greater)),
				},
				Task::Table(a, b, index, depth) => {
					if let Some(i) = a.bucket(index) {
						let (key, value) = a.pair(i);
						if let Some(j) = self.lookup_at(b, key, depth - usize::from(NAMED))? {
							stack.try_push(Task::Table(a, b, i + 1, depth))?;
							if a.tag == Type::HashMap {
								stack.try_push(Task::Pair(
									Item::Value(value),
									Item::Value(b.pair(j).1),
									depth + 1,
								))?;
							}
							None
						} else {
							Some(Some(Ordering::Less))
						}
					} else {
						None
					}
				}
				Task::Object(a, b, index, depth) => {
					if let Some((key, value)) = a.get(index) {
						if let Some(at) = b.key_position(key)? {
							let rhs = &b.record_fields()?[at].1;
							stack.try_push(Task::Object(a, b, index + 1, depth))?;
							stack.try_push(Task::Pair(
								Item::Value(*value),
								Item::Value(*rhs),
								depth + 1,
							))?;
							None
						} else {
							Some(Some(Ordering::Less))
						}
					} else {
						None
					}
				}
				Task::Pair(a, b, depth) => {
					// Associated cmp's receiver occupies one level outside the stock
					// value walk; binary comparisons count the root within it.
					if depth > if NAMED { 65 } else { 64 } {
						return Err(error(ErrorKind::ValueDepth).with_detail(Detail::ValueDepth));
					}
					let (lhs, rhs) = if TOTAL {
						(self.protocol_type(a)?, self.protocol_type(b)?)
					} else {
						let unread = |e| self.unread_pair(op, a, b, e);
						let lhs = self.item_type(a).map_err(unread)?;
						// A Bytes protocol checks its second argument's type before
						// borrowing that argument. Preserve the other walks' order.
						let rhs = if lhs == TypeName::Bytes {
							self.protocol_type(b)?
						} else {
							self.item_type(b).map_err(unread)?
						};
						(lhs, rhs)
					};
					if matches!(lhs, TypeName::Struct(_)) {
						if let Item::Value(Value::Heap(l)) = a {
							if let Payload::Host { value: left, .. } = self.compared_payload(l)? {
								use crate::runtime::Protocol;
								let protocol = match (equality, TOTAL) {
									(true, true) => &Protocol::EQ,
									(true, false) => &Protocol::PARTIAL_EQ,
									(false, true) => &Protocol::CMP,
									(false, false) => &Protocol::PARTIAL_CMP,
								};
								if let Some(handler) = self.file_protocol(left, protocol) {
									Self::protocol_argument_type(lhs, rhs)?;
									let Item::Value(Value::Heap(r)) = b else {
										return Err(self.unsupported_pair(op, a, b));
									};
									let Payload::Host { value: right, .. } =
										self.compared_payload(r)?
									else {
										return Err(self.unsupported_pair(op, a, b));
									};
									if !matches!((left.adapter_descriptor(),right.adapter_descriptor()),(Some(x),Some(y)) if crate::sync::Arc::ptr_eq(x,y))
									{
										return Err(self.unsupported_pair(op, a, b));
									}
									let args = (left.value()?.clone(), right.value()?.clone());
									let order = if equality {
										if self.shared_protocol(|| handler.call::<bool>(args))? {
											Some(Ordering::Equal)
										} else {
											Some(Ordering::Less)
										}
									} else if TOTAL {
										Some(
											self.shared_protocol(|| {
												handler.call::<Ordering>(args)
											})?,
										)
									} else {
										self.shared_protocol(|| {
											handler.call::<Option<Ordering>>(args)
										})?
									};
									if order != Some(Ordering::Equal) {
										return Ok(order);
									}
									continue;
								}
							}
						}
					}
					if TOTAL {
						let order = if NAMED && depth == 1 {
							let receiver = if lhs == TypeName::Unit {
								TypeName::Tuple
							} else {
								lhs
							};
							self.protocol_arguments::<true>(a, b, receiver, rhs)?;
							None
						} else {
							self.protocol_leaf(total, a, b, lhs, rhs)?
						};
						if let Some(order) = order {
							if order != Ordering::Equal {
								return Ok(Some(order));
							}
							continue;
						}
					}
					let variant_order =
						if let (TypeName::Struct(a), TypeName::Struct(b)) = (lhs, rhs) {
							let a_info = super::super::nominal::variant_info(a);
							let b_info = super::super::nominal::variant_info(b);
							match (a_info, b_info) {
								(Some((av, ai)), Some((bv, bi)))
									if (av != 0 || bv != 0) && av != bv && a == b =>
								{
									Some(if equality {
										Ordering::Less
									} else {
										ai.cmp(&bi).then_with(|| av.cmp(&bv))
									})
								}
								_ => None,
							}
						} else {
							None
						};
					if let Some(order) = variant_order {
						Some(Some(order))
					} else if matches!((lhs, rhs), (TypeName::Struct(_), TypeName::Struct(_)))
						&& lhs == rhs
					{
						let symbol = if TOTAL {
							total
						} else {
							BinarySymbol::from_op(op, false)
						};
						stack.try_push(Task::Sequence(
							self.nominal_sequence(a, symbol)?,
							self.nominal_sequence(b, symbol)?,
							0,
							depth,
						))?;
						None
					} else if matches!(lhs, TypeName::HashSet | TypeName::HashMap) {
						if !equality {
							return Err(self.unsupported_pair(op, a, b));
						}
						if lhs != rhs {
							return Err(self.expected_pair(lhs, b));
						}
						let (Item::Value(Value::Heap(l)), Item::Value(Value::Heap(r))) = (a, b)
						else {
							return Err(error(ErrorKind::InvalidCode));
						};
						let (left, right) = (self.collection(l)?, self.collection(r)?);
						if left.len == right.len {
							stack.try_push(Task::Table(left, right, 0, depth))?;
							None
						} else {
							Some(Some(Ordering::Less))
						}
					} else if lhs == TypeName::Bytes {
						let Item::Value(left) = a else {
							return Err(error(ErrorKind::InvalidCode));
						};
						let bytes = self.local_bytes(left)?;
						if rhs != TypeName::Bytes {
							return Err(error(ErrorKind::Type).with_detail(Detail::ExpectedType {
								expected: lhs,
								found: rhs,
							}));
						}
						let Item::Value(right) = b else {
							return Err(error(ErrorKind::InvalidCode));
						};
						Some(Some(bytes.cmp(self.local_bytes(right)?)))
					} else if lhs == TypeName::String {
						let left = self
							.item_text(a)?
							.ok_or_else(|| error(ErrorKind::InvalidCode))?;
						let right = self
							.item_text(b)?
							.ok_or_else(|| self.expected_pair(TypeName::String, b))?;
						Some(Some(left.cmp(right)))
					} else if let Some(left) = self.list_view(
						a,
						if lhs == TypeName::VecDeque {
							Type::VecDeque
						} else if lhs == TypeName::Vec {
							Type::Vec
						} else {
							Type::Tuple
						},
					)? {
						// Unit is inline on the left, even though it is an empty iterable RHS.
						if matches!(a, Item::Value(Value::Unit)) && !TOTAL {
							if matches!(b, Item::Value(Value::Unit)) {
								None
							} else {
								return Err(self.unsupported_pair(op, a, b));
							}
						} else {
							let right = if equality && !TOTAL {
								self.iterable_view(b)?
							} else {
								let tag = if lhs == TypeName::VecDeque {
									Type::VecDeque
								} else if lhs == TypeName::Vec {
									Type::Vec
								} else {
									Type::Tuple
								};
								self.list_view(b, tag)?
									.ok_or_else(|| self.expected_pair(lhs, b))?
							};
							// The total equality looks at the lengths first.
							let unequal = match (left, right) {
								(Sequence::Values(x), Sequence::Values(y)) => x.len() != y.len(),
								_ => false,
							};
							if TOTAL && equality && unequal {
								Some(Some(Ordering::Less))
							} else {
								stack.try_push(Task::Sequence(left, right, 0, depth))?;
								None
							}
						}
					} else if let Item::Value(Value::Heap(h)) = a {
						match self.compared_payload(h)? {
							Payload::List {
								tag: Type::Struct(n),
								values,
							} => {
								let other = match b {
									Item::Value(Value::Heap(h)) => {
										match self.compared_payload(h)? {
											Payload::List {
												tag: Type::Struct(m),
												values,
											} if n == m => Some(values),
											_ => None,
										}
									}
									_ => None,
								}
								.ok_or_else(|| self.unsupported_pair(op, a, b))?;
								stack.try_push(Task::Sequence(
									Sequence::Values(values),
									Sequence::Values(other),
									0,
									depth,
								))?;
								None
							}
							Payload::Object { fields, .. } => {
								if !equality {
									return Err(self.unsupported_pair(op, a, b));
								}
								let other = match b {
									Item::Value(Value::Heap(h)) => {
										match self.compared_payload(h)? {
											p @ Payload::Object { .. } => Some(p),
											_ => None,
										}
									}
									_ => None,
								}
								.ok_or_else(|| self.expected_pair(lhs, b))?;
								if fields.len() != other.record_fields()?.len() {
									Some(Some(Ordering::Less))
								} else {
									stack.try_push(Task::Object(fields, other, 0, depth))?;
									None
								}
							}
							Payload::Record { tag, fields } => {
								let other = match b {
									Item::Value(Value::Heap(h)) => {
										match self.compared_payload(h)? {
											Payload::Record { tag: t, fields } if t == tag => {
												Some(fields)
											}
											_ => None,
										}
									}
									_ => None,
								}
								.ok_or_else(|| self.unsupported_pair(op, a, b))?;
								if equality && fields.len() != other.len() {
									Some(Some(Ordering::Less))
								} else {
									stack.try_push(Task::Sequence(
										Sequence::Fields(fields),
										Sequence::Fields(other),
										0,
										depth,
									))?;
									None
								}
							}
							Payload::Variant {
								tag,
								success,
								payload,
							} => {
								if matches!(tag, Type::GeneratorState | Type::ControlFlow)
									&& !equality
								{
									return Err(self.unsupported_pair(op, a, b));
								}
								let other = match b {
									Item::Value(Value::Heap(h)) => {
										match self.compared_payload(h)? {
											Payload::Variant {
												tag: t,
												success,
												payload,
											} if t == tag => Some((*success, *payload)),
											_ => None,
										}
									}
									_ => None,
								}
								.ok_or_else(|| self.expected_pair(lhs, b))?;
								if *success != other.0 {
									Some(Some(success.cmp(&other.0)))
								} else {
									stack.try_push(Task::Sequence(
										Sequence::One(*payload),
										Sequence::One(other.1),
										0,
										depth,
									))?;
									None
								}
							}
							Payload::OtherRange(shape) => {
								let other = match b {
									Item::Value(Value::Heap(h)) => {
										match self.compared_payload(h)? {
											Payload::OtherRange(other)
												if shape.tag == other.tag =>
											{
												Some(other)
											}
											_ => None,
										}
									}
									_ => None,
								}
								.ok_or_else(|| self.expected_pair(lhs, b))?;
								let sequence = |shape: &super::ranges::RangeShape| match (
									shape.start,
									shape.end,
								) {
									(Some(start), Some(end)) => Sequence::Bounds(start, end),
									(Some(value), None) | (None, Some(value)) => {
										Sequence::One(Some(value))
									}
									(None, None) => Sequence::One(None),
								};
								stack.try_push(Task::Sequence(
									sequence(shape),
									sequence(other),
									0,
									depth,
								))?;
								None
							}
							payload @ (Payload::Range { .. } | Payload::ValueRange { .. }) => {
								let bounds = payload.range_values()?;
								let other = match b {
									Item::Value(Value::Heap(h)) => {
										match self.compared_payload(h)? {
											payload @ (Payload::Range { .. }
											| Payload::ValueRange { .. }) => Some(payload.range_values()?),
											_ => None,
										}
									}
									_ => None,
								}
								.ok_or_else(|| self.expected_pair(lhs, b))?;
								stack.try_push(Task::Sequence(
									Sequence::Bounds(bounds.0, bounds.1),
									Sequence::Bounds(other.0, other.1),
									0,
									depth,
								))?;
								None
							}

							_ => return Err(self.unsupported_pair(op, a, b)),
						}
					} else if let (Item::Value(a_value), Item::Value(b_value)) = (a, b) {
						if matches!(a_value, Value::I64(_) | Value::U64(_))
							&& !matches!(b_value, Value::I64(_) | Value::U64(_))
							&& !matches!(b_value, Value::Heap(_) | Value::Function { .. })
						{
							return Err(error(ErrorKind::Type)
								.with_detail(Detail::ExpectedNumber { found: rhs }));
						}
						if let (Value::Type(a), Value::Type(b)) = (a_value, b_value) {
							Some(Some(type_hash(a)?.cmp(&type_hash(b)?)))
						} else {
							let eq =
								arithmetic::binary(Binary::Eq, a_value, b_value).map_err(|e| {
									if e.kind == ErrorKind::Type {
										self.unsupported_pair(op, a, b)
									} else {
										e
									}
								})?;
							if eq == Value::Bool(true) {
								None
							} else if equality {
								Some(Some(Ordering::Less))
							} else {
								let lt = arithmetic::binary(Binary::Lt, a_value, b_value)?;
								let gt = arithmetic::binary(Binary::Gt, a_value, b_value)?;
								Some(if lt == Value::Bool(true) {
									Some(Ordering::Less)
								} else if gt == Value::Bool(true) {
									Some(Ordering::Greater)
								} else {
									None
								})
							}
						}
					} else {
						return Err(self.unsupported_pair(op, a, b));
					}
				}
			};
			if let Some(other) = decided {
				if other != Some(Ordering::Equal) {
					result = other;
					break;
				}
			}
		}
		Ok(result)
	}
}

// Each continuation can be resumed after a draw without borrowing the store.
#[derive(Clone, Copy, Debug)]
enum DrawItem {
	Value(Value),
	FieldText(Handle, usize),
	FieldPair(Handle, usize, Value),
}

impl DrawTask {
	/// The values that the task still reads.
	fn values(&self) -> [Option<Value>; 4] {
		let item = |item: &DrawItem| match *item {
			DrawItem::Value(value) => [Some(value), None],
			DrawItem::FieldText(owner, _) => [Some(Value::Heap(owner)), None],
			DrawItem::FieldPair(owner, _, value) => [Some(Value::Heap(owner)), Some(value)],
		};
		let sequence = |sequence: &DrawSequence, index: u64| match *sequence {
			DrawSequence::Deque(h)
			| DrawSequence::Values(h)
			| DrawSequence::Fields(h)
			| DrawSequence::Pairs(h)
			| DrawSequence::Inside(h) => [Some(Value::Heap(h)), None],
			DrawSequence::One(value) => [value.filter(|_| index == 0), None],
			DrawSequence::FieldPair(owner, _, value) => {
				[Some(Value::Heap(owner)), (index < 2).then_some(value)]
			}
			DrawSequence::Range(..)
			| DrawSequence::UnsignedRange(..)
			| DrawSequence::CharRange(..) => [None, None],
		};
		let ([a, b], [c, d]) = match self {
			Self::Pair(a, b, _) => (item(a), item(b)),
			Self::Sequence(a, b, index, _) => (sequence(a, *index), sequence(b, *index)),
			Self::Object(a, b, ..) => {
				([Some(Value::Heap(*a)), None], [Some(Value::Heap(*b)), None])
			}
			Self::StartDraw { left, cursor, .. } | Self::Draw { left, cursor, .. } => {
				([Some(Value::Heap(*left)), None], [Some(*cursor), None])
			}
			Self::Release(value) => ([Some(*value), None], [None, None]),
		};
		[a, b, c, d]
	}

	/// The containers that the task is inside of.
	fn owners(&self) -> [Option<Handle>; 2] {
		let sequence = |sequence: &DrawSequence| match *sequence {
			DrawSequence::Deque(h)
			| DrawSequence::Values(h)
			| DrawSequence::Fields(h)
			| DrawSequence::Pairs(h)
			| DrawSequence::Inside(h)
			| DrawSequence::FieldPair(h, ..) => Some(h),
			DrawSequence::One(_)
			| DrawSequence::Range(..)
			| DrawSequence::UnsignedRange(..)
			| DrawSequence::CharRange(..) => None,
		};
		match self {
			Self::Sequence(a, b, ..) => [sequence(a), sequence(b)],
			Self::Object(a, b, ..) => [Some(*a), Some(*b)],
			Self::StartDraw { left, .. } | Self::Draw { left, .. } => [Some(*left), None],
			Self::Pair(..) | Self::Release(_) => [None, None],
		}
	}
}

impl DrawItem {
	fn borrow(self, store: &Store) -> Result<Item<'_>> {
		Ok(match self {
			Self::Value(value) => Item::Value(value),
			Self::FieldText(owner, at) => Item::Text(store.draw_field_key(owner, at)?),
			Self::FieldPair(owner, at, value) => {
				Item::Pair(store.draw_field_key(owner, at)?, value)
			}
		})
	}

	fn owner(self) -> Result<Handle> {
		match self {
			Self::Value(Value::Heap(handle))
			| Self::FieldText(handle, _)
			| Self::FieldPair(handle, ..) => Ok(handle),
			_ => Err(error(ErrorKind::InvalidCode)),
		}
	}
}

#[derive(Clone, Copy, Debug)]
enum DrawSequence {
	Deque(Handle),
	Values(Handle),
	Fields(Handle),
	Pairs(Handle),
	Range(i64, i64),
	UnsignedRange(u64, u64),
	CharRange(char, char),
	One(Option<Value>),
	FieldPair(Handle, usize, Value),
	/// The value of an option or a result, or the bounds of a range.
	Inside(Handle),
}

impl DrawSequence {
	fn from_view(item: DrawItem, view: Sequence<'_>) -> Result<Self> {
		Ok(match view {
			Sequence::Deque(_) => Self::Deque(item.owner()?),
			Sequence::Values(v) if matches!(item, DrawItem::Value(Value::Unit)) && v.is_empty() => {
				Self::One(None)
			}
			Sequence::Values(_) => Self::Values(item.owner()?),
			Sequence::Fields(_) => Self::Fields(item.owner()?),
			Sequence::Pairs(_) => Self::Pairs(item.owner()?),
			Sequence::Range(a, b) => Self::Range(a, b),
			Sequence::UnsignedRange(a, b) => Self::UnsignedRange(a, b),
			Sequence::CharRange(a, b) => Self::CharRange(a, b),
			Sequence::One(value) => Self::One(value),
			Sequence::Pair(_, value) => {
				let DrawItem::FieldPair(owner, at, _) = item else {
					return Err(error(ErrorKind::InvalidCode));
				};
				Self::FieldPair(owner, at, value)
			}
			Sequence::Bounds(..) => return Err(error(ErrorKind::InvalidCode)),
		})
	}

	fn get(self, store: &Store, index: u64) -> Result<Option<DrawItem>> {
		let field = |owner, at, item| match item {
			Item::Value(value) => DrawItem::Value(value),
			Item::Text(_) => DrawItem::FieldText(owner, at),
			Item::Pair(_, value) => DrawItem::FieldPair(owner, at, value),
		};
		let view = match self {
			Self::Deque(owner) => Sequence::Deque(store.collection(owner)?),
			Self::Values(owner) => Sequence::Values(store.draw_list_values(owner)?),
			Self::Fields(owner) => {
				Sequence::Fields(store.compared_payload(owner)?.record_fields()?)
			}
			Self::Pairs(owner) => {
				let pairs = Sequence::Pairs(store.compared_payload(owner)?.record_fields()?);
				return Ok(pairs
					.get(index)
					.map(|item| field(owner, index as usize, item)));
			}
			Self::Range(a, b) => Sequence::Range(a, b),
			Self::UnsignedRange(a, b) => Sequence::UnsignedRange(a, b),
			Self::CharRange(a, b) => Sequence::CharRange(a, b),
			Self::One(value) => Sequence::One(value),
			Self::FieldPair(owner, at, value) => {
				let pair = Sequence::Pair(store.draw_field_key(owner, at)?, value);
				return Ok(pair.get(index).map(|item| field(owner, at, item)));
			}
			Self::Inside(owner) => match store.compared_payload(owner)? {
				Payload::Variant { payload, .. } => Sequence::One(*payload),
				Payload::OtherRange(shape) => match (shape.start, shape.end) {
					(Some(start), Some(end)) => Sequence::Bounds(start, end),
					(value, None) | (None, value) => Sequence::One(value),
				},
				payload => {
					let (start, end) = payload.range_values()?;
					Sequence::Bounds(start, end)
				}
			},
		};
		match view.get(index) {
			None => Ok(None),
			Some(Item::Value(value)) => Ok(Some(DrawItem::Value(value))),
			Some(_) => Err(error(ErrorKind::InvalidCode)),
		}
	}
}

/// A comparison that waits for the step of a held adapter.
#[derive(Debug)]
pub(super) struct Comparison {
	op: Binary,
	stack: Vec<DrawTask>,
	/// The containers that it still reads.
	leases: Vec<Handle>,
	/// Whether a method and not an operator started it.
	named: bool,
}

#[derive(Debug)]
enum DrawTask {
	Pair(DrawItem, DrawItem, usize),
	Sequence(DrawSequence, DrawSequence, u64, usize),
	Object(Handle, Handle, usize, usize),
	StartDraw {
		left: Handle,
		cursor: Value,
		depth: usize,
	},
	Draw {
		left: Handle,
		cursor: Value,
		index: usize,
		depth: usize,
	},
	Release(Value),
}

impl Store {
	#[cold]
	#[inline(never)]
	fn compare_after_error(
		&mut self,
		op: Binary,
		a: Value,
		b: Value,
		depth: usize,
		original: Error,
	) -> Result<Value> {
		use crate::execution::error::MovedAccess;
		if !matches!(op, Binary::Eq | Binary::Ne)
			|| !matches!(
				original.detail,
				Detail::MissingIntoIter { .. }
					| Detail::Moved {
						access: MovedAccess::Read
					}
			) {
			return Err(original);
		}
		let result = self.compare_with_draws(
			op,
			a,
			b,
			depth,
			#[cfg(test)]
			&mut |_, _| {},
		)?;
		let equal = result == Some(Ordering::Equal);
		Ok(Value::Bool(equal ^ matches!(op, Binary::Ne)))
	}

	/// Keeps a comparison in a cell until the step of `cursor` has run.
	fn suspend(&mut self, op: Binary, cursor: Value, stack: &mut Vec<DrawTask>) -> Result<Value> {
		let mut values = Vec::new();
		values.try_push(cursor)?;
		for task in stack.iter() {
			for value in task.values().into_iter().flatten() {
				if matches!(value, Value::Heap(_)) {
					values.try_push(value)?;
				}
			}
		}
		let mut leases = Vec::new();
		for task in stack.iter() {
			for owner in task.owners().into_iter().flatten() {
				leases.try_push(owner)?;
			}
		}
		let comparison = crate::alloc::Box::try_new(Comparison {
			op,
			stack: Vec::new(),
			leases,
			named: false,
		})
		.map_err(crate::alloc::Error::from)?;
		let held = self.literal_list(Type::Tuple, &values)?;
		let kind = super::boxed_iterator::Kind::Comparison(comparison);
		let cell = self.pipeline_admit(held, kind, 0, false);
		self.release(held)?;
		let cell = cell?;
		self.comparison(cell)?.stack = core::mem::take(stack);
		// The cell owns what the pending releases owned.
		let comparison = self.comparison(cell)?;
		let mut owned = Vec::new();
		core::mem::swap(&mut owned, &mut comparison.leases);
		self.lease(&owned, true)?;
		let comparison = self.comparison(cell)?;
		comparison.leases = owned;
		let mut owned = Vec::new();
		for task in &comparison.stack {
			if let DrawTask::Release(value) = task {
				owned.try_push(*value)?;
			}
		}
		for value in owned {
			self.release(value)?;
		}
		Ok(cell)
	}

	fn comparison(&mut self, cell: Value) -> Result<&mut Comparison> {
		if let Value::Heap(h) = cell {
			if let Some(Payload::OtherRangeIterator { state, .. }) =
				self.entry_mut(h)?.payload.as_mut()
			{
				if let super::boxed_iterator::Kind::Comparison(comparison) = &mut state.kind {
					return Ok(comparison);
				}
			}
		}
		Err(error(ErrorKind::InvalidCode))
	}

	fn lease(&mut self, handles: &[Handle], hold: bool) -> Result<()> {
		for &h in handles {
			let entry = self.entry_mut(h)?;
			entry.readers = if hold {
				entry.readers.checked_add(1)
			} else {
				entry.readers.checked_sub(1)
			}
			.ok_or_else(|| error(ErrorKind::InvalidCode))?;
		}
		Ok(())
	}

	pub(super) fn comparison_leases(&mut self, held: &Comparison, hold: bool) -> Result<()> {
		self.lease(&held.leases, hold)
	}

	/// The iterator that a comparison waits for.
	pub(super) fn compared(&mut self, cell: Value) -> Result<Value> {
		let Value::Heap(h) = cell else {
			return Err(error(ErrorKind::InvalidCode));
		};
		let Payload::OtherRangeIterator { state, .. } = self.compared_payload(h)? else {
			return Err(error(ErrorKind::InvalidCode));
		};
		let held = state.source.ok_or_else(|| error(ErrorKind::InvalidCode))?;
		self.tuple_get(Value::Heap(held), 0)
	}

	/// Goes on with a comparison whose iterator has made its element.
	pub(super) fn compare_on(&mut self, cell: Value) -> Result<Value> {
		let comparison = self.comparison(cell)?;
		let op = comparison.op;
		let named = comparison.named;
		let stack = core::mem::take(&mut comparison.stack);
		let leases = core::mem::take(&mut comparison.leases);
		self.lease(&leases, false)?;
		for task in &stack {
			if let DrawTask::Release(value) = task {
				self.retain(*value)?;
			}
		}
		let result = self.draw_tasks(
			op,
			stack,
			#[cfg(test)]
			&mut |_, _| {},
		);
		match result {
			Ok(order) => Ok(Value::Bool(
				(order == Some(Ordering::Equal)) ^ matches!(op, Binary::Ne),
			)),
			Err(error) if error.detail == Detail::Suspended => {
				let cell = self.take_waiting()?;
				self.comparison(cell)?.named = named;
				Ok(cell)
			}
			Err(error) if named => Err(Self::method_words(error)),
			Err(error) => Err(error),
		}
	}

	/// The error of a comparison that a method made, which names the protocol
	/// and not the operator.
	fn method_words(mut error: Error) -> Error {
		use BinarySymbol as S;
		if let Detail::Binary { op, .. } = &mut error.detail {
			match op {
				S::Eq | S::Ne => *op = S::PartialEq,
				S::Lt | S::Le | S::Gt | S::Ge => *op = S::PartialCmp,
				_ => (),
			}
		}
		error
	}

	/// The comparison of a method: the walk of the operator `op` one level
	/// deeper, since the receiver stands outside of it.
	#[cold]
	#[inline(never)]
	pub(super) fn compare_named(
		&mut self,
		op: Binary,
		a: Value,
		b: Value,
	) -> Result<Option<Ordering>> {
		self.compare_words::<true>(op, a, b)
	}

	/// The comparison `op` whose errors name the protocol, of a method or of a
	/// function of the library.
	#[cold]
	#[inline(never)]
	pub(super) fn compare_words<const NAMED: bool>(
		&mut self,
		op: Binary,
		a: Value,
		b: Value,
	) -> Result<Option<Ordering>> {
		match self.compare_order::<false, NAMED>(op, a, b) {
			Ok(order) => Ok(order),
			Err(error) => match self.compare_after_error(op, a, b, usize::from(!NAMED), error) {
				// Equality is all that draws from an iterator.
				Ok(value) => {
					Ok((value == Value::Bool(op == Binary::Eq)).then_some(Ordering::Equal))
				}
				Err(error) => {
					if error.detail == Detail::Suspended {
						if let Some(cell) = self.waiting {
							self.comparison(cell)?.named = true;
						}
					}
					Err(Self::method_words(error))
				}
			},
		}
	}

	fn take_waiting(&mut self) -> Result<Value> {
		self.waiting
			.take()
			.ok_or_else(|| error(ErrorKind::InvalidCode))
	}

	/// The program of the function that finishes the comparison.
	#[cold]
	#[inline(never)]
	pub(crate) fn waiting_owner(&mut self) -> Result<u32> {
		let cell = self.waiting.ok_or_else(|| error(ErrorKind::InvalidCode))?;
		let cursor = self.compared(cell)?;
		let function = self.step_finish(cursor);
		self.release(cursor)?;
		match function? {
			Value::Function { code, .. } => Ok(code),
			_ => Err(error(ErrorKind::InvalidCode)),
		}
	}

	/// Drops a comparison that nothing will finish, with its leases.
	#[cold]
	#[inline(never)]
	pub(crate) fn forget_waiting(&mut self) {
		if let Some(cell) = self.waiting.take() {
			// The error that led here is the one to report.
			let _ = self.release(cell);
		}
	}

	/// The comparison that waits, and the function that finishes it.
	#[cold]
	#[inline(never)]
	pub(crate) fn waiting_comparison(&mut self) -> Result<(Value, Value)> {
		let cell = self.take_waiting()?;
		let cursor = self.compared(cell)?;
		let function = self.step_finish(cursor);
		self.release(cursor)?;
		Ok((cell, function?))
	}

	fn draw_list_values(&self, owner: Handle) -> Result<&[Value]> {
		match self.compared_payload(owner)? {
			Payload::List { values, .. } => Ok(values),
			_ => Err(error(ErrorKind::InvalidCode)),
		}
	}

	fn draw_field_key(&self, owner: Handle, at: usize) -> Result<&str> {
		self.compared_payload(owner)?
			.record_fields()?
			.get(at)
			.map(|(key, _)| key.as_str())
			.ok_or_else(|| error(ErrorKind::InvalidCode))
	}

	fn compare_draw_step(
		&self,
		task: DrawTask,
		op: Binary,
		stack: &mut Vec<DrawTask>,
	) -> Result<Option<Option<Ordering>>> {
		let (left, right, depth) = match task {
			DrawTask::Sequence(a, b, index, depth) => {
				return Ok(match (a.get(self, index)?, b.get(self, index)?) {
					(Some(a_child), Some(b_child)) => {
						stack.try_push(DrawTask::Sequence(a, b, index + 1, depth))?;
						stack.try_push(DrawTask::Pair(a_child, b_child, depth + 1))?;
						None
					}
					(None, None) => None,
					(None, Some(_)) => Some(Some(Ordering::Less)),
					(Some(_), None) => Some(Some(Ordering::Greater)),
				});
			}
			DrawTask::Object(a, b, index, depth) => {
				if let Payload::Collection(table) = self.compared_payload(a)? {
					let Some(i) = table.bucket(index) else {
						return Ok(None);
					};
					let (key, v) = table.pair(i);
					let other = self.collection(b)?;
					let Some(j) = self.lookup_at(other, key, depth)? else {
						return Ok(Some(Some(Ordering::Less)));
					};
					stack.try_push(DrawTask::Object(a, b, i + 1, depth))?;
					if table.tag == Type::HashMap {
						stack.try_push(DrawTask::Pair(
							DrawItem::Value(v),
							DrawItem::Value(other.pair(j).1),
							depth + 1,
						))?;
					}
					return Ok(None);
				}
				let fields = self.compared_payload(a)?.record_fields()?;
				let other = self.compared_payload(b)?;
				let Some((key, value)) = fields.get(index) else {
					return Ok(None);
				};
				let Some(at) = other.key_position(key)? else {
					return Ok(Some(Some(Ordering::Less)));
				};
				let rhs = other.record_fields()?[at].1;
				stack.try_push(DrawTask::Object(a, b, index + 1, depth))?;
				stack.try_push(DrawTask::Pair(
					DrawItem::Value(*value),
					DrawItem::Value(rhs),
					depth + 1,
				))?;
				return Ok(None);
			}
			DrawTask::Pair(a, b, depth) => (a, b, depth),
			_ => return Err(error(ErrorKind::InvalidCode)),
		};
		if depth > 64 {
			return Err(error(ErrorKind::ValueDepth).with_detail(Detail::ValueDepth));
		}
		let a = left.borrow(self)?;
		let lhs = match self.item_type(a) {
			Ok(lhs) => lhs,
			Err(e) => return Err(self.unread_pair(op, a, right.borrow(self)?, e)),
		};
		if matches!(lhs, TypeName::Vec | TypeName::VecDeque | TypeName::Tuple) {
			if let (Item::Value(Value::Heap(left)), DrawItem::Value(cursor)) = (a, right) {
				if self.sequence_draw_candidate(cursor)? {
					stack.try_push(DrawTask::StartDraw {
						left,
						cursor,
						depth,
					})?;
					return Ok(None);
				}
			}
		}
		let b = right.borrow(self)?;
		let rhs = if lhs == TypeName::Bytes {
			self.protocol_type(b)?
		} else {
			self.item_type(b)
				.map_err(|e| self.unread_pair(op, a, b, e))?
		};
		let mut sequence = |left, right| -> Result<Option<Option<Ordering>>> {
			stack.try_push(DrawTask::Sequence(left, right, 0, depth))?;
			Ok(None)
		};
		if let (TypeName::Struct(lhs), TypeName::Struct(rhs)) = (lhs, rhs) {
			if lhs == rhs {
				use super::super::nominal::variant_info;
				if let (Some((a_variant, _)), Some((b_variant, _))) =
					(variant_info(lhs), variant_info(rhs))
				{
					if a_variant != b_variant {
						return Ok(Some(Some(Ordering::Less)));
					}
				}
				let symbol = BinarySymbol::from_op(op, false);
				return sequence(
					DrawSequence::from_view(left, self.nominal_sequence(a, symbol)?)?,
					DrawSequence::from_view(right, self.nominal_sequence(b, symbol)?)?,
				);
			}
		}
		if lhs == TypeName::Bytes {
			let Item::Value(left) = a else {
				return Err(error(ErrorKind::InvalidCode));
			};
			let bytes = self.local_bytes(left)?;
			if rhs != TypeName::Bytes {
				return Err(error(ErrorKind::Type).with_detail(Detail::ExpectedType {
					expected: lhs,
					found: rhs,
				}));
			}
			let Item::Value(right) = b else {
				return Err(error(ErrorKind::InvalidCode));
			};
			return Ok(Some(Some(bytes.cmp(self.local_bytes(right)?))));
		}
		if lhs == TypeName::String {
			let left = self
				.item_text(a)?
				.ok_or_else(|| error(ErrorKind::InvalidCode))?;
			let right = self
				.item_text(b)?
				.ok_or_else(|| self.expected_pair(TypeName::String, b))?;
			return Ok(Some(Some(left.cmp(right))));
		}
		let list_type = if lhs == TypeName::VecDeque {
			Type::VecDeque
		} else if lhs == TypeName::Vec {
			Type::Vec
		} else {
			Type::Tuple
		};
		if let Some(view) = self.list_view(a, list_type)? {
			if matches!(a, Item::Value(Value::Unit)) {
				return if matches!(b, Item::Value(Value::Unit)) {
					Ok(None)
				} else {
					Err(self.unsupported_pair(op, a, b))
				};
			}
			return sequence(
				DrawSequence::from_view(left, view)?,
				DrawSequence::from_view(right, self.iterable_view(b)?)?,
			);
		}
		if let Item::Value(Value::Heap(owner)) = a {
			let decision = match self.compared_payload(owner)? {
				Payload::Collection(table) => {
					if lhs != rhs {
						return Err(self.expected_pair(lhs, b));
					}
					let Item::Value(Value::Heap(other)) = b else {
						return Err(self.expected_pair(lhs, b));
					};
					if table.len == self.collection(other)?.len {
						stack.try_push(DrawTask::Object(owner, other, 0, depth))?;
						return Ok(None);
					}
					Ordering::Less
				}

				Payload::List { .. } | Payload::Record { .. } => {
					return Err(self.unsupported_pair(op, a, b))
				}
				Payload::Object { fields, .. } => {
					let Item::Value(Value::Heap(other)) = b else {
						return Err(self.expected_pair(lhs, b));
					};
					let obj = self.compared_payload(other)?;
					if !matches!(obj, Payload::Object { .. }) {
						return Err(self.expected_pair(lhs, b));
					}
					if fields.len() == obj.record_fields()?.len() {
						stack.try_push(DrawTask::Object(owner, other, 0, depth))?;
						return Ok(None);
					}
					Ordering::Less
				}
				Payload::Variant { tag, success, .. } => {
					let Item::Value(Value::Heap(other)) = b else {
						return Err(self.expected_pair(lhs, b));
					};
					match self.compared_payload(other)? {
						Payload::Variant {
							tag: rhs,
							success: flag,
							..
						} if tag == rhs => {
							if success == flag {
								return sequence(
									DrawSequence::Inside(owner),
									DrawSequence::Inside(other),
								);
							}
							success.cmp(flag)
						}
						_ => return Err(self.expected_pair(lhs, b)),
					}
				}
				Payload::OtherRange(shape) => {
					let Item::Value(Value::Heap(other)) = b else {
						return Err(self.expected_pair(lhs, b));
					};
					if !matches!(self.compared_payload(other)?, Payload::OtherRange(rhs) if rhs.tag == shape.tag)
					{
						return Err(self.expected_pair(lhs, b));
					}
					return sequence(DrawSequence::Inside(owner), DrawSequence::Inside(other));
				}
				Payload::Range { .. } | Payload::ValueRange { .. } => {
					let Item::Value(Value::Heap(other)) = b else {
						return Err(self.expected_pair(lhs, b));
					};
					if !matches!(
						self.compared_payload(other)?,
						Payload::Range { .. } | Payload::ValueRange { .. }
					) {
						return Err(self.expected_pair(lhs, b));
					}
					return sequence(DrawSequence::Inside(owner), DrawSequence::Inside(other));
				}
				_ => return Err(self.unsupported_pair(op, a, b)),
			};
			return Ok(Some(Some(decision)));
		}
		if let (Item::Value(a_value), Item::Value(b_value)) = (a, b) {
			if matches!(a_value, Value::I64(_) | Value::U64(_))
				&& !matches!(
					b_value,
					Value::I64(_) | Value::U64(_) | Value::Heap(_) | Value::Function { .. }
				) {
				return Err(
					error(ErrorKind::Type).with_detail(Detail::ExpectedNumber { found: rhs })
				);
			}
			if let (Value::Type(a), Value::Type(b)) = (a_value, b_value) {
				return Ok(Some(Some(type_hash(a)?.cmp(&type_hash(b)?))));
			}
			let equal = arithmetic::binary(Binary::Eq, a_value, b_value).map_err(|e| {
				if e.kind == ErrorKind::Type {
					self.unsupported_pair(op, a, b)
				} else {
					e
				}
			})?;
			return Ok((equal != Value::Bool(true)).then_some(Some(Ordering::Less)));
		}
		Err(self.unsupported_pair(op, a, b))
	}

	fn sequence_draw_candidate(&self, value: Value) -> Result<bool> {
		let Value::Heap(handle) = value else {
			return Ok(false);
		};
		Ok(match self.entry(handle)?.payload.as_ref() {
			Some(Payload::Collection(d)) => d.tag != Type::VecDeque,
			Some(Payload::OtherRange(shape)) => {
				matches!(shape.tag, Type::RangeFrom | Type::RangeInclusive)
			}
			Some(Payload::OtherRangeIterator {
				tag: Type::Future | Type::Stream,
				..
			}) => false,
			Some(Payload::OtherRangeIterator { state, .. }) => !matches!(
				state.kind,
				super::boxed_iterator::Kind::Hold
					| super::boxed_iterator::Kind::Guard { .. }
					| super::boxed_iterator::Kind::Comparison(_)
			),
			Some(
				Payload::VectorIterator(_)
				| Payload::OptionIterator { .. }
				| Payload::RangeIterator { .. }
				| Payload::ValueRangeIterator { .. },
			) => true,
			Some(Payload::Moved(Type::Iterator)) => self.moved_iterator_name(handle).is_some(),
			Some(Payload::Moved(Type::Generator)) => true,
			_ => false,
		})
	}

	#[cold]
	#[inline(never)]
	fn compare_with_draws(
		&mut self,
		op: Binary,
		a: Value,
		b: Value,
		depth: usize,
		#[cfg(test)] observe: &mut dyn FnMut(Value, Option<Value>),
	) -> Result<Option<Ordering>> {
		let mut stack = Vec::<DrawTask>::new();
		stack.try_push(DrawTask::Pair(
			DrawItem::Value(a),
			DrawItem::Value(b),
			depth,
		))?;
		self.draw_tasks(
			op,
			stack,
			#[cfg(test)]
			observe,
		)
	}

	fn draw_tasks(
		&mut self,
		op: Binary,
		mut stack: Vec<DrawTask>,
		#[cfg(test)] observe: &mut dyn FnMut(Value, Option<Value>),
	) -> Result<Option<Ordering>> {
		let result = (|| {
			while let Some(task) = stack.pop() {
				let next = match task {
					DrawTask::StartDraw {
						left,
						cursor,
						depth,
					} => {
						// Reserve the cleanup slot before taking a cursor root.
						stack.try_reserve(2)?;
						let cursor = self.iterator(cursor)?;
						stack.try_push(DrawTask::Release(cursor))?;
						stack.try_push(DrawTask::Draw {
							left,
							cursor,
							index: 0,
							depth,
						})?;
						None
					}
					DrawTask::Draw {
						left,
						cursor,
						index,
						depth,
					} => {
						let a = match self.compared_payload(left)? {
							Payload::Collection(d) => d.element(index),
							_ => self.draw_list_values(left)?.get(index).copied(),
						};
						// No borrowed view survives the advance. If pushing a
						// child fails after a draw, its release task stays pending.
						stack.try_reserve(1)?;
						let b = self.iterator_next(cursor)?;
						if b.is_none() && self.step_wanted(cursor) {
							stack.try_push(DrawTask::Draw {
								left,
								cursor,
								index,
								depth,
							})?;
							self.waiting = Some(self.suspend(op, cursor, &mut stack)?);
							return Err(
								error(ErrorKind::InvalidCode).with_detail(Detail::Suspended)
							);
						}
						#[cfg(test)]
						observe(cursor, b);
						if let Some(value @ Value::Heap(_)) = b {
							stack.try_push(DrawTask::Release(value))?;
						}

						match (a, b) {
							(Some(a), Some(b)) => {
								// Keep the child above its release and next draw
								// below it, so re-entrance sees the current cursor.
								let release = if matches!(b, Value::Heap(_)) {
									Some(stack.len() - 1)
								} else {
									None
								};
								let next = DrawTask::Draw {
									left,
									cursor,
									index: index + 1,
									depth,
								};
								if let Some(release) = release {
									stack.try_insert(release, next)?;
								} else {
									stack.try_push(next)?;
								}
								stack.try_push(DrawTask::Pair(
									DrawItem::Value(a),
									DrawItem::Value(b),
									depth + 1,
								))?;
								None
							}
							(None, None) => None,
							(None, Some(_)) => Some(Some(Ordering::Less)),
							(Some(_), None) => Some(Some(Ordering::Greater)),
						}
					}
					DrawTask::Release(value) => {
						self.release(value)?;
						None
					}
					other => self.compare_draw_step(other, op, &mut stack)?,
				};

				if let Some(order) = next {
					if order != Some(Ordering::Equal) {
						return Ok(order);
					}
				}
			}
			Ok(Some(Ordering::Equal))
		})();

		let mut result = result;
		while let Some(task) = stack.pop() {
			if let DrawTask::Release(value) = task {
				if let Err(error) = self.release(value) {
					if result.is_ok() {
						result = Err(error);
					}
				}
			}
		}
		result
	}
}

/// The stock type hash of a type value. Type values order by this hash, as in
/// stock, and print as `Type(<hash>)`.
pub(super) fn type_hash(tag: Type) -> Result<u64> {
	use crate::runtime as rt;
	use crate::TypeHash;
	Ok(match tag {
		Type::Unit => <()>::HASH.into_inner(),
		Type::Bool => bool::HASH.into_inner(),
		Type::I64 => i64::HASH.into_inner(),
		Type::U64 => u64::HASH.into_inner(),
		Type::F64 => f64::HASH.into_inner(),
		Type::Char => char::HASH.into_inner(),
		Type::Ordering => core::cmp::Ordering::HASH.into_inner(),
		Type::String => String::HASH.into_inner(),
		Type::Bytes => rt::Bytes::HASH.into_inner(),
		Type::Array => crate::packed_array::Array::HASH.into_inner(),
		Type::ArrayIter => crate::modules::num::array::iterator::ArrayIter::HASH.into_inner(),
		Type::Snapshot => crate::modules::mem::Snapshot::HASH.into_inner(),
		Type::HashMap => crate::modules::collections::hash_map::HashMap::HASH.into_inner(),
		Type::HashSet => crate::modules::collections::hash_set::HashSet::HASH.into_inner(),
		Type::VecDeque => crate::modules::collections::vec_deque::VecDeque::HASH.into_inner(),
		Type::Vec => crate::runtime::Vec::HASH.into_inner(),
		Type::Tuple => crate::runtime::OwnedTuple::HASH.into_inner(),
		Type::Function => crate::runtime::Function::HASH.into_inner(),
		Type::Object => rt::Object::HASH.into_inner(),
		Type::Future => rt::Future::HASH.into_inner(),
		Type::Stream => rt::Stream::HASH.into_inner(),
		Type::Generator => rt::Generator::HASH.into_inner(),
		Type::GeneratorState => rt::GeneratorState::HASH.into_inner(),
		Type::ControlFlow => rt::ControlFlow::HASH.into_inner(),
		Type::Option => Option::<rt::Value>::HASH.into_inner(),
		Type::Result => core::result::Result::<rt::Value, rt::Value>::HASH.into_inner(),
		Type::Range => rt::Range::HASH.into_inner(),
		Type::RangeFrom => rt::RangeFrom::HASH.into_inner(),
		Type::RangeFull => rt::RangeFull::HASH.into_inner(),
		Type::RangeInclusive => rt::RangeInclusive::HASH.into_inner(),
		Type::RangeTo => rt::RangeTo::HASH.into_inner(),
		Type::RangeToInclusive => rt::RangeToInclusive::HASH.into_inner(),
		Type::Struct(nominal) | Type::Host(nominal) => {
			crate::execution::nominal::hash_copy(nominal)
				.ok_or_else(|| error(ErrorKind::InvalidCode))?
		}
		// The coarse tag cannot be produced as a type value.
		Type::Iterator => return Err(error(ErrorKind::InvalidCode)),
		tag => tag
			.iterator_name()
			.and_then(|name| name.builtin_hash())
			.ok_or_else(|| error(ErrorKind::InvalidCode))?
			.into_inner(),
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use rune_alloc::limit;

	fn store() -> Store {
		Store::new(super::super::Limits::default()).unwrap()
	}

	#[test]
	fn comparison_stack_failure_and_nested_handle_errors_do_not_mutate_store() {
		let mut s = store();
		let inner = s.list(Type::Vec, &[Value::I64(1)]).unwrap();
		let outer = s.list(Type::Tuple, &[inner]).unwrap();
		let before = s.state_for_test();
		assert_eq!(
			limit::with(0, || s.compare_read_only(Binary::Eq, outer, outer))
				.call()
				.unwrap_err()
				.kind,
			ErrorKind::Allocation
		);
		assert_eq!(before, s.state_for_test());
		assert_eq!(
			s.compare_read_only(Binary::Eq, outer, outer).unwrap(),
			Value::Bool(true)
		);
		s.invalidate(inner).unwrap();
		let before = s.state_for_test();
		let e = s.compare_read_only(Binary::Eq, outer, outer).unwrap_err();
		assert_eq!(e.kind, ErrorKind::AccessConflict);
		assert_eq!(
			e.detail,
			Detail::Moved {
				access: crate::execution::error::MovedAccess::Read
			}
		);
		assert_eq!(before, s.state_for_test());
	}

	#[test]
	fn scalar_comparisons_need_no_allocation_and_nan_remains_unordered() {
		let s = store();
		for op in [Binary::Eq, Binary::Lt, Binary::Le, Binary::Gt, Binary::Ge] {
			assert_eq!(
				limit::with(0, || s.compare_read_only(
					op,
					Value::F64(f64::NAN),
					Value::F64(f64::NAN)
				))
				.call()
				.unwrap(),
				Value::Bool(false)
			);
		}
		assert_eq!(
			limit::with(0, || s.compare_read_only(
				Binary::Eq,
				Value::Unit,
				Value::Unit
			))
			.call()
			.unwrap(),
			Value::Bool(true)
		);
	}

	#[test]
	fn exact_walk_depth_cycles_and_early_difference_leave_store_unchanged() {
		let mut s = store();
		let mut v = Value::I64(1);
		for _ in 0..63 {
			let next = s.list(Type::Vec, &[v]).unwrap();
			s.release(v).unwrap();
			v = next;
		}
		assert_eq!(
			s.compare_read_only(Binary::Eq, v, v).unwrap(),
			Value::Bool(true)
		);
		let deeper = s.list(Type::Vec, &[v]).unwrap();
		let before = s.state_for_test();
		let e = s.compare_read_only(Binary::Eq, deeper, deeper).unwrap_err();
		assert_eq!(
			(e.kind, e.detail),
			(ErrorKind::ValueDepth, Detail::ValueDepth)
		);
		assert_eq!(before, s.state_for_test());
		let cycle = s.list(Type::Vec, &[]).unwrap();
		s.push(cycle, cycle).unwrap();
		assert_eq!(
			s.compare_read_only(Binary::Eq, cycle, cycle)
				.unwrap_err()
				.kind,
			ErrorKind::ValueDepth
		);
		let a = s.list(Type::Vec, &[Value::I64(1), cycle]).unwrap();
		let b = s.list(Type::Vec, &[Value::I64(2), cycle]).unwrap();
		assert_eq!(
			s.compare_read_only(Binary::Eq, a, b).unwrap(),
			Value::Bool(false)
		);
	}

	#[test]
	fn nested_leaf_details_and_prefix_precedence_are_exact() {
		let mut s = store();
		let text = s.string("a").unwrap();
		let a = s.list(Type::Vec, &[text]).unwrap();
		let b = s
			.list(Type::Tuple, &[Value::I64(1), Value::I64(2)])
			.unwrap();
		assert_eq!(
			s.compare_read_only(Binary::Eq, a, b).unwrap_err().detail,
			Detail::ExpectedType {
				expected: TypeName::String,
				found: TypeName::I64
			}
		);
		let pair = s.list(Type::Tuple, &[text, Value::I64(3)]).unwrap();
		let seq = s.list(Type::Vec, &[pair]).unwrap();
		let object = s.record(Type::Object, &[("a", Value::I64(3))]).unwrap();
		assert_eq!(
			s.compare_read_only(Binary::Eq, seq, object).unwrap(),
			Value::Bool(true)
		);
	}

	#[test]
	fn comparison_draws_preserve_iterator_state() {
		// Both walks must agree on every kind of read-only continuation and its errors.
		use crate::execution::nominal::{Shape, Staging, PROVISIONAL};
		let mut staging = Staging::default();
		let named = staging
			.stage_variant_order(
				0x4950_0001,
				format_args!("ComparisonRecord"),
				Shape::Named,
				0,
				0,
				&["x"],
			)
			.unwrap();
		let tuple = staging
			.stage_variant_order(
				0x4950_0002,
				format_args!("ComparisonTuple"),
				Shape::Tuple(1),
				0,
				0,
				&[],
			)
			.unwrap();
		let variant_a = staging
			.stage_variant_order(
				0x4950_0003,
				format_args!("ComparisonVariant::A"),
				Shape::Tuple(1),
				0x4950_0005,
				0,
				&[],
			)
			.unwrap();
		let variant_b = staging
			.stage_variant_order(
				0x4950_0004,
				format_args!("ComparisonVariant::B"),
				Shape::Tuple(1),
				0x4950_0005,
				1,
				&[],
			)
			.unwrap();
		let mut remap = staging.prepare_remap().unwrap();
		staging.commit(&mut remap).unwrap();
		let resolve = |tag: crate::execution::value::Nominal| {
			Type::Struct(if tag.0 & PROVISIONAL == 0 {
				tag
			} else {
				remap[(tag.0 & !PROVISIONAL) as usize]
			})
		};
		let mut finite = self::store();
		let one = Value::I64(1);
		let two = Value::I64(2);
		let text = finite.string("a").unwrap();
		let other_text = finite.string("b").unwrap();
		let bytes = finite.import_host_bytes(b"a").unwrap();
		let other_bytes = finite.import_host_bytes(b"b").unwrap();
		let vector = finite.list(Type::Vec, &[one, two]).unwrap();
		let tuple_value = finite.list(Type::Tuple, &[one, two]).unwrap();
		let object = finite.record(Type::Object, &[("a", one)]).unwrap();
		let object_other = finite.record(Type::Object, &[("b", one)]).unwrap();
		let object_empty = finite.record(Type::Object, &[]).unwrap();
		let pair = finite.list(Type::Tuple, &[text, one]).unwrap();
		let pairs = finite.list(Type::Vec, &[pair]).unwrap();
		let record = finite.record(resolve(named), &[("x", one)]).unwrap();
		let nominal_tuple = finite.list(resolve(tuple), &[one]).unwrap();
		let variant_a = finite.list(resolve(variant_a), &[one]).unwrap();
		let variant_b = finite.list(resolve(variant_b), &[one]).unwrap();
		let present = finite.variant(Type::Option, true, Some(one)).unwrap();
		let absent = finite.variant(Type::Option, false, None).unwrap();
		let ok = finite.variant(Type::Result, true, Some(one)).unwrap();
		let err = finite.variant(Type::Result, false, Some(one)).unwrap();
		let range = finite.range(1, 3).unwrap();
		let unsigned_range = finite.range_values(Value::U64(1), Value::U64(3)).unwrap();
		let unsigned_list = finite
			.list(Type::Vec, &[Value::U64(1), Value::U64(2)])
			.unwrap();
		let chars = finite
			.range_values(Value::Char('a'), Value::Char('c'))
			.unwrap();
		let char_list = finite
			.list(Type::Vec, &[Value::Char('a'), Value::Char('b')])
			.unwrap();
		let ranged_string = finite.range_values(text, other_text).unwrap();
		let inclusive = finite
			.other_range(Type::RangeInclusive, &[one, two])
			.unwrap();
		let from = finite.other_range(Type::RangeFrom, &[one]).unwrap();
		let full = finite.other_range(Type::RangeFull, &[]).unwrap();
		let moved = finite.string("gone").unwrap();
		finite.invalidate(moved).unwrap();
		let mut depth64 = one;
		for _ in 0..63 {
			depth64 = finite.list(Type::Vec, &[depth64]).unwrap();
		}
		let depth65 = finite.list(Type::Vec, &[depth64]).unwrap();
		let cases = [
			("unit", Value::Unit, Value::Unit),
			("unit with rhs", Value::Unit, vector),
			("numeric", one, Value::U64(1)),
			("numeric differs", one, two),
			("number error", one, Value::Bool(true)),
			("unsupported scalar", Value::Bool(true), text),
			("nan", Value::F64(f64::NAN), Value::F64(f64::NAN)),
			(
				"type hash",
				Value::Type(Type::Vec),
				Value::Type(Type::Tuple),
			),
			(
				"iterator type hash",
				Value::Type(Type::VecIter),
				Value::Type(Type::ObjectIter),
			),
			("string", text, other_text),
			("string type error", text, one),
			("string moved error", text, moved),
			("bytes", bytes, other_bytes),
			("bytes type error", bytes, one),
			("bytes moved error", bytes, moved),
			("list", vector, tuple_value),
			("shorter", vector, Value::Unit),
			("longer rhs", finite.list(Type::Vec, &[]).unwrap(), vector),
			("object pairs", pairs, object),
			("object fields", object, object),
			("object missing field", object, object_other),
			("object size", object, object_empty),
			("object type error", object, one),
			("record", record, record),
			("record mismatch", record, nominal_tuple),
			("nominal tuple", nominal_tuple, nominal_tuple),
			("tuple mismatch", nominal_tuple, record),
			("variants same case", variant_a, variant_a),
			("variants different cases", variant_a, variant_b),
			("option", present, present),
			("option empty", present, absent),
			("option type error", present, ok),
			("result", ok, ok),
			("result different case", ok, err),
			("range elements", vector, range),
			("unsigned elements", unsigned_list, unsigned_range),
			("char elements", char_list, chars),
			("range bounds", range, unsigned_range),
			("range bounds type error", range, ranged_string),
			("range type error", range, one),
			("invalid iterable range", vector, ranged_string),
			("two bounds", inclusive, inclusive),
			("one bound", from, from),
			("zero bounds", full, full),
			("range kind error", inclusive, from),
			("missing iterator protocol", vector, one),
			("depth 64", depth64, depth64),
			("depth 65", depth65, depth65),
			("moved left", moved, text),
			("moved right", vector, moved),
		];
		for (label, left, right) in cases {
			for operation in [Binary::Eq, Binary::Ne] {
				let borrowed = finite.compare_order::<false, false>(operation, left, right);
				let drawing = finite.compare_with_draws(
					operation,
					left,
					right,
					1,
					&mut |_, _| unreachable!(),
				);
				let equal = |result: Result<Option<Ordering>>| {
					result.map(|order| order == Some(Ordering::Equal))
				};
				assert_eq!(equal(drawing), equal(borrowed), "{label} for {operation:?}");
			}
		}

		let mut store = store();
		let inner = store.list(Type::Vec, &[]).unwrap();
		let source = store.list(Type::Vec, &[inner, Value::I64(9)]).unwrap();
		let iterator = store.iterator(source).unwrap();
		store.push(inner, iterator).unwrap();
		let item = store.list(Type::Vec, &[Value::I64(9)]).unwrap();
		let middle = store.list(Type::Vec, &[item]).unwrap();
		let left = store.list(Type::Vec, &[middle]).unwrap();

		assert_eq!(
			store.compare(Binary::Eq, left, iterator).unwrap(),
			Value::Bool(true)
		);
		assert_eq!(store.iterator_next(iterator).unwrap(), None);
		assert_eq!(store.shared_readers(source), Some(1));

		store.set(inner, 0, Value::Unit).unwrap();
		for root in [left, middle, item, iterator, source, inner] {
			store.release(root).unwrap();
		}
		assert_eq!((store.live, store.bytes, store.edges), (0, 0, 0));
	}

	#[test]
	fn comparison_draw_cleanup_preserves_store_accounting() {
		use crate::function::text::Method;
		#[derive(Clone, Copy, Debug)]
		enum Case {
			Range,
			HeldRange,
			Vector,
			Option,
			Object,
			Chars,
			Split,
			Reentrant,
		}
		for case in [
			Case::Range,
			Case::HeldRange,
			Case::Vector,
			Case::Option,
			Case::Object,
			Case::Chars,
			Case::Split,
			Case::Reentrant,
		] {
			for memory in 0.. {
				let mut store = store();
				let text = store.string("a").unwrap();
				let pair = store.list(Type::Tuple, &[text, Value::I64(1)]).unwrap();
				let inner = store.list(Type::Vec, &[]).unwrap();
				let leaf = store.list(Type::Vec, &[text]).unwrap();
				let middle = store.list(Type::Vec, &[leaf]).unwrap();
				let mut owns_source = true;
				let (source, right, expected, next) = match case {
					Case::Range => {
						let range = store
							.other_range(Type::RangeFrom, &[Value::I64(1)])
							.unwrap();
						owns_source = false;
						(range, range, Some(Value::I64(1)), ["1", "2", "3"])
					}
					Case::HeldRange => {
						let range = store
							.other_range(Type::RangeFrom, &[Value::I64(1)])
							.unwrap();
						(
							range,
							store.iterator(range).unwrap(),
							Some(Value::I64(1)),
							["1", "2", "3"],
						)
					}
					Case::Vector => {
						let vec = store.list(Type::Vec, &[text, text]).unwrap();
						(
							vec,
							store.iterator(vec).unwrap(),
							Some(text),
							["\"a\"", "\"a\"", ""],
						)
					}
					Case::Option => {
						let option = store.variant(Type::Option, true, Some(text)).unwrap();
						(
							option,
							store.iterator(option).unwrap(),
							Some(text),
							["\"a\"", "", ""],
						)
					}
					Case::Object => {
						let object = store
							.record(Type::Object, &[("a", Value::I64(1)), ("b", Value::I64(2))])
							.unwrap();
						(
							object,
							store.iterator(object).unwrap(),
							Some(pair),
							["(\"a\", 1)", "(\"b\", 2)", ""],
						)
					}
					Case::Chars => {
						let source = store.string("ab").unwrap();
						(
							source,
							store.pipeline_chars(source).unwrap(),
							Some(Value::Char('a')),
							["'a'", "'b'", ""],
						)
					}
					Case::Split => {
						let source = store.string("a,b").unwrap();
						let it = store
							.text_method(Method::Split, &[source, Value::Char(',')])
							.unwrap();
						// Empty left means the allocated string is never compared.
						(source, it, None, ["\"a\"", "\"b\"", ""])
					}
					Case::Reentrant => {
						let source = store.list(Type::Vec, &[inner, text]).unwrap();
						let iterator = store.iterator(source).unwrap();
						store.push(inner, iterator).unwrap();
						(
							source,
							iterator,
							Some(middle),
							["[<iterator>]", "\"a\"", ""],
						)
					}
				};
				let left = store.list(Type::Vec, expected.as_slice()).unwrap();
				let before = (store.live, store.bytes, store.edges);
				let readers = store.shared_readers(source);

				// The observer counts successful draws, irrespective of the
				// result of the comparison or its subsequent stack insertion.
				let mut draws = 0;
				let result = limit::with(memory, || {
					store.compare_with_draws(Binary::Eq, left, right, 1, &mut |cursor, value| {
						if (cursor == right || matches!(case, Case::Range)) && value.is_some() {
							draws += 1;
						}
					})
				})
				.call();
				assert!(draws <= 2, "{case:?} with {memory} bytes");
				let expected_order = match case {
					Case::Option | Case::Reentrant => Ordering::Equal,
					_ => Ordering::Less,
				};
				match result {
					Ok(order) => {
						assert_eq!(order, Some(expected_order), "{case:?} with {memory} bytes")
					}
					Err(error) => assert_eq!(
						error.kind,
						ErrorKind::Allocation,
						"{case:?} with {memory} bytes"
					),
				}
				if result.is_ok() {
					assert_eq!(
						draws,
						match case {
							Case::Option | Case::Split => 1,
							_ => 2,
						},
						"{case:?}"
					);
				}

				let taken_option = usize::from(matches!(case, Case::Option) && draws != 0);
				assert_eq!(
					(store.live, store.bytes, store.edges),
					(before.0, before.1, before.2 - taken_option),
					"{case:?} with {memory} bytes"
				);
				assert_eq!(store.shared_readers(source), readers);
				if owns_source {
					let next_value = store.iterator_next(right).unwrap();
					if let Some(value) = next_value {
						if matches!(case, Case::Reentrant) && draws == 0 {
							assert_eq!(value, inner);
						} else {
							assert_eq!(
								store.format_value(value, true).unwrap().as_str(),
								next[draws]
							);
						}
						store.release(value).unwrap();
					} else {
						assert!(next[draws].is_empty(), "{case:?} with {memory} bytes");
					}
				} else {
					let cursor = store.iterator(right).unwrap();
					assert_eq!(store.iterator_next(cursor).unwrap(), Some(Value::I64(1)));
					store.release(cursor).unwrap();
				}

				if matches!(case, Case::Reentrant) {
					store.set(inner, 0, Value::Unit).unwrap();
				}
				store.release(right).unwrap();
				if owns_source {
					store.release(source).unwrap();
				}
				for root in [left, middle, leaf, inner, pair, text] {
					store.release(root).unwrap();
				}
				assert_eq!(
					(store.live, store.bytes, store.edges),
					(0, 0, 0),
					"{case:?} with {memory} bytes"
				);
				if result.is_ok() {
					break;
				}
			}
		}
	}
}
