use core::fmt;

use crate as rune;
use crate::alloc::prelude::*;
use crate::alloc::String;
use crate::hash;
use crate::runtime::{ConstConstructImpl, ConstContext, ConstValue, ConstValueBuf};
use crate::Hash;

use super::FunctionHandler;

/// Static run context visible to the virtual machine.
///
/// This contains:
/// * Declared functions.
/// * Declared instance functions.
/// * Built-in type checks.
#[derive(Default, TryClone)]
pub struct RuntimeContext {
	#[cfg(feature = "execution")]
	pub(crate) bytes: Option<crate::sync::Arc<crate::function::methods::ByteEvidence>>,
	#[cfg(feature = "execution")]
	pub(crate) opaque: crate::function::host::opaque::State,
	#[cfg(feature = "execution")]
	pub(crate) execution_epoch: Option<crate::execution::provenance::Epoch>,
	/// Registered native function handlers.
	functions: hash::Map<FunctionHandler>,
	/// Named constant values
	constants: hash::Map<ConstValueBuf>,
	/// Constant constructors.
	construct: hash::Map<ConstConstructImpl>,
	/// Registered deprecation messages for native functions.
	deprecations: hash::Map<String>,
	#[cfg(feature = "execution")]
	pub(crate) formatting: Option<crate::sync::Arc<crate::function::formatting::Certificate>>,
}

assert_impl!(RuntimeContext: Send + Sync);

impl RuntimeContext {
	#[cfg(feature = "execution")]
	pub(crate) fn opaque_descriptor(
		&self,
		hash: Hash,
	) -> Option<crate::sync::Arc<crate::function::host::opaque::Descriptor>> {
		let registered = self.opaque.types.get(&hash)?;
		let effective = self.function(&registered.witness_key)?;
		effective
			.same_allocation(&registered.witness)
			.then(|| registered.descriptor.clone())
	}
	pub(crate) fn new(
		functions: hash::Map<FunctionHandler>,
		constants: hash::Map<ConstValueBuf>,
		construct: hash::Map<ConstConstructImpl>,
		deprecations: hash::Map<String>,
		#[cfg(feature = "execution")] formatting: Option<
			crate::sync::Arc<crate::function::formatting::Certificate>,
		>,
		#[cfg(feature = "execution")] execution_epoch: Option<crate::execution::provenance::Epoch>,
	) -> Self {
		Self {
			#[cfg(feature = "execution")]
			bytes: None,
			#[cfg(feature = "execution")]
			opaque: Default::default(),
			#[cfg(feature = "execution")]
			execution_epoch,
			functions,
			constants,
			construct,
			deprecations,
			#[cfg(feature = "execution")]
			formatting,
		}
	}

	#[cfg(feature = "execution")]
	pub(crate) fn replace_execution_handler(
		&mut self,
		hash: Hash,
		handler: FunctionHandler,
	) -> crate::alloc::Result<()> {
		if crate::function::methods::ByteEvidence::protects(hash) {
			self.bytes = None;
		}
		self.functions.try_insert(hash, handler)?;
		Ok(())
	}
	/// Lookup the given native function handler in the context.
	#[inline]
	pub fn function(&self, hash: &Hash) -> Option<&FunctionHandler> {
		self.functions.get(hash)
	}

	// Associated calls can use a different key from their item path. Only
	// consult aliases of the very same handler, and only on internal failure.
	#[cfg(feature = "execution")]
	#[cold]
	pub(crate) fn host_call_name(&self, key: Hash, handler: &FunctionHandler) -> Option<&str> {
		let name = |hash| {
			self.constant(&Hash::associated_function(
				hash,
				&super::Protocol::INTO_TYPE_NAME,
			))?
			.as_string()
			.ok()
		};
		name(key).or_else(|| {
			self.functions
				.iter()
				.filter(|(_, f)| f.same_allocation(handler))
				.filter_map(|(hash, _)| name(*hash))
				.min()
		})
	}

	/// Read a constant value.
	#[inline]
	pub fn constant(&self, hash: &Hash) -> Option<&ConstValue> {
		Some(self.constants.get(hash)?)
	}

	/// Read a constant constructor.
	#[inline]
	pub(crate) fn construct(&self, hash: &Hash) -> Option<&ConstConstructImpl> {
		self.construct.get(hash)
	}

	/// Look up the deprecation message associated with a native function, if
	/// the function has been marked as deprecated.
	#[inline]
	pub fn deprecation(&self, hash: &Hash) -> Option<&str> {
		self.deprecations.get(hash).map(String::as_str)
	}
}

impl ConstContext for RuntimeContext {
	#[inline]
	fn get(&self, hash: Hash) -> Option<&ConstConstructImpl> {
		self.construct(&hash)
	}
}

impl fmt::Debug for RuntimeContext {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "RuntimeContext")
	}
}

#[cfg(test)]
static_assertions::assert_impl_all!(RuntimeContext: Send, Sync);
