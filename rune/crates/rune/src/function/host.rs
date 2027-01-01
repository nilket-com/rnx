//! Closed, synchronous new-host signatures. Enrollment is a trusted host contract.
#![allow(missing_docs)]
use crate as rune;
use crate::alloc::clone::TryClone;
use crate::function::{Function, Plain, Ref};
use crate::runtime::FunctionHandler;
use crate::Hash;

mod sealed {
	pub trait Argument {}
	pub trait Scalar {}
	pub trait Output {}
	pub trait Arguments {}
	pub trait Callable<A> {}
	pub trait StringCallable<A> {}
	pub trait BinaryCallable<A> {}
	pub trait TreeCallable<A> {}
	pub trait MixedTreeCallable<A> {}
}

// One declaration also generates the exhaustive negative-control inventory.
macro_rules! host_types {
	($($name:ident),* $(,)?) => {
		#[doc(hidden)]
		#[derive(Clone, Copy, Debug, PartialEq, Eq)]
		#[non_exhaustive]
		pub enum HostType { $($name),* }
		impl HostType {
			#[cfg(test)]
			pub(crate) const ALL: &'static [Self] = &[$(Self::$name),*];
		}
	};
}
host_types!(
	Unit,
	Bool,
	I64,
	U64,
	F64,
	Char,
	String,
	OwnedTreeInput,
	OpaqueShared
);
pub(crate) mod awaiting;
pub(crate) mod opaque;
pub(crate) mod owned_output;
pub(crate) mod owned_tree;
pub(crate) mod shared_producer;
pub use awaiting::{without_waiting, AwaitHostFunction, HostWait};
pub use owned_output::{OutputNode, OwnedOutputSource, OwnedTreeOutput};
pub use owned_tree::{OwnedTreeInput, TreeKind, TreeNode};
pub use shared_producer::{ColumnSelection, FloatDtype, NameSelection, SelectionError};
/// Closed scalar/optional/result shapes and two concrete dynamic output certificates.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostOutputKind {
	Scalar(HostType),
	Option(HostType),
	Result(HostType, HostType),
	/// Owned snapshot of the closed builtin dynamic payload graph.
	Dynamic,
	/// Exactly Rust Result<Value, std::string::String>.
	ResultDynamicString,
	/// FILE-only typed frame. The handler's conversion plan describes all slots.
	Direct,
	/// A uniquely owned, explicitly enrolled native object (session entry only).
	OpaqueOwned,
	/// A consuming, closed Result<tree, String> output transport.
	OwnedTree,
	/// A checked producer's Result<native, String>, or a terminal resource limit.
	OpaqueResultString,
	/// The registered shared method returns Result<scalar, enrolled native error>.
	ScalarResultNative(HostType),
}

/// A checked opaque producer reached its input or work ceiling.
/// The execution bridge reports this at the host call site.
#[derive(crate::Any, Debug)]
#[doc(hidden)]
pub struct OpaqueProducerLimit;
/// One node in a static output-shape graph. Every declared node must be importable.
/// Indices refer to nodes in the same certificate; recursive containers describe
/// arbitrarily large finite graphs. A union promises that every alternative is safe.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutputShape {
	Bytes,
	Scalar(HostType),
	Ordering,
	Vec(usize),
	Tuple(&'static [usize]),
	Object(usize),
	Option(usize),
	Result(usize, usize),
	Union(&'static [usize]),
	/// Declare a type outside the closed importer domain. The execution core refuses the call.
	Unsupported(Hash),
	/// Exactly these keys, each with its own value shape.
	Fields(&'static [(&'static str, usize)]),
}

/// A trusted host promise about all outputs, bound to the installed handler.
/// Outputs must be readable, acyclic owned snapshots. Internal DAGs are allowed;
/// externally mutable and cross-call aliases are excluded. A broken promise is a
/// host bug, never a reason to retry execution on stock after effects have occurred.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputCertificate {
	pub nodes: &'static [OutputShape],
	pub root: usize,
}
impl OutputCertificate {
	/// Only the response adapters may return binary bodies and header values.
	pub const WEB_RESPONSE: Self = {
		use OutputShape as S;
		Self {
			nodes: &[
				S::Scalar(HostType::String),
				S::Scalar(HostType::I64),
				S::Bytes,
				S::Union(&[0, 2]),
				S::Vec(3),
				S::Object(4),
				S::Union(&[1, 3, 5]),
				S::Object(6),
				S::Result(7, 0),
			],
			root: 8,
		}
	};
	/// A concrete shared-receiver shape result.
	pub const I64_PAIR: Self = Self {
		nodes: &[
			OutputShape::Tuple(&[1, 1]),
			OutputShape::Scalar(HostType::I64),
		],
		root: 0,
	};
	/// A qualified model's three dimensions.
	pub const I64_TRIPLE: Self = Self {
		nodes: &[
			OutputShape::Tuple(&[1, 1, 1]),
			OutputShape::Scalar(HostType::I64),
		],
		root: 0,
	};
	/// A concrete shared-receiver list of names.
	pub const STRING_LIST: Self = Self {
		nodes: &[OutputShape::Vec(1), OutputShape::Scalar(HostType::String)],
		root: 0,
	};
	// Membership is a least fixed point. A bit can only be added once.
	pub(crate) fn close_unions(self, mut mask: u64) -> u64 {
		loop {
			let before = mask;
			for (i, node) in self.nodes.iter().enumerate() {
				if let OutputShape::Union(arms) = node {
					if arms.iter().any(|&arm| mask & (1 << arm) != 0) {
						mask |= 1 << i;
					}
				}
			}
			if mask == before {
				return mask;
			}
		}
	}

