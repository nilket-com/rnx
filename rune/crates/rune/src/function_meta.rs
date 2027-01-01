use core::marker::PhantomData;

use crate as rune;
use crate::alloc;
use crate::alloc::borrow::Cow;
use crate::alloc::prelude::*;
use crate::compile::context::{AttributeMacroHandler, MacroHandler};
use crate::compile::{self, meta};
use crate::function::{Function, FunctionKind, InstanceFunction};
use crate::item::IntoComponent;
use crate::macros::{MacroContext, TokenStream};
use crate::module::AssociatedKey;
use crate::runtime::{FunctionHandler, MaybeTypeOf, Protocol, TypeInfo, TypeOf};
use crate::{Hash, ItemBuf};

#[cfg(feature = "execution")]
use crate::function::{
	host::{opaque::NativeType, HostScalar},
	Plain, Ref,
};

mod sealed {
	use crate::params::Params;
	use crate::runtime::Protocol;

	pub trait Sealed {}

	impl Sealed for &str {}
	#[cfg(feature = "engine-image")]
	impl Sealed for crate::alloc::String {}
	impl Sealed for &Protocol {}
	impl<T, const N: usize> Sealed for Params<T, N> {}
}

/// Type used to collect and store function metadata through the
/// `#[rune::function]` macro.
///
/// This is the argument type for
/// [`Module::function_meta`][crate::module::Module::function_meta], and is from
/// a public API perspective completely opaque and might change for any release.
///
/// Calling and making use of `FunctionMeta` manually despite this warning might
/// lead to future breakage.
pub type FunctionMeta = fn() -> alloc::Result<FunctionMetaData>;

/// Type used to collect and store function metadata through the
/// `#[rune::macro_]` macro.
///
/// This is the argument type for
/// [`Module::macro_meta`][crate::module::Module::macro_meta], and is from a
/// public API perspective completely opaque and might change for any release.
///
/// Calling and making use of `MacroMeta` manually despite this warning might
/// lead to future breakage.
pub type MacroMeta = fn() -> alloc::Result<MacroMetaData>;

/// Runtime data for a function.
pub struct FunctionData {
	pub(crate) item: ItemBuf,
	pub(crate) handler: FunctionHandler,
	#[cfg(feature = "execution")]
	pub(crate) host: Option<crate::function::host::HostEnrollment>,
	#[cfg(feature = "execution")]
	pub(crate) asynchronous: bool,
	#[cfg(feature = "execution")]
	pub(crate) alternate_host: Option<crate::function::host::AlternateHost>,
	#[cfg(feature = "doc")]
	pub(crate) is_async: bool,
	#[cfg(feature = "doc")]
	pub(crate) args: Option<usize>,
	#[cfg(feature = "doc")]
	pub(crate) argument_types: Box<[meta::DocType]>,
	#[cfg(feature = "doc")]
	pub(crate) return_type: meta::DocType,
}

impl FunctionData {
	pub(crate) fn from_raw(item: ItemBuf, handler: FunctionHandler) -> Self {
		Self {
			item,
			handler,
			#[cfg(feature = "execution")]
			host: None,
			#[cfg(feature = "execution")]
			asynchronous: false,
			#[cfg(feature = "execution")]
			alternate_host: None,
			#[cfg(feature = "doc")]
			is_async: false,
			#[cfg(feature = "doc")]
			args: None,
			#[cfg(feature = "doc")]
			argument_types: Box::default(),
			#[cfg(feature = "doc")]
			return_type: meta::DocType::empty(),
		}
	}

	#[inline]
	pub(crate) fn new<N, F, A, K>(name: N, f: F) -> alloc::Result<Self>
	where
		N: IntoComponent,
		F: Function<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		Ok(Self {
			item: ItemBuf::with_item([name])?,
			handler: FunctionHandler::typed::<F, A, K>(f)?,
			#[cfg(feature = "execution")]
			host: None,
			#[cfg(feature = "execution")]
			asynchronous: K::IS_ASYNC,
			#[cfg(feature = "execution")]
			alternate_host: None,
			#[cfg(feature = "doc")]
			is_async: K::IS_ASYNC,
			#[cfg(feature = "doc")]
			args: Some(F::ARGS),
			#[cfg(feature = "doc")]
			argument_types: A::into_box()?,
			#[cfg(feature = "doc")]
			return_type: F::Return::maybe_type_of()?,
		})
	}
}

