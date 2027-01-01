//! Store ownership of a native object, without exposing an owning native handle.
use super::parse_number::ParseError;
use super::*;
use crate::execution::value::Root;
use crate::function::host::opaque::Descriptor;
use crate::runtime;
use crate::sync::Arc;

#[derive(Debug)]
#[repr(C)]
pub(super) struct HostValue {
	contents: Contents,
	pub(super) bytes: usize,
}

#[derive(Debug)]
enum Contents {
	Adapter {
		value: Option<runtime::Value>,
		descriptor: Arc<Descriptor>,
	},
	ParseError(ParseError),
	Array(Box<crate::packed_array::Array>),
}

#[cfg(target_pointer_width = "64")]
const _: () = {
	assert!(size_of::<HostValue>() == 32);
	assert!(core::mem::offset_of!(HostValue, bytes) == 24);
};

/// Taking the native payload marks every temporary alias moved before Drop runs.
/// Even a panicking destructor is never called twice by the remaining handle.
pub(crate) fn dispose(value: &runtime::Value) -> Result<()> {
	match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| value.clone().drop())) {
		Ok(Ok(())) => Ok(()),
		Ok(Err(native)) if matches!(native.error().kind(), runtime::VmErrorKind::AccessError { error } if error.is_moved()) => {
			Ok(())
		}
		Ok(Err(_)) => Err(err(ErrorKind::AccessConflict)),
		Err(_) => Err(err(ErrorKind::Host).with_detail(super::super::error::Detail::HostPanicked)),
	}
}

