//! Direct iterator chains: the stock argument and element conversions and
//! the per-element steps the expanded chains call (C17d terminals, C17e
//! adapters). Traversal itself is
//! emitted as charged instructions.
use super::super::error::{Detail, HostCause, IntTarget, IntValue, MovedAccess, TypeName};
use super::*;
use crate::function::iter_terminal::Number;
use crate::TypeHash;

impl Store {
	/// Whether `value` has moved and was an iterator whose type has no `len`.
	fn moved_without_len(&self, value: Value) -> bool {
		use TypeName as T;
		let Value::Heap(h) = value else {
			return false;
		};
		self.moved_iterator_name(h).is_some_and(|name| {
			matches!(
				name,
				T::HashMapIter
					| T::HashMapKeys
					| T::HashMapValues
					| T::Difference
					| T::Intersection
					| T::Union
					| T::VecIter
					| T::OptionIter
					| T::CharRangeIter
					| T::CharRangeInclusiveIter
					| T::RangeFromIter
					| T::UnsignedRangeFromIter
					| T::CharRangeFromIter
					| T::StringSplit
					| T::CharSplit
					| T::FunctionSplit
					| T::Chars
					| T::Filter
					| T::FilterMap
					| T::FlatMap
					| T::GeneratorIter
					| T::Once
					| T::Empty
			)
		})
	}

