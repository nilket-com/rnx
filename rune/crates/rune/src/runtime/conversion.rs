//! Evidence from the conversion implementations, before handler erasure.
//!
//! None of this grants permission to execute a function. Even a known
//! conversion can run arbitrary user code. The FILE binder must separately
//! validate the registration, type policy, effects and selected handler.

use core::any::TypeId;
use core::marker::PhantomData;

use crate::function::{Function, InstanceFunction};
use crate::Hash;

/// One conversion step. References are promoted constants, so deeply nested
/// types need no registry allocation. Unknown implementations fail closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[doc(hidden)]
#[non_exhaustive]
pub enum Conversion {
	Unknown,
	Unit,
	Scalar(TypeId),
	Text,
	CopyText,
	Value,
	// Owned Rust handles can escape the wrapper. They do not have the
	// lifetime of a generated &T or &mut T conversion guard.
	Ref(&'static Self),
	Mut(&'static Self),
	Shared(&'static Self),
	// Includes builtins such as Bytes, Object and Function. Classify against
	// the local type registry before considering adapter types.
	Any(Hash, TypeId),
	Option(&'static Self),
	Result(&'static Self, &'static Self),
	Tuple(&'static [Self]),
	Vector(&'static Self),
}

impl Conversion {
	/// Visit every scalar or object in a static conversion tree. This is
	/// bounded by the registered Rust type, never by script data.
	#[cfg(feature = "execution")]
	pub(crate) fn leaves(self, check: &impl Fn(Self) -> bool) -> bool {
		match self {
			Self::Option(a) | Self::Vector(a) => a.leaves(check),
			Self::Result(a, b) => a.leaves(check) && b.leaves(check),
			Self::Tuple(items) => items.iter().all(|v| v.leaves(check)),
			leaf => check(leaf),
		}
	}

	#[cfg(feature = "execution")]
	pub(crate) fn is_bytes(self) -> bool {
		self == Self::any::<crate::runtime::Bytes>()
	}

	/// The graph must carry nested native inputs for all of these conversions.
	#[cfg(feature = "execution")]
	pub(crate) fn dynamic_input(self) -> bool {
		matches!(
			self,
			Self::Value
				| Self::Option(Self::Value)
				| Self::Vector(Self::Value)
				| Self::Option(Self::Tuple([Self::Value, Self::Value]))
		)
	}

	#[cfg(feature = "execution")]
	pub(crate) fn contains_native(self) -> bool {
		!self.leaves(&|v| !matches!(v, Self::Any(..)))
	}

	#[doc(hidden)]
	pub const fn any<T: crate::Any>() -> Self {
		Self::Any(T::HASH, TypeId::of::<T>())
	}
}

/// An error in a script Result is data. A raised error leaves the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[doc(hidden)]
#[non_exhaustive]
pub enum Return {
	Unknown,
	Value(Conversion),
	Raise(Conversion),
}

#[cfg(feature = "execution")]
impl Return {
	/// The payload that can reach the destination after a successful call.
	/// A raised VM error bypasses the destination. An inner Result does not.
	pub(crate) fn success(&self) -> Option<&Conversion> {
		match self {
			Self::Unknown => None,
			Self::Value(c) | Self::Raise(c) => Some(c),
		}
	}
}

/// Modes refer to the outer Rust parameter. FromValue can itself borrow,
/// consume a container or delegate to arbitrary code.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
	FromValue(Conversion),
	Shared(Conversion),
	Exclusive(Conversion),
}

#[doc(hidden)]
#[derive(Debug, PartialEq, Eq)]
pub struct Call {
	pub arguments: &'static [Parameter],
	pub output: Return,
	/// Async Rust wrapper. A plain wrapper can also return a Future as Any.
	pub asynchronous: bool,
}

// The vtable keeps the metadata paired with its exact handler across clones,
// associated aliases and context substitutions. Raw handlers have no plan.
pub(super) trait Provider {
	#[cfg(any(feature = "direct-host", all(test, feature = "execution")))]
	const CALL: Option<&'static Call>;
}

impl Provider for () {
	#[cfg(any(feature = "direct-host", all(test, feature = "execution")))]
	const CALL: Option<&'static Call> = None;
}

struct Typed<F, A, K>(PhantomData<fn() -> (F, A, K)>);
struct Instance<F, A, K>(PhantomData<fn() -> (F, A, K)>);

impl<F: Function<A, K>, A, K> Provider for Typed<F, A, K> {
	#[cfg(any(feature = "direct-host", all(test, feature = "execution")))]
	const CALL: Option<&'static Call> = F::__RUNE_CALL;
}

impl<F: InstanceFunction<A, K>, A, K> Provider for Instance<F, A, K> {
	#[cfg(any(feature = "direct-host", all(test, feature = "execution")))]
	const CALL: Option<&'static Call> = F::__RUNE_CALL;
}

impl super::FunctionHandler {
	pub(crate) fn typed<F: Function<A, K>, A, K>(f: F) -> crate::alloc::Result<Self> {
		Self::new_with::<_, Typed<F, A, K>>(move |memory, addr, args, out| {
			f.call(memory, addr, args, out)
		})
	}

	pub(crate) fn instance<F: InstanceFunction<A, K>, A, K>(f: F) -> crate::alloc::Result<Self> {
		Self::new_with::<_, Instance<F, A, K>>(move |memory, addr, args, out| {
			f.call(memory, addr, args, out)
		})
	}

	#[cfg(feature = "execution")]
	pub(crate) fn static_predicate(&self) -> bool {
		self.conversion().is_some_and(|p| {
			!p.asynchronous
				&& p.arguments.is_empty()
				&& p.output == Return::Value(Conversion::Scalar(TypeId::of::<bool>()))
		})
	}

	#[cfg(feature = "execution")]
	pub(crate) fn conversion(&self) -> Option<&'static Call> {
		// An installed image cannot use the direct adapter's Rust handler.
		// Keep even the pointer to its plan out of stock vtables.
		#[cfg(any(test, feature = "direct-host"))]
		{
			self.vtable.metadata
		}
		#[cfg(not(any(test, feature = "direct-host")))]
		{
			None
		}
	}
}

#[cfg(all(test, feature = "execution"))]
mod tests {
	use super::*;
	use crate as rune;
	use crate::function::{Mut, Plain, Ref};
	use crate::runtime::{FunctionHandler, Value, VmError};

	#[derive(crate::Any)]
	#[rune(item = ::bridge)]
	struct Buffer;

	#[test]
	fn instance_keeps_conversion_order_and_both_result_channels() {
		let handler = FunctionHandler::instance::<_, (Mut<Buffer>, Ref<str>, Option<i64>), Plain>(
			|_: &mut Buffer, _: &str, _: Option<i64>| -> Result<_, VmError> {
				Ok(Result::<_, std::string::String>::Ok((Buffer, Some(0i64))))
			},
		)
		.unwrap();
		let cloned = handler.clone();
		drop(handler);
		let call = cloned.conversion().unwrap();
		const NUMBER: Conversion = Conversion::Scalar(TypeId::of::<i64>());
		assert_eq!(
			call.arguments,
			&[
				Parameter::Exclusive(Conversion::any::<Buffer>()),
				Parameter::Shared(Conversion::Text),
				Parameter::FromValue(Conversion::Option(&NUMBER)),
			]
		);
		let Return::Raise(Conversion::Result(ok, err)) = call.output else {
			panic!("lost the raised error or the script result");
		};
		assert_eq!(*err, Conversion::Text);
		let Conversion::Tuple(fields) = *ok else {
			panic!()
		};
		assert_eq!(fields[0], Conversion::any::<Buffer>());
		assert!(matches!(fields[1], Conversion::Option(v) if *v == NUMBER));
		assert!(!call.asynchronous);
	}

	#[test]
	fn owned_guards_and_handles_are_distinct_from_a_take() {
		use crate::runtime::{FromValue, Mut, Ref, Shared, ToValue};
		const BUFFER: Conversion = Conversion::any::<Buffer>();
		assert_eq!(<Buffer as FromValue>::__RUNE_FROM, BUFFER);
		assert_eq!(
			<Ref<Buffer> as FromValue>::__RUNE_FROM,
			Conversion::Ref(&BUFFER)
		);
		assert_eq!(
			<Mut<Buffer> as FromValue>::__RUNE_FROM,
			Conversion::Mut(&BUFFER)
		);
		assert_eq!(
			<Shared<Buffer> as FromValue>::__RUNE_FROM,
			Conversion::Shared(&BUFFER)
		);
		assert_eq!(
			<Shared<Buffer> as ToValue>::__RUNE_TO,
			Conversion::Shared(&BUFFER)
		);
	}

	#[test]
	fn context_selects_its_own_conversions_without_changing_enrollment() {
		use crate::host::{without_waiting, HostType, OutputCertificate, OutputShape};
		let mut context = crate::Context::new();
		let mut module = crate::Module::with_crate("bridge").unwrap();
		module.function("plain", |v: Value| v).build().unwrap();
		module
			.host_function_await(
				"wait",
				|n: i64| async move { n },
				|n: i64| async move { Ok(Value::from(n)) },
				OutputCertificate {
					nodes: &[OutputShape::Scalar(HostType::I64)],
					root: 0,
				},
				without_waiting,
			)
			.unwrap();
		context.install(module).unwrap();
		let plain = crate::Hash::type_hash(crate::item!(::bridge::plain));
		let wait = crate::Hash::type_hash(crate::item!(::bridge::wait));
		let runtime = context.runtime().unwrap();
		let actual = runtime.function(&plain).unwrap().conversion().unwrap();
		assert_eq!(actual.arguments, &[Parameter::FromValue(Conversion::Value)]);
		assert!(context.host(plain).is_none());
		let original = runtime.function(&wait).unwrap().conversion().unwrap();
		let execution = context.execution_runtime().unwrap();
		let replacement = execution
			.inner
			.function(&wait)
			.unwrap()
			.conversion()
			.unwrap();
		assert!(original.asynchronous && replacement.asynchronous);
		assert_eq!(
			original.output,
			Return::Value(Conversion::Scalar(TypeId::of::<i64>()))
		);
		assert_eq!(replacement.output, Return::Raise(Conversion::Value));
		let raw = FunctionHandler::new(|_, _, _, _| Ok(())).unwrap();
		assert!(raw.conversion().is_none());
	}
}