impl HostValue {
	pub(super) fn from_array(array: crate::packed_array::Array) -> Result<Self> {
		let bytes = array
			.capacity_bytes()
			.checked_add(Self::array_overhead())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		Ok(Self {
			contents: Contents::Array(Box::try_new(array).map_err(crate::alloc::Error::from)?),
			bytes,
		})
	}
	pub(super) const fn array_overhead() -> usize {
		size_of::<Self>() + size_of::<crate::packed_array::Array>()
	}
	pub(super) fn array(&self) -> Result<&crate::packed_array::Array> {
		match &self.contents {
			Contents::Array(a) => Ok(a),
			_ => Err(err(ErrorKind::Type)),
		}
	}
	pub(super) fn array_mut(&mut self) -> Result<&mut crate::packed_array::Array> {
		match &mut self.contents {
			Contents::Array(a) => Ok(a),
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(super) fn inert(descriptor: Arc<Descriptor>, bytes: usize) -> Self {
		Self {
			contents: Contents::Adapter {
				value: None,
				descriptor,
			},
			bytes,
		}
	}

	pub(super) fn from_parse_error(error: ParseError) -> Self {
		Self {
			contents: Contents::ParseError(error),
			bytes: size_of::<Self>(),
		}
	}

	pub(super) fn parse_error_mut(&mut self) -> Option<&mut ParseError> {
		match &mut self.contents {
			Contents::ParseError(error) => Some(error),
			Contents::Adapter { .. } | Contents::Array(_) => None,
		}
	}

	#[cold]
	#[inline(never)]
	pub(super) fn is_utf8_error(&self) -> bool {
		matches!(self.parse_error(), Some(ParseError::Utf8 { .. }))
	}

	pub(super) fn parse_error(&self) -> Option<&ParseError> {
		match &self.contents {
			Contents::ParseError(error) => Some(error),
			Contents::Adapter { .. } | Contents::Array(_) => None,
		}
	}

	pub(super) fn dispose(&mut self) -> Result<()> {
		match &mut self.contents {
			Contents::Adapter { value, .. } => match value.take() {
				Some(value) => dispose(&value),
				None => Ok(()),
			},
			Contents::ParseError(_) | Contents::Array(_) => Ok(()),
		}
	}
	pub(super) fn adapter_descriptor(&self) -> Option<&Arc<Descriptor>> {
		match &self.contents {
			Contents::Adapter { descriptor, .. } => Some(descriptor),
			Contents::ParseError(_) | Contents::Array(_) => None,
		}
	}

	pub(super) fn value(&self) -> Result<&runtime::Value> {
		match &self.contents {
			Contents::Adapter { value, .. } => {
				value.as_ref().ok_or_else(|| err(ErrorKind::AccessConflict))
			}
			Contents::ParseError(_) | Contents::Array(_) => Err(err(ErrorKind::Type)),
		}
	}
}

impl Drop for HostValue {
	fn drop(&mut self) {
		// Failed admission/unwinding still destroys the unpublished payload once.
		let _ = self.dispose();
	}
}

impl Store {
	/// Reconcile the retained payload after the wrapper drops its guards,
	/// including on a raised error or panic. Capacity failure is terminal.
	pub(crate) fn remeasure_adapter(&mut self, receiver: Value) -> Result<()> {
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::Type));
		};
		let Payload::Host { value: host, .. } = self.payload(handle)? else {
			return Err(err(ErrorKind::Type));
		};
		let descriptor = host
			.adapter_descriptor()
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		let value = host.value()?;
		let declared = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			descriptor.inspect.call(value)
		}))
		.map_err(|_| err(ErrorKind::Host).with_detail(super::super::error::Detail::HostPanicked))?
		.map_err(|_| err(ErrorKind::Host))?;
		let bytes = declared
			.checked_add(size_of::<HostValue>())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		// Rust has already performed the write. Record its actual retained
		// size even on a terminal capacity error so teardown subtracts it once.
		let total = self
			.bytes
			.checked_sub(self.entry(handle)?.charged_bytes())
			.and_then(|n| n.checked_add(bytes))
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		let entry = self.entry_mut(handle)?;
		let Some(Payload::Host { value: host, .. }) = entry.payload.as_mut() else {
			return Err(err(ErrorKind::InvalidCode));
		};
		host.bytes = bytes;
		entry.set_charged_bytes(bytes);
		self.bytes = total;
		if total > self.limits.bytes {
			return Err(err(ErrorKind::StoreCapacity));
		}
		Ok(())
	}

	/// These protocols have a checked shared receiver, no script callback
	/// and no mutable input apart from the bounded formatter. Dispatch never
	/// borrows an ambient VM, even if the host entered one on this thread.
	pub(super) fn file_protocol(
		&self,
		host: &HostValue,
		protocol: &runtime::Protocol,
	) -> Option<runtime::Function> {
		let files = self.file_protocols.as_ref()?;
		let descriptor = host.adapter_descriptor()?;
		let ty = files.opaque.types.get(&descriptor.hash)?;
		if !Arc::ptr_eq(descriptor, &ty.descriptor) {
			return None;
		}
		let key = crate::Hash::associated_function(descriptor.hash, protocol);
		let handler = files.opaque.file_protocols.get(&key)?;
		Some(runtime::Function::from_handler(handler.clone(), key))
	}

	pub(super) fn shared_protocol<T>(
		&self,
		call: impl FnOnce() -> core::result::Result<T, runtime::VmError>,
	) -> Result<T> {
		std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runtime::without_vm(call)))
			.map_err(|_| {
				err(ErrorKind::Host).with_detail(super::super::error::Detail::HostPanicked)
			})?
			.map_err(|_| err(ErrorKind::Host))
	}

	pub(super) fn adapter_format(
		&self,
		host: &HostValue,
		debug: bool,
		limit: usize,
	) -> Result<Option<String>> {
		let protocol = if debug {
			&runtime::Protocol::DEBUG_FMT
		} else {
			&runtime::Protocol::DISPLAY_FMT
		};
		let Some(handler) = self.file_protocol(host, protocol) else {
			return Ok(None);
		};
		let value = host.value()?.clone();
		let (result, text, exceeded) = self.shared_protocol(|| {
			Ok(runtime::Formatter::bounded(limit, |f| {
				handler.call::<()>((value, f))
			}))
		})?;
		if exceeded {
			return Err(err(ErrorKind::FormatLimit));
		}
		result.map_err(|_| err(ErrorKind::Host))?;
		Ok(Some(text))
	}

	pub(crate) fn host_display(&self, value: Value, limit: usize) -> Result<String> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::Type));
		};
		let Payload::Host { value: host, .. } = self.payload(handle)? else {
			return Err(err(ErrorKind::Type));
		};
		let Contents::Adapter { descriptor, .. } = &host.contents else {
			let limits = super::FormatLimits {
				bytes: limit,
				..Default::default()
			};
			return self.format_value_with_limits(value, false, &limits);
		};
		let native = host.value()?;
		let display = descriptor
			.display
			.as_ref()
			.ok_or_else(|| err(ErrorKind::Type))?;
		let called = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			runtime::Formatter::bounded(limit, |formatter| display.call(native, formatter))
		}));
		let (result, text, exceeded) = called.map_err(|_| {
			err(ErrorKind::Host).with_detail(super::super::error::Detail::HostPanicked)
		})?;
		if exceeded {
			return Err(err(ErrorKind::FormatLimit));
		}
		result.map_err(|_| err(ErrorKind::Host))?;
		Ok(text)
	}
	/// Only the cold typed host output bridge may call this constructor.
	pub(crate) fn host_value(
		&mut self,
		value: &runtime::Value,
		descriptor: Arc<Descriptor>,
	) -> Result<Value> {
		if value.type_hash() != descriptor.hash
			|| value.as_any().and_then(|v| v.owned_ref_count()) != Some(1)
		{
			return Err(err(ErrorKind::InvalidCode));
		}
		// The typed inspector checks native TypeId and holds only a shared guard.
		let declared = descriptor
			.inspect
			.call(value)
			.map_err(|_| err(ErrorKind::Host))?;
		let bytes = declared
			.checked_add(size_of::<HostValue>())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.host_room(bytes, 1)?;
		let nominal = super::super::nominal::intern_fmt(
			descriptor.hash.into_inner(),
			format_args!("{}", descriptor.info),
		)?;
		// Finish every allocation and bookkeeping check with an inert payload.
		// On failure, the caller still owns the native output and can report
		// a destructor panic as secondary rather than losing it in Drop.
		let host = HostValue::inert(descriptor, bytes);
		let payload = Payload::Host {
			tag: Type::Host(nominal),
			value: Box::try_new(host).map_err(crate::alloc::Error::from)?,
		};
		// The sole native constructor activates the side array before admission.
		// Plain allocations therefore need only the store-level mode test.
		self.prepare_host_contents(&payload)?;
		let admitted = self.admit(payload)?;
		let Value::Heap(handle) = admitted else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let entry = self
			.entry_mut(handle)
			.map_err(|_| err(ErrorKind::InvalidCode))?;
		let Some(Payload::Host { value: host, .. }) = entry.payload.as_mut() else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Contents::Adapter { value: owned, .. } = &mut host.contents else {
			return Err(err(ErrorKind::InvalidCode));
		};
		*owned = Some(value.clone());
		#[cfg(feature = "image-effect-controls")]
		super::image_debits::commit(entry.charged_bytes);
		Ok(admitted)
	}

	pub(crate) fn producer_names(&self, value: Value) -> Result<Option<&[Value]>> {
		let Value::Heap(handle) = value else {
			return Ok(None);
		};
		match self.payload(handle)? {
			Payload::List {
				tag: Type::Vec,
				values,
			} => Ok(Some(values)),
			_ => Ok(None),
		}
	}
	/// Store::host_value and Store::variant charge these in addition to
	/// the registered logical payload when a producer returns Ok(native).
	pub(crate) fn producer_wrapper_bytes(&self) -> usize {
		size_of::<HostValue>() + size_of::<Value>()
	}
	/// Alias edges inside the engine retain the Store handle only. After
	/// projection no Rust wrapper may hold another copy of this Any object.
	pub(crate) fn host_input_released(&self, value: Value) -> bool {
		let Value::Heap(h) = value else { return true };
		let Ok(Payload::Host { value: host, .. }) = self.payload(h) else {
			return true;
		};
		host.value()
			.ok()
			.and_then(|v| v.as_any())
			.and_then(|v| v.owned_ref_count())
			== Some(1)
	}

	pub(crate) fn host_snapshot(&self, value: Value) -> Result<runtime::Value> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::Type));
		};
		let Payload::Host { value: host, .. } = self.payload(handle)? else {
			return Err(err(ErrorKind::Type));
		};
		Ok(host.value()?.clone())
	}
}

