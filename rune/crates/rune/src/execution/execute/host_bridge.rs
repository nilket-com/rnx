//! Cold, closed-shape host bridge. No legacy VM/environment is installed.
use super::super::value::Type;
use super::*;
use crate as rune;
use crate::TypeHash;
mod shared_producer;

use crate::function::host::opaque::Descriptor;
use crate::function::host::{
	HostOutputKind, HostSignature, HostType, InputPolicy, OpaqueProducerLimit,
};
use crate::runtime::{self as stock, FromValue};

// A private type which cannot satisfy a typed host conversion. Its conversion
// error supplies the native expected type; the store supplies the actual type.
#[derive(crate::Any)]
#[rune(item = ::rnx::internal)]
struct RejectedArgument;

// Best-effort bounded diagnostic copy; failure never changes the primary.
fn owned_message(value: &dyn core::fmt::Display, limit: usize) -> Option<Box<str>> {
	struct Buffer {
		text: crate::alloc::String,
		limit: usize,
	}
	impl core::fmt::Write for Buffer {
		fn write_str(&mut self, text: &str) -> core::fmt::Result {
			let end = self
				.text
				.len()
				.checked_add(text.len())
				.ok_or(core::fmt::Error)?;
			if end > self.limit {
				return Err(core::fmt::Error);
			}
			self.text
				.try_reserve_exact(text.len())
				.map_err(|_| core::fmt::Error)?;
			self.text.try_push_str(text).map_err(|_| core::fmt::Error)
		}
	}
	std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
		let mut buffer = Buffer {
			text: crate::alloc::String::new(),
			limit,
		};
		core::fmt::write(&mut buffer, format_args!("{value}")).ok()?;
		buffer.text.try_into().ok()
	}))
	.ok()
	.flatten()
}

#[derive(Clone, Copy)]
enum Input {
	Plain,
	String,
	Wrong(Type),
	Function,
	TypeValue,
	Failed(Error),
}

fn input(store: &Store, value: Value, expected: HostType) -> Input {
	if expected == HostType::OpaqueShared {
		match value {
			Value::Function { .. } => return Input::Function,
			Value::Type(_) => return Input::TypeValue,
			Value::Heap(_) => {}
			_ => return Input::Plain,
		}
		return match store.host_tag(value) {
			Ok((Type::Host(_), true)) => Input::Plain,
			Ok((Type::Host(_), false)) => {
				Input::Failed(error(ErrorKind::AccessConflict).with_detail(Detail::Moved {
					access: super::super::error::MovedAccess::Read,
				}))
			}
			Ok((tag, _)) => Input::Wrong(tag),
			Err(failure) => Input::Failed(failure),
		};
	}
	// Builtin owned trees use this marker; native receivers were handled above.
	if expected == HostType::OwnedTreeInput
		&& (!matches!(value, Value::Heap(_))
			|| !matches!(store.host_tag(value), Ok((Type::String, _))))
	{
		return Input::Plain;
	}

	match value {
		Value::Heap(_) => match store.host_tag(value) {
			Ok((Type::String, true)) => Input::String,
			Ok((Type::String, false))
				if matches!(expected, HostType::String | HostType::OwnedTreeInput) =>
			{
				Input::Failed(error(ErrorKind::AccessConflict).with_detail(Detail::Moved {
					access: super::super::error::MovedAccess::Read,
				}))
			}
			Ok((tag, _)) => Input::Wrong(tag),
			Err(error) => Input::Failed(error),
		},
		Value::Function { .. } => Input::Function,
		Value::Type(_) => Input::TypeValue,
		_ => Input::Plain,
	}
}

fn snapshot(store: &Store, value: Value, expected: HostType) -> Result<stock::Value> {
	Ok(match value {
		Value::Unit => stock::Value::unit(),
		Value::Bool(v) => stock::Value::from(v),
		Value::I64(v) => stock::Value::from(v),
		Value::U64(v) => stock::Value::from(v),
		Value::F64(v) => stock::Value::from(v),
		Value::Char(v) => stock::Value::from(v),
		Value::Ordering(v) => stock::Value::from(v),
		Value::Heap(_) if matches!(store.host_tag(value)?, (Type::String, _)) => {
			stock::Value::try_from(crate::alloc::String::try_from(store.text(value)?)?)?
		}
		// A host object in a tree position is data for the adapter to
		// reject. Only a shared receiver can borrow its native handle.
		Value::Heap(_) if expected == HostType::OpaqueShared => store.host_snapshot(value)?,
		_ => store.owned_host_input(value)?,
	})
}

// Probe the prefix only on a cold non-representable-input path. No host body runs.
fn prefix_conversion_succeeds(value: &stock::Value, kind: HostType) -> bool {
	match kind {
		HostType::Unit => <()>::from_value(value.clone()).is_ok(),
		HostType::Bool => bool::from_value(value.clone()).is_ok(),
		HostType::I64 => i64::from_value(value.clone()).is_ok(),
		HostType::U64 => u64::from_value(value.clone()).is_ok(),
		HostType::F64 => f64::from_value(value.clone()).is_ok(),
		HostType::Char => char::from_value(value.clone()).is_ok(),
		HostType::String => value.borrow_string_ref().is_ok(),
		HostType::OwnedTreeInput => {
			// Downcasting an owned capsule would consume the prefix before the handler reads it.
			value.type_hash() == crate::function::host::owned_tree::Capsule::HASH
				|| crate::host::OwnedTreeInput::from_value(value.clone()).is_ok()
		}
		// Only the real wrapper can check the native receiver. Supply
		// the rejected argument too. Rust conversion visits them in order.
		HostType::OpaqueShared => true,
	}
}

// No aggregate payload is copied. Tuple needs one dummy element: an empty tuple
// is deliberately avoided: the witness must stay distinct from an inline Unit.
fn witness(tag: Type) -> Result<stock::Value> {
	Ok(match tag {
		Type::String => stock::Value::try_from(crate::alloc::String::new())?,
		Type::Vec => stock::Value::try_from(stock::Vec::new())?,
		Type::Object => stock::Value::try_from(stock::Object::new())?,
		Type::Tuple => {
			let mut values = crate::alloc::Vec::new();
			values.try_push(stock::Value::unit())?;
			stock::Value::tuple(values)?
		}
		Type::Option => stock::Value::new(Option::<stock::Value>::None)?,
		Type::Result => stock::Value::new(
			core::result::Result::<stock::Value, stock::Value>::Err(stock::Value::unit()),
		)?,
		// Canonical range witness; origin subtype diagnostic parity is Retained.
		Type::Range => stock::Value::new(stock::Range::new(
			stock::Value::from(0i64),
			stock::Value::from(0i64),
		))?,
		Type::Bytes
		| Type::Iterator
		| Type::VecIter
		| Type::ObjectIter
		| Type::ObjectKeys
		| Type::ObjectValues
		| Type::OptionIter
		| Type::RangeIter
		| Type::UnsignedRangeIter
		| Type::CharRangeIter
		| Type::RangeFromIter
		| Type::UnsignedRangeFromIter
		| Type::CharRangeFromIter
		| Type::RangeInclusiveIter
		| Type::UnsignedRangeInclusiveIter
		| Type::CharRangeInclusiveIter
		| Type::StringSplit
		| Type::CharSplit
		| Type::FunctionSplit
		| Type::Chars
		| Type::Skip
		| Type::Take
		| Type::Map
		| Type::Filter
		| Type::FilterMap
		| Type::FlatMap
		| Type::Enumerate
		| Type::Chain
		| Type::Rev
		| Type::Peekable
		| Type::Once
		| Type::Empty
		| Type::Array
		| Type::ArrayIter
		| Type::Snapshot
		| Type::HashMap
		| Type::HashSet
		| Type::VecDeque
		| Type::HashMapIter
		| Type::HashMapKeys
		| Type::HashMapValues
		| Type::HashSetIter
		| Type::Difference
		| Type::Intersection
		| Type::Union
		| Type::VecDequeIter
		| Type::GeneratorIter
		| Type::Generator
		| Type::GeneratorState
		| Type::ControlFlow
		| Type::Future
		| Type::Stream
		| Type::Function
		| Type::RangeInclusive
		| Type::RangeFull
		| Type::RangeTo
		| Type::RangeToInclusive
		| Type::RangeFrom
		| Type::Host(_) => stock::Value::new(RejectedArgument)?,
		Type::Struct(nominal) => {
			if let Some(rtti) = super::super::nominal::variant_rtti(nominal) {
				return Ok(stock::Value::empty_struct(rtti)?);
			}
			let mut name = [0u8; 256];
			let len = super::super::nominal::name_copy(nominal, &mut name)
				.ok_or_else(|| error(ErrorKind::InvalidCode))?;
			let name =
				core::str::from_utf8(&name[..len]).map_err(|_| error(ErrorKind::InvalidCode))?;
			let hash = super::super::nominal::hash_copy(nominal)
				.ok_or_else(|| error(ErrorKind::InvalidCode))?;
			let shape = super::super::nominal::shape_copy(nominal)
				.ok_or_else(|| error(ErrorKind::InvalidCode))?;
			// Preserve the existing named-struct diagnostic witness; newly admitted
			// tuple structs must carry their actual RTTI shape through conversion.
			let kind = match shape {
				super::super::nominal::Shape::Tuple(_) => stock::RttiKind::Tuple,
				super::super::nominal::Shape::Empty | super::super::nominal::Shape::Named => {
					stock::RttiKind::Empty
				}
			};
			stock::Value::empty_struct(crate::sync::Arc::try_new(stock::Rtti {
				variant_index: 0,
				kind,
				hash: crate::Hash::new(hash),
				variant_hash: crate::Hash::EMPTY,
				item: crate::ItemBuf::with_item(name.trim_start_matches("::").split("::"))?,
				fields: crate::runtime::new_field_map(),
			})?)?
		}
		_ => return Err(error(ErrorKind::InvalidCode)),
	})
}

fn clear(values: &mut [stock::Value]) {
	for value in values {
		*value = stock::Value::empty();
	}
}

fn leaf_type(
	executor: &mut Executor,
	value: &stock::Value,
	expected: HostType,
) -> Result<(usize, usize)> {
	use stock::Inline;
	let valid = matches!(
		(value.as_inline(), expected),
		(Some(Inline::Unit), HostType::Unit)
			| (Some(Inline::Bool(_)), HostType::Bool)
			| (Some(Inline::Signed(_)), HostType::I64)
			| (Some(Inline::Unsigned(_)), HostType::U64)
			| (Some(Inline::Float(_)), HostType::F64)
			| (Some(Inline::Char(_)), HostType::Char)
	);
	if valid {
		return Ok((0, 0));
	}
	if expected == HostType::String {
		let text = value
			.borrow_string_ref()
			.map_err(|e| executor.output_error(e))?;
		return Ok((text.len(), 1));
	}
	Err(error(ErrorKind::InvalidCode))
}
fn leaf(
	executor: &mut Executor,
	store: &mut Store,
	value: &stock::Value,
	expected: HostType,
) -> Result<Value> {
	use stock::Inline;
	let _ = leaf_type(executor, value, expected)?;
	Ok(match value.as_inline() {
		Some(Inline::Unit) => Value::Unit,
		Some(Inline::Bool(v)) => Value::Bool(*v),
		Some(Inline::Signed(v)) => Value::I64(*v),
		Some(Inline::Unsigned(v)) => Value::U64(*v),
		Some(Inline::Float(v)) => Value::F64(*v),
		Some(Inline::Char(v)) => Value::Char(*v),
		_ => store.string(
			&value
				.borrow_string_ref()
				.map_err(|e| executor.output_error(e))?,
		)?,
	})
}

impl Executor {
	// A raw handler returning the wrong declared envelope is a broken
	// registration. Retain the VM's reason as well as the internal class.
	#[cold]
	fn output_error(&mut self, cause: stock::RuntimeError) -> Error {
		let native = stock::VmError::from(cause);
		if matches!(
			native.error().kind(),
			stock::VmErrorKind::ExpectedType { .. }
		) {
			self.pending_host_message = owned_message(native.error(), self.format_limits.bytes);
			return Error::new(ErrorKind::InvalidCode, "host output");
		}
		self.host_error(native)
	}

