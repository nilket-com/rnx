//! Explicit native-type enrollment. All erased casts use the existing Any TypeId guard.
use crate as rune;
use crate::alloc;
use crate::runtime::{AnyTypeInfo, Formatter, Value, VmError};
use crate::sync::Arc;
use crate::{Any, Hash};

pub(crate) const DISPLAY: &str = "__opaque_display";
pub(crate) fn display_hash(hash: Hash) -> Hash {
	Hash::associated_function(hash, Hash::ident(DISPLAY))
}

pub(crate) fn reserved(hash: Hash) -> bool {
	use crate::TypeHash;
	crate::function::methods::RECEIVERS.contains(&hash)
		|| hash == <()>::HASH
		|| [
			crate::runtime::Bytes::HASH,
			crate::modules::collections::HashMap::HASH,
			crate::modules::collections::HashSet::HASH,
			crate::modules::collections::VecDeque::HASH,
		]
		.contains(&hash)
}

crate::declare_dyn_fn! {
	struct InspectVTable;
	pub(crate) struct Inspect {
		fn call(value: &Value) -> Result<usize, VmError>;
	}
}
crate::declare_dyn_fn! {
	struct DisplayVTable;
	pub(crate) struct Display {
		fn call(value: &Value, formatter: &mut Formatter) -> Result<(), VmError>;
	}
}

/// Immutable authority retained with every imported host payload.
pub(crate) struct Descriptor {
	pub(crate) hash: Hash,
	pub(crate) type_id: core::any::TypeId,
	pub(crate) info: AnyTypeInfo,
	/// Set only for direct producers whose reachable result is inline.
	pub(crate) inline: Option<usize>,
	pub(crate) inspect: Inspect,
	pub(crate) display: Option<Display>,
}

type Render<T> = fn(&T, &mut Formatter) -> Result<(), VmError>;

impl Descriptor {
	pub(crate) fn new<T: Any>(
		bytes: fn(&T) -> usize,
		display: Option<Render<T>>,
	) -> alloc::Result<Arc<Self>> {
		Arc::try_new(Self {
			hash: T::HASH,
			type_id: core::any::TypeId::of::<T>(),
			info: T::ANY_TYPE_INFO,
			inline: None,
			inspect: Inspect::new(move |value| Ok(bytes(&*value.borrow_ref::<T>()?)))?,
			display: display
				.map(|display| {
					Display::new(move |value, formatter| {
						display(&*value.borrow_ref::<T>()?, formatter)
					})
				})
				.transpose()?,
		})
	}
}

impl core::fmt::Debug for Descriptor {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		f.debug_struct("HostValueDescriptor")
			.field("hash", &self.hash)
			.finish()
	}
}

#[derive(Clone)]
pub(crate) struct Registration {
	pub(crate) descriptor: Arc<Descriptor>,
	pub(crate) witness_key: Hash,
	pub(crate) witness: crate::runtime::FunctionHandler,
}
impl crate::alloc::clone::TryClone for Registration {
	fn try_clone(&self) -> alloc::Result<Self> {
		Ok(self.clone())
	}
}

#[derive(Default, crate::alloc::prelude::TryClone)]
pub(crate) struct State {
	/// Opt-in to late receiver selection in a sealed file only.
	pub(crate) file_protocols: crate::hash::Map<crate::runtime::FunctionHandler>,
	pub(crate) file_dispatch: bool,
	pub(crate) types: crate::hash::Map<Registration>,
	pub(crate) factories: crate::hash::Map<NativeType>,
	pub(crate) methods: crate::hash::Map<NativeType>,
	/// Native argument for a qualified constructor or a file method borrowing a second native.
	pub(crate) producer_inputs: crate::hash::Map<NativeType>,
	pub(crate) producer_outputs: crate::hash::Map<NativeType>,
	pub(crate) file_unary: crate::hash::Map<crate::runtime::FunctionHandler>,
	pub(crate) method_errors: crate::hash::Map<NativeType>,
}