/// Native identity is meaningful only after the Store owner/generation check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Identity {
	pub(crate) hash: crate::Hash,
	pub(crate) native: Option<core::any::TypeId>,
}
/// What a session knows about a binding before it compiles the next input, and
/// checks again when that input starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Restored {
	pub(crate) host: Option<Identity>,
	/// The struct or enum of a script value, so that the methods a script
	/// declares for it can be found.
	pub(crate) script: Option<crate::Hash>,
}
impl Store {
	pub(crate) fn session_restored(&self, root: &Root) -> Result<Restored> {
		self.session_value_restored(self.import(root)?)
	}
	fn session_value_restored(&self, value: Value) -> Result<Restored> {
		Ok(Restored {
			host: self.session_value_identity(value)?,
			script: self.session_value_script(value)?,
		})
	}
	fn session_value_script(&self, value: Value) -> Result<Option<crate::Hash>> {
		let Value::Heap(handle) = value else {
			return Ok(None);
		};
		let payload = self.entry(handle)?.payload.as_ref();
		let Some(
			Payload::Record {
				tag: Type::Struct(nominal),
				..
			}
			| Payload::List {
				tag: Type::Struct(nominal),
				..
			},
		) = payload
		else {
			return Ok(None);
		};
		// for a variant this is the hash of its enum
		let hash = super::super::nominal::hash_copy(*nominal)
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		Ok(Some(crate::Hash::new(hash)))
	}
	pub(crate) fn session_identity(&self, root: &Root) -> Result<Option<Identity>> {
		self.session_value_identity(self.import(root)?)
	}
	fn session_value_identity(&self, value: Value) -> Result<Option<Identity>> {
		if let Value::Heap(handle) = value {
			let payload = self
				.entry(handle)?
				.payload
				.as_ref()
				.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
			match payload {
				Payload::Host { value: host, .. } => {
					if let Contents::Adapter { descriptor, .. } = &host.contents {
						host.value()?;
						return Ok(Some(Identity {
							hash: descriptor.hash,
							native: Some(descriptor.type_id),
						}));
					}
				}
				Payload::Moved(Type::Host(nominal)) => {
					let hash = crate::Hash::new(
						super::super::nominal::hash_copy(*nominal)
							.ok_or_else(|| err(ErrorKind::InvalidCode))?,
					);
					return Ok(Some(Identity { hash, native: None }));
				}
				Payload::Moved(_) => return Ok(None),
				_ => {}
			}
		}
		// Construction propagates this mark from direct children. No data walk
		// or graph-sized scratch is needed at a session boundary.
		if self.contains_host(value)? {
			return Err(Error::refused(
				super::super::error::Refusal::OpaqueContainer,
			));
		}
		Ok(None)
	}
	pub(crate) fn validate_session_record(
		&self,
		root: &Root,
		expected: &[(String, Restored)],
	) -> Result<()> {
		let Value::Heap(handle) = self.import(root)? else {
			return Err(err(ErrorKind::Type));
		};
		let Payload::Object { fields, .. } = self.payload(handle)? else {
			return Err(err(ErrorKind::Type));
		};
		if fields.len() != expected.len() {
			return Err(Error::refused(super::super::error::Refusal::OpaqueEnvelope));
		}
		for ((name, restored), (key, value)) in expected.iter().zip(fields) {
			if name != key || self.session_value_restored(*value)? != *restored {
				return Err(Error::refused(super::super::error::Refusal::OpaqueEnvelope));
			}
		}
		Ok(())
	}
}

