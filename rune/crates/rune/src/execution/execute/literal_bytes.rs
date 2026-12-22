//! The proof-dependent operations share the cold certified call route.
use super::*;

impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn literal_bytes_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		args_start: u32,
		args_len: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		// Both drivers dispatch on the top frame. Its window ends at
		// slots.len(), so checked base-relative accesses also enforce
		// the frame bound without passing more function fields here.
		let dest = base
			.checked_add(out as usize)
			.filter(|&n| n < self.slots.len())
			.ok_or_else(invalid)?;
		use super::super::code::{
			CLONE_LOCAL_BYTES, LOCAL_BYTES_CAPACITY, LOCAL_BYTES_LEN, MATCH_LITERAL_BYTES,
			STRING_INTO_LOCAL_BYTES,
		};
		let result = if id == super::super::code::LOCAL_BYTES_PUSH {
			if args_len != 2 {
				return Err(invalid());
			}
			let start = args_start as usize;
			let pair = function
				.args
				.get(start..)
				.and_then(|args| args.first_chunk::<2>())
				.ok_or_else(invalid)?;
			let read = |slot: u32| {
				base.checked_add(slot as usize)
					.and_then(|index| self.slots.get(index))
					.copied()
					.ok_or_else(invalid)
			};
			store.push_local_byte(read(pair[0])?, read(pair[1])?)?;
			Value::Unit
		} else if matches!(
			id,
			CLONE_LOCAL_BYTES
				| LOCAL_BYTES_LEN
				| MATCH_LITERAL_BYTES
				| LOCAL_BYTES_CAPACITY
				| STRING_INTO_LOCAL_BYTES
		) {
			if id != MATCH_LITERAL_BYTES && args_len != 1 {
				return Err(invalid());
			}
			let arg = *function.args.get(args_start as usize).ok_or_else(invalid)?;
			let index = base.checked_add(arg as usize).ok_or_else(invalid)?;
			let value = *self.slots.get(index).ok_or_else(invalid)?;
			if id == MATCH_LITERAL_BYTES {
				use code::ByteRead;
				let read = code::byte_read_descriptor(&function.args, args_start, args_len)?;
				read.check_output(arg, out)?;
				match read {
					ByteRead::Clear => {
						store.clear_local_bytes(value)?;
						Value::Unit
					}
					ByteRead::Set { key, value: rhs } => {
						let operand = |slot: u32| {
							base.checked_add(slot as usize)
								.and_then(|n| self.slots.get(n))
								.copied()
								.ok_or_else(invalid)
						};
						let key = operand(key)?;
						let rhs = operand(rhs)?;
						// Assignment converts both operands before checking the live length.
						let at = index_value(key)?;
						let integer = IntValue::of(rhs).ok_or_else(invalid)?;
						let byte = u8::try_from(integer.wide()).map_err(|_| {
							error(ErrorKind::IntegerCoercion).with_detail(Detail::Coerce {
								value: integer,
								to: IntTarget::U8,
							})
						})?;
						store.set_local_byte(value, at, byte)?;
						Value::Unit
					}

					ByteRead::Index(key) => {
						let slot = base.checked_add(key as usize).ok_or_else(invalid)?;
						// Key conversion takes precedence even on an empty leaf.
						let at = index_value(*self.slots.get(slot).ok_or_else(invalid)?)?;
						let byte = store.local_bytes(value)?.get(at).copied().ok_or_else(|| {
							error(ErrorKind::Panic).with_detail(Detail::MissingBytesSlice)
						})?;
						Value::U64(u64::from(byte))
					}
					ByteRead::Pattern(words, len) => {
						let bytes = store.local_bytes(value)?;
						Value::Bool(
							bytes.len() == len
								&& bytes
									.iter()
									.copied()
									.eq(words.iter().flat_map(|w| w.to_le_bytes()).take(len)),
						)
					}
					ByteRead::First | ByteRead::Last => {
						let bytes = store.local_bytes(value)?;
						// Copy the byte before admitting the independent Option.
						let end = if matches!(read, ByteRead::First) {
							bytes.first()
						} else {
							bytes.last()
						};
						let payload = end.map(|&byte| Value::U64(u64::from(byte)));
						let result = store.variant(
							super::super::value::Type::Option,
							payload.is_some(),
							payload,
						)?;
						#[cfg(test)]
						store.observe_byte_option(result);
						result
					}
				}
			} else if id == CLONE_LOCAL_BYTES {
				store.clone_local_bytes(value)?
			} else if id == STRING_INTO_LOCAL_BYTES {
				store.string_into_local_bytes(value)?
			} else if id == LOCAL_BYTES_CAPACITY {
				Value::U64(store.local_bytes(value)?.capacity() as u64)
			} else {
				Value::U64(store.local_bytes(value)?.len() as u64)
			}
		} else {
			let (words, length) =
				super::super::code::literal_bytes_descriptor(&function.args, args_start, args_len)?;
			let value = store.materialize_literal_bytes(words, length)?;
			if id == super::super::code::DISCARD_LITERAL_BYTES {
				store.release(value)?;
				Value::Unit
			} else {
				value
			}
		};
		self.put(store, dest, result)
	}
}