/// Runtime data for a macro.
pub struct FunctionMacroData {
	pub(crate) item: ItemBuf,
	pub(crate) handler: MacroHandler,
}

impl FunctionMacroData {
	#[inline]
	pub(crate) fn new<F, N>(name: N, f: F) -> alloc::Result<Self>
	where
		F: 'static
			+ Send
			+ Sync
			+ Fn(&mut MacroContext<'_, '_, '_>, &TokenStream) -> compile::Result<TokenStream>,
		N: IntoIterator<Item: IntoComponent>,
	{
		Ok(Self {
			item: ItemBuf::with_item(name)?,
			handler: MacroHandler::new(f)?,
		})
	}
}

/// Runtime data for an attribute macro.
pub struct AttributeMacroData {
	pub(crate) item: ItemBuf,
	pub(crate) handler: AttributeMacroHandler,
}

impl AttributeMacroData {
	#[inline]
	pub(crate) fn new<F, N>(name: N, f: F) -> alloc::Result<Self>
	where
		F: 'static
			+ Send
			+ Sync
			+ Fn(
				&mut MacroContext<'_, '_, '_>,
				&TokenStream,
				&TokenStream,
			) -> compile::Result<TokenStream>,
		N: IntoIterator<Item: IntoComponent>,
	{
		Ok(Self {
			item: ItemBuf::with_item(name)?,
			handler: AttributeMacroHandler::new(f)?,
		})
	}
}

/// A descriptor for an instance function.
#[derive(Debug, TryClone)]
#[non_exhaustive]
#[doc(hidden)]
pub struct AssociatedName {
	/// The name of the instance function.
	pub kind: meta::AssociatedKind,
	/// Parameters hash.
	pub function_parameters: Hash,
	#[cfg(feature = "doc")]
	pub parameter_types: Vec<Hash>,
}

impl AssociatedName {
	pub(crate) fn index(protocol: &'static Protocol, index: usize) -> Self {
		Self {
			kind: meta::AssociatedKind::IndexFn(protocol, index),
			function_parameters: Hash::EMPTY,
			#[cfg(feature = "doc")]
			parameter_types: Vec::new(),
		}
	}
}

/// Trait used solely to construct an instance function.
pub trait ToInstance: self::sealed::Sealed {
	/// Get information on the naming of the instance function.
	#[doc(hidden)]
	fn to_instance(self) -> alloc::Result<AssociatedName>;
}

/// Trait used to determine what can be used as an instance function name.
pub trait ToFieldFunction: self::sealed::Sealed {
	#[doc(hidden)]
	fn to_field_function(self, protocol: &'static Protocol) -> alloc::Result<AssociatedName>;
}

impl ToInstance for &'static str {
	#[inline]
	fn to_instance(self) -> alloc::Result<AssociatedName> {
		Ok(AssociatedName {
			kind: meta::AssociatedKind::Instance(Cow::Borrowed(self)),
			function_parameters: Hash::EMPTY,
			#[cfg(feature = "doc")]
			parameter_types: Vec::new(),
		})
	}
}

#[cfg(feature = "engine-image")]
impl ToInstance for alloc::String {
	#[inline]
	fn to_instance(self) -> alloc::Result<AssociatedName> {
		Ok(AssociatedName {
			kind: meta::AssociatedKind::Instance(Cow::Owned(self)),
			function_parameters: Hash::EMPTY,
			#[cfg(feature = "doc")]
			parameter_types: Vec::new(),
		})
	}
}

impl ToFieldFunction for &'static str {
	#[inline]
	fn to_field_function(self, protocol: &'static Protocol) -> alloc::Result<AssociatedName> {
		Ok(AssociatedName {
			kind: meta::AssociatedKind::FieldFn(protocol, Cow::Borrowed(self)),
			function_parameters: Hash::EMPTY,
			#[cfg(feature = "doc")]
			parameter_types: Vec::new(),
		})
	}
}