impl Store {
	fn contains_host(&self, value: Value) -> Result<bool> {
		let Value::Heap(handle) = value else {
			return Ok(false);
		};
		self.entry(handle)?;
		Ok(self
			.host_contents
			.as_ref()
			.and_then(|marks| marks.get(handle.slot as usize))
			.copied()
			.unwrap_or(false))
	}
	pub(super) fn plain_host_child(&self, value: Value) -> Result<()> {
		if self.contains_host(value)? {
			return Err(Error::refused(
				super::super::error::Refusal::OpaqueContainer,
			));
		}
		Ok(())
	}
	pub(super) fn prepare_host_contents(&mut self, payload: &Payload) -> Result<bool> {
		let direct = matches!(payload, Payload::Host { value, .. }
			if matches!(value.contents, Contents::Adapter { .. }));
		if self.host_contents.is_none() && !direct {
			return Ok(false);
		}
		let mut marked = direct;
		for child in payload.admission_children() {
			marked |= self.contains_host(child)?;
		}
		let required = self
			.slots
			.len()
			.checked_add(1)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		if self.host_contents.is_none() {
			self.host_contents = Some(Box::try_new(Vec::new()).map_err(crate::alloc::Error::from)?);
		}
		let Some(marks) = &mut self.host_contents else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let additional = required.saturating_sub(marks.len());
		marks.try_reserve(additional)?;
		// The first host allocation realizes the implicit false marks for prior
		// slots. This one-time metadata initialization does not walk payloads.
		while marks.len() < required {
			marks.try_push(false)?;
		}
		Ok(marked)
	}
}