	#[cold]
	fn valid_producer(self) -> bool {
		use OutputShape as S;
		const LIMIT: usize = u64::BITS as usize;
		let nodes = self.nodes;
		let len = nodes.len();
		if len > LIMIT || !nodes.contains(&S::Bytes) {
			return false;
		}
		let Some(S::Result(_, err)) = nodes.get(self.root) else {
			return false;
		};
		if nodes.get(*err) != Some(&S::Scalar(HostType::String)) {
			return false;
		}
		let mut concrete = 0;
		for (i, shape) in nodes.iter().enumerate() {
			let valid = match *shape {
				S::Unsupported(_)
				| S::Scalar(HostType::OwnedTreeInput | HostType::OpaqueShared) => false,
				S::Scalar(_) | S::Ordering | S::Bytes => true,
				S::Vec(n) | S::Object(n) | S::Option(n) => n < len,
				S::Tuple(items) | S::Union(items) => {
					items.len() <= LIMIT && items.iter().all(|&n| n < len)
				}
				S::Result(ok, err) => ok < len && err < len,
				S::Fields(fields) => {
					fields.len() <= LIMIT
						&& fields.iter().enumerate().all(|(j, &(key, n))| {
							n < len
								&& key.len() <= LIMIT
								&& !fields[..j].iter().any(|&(other, _)| key == other)
						})
				}
			};
			if !valid {
				return false;
			}
			if !matches!(shape, S::Union(_)) {
				concrete |= 1 << i;
			}
		}
		// Even an unused union must have a path to a non-union node.
		self.close_unions(concrete).count_ones() as usize == len
	}

	fn importable(self) -> bool {
		let valid = |i: usize| i < self.nodes.len();
		valid(self.root)
			&& self.nodes.iter().all(|node| match node {
				OutputShape::Scalar(HostType::OwnedTreeInput | HostType::OpaqueShared) => false,
				OutputShape::Scalar(_) | OutputShape::Ordering => true,
				OutputShape::Vec(i) | OutputShape::Object(i) | OutputShape::Option(i) => valid(*i),
				OutputShape::Tuple(items) => items.iter().all(|i| valid(*i)),
				OutputShape::Union(items) => !items.is_empty() && items.iter().all(|i| valid(*i)),
				OutputShape::Result(ok, err) => valid(*ok) && valid(*err),
				OutputShape::Bytes | OutputShape::Unsupported(_) | OutputShape::Fields(_) => false,
			})
	}
	fn certifies(self, output: HostOutputKind) -> bool {
		if !self.importable() {
			return false;
		}
		match output {
			HostOutputKind::Dynamic => true,
			HostOutputKind::ResultDynamicString => {
				matches!(self.nodes[self.root], OutputShape::Result(_, err) if self.nodes[err] == OutputShape::Scalar(HostType::String))
			}
			_ => false,
		}
	}

	/// JSON trees wrapped in Rust `Result<Value, String>`.
	pub const JSON_RESULT: Self = Self {
		nodes: &[
			OutputShape::Result(1, 7),
			OutputShape::Union(&[2, 3, 4, 5, 6, 7, 8, 9]),
			OutputShape::Scalar(HostType::Unit),
			OutputShape::Scalar(HostType::Bool),
			OutputShape::Scalar(HostType::I64),
			OutputShape::Scalar(HostType::U64),
			OutputShape::Scalar(HostType::F64),
			OutputShape::Scalar(HostType::String),
			OutputShape::Vec(1),
			OutputShape::Object(1),
		],
		root: 0,
	};
}

#[derive(Clone, Copy)]
pub(crate) struct HostEnrollment {
	pub(crate) signature: HostSignature,
	pub(crate) certificate: Option<OutputCertificate>,
}
impl TryClone for HostEnrollment {
	fn try_clone(&self) -> crate::alloc::Result<Self> {
		Ok(*self)
	}
}
impl HostEnrollment {
	pub(crate) fn admitted(self) -> bool {
		if !self.signature.valid() {
			return false;
		}
		if matches!(
			self.signature.output,
			HostOutputKind::Scalar(HostType::OpaqueShared)
				| HostOutputKind::Option(HostType::OpaqueShared)
				| HostOutputKind::Result(HostType::OpaqueShared, _)
				| HostOutputKind::Result(_, HostType::OpaqueShared)
		) {
			return false;
		}
		if matches!(
			self.signature.output,
			HostOutputKind::Scalar(HostType::OwnedTreeInput)
				| HostOutputKind::Option(HostType::OwnedTreeInput)
				| HostOutputKind::Result(HostType::OwnedTreeInput, _)
				| HostOutputKind::Result(_, HostType::OwnedTreeInput)
		) {
			return false;
		}

		match self.signature.output {
			HostOutputKind::Dynamic | HostOutputKind::ResultDynamicString => self
				.certificate
				.is_some_and(|c| c.certifies(self.signature.output)),
			_ => self.certificate.is_none(),
		}
	}
}