/// The full naming of an associated item.
pub struct Associated {
	/// The name of the associated item.
	pub(crate) name: AssociatedName,
	/// The container the associated item is associated with.
	pub(crate) container: Hash,
	/// Type info for the container the associated item is associated with.
	pub(crate) container_type_info: TypeInfo,
}

impl Associated {
	/// Construct a raw associated name.
	pub fn new(name: AssociatedName, container: Hash, container_type_info: TypeInfo) -> Self {
		Self {
			name,
			container,
			container_type_info,
		}
	}

	/// Construct an associated name from static type information.
	pub fn from_type<T>(name: AssociatedName) -> alloc::Result<Self>
	where
		T: TypeOf,
	{
		Ok(Self {
			name,
			container: T::HASH,
			container_type_info: T::type_info(),
		})
	}

	/// Get unique key for the associated item.
	pub(crate) fn as_key(&self) -> alloc::Result<AssociatedKey> {
		Ok(AssociatedKey {
			type_hash: self.container,
			kind: self.name.kind.try_clone()?,
			parameters: self.name.function_parameters,
		})
	}
}

/// Runtime data for an associated function.
pub struct AssociatedFunctionData {
	pub(crate) associated: Associated,
	pub(crate) handler: FunctionHandler,
	#[cfg(feature = "doc")]
	pub(crate) is_async: bool,
	#[cfg(feature = "doc")]
	pub(crate) args: Option<usize>,
	#[cfg(feature = "doc")]
	pub(crate) argument_types: Box<[meta::DocType]>,
	#[cfg(feature = "doc")]
	pub(crate) return_type: meta::DocType,
}

impl AssociatedFunctionData {
	pub(crate) fn from_raw(associated: Associated, handler: FunctionHandler) -> Self {
		Self {
			associated,
			handler,
			#[cfg(feature = "doc")]
			is_async: false,
			#[cfg(feature = "doc")]
			args: None,
			#[cfg(feature = "doc")]
			argument_types: Box::default(),
			#[cfg(feature = "doc")]
			return_type: meta::DocType::empty(),
		}
	}

	#[inline]
	pub(crate) fn from_function<F, A, K>(associated: Associated, f: F) -> alloc::Result<Self>
	where
		F: Function<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		Ok(Self {
			associated,
			handler: FunctionHandler::typed::<F, A, K>(f)?,
			#[cfg(feature = "doc")]
			is_async: K::IS_ASYNC,
			#[cfg(feature = "doc")]
			args: Some(F::ARGS),
			#[cfg(feature = "doc")]
			argument_types: A::into_box()?,
			#[cfg(feature = "doc")]
			return_type: F::Return::maybe_type_of()?,
		})
	}

	#[inline]
	pub(crate) fn from_instance_function<F, A, K>(name: AssociatedName, f: F) -> alloc::Result<Self>
	where
		F: InstanceFunction<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		Ok(Self {
			associated: Associated::from_type::<F::Instance>(name)?,
			handler: FunctionHandler::instance::<F, A, K>(f)?,
			#[cfg(feature = "doc")]
			is_async: K::IS_ASYNC,
			#[cfg(feature = "doc")]
			args: Some(F::ARGS),
			#[cfg(feature = "doc")]
			argument_types: A::into_box()?,
			#[cfg(feature = "doc")]
			return_type: F::Return::maybe_type_of()?,
		})
	}
}

/// The kind of a `FunctionMeta`.
///
/// Even though this is marked as `pub`, this is private API. If you use this it
/// might cause breakage.
#[doc(hidden)]
pub enum FunctionMetaKind {
	#[doc(hidden)]
	Function(FunctionData),
	#[doc(hidden)]
	AssociatedFunction(AssociatedFunctionData),
	#[cfg(feature = "execution")]
	#[doc(hidden)]
	OpaqueAssociated(Box<OpaqueAssociatedData>),
}

#[cfg(feature = "execution")]
pub(crate) enum OpaqueAssociatedKind {
	FileValue(FileValueKind),
	Factory,
	Method(crate::function::host::HostType),
	ResultMethod(crate::function::host::HostType, NativeType),
}