	#[cold]
	pub(super) fn host_call_failure(
		&mut self,
		binding: &crate::host::HostBinding,
		mut failure: Error,
	) -> Error {
		if failure.kind == ErrorKind::InvalidCode && matches!(failure.detail, Detail::None) {
			failure.operation = "host_call";
			let name = self
				.active_host_runtime
				.as_ref()
				.and_then(|rt| rt.host_call_name(binding.hash, &binding.handler));
			let reason = self.pending_host_message.take();
			let describe = |id: &dyn core::fmt::Display| {
				let limit = self.format_limits.bytes;
				reason
					.as_deref()
					.and_then(|why| owned_message(&format_args!("{id}: {why}"), limit))
					.or_else(|| owned_message(id, limit))
			};
			self.pending_host_message = match name {
				Some(name) => describe(&name.trim_start_matches("::")),
				None => describe(&binding.hash),
			};
		}
		failure
	}

	#[cold]
	#[inline(never)]
	pub(super) fn host_error(&mut self, native: stock::VmError) -> Error {
		use super::super::error::HostCause;
		use stock::VmErrorKind as K;
		let class = match native.error_class() {
			super::super::error::ErrorProjection::Class(class) => {
				super::super::error::HostClass::Reviewed(class)
			}
			super::super::error::ErrorProjection::Unclassified(name) => {
				super::super::error::HostClass::Unclassified(name)
			}
			super::super::error::ErrorProjection::EngineOnly => {
				super::super::error::HostClass::Unclassified("legacy EngineOnly")
			}
		};
		let arg = native.chain().iter().find_map(|at| match at.kind() {
			K::BadArgument { arg } => u8::try_from(*arg).ok(),
			_ => None,
		});
		let (kind, detail) = match native.error().kind() {
			K::ValueToIntegerCoercionError { .. } => (
				ErrorKind::IntegerCoercion,
				Detail::HostMessage {
					cause: HostCause::IntegerCoercion,
					arg,
					class,
				},
			),
			K::Panic { .. } => (ErrorKind::Panic, Detail::PanicMessage),
			K::ExpectedNumber { actual } => (
				ErrorKind::Host,
				Detail::HostExpectedNumber {
					actual: actual.type_hash(),
					arg,
				},
			),
			K::ExpectedType { expected, actual } => (
				ErrorKind::Host,
				Detail::HostExpectedType {
					expected: expected.type_hash(),
					actual: actual.type_hash(),
					arg,
				},
			),
			K::AccessError { .. } => (
				ErrorKind::Host,
				Detail::HostMessage {
					cause: HostCause::Access,
					arg,
					class,
				},
			),
			K::MissingInterfaceEnvironment => (
				ErrorKind::Host,
				Detail::HostMessage {
					cause: HostCause::MissingEnvironment,
					arg,
					class,
				},
			),
			_ => (
				ErrorKind::Host,
				Detail::HostMessage {
					cause: HostCause::Other,
					arg,
					class,
				},
			),
		};
		// Diagnostic allocation/Display failure never replaces the primary or retries.
		self.pending_host_message = match native.error().kind() {
			K::Panic { reason } => owned_message(reason, self.format_limits.bytes),
			// Access diagnostics use the argument position from the error chain.
			K::AccessError { .. } => owned_message(&native, self.format_limits.bytes),
			_ => owned_message(native.error(), self.format_limits.bytes),
		};
		error(kind).with_detail(detail)
	}

	// Preserve conversion order and the handler's expected type. Only the error
	// for the private argument witness can acquire the stored value's identity.
	#[cold]
	fn host_argument_error(
		&mut self,
		native: stock::VmError,
		store: &Store,
		arguments: &[Value],
	) -> Error {
		use stock::VmErrorKind as K;
		let actual = match native.error().kind() {
			K::ExpectedType { actual, .. } | K::ExpectedNumber { actual } => actual,
			_ => return self.host_error(native),
		};
		if actual.type_hash() != RejectedArgument::HASH {
			return self.host_error(native);
		}
		let Some(arg) = native.chain().iter().find_map(|cause| match cause.kind() {
			K::BadArgument { arg } => Some(*arg),
			_ => None,
		}) else {
			return error(ErrorKind::InvalidCode);
		};
		let Some(value) = arguments.get(arg) else {
			return error(ErrorKind::InvalidCode);
		};
		let actual = match store.host_diagnostic_type(*value) {
			Ok(actual) => actual,
			Err(error) => return error,
		};
		let kind = match native.into_kind() {
			K::ExpectedType { expected, .. } => K::ExpectedType { expected, actual },
			_ => K::ExpectedNumber { actual },
		};
		self.host_error(stock::VmError::new(kind).with_error(K::BadArgument { arg }))
	}