#[derive(Clone, Copy, crate::alloc::prelude::TryClone)]
#[try_clone(copy)]
pub(crate) struct NativeType {
	pub(crate) hash: Hash,
	pub(crate) id: core::any::TypeId,
	pub(crate) info: AnyTypeInfo,
}
impl NativeType {
	/// A scalar read grants no native result storage or mutation rights.
	/// Check the original handler at registration and again at FILE selection.
	#[cfg(feature = "execution")]
	pub(crate) fn scalar_read(&self, handler: &crate::runtime::FunctionHandler) -> bool {
		use crate::runtime::conversion::{Conversion, Parameter, Return};
		use core::any::TypeId;
		let Some(plan) = handler.conversion() else {
			return false;
		};
		!plan.asynchronous
			&& plan.arguments == [Parameter::Shared(Conversion::Any(self.hash, self.id))]
			&& matches!(plan.output, Return::Value(Conversion::Scalar(id))
				if id == TypeId::of::<bool>() || id == TypeId::of::<i64>())
	}

	pub(crate) fn of<T: Any>() -> Self {
		Self {
			hash: T::HASH,
			id: core::any::TypeId::of::<T>(),
			info: T::ANY_TYPE_INFO,
		}
	}
}
impl State {
	#[cfg(feature = "execution")]
	pub(crate) fn native(&self, c: crate::runtime::conversion::Conversion) -> Option<NativeType> {
		let crate::runtime::conversion::Conversion::Any(hash, id) = c else {
			return None;
		};
		let d = &self.types.get(&hash)?.descriptor;
		(d.type_id == id).then_some(NativeType {
			hash,
			id,
			info: d.info,
		})
	}

	// A factory's witness may be inside a container or on the error branch.
	// Calls without a native output rely on the installed reader instead.
	// The binder checks every native leaf independently.
	#[cfg(all(feature = "execution", any(test, feature = "direct-host")))]
	pub(crate) fn output_witness(
		&self,
		c: crate::runtime::conversion::Conversion,
	) -> Option<NativeType> {
		use crate::runtime::conversion::Conversion as C;
		match c {
			C::Option(inner) | C::Vector(inner) => self.output_witness(*inner),
			C::Result(ok, err) => self
				.output_witness(*ok)
				.or_else(|| self.output_witness(*err)),
			C::Tuple(items) => items.iter().find_map(|item| self.output_witness(*item)),
			leaf => self.native(leaf),
		}
	}