	/// Called when the ordinary container length method does not apply.
	#[cold]
	pub(crate) fn iterator_method_len(&self, mut value: Value) -> Result<usize> {
		use super::boxed_iterator::Kind;
		let tag = self.tag(value)?;
		if tag != Type::Iterator {
			if tag == Type::Array {
				return Ok(self
					.array_owner(value)
					.map_err(super::packed_array::moved_receiver)?
					.len());
			}
			if matches!(tag, Type::HashMap | Type::HashSet | Type::VecDeque) {
				let Value::Heap(h) = value else {
					return Err(err(ErrorKind::InvalidCode));
				};
				return Ok(self.collection(h)?.len);
			}
			if tag == Type::Bytes {
				return Ok(self.local_bytes(value)?.len());
			}
			return Err(err(ErrorKind::Type));
		}
		if self.moved_without_len(value) {
			return Err(err(ErrorKind::Type));
		}
		if let Value::Heap(h) = value {
			if let Payload::OtherRangeIterator { state, .. } = self.payload(h)? {
				if let Kind::Collection(c) = state.kind {
					return if c.exact() {
						Ok(c.left)
					} else {
						Err(err(ErrorKind::Type))
					};
				}
			}
			use boxed_iterator::Kind as K;
			if matches!(self.payload(h)?, Payload::OtherRangeIterator { state, .. }
				if matches!(state.kind, K::Window(_) | K::Back | K::Call(..)))
			{
				return self.held_method_len(value);
			}
		}
		loop {
			let owner = self.terminal_type(value)?;
			let hash = owner
				.builtin_hash()
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
			let Value::Heap(h) = value else {
				return Err(err(ErrorKind::InvalidCode));
			};
			if hash == crate::modules::iter::Skip::HASH || hash == crate::modules::iter::Take::HASH
			{
				let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
					return Err(err(ErrorKind::InvalidCode));
				};
				match &state.kind {
					Kind::Take(adapter) if adapter.remaining == 0 => return Ok(0),
					Kind::Take(_) | Kind::Skip(_) => (),
					_ => return Err(err(ErrorKind::InvalidCode)),
				}
				// Text adapters end at a leaf without LEN, or at an exhausted
				// Take. Every enclosing skip/take maps zero to zero.
				value = Value::Heap(state.source.ok_or_else(|| err(ErrorKind::InvalidCode))?);
				let child = self.terminal_type(value)?;
				if matches!(
					child,
					TypeName::Chars
						| TypeName::CharSplit
						| TypeName::FunctionSplit
						| TypeName::StringSplit
				) {
					return Err(
						err(ErrorKind::Type).with_detail(Detail::NoLenProtocol { found: child })
					);
				}
				continue;
			}
			if ![
				TypeName::RangeIter,
				TypeName::UnsignedRangeIter,
				TypeName::RangeInclusiveIter,
				TypeName::UnsignedRangeInclusiveIter,
				TypeName::ObjectIter,
				TypeName::ObjectKeys,
				TypeName::ObjectValues,
			]
			.iter()
			.any(|t| t.builtin_hash() == Some(hash))
			{
				return Err(err(ErrorKind::Type));
			}
			let (start, end) = match self.payload(h)? {
				Payload::VectorIterator(iter) => {
					return Ok(self
						.len(Value::Heap(iter.handle))?
						.saturating_sub(iter.index));
				}
				Payload::RangeIterator { next, end } => (Value::I64(*next), Value::I64(*end)),
				Payload::ValueRangeIterator { next, end } => (*next, *end),
				Payload::OtherRangeIterator { state, .. } => match &state.kind {
					Kind::Range(cursor) => (
						cursor.next,
						cursor.end.ok_or_else(|| err(ErrorKind::InvalidCode))?,
					),
					_ => return Err(err(ErrorKind::InvalidCode)),
				},
				_ => return Err(err(ErrorKind::InvalidCode)),
			};
			// Rune's stock range len uses checked subtraction for both
			// half-open and inclusive ranges, including at exhaustion.
			return match (start, end) {
				(Value::I64(a), Value::I64(b)) => b
					.checked_sub(a)
					.and_then(|n| usize::try_from(n).ok())
					.ok_or_else(|| {
						err(ErrorKind::Panic)
							.with_detail(Detail::SignedRangeLength { start: a, end: b })
					}),
				(Value::U64(a), Value::U64(b)) => b
					.checked_sub(a)
					.and_then(|n| usize::try_from(n).ok())
					.ok_or_else(|| {
						err(ErrorKind::Panic)
							.with_detail(Detail::UnsignedRangeLength { start: a, end: b })
					}),
				_ => Err(err(ErrorKind::InvalidCode)),
			};
		}
	}

	fn terminal_type(&self, value: Value) -> Result<TypeName> {
		self.diagnostic_type(value)
			.ok_or_else(|| err(ErrorKind::InvalidCode))
	}

	/// A `skip`/`take` count, converted as the stock native `usize` argument #1.
	pub(crate) fn adapter_count(&self, n: Value) -> Result<usize> {
		let int = IntValue::of(n).ok_or_else(|| match self.terminal_type(n) {
			Ok(found) => err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
				cause: HostCause::ExpectedNumber,
				arg: 1,
				found,
			}),
			Err(e) => e,
		})?;
		usize::try_from(int.wide()).map_err(|_| {
			err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
				cause: HostCause::IntegerCoercion,
				arg: 1,
				value: int,
				to: IntTarget::Usize,
			})
		})
	}

	/// `std::iter::range(start, end)`: both native `i64` arguments convert in
	/// order before the iterator exists.
	#[cold]
	#[inline(never)]
	pub(crate) fn range_iterator(&mut self, start: Value, end: Value) -> Result<Value> {
		let start = self.range_bound(start, 0)?;
		let end = self.range_bound(end, 1)?;
		self.admit(Payload::RangeIterator { next: start, end })
	}

	fn range_bound(&self, value: Value, arg: u8) -> Result<i64> {
		let Some(int) = IntValue::of(value) else {
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
					cause: HostCause::ExpectedNumber,
					arg,
					found: self.terminal_type(value)?,
				}),
			);
		};
		i64::try_from(int.wide()).map_err(|_| {
			err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
				cause: HostCause::IntegerCoercion,
				arg,
				value: int,
				to: IntTarget::I64,
			})
		})
	}

	/// An element converted as the stock `FromValue` of the `sum`/`product`
	/// type. The error names no argument: the conversion is inside the native.
	pub(crate) fn number_element(&self, value: Value, target: Number) -> Result<Value> {
		if target == Number::F64 {
			return match value {
				Value::F64(_) => Ok(value),
				_ => Err(err(ErrorKind::Type).with_detail(Detail::ExpectedType {
					expected: TypeName::F64,
					found: self.terminal_type(value)?,
				})),
			};
		}
		let Some(int) = IntValue::of(value) else {
			return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedNumber {
				found: self.terminal_type(value)?,
			}));
		};
		let wide = int.wide();
		let (converted, to) = match target {
			Number::I64 => (i64::try_from(wide).ok().map(Value::I64), IntTarget::I64),
			_ => (u64::try_from(wide).ok().map(Value::U64), IntTarget::U64),
		};
		converted.ok_or_else(|| {
			err(ErrorKind::IntegerCoercion).with_detail(Detail::Coerce { value: int, to })
		})
	}

	/// Clone's conversion is on argument zero. The same conversion inside a
	/// reduction describes an element and has no argument index.
	pub(crate) fn integer_clone(&self, value: Value, target: Number) -> Result<Value> {
		self.number_element(value, target).map_err(|mut error| {
			error.detail = match error.detail {
				Detail::ExpectedNumber { found } => Detail::NumericArgumentNumber {
					cause: HostCause::ExpectedNumber,
					arg: 0,
					found,
				},
				Detail::Coerce { value, to } => Detail::NumericArgumentCoerce {
					cause: HostCause::IntegerCoercion,
					arg: 0,
					value,
					to,
				},
				other => other,
			};
			error
		})
	}

	pub(crate) fn require_next(&mut self, value: Value) -> Result<()> {
		if let Value::Heap(h) = value {
			if self.entry(h)?.tag()? == Type::Iterator {
				self.mutable(h)?;
				return Ok(());
			}
		}
		Err(err(ErrorKind::Type).with_detail(Detail::MissingNext {
			found: self.terminal_type(value)?,
		}))
	}

	/// One `sum` (or `product`) step in the accumulator's type, which the
	/// seed fixed. Overflow is the stock "Numerical overflow".
	pub(crate) fn number_fold(&self, acc: Value, element: Value, product: bool) -> Result<Value> {
		let overflow = || err(ErrorKind::Overflow);
		Ok(match acc {
			Value::I64(a) => {
				let Value::I64(b) = self.number_element(element, Number::I64)? else {
					return Err(err(ErrorKind::InvalidCode));
				};
				Value::I64(
					if product {
						a.checked_mul(b)
					} else {
						a.checked_add(b)
					}
					.ok_or_else(overflow)?,
				)
			}
			Value::U64(a) => {
				let Value::U64(b) = self.number_element(element, Number::U64)? else {
					return Err(err(ErrorKind::InvalidCode));
				};
				Value::U64(
					if product {
						a.checked_mul(b)
					} else {
						a.checked_add(b)
					}
					.ok_or_else(overflow)?,
				)
			}
			Value::F64(a) => {
				let Value::F64(b) = self.number_element(element, Number::F64)? else {
					return Err(err(ErrorKind::InvalidCode));
				};
				Value::F64(if product { a * b } else { a + b })
			}
			_ => return Err(err(ErrorKind::InvalidCode)),
		})
	}

	/// Inserts a `(String, value)` element into the collected Object. The key
	/// text is copied: its handle stays readable (stock moves it out).
	#[cold]
	#[inline(never)]
	pub(super) fn collection_pair(&self, element: Value) -> Result<(Value, Value)> {
		let pair = match element {
			Value::Heap(h) => match self.payload(h)? {
				Payload::List {
					tag: Type::Tuple,
					values,
				} => Some(values.as_slice()),
				_ => None,
			},
			Value::Unit => Some(&[][..]),
			_ => None,
		};
		let Some(pair) = pair else {
			return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedType {
				expected: TypeName::Tuple,
				found: self.terminal_type(element)?,
			}));
		};
		let &[key, value] = pair else {
			return Err(err(ErrorKind::Type).with_detail(Detail::TupleLength {
				actual: pair.len(),
				expected: 2,
			}));
		};
		Ok((key, value))
	}
	pub(crate) fn collect_insert(&mut self, object: Value, element: Value) -> Result<()> {
		let (key, value) = self.collection_pair(element)?;
		if self.tag(key).ok() != Some(Type::String) {
			return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedType {
				expected: TypeName::String,
				found: self.terminal_type(key)?,
			}));
		}
		self.set_key(object, indexing::RecordKey::Dynamic(key), value)
	}

	/// A held cursor may already have been moved through another alias.
	/// Vec, Tuple and Object collection consult the stock size hint before NEXT.
	pub(crate) fn read_cursor(&self, value: Value) -> Result<()> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		self.payload(h).map(|_| ())
	}

	/// An adapter of the library takes its receiver as the first argument. The
	/// arguments of the next method find it moved.
	#[cold]
	#[inline(never)]
	pub(crate) fn own_source(&mut self, value: Value) -> Result<()> {
		self.argument(value, 0, super::super::error::MovedAccess::Take)?;
		self.invalidate(value)
	}

	/// The least number of elements that `iterator` still has, as far as it
	/// can tell without drawing one. A number is a promise worked out before.
	/// A moved iterator promises nothing, and the draw reports it.
	#[cold]
	#[inline(never)]
	pub(crate) fn promise(&self, iterator: Value) -> Result<u64> {
		let h = match iterator {
			Value::Heap(h) => h,
			Value::U64(least) => return Ok(least),
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		let Ok(payload) = self.payload(h) else {
			return Ok(0);
		};
		if let Payload::VectorIterator(iter) = payload {
			let len = match self.payload(iter.handle) {
				Ok(Payload::List { values, .. }) => values.len(),
				Ok(Payload::Object { fields, .. }) => fields.len(),
				_ => 0,
			};
			return Ok(len.saturating_sub(iter.index) as u64);
		}
		if let Payload::OtherRangeIterator { state, .. } = payload {
			use boxed_iterator::Kind;
			let source = || match state.source {
				Some(source) => self.promise(Value::Heap(source)),
				None => Ok(0),
			};
			match &state.kind {
				Kind::Missing(found) => {
					return Err(
						err(ErrorKind::Type).with_detail(Detail::MissingHint { found: *found })
					)
				}
				Kind::Collection(c) => return Ok(c.hint().0 as u64),
				Kind::Appending => return Err(err(ErrorKind::InvalidCode)),
				Kind::Range(cursor) if cursor.end.is_none() => return Ok(u64::MAX),
				Kind::Range(_) => (),
				Kind::Split(_) | Kind::Chars(_) | Kind::Hold | Kind::Comparison(_) => return Ok(0),
				Kind::Once | Kind::Empty => return Ok(u64::from(state.source.is_some())),
				Kind::Window(_) | Kind::Back | Kind::Guard { .. } | Kind::Call(..) => {
					return self.held_promise(iterator);
				}
				Kind::Skip(skip) => return Ok(source()?.saturating_sub(skip.remaining as u64)),
				Kind::Take(take) => return Ok(source()?.min(take.remaining as u64)),
			}
		}
		if !matches!(
			payload,
			Payload::OptionIterator { .. }
				| Payload::RangeIterator { .. }
				| Payload::ValueRangeIterator { .. }
				| Payload::OtherRangeIterator { .. }
		) {
			return Ok(0);
		}
		Ok(match self.reversed(iterator)? {
			Reversed::List { len, .. } => len as u64,
			Reversed::Option(payload) => u64::from(payload.is_some()),
			Reversed::Signed { last, .. } | Reversed::Unsigned { last, .. } => {
				last.map_or(0, |last| last.saturating_add(1))
			}
			Reversed::Char { count, .. } => count,
		})
	}

	/// An empty Vec for the elements of `iterator`, see `promise`. A promise is
	/// no measurement, so it never reserves more than `MOST`.
	#[cold]
	#[inline(never)]
	pub(crate) fn vec_with_promise(&mut self, iterator: Value) -> Result<Value> {
		const MOST: u64 = 1024;
		let least = self.promise(iterator)?.min(MOST);
		self.vec_with_capacity(least as usize)
	}

	/// The collected Vec's elements as a new Tuple, in order.
	#[cold]
	#[inline(never)]
	pub(crate) fn collect_tuple(&mut self, vec: Value) -> Result<Value> {
		let Value::Heap(h) = vec else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::List {
			tag: Type::Vec,
			values,
		} = self.payload(h)?
		else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let mut copy = Vec::try_with_capacity(values.len())?;
		for &value in values {
			copy.try_push(value)?;
		}
		self.list(Type::Tuple, &copy)
	}

	/// Appends a String or char element, as stock `collect::<String>`.
	#[cold]
	#[inline(never)]
	pub(crate) fn collect_append(&mut self, string: Value, element: Value) -> Result<()> {
		if !matches!(element, Value::Char(_)) && self.tag(element).ok() != Some(Type::String) {
			return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedType {
				expected: TypeName::String,
				found: self.terminal_type(element)?,
			}));
		}
		self.pipeline_append(string, element).map(|_| ())
	}
}