#[cfg(feature = "execution")]
pub(crate) enum FileValueKind {
	Factory(crate::sync::Arc<crate::function::host::opaque::Descriptor>),
	BoolBuilder,
}

/// Typed enrollment minted alongside the associated handler.
#[cfg(feature = "execution")]
#[doc(hidden)]
pub struct OpaqueAssociatedData {
	pub(crate) data: AssociatedFunctionData,
	pub(crate) native: NativeType,
	pub(crate) kind: OpaqueAssociatedKind,
}

impl FunctionMetaKind {
	#[doc(hidden)]
	#[inline]
	pub fn function<N, F, A, K>(name: N, f: F) -> alloc::Result<FunctionBuilder<N, F, A, K>>
	where
		F: Function<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		Ok(FunctionBuilder::new(name, f))
	}

	#[doc(hidden)]
	#[inline]
	pub fn instance<N, F, A, K>(name: N, f: F) -> alloc::Result<Self>
	where
		N: ToInstance,
		F: InstanceFunction<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		Ok(Self::AssociatedFunction(
			AssociatedFunctionData::from_instance_function(name.to_instance()?, f)?,
		))
	}

	/// Enroll the same shared-receiver handler on both engines, with a closed
	/// scalar success and an owned, nominally checked error.
	///
	/// ```
	/// #[derive(rune::Any)] struct Native;
	/// #[derive(rune::Any)] struct ReadError;
	/// #[rune::function(instance, opaque_result_method)]
	/// fn read(_: &Native) -> Result<i64, ReadError> { Ok(7) }
	/// ```
	///
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[derive(rune::Any)] struct ReadError;
	/// #[rune::function(instance, opaque_result_method)]
	/// fn read(_: Native) -> Result<i64, ReadError> { Ok(7) }
	/// ```
	///
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[derive(rune::Any)] struct ReadError;
	/// #[rune::function(instance, opaque_result_method)]
	/// fn read(_: &mut Native) -> Result<i64, ReadError> { Ok(7) }
	/// ```
	///
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[derive(rune::Any)] struct ReadError;
	/// #[rune::function(instance, opaque_result_method)]
	/// fn read(_: &Native) -> Result<Native, ReadError> { Ok(Native) }
	/// ```
	#[cfg(feature = "execution")]
	pub fn opaque_associated_result_method<T, F, S, E>(
		name: &'static str,
		f: F,
	) -> alloc::Result<Self>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		S: HostScalar + MaybeTypeOf,
		E: crate::Any + MaybeTypeOf,
		F: for<'a> Fn(&'a T) -> Result<S, E>
			+ InstanceFunction<(Ref<T>,), Plain, Return = Result<S, E>>,
		Result<S, E>: MaybeTypeOf,
	{
		let data = AssociatedFunctionData::from_instance_function(name.to_instance()?, f)?;
		Ok(Self::OpaqueAssociated(Box::try_new(
			OpaqueAssociatedData {
				data,
				native: NativeType::of::<T>(),
				kind: OpaqueAssociatedKind::ResultMethod(S::KIND, NativeType::of::<E>()),
			},
		)?))
	}

	#[cfg(feature = "execution")]
	#[doc(hidden)]
	pub fn file_bool_builder<T, F>(name: &'static str, f: F) -> alloc::Result<Self>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: for<'a> Fn(&'a T, bool) -> T + InstanceFunction<(Ref<T>, bool), Plain, Return = T>,
	{
		let data = AssociatedFunctionData::from_instance_function(name.to_instance()?, f)?;
		Ok(Self::OpaqueAssociated(Box::try_new(
			OpaqueAssociatedData {
				data,
				native: NativeType::of::<T>(),
				kind: OpaqueAssociatedKind::FileValue(FileValueKind::BoolBuilder),
			},
		)?))
	}

	/// An associated opaque read must use one shared receiver and return a scalar.
	///
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[rune::function(instance, opaque_method)]
	/// fn read(_: Native) -> i64 { 7 }
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[rune::function(instance, opaque_method)]
	/// fn read(_: &mut Native) -> i64 { 7 }
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[rune::function(instance, opaque_method)]
	/// fn read(_: &Native, value: i64) -> i64 { value }
	/// ```
	#[cfg(feature = "execution")]
	pub fn opaque_associated_method<T, F, R>(name: &'static str, f: F) -> alloc::Result<Self>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: for<'a> Fn(&'a T) -> R + InstanceFunction<(Ref<T>,), Plain, Return = R>,
		R: HostScalar + MaybeTypeOf,
	{
		let data = AssociatedFunctionData::from_instance_function(name.to_instance()?, f)?;
		Ok(Self::OpaqueAssociated(Box::try_new(
			OpaqueAssociatedData {
				data,
				native: NativeType::of::<T>(),
				kind: OpaqueAssociatedKind::Method(R::KIND),
			},
		)?))
	}
}

#[doc(hidden)]
pub struct FunctionBuilder<N, F, A, K> {
	name: N,
	f: F,
	_marker: PhantomData<(A, K)>,
}

#[cfg(feature = "execution")]
impl<F> FunctionBuilder<&'static str, F, (), Plain> {
	#[doc(hidden)]
	pub fn build_file_value_factory<T>(
		self,
		retained: fn(&T) -> usize,
	) -> alloc::Result<FunctionMetaKind>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: Fn() -> T + Function<(), Plain, Return = T>,
	{
		let associated = Associated::from_type::<T>(self.name.to_instance()?)?;
		let data = AssociatedFunctionData::from_function(associated, self.f)?;
		let descriptor = crate::function::host::opaque::Descriptor::new(retained, None)?;
		Ok(FunctionMetaKind::OpaqueAssociated(Box::try_new(
			OpaqueAssociatedData {
				data,
				native: NativeType::of::<T>(),
				kind: OpaqueAssociatedKind::FileValue(FileValueKind::Factory(descriptor)),
			},
		)?))
	}

	/// A static opaque factory must return its own associated type.
	///
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Native;
	/// #[derive(rune::Any)] struct Other;
	/// #[rune::function(free, path = Native::make, opaque_factory)]
	/// fn make() -> Other { Other }
	/// ```
	/// ```compile_fail
	/// use rune::runtime::{Address, Memory, Output, VmResult};
	/// #[derive(rune::Any)] struct Native;
	/// #[rune::function(free, path = Native::make, opaque_factory)]
	/// fn raw(_: &mut dyn Memory, _: Address, _: usize, _: Output) -> VmResult<()> { Ok(()) }
	/// ```
	pub fn build_opaque_associated_factory<T>(self) -> alloc::Result<FunctionMetaKind>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: Fn() -> T + Function<(), Plain, Return = T>,
	{
		let associated = Associated::from_type::<T>(self.name.to_instance()?)?;
		let data = AssociatedFunctionData::from_function(associated, self.f)?;
		Ok(FunctionMetaKind::OpaqueAssociated(Box::try_new(
			OpaqueAssociatedData {
				data,
				native: NativeType::of::<T>(),
				kind: OpaqueAssociatedKind::Factory,
			},
		)?))
	}
}

impl<N, F, A, K> FunctionBuilder<N, F, A, K> {
	pub(crate) fn new(name: N, f: F) -> Self {
		Self {
			name,
			f,
			_marker: PhantomData,
		}
	}
}

impl<N, F, A, K> FunctionBuilder<N, F, A, K>
where
	F: Function<A, K, Return: MaybeTypeOf>,
	A: FunctionArgs,
	K: FunctionKind,
{
	#[doc(hidden)]
	#[inline]
	pub fn build(self) -> alloc::Result<FunctionMetaKind>
	where
		N: IntoComponent,
	{
		Ok(FunctionMetaKind::Function(FunctionData::new(
			self.name, self.f,
		)?))
	}

	#[doc(hidden)]
	#[inline]
	pub fn build_associated<T>(self) -> alloc::Result<FunctionMetaKind>
	where
		N: ToInstance,
		T: TypeOf,
	{
		let associated = Associated::from_type::<T>(self.name.to_instance()?)?;

		Ok(FunctionMetaKind::AssociatedFunction(
			AssociatedFunctionData::from_function(associated, self.f)?,
		))
	}

	#[doc(hidden)]
	#[inline]
	pub fn build_associated_with(
		self,
		container: Hash,
		container_type_info: TypeInfo,
	) -> alloc::Result<FunctionMetaKind>
	where
		N: ToInstance,
	{
		let name = self.name.to_instance()?;
		let associated = Associated::new(name, container, container_type_info);

		Ok(FunctionMetaKind::AssociatedFunction(
			AssociatedFunctionData::from_function(associated, self.f)?,
		))
	}
}

/// The kind of a `FunctionMeta`.
///
/// Even though this is marked as `pub`, this is private API. If you use this it
/// might cause breakage.
#[doc(hidden)]
pub enum MacroMetaKind {
	#[doc(hidden)]
	Function(FunctionMacroData),
	#[doc(hidden)]
	Attribute(AttributeMacroData),
}

impl MacroMetaKind {
	#[doc(hidden)]
	#[inline]
	pub fn function<F, N>(name: N, f: F) -> alloc::Result<Self>
	where
		F: 'static
			+ Send
			+ Sync
			+ Fn(&mut MacroContext<'_, '_, '_>, &TokenStream) -> compile::Result<TokenStream>,
		N: IntoIterator<Item: IntoComponent>,
	{
		Ok(Self::Function(FunctionMacroData::new(name, f)?))
	}

	#[doc(hidden)]
	#[inline]
	pub fn attribute<F, N>(name: N, f: F) -> alloc::Result<Self>
	where
		F: 'static
			+ Send
			+ Sync
			+ Fn(
				&mut MacroContext<'_, '_, '_>,
				&TokenStream,
				&TokenStream,
			) -> compile::Result<TokenStream>,
		N: IntoIterator<Item: IntoComponent>,
	{
		Ok(Self::Attribute(AttributeMacroData::new(name, f)?))
	}
}

/// The data of a `MacroMeta`.
///
/// Even though this is marked as `pub`, this is private API. If you use this it
/// might cause breakage.
#[doc(hidden)]
pub struct MacroMetaData {
	#[doc(hidden)]
	pub kind: MacroMetaKind,
	#[doc(hidden)]
	pub name: &'static str,
	#[doc(hidden)]
	pub docs: &'static [&'static str],
}

/// Function metadata statics.
#[doc(hidden)]
pub struct FunctionMetaStatics {
	#[doc(hidden)]
	pub name: &'static str,
	#[doc(hidden)]
	pub deprecated: Option<&'static str>,
	#[doc(hidden)]
	pub docs: &'static [&'static str],
	#[doc(hidden)]
	pub arguments: &'static [&'static str],
}