	// The adapter opts in once, after registering any stricter handlers. The
	// same closed conversion grammar is checked again at FILE selection.
	#[cfg(feature = "execution")]
	pub(crate) fn typed_call(
		&self,
		handler: &crate::runtime::FunctionHandler,
	) -> Option<&'static crate::runtime::conversion::Call> {
		Self::checked_call(handler, |c| self.native(c).is_some())
	}

	/// During group enrollment a producer can name a type supplied by a
	/// different module. This declaration is only a candidate. Sealing and
	/// execution both require the installed descriptor and exact TypeId.
	#[cfg(all(feature = "execution", any(test, feature = "direct-host")))]
	pub(crate) fn group_call(
		&self,
		handler: &crate::runtime::FunctionHandler,
	) -> Option<&'static crate::runtime::conversion::Call> {
		Self::checked_call(handler, |c| {
			let crate::runtime::conversion::Conversion::Any(hash, id) = c else {
				return false;
			};
			if self.types.contains_key(&hash) {
				return self.native(c).is_some();
			}
			!reserved(hash)
				&& self
					.producer_inputs
					.values()
					.chain(self.producer_outputs.values())
					.any(|ty| ty.hash == hash && ty.id == id)
		})
	}

	#[cfg(feature = "execution")]
	fn checked_call(
		handler: &crate::runtime::FunctionHandler,
		native: impl Fn(crate::runtime::conversion::Conversion) -> bool,
	) -> Option<&'static crate::runtime::conversion::Call> {
		use crate::runtime::conversion::{Conversion as C, Parameter as P};
		let plain = |v| matches!(v, C::Unit | C::Text | C::CopyText | C::Scalar(_));
		let plan = handler.conversion()?;
		if plan.asynchronous || plan.arguments.len() > 7 {
			return None;
		}
		for p in plan.arguments {
			match *p {
				P::FromValue(c) if c.leaves(&plain) || native(c) => (),
				P::FromValue(c) if c.dynamic_input() => (),
				P::Shared(C::Text) => (),
				// The wrapper acquires each guard in parameter order. The
				// graph preserves identity and remeasures every live owner.
				P::Shared(c) | P::Exclusive(c) if native(c) => (),
				_ => return None,
			}
		}
		let output = *plan.output.success()?;
		// Dynamic success payloads are owned data graphs. Keep them in one
		// conversion so shared descendants and external owners are audited.
		// A byte result is a distinct, statically declared buffer, never a
		// general grant for bytes buried inside a dynamic response.
		let valid = match output {
			C::Result(C::Value | C::Vector(C::Value), C::Text) => true,
			C::Result(ok, err) if ok.is_bytes() => plain(*err) || native(*err),
			_ => output.leaves(&|v| plain(v) || native(v)),
		};
		valid.then_some(plan)
	}
	pub(crate) fn validate(&self) -> Result<(), crate::ContextError> {
		for (key, output) in &self.producer_outputs {
			if self.methods.get(key).is_some_and(|r| r.hash == output.hash)
				&& !self.file_unary.contains_key(key)
				&& !self.producer_inputs.contains_key(key)
			{
				return Err(crate::ContextError::InternalAlreadyPresent {
					name: "missing or inconsistent unary producer descriptor",
				});
			}
		}
		for key in self.file_unary.keys() {
			let receiver = self.methods.get(key);
			let output = self.producer_outputs.get(key);
			if !matches!((receiver, output), (Some(r), Some(o)) if r.hash == o.hash && r.id == o.id)
				|| self.factories.contains_key(key)
				|| self.producer_inputs.contains_key(key)
				|| self.method_errors.contains_key(key)
			{
				return Err(crate::ContextError::InternalAlreadyPresent {
					name: "conflicting unary producer descriptor",
				});
			}
		}
		for (hash, registered) in &self.types {
			if reserved(*hash) {
				return Err(crate::ContextError::OpaqueBuiltin {
					info: registered.descriptor.info.into(),
				});
			}
		}
		for native in self
			.factories
			.values()
			.chain(self.methods.values())
			.chain(self.method_errors.values())
			.chain(
				self.producer_inputs
					.values()
					.filter(|ty| self.types.contains_key(&ty.hash)),
			)
			// A standalone embedder may install the producer's module without
			// the optional output module. Admission requires a checked display
			// for that output, and every later installation revalidates the pair.
			.chain(
				self.producer_outputs
					.values()
					.filter(|ty| self.types.contains_key(&ty.hash)),
			) {
			let registered = self.types.get(&native.hash);
			if !registered.is_some_and(|r| r.descriptor.type_id == native.id) {
				return Err(crate::ContextError::OpaqueType {
					declared: native.info.into(),
					registered: registered.map(|r| r.descriptor.info.into()),
				});
			}
		}
		Ok(())
	}
	pub(crate) fn merged(&self, other: &Self) -> Result<Self, crate::ContextError> {
		use crate::alloc::clone::TryClone;
		let mut next = self.try_clone()?;
		for (key, handler) in &other.file_protocols {
			next.file_protocols.try_insert(*key, handler.clone())?;
		}
		next.file_dispatch |= other.file_dispatch;
		for (hash, value) in &other.types {
			if let Some(old) = self
				.types
				.get(hash)
				.filter(|old| old.descriptor.type_id != value.descriptor.type_id)
			{
				return Err(crate::ContextError::OpaqueType {
					declared: value.descriptor.info.into(),
					registered: Some(old.descriptor.info.into()),
				});
			}
			next.types.try_insert(*hash, value.clone())?;
		}
		for (hash, value) in &other.factories {
			next.factories.try_insert(*hash, *value)?;
		}
		for (hash, value) in &other.methods {
			next.methods.try_insert(*hash, *value)?;
		}
		for (hash, value) in &other.producer_inputs {
			next.producer_inputs.try_insert(*hash, *value)?;
		}
		for (hash, value) in &other.producer_outputs {
			next.producer_outputs.try_insert(*hash, *value)?;
		}
		for (hash, handler) in &other.file_unary {
			if next
				.file_unary
				.try_insert(*hash, handler.clone())?
				.is_some()
			{
				return Err(crate::ContextError::InternalAlreadyPresent {
					name: "duplicate unary producer descriptor",
				});
			}
		}
		for (hash, value) in &other.method_errors {
			next.method_errors.try_insert(*hash, *value)?;
		}
		Ok(next)
	}
}