/// The front and length of a reversed source, read without advancing it.
enum Reversed {
	/// `values[index..]` of a Vec or Tuple.
	List {
		root: Value,
		index: usize,
		len: usize,
	},
	Option(Option<Value>),
	/// Integers `first..=first + last`; empty when `last` is `None`.
	Signed {
		first: i64,
		last: Option<u64>,
	},
	Unsigned {
		first: u64,
		last: Option<u64>,
	},
	/// Chars from `first` with `count` elements, skipping the surrogates.
	Char {
		first: char,
		count: u64,
	},
}

/// Chars in `a..b`, skipping the surrogate block as stock's char range does.
fn char_count(a: char, b: char) -> u64 {
	let (a, b) = (a as u32, b as u32);
	if a >= b {
		return 0;
	}
	let gap = b.min(0xe000).saturating_sub(a.max(0xd800));
	u64::from(b - a - gap)
}

impl Store {
	/// `filter_map`'s result test: an Option's success, or the stock
	/// `Option<Value>` conversion error for anything else.
	pub(crate) fn option_some(&self, value: Value) -> Result<bool> {
		if let Value::Heap(h) = value {
			if let Payload::Variant {
				tag: Type::Option,
				success,
				..
			} = self.payload(h)?
			{
				return Ok(*success);
			}
		}
		Err(err(ErrorKind::Type).with_detail(Detail::ExpectedType {
			expected: TypeName::Option,
			found: self.terminal_type(value)?,
		}))
	}