/// Immutable signature created only by the sealed typed API.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostSignature {
	pub(crate) arity: u8,
	pub(crate) arguments: [HostType; 4],
	pub(crate) output: HostOutputKind,
}
impl TryClone for HostSignature {
	fn try_clone(&self) -> crate::alloc::Result<Self> {
		Ok(*self)
	}
}
impl HostSignature {
	pub(crate) fn file_method_argument(self) -> Option<HostType> {
		use HostType::{Bool, OpaqueShared, OwnedTreeInput, Unit};
		match (self.arity, self.arguments, self.output) {
			(2, [OpaqueShared, Bool, Unit, Unit], HostOutputKind::OpaqueOwned) => Some(Bool),
			(
				2,
				[OpaqueShared, arg @ (OpaqueShared | OwnedTreeInput), Unit, Unit],
				HostOutputKind::OpaqueResultString,
			) => Some(arg),
			_ => None,
		}
	}
	pub(crate) fn shared_producer(self) -> bool {
		use HostType::{OpaqueShared, OwnedTreeInput, String, Unit};
		self.output == HostOutputKind::OpaqueResultString
			&& matches!(
				(self.arity, self.arguments),
				(1, [OpaqueShared, Unit, Unit, Unit])
					| (2, [OpaqueShared, OpaqueShared | OwnedTreeInput, Unit, Unit])
					| (3, [OpaqueShared, OwnedTreeInput, String, Unit])
			)
	}

	pub(crate) fn valid(self) -> bool {
		if self.output == HostOutputKind::Direct {
			return self.arity <= 7 && self.arguments == [HostType::Unit; 4];
		}
		self.arity <= 4
			&& match self.output {
				HostOutputKind::ScalarResultNative(ok) => {
					self.arity == 1
						&& self.arguments[0] == HostType::OpaqueShared
						&& !matches!(ok, HostType::OpaqueShared | HostType::OwnedTreeInput)
				}
				_ => true,
			}
			&& (self.output != HostOutputKind::OpaqueOwned
				|| self.arity == 0
				|| self.file_method_argument() == Some(HostType::Bool))
			&& (self.output != HostOutputKind::OpaqueResultString
				|| self.shared_producer()
				|| (self.arity == 1
					&& matches!(
						self.arguments[0],
						HostType::String | HostType::OwnedTreeInput
					))
				|| (self.arity == 2
					&& matches!(
						self.arguments[..2],
						[HostType::String, HostType::OwnedTreeInput]
							| [HostType::OwnedTreeInput, HostType::String]
					)))
			&& (self.output != HostOutputKind::OwnedTree
				|| (self.arity == 1 && self.arguments[0] == HostType::String))
			&& (!self.arguments.contains(&HostType::OpaqueShared)
				|| self.shared_producer()
				|| self.file_method_argument() == Some(HostType::Bool)
				|| (self.arity == 1 && self.arguments[0] == HostType::OpaqueShared))
			&& self.arguments[self.arity as usize..]
				.iter()
				.all(|kind| *kind == HostType::Unit)
	}
}

/// Sealed argument marker. Owned strings and mutable/reference aggregate inputs are excluded.
#[doc(hidden)]
pub trait HostArgument: sealed::Argument {
	type Rust<'a>;
	const KIND: HostType;
}
/// Sealed scalar return type.
#[doc(hidden)]
pub trait HostScalar: sealed::Scalar {
	const KIND: HostType;
}
/// Sealed return signature; dynamic payloads require an explicit output certificate.
/// Runtime-error returns and script Result returns cannot be interchanged.
/// ```
/// fn aborting<F: rune::host::HostFunction<(), Return = Result<String, rune::runtime::VmError>>>(_: F) {}
/// aborting(|| -> Result<String, rune::runtime::VmError> { Ok(String::new()) });
/// ```
/// ```compile_fail,E0271
/// fn aborting<F: rune::host::HostFunction<(), Return = Result<String, rune::runtime::VmError>>>(_: F) {}
/// aborting(|| -> Result<String, String> { Ok(String::new()) });
/// ```
/// ```
/// fn script<F: rune::host::HostFunction<(), Return = Result<String, String>>>(_: F) {}
/// script(|| -> Result<String, String> { Ok(String::new()) });
/// ```
/// ```compile_fail,E0271
/// fn script<F: rune::host::HostFunction<(), Return = Result<String, String>>>(_: F) {}
/// script(|| -> Result<String, rune::runtime::VmError> { Ok(String::new()) });
/// ```
#[doc(hidden)]
pub trait HostOutput: sealed::Output {
	const SHAPE: HostOutputKind;
}
/// Sealed tuple of zero through four argument markers.
#[doc(hidden)]
pub trait HostArguments: sealed::Arguments {
	const ARITY: u8;
	const TYPES: [HostType; 4];
}
/// A Rust Fn with the closed synchronous signature; doc metadata cannot certify one.
#[doc(hidden)]
pub trait HostFunction<A>: Function<A, Plain> + sealed::Callable<A> {
	fn signature() -> HostSignature;
}