/// A certified file invocation whose result stays inside the observer.
pub struct PreparedFileResult<'a>(PreparedInvocation<'a>);

impl Executor {
	/// Prepare only the sealed outer entry. All other ids retain their entry policy.
	#[inline(never)]
	pub fn prepare_file_result<'a>(
		&'a mut self,
		program: &'a Program,
		store: &'a mut Store,
		function: u32,
		args: &'a [&'a Root],
	) -> core::result::Result<PreparedFileResult<'a>, PrepareError> {
		if program.byte_file_main != Some(function) {
			return Err(PrepareError::Refused(super::super::error::Refusal::Entry));
		}
		self.prepare_entry(program, store, function, args, None)
			.map(PreparedFileResult)
	}
}

/// Keeps the file result rooted for the observation, including unwinding.
pub struct FileObservation<'a> {
	store: &'a mut Store,
	root: Option<Root>,
}

impl Drop for FileObservation<'_> {
	fn drop(&mut self) {
		if let Some(root) = self.root.take() {
			let _ = self.store.root_release(root);
		}
	}
}

impl<'a> PreparedFileResult<'a> {
	/// Enter through the same non-generic dispatcher as every other prepared
	/// call. Keep the store borrow after the invocation to release its root.
	#[allow(clippy::result_large_err)]
	pub fn run(self, work: usize) -> core::result::Result<FileObservation<'a>, Failure> {
		let entry = self.0;
		let root = PreparedInvocation {
			store: &mut *entry.store,
			..entry
		}
		.invoke(work)?;
		Ok(FileObservation {
			store: entry.store,
			root: Some(root),
		})
	}

	#[cfg(test)]
	#[allow(clippy::result_large_err)]
	pub(crate) fn run_for_test(
		self,
		work: usize,
		sliced: bool,
	) -> core::result::Result<FileObservation<'a>, Failure> {
		if !sliced {
			return self.run(work);
		}
		self.slice_for_test(work, 0, |_, _| None)
			.map(Option::unwrap)
	}

	#[cfg(test)]
	#[allow(clippy::result_large_err)]
	pub(crate) fn slice_for_test(
		self,
		work: usize,
		target: u32,
		pause: impl FnOnce(usize, bool) -> Option<bool>,
	) -> core::result::Result<Option<FileObservation<'a>>, Failure> {
		let entry = self.0;
		let root = {
			let mut call = PreparedInvocation {
				store: &mut *entry.store,
				..entry
			}
			.start_sliced(work)?;
			let mut first = Some(pause);
			loop {
				match call.resume(core::num::NonZeroUsize::MIN) {
					SliceOutcome::Limited => {
						if let Some(check) = first.take() {
							match check(call.remaining_work(), call.before_call(target)) {
								Some(true) => return Err(call.cancel()),
								Some(false) => return Ok(None),
								None => {}
							}
						}
					}
					SliceOutcome::Complete(root) => break root,
					SliceOutcome::Failed(failure) => return Err(failure),
				}
			}
		};
		Ok(Some(FileObservation {
			store: entry.store,
			root: Some(root),
		}))
	}
}

impl FileObservation<'_> {
	/// Inspect the live result once. Release it before returning, including on error.
	pub fn observe<T>(
		mut self,
		observe: impl FnOnce(super::super::heap::RootView<'_>) -> T,
	) -> Result<T> {
		let result = self
			.store
			.file_view(self.root.as_ref().unwrap())
			.map(observe);
		let released = self.store.root_release(self.root.take().unwrap());
		if let Err(
			super::super::value::ReleaseError::Refused { error, .. }
			| super::super::value::ReleaseError::Failed(error),
		) = released
		{
			return Err(error);
		}
		result
	}
}

impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn byte_method_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let method = crate::function::methods::ByteMethod::from_id(id).ok_or_else(invalid)?;
		if count != method.arity() || out >= function.slots {
			return Err(invalid());
		}
		let destination = base
			.checked_add(out as usize)
			.filter(|&i| i < self.slots.len())
			.ok_or_else(invalid)?;
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let args = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let mut values = [Value::Unit; 2];
		for (value, &slot) in values.iter_mut().zip(args) {
			if slot >= function.slots {
				return Err(invalid());
			}
			*value = *self
				.slots
				.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
		}
		let result = store.byte_method(method, &values[..count as usize])?;
		self.put(store, destination, result)
	}
}