	/// `protocol_into_iter`: the iterator a `for` loop would take, or stock's
	/// missing-protocol error.
	pub(crate) fn protocol_iterator(&mut self, value: Value) -> Result<Value> {
		self.iterator(value).map_err(|error| {
			if matches!(error.detail, Detail::ReadExclusive) {
				return self.held_receiver(error);
			}
			let missing = error.kind == ErrorKind::Type && matches!(error.detail, Detail::None);
			if !missing && !self.moved_without_iterator(value) {
				return error;
			}
			let error = err(ErrorKind::Type);
			match self.terminal_type(value) {
				Ok(found) => error.with_detail(Detail::MissingIntoIter { found }),
				Err(error) => error,
			}
		})
	}

	/// A read of a receiver that is held for writing.
	#[cold]
	pub(crate) fn held_receiver(&self, error: Error) -> Error {
		if !matches!(error.detail, Detail::ReadExclusive) {
			return error;
		}
		error.with_detail(Detail::ExclusiveArgument {
			access: MovedAccess::Read,
			arg: 0,
		})
	}

	/// Whether `value` was moved and is of a type that nothing iterates over.
	/// Its missing iterator is the error then, not the move.
	#[cold]
	pub(crate) fn moved_without_iterator(&self, value: Value) -> bool {
		let Value::Heap(h) = value else {
			return false;
		};
		let Ok(entry) = self.entry(h) else {
			return false;
		};
		match entry.payload.as_ref() {
			Some(Payload::Moved(tag)) if entry.readers != sorting::EXCLUSIVE => !matches!(
				tag,
				Type::Vec
					| Type::Tuple
					| Type::HashMap
					| Type::HashSet
					| Type::VecDeque
					| Type::Object
					| Type::Option
					| Type::Range
					| Type::RangeFrom
					| Type::RangeInclusive
					| Type::Iterator
					| Type::Generator
			),
			_ => false,
		}
	}