macro_rules! scalar {
	($rust:ty, $kind:ident) => {
		impl sealed::Scalar for $rust {}
		impl HostScalar for $rust {
			const KIND: HostType = HostType::$kind;
		}
		impl sealed::Output for $rust {}
		impl HostOutput for $rust {
			const SHAPE: HostOutputKind = HostOutputKind::Scalar(HostType::$kind);
		}
	};
}
macro_rules! argument {
	($rust:ty, $kind:ident) => {
		impl sealed::Argument for $rust {}
		impl HostArgument for $rust {
			type Rust<'a> = $rust;
			const KIND: HostType = HostType::$kind;
		}
	};
}
scalar!((), Unit);
scalar!(bool, Bool);
scalar!(i64, I64);
scalar!(u64, U64);
scalar!(f64, F64);
scalar!(char, Char);
scalar!(std::string::String, String);
argument!((), Unit);
argument!(bool, Bool);
argument!(i64, I64);
argument!(u64, U64);
argument!(f64, F64);
argument!(char, Char);
impl sealed::Argument for Ref<str> {}
impl HostArgument for Ref<str> {
	type Rust<'a> = &'a str;
	const KIND: HostType = HostType::String;
}
impl<T: HostScalar> sealed::Output for Option<T> {}
impl<T: HostScalar> HostOutput for Option<T> {
	const SHAPE: HostOutputKind = HostOutputKind::Option(T::KIND);
}
impl<T: HostScalar, E: HostScalar> sealed::Output for Result<T, E> {}
impl<T: HostScalar, E: HostScalar> HostOutput for Result<T, E> {
	const SHAPE: HostOutputKind = HostOutputKind::Result(T::KIND, E::KIND);
}

// IntoReturn stops the call on VmError; only the successful scalar is imported.
impl<T: HostScalar> sealed::Output for Result<T, crate::runtime::VmError> {}
impl<T: HostScalar> HostOutput for Result<T, crate::runtime::VmError> {
	const SHAPE: HostOutputKind = HostOutputKind::Scalar(T::KIND);
}

// ADR0275: terminal conversion errors remain distinct from calendar Result errors.
impl sealed::Output for Result<Result<i64, std::string::String>, crate::runtime::VmError> {}
impl HostOutput for Result<Result<i64, std::string::String>, crate::runtime::VmError> {
	const SHAPE: HostOutputKind = HostOutputKind::Result(HostType::I64, HostType::String);
}

impl sealed::Output
	for Result<Result<crate::runtime::Value, std::string::String>, crate::runtime::VmError>
{
}
impl HostOutput
	for Result<Result<crate::runtime::Value, std::string::String>, crate::runtime::VmError>
{
	const SHAPE: HostOutputKind = HostOutputKind::ResultDynamicString;
}

// These concrete certificates deliberately do not implement HostScalar.
impl sealed::Output for crate::runtime::Value {}
impl HostOutput for crate::runtime::Value {
	const SHAPE: HostOutputKind = HostOutputKind::Dynamic;
}
impl sealed::Output for Result<crate::runtime::Value, std::string::String> {}
impl HostOutput for Result<crate::runtime::Value, std::string::String> {
	const SHAPE: HostOutputKind = HostOutputKind::ResultDynamicString;
}

impl sealed::Output for OwnedTreeOutput {}
impl HostOutput for OwnedTreeOutput {
	const SHAPE: HostOutputKind = HostOutputKind::OwnedTree;
}
impl sealed::Output for Result<OwnedTreeOutput, crate::runtime::VmError> {}
impl HostOutput for Result<OwnedTreeOutput, crate::runtime::VmError> {
	const SHAPE: HostOutputKind = HostOutputKind::OwnedTree;
}

// Concrete owned trees use the existing transactional importer, and still require
// an explicit output certificate at registration. No blanket ToValue admission.
impl sealed::Output for std::vec::Vec<std::string::String> {}
impl HostOutput for std::vec::Vec<std::string::String> {
	const SHAPE: HostOutputKind = HostOutputKind::Dynamic;
}
// An image provider can reject a malformed callback response before returning
// a certified tuple. A VM error is terminal; it adds no script Result layer.
#[cfg(feature = "engine-image")]
mod image_outputs {
	use super::*;