	#[cold]
	#[inline(never)]
	fn host_output(
		&mut self,
		store: &mut Store,
		value: &stock::Value,
		shape: HostOutputKind,
	) -> Result<Value> {
		self.import_output(store, value, shape, false)
	}
	#[cold]
	#[inline(never)]
	fn import_output(
		&mut self,
		store: &mut Store,
		value: &stock::Value,
		shape: HostOutputKind,
		grant: bool,
	) -> Result<Value> {
		match shape {
			HostOutputKind::Direct => Err(error(ErrorKind::InvalidCode)),
			HostOutputKind::OwnedTree => {
				use crate::function::host::owned_output::contract;
				let envelope = value
					.borrow_ref::<crate::function::host::OwnedTreeOutput>()
					.map_err(|_| {
						contract(super::super::error::HostDynamicReason::OutputEnvelope)
					})?;
				let materialized = envelope.materialize(store);
				self.pending_host_cleanup = materialized.cleanup;
				materialized.result
			}
			HostOutputKind::OpaqueOwned => {
				let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
					let descriptor = self
						.active_host_runtime
						.as_ref()
						.and_then(|runtime| runtime.opaque_descriptor(value.type_hash()))
						.ok_or_else(|| error(ErrorKind::InvalidCode))?;
					store.host_value(value, descriptor)
				}))
				.unwrap_or_else(|_| Err(error(ErrorKind::Host).with_detail(Detail::HostPanicked)));
				if result.is_err() {
					// The original output remains in host_call's scratch. Invalidate
					// its native contents now, before that unchanged frame drops it.
					self.pending_host_cleanup =
						super::super::heap::host_value::dispose(value).err();
				}
				result
			}
			HostOutputKind::Dynamic => dynamic::convert(self, store, value, grant),
			HostOutputKind::ResultDynamicString => {
				// A malformed raw adapter is corruption. A value outside its declared
				// dynamic domain is a host contract violation, never a fallback signal.
				let outer = value
					.borrow_ref::<core::result::Result<stock::Value, stock::Value>>()
					.map_err(|e| self.output_error(e))?;
				if let Err(err) = &*outer {
					leaf_type(self, err, HostType::String)?;
				}
				drop(outer);
				dynamic::convert(self, store, value, grant)
			}
			HostOutputKind::Scalar(kind) => {
				let (bytes, entries) = leaf_type(self, value, kind)?;
				store.host_room(bytes, entries)?;
				#[cfg(test)]
				fault_tests::observe("leaf-start");
				leaf(self, store, value, kind)
			}
			HostOutputKind::Option(kind) => {
				let option = value
					.borrow_ref::<Option<stock::Value>>()
					.map_err(|e| self.output_error(e))?;
				self.host_variant(
					store,
					Type::Option,
					option.is_some(),
					(*option).as_ref().map(|value| (value, kind)),
				)
			}
			HostOutputKind::Result(ok, err) => {
				let result = value
					.borrow_ref::<core::result::Result<stock::Value, stock::Value>>()
					.map_err(|e| self.output_error(e))?;
				match &*result {
					Ok(value) => self.host_variant(store, Type::Result, true, Some((value, ok))),
					Err(value) => self.host_variant(store, Type::Result, false, Some((value, err))),
				}
			}
			HostOutputKind::ScalarResultNative(kind) => {
				let result = value
					.borrow_ref::<core::result::Result<stock::Value, stock::Value>>()
					.map_err(|e| self.output_error(e))?;
				match &*result {
					Ok(value) => self.host_variant(store, Type::Result, true, Some((value, kind))),
					Err(native) => self.host_native_variant(store, false, native),
				}
			}
			HostOutputKind::OpaqueResultString => self.host_opaque_result(store, value),
		}
	}

	#[cold]
	#[inline(never)]
	fn host_opaque_result(&mut self, store: &mut Store, value: &stock::Value) -> Result<Value> {
		use stock::TypeHash;

		if value.type_hash() == OpaqueProducerLimit::HASH {
			let _limit = value
				.borrow_ref::<OpaqueProducerLimit>()
				.map_err(|e| self.output_error(e))?;
			return Err(error(ErrorKind::StoreCapacity));
		}
		let result = value
			.borrow_ref::<core::result::Result<stock::Value, stock::Value>>()
			.map_err(|e| self.output_error(e))?;
		let native = match &*result {
			Ok(native) => native,
			Err(text) => {
				return self.host_variant(
					store,
					Type::Result,
					false,
					Some((text, HostType::String)),
				)
			}
		};

		self.host_native_variant(store, true, native)
	}

	/// Project an owned return using the wrapper's static Rust layout. Each
	/// imported child owns one temporary Store reference until the parent
	/// has acquired its own edges. Clean up partial imports on every exit.
	#[cold]
	fn typed_import(
		&mut self,
		store: &mut Store,
		value: &stock::Value,
		shape: stock::conversion::Conversion,
		inputs: &crate::execution::heap::host_graph::Completed,
		scratch: usize,
	) -> Result<Value> {
		use stock::conversion::Conversion as C;
		let invalid = || error(ErrorKind::InvalidCode);
		let full = || error(ErrorKind::StoreCapacity);
		if !shape.contains_native() {
			return dynamic::convert(self, store, value, false);
		}
		match shape {
			C::Any(..) => {
				let obj = value.as_any().ok_or_else(invalid)?;
				if obj.owned_ref_count() != Some(1) {
					// Never infer identity from nominal or backing-buffer equality.
					for arg in inputs.inputs() {
						if let Ok(original) = store.host_snapshot(arg) {
							if original.as_any().is_some_and(|o| obj.same_allocation(o)) {
								let runtime =
									self.active_host_runtime.as_ref().ok_or_else(invalid)?;
								let native = runtime.opaque.native(shape).ok_or_else(invalid)?;
								if value.type_hash() != native.hash {
									return Err(invalid());
								}
								store.retain(arg)?;
								return Ok(arg);
							}
						}
					}
					return Err(invalid());
				}
				if shape.is_bytes() {
					let bytes = value
						.borrow_ref::<stock::Bytes>()
						.map_err(|e| self.host_error(e.into()))?;
					return store.import_host_bytes(bytes.as_slice());
				}
				self.typed_leaf(store, value, shape)
			}
			C::Result(ok, err) => {
				let pair = value
					.borrow_ref::<core::result::Result<stock::Value, stock::Value>>()
					.map_err(|e| self.host_error(e.into()))?;
				let (child, ty) = match &*pair {
					Ok(v) => (v, *ok),
					Err(v) => (v, *err),
				};
				let child = self.typed_import(store, child, ty, inputs, scratch)?;
				self.wrap_native_child(store, Type::Result, pair.is_ok(), child)
			}
			C::Option(inner) => {
				let item = value
					.borrow_ref::<Option<stock::Value>>()
					.map_err(|e| self.host_error(e.into()))?;
				let Some(v) = &*item else {
					return store.variant(Type::Option, false, None);
				};
				let child = self.typed_import(store, v, *inner, inputs, scratch)?;
				self.wrap_native_child(store, Type::Option, true, child)
			}
			C::Vector(_) | C::Tuple(_) => {
				let (list, tuple);
				let (tag, values): (Type, &[stock::Value]) = match shape {
					C::Vector(_) => {
						list = value
							.borrow_ref::<stock::Vec>()
							.map_err(|e| self.host_error(e.into()))?;
						(Type::Vec, &list)
					}
					C::Tuple(fields) => {
						tuple = value
							.borrow_ref::<stock::OwnedTuple>()
							.map_err(|e| self.host_error(e.into()))?;
						if fields.len() != tuple.len() {
							return Err(invalid());
						}
						(Type::Tuple, &tuple)
					}
					_ => return Err(invalid()),
				};
				let scratch = values
					.len()
					.checked_mul(core::mem::size_of::<Value>())
					.and_then(|n| scratch.checked_add(n))
					.ok_or_else(full)?;
				if scratch > store.host_remaining_bytes()? {
					return Err(full());
				}
				let mut children = crate::alloc::Vec::try_with_capacity(values.len())?;
				let result = (|| {
					for (index, v) in values.iter().enumerate() {
						let ty = match shape {
							C::Vector(elem) => *elem,
							C::Tuple(fields) => fields[index],
							_ => return Err(invalid()),
						};
						let child = self.typed_import(store, v, ty, inputs, scratch)?;
						children.try_push(child)?;
						if scratch > store.host_remaining_bytes()? {
							return Err(full());
						}
					}
					store.list(tag, &children)
				})();
				let mut failure = None;
				for child in children {
					if let Err(e) = store.release(child) {
						failure.get_or_insert(e);
					}
				}
				match (result, failure) {
					(Ok(parent), Some(e)) => {
						self.pending_host_cleanup = store.release(parent).err();
						Err(e)
					}
					(Err(primary), Some(e)) => {
						self.pending_host_cleanup = Some(e);
						Err(primary)
					}
					(result, None) => result,
				}
			}
			_ => Err(invalid()),
		}
	}

	// The sealed plan checks both result witnesses in Context. Looking up
	// a different constructor in the effective runtime here would require
	// executing unrelated constructors just to enable a return type.
	#[cold]
	fn typed_leaf(
		&mut self,
		store: &mut Store,
		value: &stock::Value,
		expected: crate::runtime::conversion::Conversion,
	) -> Result<Value> {
		let runtime = self
			.active_host_runtime
			.as_ref()
			.ok_or_else(|| error(ErrorKind::InvalidCode))?;
		let ty = runtime
			.opaque
			.native(expected)
			.ok_or_else(|| error(ErrorKind::InvalidCode))?;
		let descriptor = runtime
			.opaque
			.types
			.get(&ty.hash)
			.ok_or_else(|| error(ErrorKind::InvalidCode))?
			.descriptor
			.clone();
		let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			store.host_value(value, descriptor)
		}))
		.unwrap_or_else(|_| Err(error(ErrorKind::Host).with_detail(Detail::HostPanicked)));
		if result.is_err() && value.as_any().and_then(|v| v.owned_ref_count()) == Some(1) {
			self.pending_host_cleanup = super::super::heap::host_value::dispose(value).err();
		}
		result
	}

	#[cold]
	fn host_native_variant(
		&mut self,
		store: &mut Store,
		success: bool,
		native: &stock::Value,
	) -> Result<Value> {
		let child = self.host_output(store, native, HostOutputKind::OpaqueOwned)?;
		self.wrap_native_child(store, Type::Result, success, child)
	}

	fn wrap_native_child(
		&mut self,
		store: &mut Store,
		tag: Type,
		success: bool,
		child: Value,
	) -> Result<Value> {
		let parent = store.variant(tag, success, Some(child));
		let cleanup = store.release(child);
		match (parent, cleanup) {
			(Ok(parent), Ok(())) => Ok(parent),
			(Ok(parent), Err(cleanup)) => {
				self.pending_host_cleanup = store.release(parent).err();
				Err(cleanup)
			}
			(Err(primary), cleanup) => {
				self.pending_host_cleanup = cleanup.err();
				Err(primary)
			}
		}
	}

	fn host_variant(
		&mut self,
		store: &mut Store,
		tag: Type,
		success: bool,
		payload: Option<(&stock::Value, HostType)>,
	) -> Result<Value> {
		let (bytes, entries) = payload
			.map(|(value, kind)| leaf_type(self, value, kind))
			.transpose()?
			.unwrap_or((0, 0));
		store.host_room(
			bytes
				.checked_add(core::mem::size_of::<Value>())
				.ok_or_else(|| error(ErrorKind::Overflow))?,
			entries + 1,
		)?;
		#[cfg(test)]
		fault_tests::observe("leaf-start");
		let child = payload
			.map(|(value, kind)| leaf(self, store, value, kind))
			.transpose()?;
		#[cfg(test)]
		fault_tests::observe("parent-start");
		let result = store.variant(tag, success, child);
		if let Some(child) = child {
			if let Err(cleanup) = store.release(child) {
				#[cfg(test)]
				fault_tests::observe("cleanup-error");
				if let Ok(parent) = result {
					self.pending_host_cleanup = store.release(parent).err();
					return Err(cleanup);
				}
				self.pending_host_cleanup = Some(cleanup);
			}
		}
		result
	}

	fn host_panicked(&mut self, payload: &(dyn core::any::Any + Send)) -> Error {
		let text = payload.downcast_ref::<&str>().copied().or_else(|| {
			payload
				.downcast_ref::<std::string::String>()
				.map(|s| s.as_str())
		});
		self.pending_host_message =
			text.and_then(|text| owned_message(&text, self.format_limits.bytes));
		error(ErrorKind::Host).with_detail(Detail::HostPanicked)
	}

	/// Drives what a host function has started, and gives its result. The work
	/// ends with this call, also when the wait is interrupted.
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn host_wait(
		&mut self,
		code: &Code,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let Some(&[started, host]) = function.args.get(start as usize..end as usize) else {
			return Err(invalid());
		};
		let slot = |slot: u32| -> Result<usize> {
			if slot >= function.slots {
				return Err(invalid());
			}
			base.checked_add(slot as usize).ok_or_else(invalid)
		};
		let destination = slot(out)?;
		let get = |at: u32| self.slots.get(slot(at)?).copied().ok_or_else(invalid);
		let (started, Value::U64(host)) = (get(started)?, get(host)?) else {
			return Err(invalid());
		};
		let host = u32::try_from(host).map_err(|_| invalid())?;
		let binding = code.host(host).ok_or_else(invalid)?;
		let wait = binding.wait.ok_or_else(invalid)?;
		if let Some(at) = self.waiting_place() {
			let future = store.host_snapshot(started)?;
			let polled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
				self.poll_host(&future, wait, at)
			}));
			drop(future);
			return match polled {
				Err(payload) => Err(self.host_panicked(&*payload)),
				Ok(Err(native)) => Err(self.host_error(native)),
				Ok(Ok(Some(output))) => self.host_waited(store, binding, output, destination),
				Ok(Ok(None)) => Err(invalid().with_detail(Detail::Suspended)),
			};
		}
		let mut future = store
			.host_snapshot(started)?
			.into_future()
			.map_err(|native| self.host_error(native.into()))?;
		let mut result = None;
		let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			wait(core::pin::pin!(async {
				result = Some((&mut future).await);
			}))
		}));
		drop(future);
		let output = match (waited, result) {
			(Err(payload), _) => return Err(self.host_panicked(&*payload)),
			(Ok(Err(native)), _) | (Ok(Ok(())), Some(Err(native))) => {
				return Err(self.host_error(native));
			}
			(Ok(Ok(())), Some(Ok(output))) => output,
			(Ok(Ok(())), None) => return Err(invalid()),
		};
		self.host_waited(store, binding, output, destination)
	}

	/// Keeps the result of a host function that has waited.
	fn host_waited(
		&mut self,
		store: &mut Store,
		binding: &crate::function::host::HostBinding,
		output: stock::Value,
		destination: usize,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let result = if binding.policy.producer() {
			let certificate = binding.certificate.ok_or_else(invalid)?;
			dynamic::producer(self, store, &output, certificate)
		} else {
			self.import_output(store, &output, binding.signature.output, false)
		};
		drop(output);
		self.put(store, destination, result?)
	}

	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn host_call(
		&mut self,
		code: &Code,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		start: u32,
		count: u32,
		fuel: &mut usize,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let binding = code.host(id).ok_or_else(invalid)?;
		let signature: HostSignature = binding.signature;
		if !signature.valid()
			|| count != u32::from(signature.arity)
			|| count > 7
			|| out >= function.slots
		{
			return Err(invalid());
		}
		let actual = self
			.active_host_runtime
			.as_deref()
			.and_then(|runtime| runtime.function(&binding.hash))
			.ok_or_else(invalid)?;
		if !binding.handler.same_allocation(actual) {
			return Err(invalid());
		}
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let arguments = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let destination = base.checked_add(out as usize).ok_or_else(invalid)?;
		if self.slots.get(destination).is_none() {
			return Err(invalid());
		}
		let mut values = [Value::Unit; 7];
		for (i, slot) in arguments.iter().copied().enumerate() {
			if slot >= function.slots {
				return Err(invalid());
			}
			values[i] = *self
				.slots
				.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
		}
		if binding.policy == InputPolicy::TypedFile {
			use crate::execution::heap::host_graph::{CallGraph, Grants};
			use crate::runtime::conversion::{Conversion as C, Parameter as P};
			let runtime = self.active_host_runtime.as_ref().ok_or_else(invalid)?;
			let plan = runtime
				.opaque
				.typed_call(&binding.handler)
				.ok_or_else(invalid)?;
			let args = &values[..count as usize];
			// Like op_index_get, coerce inline indices to usize before
			// consulting the provider. Heap keys reach the wrapper intact.
			if let [_, key] = args {
				if !matches!(key, Value::Heap(_) | Value::Function { .. })
					&& runtime
						.opaque
						.methods
						.get(&binding.hash)
						.is_some_and(|owner| {
							binding.hash
								== crate::Hash::associated_function(
									owner.hash,
									&stock::Protocol::INDEX_GET,
								)
						}) {
					store.get_index(*key)?;
				}
			}
			let mut descriptors = crate::alloc::Vec::new();
			let dynamic = plan
				.arguments
				.iter()
				.any(|arg| matches!(arg, P::FromValue(c) if c.dynamic_input()));
			let inspect = dynamic
				|| plan
					.arguments
					.iter()
					.any(|arg| matches!(arg, P::Exclusive(_)));
			for p in plan.arguments {
				let hash = match *p {
					P::Shared(C::Any(h, _))
					| P::FromValue(C::Any(h, _))
					| P::Exclusive(C::Any(h, _)) => h,
					_ => continue,
				};
				descriptors.try_push(
					runtime
						.opaque
						.types
						.get(&hash)
						.ok_or_else(invalid)?
						.descriptor
						.clone(),
				)?;
			}
			let mut graph = CallGraph::prepare_typed(
				store,
				args,
				plan.arguments,
				Grants {
					registry: dynamic.then_some(runtime.as_ref()),
					// Trusted dynamic inputs may read byte buffers. Like strings,
					// the graph owns one bounded copy for every distinct identity.
					bytes: plan.arguments.contains(&P::FromValue(C::Value)),
					native: &descriptors,
				},
				store.host_remaining_bytes()?,
				fuel,
			)?;
			let outcome = graph.invoke(&binding.handler)?;
			let (mut inputs, failure) = graph.complete();
			let reconciled = inputs.reconcile(store, inspect);
			let projected = (|| {
				if let Some(e) = failure {
					return Err(e);
				}
				reconciled?;
				let output = match outcome {
					Ok(Ok(v)) => v,
					Ok(Err(e)) => return Err(self.host_argument_error(e, store, args)),
					Err(payload) => return Err(self.host_panicked(&*payload)),
				};
				let shape = *plan.output.success().ok_or_else(invalid)?;
				self.typed_import(store, &output, shape, &inputs, 0)
			})();
			let value = match (projected, inputs.release(store)) {
				(Ok(value), Ok(())) => value,
				(Ok(value), Err(e)) => {
					self.pending_host_cleanup = store.release(value).err();
					return Err(e);
				}
				(Err(e), cleanup) => {
					if let Err(secondary) = cleanup {
						self.pending_host_cleanup.get_or_insert(secondary);
					}
					return Err(e);
				}
			};
			return self.put(store, destination, value);
		}
		if signature.output == HostOutputKind::Direct {
			use crate::execution::heap::host_graph::{CallGraph, Grants};
			let runtime = self.active_host_runtime.as_ref().ok_or_else(invalid)?;
			let native = runtime
				.opaque
				.factories
				.get(&binding.hash)
				.or_else(|| runtime.opaque.methods.get(&binding.hash));
			let descriptor = match native {
				Some(ty) => Some(
					&runtime
						.opaque
						.types
						.get(&ty.hash)
						.ok_or_else(invalid)?
						.descriptor,
				),
				None if count == 0 && binding.handler.static_predicate() => None,
				None => return Err(invalid()),
			};
			use crate::runtime::conversion::{Conversion, Return};
			let plan = binding.handler.conversion().ok_or_else(invalid)?;
			let boolean =
				plan.output == Return::Value(Conversion::Scalar(core::any::TypeId::of::<bool>()));
			let unit = plan.output == Return::Value(Conversion::Unit);
			let integer =
				plan.output == Return::Value(Conversion::Scalar(core::any::TypeId::of::<i64>()));
			let reserve = if boolean || unit || integer {
				0
			} else {
				descriptor
					.ok_or_else(invalid)?
					.inline
					.ok_or_else(invalid)?
					.checked_add(store.producer_wrapper_bytes())
					.ok_or_else(invalid)?
			};
			let credit = store
				.host_remaining_bytes()?
				.checked_sub(reserve)
				.ok_or_else(|| error(ErrorKind::StoreCapacity))?;
			let mut graph = CallGraph::prepare_typed(
				store,
				&values[..count as usize],
				plan.arguments,
				Grants {
					registry: None,
					bytes: false,
					native: if runtime.opaque.methods.contains_key(&binding.hash) {
						core::slice::from_ref(descriptor.ok_or_else(invalid)?)
					} else {
						&[]
					},
				},
				credit,
				fuel,
			)?;
			let result = graph.invoke(&binding.handler)?;
			drop(graph);
			let output = match result {
				Ok(Ok(output)) => output,
				Ok(Err(e)) => {
					return Err(self.host_argument_error(e, store, &values[..count as usize]))
				}
				Err(payload) => return Err(self.host_panicked(&*payload)),
			};
			let value = if unit {
				crate::from_value::<()>(output).map_err(|e| self.host_error(e.into()))?;
				Value::Unit
			} else if boolean {
				Value::Bool(
					crate::from_value::<bool>(output).map_err(|e| self.host_error(e.into()))?,
				)
			} else if integer {
				Value::I64(crate::from_value::<i64>(output).map_err(|e| self.host_error(e.into()))?)
			} else {
				store.host_value(&output, descriptor.ok_or_else(invalid)?.clone())?
			};
			return self.put(store, destination, value);
		}
		let policy = binding.policy;
		if let InputPolicy::FileShape = policy {
			use crate::execution::heap::host_graph::CallGraph;
			if count != 2
				|| signature.arguments[..2] != [HostType::OwnedTreeInput, HostType::String]
				|| signature.output != HostOutputKind::OpaqueResultString
			{
				return Err(invalid());
			}
			// Value accepts a moved shape. The borrowed text conversion
			// precedes all adapter validation, including rank diagnostics.
			let failure = match input(store, values[1], HostType::String) {
				Input::String => None,
				Input::Failed(e) if matches!(e.detail, Detail::Moved { .. }) => {
					Some(stock::VmErrorKind::AccessError {
						error: stock::AccessError::moved_read(),
					})
				}
				Input::Failed(e) => return Err(e),
				_ => Some(stock::VmErrorKind::ExpectedType {
					expected: stock::TypeInfo::any::<crate::alloc::String>(),
					actual: store.host_diagnostic_type(values[1])?,
				}),
			};
			if let Some(kind) = failure {
				return Err(self.host_error(
					stock::VmError::new(kind)
						.with_error(stock::VmErrorKind::BadArgument { arg: 1 }),
				));
			}
			let mut graph = CallGraph::shape(store, values[0], values[1])?;
			let called = graph.invoke(&binding.handler)?;
			drop(graph);
			let output = match called {
				Ok(Ok(value)) => value,
				Ok(Err(native)) => return Err(self.host_error(native)),
				Err(payload) => return Err(self.host_panicked(&*payload)),
			};
			let result = self.host_opaque_result(store, &output)?;
			return self.put(store, destination, result);
		}
		if policy == InputPolicy::ObjectFirst {
			let first = values[0];
			match first {
				Value::Heap(_) if store.host_tag(first)?.0 == Type::Object => {
					if !store.host_tag(first)?.1 {
						return Err(self.host_error(
							stock::VmError::new(stock::VmErrorKind::AccessError {
								error: stock::AccessError::moved_read(),
							})
							.with_error(stock::VmErrorKind::BadArgument { arg: 0 }),
						));
					}
				}
				_ => {
					let actual = store.host_diagnostic_type(first)?;
					return Err(self.host_error(
						stock::VmError::new(stock::VmErrorKind::ExpectedType {
							expected: stock::TypeInfo::any::<stock::Object>(),
							actual,
						})
						.with_error(stock::VmErrorKind::BadArgument { arg: 0 }),
					));
				}
			}
		}
		let mut delivered = policy.tree().then_some(false);
		let mut stop = None;
		let mut bytes = 0usize;
		for i in 0..count as usize {
			match input(store, values[i], signature.arguments[i]) {
				Input::Plain => (),
				Input::String => {
					if !values[..i].contains(&values[i]) {
						bytes = bytes
							.checked_add(store.text(values[i])?.len())
							.ok_or_else(|| error(ErrorKind::Overflow))?;
					}
				}
				Input::Failed(failure)
					if policy.tree()
						&& signature.arguments[i] == HostType::OwnedTreeInput
						&& matches!(failure.detail, Detail::Moved { .. }) => {}
				other => {
					stop = Some((i, other));
					break;
				}
			}
		}
		store.host_scratch_room(bytes)?;
		let mut scratch: [stock::Value; 5] = core::array::from_fn(|_| stock::Value::empty());
		let prefix = stop.map(|(i, _)| i).unwrap_or(count as usize);
		for i in 0..prefix {
			if matches!(
				input(store, values[i], signature.arguments[i]),
				Input::String
			) {
				if let Some(alias) = values[..i].iter().position(|value| *value == values[i]) {
					scratch[i] = scratch[alias].clone();
					continue;
				}
			}
			// Only a packet failure can preempt an earlier adapter error.
			// Successful packets belong to the call even when the adapter fails.
			if policy.tree()
				&& signature.arguments[i] == HostType::OwnedTreeInput
				&& matches!(values[i], Value::Heap(_))
				&& !matches!(store.host_tag(values[i])?, (Type::String, true))
			{
				scratch[i] = match store.host_packet(values[i], &mut delivered) {
					Ok(packet) => packet,
					Err(_)
						if (0..i).any(|j| {
							signature.arguments[j] != HostType::OwnedTreeInput
								&& !prefix_conversion_succeeds(&scratch[j], signature.arguments[j])
						}) =>
					{
						stock::Value::unit()
					}
					Err(failure) => return Err(failure),
				};
			} else {
				scratch[i] = snapshot(store, values[i], signature.arguments[i])?;
			}
		}
		if let Some((at, state)) = stop {
			for slot in &mut scratch[at..count as usize] {
				*slot = stock::Value::unit();
			}
			let earlier =
				(0..at).any(|i| !prefix_conversion_succeeds(&scratch[i], signature.arguments[i]));
			if !earlier {
				scratch[at] = match state {
					_ if matches!(policy, InputPolicy::BytesLast | InputPolicy::WebLast)
						&& at + 1 == count as usize =>
					{
						match state {
							Input::Wrong(Type::Bytes) if store.host_tag(values[at])?.1 => {
								let data = store.local_bytes(values[at])?;
								store.host_scratch_room(
									bytes
										.checked_add(data.len())
										.ok_or_else(|| error(ErrorKind::Overflow))?,
								)?;
								let owned =
									stock::Value::new(stock::Bytes::from_slice(data.as_slice())?)?;
								delivered = Some(true);
								owned
							}
							Input::Failed(failure)
								if !matches!(failure.detail, Detail::Moved { .. }) =>
							{
								return Err(failure)
							}
							_ => stock::Value::unit(),
						}
					}

					Input::Wrong(_) | Input::Function | Input::TypeValue
						if policy == InputPolicy::TextLast && at + 1 == count as usize =>
					{
						// This adapter only distinguishes text from non-text.
						stock::Value::unit()
					}
					Input::Wrong(tag) => witness(tag)?,
					Input::Function => stock::Value::try_from(stock::Function::new(|| ())?)?,
					Input::TypeValue => stock::Value::from(stock::Type::new(crate::Hash::EMPTY)),
					Input::Failed(failure)
						if failure.kind == ErrorKind::AccessConflict
							&& matches!(
								failure.detail,
								Detail::Moved {
									access: super::super::error::MovedAccess::Read
								}
							) =>
					{
						let native = stock::VmError::new(stock::VmErrorKind::AccessError {
							error: stock::AccessError::moved_read(),
						})
						.with_error(stock::VmErrorKind::BadArgument { arg: at });
						clear(&mut scratch);
						return Err(self.host_error(native));
					}
					Input::Failed(failure) => {
						clear(&mut scratch);
						return Err(failure);
					}
					_ => return Err(invalid()),
				};
			}
		}
		// Value slots own the complete bounded scratch even if a handler only partly drains it.
		#[cfg(test)]
		fault_tests::observe("adapter-start");
		let called = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			binding.handler.call(
				&mut scratch,
				stock::Address::new(0),
				count as usize,
				stock::Output::keep(count as usize),
			)
		}));
		match called {
			Err(payload) => {
				clear(&mut scratch);
				return Err(self.host_panicked(&*payload));
			}
			Ok(Err(native)) => {
				clear(&mut scratch);
				return Err(self.host_argument_error(native, store, &values[..count as usize]));
			}
			Ok(Ok(())) => (),
		}
		let output = core::mem::replace(&mut scratch[count as usize], stock::Value::empty());
		clear(&mut scratch[..count as usize]);
		#[cfg(test)]
		fault_tests::observe("output-start");
		if binding.wait.is_some() {
			let started = store.host_value(&output, started_descriptor()?);
			drop(output);
			return self.put(store, destination, started?);
		}
		let result = if policy.producer() {
			dynamic::producer(
				self,
				store,
				&output,
				binding.certificate.ok_or_else(invalid)?,
			)
		} else {
			self.import_output(
				store,
				&output,
				signature.output,
				policy.web() && delivered == Some(true),
			)
		};
		drop(output);
		let value = result?;
		#[cfg(test)]
		fault_tests::observe("put");
		self.put(store, destination, value)
	}
}