	/// The source a direct `rev` reads from the back. A source stock gives no
	/// `rev` raises its missing-method error, at the `rev` call.
	fn reversed(&self, source: Value) -> Result<Reversed> {
		let missing = || -> Result<Error> {
			let target = self.terminal_type(source)?;
			let instance = target
				.builtin_hash()
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
			Ok(
				err(ErrorKind::Type).with_detail(Detail::MissingInstanceFunction {
					target,
					instance,
					hash: crate::Hash::associated_function(
						instance,
						crate::function::iter_terminal::Closure::Rev.hash(),
					),
				}),
			)
		};
		let Value::Heap(h) = source else {
			return Err(err(ErrorKind::InvalidCode));
		};
		Ok(match self.payload(h)? {
			Payload::VectorIterator(iter) => match self.payload(iter.handle)? {
				Payload::List { values, .. } => Reversed::List {
					root: Value::Heap(iter.handle),
					index: iter.index,
					len: values.len().saturating_sub(iter.index),
				},
				_ => return Err(missing()?),
			},
			Payload::OptionIterator { payload } => Reversed::Option(*payload),
			Payload::RangeIterator { next, end } => Reversed::Signed {
				first: *next,
				last: (next < end).then(|| end.abs_diff(*next) - 1),
			},
			Payload::ValueRangeIterator { next, end } => match (*next, *end) {
				(Value::I64(a), Value::I64(b)) => Reversed::Signed {
					first: a,
					last: (a < b).then(|| b.abs_diff(a) - 1),
				},
				(Value::U64(a), Value::U64(b)) => Reversed::Unsigned {
					first: a,
					last: (a < b).then(|| b - a - 1),
				},
				(Value::Char(a), Value::Char(b)) => Reversed::Char {
					first: a,
					count: char_count(a, b),
				},
				_ => return Err(err(ErrorKind::InvalidCode)),
			},
			Payload::OtherRangeIterator { state, .. } => {
				let cursor = match &state.kind {
					boxed_iterator::Kind::Collection(c) if c.name == TypeName::VecDequeIter => {
						return Ok(Reversed::List {
							root: Value::Heap(
								state.source.ok_or_else(|| err(ErrorKind::InvalidCode))?,
							),
							index: c.next,
							len: c.left,
						});
					}
					boxed_iterator::Kind::Collection(_) => return Err(missing()?),
					boxed_iterator::Kind::Range(cursor) => cursor,
					boxed_iterator::Kind::Call(_, boxed_iterator::Held::GeneratorIter) => {
						return Err(missing()?);
					}
					_ => return Err(err(ErrorKind::InvalidCode)),
				};
				let Some(end) = cursor.end else {
					return Err(missing()?);
				};
				match (cursor.next, end) {
					(Value::I64(a), Value::I64(b)) => Reversed::Signed {
						first: a,
						last: (!cursor.done && a <= b).then(|| b.abs_diff(a)),
					},
					(Value::U64(a), Value::U64(b)) => Reversed::Unsigned {
						first: a,
						last: (!cursor.done && a <= b).then(|| b - a),
					},
					(Value::Char(a), Value::Char(b)) => Reversed::Char {
						first: a,
						count: if cursor.done || a > b {
							0
						} else {
							char_count(a, b) + 1
						},
					},
					_ => return Err(err(ErrorKind::InvalidCode)),
				}
			}
			_ => return Err(err(ErrorKind::InvalidCode)),
		})
	}