	impl sealed::Output for Result<(i64, i64, i64), crate::runtime::VmError> {}
	impl HostOutput for Result<(i64, i64, i64), crate::runtime::VmError> {
		const SHAPE: HostOutputKind = <(i64, i64, i64) as HostOutput>::SHAPE;
	}
	impl sealed::Output for Result<(i64, i64), crate::runtime::VmError> {}
	impl HostOutput for Result<(i64, i64), crate::runtime::VmError> {
		const SHAPE: HostOutputKind = <(i64, i64) as HostOutput>::SHAPE;
	}
	impl sealed::Output for Result<std::vec::Vec<std::string::String>, crate::runtime::VmError> {}
	impl HostOutput for Result<std::vec::Vec<std::string::String>, crate::runtime::VmError> {
		const SHAPE: HostOutputKind = <std::vec::Vec<std::string::String> as HostOutput>::SHAPE;
	}
}
impl sealed::Output for (i64, i64, i64) {}
impl HostOutput for (i64, i64, i64) {
	const SHAPE: HostOutputKind = HostOutputKind::Dynamic;
}
impl sealed::Output for (i64, i64) {}
impl HostOutput for (i64, i64) {
	const SHAPE: HostOutputKind = HostOutputKind::Dynamic;
}
impl sealed::Output for Result<std::vec::Vec<std::string::String>, std::string::String> {}
impl HostOutput for Result<std::vec::Vec<std::string::String>, std::string::String> {
	const SHAPE: HostOutputKind = HostOutputKind::Dynamic;
}
impl sealed::Output for Result<Option<std::string::String>, std::string::String> {}
impl HostOutput for Result<Option<std::string::String>, std::string::String> {
	const SHAPE: HostOutputKind = HostOutputKind::Dynamic;
}