/// How the store holds the work of a host function. No script value is one.
fn started_descriptor() -> Result<crate::sync::Arc<Descriptor>> {
	Descriptor::new::<stock::Future>(|_| size_of::<stock::Future>(), None).map_err(Into::into)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::execution::{error::HostCause, frontend, heap::Limits};
	use crate::{Context, Diagnostics, Hash, Module, Source, Sources};

	#[derive(crate::Any)]
	struct ResultNative(std::sync::Arc<std::sync::atomic::AtomicUsize>, bool);

	impl Drop for ResultNative {
		fn drop(&mut self) {
			self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
			assert!(!self.1, "native destructor witness");
		}
	}

	#[test]
	fn native_error_result_rolls_back_a_failed_parent_allocation() {
		use super::minimal_tests::{executor, installed};
		use std::sync::{
			atomic::{AtomicUsize, Ordering},
			Arc,
		};

		let drops = Arc::new(AtomicUsize::new(0));
		let mut module = Module::with_item(["tiny"]).unwrap();
		module
			.opaque_type::<ResultNative>(|_| 64, |_, _| Ok(()))
			.unwrap();
		let context = installed(module);
		let mut executor = executor(&context);
		executor.active_host_runtime = Some(context.execution_runtime().unwrap().inner);
		let mut store = Store::new(Limits {
			entries: 1,
			..Limits::default()
		})
		.unwrap();
		let native = stock::Value::new(ResultNative(drops.clone(), false)).unwrap();
		let wrapped = stock::Value::try_from(Err::<stock::Value, _>(native)).unwrap();
		let failure = executor
			.host_output(
				&mut store,
				&wrapped,
				HostOutputKind::ScalarResultNative(HostType::I64),
			)
			.unwrap_err();
		assert_eq!(failure.kind, ErrorKind::StoreCapacity);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		drop(wrapped);
		assert_eq!(drops.load(Ordering::SeqCst), 1);
	}

	#[test]
	fn fallible_native_producer_imports_and_releases_exactly_once() {
		use super::minimal_tests::{code, executor, installed};
		use std::sync::{
			atomic::{AtomicUsize, Ordering},
			Arc,
		};
		let drops = Arc::new(AtomicUsize::new(0));
		let observed = drops.clone();
		let mut module = Module::with_item(["tiny"]).unwrap();
		module
			.opaque_type::<ResultNative>(|_| 64, |_, _| Ok(()))
			.unwrap();
		module
			.opaque_result_function(
				"load",
				|_, _, _, _| unreachable!(),
				move |path, _| match path {
					"bad" => Ok(Err("script error".into())),
					"limit" => Err(OpaqueProducerLimit),
					_ => Ok(Ok(ResultNative(observed.clone(), false))),
				},
			)
			.unwrap();
		let context = installed(module);
		let code = code(&context, "load", 2);
		let mut executor = executor(&context);
		let mut store = Store::new(Limits::default()).unwrap();
		let tree = store.root_i64(1);
		let input = store.root_string("ok").unwrap();
		let baseline = store.payload_bytes();
		let output = executor
			.invoke_code(&code, &mut store, 0, &[&input, &tree], 100)
			.unwrap();
		let (tag, success, child) = store.variant_parts(output.value).unwrap();
		assert_eq!((tag, success), (Type::Result, true));
		assert_eq!(
			store.host_snapshot(child.unwrap()).unwrap().type_hash(),
			<ResultNative as stock::TypeHash>::HASH
		);
		assert!(store.payload_bytes() >= baseline + 64);
		assert_eq!(drops.load(Ordering::SeqCst), 0);
		store.root_release(output).unwrap();
		assert_eq!(drops.load(Ordering::SeqCst), 1);
		assert_eq!(store.payload_bytes(), baseline);
		store.root_release(input).unwrap();

		let input = store.root_string("bad").unwrap();
		let output = executor
			.invoke_code(&code, &mut store, 0, &[&input, &tree], 100)
			.unwrap();
		let (tag, success, child) = store.variant_parts(output.value).unwrap();
		assert_eq!((tag, success), (Type::Result, false));
		assert_eq!(store.text(child.unwrap()).unwrap(), "script error");
		store.root_release(output).unwrap();
		store.root_release(input).unwrap();

		let input = store.root_string("limit").unwrap();
		let failure = executor
			.invoke_code(&code, &mut store, 0, &[&input, &tree], 100)
			.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
		store.root_release(input).unwrap();
		assert_eq!(store.live_entries(), 0);
		assert_eq!(drops.load(Ordering::SeqCst), 1);

		// The native value fits by itself, but the Result wrapper needs a second slot.
		executor.active_host_runtime = Some(context.execution_runtime().unwrap().inner);
		let mut tight = Store::new(Limits {
			entries: 1,
			..Limits::default()
		})
		.unwrap();
		let native = stock::Value::new(ResultNative(drops.clone(), false)).unwrap();
		let bare = executor
			.host_output(&mut tight, &native, HostOutputKind::OpaqueOwned)
			.unwrap();
		drop(native);
		tight.release(bare).unwrap();
		assert_eq!(drops.load(Ordering::SeqCst), 2);
		let native = stock::Value::new(ResultNative(drops.clone(), false)).unwrap();
		let wrapped = stock::Value::try_from(Ok::<_, stock::Value>(native)).unwrap();
		let failure = executor
			.host_output(&mut tight, &wrapped, HostOutputKind::OpaqueResultString)
			.unwrap_err();
		assert_eq!(failure.kind, ErrorKind::StoreCapacity);
		assert_eq!(tight.live_entries(), 0);
		assert_eq!(tight.payload_bytes(), 0);
		drop(wrapped);
		assert_eq!(drops.load(Ordering::SeqCst), 3);
		let native = stock::Value::new(ResultNative(drops.clone(), true)).unwrap();
		let wrapped = stock::Value::try_from(Ok::<_, stock::Value>(native)).unwrap();
		let failure = executor
			.host_output(&mut tight, &wrapped, HostOutputKind::OpaqueResultString)
			.unwrap_err();
		assert_eq!(failure.kind, ErrorKind::StoreCapacity);
		let cleanup = executor.pending_host_cleanup.take().unwrap();
		assert_eq!(cleanup.kind, ErrorKind::Host);
		assert!(matches!(cleanup.detail, Detail::HostPanicked));
		drop(wrapped);
		assert_eq!(drops.load(Ordering::SeqCst), 4);
		let wrong =
			stock::Value::try_from(Ok::<_, stock::Value>(stock::Value::from(1i64))).unwrap();
		let failure = executor
			.host_output(&mut tight, &wrong, HostOutputKind::OpaqueResultString)
			.unwrap_err();
		assert_eq!(failure.kind, ErrorKind::InvalidCode);
		assert_eq!(tight.live_entries(), 0);
	}

	struct DirectDocument(bool);
	impl crate::host::OwnedOutputSource for DirectDocument {
		type Array = std::iter::Empty<Self>;
		type Object = std::iter::Empty<(std::string::String, Self)>;
		fn into_node(self) -> crate::host::OutputNode<Self> {
			if self.0 {
				crate::host::OutputNode::Result {
					success: true,
					value: Self(false),
				}
			} else {
				crate::host::OutputNode::I64(7)
			}
		}
	}

	#[test]
	fn direct_output_enrollment_and_envelope_contract() {
		use super::minimal_tests::{code, executor, installed};
		use crate::execution::error::HostDynamicReason as Reason;
		use crate::host::{owned_output::contract, OwnedTreeOutput};
		let mut module = Module::with_item(["tiny"]).unwrap();
		module
			.host_function_owned_output(
				"document",
				|_: &str| 1i64,
				|_: &str| -> core::result::Result<OwnedTreeOutput, stock::VmError> {
					Ok(OwnedTreeOutput::new(DirectDocument(true))?)
				},
			)
			.unwrap();
		let context = installed(module);
		let code = code(&context, "document", 1);
		let mut executor = executor(&context);
		let mut store = Store::new(Limits::default()).unwrap();
		let input = store.root_string("input").unwrap();
		let root = executor
			.invoke_code(&code, &mut store, 0, &[&input], 100)
			.unwrap();
		assert_eq!(
			store.variant_parts(root.value).unwrap(),
			(Type::Result, true, Some(Value::I64(7)))
		);
		store.root_release(root).unwrap();
		store.root_release(input).unwrap();
		let bad = executor
			.host_output(
				&mut store,
				&stock::Value::from(42i64),
				HostOutputKind::OwnedTree,
			)
			.unwrap_err();
		assert_eq!(bad, contract(Reason::OutputEnvelope));
		let packet =
			stock::Value::new(OwnedTreeOutput::new(DirectDocument(true)).unwrap()).unwrap();
		let root = executor
			.host_output(&mut store, &packet, HostOutputKind::OwnedTree)
			.unwrap();
		store.release(root).unwrap();
		let twice = executor
			.host_output(&mut store, &packet, HostOutputKind::OwnedTree)
			.unwrap_err();
		assert_eq!(twice, contract(Reason::OutputConsumed));
		assert!(executor.pending_host_cleanup.is_none());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}

	#[test]
	fn host_error_preserves_reviewed_and_unclassified_native_classes() {
		let mut machine = Executor::new().unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let wrong = stock::Value::from(1i64);
		for shape in [
			HostOutputKind::Option(HostType::Bool),
			HostOutputKind::Scalar(HostType::String),
		] {
			let e = machine.host_output(&mut store, &wrong, shape).unwrap_err();
			assert_eq!(e.kind, ErrorKind::InvalidCode);
			assert!(machine.pending_host_message.take().is_some());
		}
		let count = machine.host_error(stock::VmError::new(stock::VmErrorKind::BadArgumentCount {
			actual: 2,
			expected: 1,
		}));
		assert_eq!(count.kind, ErrorKind::Host);
		assert!(machine.pending_host_message.take().is_some());
		use crate::execution::error::{ErrorClass, ErrorProjection};
		let mut executor = Executor::new().unwrap();
		let reviewed = executor.host_error(stock::VmError::new(stock::VmErrorKind::DivideByZero));
		assert_eq!(reviewed.kind, ErrorKind::Host);
		assert!(reviewed
			.error_class()
			.same_class(ErrorProjection::Class(ErrorClass::DivisionByZero)));
		let unknown =
			executor.host_error(stock::VmError::new(stock::VmErrorKind::MissingCallFrame));
		assert_eq!(unknown.kind, ErrorKind::Host);
		assert!(matches!(
			unknown.error_class(),
			ErrorProjection::Unclassified("MissingCallFrame")
		));
	}

	fn context() -> Context {
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_item(["h1focused"]).unwrap();
		module.host_function("add", |a: i64, b: i64| a + b).unwrap();
		module
			.host_function("greet", |s: &str| -> std::string::String { s.into() })
			.unwrap();
		module
			.host_function("pair", |a: i64, s: &str| -> i64 { a + s.len() as i64 })
			.unwrap();
		module
			.host_function("none", || -> Option<i64> { None })
			.unwrap();
		module
			.host_function("err", || -> core::result::Result<i64, bool> { Err(false) })
			.unwrap();
		module
			.host_function("four", |a: i64, b: &str, c: bool, d: &str| -> i64 {
				a + b.len() as i64 + c as i64 + d.len() as i64
			})
			.unwrap();
		context.install(module).unwrap();
		context
	}

	fn compile(context: &Context, text: &str) -> Program {
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		frontend::compile(&mut sources, context, &mut Diagnostics::new(), 1).unwrap()
	}

	#[test]
	fn prefix_probe_checks_coercion_not_only_type() {
		assert!(!prefix_conversion_succeeds(
			&stock::Value::from(u64::MAX),
			HostType::I64
		));
		assert!(prefix_conversion_succeeds(
			&stock::Value::from(1u64),
			HostType::I64
		));
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn enrolled_scalar_and_borrowed_string_calls_execute() {
		let context = context();
		let program = compile(
			&context,
			"pub fn main(){h1focused::pair(h1focused::add(2,3),\"abc\")}",
		);
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let root = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap();
		assert_eq!(root.value, Value::I64(8));
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
		assert!(executor.is_idle());
		assert!(executor.active_host_runtime.is_none());
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn absent_and_wrong_runtime_refuse_before_execution() {
		let context = context();
		let program = compile(&context, "pub fn main(){h1focused::add(2,3)}");
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		assert!(executor
			.invoke(&program, &mut store, main, &[], 1000)
			.is_err());
		let other = self::context();
		executor
			.set_host_runtime(Some(other.execution_runtime().unwrap()))
			.unwrap();
		assert!(executor
			.invoke(&program, &mut store, main, &[], 1000)
			.is_err());
		assert_eq!(store.live_entries(), 0);
		assert!(executor.is_idle());
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn earlier_coercion_wins_over_later_moved_string() {
		let context = context();
		let program = compile(
			&context,
			"pub fn main(){let s=\"x\";drop(s);h1focused::pair(9223372036854775808u64,s)}",
		);
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let failure = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::IntegerCoercion);
		assert_eq!(store.live_entries(), 0);
		assert!(executor.is_idle());
		assert!(executor.active_host_runtime.is_none());
	}
	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn output_shapes_and_four_borrowed_arguments_clean_up() {
		let context = context();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		for (text, tag, expected) in [
			("pub fn main(){h1focused::none()}", Type::Option, None),
			("pub fn main(){h1focused::err()}", Type::Result, None),
			(
				"pub fn main(){h1focused::four(1,\"ab\",true,\"c\")}",
				Type::I64,
				Some(Value::I64(5)),
			),
			(
				"pub fn main(){h1focused::greet(\"hello\")}",
				Type::String,
				None,
			),
		] {
			let program = compile(&context, text);
			let root = executor
				.invoke(
					&program,
					&mut store,
					program.function(Hash::type_hash(["main"])).unwrap(),
					&[],
					1000,
				)
				.unwrap();
			assert_eq!(store.root_tag(&root).unwrap(), tag);
			if let Some(expected) = expected {
				assert_eq!(root.value, expected);
			}
			store.root_release(root).unwrap();
			assert_eq!(store.live_entries(), 0);
			assert!(executor.active_host_runtime.is_none());
		}
	}
	fn invoke_source(
		context: &Context,
		executor: &mut Executor,
		store: &mut Store,
		text: &str,
		fuel: usize,
	) -> core::result::Result<Root, std::boxed::Box<Failure>> {
		let program = compile(context, text);
		executor
			.invoke(
				&program,
				store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				fuel,
			)
			.map_err(std::boxed::Box::new)
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn fuel_and_cancel_refusals_preserve_configuration_and_reusability() {
		let context = context();
		let mut executor = Executor::new().unwrap();
		let runtime = context.execution_runtime().unwrap();
		executor.set_host_runtime(Some(runtime)).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let source = "pub fn main(){h1focused::add(2,3)}";
		assert!(invoke_source(&context, &mut executor, &mut store, source, 0).is_err());
		assert!(executor.configured_host_runtime.is_some());
		assert!(executor.active_host_runtime.is_none());
		executor.request_cancel();
		executor.set_host_runtime(None).unwrap();
		assert!(invoke_source(&context, &mut executor, &mut store, source, 1000).is_err());
		assert!(executor.canceled);
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let failure = invoke_source(&context, &mut executor, &mut store, source, 1000).unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::Cancelled);
		assert!(!executor.canceled);
		let root = invoke_source(&context, &mut executor, &mut store, source, 1000).unwrap();
		assert_eq!(root.value, Value::I64(5));
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn failed_install_publishes_no_new_certificate() {
		let mut context = Context::with_default_modules().unwrap();
		let mut first = Module::with_item(["transaction"]).unwrap();
		first.function("conflict", || 1i64).build().unwrap();
		context.install(first).unwrap();
		let mut second = Module::with_item(["transaction"]).unwrap();
		second.host_function("new", || 2i64).unwrap();
		second.host_function("conflict", || 3i64).unwrap();
		assert!(context.install(second).is_err());
		assert!(context
			.host(Hash::type_hash(["transaction", "new"]))
			.is_none());
		assert!(context
			.host(Hash::type_hash(["transaction", "conflict"]))
			.is_none());
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn host_unwind_is_once_and_keeps_primary_and_executor_clean() {
		use std::sync::{
			atomic::{AtomicUsize, Ordering},
			Arc,
		};
		let calls = Arc::new(AtomicUsize::new(0));
		let captured = calls.clone();
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_item(["unwind"]).unwrap();
		module
			.host_function("fail", move || -> i64 {
				captured.fetch_add(1, Ordering::SeqCst);
				panic!("native payload");
			})
			.unwrap();
		context.install(module).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let failure = invoke_source(
			&context,
			&mut executor,
			&mut store,
			"pub fn main(){unwind::fail()}",
			1000,
		)
		.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::Host);
		assert_eq!(failure.error.detail, Detail::HostPanicked);
		assert_eq!(failure.host_message.as_deref(), Some("native payload"));
		assert!(failure.panic_message.is_none());
		assert_eq!(calls.load(Ordering::SeqCst), 1);
		assert_eq!(store.live_entries(), 0);
		assert!(executor.is_idle());
		assert!(executor.active_host_runtime.is_none());
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn output_capacity_refusal_does_not_retry_host_effects() {
		use std::sync::{
			atomic::{AtomicUsize, Ordering},
			Arc,
		};
		let calls = Arc::new(AtomicUsize::new(0));
		let captured = calls.clone();
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_item(["caps"]).unwrap();
		module
			.host_function("text", move || -> std::string::String {
				captured.fetch_add(1, Ordering::SeqCst);
				"payload".into()
			})
			.unwrap();
		context.install(module).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits {
			entries: 1,
			bytes: 0,
		})
		.unwrap();
		let failure = invoke_source(
			&context,
			&mut executor,
			&mut store,
			"pub fn main(){caps::text()}",
			1000,
		)
		.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
		assert_eq!(calls.load(Ordering::SeqCst), 1);
		assert_eq!(store.live_entries(), 0);
		assert!(executor.is_idle());
		assert!(executor.active_host_runtime.is_none());
	}
	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn moved_arguments_keep_type_before_access_and_first_argument_order() {
		let context = context();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		for (text, cause, arg) in [
			(
				"pub fn main(){let s=\"x\";drop(s);h1focused::add(s,1)}",
				HostCause::ExpectedNumber,
				0,
			),
			(
				"pub fn main(){let v=[1];drop(v);h1focused::greet(v)}",
				HostCause::ExpectedType,
				0,
			),
			(
				"pub fn main(){let s=\"x\";drop(s);h1focused::greet(s)}",
				HostCause::Access,
				0,
			),
			(
				"pub fn main(){let s=\"x\";drop(s);h1focused::pair(false,s)}",
				HostCause::ExpectedNumber,
				0,
			),
		] {
			let failure =
				invoke_source(&context, &mut executor, &mut store, text, 1000).unwrap_err();
			assert_eq!(failure.error.kind, ErrorKind::Host);
			match cause {
				HostCause::ExpectedNumber => {
					assert!(
						matches!(failure.error.detail,Detail::HostExpectedNumber {arg:Some(actual),..} if actual==arg)
					);
					assert_eq!(failure.error.detail.numeric_argument(), Some((cause, arg)));
				}
				HostCause::ExpectedType => {
					assert!(
						matches!(failure.error.detail,Detail::HostExpectedType {arg:Some(actual),..} if actual==arg)
					);
					assert_eq!(failure.error.detail.numeric_argument(), Some((cause, arg)));
				}
				HostCause::Access => assert!(matches!(
					failure.error.detail,
					Detail::HostMessage { cause: actual, arg: Some(index), class: super::super::super::error::HostClass::Reviewed(super::super::super::error::ErrorClass::AccessConflict) } if actual == cause && index == arg
				)),
				_ => panic!("unlisted h1focused argument cause"),
			}
			assert!(failure.host_message.is_some());
			assert!(failure.panic_message.is_none());
			assert_eq!(store.live_entries(), 0);
			assert!(executor.active_host_runtime.is_none());
			assert!(executor.is_idle());
		}
	}

	#[test]
	fn bounded_diagnostic_failure_never_escapes_or_grows_past_limit() {
		struct Bad;
		impl core::fmt::Display for Bad {
			fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
				panic!("formatter");
			}
		}
		assert_eq!(owned_message(&"abc", 3).as_deref(), Some("abc"));
		assert!(owned_message(&"abcd", 3).is_none());
		assert!(owned_message(&Bad, 10).is_none());
	}
	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn runtime_keeps_handler_alive_after_context_drop_and_executor_reuse() {
		let context = context();
		let program = compile(&context, "pub fn main(){h1focused::add(2,3)}");
		let runtime = context.execution_runtime().unwrap();
		drop(context);
		let mut executor = Executor::new().unwrap();
		executor.set_host_runtime(Some(runtime.clone())).unwrap();
		drop(runtime);
		let mut store = Store::new(Limits::default()).unwrap();
		for _ in 0..2 {
			let root = executor
				.invoke(
					&program,
					&mut store,
					program.function(Hash::type_hash(["main"])).unwrap(),
					&[],
					1000,
				)
				.unwrap();
			assert_eq!(root.value, Value::I64(5));
			store.root_release(root).unwrap();
			assert!(executor.configured_host_runtime.is_some());
			assert!(executor.active_host_runtime.is_none());
		}
		executor.set_host_runtime(None).unwrap();
		let plain = compile(
			&Context::with_default_modules().unwrap(),
			"pub fn main(){7}",
		);
		let root = executor
			.invoke(
				&plain,
				&mut store,
				plain.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap();
		assert_eq!(root.value, Value::I64(7));
		store.root_release(root).unwrap();
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn matching_function_pointer_in_new_handler_allocation_is_rejected() {
		fn identity(v: i64) -> i64 {
			v
		}
		fn installed() -> Context {
			let mut context = Context::with_default_modules().unwrap();
			let mut module = Module::with_item(["samefn"]).unwrap();
			module.host_function("id", identity).unwrap();
			context.install(module).unwrap();
			context
		}
		let a = installed();
		let b = installed();
		let pa = compile(&a, "pub fn main(){samefn::id(5)}");
		let pb = compile(&b, "pub fn main(){samefn::id(5)}");
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(a.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let root = executor
			.invoke(
				&pa,
				&mut store,
				pa.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap();
		store.root_release(root).unwrap();
		let failure = executor
			.invoke(
				&pb,
				&mut store,
				pb.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
		assert!(failure.error.location.is_none());
		assert!(executor.is_idle());
		assert_eq!(store.live_entries(), 0);
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn whole_table_validates_unused_descriptor_and_both_alias_names_before_roots() {
		use crate::execution::code::{Builder, Function};
		let context = context();
		let other = self::context();
		let mut a = context
			.host(Hash::type_hash(["h1focused", "add"]))
			.unwrap()
			.clone();
		a.hash = Hash::type_hash(["alias", "a"]);
		let mut b = a.clone();
		b.hash = Hash::type_hash(["alias", "b"]);
		let mut replacement = other
			.host(Hash::type_hash(["h1focused", "add"]))
			.unwrap()
			.clone();
		replacement.hash = b.hash;
		let mut builder = Builder::default();
		builder.host(&a).unwrap();
		builder.host(&b).unwrap();
		let mut f = Function::new(1, 1).unwrap();
		f.push(
			Op::Return { value: 0 },
			Location {
				source: 0,
				revision: 0,
				start: 0,
				end: 1,
			},
		)
		.unwrap();
		builder.push(f).unwrap();
		let code = builder.finish().unwrap();
		fn runtime(
			bindings: &[crate::function::host::HostBinding],
		) -> crate::host::ExecutionRuntime {
			let mut functions = crate::hash::Map::default();
			for binding in bindings {
				functions
					.try_insert(binding.hash, binding.handler.clone())
					.unwrap();
			}
			crate::host::ExecutionRuntime {
				inner: crate::sync::Arc::try_new(stock::RuntimeContext::new(
					functions,
					Default::default(),
					Default::default(),
					Default::default(),
					None,
					None, // Test runtime has no compiling Context provenance.
				))
				.unwrap(),
			}
		}
		let mut executor = Executor::new().unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let root = store.root_i64(9);
		for rt in [
			runtime(&[]),
			runtime(&[a.clone()]),
			runtime(&[a.clone(), replacement]),
		] {
			executor.set_host_runtime(Some(rt)).unwrap();
			executor.request_cancel();
			let before = (store.live_entries(), store.payload_bytes());
			let failure = executor
				.invoke_code(&code, &mut store, 0, &[&root], 1000)
				.unwrap_err();
			assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
			assert!(failure.error.location.is_none());
			assert_eq!(before, (store.live_entries(), store.payload_bytes()));
			assert_eq!(root.value, Value::I64(9));
			assert!(executor.canceled);
			assert!(executor.is_idle());
			executor.canceled = false;
		}
		executor.set_host_runtime(Some(runtime(&[a, b]))).unwrap();
		let returned = executor
			.invoke_code(&code, &mut store, 0, &[&root], 1000)
			.unwrap();
		assert_eq!(returned.value, Value::I64(9));
		store.root_release(returned).unwrap();
		store.root_release(root).unwrap();
	}
	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn repeated_string_handle_uses_one_bounded_snapshot_and_preserves_aliases() {
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_item(["snapshot"]).unwrap();
		module
			.host_function("same", |a: &str, b: &str| -> bool {
				a.as_ptr() == b.as_ptr() && a.len() == b.len()
			})
			.unwrap();
		context.install(module).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits {
			entries: 4,
			bytes: 16,
		})
		.unwrap();
		let root = invoke_source(
			&context,
			&mut executor,
			&mut store,
			"pub fn main(){let s=\"abcdefghijklmnop\";snapshot::same(s,s)}",
			1000,
		)
		.unwrap();
		assert_eq!(root.value, Value::Bool(true));
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
		assert_eq!(store.payload_bytes(), 0);
		assert!(executor.is_idle());
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "frontend-heavy host control; native gates cover it; focused Miri uses minimal fixtures"
	)]
	fn diagnostic_budget_refusal_keeps_host_panic_primary_and_single_effect() {
		use std::sync::{
			atomic::{AtomicUsize, Ordering},
			Arc,
		};
		let calls = Arc::new(AtomicUsize::new(0));
		let captured = calls.clone();
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_item(["budgetpanic"]).unwrap();
		module
			.host_function("fail", move || -> i64 {
				captured.fetch_add(1, Ordering::SeqCst);
				panic!("owned payload");
			})
			.unwrap();
		context.install(module).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut limits = *executor.format_limits();
		limits.bytes = 0;
		executor.set_format_limits(limits);
		let mut store = Store::new(Limits::default()).unwrap();
		let failure = invoke_source(
			&context,
			&mut executor,
			&mut store,
			"pub fn main(){budgetpanic::fail()}",
			1000,
		)
		.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::Host);
		assert_eq!(failure.error.detail, Detail::HostPanicked);
		assert!(failure.host_message.is_none());
		assert!(failure.panic_message.is_none());
		assert!(failure.cleanup_error.is_none());
		assert_eq!(calls.load(Ordering::SeqCst), 1);
		assert!(executor.active_host_runtime.is_none());
		assert!(executor.is_idle());
		assert_eq!(store.live_entries(), 0);
		assert_eq!(store.payload_bytes(), 0);
	}
}

#[cfg(test)]
impl Executor {
	pub(crate) fn host_trace_begin() -> fault_tests::Trace {
		fault_tests::Trace::start()
	}
}

mod dynamic;

#[cfg(test)]
mod dynamic_tests;

#[cfg(test)]
mod minimal_tests;

#[cfg(test)]
mod fault_tests;

#[cfg(test)]
mod nominal_shape_tests {
	use super::*;
	#[test]
	fn tuple_conversion_witness_uses_runtime_nominal_shape() {
		use crate::execution::nominal::{self, Shape};
		let mut staging = nominal::Staging::default();
		staging
			.stage_shape(
				0xc150_0000_0000_0002,
				format_args!("HostTuple"),
				Shape::Tuple(1),
			)
			.unwrap();
		let mut remap = staging.prepare_remap().unwrap();
		staging.commit(&mut remap).unwrap();
		let n = nominal::Staging::default()
			.stage_shape(
				0xc150_0000_0000_0002,
				format_args!("HostTuple"),
				Shape::Tuple(1),
			)
			.unwrap();
		let expected = stock::TypeInfo::rtti(
			crate::sync::Arc::try_new(stock::Rtti {
				variant_index: 0,
				kind: stock::RttiKind::Tuple,
				hash: crate::Hash::new(0xc150_0000_0000_0002),
				variant_hash: crate::Hash::EMPTY,
				item: crate::ItemBuf::with_item(["HostTuple"]).unwrap(),
				fields: stock::new_field_map(),
			})
			.unwrap(),
		);
		assert_eq!(witness(Type::Struct(n)).unwrap().type_info(), expected);
	}
}

#[cfg(test)]
mod binary_arguments {
	use super::minimal_tests::executor;
	use super::*;
	use crate::execution::{frontend::Program, heap::Limits};
	use crate::host::{
		OutputCertificate as Certificate, OutputShape, OwnedTreeInput, TextOrBytes, TreeKind,
	};
	use crate::{Context, Module};
	use std::cell::Cell;

	// These calls must get past the byte entry check to test the host boundary.
	fn installed(module: Module) -> Context {
		let mut context = Context::with_default_modules().unwrap();
		context.install(module).unwrap();
		context
	}

	fn binary(store: &mut Store, data: &[u8]) -> Root {
		let mut words = std::vec::Vec::new();
		for c in data.chunks(4) {
			let mut buf = [0; 4];
			buf[..c.len()].copy_from_slice(c);
			words.push(u32::from_le_bytes(buf));
		}
		let v = store.materialize_literal_bytes(&words, data.len()).unwrap();
		store.export(v)
	}
	fn run(
		vm: &mut Executor,
		program: &Program,
		store: &mut Store,
		args: &[&Root],
		sliced: bool,
	) -> core::result::Result<Root, std::boxed::Box<Failure>> {
		let ready = vm
			.prepare(
				program,
				store,
				program.function(crate::Hash::type_hash(["main"])).unwrap(),
				args,
			)
			.unwrap();
		if !sliced {
			return ready.invoke(100).map_err(std::boxed::Box::new);
		}
		let mut state = ready.start_sliced(100).unwrap();
		loop {
			match state.resume(core::num::NonZeroUsize::new(1).unwrap()) {
				SliceOutcome::Limited => (),
				SliceOutcome::Complete(root) => return Ok(root),
				SliceOutcome::Failed(f) => return Err(std::boxed::Box::new(f)),
			}
		}
	}
	fn program(c: &Context, name: &str, n: u32) -> Program {
		let names = ["a", "b", "c", "d"][..n as usize].join(",");
		let text = std::format!("pub fn main({names}) {{ tiny::{name}({names}) }}");
		let mut sources = crate::Sources::new();
		sources
			.insert(crate::Source::memory(&text).unwrap())
			.unwrap();
		crate::execution::frontend::compile(&mut sources, c, &mut crate::Diagnostics::new(), 1)
			.unwrap()
	}
	fn empty(s: &Store) {
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
	#[test]
	fn typed_slots_reject_binary_before_payload_access() {
		let mut m = Module::with_item(["tiny"]).unwrap();
		m.host_function("unit", |_: ()| ()).unwrap();
		m.host_function("flag", |_: bool| ()).unwrap();
		m.host_function("signed", |_: i64| ()).unwrap();
		m.host_function("unsigned", |_: u64| ()).unwrap();
		m.host_function("real", |_: f64| ()).unwrap();
		m.host_function("character", |_: char| ()).unwrap();
		m.host_function("string", |_: &str| ()).unwrap();
		m.host_function("four", |_: bool, _: bool, _: bool, _: bool| ())
			.unwrap();
		let ctx = installed(m);
		let mut vm = executor(&ctx);
		let mut s = Store::new(Limits::default()).unwrap();
		let input = binary(&mut s, b"x");
		let good = s.root_bool(true);
		for moved in [false, true] {
			if moved {
				s.root_invalidate(&input).unwrap();
			}
			for sliced in [false, true] {
				for name in [
					"unit",
					"flag",
					"signed",
					"unsigned",
					"real",
					"character",
					"string",
					"four",
				] {
					let n = if name == "four" { 4 } else { 1 };
					let p = program(&ctx, name, n);
					for pos in 0..n as usize {
						let mut args = std::vec![&good;n as usize];
						args[pos..].fill(&input);
						let trace = Executor::host_trace_begin();
						let f = run(&mut vm, &p, &mut s, &args, sliced).unwrap_err();
						assert_eq!(trace.finish(), ["adapter-start"]);
						assert!(
							matches!(f.error.detail,Detail::HostExpectedNumber{actual,arg:Some(i)}|Detail::HostExpectedType{actual,arg:Some(i),..} if actual==stock::Bytes::HASH && i as usize==pos),
							"{name} {f:?}"
						);
						assert!(f.host_message.unwrap().contains("std::bytes::Bytes"));
						assert!(vm.is_idle());
					}
				}
			}
		}
		s.root_release(input).unwrap();
		s.root_release(good).unwrap();
		empty(&s);
	}

	#[test]
	fn binary_last_slot_is_opt_in_and_authenticated() {
		fn context() -> Context {
			let mut m = Module::with_item(["tiny"]).unwrap();
			m.host_function_string_input(
				"text",
				|_: crate::Value| false,
				|v: crate::host::StringOrRejected| v.as_str().is_some(),
				None,
			)
			.unwrap();
			m.host_function_binary_input(
				"data",
				|_: crate::Value| false,
				|v: TextOrBytes| v.as_bytes().is_some(),
				None,
			)
			.unwrap();
			installed(m)
		}
		let c = context();
		let mut vm = executor(&c);
		let p = program(&c, "data", 1);
		let text = program(&c, "text", 1);
		let mut s = Store::new(Limits::default()).unwrap();
		for x in [
			binary(&mut s, b""),
			binary(&mut s, b"\0\xff"),
			s.root_string("str").unwrap(),
			s.root_list(Type::Vec, &[]).unwrap(),
		] {
			let trace = Executor::host_trace_begin();
			assert!(executor(&context())
				.invoke_code(&p.code, &mut s, 0, &[&x], 100)
				.is_err());
			assert!(trace.finish().is_empty());
			let tag = s.root_tag(&x).unwrap();
			for sliced in [false, true] {
				for (code, want) in [(&p, tag != Type::Vec), (&text, tag == Type::String)] {
					let root = run(&mut vm, code, &mut s, &[&x], sliced).unwrap();
					assert_eq!(root.value, Value::Bool(want));
					s.root_release(root).unwrap();
				}
			}
			s.root_invalidate(&x).unwrap();
			let root = run(&mut vm, &p, &mut s, &[&x], false).unwrap();
			assert_eq!(root.value, Value::Bool(false));
			s.root_release(root).unwrap();
			s.root_release(x).unwrap();
		}
		empty(&s);
	}

	#[test]
	fn tree_binary_leaves_and_object_precedence() {
		let mut m = Module::with_item(["tiny"]).unwrap();
		let has = |t: OwnedTreeInput| matches!(t.node(0).unwrap().kind(), TreeKind::Bytes(_));
		m.host_function_tree_input("tree", |_: crate::Value| false, has)
			.unwrap();
		m.host_function_binary_tree("packet", |_: crate::Value| false, has)
			.unwrap();
		m.host_function_binary_trees(
			"object",
			|_: crate::Value, _: &str| false,
			|_: OwnedTreeInput, _: &str| true,
			None,
		)
		.unwrap();
		let c = installed(m);
		let mut vm = executor(&c);
		let mut s = Store::new(Limits::default()).unwrap();
		let x = binary(&mut s, b"x");
		let bad = s.root_bool(false);
		for (name, want) in [("tree", false), ("packet", true)] {
			let root = run(&mut vm, &program(&c, name, 1), &mut s, &[&x], true).unwrap();
			assert_eq!(root.value, Value::Bool(want));
			s.root_release(root).unwrap();
		}
		let p = program(&c, "object", 2);
		for moved in [false, true] {
			if moved {
				s.root_invalidate(&x).unwrap();
			}
			let f = run(&mut vm, &p, &mut s, &[&x, &bad], false).unwrap_err();
			assert_eq!(
				f.error.detail,
				Detail::HostExpectedType {
					expected: stock::Object::HASH,
					actual: stock::Bytes::HASH,
					arg: Some(0)
				}
			);
		}
		let obj = s.record(Type::Object, &[]).unwrap();
		let obj = s.export(obj);
		s.root_invalidate(&obj).unwrap();
		let f = run(&mut vm, &p, &mut s, &[&obj, &bad], true).unwrap_err();
		assert!(f.host_message.unwrap().contains("moved"));
		let v = s.root_list(Type::Vec, &[&bad, &bad]).unwrap();
		let guard = s.sort_begin(v.value).unwrap();
		assert_eq!(
			s.host_packet(v.value, &mut Some(false)).unwrap_err().kind,
			ErrorKind::AccessConflict
		);
		s.release(guard).unwrap();
		for root in [x, bad, obj, v] {
			s.root_release(root).unwrap();
		}
		empty(&s);
	}

	fn object(fields: &[(&str, stock::Value)]) -> stock::Value {
		let mut obj = stock::Object::new();
		for (name, v) in fields {
			obj.insert(crate::alloc::String::try_from(*name).unwrap(), v.clone())
				.unwrap();
		}
		stock::Value::new(obj).unwrap()
	}
	fn leaf(data: &[u8]) -> stock::Value {
		stock::Value::new(stock::Bytes::from_slice(data).unwrap()).unwrap()
	}
	fn list(xs: &[stock::Value]) -> stock::Value {
		let mut items = crate::alloc::Vec::new();
		for x in xs {
			items.try_push(x.clone()).unwrap();
		}
		stock::Value::vec(items).unwrap()
	}
	std::thread_local! {static EFFECTS:Cell<usize>=const{Cell::new(0)};}
	fn response(
		status: i64,
		_: TextOrBytes,
	) -> core::result::Result<stock::Value, std::string::String> {
		EFFECTS.with(|c| c.set(c.get() + 1));
		let b = leaf(b"abc");
		let values = list(&[b.clone(), leaf(b""), leaf(b"")]);
		let headers = object(&[("x", values.clone())]);
		Ok(match status {
			1 => object(&[("headers", headers), ("bad", values)]),
			2 => object(&[("body", b.clone()), ("other", b)]),
			3 => panic!("binary response failure"),
			4 => object(&[("body", list(&[b]))]),
			_ => object(&[("body", b), ("headers", headers)]),
		})
	}
	fn responses() -> Context {
		let mut m = Module::with_item(["tiny"]).unwrap();
		m.host_function_binary_input(
			"web",
			|_: i64, _: crate::Value| (),
			response,
			Some(Certificate::WEB_RESPONSE),
		)
		.unwrap();
		m.host_function_binary_input(
			"other",
			|_: i64, _: crate::Value| (),
			response,
			Some(Certificate::JSON_RESULT),
		)
		.unwrap();
		m.host_function_with_output("unauthorized", || leaf(b""), Certificate::WEB_RESPONSE)
			.unwrap();
		m.host_function_with_output(
			"marker",
			|| leaf(b""),
			Certificate {
				nodes: &[OutputShape::Bytes],
				root: 0,
			},
		)
		.unwrap();
		m.host_function_binary_trees(
			"tree",
			|_: i64, _: crate::Value, _: &str, _: crate::Value| (),
			|i: i64, _: OwnedTreeInput, _: &str, _: OwnedTreeInput| {
				response(i, TextOrBytes::Rejected)
			},
			Some(Certificate::WEB_RESPONSE),
		)
		.unwrap();
		installed(m)
	}
	#[test]
	fn result_requires_evidence_and_every_path() {
		let ctx = responses();
		for name in ["unauthorized", "marker"] {
			assert!(ctx.host(crate::Hash::type_hash(["tiny", name])).is_none());
		}
		let mut vm = executor(&ctx);
		// The first slot must still win over a packet too large to build.
		let mut limited = Store::new(Limits {
			bytes: 16384,
			..Limits::default()
		})
		.unwrap();
		let no = limited.root_bool(false);
		let yes = limited.root_i64(1);
		let text = limited.root_string("x").unwrap();
		let leaf = binary(&mut limited, &[0; 1024]);
		let packet = limited.root_list(Type::Vec, &[&leaf; 20]).unwrap();
		assert_eq!(
			limited
				.host_packet(packet.value, &mut Some(false))
				.unwrap_err()
				.kind,
			ErrorKind::StoreCapacity
		);
		let tree = program(&ctx, "tree", 4);
		let before = (limited.live_entries(), limited.payload_bytes());
		for sliced in [false, true] {
			let trace = Executor::host_trace_begin();
			let bad = run(
				&mut vm,
				&tree,
				&mut limited,
				&[&no, &packet, &text, &yes],
				sliced,
			)
			.unwrap_err();
			assert_eq!(trace.finish(), ["adapter-start"]);
			assert!(
				matches!(
					bad.error.detail,
					Detail::HostExpectedNumber { arg: Some(0), .. }
				),
				"{bad:?}"
			);
			let trace = Executor::host_trace_begin();
			let good = run(
				&mut vm,
				&tree,
				&mut limited,
				&[&yes, &packet, &text, &yes],
				sliced,
			)
			.unwrap_err();
			assert!(trace.finish().is_empty());
			assert_eq!(good.error.kind, ErrorKind::StoreCapacity);
			assert!(vm.is_idle());
			assert_eq!(before, (limited.live_entries(), limited.payload_bytes()));
		}
		for root in [packet, leaf, text, yes, no] {
			limited.root_release(root).unwrap();
		}
		empty(&limited);
		let mut s = Store::new(Limits::default()).unwrap();
		let x = binary(&mut s, b"");
		let status = s.root_i64(0);
		let text = s.root_string("a").unwrap();
		let p = program(&ctx, "web", 2);
		for sliced in [false, true] {
			let y = run(&mut vm, &p, &mut s, &[&status, &x], sliced).unwrap();
			s.root_release(y).unwrap();
			for (name, id, arg) in [
				("web", 0, &text),
				("web", 0, &status),
				("other", 0, &x),
				("web", 1, &x),
				("web", 2, &x),
				("web", 4, &x),
			] {
				let code = program(&ctx, name, 2);
				let n = s.root_i64(id);
				let before = EFFECTS.with(Cell::get);
				let f = run(&mut vm, &code, &mut s, &[&n, arg], sliced).unwrap_err();
				assert!(
					matches!(f.error.detail, Detail::HostDynamic { .. }),
					"{f:?}"
				);
				assert_eq!(EFFECTS.with(Cell::get), before + 1);
				s.root_release(n).unwrap();
			}
		}
		let tree = program(&ctx, "tree", 4);
		let mut deep = s.root_retain(&x).unwrap();
		for _ in 0..stock::MAX_VALUE_DEPTH {
			let parent = s.root_list(Type::Vec, &[&deep]).unwrap();
			s.root_release(deep).unwrap();
			deep = parent;
		}
		assert!(run(
			&mut vm,
			&tree,
			&mut s,
			&[&status, &deep, &text, &status],
			false
		)
		.is_err());
		s.root_release(deep).unwrap();
		s.root_invalidate(&x).unwrap();
		assert!(run(&mut vm, &tree, &mut s, &[&status, &x, &text, &status], true).is_err());
		assert!(run(&mut vm, &p, &mut s, &[&status, &x], false).is_err());
		for root in [x, status, text] {
			s.root_release(root).unwrap();
		}
		empty(&s);
	}
	#[test]
	fn binary_response_shares_only_its_own_graph() {
		let ctx = responses();
		let mut vm = executor(&ctx);
		let mut s = Store::new(Limits::default()).unwrap();
		let p = program(&ctx, "web", 2);
		let x = binary(&mut s, b"abc");
		let status = s.root_i64(0);
		let y = run(&mut vm, &p, &mut s, &[&status, &x], false).unwrap();
		let obj = s.variant_parts(y.value).unwrap().2.unwrap();
		let body = s.field(obj, "body").unwrap();
		let headers = s.field(obj, "headers").unwrap();
		let items = s.field(headers, "x").unwrap();
		let first = s.get(items, 0).unwrap();
		let second = s.get(items, 1).unwrap();
		let third = s.get(items, 2).unwrap();
		assert_eq!(body, first);
		assert_ne!(second, third);
		assert_ne!(body, x.value);
		s.set_local_byte(body, 0, 0).unwrap();
		s.set_local_byte(x.value, 1, 1).unwrap();
		assert_eq!(s.local_bytes(first).unwrap().as_slice(), b"\0bc");
		assert_eq!(s.local_bytes(x.value).unwrap().as_slice(), b"a\x01c");
		for v in [body, headers, items, first, second, third] {
			s.release(v).unwrap();
		}
		s.root_release(y).unwrap();
		let n = s.root_i64(3);
		let before = EFFECTS.with(Cell::get);
		let f = run(&mut vm, &p, &mut s, &[&n, &x], false).unwrap_err();
		assert_eq!(f.error.detail, Detail::HostPanicked);
		assert_eq!(EFFECTS.with(Cell::get), before + 1);
		let blocked = leaf(b"x");
		let lease = blocked.borrow_mut::<stock::Bytes>().unwrap();
		let root =
			stock::Value::new(Ok::<_, stock::Value>(object(&[("body", blocked.clone())]))).unwrap();
		assert!(matches!(
			dynamic::convert(&mut vm, &mut s, &root, true)
				.unwrap_err()
				.detail,
			Detail::HostDynamic {
				reason: crate::execution::error::HostDynamicReason::OutputAccess,
				..
			}
		));
		drop(lease);
		for r in [x, n, status] {
			s.root_release(r).unwrap();
		}
		empty(&s);
	}
	#[test]
	fn binary_import_charges_and_unwinds() {
		let mut vm = Executor::new().unwrap();
		let result = stock::Value::new(Ok::<_, stock::Value>(object(&[
			("body", leaf(&[42; 4096])),
			("headers", object(&[("x", list(&[leaf(&[43; 4096])]))])),
		])))
		.unwrap();
		let mut s = Store::new(Limits::default()).unwrap();
		let v = dynamic::convert(&mut vm, &mut s, &result, true).unwrap();
		let required = s.payload_bytes();
		s.release(v).unwrap();
		empty(&s);
		for bytes in [required - 1, required] {
			let mut s = Store::new(Limits {
				bytes,
				..Limits::default()
			})
			.unwrap();
			let imported = dynamic::convert(&mut vm, &mut s, &result, true);
			assert_eq!(imported.is_ok(), bytes == required);
			if let Ok(v) = imported {
				s.release(v).unwrap();
			}
			empty(&s);
		}
		let mut partial = false;
		let mut complete = false;
		for limit in 0..=32768 {
			let mut s = Store::new(Limits::default()).unwrap();
			let trace = Executor::host_trace_begin();
			let out = crate::alloc::limit::with(limit, || {
				dynamic::convert(&mut vm, &mut s, &result, true)
			})
			.call();
			let calls = trace.finish();
			if let Ok(v) = out {
				s.release(v).unwrap();
				complete = true;
			} else if calls.iter().filter(|x| **x == "dynamic-node").count() > 1 {
				partial = true;
			}
			empty(&s);
			if complete {
				break;
			}
		}
		assert!(partial && complete);
	}

	const BINARY_FIELDS: Certificate = {
		use OutputShape as S;
		Certificate {
			nodes: &[
				S::Result(1, 2),
				S::Fields(&[("body", 3), ("headers", 4), ("status", 5)]),
				S::Scalar(HostType::String),
				S::Bytes,
				S::Object(6),
				S::Scalar(HostType::I64),
				S::Vec(2),
			],
			root: 0,
		}
	};

	fn reply(mode: i64) -> core::result::Result<stock::Value, std::string::String> {
		EFFECTS.with(|v| v.set(v.get() + 1));
		let b = leaf(b"abc");
		let status = stock::Value::from(200i64);
		let headers = object(&[("h", list(&[crate::to_value("value").unwrap()]))]);
		Ok(match mode {
			1 => object(&[("body", b), ("headers", headers)]),
			2 => object(&[
				("status", status.clone()),
				("body", b),
				("headers", headers),
				("extra", status),
			]),
			3 => object(&[
				("body", b),
				("headers", headers),
				("status", leaf(b"wrong")),
			]),
			4 => object(&[
				("body", b.clone()),
				("headers", object(&[("h", list(&[b]))])),
				("status", status),
			]),
			5 => object(&[
				("body", status.clone()),
				("headers", headers),
				("status", status),
			]),
			6 => stock::Value::from(1i64),
			7 => return Err("script error".into()),
			_ => object(&[("status", status), ("headers", headers), ("body", b)]),
		})
	}

	fn byte_context() -> Context {
		let mut m = Module::with_item(["tiny"]).unwrap();
		m.host_function_producer("read", |_: i64| (), reply, BINARY_FIELDS)
			.unwrap();
		m.host_function_with_output("ordinary", || leaf(b"bad"), Certificate::JSON_RESULT)
			.unwrap();
		installed(m)
	}

	#[test]
	fn byte_producer_checks_the_entire_result_before_import() {
		let ctx = byte_context();
		let mut vm = executor(&ctx);
		let mut s = Store::new(Limits::default()).unwrap();
		let read = program(&ctx, "read", 1);
		for mode in 0..=7 {
			let arg = s.root_i64(mode);
			EFFECTS.with(|v| v.set(0));
			let trace = Executor::host_trace_begin();
			let out = run(&mut vm, &read, &mut s, &[&arg], true);
			let steps = trace.finish();
			assert_eq!(EFFECTS.with(Cell::get), 1);
			if matches!(mode, 0 | 7) {
				s.root_release(out.unwrap()).unwrap();
			} else {
				let failure = out.unwrap_err();
				assert_eq!(failure.error.kind, ErrorKind::Host);
				assert!(failure.error.location.is_some());
				assert!(!steps.contains(&"dynamic-build"));
			}
			s.root_release(arg).unwrap();
			empty(&s);
		}
		let ordinary = program(&ctx, "ordinary", 0);
		assert_eq!(
			run(&mut vm, &ordinary, &mut s, &[], false)
				.unwrap_err()
				.error
				.kind,
			ErrorKind::Host
		);
		empty(&s);
	}

	#[test]
	fn byte_producer_validates_each_edge_and_the_outer_tag() {
		use OutputShape as S;
		const CERT: Certificate = Certificate {
			nodes: &[
				S::Result(1, 2),
				S::Fields(&[("a", 3), ("b", 4)]),
				S::Scalar(HostType::String),
				S::Vec(5),
				S::Vec(6),
				S::Bytes,
				S::Union(&[5, 2]),
			],
			root: 0,
		};
		let mut vm = Executor::new().unwrap();
		let mut s = Store::new(Limits::default()).unwrap();
		let bad = stock::Value::new(Err::<stock::Value, _>(leaf(b"bad"))).unwrap();
		for value in [bad, stock::Value::unit(), leaf(b"bad")] {
			assert!(dynamic::producer(&mut vm, &mut s, &value, CERT).is_err());
			empty(&s);
		}
		for valid in [true, false] {
			let shared = list(&[if valid {
				leaf(b"same")
			} else {
				crate::to_value("string").unwrap()
			}]);
			let graph = object(&[("b", shared.clone()), ("a", shared)]);
			let root = stock::Value::new(Ok::<_, stock::Value>(graph)).unwrap();
			let result = dynamic::producer(&mut vm, &mut s, &root, CERT);
			assert_eq!(result.is_ok(), valid);
			if let Ok(value) = result {
				s.release(value).unwrap();
			}
			empty(&s);
		}
	}

	#[test]
	fn byte_producer_failure_restores_the_store_without_repeating_the_call() {
		let ctx = byte_context();
		let read = program(&ctx, "read", 1);
		for partial in [false, true] {
			let mut vm = executor(&ctx);
			let mut s = Store::new(Limits {
				bytes: if partial { 65536 } else { 1 },
				..Limits::default()
			})
			.unwrap();
			let arg = s.root_i64(0);
			EFFECTS.with(|v| v.set(0));
			let trace = Executor::host_trace_begin();
			dynamic::FAIL_SECOND.with(|flag| flag.set(partial));
			let failure = run(&mut vm, &read, &mut s, &[&arg], false).unwrap_err();
			let steps = trace.finish();
			assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
			let at = failure.error.location.unwrap();
			assert_eq!(
				&"pub fn main(a) { tiny::read(a) }"[at.start as usize..at.end as usize],
				"tiny::read(a)"
			);
			assert_eq!(EFFECTS.with(Cell::get), 1);
			assert_eq!(
				steps
					.iter()
					.filter(|&&event| event == "dynamic-node")
					.count(),
				if partial { 2 } else { 0 }
			);
			s.root_release(arg).unwrap();
			empty(&s);
		}
	}
}