/// The data of a `FunctionMeta`.
///
/// Even though this is marked as `pub`, this is private API. If you use this it
/// might cause breakage.
#[doc(hidden)]
pub struct FunctionMetaData {
	#[doc(hidden)]
	pub kind: FunctionMetaKind,
	#[doc(hidden)]
	pub statics: FunctionMetaStatics,
}

/// Trait implement allowing the collection of function argument types.
#[doc(hidden)]
pub trait FunctionArgs {
	#[doc(hidden)]
	fn into_box() -> alloc::Result<Box<[meta::DocType]>>;

	#[doc(hidden)]
	fn len() -> usize;
}

macro_rules! iter_function_args {
    ($count:expr $(, $ty:ident $var:ident $num:expr)*) => {
        impl<$($ty,)*> FunctionArgs for ($($ty,)*)
        where
            $($ty: MaybeTypeOf,)*
        {
            #[inline]
            fn into_box() -> alloc::Result<Box<[meta::DocType]>> {
                try_vec![$(<$ty as MaybeTypeOf>::maybe_type_of()?),*].try_into_boxed_slice()
            }

            #[inline]
            fn len() -> usize {
                $count
            }
        }
    }
}

repeat_macro!(iter_function_args);
#[cfg(all(test, feature = "execution"))]
iter_function_args!(5, A a 0, B b 1, C c 2, D d 3, E e 4);
#[cfg(all(test, feature = "execution"))]
iter_function_args!(6, A a 0, B b 1, C c 2, D d 3, E e 4, F f 5);
#[cfg(all(test, feature = "execution"))]
iter_function_args!(7, A a 0, B b 1, C c 2, D d 3, E e 4, F f 5, G g 6);