macro_rules! arguments {
	($n:expr; $($a:ident : $index:expr),*) => {
		impl<$($a: HostArgument),*> sealed::Arguments for ($($a,)*) {}
		impl<$($a: HostArgument),*> HostArguments for ($($a,)*) {
			const ARITY: u8 = $n;
			const TYPES: [HostType; 4] = {
				let mut types = [HostType::Unit; 4];
				$(types[$index] = $a::KIND;)*
				types
			};
		}
		impl<F, R, $($a: HostArgument),*> sealed::Callable<($($a,)*)> for F
		where F: for<'a> Fn($($a::Rust<'a>),*) -> R + Function<($($a,)*), Plain, Return = R>, R: HostOutput {}
	};
}
impl sealed::Arguments for () {}
impl HostArguments for () {
	const ARITY: u8 = 0;
	const TYPES: [HostType; 4] = [HostType::Unit; 4];
}
impl<F, R> sealed::Callable<()> for F
where
	F: Fn() -> R + Function<(), Plain, Return = R>,
	R: HostOutput,
{
}
arguments!(1; A:0);
arguments!(2; A:0,B:1);
arguments!(3; A:0,B:1,C:2);
arguments!(4; A:0,B:1,C:2,D:3);
impl<F, A> HostFunction<A> for F
where
	F: Function<A, Plain> + sealed::Callable<A>,
	A: HostArguments,
	F::Return: HostOutput,
{
	fn signature() -> HostSignature {
		HostSignature {
			arity: A::ARITY,
			arguments: A::TYPES,
			output: F::Return::SHAPE,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum InputPolicy {
	Ordinary,
	TextLast,
	BytesLast,
	TreeBytes,
	ObjectFirst,
	WebLast,
	WebTree,
	Producer,
	ProducerTree,
	/// File-only vector of integer dimensions and a borrowed dtype.
	FileShape,
	/// The original synchronous adapter wrapper, selected only at FILE sealing.
	TypedFile,
}
/// Largest flat dimension vector admitted by a checked shape constructor.
#[doc(hidden)]
pub const FILE_SHAPE_RANK: usize = 6;

impl InputPolicy {
	pub(crate) fn producer(self) -> bool {
		matches!(self, Self::Producer | Self::ProducerTree)
	}
	pub(crate) fn tree(self) -> bool {
		matches!(
			self,
			Self::TreeBytes | Self::ObjectFirst | Self::WebTree | Self::ProducerTree
		)
	}
	pub(crate) fn web(self) -> bool {
		matches!(self, Self::WebLast | Self::WebTree)
	}
}
/// Certificate retains the allocation of the installed handler, never a code-address token.
#[derive(Clone)]
pub(crate) struct HostBinding {
	/// Permissions are part of the installed handler identity.
	pub(crate) policy: InputPolicy,
	pub(crate) hash: Hash,
	pub(crate) handler: FunctionHandler,
	pub(crate) signature: HostSignature,
	pub(crate) certificate: Option<OutputCertificate>,
	/// Drives what a call starts. Without it, a call gives its result.
	pub(crate) wait: Option<HostWait>,
}
impl TryClone for HostBinding {
	fn try_clone(&self) -> crate::alloc::Result<Self> {
		Ok(self.clone())
	}
}
#[cfg(target_pointer_width = "64")]
const _: () = {
	assert!(core::mem::size_of::<HostSignature>() == 7);
	assert!(core::mem::size_of::<HostBinding>() == 64);
};
impl HostBinding {
	pub(crate) fn same(&self, other: &Self) -> bool {
		self.hash == other.hash
			&& self.policy == other.policy
			&& self.signature == other.signature
			&& self.certificate == other.certificate
			&& self.handler.same_allocation(&other.handler)
	}
}

#[cfg(test)]
mod tests;

/// Owned text or a payload-free rejection, for a final dynamic input only.
/// This deliberately does not implement HostArgument: it cannot appear in an
/// ordinary signature or before another argument.
#[doc(hidden)]
pub struct StringOrRejected(Option<crate::alloc::String>);
impl StringOrRejected {
	pub fn as_str(&self) -> Option<&str> {
		self.0.as_deref()
	}
}
impl crate::runtime::FromValue for StringOrRejected {
	fn from_value(value: crate::runtime::Value) -> Result<Self, crate::runtime::RuntimeError> {
		if value.type_hash() != <crate::alloc::String as crate::runtime::TypeHash>::HASH {
			return Ok(Self(None));
		}
		// A real string must be readable and copied successfully. Neither access
		// nor allocation failure is a wrong-type rejection.
		let text = value.borrow_string_ref()?;
		Ok(Self(Some(crate::alloc::String::try_from(&*text)?)))
	}
}
impl crate::runtime::MaybeTypeOf for StringOrRejected {
	fn maybe_type_of() -> crate::alloc::Result<crate::compile::meta::DocType> {
		<crate::runtime::Value as crate::runtime::MaybeTypeOf>::maybe_type_of()
	}
}
/// Only a final argument can opt into binary input. The adapter owns
/// the scratch value for the entire call, including its read lease.
#[doc(hidden)]
pub enum TextOrBytes {
	Text(crate::alloc::String),
	Binary(crate::runtime::Ref<crate::runtime::Bytes>),
	Rejected,
}
impl TextOrBytes {
	pub fn as_bytes(&self) -> Option<&[u8]> {
		match self {
			Self::Text(s) => Some(s.as_bytes()),
			Self::Binary(b) => Some(b.as_slice()),
			Self::Rejected => None,
		}
	}
}
impl crate::runtime::FromValue for TextOrBytes {
	fn from_value(value: crate::runtime::Value) -> Result<Self, crate::runtime::RuntimeError> {
		if value.type_hash() == <crate::runtime::Bytes as crate::runtime::TypeHash>::HASH {
			return Ok(Self::Binary(value.into_ref()?));
		}
		Ok(match StringOrRejected::from_value(value)?.0 {
			Some(s) => Self::Text(s),
			None => Self::Rejected,
		})
	}
}
impl crate::runtime::MaybeTypeOf for TextOrBytes {
	fn maybe_type_of() -> crate::alloc::Result<crate::compile::meta::DocType> {
		<crate::runtime::Value as crate::runtime::MaybeTypeOf>::maybe_type_of()
	}
}
#[doc(hidden)]
pub trait BinaryInputFunction<A>: Function<A, Plain> + sealed::BinaryCallable<A> {
	fn binary_signature() -> HostSignature;
}
macro_rules! binary_input {
 (($($arg:ty,)*),($($rust:ty,)*), $n:expr, $first:ident, $second:ident) => {
 impl<F,R> sealed::BinaryCallable<($($arg,)*TextOrBytes,)> for F where
 F:Fn($($rust,)*TextOrBytes)->R+Function<($($arg,)*TextOrBytes,),Plain,Return=R>,R:HostOutput{}
 impl<F,R> BinaryInputFunction<($($arg,)*TextOrBytes,)> for F where
 F:Fn($($rust,)*TextOrBytes)->R+Function<($($arg,)*TextOrBytes,),Plain,Return=R>,R:HostOutput{
 fn binary_signature()->HostSignature {HostSignature{arity:$n,arguments:[HostType::$first,HostType::$second,HostType::Unit,HostType::Unit],output:R::SHAPE}}
 }
 };
}
binary_input!((), (), 1, String, Unit);
binary_input!((Ref<str>,), (&str,), 2, String, String);
binary_input!((i64,), (i64,), 2, I64, String);

/// Sealed supported arrangements: one final rejection-bearing argument.
#[doc(hidden)]
pub trait StringInputFunction<A>: Function<A, Plain> + sealed::StringCallable<A> {
	fn string_signature() -> HostSignature;
}
impl<F, R> sealed::StringCallable<(StringOrRejected,)> for F
where
	F: Fn(StringOrRejected) -> R + Function<(StringOrRejected,), Plain, Return = R>,
	R: HostOutput,
{
}
impl<F, R> StringInputFunction<(StringOrRejected,)> for F
where
	F: Fn(StringOrRejected) -> R + Function<(StringOrRejected,), Plain, Return = R>,
	R: HostOutput,
{
	fn string_signature() -> HostSignature {
		HostSignature {
			arity: 1,
			arguments: [
				HostType::String,
				HostType::Unit,
				HostType::Unit,
				HostType::Unit,
			],
			output: R::SHAPE,
		}
	}
}
impl<F, R> sealed::StringCallable<(Ref<str>, StringOrRejected)> for F
where
	F: Fn(&str, StringOrRejected) -> R + Function<(Ref<str>, StringOrRejected), Plain, Return = R>,
	R: HostOutput,
{
}
impl<F, R> StringInputFunction<(Ref<str>, StringOrRejected)> for F
where
	F: Fn(&str, StringOrRejected) -> R + Function<(Ref<str>, StringOrRejected), Plain, Return = R>,
	R: HostOutput,
{
	fn string_signature() -> HostSignature {
		HostSignature {
			arity: 2,
			arguments: [
				HostType::String,
				HostType::String,
				HostType::Unit,
				HostType::Unit,
			],
			output: R::SHAPE,
		}
	}
}

impl<F, R> sealed::StringCallable<(i64, StringOrRejected)> for F
where
	F: Fn(i64, StringOrRejected) -> R + Function<(i64, StringOrRejected), Plain, Return = R>,
	R: HostOutput,
{
}
impl<F, R> StringInputFunction<(i64, StringOrRejected)> for F
where
	F: Fn(i64, StringOrRejected) -> R + Function<(i64, StringOrRejected), Plain, Return = R>,
	R: HostOutput,
{
	fn string_signature() -> HostSignature {
		HostSignature {
			arity: 2,
			arguments: [
				HostType::I64,
				HostType::String,
				HostType::Unit,
				HostType::Unit,
			],
			output: R::SHAPE,
		}
	}
}

#[derive(Clone)]
pub(crate) struct AlternateHost {
	pub policy: InputPolicy,
	pub handler: FunctionHandler,
	pub enrollment: HostEnrollment,
	pub wait: Option<HostWait>,
}
impl AlternateHost {
	pub(crate) fn admitted(&self) -> bool {
		use HostType::{OwnedTreeInput, String, I64};
		let e = self.enrollment;
		let s = e.signature;
		if self.policy.producer() {
			return s.valid()
				&& !s.arguments.contains(&HostType::OpaqueShared)
				&& self.policy.tree() == s.arguments.contains(&OwnedTreeInput)
				&& matches!(
					(self.wait.is_some(), s.output),
					(false, HostOutputKind::ResultDynamicString) | (true, HostOutputKind::Dynamic)
				)
				&& e.certificate.is_some_and(OutputCertificate::valid_producer);
		}
		if !self.policy.web() {
			return e.admitted();
		}
		s.valid()
			&& self.wait.is_none()
			&& s.output == HostOutputKind::ResultDynamicString
			&& e.certificate == Some(OutputCertificate::WEB_RESPONSE)
			&& matches!(
				(self.policy, &s.arguments[..s.arity as usize]),
				(InputPolicy::WebLast, [I64, String])
					| (
						InputPolicy::WebTree,
						[I64, OwnedTreeInput, String, OwnedTreeInput]
					)
			)
	}
}
impl TryClone for AlternateHost {
	fn try_clone(&self) -> crate::alloc::Result<Self> {
		Ok(self.clone())
	}
}
#[derive(Clone)]
pub(crate) struct InstalledAlternate {
	pub original: FunctionHandler,
	pub binding: HostBinding,
}
impl TryClone for InstalledAlternate {
	fn try_clone(&self) -> crate::alloc::Result<Self> {
		Ok(self.clone())
	}
}

/// An execution-only snapshot. Legacy RuntimeContext cannot be passed in its place.
/// The compiling twin differs only in the runtime supplied to the setter.
/// ```
/// let c = rune::Context::new();
/// let mut e = rune::execution::execute::Executor::new().unwrap();
/// e.set_host_runtime(Some(c.execution_runtime().unwrap())).unwrap();
/// ```
/// ```compile_fail,E0308
/// let c = rune::Context::new();
/// let mut e = rune::execution::execute::Executor::new().unwrap();
/// e.set_host_runtime(Some(rune::sync::Arc::try_new(c.runtime().unwrap()).unwrap())).unwrap();
/// ```
#[derive(Clone)]
#[doc(hidden)]
pub struct ExecutionRuntime {
	pub(crate) inner: crate::sync::Arc<crate::runtime::RuntimeContext>,
}

/// Sealed one-argument owned input enrollment; not an ordinary HostArgument.
#[doc(hidden)]
pub trait TreeInputFunction<A>: Function<A, Plain> + sealed::TreeCallable<A> {
	fn tree_signature() -> HostSignature;
}
impl<F, R> sealed::TreeCallable<(OwnedTreeInput,)> for F
where
	F: Fn(OwnedTreeInput) -> R + Function<(OwnedTreeInput,), Plain, Return = R>,
	R: HostOutput,
{
}
impl<F, R> TreeInputFunction<(OwnedTreeInput,)> for F
where
	F: Fn(OwnedTreeInput) -> R + Function<(OwnedTreeInput,), Plain, Return = R>,
	R: HostOutput,
{
	fn tree_signature() -> HostSignature {
		HostSignature {
			arity: 1,
			arguments: [
				HostType::OwnedTreeInput,
				HostType::Unit,
				HostType::Unit,
				HostType::Unit,
			],
			output: R::SHAPE,
		}
	}
}

/// The three mixed-position signatures; the single-input API stays separate.
#[doc(hidden)]
pub trait MixedTreeInputFunction<A>: TreeInputFunction<A> + sealed::MixedTreeCallable<A> {}

// ADR0275: only the three reviewed mixed positions, not a general HostArgument.
macro_rules! mixed_tree_signature {
	(($($arg:ty),*), ($($rust:ty),*), [$($kind:expr),*], $n:expr) => {
		impl<F, R> sealed::MixedTreeCallable<($($arg,)*)> for F where
			F: Fn($($rust),*) -> R + Function<($($arg,)*), Plain, Return = R>, R: HostOutput {}
		impl<F, R> MixedTreeInputFunction<($($arg,)*)> for F where
			F: Fn($($rust),*) -> R + Function<($($arg,)*), Plain, Return = R>, R: HostOutput {}
		impl<F, R> sealed::TreeCallable<($($arg,)*)> for F where
			F: Fn($($rust),*) -> R + Function<($($arg,)*), Plain, Return = R>, R: HostOutput {}
		impl<F, R> TreeInputFunction<($($arg,)*)> for F where
			F: Fn($($rust),*) -> R + Function<($($arg,)*), Plain, Return = R>, R: HostOutput
		{
			fn tree_signature() -> HostSignature {
				HostSignature { arity: $n, arguments: [$($kind),*], output: R::SHAPE }
			}
		}
	};
}
mixed_tree_signature!(
	(Ref<str>, OwnedTreeInput, OwnedTreeInput),
	(&str, OwnedTreeInput, OwnedTreeInput),
	[
		HostType::String,
		HostType::OwnedTreeInput,
		HostType::OwnedTreeInput,
		HostType::Unit
	],
	3
);
mixed_tree_signature!(
	(OwnedTreeInput, Ref<str>),
	(OwnedTreeInput, &str),
	[
		HostType::OwnedTreeInput,
		HostType::String,
		HostType::Unit,
		HostType::Unit
	],
	2
);
mixed_tree_signature!(
	(i64, OwnedTreeInput, Ref<str>, OwnedTreeInput),
	(i64, OwnedTreeInput, &str, OwnedTreeInput),
	[
		HostType::I64,
		HostType::OwnedTreeInput,
		HostType::String,
		HostType::OwnedTreeInput
	],
	4
);

#[cfg(test)]
mod string_input_controls {
	use super::*;
	use crate::{FromValue, Value};
	#[test]
	fn string_input_rejection_does_not_borrow_payload_and_string_errors_propagate() {
		let value = crate::to_value(crate::runtime::Vec::new()).unwrap();
		let guard = value.borrow_mut::<crate::runtime::Vec>().unwrap();
		assert!(StringOrRejected::from_value(value.clone())
			.unwrap()
			.as_str()
			.is_none());
		drop(guard);
		let value = crate::to_value("text").unwrap();
		let guard = value.borrow_mut::<crate::alloc::String>().unwrap();
		assert!(StringOrRejected::from_value(value.clone()).is_err());
		drop(guard);
		let owned = StringOrRejected::from_value(value.clone()).unwrap();
		assert_eq!(owned.as_str(), Some("text"));
		value.borrow_mut::<crate::alloc::String>().unwrap().clear();
		assert_eq!(owned.as_str(), Some("text"));
		assert!(StringOrRejected::from_value(Value::from(42i64))
			.unwrap()
			.as_str()
			.is_none());
	}
	#[test]
	fn string_input_installation_failure_and_invalid_output_do_not_admit() {
		let mut c = crate::Context::new();
		let mut m = crate::Module::with_item(["x"]).unwrap();
		m.function("f", |_: Value| 0i64).build().unwrap();
		c.install(m).unwrap();
		let mut m = crate::Module::with_item(["x"]).unwrap();
		m.host_function_string_input("f", |_: Value| 0i64, |_: StringOrRejected| 1i64, None)
			.unwrap();
		assert!(c.install(m).is_err());
		assert!(c.host(Hash::type_hash(["x", "f"])).is_none());
		let mut m = crate::Module::with_item(["y"]).unwrap();
		m.host_function_string_input(
			"f",
			|_: Value| Value::from(()),
			|_: StringOrRejected| Value::from(()),
			None,
		)
		.unwrap();
		c.install(m).unwrap();
		assert!(c.host(Hash::type_hash(["y", "f"])).is_none());
	}
}

#[cfg(test)]
mod mixed_tests;