	/// Whether a reversed source has no element left.
	pub(crate) fn rev_empty(&self, source: Value) -> Result<bool> {
		Ok(match self.reversed(source)? {
			Reversed::List { len, .. } => len == 0,
			Reversed::Option(payload) => payload.is_none(),
			Reversed::Signed { last, .. } | Reversed::Unsigned { last, .. } => last.is_none(),
			Reversed::Char { count, .. } => count == 0,
		})
	}

	/// The offset of a reversed source's last element; 0 when it is empty.
	pub(crate) fn rev_last(&self, source: Value) -> Result<u64> {
		let last = match self.reversed(source)? {
			Reversed::List { len, .. } => len.checked_sub(1).map(|n| n as u64),
			Reversed::Option(_) => Some(0),
			Reversed::Signed { last, .. } | Reversed::Unsigned { last, .. } => last,
			Reversed::Char { count, .. } => count.checked_sub(1),
		};
		Ok(last.unwrap_or(0))
	}

	/// The element at `offset` from a reversed source's front, retained.
	pub(crate) fn rev_at(&mut self, source: Value, offset: Value) -> Result<Value> {
		let Value::U64(offset) = offset else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let invalid = || err(ErrorKind::InvalidCode);
		match self.reversed(source)? {
			Reversed::List { root, index, len } => {
				let offset = usize::try_from(offset).map_err(|_| invalid())?;
				if offset >= len {
					return Err(invalid());
				}
				if let Value::Heap(h) = root {
					if let Payload::Collection(d) = self.payload(h)? {
						let v = d.element(index + offset).ok_or_else(invalid)?;
						self.retain(v)?;
						return Ok(v);
					}
				}
				self.get(root, index + offset)
			}
			Reversed::Option(payload) => {
				let value = payload.filter(|_| offset == 0).ok_or_else(invalid)?;
				self.retain(value)?;
				Ok(value)
			}
			Reversed::Signed { first, last } => {
				if last.is_none_or(|last| offset > last) {
					return Err(invalid());
				}
				Ok(Value::I64(first.wrapping_add(offset as i64)))
			}
			Reversed::Unsigned { first, last } => {
				if last.is_none_or(|last| offset > last) {
					return Err(invalid());
				}
				Ok(Value::U64(first + offset))
			}
			Reversed::Char { first, count } => {
				if offset >= count {
					return Err(invalid());
				}
				let mut code = first as u32 + u32::try_from(offset).map_err(|_| invalid())?;
				if (first as u32) < 0xd800 && code >= 0xd800 {
					code += 0x800;
				}
				Ok(Value::Char(char::from_u32(code).ok_or_else(invalid)?))
			}
		}
	}
}
