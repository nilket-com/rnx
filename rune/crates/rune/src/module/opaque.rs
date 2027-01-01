//! Typed native-object enrollment. Mutable and consuming calls require a sealed FILE.
use super::*;
use crate::function::host::opaque::{Descriptor, NativeType, Registration};
use crate::function::host::{
	HostEnrollment, HostOutput, HostOutputKind, HostSignature, HostType, OutputCertificate,
};
use crate::function::Ref;
use crate::function_meta::{
	AssociatedFunctionData, FileValueKind, OpaqueAssociatedData, OpaqueAssociatedKind,
};
use crate::runtime::{Formatter, Value};

#[cfg(any(test, feature = "direct-host"))]
impl Module {
	/// Supply the fixed box cost for a registered adapter type without
	/// replacing an existing inspector. A module witness also covers types
	/// which have no methods and occur only as results or arguments.
	#[doc(hidden)]
	pub fn file_group_type<T: crate::Any>(&mut self) -> Result<(), ContextError> {
		let invalid = || ContextError::InternalAlreadyPresent {
			name: "invalid FILE adapter type",
		};
		let ty = NativeType::of::<T>();
		if !self.types_hash.contains_key(&ty.hash)
			|| crate::function::host::opaque::reserved(ty.hash)
		{
			return Err(invalid());
		}
		if let Some(reg) = self.opaque.types.get(&ty.hash) {
			return (reg.descriptor.type_id == ty.id)
				.then_some(())
				.ok_or_else(invalid);
		}
		let (witness_key, witness) = self
			.associated
			.iter()
			.find_map(|a| {
				let ModuleAssociatedKind::Function(f) = &a.kind else {
					return None;
				};
				(a.name.function_parameters == Hash::EMPTY)
					.then(|| (a.name.kind.hash(a.container), f.handler.clone()))
			})
			.or_else(|| {
				self.items.iter().find_map(|i| {
					let ModuleItemKind::Function(f) = &i.kind else {
						return None;
					};
					Some((i.hash, f.handler.clone()))
				})
			})
			.ok_or_else(invalid)?;
		let descriptor = Descriptor::new::<T>(
			|_| crate::runtime::AnyObj::owned_allocation_bytes::<T>(),
			None,
		)?;
		self.opaque.types.try_insert(
			ty.hash,
			Registration {
				descriptor,
				witness_key,
				witness,
			},
		)?;
		Ok(())
	}

	/// Finalize a trusted synchronous adapter group. Checked replacements
	/// always win. Only opt in adapters whose wrappers extract native data
	/// without storing Rune values, mutating temporary containers or byte
	/// buffers, or invoking script code (including via protocols). This
	/// also applies to fields. Dynamic return values must be owned,
	/// acyclic data graphs without native handles or borrowed temporaries.
	/// A raw, asynchronous or unknown conversion is never inferred.
	#[doc(hidden)]
	pub fn file_typed_calls(&mut self) -> Result<(), ContextError> {
		use crate::compile::meta::AssociatedKind;
		use crate::runtime::conversion::{Conversion as C, Parameter as P, Return};
		// The return channel is part of the protocol. In particular, a
		// partial order may give None even on two instances of one type.
		const ORDER: C = C::Scalar(core::any::TypeId::of::<core::cmp::Ordering>());
		let comparison = |owner, key| {
			[
				(&Protocol::EQ, C::Scalar(core::any::TypeId::of::<bool>())),
				(
					&Protocol::PARTIAL_EQ,
					C::Scalar(core::any::TypeId::of::<bool>()),
				),
				(&Protocol::CMP, ORDER),
				(&Protocol::PARTIAL_CMP, C::Option(&ORDER)),
			]
			.into_iter()
			.find_map(|(op, output)| {
				(key == Hash::associated_function(owner, op)).then_some(Return::Value(output))
			})
		};
		let associated = self.associated.iter_mut().filter_map(|item| {
			let ModuleAssociatedKind::Function(f) = &mut item.kind else {
				return None;
			};
			if item.name.function_parameters != Hash::EMPTY {
				return None;
			}
			let supported = match &item.name.kind {
				AssociatedKind::Instance(_) => true,
				AssociatedKind::Protocol(p) => [
					Protocol::INDEX_GET,
					Protocol::CLONE,
					Protocol::CMP,
					Protocol::PARTIAL_CMP,
					Protocol::PARTIAL_EQ,
					Protocol::EQ,
					Protocol::MUL,
					Protocol::DIV,
					Protocol::REM,
					Protocol::BIT_AND_ASSIGN,
					Protocol::BIT_OR_ASSIGN,
					Protocol::BIT_XOR_ASSIGN,
					Protocol::SUB_ASSIGN,
					Protocol::BIT_AND,
					Protocol::BIT_OR,
					Protocol::BIT_XOR,
					Protocol::ADD,
					Protocol::SUB,
				]
				.iter()
				.any(|op| p.hash == op.hash),
				_ => false,
			};
			if !supported {
				return None;
			}
			Some((
				item.name.kind.hash(item.container),
				Some(item.container),
				matches!(&item.name.kind, AssociatedKind::Protocol(_)),
				f,
			))
		});
		let functions = self.items.iter_mut().filter_map(|item| {
			let ModuleItemKind::Function(f) = &mut item.kind else {
				return None;
			};
			Some((item.hash, None, false, f))
		});
		for (key, container, protocol, f) in associated.chain(functions) {
			if f.host.is_some()
				|| f.alternate_host.is_some()
				|| self.opaque.methods.contains_key(&key)
				|| self.opaque.factories.contains_key(&key)
			{
				continue;
			}
			let Some(plan) = self.opaque.group_call(&f.handler) else {
				continue;
			};
			let receiver = match plan.arguments.first() {
				Some(P::Shared(c) | P::Exclusive(c) | P::FromValue(c)) => self.opaque.native(*c),
				_ => None,
			};
			if let Some(owner) = receiver.filter(|r| Some(r.hash) == container) {
				let ty = C::Any(owner.hash, owner.id);
				if key == Hash::associated_function(owner.hash, &Protocol::INDEX_GET)
					&& (plan.arguments != [P::Shared(ty), P::FromValue(C::Value)]
						|| !matches!(plan.output, Return::Value(C::Result(..))))
				{
					continue;
				}
				if key == Hash::associated_function(owner.hash, &Protocol::CLONE)
					&& (plan.arguments != [P::Shared(ty)] || plan.output != Return::Value(ty))
				{
					continue;
				}
				if let Some(expected) = comparison(owner.hash, key) {
					if plan.arguments != [P::Shared(ty), P::Shared(ty)] || plan.output != expected {
						continue;
					}
				}
				if [
					Protocol::BIT_AND_ASSIGN,
					Protocol::BIT_OR_ASSIGN,
					Protocol::BIT_XOR_ASSIGN,
					Protocol::SUB_ASSIGN,
				]
				.iter()
				.any(|op| key == Hash::associated_function(owner.hash, op))
					&& (plan.arguments != [P::Exclusive(ty), P::Shared(ty)]
						|| plan.output != Return::Value(C::Unit))
				{
					continue;
				}
				if [
					Protocol::MUL,
					Protocol::DIV,
					Protocol::REM,
					Protocol::BIT_AND,
					Protocol::BIT_OR,
					Protocol::BIT_XOR,
					Protocol::ADD,
					Protocol::SUB,
				]
				.iter()
				.any(|op| key == Hash::associated_function(owner.hash, op))
					&& !((plan.arguments == [P::Shared(ty), P::Shared(ty)]
						&& plan.output == Return::Value(ty))
						|| (plan.arguments == [P::Shared(ty), P::FromValue(C::Value)]
							&& matches!(plan.output, Return::Value(C::Result(..)))))
				{
					continue;
				}
				self.opaque.methods.try_insert(key, owner)?;
			} else {
				let Some(&output) = plan.output.success() else {
					continue;
				};
				if protocol {
					// A protocol needs a verified receiver, even for a scalar result.
					continue;
				}
				if let Some(ty) = self.opaque.output_witness(output) {
					self.opaque.factories.try_insert(key, ty)?;
				}
				// A plain function or one with only an external output
				// has no local factory. Its reader still needs sealing.
			}
			bind_direct(&mut self.file_readers, f, key, plan.arguments.len() as u8)?;
			if let Some(alt) = &mut f.alternate_host {
				alt.policy = crate::host::InputPolicy::TypedFile;
			}
		}
		// Only a shared native receiver and a scoped formatter can cross
		// this boundary. The table is installed exclusively in a file Store.
		for item in &self.associated {
			let AssociatedKind::Protocol(op) = &item.name.kind else {
				continue;
			};
			let ModuleAssociatedKind::Function(f) = &item.kind else {
				continue;
			};
			let key = item.name.kind.hash(item.container);
			let Some(ty) = self.opaque.types.get(&item.container) else {
				continue;
			};
			let Some(plan) = f.handler.conversion() else {
				continue;
			};
			if plan.asynchronous || item.name.function_parameters != Hash::EMPTY {
				continue;
			}
			let owner = C::Any(item.container, ty.descriptor.type_id);
			// An inline type can already have a checked implementation.
			// Validate the underlying function even for those replacements.
			if self.opaque.methods.contains_key(&key)
				&& ((op.hash == Protocol::CLONE.hash
					&& plan.arguments == [P::Shared(owner)]
					&& plan.output == Return::Value(owner))
					|| (plan.arguments == [P::Shared(owner), P::Shared(owner)]
						&& comparison(item.container, key) == Some(plan.output)))
			{
				self.opaque
					.file_protocols
					.try_insert(key, f.handler.clone())?;
			}
			// Only the engine supplies the second argument. Never expose
			// the table's live hasher as a receiver or script value.
			if op.hash == Protocol::HASH.hash
				&& plan.arguments
					== [
						P::Shared(owner),
						P::Exclusive(C::any::<crate::runtime::Hasher>()),
					]
				&& plan.output == Return::Value(C::Unit)
			{
				self.opaque
					.file_protocols
					.try_insert(key, f.handler.clone())?;
			}
			if op.hash != Protocol::DEBUG_FMT.hash && op.hash != Protocol::DISPLAY_FMT.hash {
				continue;
			}
			if plan.arguments
				== [
					P::Shared(C::Any(item.container, ty.descriptor.type_id)),
					P::Exclusive(C::Any(
						<Formatter as crate::TypeHash>::HASH,
						core::any::TypeId::of::<Formatter>(),
					)),
				]
				&& matches!(plan.output, Return::Raise(C::Unit) | Return::Value(C::Unit))
			{
				self.opaque
					.file_protocols
					.try_insert(key, f.handler.clone())?;
			}
		}
		self.opaque.file_dispatch = true;
		Ok(())
	}
}

impl Module {
	pub(super) fn insert_opaque_associated(
		&mut self,
		metadata: OpaqueAssociatedData,
		docs: Docs,
		deprecated: Option<Box<str>>,
	) -> Result<ItemFnMut<'_>, ContextError> {
		let OpaqueAssociatedData { data, native, kind } = metadata;
		if let OpaqueAssociatedKind::FileValue(shape) = kind {
			return self.insert_file_value(data, native, shape, docs, deprecated);
		}
		let association = &data.associated;
		let registered = self.opaque.types.get(&native.hash);
		if association.container != native.hash
			|| !registered.is_some_and(|r| r.descriptor.type_id == native.id)
		{
			return Err(ContextError::OpaqueType {
				declared: native.info.into(),
				registered: registered.map(|r| r.descriptor.info.into()),
			});
		}
		if !matches!(association.name.kind, meta::AssociatedKind::Instance(_))
			|| association.name.function_parameters != Hash::EMPTY
		{
			return Err(ContextError::InternalAlreadyPresent {
				name: "nonstandard opaque association",
			});
		}
		let name = Name::Associated(association.as_key()?);
		let key = association.name.kind.hash(association.container);
		if self.names.contains(&name)
			|| self.opaque.factories.contains_key(&key)
			|| self.opaque.methods.contains_key(&key)
		{
			return Err(Self::associated_conflict(association)?);
		}
		let error_type = if let OpaqueAssociatedKind::ResultMethod(_, error) = kind {
			let registration = self.opaque.types.get(&error.hash);
			if !registration.is_some_and(|r| r.descriptor.type_id == error.id) {
				return Err(ContextError::OpaqueType {
					declared: error.info.into(),
					registered: registration.map(|r| r.descriptor.info.into()),
				});
			}
			self.opaque.method_errors.try_reserve(1)?;
			Some(error)
		} else {
			None
		};
		let (map, arity, input, output) = match kind {
			OpaqueAssociatedKind::FileValue(_) => unreachable!(),
			OpaqueAssociatedKind::Factory => (
				&mut self.opaque.factories,
				0,
				HostType::Unit,
				HostOutputKind::OpaqueOwned,
			),
			OpaqueAssociatedKind::Method(result) => (
				&mut self.opaque.methods,
				1,
				HostType::OpaqueShared,
				HostOutputKind::Scalar(result),
			),
			OpaqueAssociatedKind::ResultMethod(result, _) => (
				&mut self.opaque.methods,
				1,
				HostType::OpaqueShared,
				HostOutputKind::ScalarResultNative(result),
			),
		};
		map.try_reserve(1)?;
		self.names.try_reserve(1)?;
		self.associated.try_reserve(1)?;
		self.names.try_insert(name)?;
		map.try_insert(key, native)?;
		if let Some(error) = error_type {
			self.opaque.method_errors.try_insert(key, error)?;
		}
		self.push_associated_function(
			data,
			docs,
			deprecated,
			Some(HostEnrollment {
				signature: HostSignature {
					arity,
					arguments: [input, HostType::Unit, HostType::Unit, HostType::Unit],
					output,
				},
				certificate: None,
			}),
			None,
		)
	}

	/// The original is the checked handler in a sealed file. Everywhere else
	/// the original stock registration is preserved and the alternate is inert.
	fn insert_file_value(
		&mut self,
		data: AssociatedFunctionData,
		native: NativeType,
		shape: FileValueKind,
		docs: Docs,
		deprecated: Option<Box<str>>,
	) -> Result<ItemFnMut<'_>, ContextError> {
		let association = &data.associated;
		let key = association.name.kind.hash(association.container);
		if association.container != native.hash
			|| crate::function::host::opaque::reserved(native.hash)
			|| !matches!(association.name.kind, meta::AssociatedKind::Instance(_))
			|| association.name.function_parameters != Hash::EMPTY
		{
			return Err(ContextError::OpaqueBuiltin {
				info: native.info.into(),
			});
		}
		let factory = matches!(shape, FileValueKind::Factory(_));
		let registration = self.opaque.types.get(&native.hash);
		if registration
			.is_some_and(|r| r.descriptor.type_id != native.id || r.descriptor.display.is_some())
			|| factory == registration.is_some()
		{
			return Err(ContextError::OpaqueType {
				declared: native.info.into(),
				registered: registration.map(|r| r.descriptor.info.into()),
			});
		}
		let signature = HostSignature {
			arity: if factory { 0 } else { 2 },
			arguments: if factory {
				[HostType::Unit; 4]
			} else {
				[
					HostType::OpaqueShared,
					HostType::Bool,
					HostType::Unit,
					HostType::Unit,
				]
			},
			output: HostOutputKind::OpaqueOwned,
		};
		let original = data.handler.clone();
		let inactive = crate::runtime::FunctionHandler::new(|_, _, _, _| {
			Err(VmError::panic("file value outside a checked file"))
		})?;
		self.file_readers.try_reserve(1)?;
		self.associated.try_reserve(1)?;
		self.opaque.types.try_reserve(1)?;
		let map = if factory {
			&mut self.opaque.factories
		} else {
			&mut self.opaque.methods
		};
		map.try_reserve(1)?;
		self.insert_associated_name(association)?;
		match shape {
			FileValueKind::Factory(descriptor) => {
				self.opaque.types.try_insert(
					native.hash,
					Registration {
						descriptor,
						witness_key: key,
						witness: original.clone(),
					},
				)?;
				self.opaque.factories.try_insert(key, native)?;
			}
			FileValueKind::BoolBuilder => {
				self.opaque.methods.try_insert(key, native)?;
			}
		}
		self.file_readers
			.try_push(crate::execution::domain::file::Reader {
				hash: key,
				original: original.clone(),
				session: inactive.clone(),
				file: original,
			})?;
		self.push_associated_function(
			data,
			docs,
			deprecated,
			None,
			Some(crate::host::AlternateHost {
				handler: inactive,
				enrollment: HostEnrollment {
					signature,
					certificate: None,
				},
				policy: crate::function::host::InputPolicy::Ordinary,
				wait: None,
			}),
		)
	}

	/// Install a provider-backed file factory. The outer VmError is a terminal
	/// provider fault; the script-visible return is exactly T.
	#[doc(hidden)]
	#[cfg(feature = "engine-image")]
	pub fn checked_file_value_factory<T, F>(
		&mut self,
		name: &str,
		make: F,
		retained: fn(&T) -> usize,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: Function<(), Plain, Return = Result<T, VmError>>,
	{
		let association =
			Associated::from_type::<T>(crate::alloc::String::try_from(name)?.to_instance()?)?;
		let data = AssociatedFunctionData::from_function(association, make)?;
		self.insert_file_value(
			data,
			NativeType::of::<T>(),
			FileValueKind::Factory(Descriptor::new(retained, None)?),
			Docs::EMPTY,
			None,
		)?;
		Ok(())
	}

	#[doc(hidden)]
	#[cfg(feature = "engine-image")]
	pub fn checked_file_bool_builder<T, F>(
		&mut self,
		name: &str,
		build: F,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: Function<(Ref<T>, bool), Plain, Return = Result<T, VmError>>,
	{
		let association =
			Associated::from_type::<T>(crate::alloc::String::try_from(name)?.to_instance()?)?;
		let data = AssociatedFunctionData::from_function(association, build)?;
		self.insert_file_value(
			data,
			NativeType::of::<T>(),
			FileValueKind::BoolBuilder,
			Docs::EMPTY,
			None,
		)?;
		Ok(())
	}

	/// Register a resolution-only qualified function. There is no file callback.
	#[doc(hidden)]
	#[cfg(feature = "engine-image")]
	pub fn inactive_file_symbol(&mut self, path: &str) -> Result<(), ContextError> {
		let item = ItemBuf::with_item(path.split("::"))?;
		let handler = crate::runtime::FunctionHandler::new(|_, _, _, _| {
			Err(VmError::panic("unavailable file operation"))
		})?;
		self.function_from_meta_kind(crate::function_meta::FunctionMetaKind::Function(
			FunctionData::from_raw(item, handler),
		))?;
		Ok(())
	}

	/// Declare a session operation for file admission. The handler always
	/// stops, even if a caller invokes it outside the file admission proof.
	#[doc(hidden)]
	#[cfg(feature = "engine-image")]
	pub fn inactive_file_factory<T: crate::Any + TypeOf>(
		&mut self,
		name: &str,
	) -> Result<(), ContextError> {
		self.inactive_associated::<T>(name, OpaqueAssociatedKind::Factory)
	}
	#[doc(hidden)]
	#[cfg(feature = "engine-image")]
	pub fn inactive_file_i64_result<T: crate::Any + TypeOf, E: crate::Any>(
		&mut self,
		name: &str,
	) -> Result<(), ContextError> {
		self.inactive_associated::<T>(
			name,
			OpaqueAssociatedKind::ResultMethod(HostType::I64, NativeType::of::<E>()),
		)
	}
	#[cfg(feature = "engine-image")]
	fn inactive_associated<T: crate::Any + TypeOf>(
		&mut self,
		name: &str,
		kind: OpaqueAssociatedKind,
	) -> Result<(), ContextError> {
		let name = crate::alloc::String::try_from(name)?.to_instance()?;
		let associated = Associated::from_type::<T>(name)?;
		let handler = crate::runtime::FunctionHandler::new(|_, _, _, _| {
			Err(VmError::panic("unavailable file operation"))
		})?;
		self.insert_opaque_associated(
			OpaqueAssociatedData {
				data: AssociatedFunctionData::from_raw(associated, handler),
				native: NativeType::of::<T>(),
				kind,
			},
			Docs::EMPTY,
			None,
		)?;
		Ok(())
	}

	/// Register a host value type, its logical payload charge and bounded display.
	/// The host promises no hidden execution Roots or callbacks into the engine.
	pub fn opaque_type<T>(
		&mut self,
		bytes: fn(&T) -> usize,
		display: fn(&T, &mut Formatter) -> Result<(), VmError>,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + Named + InstallWith + MaybeTypeOf + crate::runtime::UnsafeToRef,
	{
		if crate::function::host::opaque::reserved(T::HASH) {
			return Err(ContextError::OpaqueBuiltin {
				info: T::ANY_TYPE_INFO.into(),
			});
		}
		self.ty::<T>()?;
		let descriptor = Descriptor::new(bytes, Some(display))?;
		self.associated_function(&Protocol::DISPLAY_FMT, display)?;
		let Some(ModuleAssociated {
			kind: ModuleAssociatedKind::Function(function),
			..
		}) = self.associated.last()
		else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "host value display registration",
			});
		};
		self.opaque.types.try_insert(
			T::HASH,
			Registration {
				descriptor,
				witness_key: Hash::associated_function(T::HASH, &Protocol::DISPLAY_FMT),
				witness: function.handler.clone(),
			},
		)?;
		// A compiler-selected scalar adapter renders once, after template
		// operands have run. It never passes the native payload to Template.
		self.opaque_method::<T, _, _>(
			crate::function::host::opaque::DISPLAY,
			move |value: &T| -> Result<std::string::String, VmError> {
				let (result, text, exceeded) = Formatter::bounded(262_144, |f| display(value, f));
				if exceeded {
					return Err(VmError::panic("host value display byte limit"));
				}
				result?;
				Ok(text.into_std())
			},
			None,
		)?;
		Ok(())
	}

	/// Register a native type without a display protocol and its file-only path constructor.
	/// Only a sealed file invocation may replace the inactive execution handler.
	#[doc(hidden)]
	pub fn file_path_constructor<T, F>(
		&mut self,
		name: &'static str,
		load: F,
		bytes: fn(&T) -> usize,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + Named + InstallWith + MaybeTypeOf,
		F: Function<(Ref<str>,), Plain, Return = Result<T, std::string::String>>,
	{
		self.register_file_path_constructor::<T, _>(name, load, bytes)
	}

	/// File provider constructor with distinct terminal and script errors.
	#[doc(hidden)]
	#[cfg(feature = "engine-image")]
	pub fn checked_file_path_constructor<T, F>(
		&mut self,
		name: &'static str,
		load: F,
		bytes: fn(&T) -> usize,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + Named + InstallWith + MaybeTypeOf,
		F: Function<(Ref<str>,), Plain, Return = Result<Result<T, std::string::String>, VmError>>,
	{
		self.register_file_path_constructor::<T, _>(name, load, bytes)
	}

	fn register_file_path_constructor<T, F>(
		&mut self,
		name: &'static str,
		load: F,
		bytes: fn(&T) -> usize,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + Named + InstallWith + MaybeTypeOf,
		F: Function<(Ref<str>,), Plain>,
		F::Return: MaybeTypeOf,
	{
		use crate::host::AlternateHost;
		if crate::function::host::opaque::reserved(T::HASH) {
			return Err(ContextError::OpaqueBuiltin {
				info: T::ANY_TYPE_INFO.into(),
			});
		}
		let key = Hash::associated_function(T::HASH, Hash::ident(name));
		let native = NativeType::of::<T>();
		let descriptor = Descriptor::new::<T>(bytes, None)?;
		let inactive = crate::runtime::FunctionHandler::new(|_, _, _, _| {
			Err(VmError::panic("file constructor outside a checked file"))
		})?;
		self.file_readers.try_reserve(1)?;
		self.opaque.types.try_reserve(1)?;
		self.opaque.factories.try_reserve(1)?;
		self.ty::<T>()?;
		self.function(name, load).build_associated::<T>()?;
		let Some(ModuleAssociated {
			kind: ModuleAssociatedKind::Function(function),
			..
		}) = self.associated.last_mut()
		else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "file constructor registration",
			});
		};
		let original = function.handler.clone();
		function.alternate_host = Some(AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler: inactive.clone(),
			enrollment: HostEnrollment {
				signature: HostSignature {
					arity: 1,
					arguments: [
						HostType::String,
						HostType::Unit,
						HostType::Unit,
						HostType::Unit,
					],
					output: HostOutputKind::OpaqueResultString,
				},
				certificate: None,
			},
		});
		self.opaque.types.try_insert(
			T::HASH,
			Registration {
				descriptor,
				witness_key: key,
				witness: original.clone(),
			},
		)?;
		self.opaque.factories.try_insert(key, native)?;
		self.file_readers
			.try_push(crate::execution::domain::file::Reader {
				hash: key,
				original: original.clone(),
				session: inactive,
				file: original,
			})?;
		Ok(())
	}

	/// Enroll the preceding pure associated function for direct FILE calls.
	/// The owner qualifies the name only. No instances or backing storage
	/// are admitted. The caller vouches for the absence of effects.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_static_predicate<T: crate::Any>(
		&mut self,
		name: &'static str,
	) -> Result<(), ContextError> {
		use crate::compile::meta::AssociatedKind;
		let invalid = || ContextError::InternalAlreadyPresent {
			name: "invalid static FILE predicate",
		};
		let item = self.associated.last_mut().ok_or_else(invalid)?;
		let ModuleAssociatedKind::Function(function) = &mut item.kind else {
			return Err(invalid());
		};
		if item.container != T::HASH
			|| item.name.function_parameters != Hash::EMPTY
			|| !matches!(&item.name.kind, AssociatedKind::Instance(n) if n.as_ref() == name)
			|| crate::function::host::opaque::reserved(T::HASH)
			|| function.host.is_some()
			|| function.alternate_host.is_some()
			|| !function.handler.static_predicate()
		{
			return Err(invalid());
		}
		let key = item.name.kind.hash(item.container);
		bind_direct(&mut self.file_readers, function, key, 0)
	}

	/// Enroll the immediately preceding, generated, payload-free enum
	/// constructor. The generator supplies evidence about the *variant*,
	/// not the whole enum. Other producers do not inherit its storage grant.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_unit_variant<T: crate::Any>(
		&mut self,
		name: &'static str,
	) -> Result<(), ContextError> {
		self.file_inline_call::<T>(name, 0)
	}

	#[cfg(any(test, feature = "direct-host"))]
	pub(crate) fn file_inline_call<T: crate::Any>(
		&mut self,
		name: &'static str,
		arity: u8,
	) -> Result<(), ContextError> {
		self.file_inline_at::<T>(self.associated.len().saturating_sub(1), name, arity)
	}

	#[cfg(any(test, feature = "direct-host"))]
	fn file_inline_at<T: crate::Any>(
		&mut self,
		index: usize,
		name: &'static str,
		arity: u8,
	) -> Result<(), ContextError> {
		use crate::runtime::{
			conversion::{Conversion, Parameter, Return},
			AnyObj,
		};
		let invalid = || ContextError::InternalAlreadyPresent {
			name: "invalid direct constructor registration",
		};
		let native = NativeType::of::<T>();
		let key = Hash::associated_function(native.hash, Hash::ident(name));
		let associated = self.associated.get_mut(index).ok_or_else(invalid)?;
		let ModuleAssociatedKind::Function(function) = &mut associated.kind else {
			return Err(invalid());
		};
		let plan = function.handler.conversion().ok_or_else(invalid)?;
		if associated.container != native.hash
			|| associated.name.kind.hash(associated.container) != key
			|| associated.name.function_parameters != Hash::EMPTY
			|| function.alternate_host.is_some()
			|| function.host.is_some()
			|| crate::function::host::opaque::reserved(native.hash)
			|| plan.asynchronous
			|| arity > 7
			|| plan.arguments.len() != usize::from(arity)
			|| !plan.arguments.iter().all(|p| {
				matches!(
					p,
					Parameter::FromValue(Conversion::Scalar(_) | Conversion::Unit)
						| Parameter::Shared(Conversion::Text)
				)
			})
			|| plan.output != Return::Value(Conversion::any::<T>())
		{
			return Err(invalid());
		}
		let original = function.handler.clone();
		self.opaque.factories.try_reserve(1)?;
		let bytes = AnyObj::owned_allocation_bytes::<T>();
		if let Some(existing) = self.opaque.types.get(&native.hash) {
			if existing.descriptor.inline != Some(bytes) || existing.descriptor.type_id != native.id
			{
				return Err(invalid());
			}
		} else {
			let mut descriptor =
				Descriptor::new::<T>(|_| AnyObj::owned_allocation_bytes::<T>(), None)?;
			crate::sync::Arc::get_mut(&mut descriptor)
				.ok_or_else(invalid)?
				.inline = Some(bytes);
			self.opaque.types.try_insert(
				native.hash,
				Registration {
					descriptor,
					witness_key: key,
					witness: original.clone(),
				},
			)?;
		}
		if self.opaque.factories.try_insert(key, native)?.is_some() {
			return Err(invalid());
		}
		bind_direct(&mut self.file_readers, function, key, arity)
	}

	/// Select reviewed, pure FILE reads on an already registered owner.
	/// Each handler borrows just that owner and returns a bool or i64.
	/// The caller must exclude methods which materialize or cache data.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_scalar_reads<T: crate::Any>(
		&mut self,
		methods: &[&'static str],
	) -> Result<(), ContextError> {
		use crate::compile::meta::AssociatedKind;
		let invalid = || ContextError::InternalAlreadyPresent {
			name: "invalid scalar FILE read",
		};
		let native = NativeType::of::<T>();
		let reg = self.opaque.types.get(&native.hash).ok_or_else(invalid)?;
		if reg.descriptor.type_id != native.id {
			return Err(invalid());
		}
		for &name in methods {
			let item = self
				.associated
				.iter_mut()
				.find(|item| {
					item.container == native.hash
						&& item.name.function_parameters == Hash::EMPTY
						&& matches!(&item.name.kind, AssociatedKind::Instance(n) if n.as_ref() == name)
				})
				.ok_or_else(invalid)?;
			let key = item.name.kind.hash(native.hash);
			let ModuleAssociatedKind::Function(function) = &mut item.kind else {
				return Err(invalid());
			};
			if !native.scalar_read(&function.handler)
				|| function.host.is_some()
				|| function.alternate_host.is_some()
				|| self.opaque.methods.contains_key(&key)
			{
				return Err(invalid());
			}
			self.opaque.methods.try_insert(key, native)?;
			bind_direct(&mut self.file_readers, function, key, 1)?;
		}
		Ok(())
	}

	/// Declare pure operations on a reviewed, fixed-storage wrapper. Only the
	/// named constructors and shared methods are eligible. Other producers
	/// on the same type retain their existing checks.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_fixed_family<T: crate::Any>(
		&mut self,
		constructors: &[&'static str],
		methods: &[&'static str],
	) -> Result<(), ContextError> {
		self.file_fixed_calls::<T>(constructors, methods, &[])
	}

	/// Only for setters that preserve the fixed storage grant on every
	/// exit. The typed wrapper borrows the original object exclusively
	/// for the call. No other native argument or alias can enter Rust.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_fixed_writes<T: crate::Any>(
		&mut self,
		writes: &[&'static str],
	) -> Result<(), ContextError> {
		self.file_fixed_calls::<T>(&[], &[], writes)
	}

	#[cfg(any(test, feature = "direct-host"))]
	fn file_fixed_calls<T: crate::Any>(
		&mut self,
		constructors: &[&'static str],
		methods: &[&'static str],
		writes: &[&'static str],
	) -> Result<(), ContextError> {
		use crate::compile::meta::AssociatedKind;
		use crate::runtime::conversion::{Conversion, Parameter, Return};
		let invalid = || ContextError::InternalAlreadyPresent {
			name: "invalid fixed FILE family",
		};
		let native = NativeType::of::<T>();
		let named = |item: &ModuleAssociated, name: &str| {
			item.container == native.hash
				&& item.name.function_parameters == Hash::EMPTY
				&& matches!(&item.name.kind, AssociatedKind::Instance(n) if n.as_ref() == name)
		};
		for &name in constructors {
			let index = self
				.associated
				.iter()
				.position(|item| named(item, name))
				.ok_or_else(invalid)?;
			self.file_inline_at::<T>(index, name, 0)?;
		}
		let reg = self.opaque.types.get(&native.hash).ok_or_else(invalid)?;
		if reg.descriptor.inline.is_none() || reg.descriptor.type_id != native.id {
			return Err(invalid());
		}
		let ty = Conversion::any::<T>();
		let boolean = Conversion::Scalar(core::any::TypeId::of::<bool>());
		for (&name, exclusive) in methods
			.iter()
			.map(|name| (name, false))
			.chain(writes.iter().map(|name| (name, true)))
		{
			let item = self
				.associated
				.iter_mut()
				.find(|item| named(item, name))
				.ok_or_else(invalid)?;
			let key = item.name.kind.hash(native.hash);
			let ModuleAssociatedKind::Function(function) = &mut item.kind else {
				return Err(invalid());
			};
			let plan = function.handler.conversion().ok_or_else(invalid)?;
			let (receiver, valid_output) = if exclusive {
				(
					Parameter::Exclusive(ty),
					plan.output == Return::Value(Conversion::Unit),
				)
			} else {
				(
					Parameter::Shared(ty),
					plan.output == Return::Value(ty) || plan.output == Return::Value(boolean),
				)
			};
			if plan.asynchronous
				|| !valid_output
				|| plan.arguments.len() > 7
				|| plan.arguments.first() != Some(&receiver)
				|| plan.arguments[1..]
					.iter()
					.any(|p| *p != Parameter::FromValue(boolean))
				|| function.host.is_some()
				|| function.alternate_host.is_some()
				|| self.opaque.methods.contains_key(&key)
			{
				return Err(invalid());
			}
			self.opaque.methods.try_insert(key, native)?;
			bind_direct(
				&mut self.file_readers,
				function,
				key,
				plan.arguments.len() as u8,
			)?;
		}
		Ok(())
	}

	/// Enroll clone, comparison and approved pure predicates for fixed
	/// values. The caller vouches for the effects of the selected family.
	/// A predicate must borrow only its owner and return a bare bool.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_inline_operations(
		&mut self,
		predicate: fn(&str) -> bool,
	) -> Result<(), ContextError> {
		use crate::compile::meta::AssociatedKind;
		use crate::runtime::conversion::{Conversion, Parameter, Return};
		let boolean = Conversion::Scalar(core::any::TypeId::of::<bool>());
		for item in &mut self.associated {
			let Some(reg) = self.opaque.types.get(&item.container) else {
				continue;
			};
			if reg.descriptor.inline.is_none() || item.name.function_parameters != Hash::EMPTY {
				continue;
			}
			let native = NativeType {
				hash: item.container,
				id: reg.descriptor.type_id,
				info: reg.descriptor.info,
			};
			let ty = Conversion::Any(native.hash, native.id);
			let (arity, output) = match &item.name.kind {
				AssociatedKind::Protocol(p) if p.hash == Protocol::CLONE.hash => (1, ty),
				AssociatedKind::Protocol(p) if p.hash == Protocol::PARTIAL_EQ.hash => (2, boolean),
				AssociatedKind::Instance(name) if predicate(name.as_ref()) => (1, boolean),
				_ => continue,
			};
			let ModuleAssociatedKind::Function(function) = &mut item.kind else {
				continue;
			};
			let Some(plan) = function.handler.conversion() else {
				continue;
			};
			if plan.asynchronous
				|| plan.arguments.len() != usize::from(arity)
				|| plan.arguments.iter().any(|p| *p != Parameter::Shared(ty))
				|| plan.output != Return::Value(output)
				|| function.host.is_some()
				|| function.alternate_host.is_some()
			{
				continue;
			}
			let key = item.name.kind.hash(item.container);
			self.opaque.methods.try_insert(key, native)?;
			bind_direct(&mut self.file_readers, function, key, arity)?;
		}
		Ok(())
	}

	/// A direct FILE constructor on an already registered native type.
	/// Only a flat integer vector can reach the checked producer. Other
	/// shapes become unit, with the original length for a rank diagnostic
	/// before inspecting any elements. The last argument is byte credit.
	#[doc(hidden)]
	#[cfg(any(test, feature = "direct-host"))]
	pub fn file_shape_constructor<T, F, G>(
		&mut self,
		name: &'static str,
		constructor: F,
		producer: G,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: Function<(Value, Ref<str>), Plain, Return = Result<T, std::string::String>>,
		G: Fn(
				Value,
				&str,
				usize,
				usize,
			)
				-> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		use crate::host::{shared_producer::ProducerReceiver, AlternateHost, InputPolicy};
		use crate::runtime::FunctionHandler;
		let native = NativeType::of::<T>();
		let registration = self.opaque.types.get(&native.hash);
		if !registration.is_some_and(|r| r.descriptor.type_id == native.id) {
			return Err(ContextError::OpaqueType {
				declared: native.info.into(),
				registered: registration.map(|r| r.descriptor.info.into()),
			});
		}
		let key = Hash::associated_function(native.hash, Hash::ident(name));
		let inactive = FunctionHandler::new(|_, _, _, _| {
			Err(VmError::panic("shape constructor outside a checked file"))
		})?;
		let checked = move |shape: Value, dtype: &str, rank: usize, remaining: usize| {
			ProducerReceiver::wrap(remaining, |credit| producer(shape, dtype, rank, credit))
		};
		let file = FunctionHandler::typed::<_, (Value, Ref<str>, usize, usize), Plain>(checked)?;
		self.file_readers.try_reserve(1)?;
		self.opaque.factories.try_reserve(1)?;
		self.function(name, constructor).build_associated::<T>()?;
		let Some(ModuleAssociated {
			kind: ModuleAssociatedKind::Function(function),
			..
		}) = self.associated.last_mut()
		else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "shape constructor registration",
			});
		};
		function.alternate_host = Some(AlternateHost {
			policy: InputPolicy::FileShape,
			wait: None,
			handler: inactive.clone(),
			enrollment: HostEnrollment {
				signature: HostSignature {
					arity: 2,
					arguments: [
						HostType::OwnedTreeInput,
						HostType::String,
						HostType::Unit,
						HostType::Unit,
					],
					output: HostOutputKind::OpaqueResultString,
				},
				certificate: None,
			},
		});
		self.opaque.factories.try_insert(key, native)?;
		self.file_readers
			.try_push(crate::execution::domain::file::Reader {
				hash: key,
				original: function.handler.clone(),
				session: inactive,
				file,
			})?;
		Ok(())
	}

	/// Register a zero-argument factory returning a uniquely owned native T.
	/// Execution admission is restricted to the checked session entry.
	///
	/// ```
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_factory::<Object, _, _>("make", || Object).unwrap();
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_factory::<Object, _, _>("make", |_: i64| Object).unwrap();
	/// ```
	pub fn opaque_factory<T, F, N>(&mut self, name: N, factory: F) -> Result<(), ContextError>
	where
		T: crate::Any,
		F: Fn() -> T + Send + Sync + 'static,
		N: IntoComponent,
	{
		if let Some(registered) = self
			.opaque
			.types
			.get(&T::HASH)
			.filter(|r| r.descriptor.type_id != core::any::TypeId::of::<T>())
		{
			return Err(ContextError::OpaqueType {
				declared: T::ANY_TYPE_INFO.into(),
				registered: Some(registered.descriptor.info.into()),
			});
		}
		let mut data =
			FunctionData::new::<N, _, (), Plain>(name, move || -> Result<Value, VmError> {
				Ok(Value::new(factory())?)
			})?;
		let key = Hash::type_hash(&self.item.join(&data.item)?);
		data.host = Some(HostEnrollment {
			signature: HostSignature {
				arity: 0,
				arguments: [HostType::Unit; 4],
				output: HostOutputKind::OpaqueOwned,
			},
			certificate: None,
		});
		self.function_inner(data, Docs::EMPTY, None)?;
		self.opaque
			.factories
			.try_insert(key, NativeType::of::<T>())?;
		Ok(())
	}

	/// Register a checked session producer beside this function's legacy handler.
	/// The checked callable only sees a string snapshot and an owned tree packet.
	/// Both handlers are installed under the same name.
	///
	/// ```compile_fail,E0631
	/// #[derive(rune::Any)] struct Native;
	/// let mut module = rune::Module::new();
	/// module.opaque_result_function("borrowed", |_, _, _, _| Ok(()),
	///     |_: &str, _: &rune::host::OwnedTreeInput| Ok(Ok(Native)));
	/// ```
	/// ```compile_fail,E0631
	/// #[derive(rune::Any)] struct Native;
	/// let mut module = rune::Module::new();
	/// module.opaque_result_function("mutable", |_, _, _, _| Ok(()),
	///     |_: &str, _: &mut rune::host::OwnedTreeInput| Ok(Ok(Native)));
	/// ```
	/// ```compile_fail,E0631
	/// #[derive(rune::Any)] struct Native;
	/// let mut module = rune::Module::new();
	/// module.opaque_result_function("value", |_, _, _, _| Ok(()),
	///     |_: &str, _: rune::Value| Ok(Ok(Native)));
	/// ```
	/// ```compile_fail,E0593
	/// let mut module = rune::Module::new();
	/// module.opaque_result_function("raw", |_, _, _, _| Ok(()), |_, _, _, _| Ok(()));
	/// ```
	/// ```compile_fail,E0308
	/// #[derive(rune::Any)] struct Native;
	/// let mut module = rune::Module::new();
	/// module.opaque_result_function("non_string_error", |_, _, _, _| Ok(()),
	///     |_, _| Ok(Err::<Native, i64>(7)));
	/// ```
	#[doc(hidden)]
	pub fn opaque_result_function<N, F, T, G>(
		&mut self,
		name: N,
		legacy: F,
		producer: G,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Fn(&mut dyn Memory, Address, usize, Output) -> Result<(), VmError>
			+ 'static
			+ Send
			+ Sync,
		T: crate::Any,
		G: Fn(
				&str,
				crate::host::OwnedTreeInput,
			)
				-> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
			+ 'static
			+ Send
			+ Sync,
	{
		let data = FunctionData::from_raw(
			ItemBuf::with_item([name])?,
			crate::runtime::FunctionHandler::new(legacy)?,
		);
		self.install_opaque_result::<T>(
			data,
			opaque_result_handler(producer)?,
			crate::function::host::InputPolicy::Ordinary,
			HostSignature {
				arity: 2,
				arguments: [
					HostType::String,
					HostType::OwnedTreeInput,
					HostType::Unit,
					HostType::Unit,
				],
				output: HostOutputKind::OpaqueResultString,
			},
		)
	}

	/// A session producer taking one owned tree (including binary leaves).
	/// Only the declared native type or a string error can cross back.
	#[doc(hidden)]
	pub fn opaque_tree_result_function<N, T, F, G>(
		&mut self,
		name: N,
		vm: F,
		producer: G,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		T: crate::Any + MaybeTypeOf,
		F: Fn(Value) -> Result<T, std::string::String> + 'static + Send + Sync,
		G: Fn(
				crate::host::OwnedTreeInput,
			)
				-> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
			+ 'static
			+ Send
			+ Sync,
	{
		use crate::host::OwnedTreeInput;
		let data = FunctionData::new::<N, _, (Value,), Plain>(name, move |page: Value| {
			opaque_result_value(Ok(vm(page)))
		})?;
		let checked = move |tree: OwnedTreeInput| opaque_result_value(producer(tree));
		let handler =
			crate::runtime::FunctionHandler::typed::<_, (OwnedTreeInput,), Plain>(checked)?;
		self.install_opaque_result::<T>(
			data,
			handler,
			crate::function::host::InputPolicy::TreeBytes,
			HostSignature {
				arity: 1,
				arguments: [
					HostType::OwnedTreeInput,
					HostType::Unit,
					HostType::Unit,
					HostType::Unit,
				],
				output: HostOutputKind::OpaqueResultString,
			},
		)
	}

	fn install_opaque_result<T: crate::Any>(
		&mut self,
		mut data: FunctionData,
		handler: crate::runtime::FunctionHandler,
		policy: crate::function::host::InputPolicy,
		signature: HostSignature,
	) -> Result<ItemFnMut<'_>, ContextError> {
		let native = NativeType::of::<T>();
		let registered = self.opaque.types.get(&native.hash);
		if !registered.is_some_and(|entry| entry.descriptor.type_id == native.id) {
			return Err(ContextError::OpaqueType {
				declared: native.info.into(),
				registered: registered.map(|entry| entry.descriptor.info.into()),
			});
		}
		let path = self.item.join(&data.item)?;
		let hash = Hash::type_hash(&path);
		if self.names.contains(&Name::Item(hash))
			|| self.opaque.factories.contains_key(&hash)
			|| self.opaque.methods.contains_key(&hash)
		{
			return Err(ContextError::ConflictingFunctionName { item: path, hash });
		}

		data.alternate_host = Some(crate::host::AlternateHost {
			policy,
			wait: None,
			handler,
			enrollment: HostEnrollment {
				signature,
				certificate: None,
			},
		});
		self.names.try_reserve(1)?;
		self.items.try_reserve(1)?;
		self.opaque.factories.try_reserve(1)?;
		self.opaque.factories.try_insert(hash, native)?;
		self.insert_function_item(data, Docs::EMPTY, None, path, hash)
	}

	/// Also declare the unbounded-file implementation of this same typed producer.
	/// Ordinary module installation uses only the session producer.
	#[doc(hidden)]
	pub fn file_opaque_result_function<F, T, G, H>(
		&mut self,
		name: &'static str,
		legacy: F,
		session: G,
		file: H,
	) -> Result<(), ContextError>
	where
		F: Fn(&mut dyn Memory, Address, usize, Output) -> Result<(), VmError>
			+ 'static
			+ Send
			+ Sync,
		T: crate::Any,
		G: Fn(
				&str,
				crate::host::OwnedTreeInput,
			)
				-> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
			+ 'static
			+ Send
			+ Sync,
		H: Fn(
				&str,
				crate::host::OwnedTreeInput,
			)
				-> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
			+ 'static
			+ Send
			+ Sync,
	{
		let file = opaque_result_handler(file)?;
		self.file_readers.try_reserve(1)?;
		self.opaque_result_function(name, legacy, session)?;
		let Some(item) = self.items.last() else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "file producer registration",
			});
		};
		let ModuleItemKind::Function(function) = &item.kind else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "file producer registration",
			});
		};
		let Some(alternate) = &function.alternate_host else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "file producer alternate",
			});
		};
		self.file_readers
			.try_push(crate::execution::domain::file::Reader {
				hash: item.hash,
				original: function.handler.clone(),
				session: alternate.handler.clone(),
				file,
			})?;
		Ok(())
	}

	/// Install a checked producer beside the existing method. Only the checked
	/// trampoline can open the private credit packet created for this call.
	#[doc(hidden)]
	pub fn opaque_columns_producer<T, U, F, G>(
		&mut self,
		name: &'static str,
		legacy: F,
		producer: G,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		U: crate::Any + MaybeTypeOf,
		F: Function<(Ref<T>, Value, Ref<str>), Plain, Return = Result<U, std::string::String>>,
		G: Fn(
				&T,
				crate::host::ColumnSelection,
				usize,
			)
				-> Result<Result<U, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		use crate::host::shared_producer::ProducerReceiver;
		use crate::runtime::FunctionHandler;
		let receiver = NativeType::of::<T>();
		let output = NativeType::of::<U>();
		let registration = self.opaque.types.get(&receiver.hash);
		if receiver.hash == output.hash
			|| !registration.is_some_and(|r| r.descriptor.type_id == receiver.id)
		{
			return Err(ContextError::OpaqueType {
				declared: receiver.info.into(),
				registered: registration.map(|r| r.descriptor.info.into()),
			});
		}
		let key = Hash::associated_function(receiver.hash, Hash::ident(name));
		let checked = move |packet: ProducerReceiver,
		                    columns: crate::host::ColumnSelection,
		                    _: ()|
		      -> Result<Value, VmError> {
			packet.produce(|value, credit| producer(value, columns, credit))
		};
		let handler = FunctionHandler::typed::<
			_,
			(ProducerReceiver, crate::host::ColumnSelection, ()),
			Plain,
		>(checked)?;
		self.opaque.methods.try_reserve(1)?;
		self.opaque.producer_outputs.try_reserve(1)?;
		self.function(name, legacy).build_associated::<T>()?;
		let Some(ModuleAssociated {
			kind: ModuleAssociatedKind::Function(function),
			..
		}) = self.associated.last_mut()
		else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "shared producer registration",
			});
		};
		function.alternate_host = Some(crate::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler,
			enrollment: HostEnrollment {
				signature: HostSignature {
					arity: 3,
					arguments: [
						HostType::OpaqueShared,
						HostType::OwnedTreeInput,
						HostType::String,
						HostType::Unit,
					],
					output: HostOutputKind::OpaqueResultString,
				},
				certificate: None,
			},
		});
		self.opaque.methods.try_insert(key, receiver)?;
		self.opaque.producer_outputs.try_insert(key, output)?;
		Ok(())
	}

	/// A file-only method returning a newly owned value of the receiver's type.
	#[doc(hidden)]
	pub fn file_unary_producer<T: crate::Any + TypeOf + MaybeTypeOf>(
		&mut self,
		name: impl AsRef<str> + ToInstance,
		method: impl Fn(&T) -> Result<T, std::string::String>
			+ Function<(Ref<T>,), Plain, Return = Result<T, std::string::String>>
			+ Copy,
	) -> Result<(), ContextError> {
		self.file_unary_with_credit(name, method, move |value, _| Ok(method(value)))
	}

	/// Bind a dynamically named file operator to its synchronous producer.
	#[doc(hidden)]
	pub fn file_unary_with_credit<T, F, G>(
		&mut self,
		name: impl AsRef<str> + ToInstance,
		legacy: F,
		producer: G,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: Function<(Ref<T>,), Plain, Return = Result<T, std::string::String>>,
		G: Fn(
				&T,
				usize,
			)
				-> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		use crate::host::shared_producer::ProducerReceiver;
		let receiver = NativeType::of::<T>();
		let checked = move |packet: ProducerReceiver| packet.produce::<T, T>(&producer);
		let file =
			crate::runtime::FunctionHandler::typed::<_, (ProducerReceiver,), Plain>(checked)?;
		self.install_file_method::<T, _, (Ref<T>,)>(name, legacy, receiver, HostType::Unit, file)
	}

	/// File-only checked method borrowing a receiver and a second native of the result type.
	#[doc(hidden)]
	pub fn file_pair_producer<R, A, F, G>(
		&mut self,
		name: &'static str,
		legacy: F,
		produce: G,
	) -> Result<(), ContextError>
	where
		R: crate::Any + TypeOf + MaybeTypeOf,
		A: crate::Any + MaybeTypeOf,
		F: Function<(Ref<R>, Ref<A>), Plain, Return = Result<A, std::string::String>>,
		G: Fn(
				&R,
				&A,
				usize,
			)
				-> Result<Result<A, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		self.file_pair_producer_to(name, legacy, produce)
	}

	/// File-only method borrowing two distinct native types and producing an owned native.
	#[doc(hidden)]
	pub fn file_pair_producer_to<R, A, U, F, G>(
		&mut self,
		name: impl AsRef<str> + ToInstance,
		legacy: F,
		produce: G,
	) -> Result<(), ContextError>
	where
		R: crate::Any + TypeOf + MaybeTypeOf,
		A: crate::Any + MaybeTypeOf,
		U: crate::Any + MaybeTypeOf,
		F: Function<(Ref<R>, Ref<A>), Plain, Return = Result<U, std::string::String>>,
		G: Fn(
				&R,
				&A,
				usize,
			)
				-> Result<Result<U, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		use crate::host::shared_producer::ProducerReceiver;
		use crate::runtime::FunctionHandler;
		let receiver = NativeType::of::<R>();
		let argument = NativeType::of::<A>();
		let key = Hash::associated_function(receiver.hash, Hash::ident(name.as_ref()));
		let registration = self.opaque.types.get(&receiver.hash);
		if receiver.hash == argument.hash
			|| !registration.is_some_and(|r| r.descriptor.type_id == receiver.id)
		{
			return Err(ContextError::OpaqueType {
				declared: receiver.info.into(),
				registered: registration.map(|r| r.descriptor.info.into()),
			});
		}
		let checked = move |packet: ProducerReceiver, arg: Value| {
			packet.produce_pair::<R, A, U>(&arg, &produce)
		};
		let file = FunctionHandler::typed::<_, (ProducerReceiver, Value), Plain>(checked)?;
		self.opaque.producer_inputs.try_reserve(1)?;
		self.install_file_method::<R, _, (Ref<R>, Ref<A>)>(
			name,
			legacy,
			NativeType::of::<U>(),
			HostType::OpaqueShared,
			file,
		)?;
		self.opaque.producer_inputs.try_insert(key, argument)?;
		Ok(())
	}

	/// File-only fallible producer borrowing a native and a bounded names argument.
	#[doc(hidden)]
	pub fn file_names_producer<R, U, F, G>(
		&mut self,
		name: impl AsRef<str> + ToInstance,
		legacy: F,
		producer: G,
	) -> Result<(), ContextError>
	where
		R: crate::Any + TypeOf + MaybeTypeOf,
		U: crate::Any + MaybeTypeOf,
		F: Function<(Ref<R>, Value), Plain, Return = Result<U, std::string::String>>,
		G: Fn(
				&R,
				crate::host::NameSelection,
				usize,
			)
				-> Result<Result<U, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		use crate::host::{shared_producer::ProducerReceiver, NameSelection};
		let checked = move |packet: ProducerReceiver, names: NameSelection| {
			packet.produce(|value, credit| producer(value, names, credit))
		};
		let file =
			crate::runtime::FunctionHandler::typed::<_, (ProducerReceiver, NameSelection), Plain>(
				checked,
			)?;
		self.install_file_method::<R, _, (Ref<R>, Value)>(
			name,
			legacy,
			NativeType::of::<U>(),
			HostType::OwnedTreeInput,
			file,
		)
	}

	fn install_file_method<R, F, Args>(
		&mut self,
		name: impl AsRef<str> + ToInstance,
		legacy: F,
		output: NativeType,
		argument: HostType,
		file: crate::runtime::FunctionHandler,
	) -> Result<(), ContextError>
	where
		R: crate::Any + TypeOf,
		Args: crate::function_meta::FunctionArgs,
		F: Function<Args, Plain, Return: MaybeTypeOf>,
	{
		use crate::runtime::FunctionHandler;
		let receiver = NativeType::of::<R>();
		let registered = self.opaque.types.get(&receiver.hash);
		if !registered.is_some_and(|r| r.descriptor.type_id == receiver.id) {
			return Err(ContextError::OpaqueType {
				declared: receiver.info.into(),
				registered: registered.map(|r| r.descriptor.info.into()),
			});
		}
		let unary = argument == HostType::Unit;
		let key = Hash::associated_function(receiver.hash, Hash::ident(name.as_ref()));
		if unary {
			self.opaque.file_unary.try_reserve(1)?;
		}

		let inactive = FunctionHandler::new(|_, _, _, _| {
			Err(VmError::panic("file method outside a checked file"))
		})?;
		self.file_readers.try_reserve(1)?;
		self.opaque.methods.try_reserve(1)?;
		self.opaque.producer_outputs.try_reserve(1)?;
		self.function(name, legacy).build_associated::<R>()?;
		let Some(ModuleAssociated {
			kind: ModuleAssociatedKind::Function(function),
			..
		}) = self.associated.last_mut()
		else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "file method registration",
			});
		};
		let original = function.handler.clone();
		function.alternate_host = Some(crate::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler: inactive.clone(),
			enrollment: HostEnrollment {
				certificate: None,
				signature: HostSignature {
					arity: if unary { 1 } else { 2 },
					arguments: [
						HostType::OpaqueShared,
						argument,
						HostType::Unit,
						HostType::Unit,
					],
					output: HostOutputKind::OpaqueResultString,
				},
			},
		});
		self.opaque.methods.try_insert(key, receiver)?;
		self.opaque.producer_outputs.try_insert(key, output)?;
		if unary {
			self.opaque.file_unary.try_insert(key, file.clone())?;
		}
		self.file_readers
			.try_push(crate::execution::domain::file::Reader {
				hash: key,
				original,
				session: inactive,
				file,
			})?;
		Ok(())
	}

	/// Register a qualified constructor on U that borrows a registered T.
	/// Its checked alternate receives credit for one synchronous conversion.
	#[doc(hidden)]
	pub fn opaque_shared_constructor<T, U, F, G>(
		&mut self,
		name: &'static str,
		legacy: F,
		producer: G,
	) -> Result<(), ContextError>
	where
		T: crate::Any + MaybeTypeOf,
		U: crate::Any + TypeOf + MaybeTypeOf,
		F: Function<(Ref<T>,), Plain, Return = Result<U, std::string::String>>,
		G: Fn(
				&T,
				usize,
			)
				-> Result<Result<U, std::string::String>, crate::host::OpaqueProducerLimit>
			+ Send
			+ Sync
			+ 'static,
	{
		use crate::host::shared_producer::ProducerReceiver;
		use crate::runtime::FunctionHandler;
		let input = NativeType::of::<T>();
		let output = NativeType::of::<U>();
		let registered = self.opaque.types.get(&output.hash);
		if input.hash == output.hash
			|| !registered.is_some_and(|r| r.descriptor.type_id == output.id)
		{
			return Err(ContextError::OpaqueType {
				declared: output.info.into(),
				registered: registered.map(|r| r.descriptor.info.into()),
			});
		}
		let checked =
			move |packet: ProducerReceiver| -> Result<Value, VmError> { packet.produce(&producer) };
		let handler = FunctionHandler::typed::<_, (ProducerReceiver,), Plain>(checked)?;
		self.opaque.factories.try_reserve(1)?;
		self.opaque.producer_inputs.try_reserve(1)?;
		self.function(name, legacy).build_associated::<U>()?;
		let Some(ModuleAssociated {
			kind: ModuleAssociatedKind::Function(function),
			..
		}) = self.associated.last_mut()
		else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "shared constructor registration",
			});
		};
		function.alternate_host = Some(crate::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler,
			enrollment: HostEnrollment {
				signature: HostSignature {
					arity: 1,
					arguments: [
						HostType::OpaqueShared,
						HostType::Unit,
						HostType::Unit,
						HostType::Unit,
					],
					output: HostOutputKind::OpaqueResultString,
				},
				certificate: None,
			},
		});
		let key = Hash::associated_function(output.hash, Hash::ident(name));
		self.opaque.factories.try_insert(key, output)?;
		self.opaque.producer_inputs.try_insert(key, input)?;
		Ok(())
	}

	/// Register a shared receiver with no additional arguments. R uses the
	/// existing closed scalar or explicitly certified builtin output domain.
	///
	/// ```
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_method::<Object, _, _>("read", |_: &Object| 7i64, None).unwrap();
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_method::<Object, _, _>("read", |_: Object| 7i64, None).unwrap();
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_method::<Object, _, _>("read", |_: &mut Object| 7i64, None).unwrap();
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_method::<Object, _, _>("read", |_: &Object, _: i64| 7i64, None).unwrap();
	/// ```
	/// ```compile_fail
	/// #[derive(rune::Any)] struct Object;
	/// let mut module = rune::Module::new();
	/// module.opaque_method::<Object, _, _>("read", |_: &Object| Object, None).unwrap();
	/// ```
	pub fn opaque_method<T, F, R>(
		&mut self,
		name: &'static str,
		method: F,
		certificate: Option<OutputCertificate>,
	) -> Result<(), ContextError>
	where
		T: crate::Any + TypeOf + MaybeTypeOf,
		F: for<'a> Fn(&'a T) -> R + InstanceFunction<(Ref<T>,), Plain, Return = R>,
		R: HostOutput + MaybeTypeOf,
	{
		if let Some(registered) = self
			.opaque
			.types
			.get(&T::HASH)
			.filter(|r| r.descriptor.type_id != core::any::TypeId::of::<T>())
		{
			return Err(ContextError::OpaqueType {
				declared: T::ANY_TYPE_INFO.into(),
				registered: Some(registered.descriptor.info.into()),
			});
		}
		let data = AssociatedFunctionData::from_instance_function(name.to_instance()?, method)?;
		self.insert_associated_function(data, Docs::EMPTY, None)?;
		let Some(associated) = self.associated.last_mut() else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "host value method registration",
			});
		};
		let key = associated
			.name
			.kind
			.hash(associated.container)
			.with_function_parameters(associated.name.function_parameters);
		let ModuleAssociatedKind::Function(function) = &mut associated.kind else {
			return Err(ContextError::InternalAlreadyPresent {
				name: "host value method kind",
			});
		};
		function.host = Some(HostEnrollment {
			signature: HostSignature {
				arity: 1,
				arguments: [
					HostType::OpaqueShared,
					HostType::Unit,
					HostType::Unit,
					HostType::Unit,
				],
				output: R::SHAPE,
			},
			certificate,
		});
		self.opaque.methods.try_insert(key, NativeType::of::<T>())?;
		Ok(())
	}
}

fn opaque_result_value<T: crate::Any>(
	output: Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>,
) -> Result<Value, VmError> {
	let result = match output {
		Ok(Ok(native)) => Ok(Value::new(native)?),
		Ok(Err(message)) => Err(crate::to_value(message)?),
		Err(limit) => return Ok(Value::new(limit)?),
	};
	Ok(Value::try_from(result)?)
}

fn opaque_result_handler<T: crate::Any>(
	producer: impl Fn(
			&str,
			crate::host::OwnedTreeInput,
		) -> Result<Result<T, std::string::String>, crate::host::OpaqueProducerLimit>
		+ 'static
		+ Send
		+ Sync,
) -> crate::alloc::Result<crate::runtime::FunctionHandler> {
	use crate::host::OwnedTreeInput;
	use crate::runtime::FunctionHandler;
	let checked = move |name: &str, tree: OwnedTreeInput| opaque_result_value(producer(name, tree));
	FunctionHandler::typed::<_, (Ref<str>, OwnedTreeInput), Plain>(checked)
}

#[cfg(any(test, feature = "direct-host"))]
fn bind_direct(
	readers: &mut crate::alloc::Vec<crate::execution::domain::file::Reader>,
	function: &mut ModuleFunction,
	key: Hash,
	arity: u8,
) -> Result<(), ContextError> {
	use crate::host::{AlternateHost, InputPolicy};
	let original = function.handler.clone();
	let inactive = crate::runtime::FunctionHandler::new(|_, _, _, _| {
		Err(VmError::panic("direct handler outside a checked file"))
	})?;
	readers.try_reserve(1)?;
	function.alternate_host = Some(AlternateHost {
		policy: InputPolicy::Ordinary,
		wait: None,
		handler: inactive.clone(),
		enrollment: HostEnrollment {
			signature: HostSignature {
				arity,
				arguments: [HostType::Unit; 4],
				output: HostOutputKind::Direct,
			},
			certificate: None,
		},
	});
	readers.try_push(crate::execution::domain::file::Reader {
		hash: key,
		original: original.clone(),
		session: inactive,
		file: original,
	})?;
	Ok(())
}

#[cfg(test)]
mod associated_metadata_tests {
	use super::*;
	use crate::Context;

	#[derive(rune::Any)]
	#[rune(item = ::opaque_test)]
	struct Native(i64);

	#[derive(rune::Any)]
	#[rune(item = ::opaque_test, name = Native)]
	struct Impostor;

	#[rune::function(free, path = Native::make, opaque_factory)]
	fn make() -> Native {
		Native(42)
	}

	#[rune::function(instance, path = get, opaque_method)]
	fn get(value: &Native) -> i64 {
		value.0
	}

	#[rune::function(free, path = Impostor::make, opaque_factory)]
	fn impostor_factory() -> Impostor {
		Impostor
	}

	#[test]
	fn unary_tree_producer_requires_its_registered_native_type() {
		let mut module = Module::with_crate("opaque_test").unwrap();
		let vm = |_| Ok(Native(7));
		let owned = |_| Ok(Ok(Native(7)));
		assert!(matches!(
			module.opaque_tree_result_function("draw", vm, owned),
			Err(ContextError::OpaqueType {
				registered: None,
				..
			})
		));
		module.opaque_type::<Native>(|_| 0, |_, _| Ok(())).unwrap();
		assert!(matches!(
			module.opaque_tree_result_function("draw", |_| Ok(Impostor), |_| Ok(Ok(Impostor))),
			Err(ContextError::OpaqueType {
				registered: Some(_),
				..
			})
		));
		assert!(module.items.is_empty());
		assert!(module.opaque.factories.is_empty());
		module
			.opaque_tree_result_function("draw", vm, owned)
			.unwrap();
		assert!(matches!(
			module.opaque_tree_result_function("draw", vm, owned),
			Err(ContextError::ConflictingFunctionName { .. })
		));
		assert_eq!(module.items.len(), 1);
		assert_eq!(module.opaque.factories.len(), 1);
	}

	#[test]
	fn fallible_native_producer_checks_nominal_type_before_registration() {
		let mut module = Module::with_crate("opaque_test").unwrap();
		let legacy = |_: &mut dyn Memory, _: Address, _: usize, _: Output| Ok(());
		assert!(matches!(
			module.opaque_result_function("load", legacy, |_, _| Ok(Ok(Native(7)))),
			Err(ContextError::OpaqueType {
				registered: None,
				..
			})
		));
		assert!(module.items.is_empty());
		assert!(module.opaque.factories.is_empty());
		module.opaque_type::<Native>(|_| 0, |_, _| Ok(())).unwrap();
		assert!(matches!(
			module.opaque_result_function("load", legacy, |_, _| Ok(Ok(Impostor))),
			Err(ContextError::OpaqueType {
				registered: Some(_),
				..
			})
		));
		assert!(module.items.is_empty());
		assert!(module.opaque.factories.is_empty());
		module
			.opaque_result_function("load", legacy, |_, _| Ok(Ok(Native(7))))
			.unwrap();
		assert!(matches!(
			module.opaque_result_function("load", legacy, |_, _| Ok(Ok(Native(8)))),
			Err(ContextError::ConflictingFunctionName { .. })
		));
		assert_eq!(module.items.len(), 1);
		assert_eq!(module.opaque.factories.len(), 1);
	}

	#[rune::function(instance, path = checked_read, opaque_result_method)]
	fn checked_read(value: &Native) -> Result<i64, Impostor> {
		Ok(value.0)
	}

	#[derive(rune::Any)]
	#[rune(item = ::opaque_test)]
	struct ReadError;

	#[rune::function(instance, path = fallible_read, opaque_result_method)]
	fn fallible_read(value: &Native) -> Result<i64, ReadError> {
		Ok(value.0)
	}

	#[test]
	fn result_method_checks_error_type_before_installing_any_association() {
		let mut module = Module::with_crate("opaque_test").unwrap();
		module.opaque_type::<Native>(|_| 0, |_, _| Ok(())).unwrap();
		let before = (
			module.associated.len(),
			module.names.len(),
			module.opaque.methods.len(),
		);
		assert!(matches!(
			module.function_meta(fallible_read),
			Err(ContextError::OpaqueType {
				registered: None,
				..
			})
		));
		assert!(matches!(
			module.function_meta(checked_read),
			Err(ContextError::OpaqueType {
				registered: Some(_),
				..
			})
		));
		assert_eq!(
			before,
			(
				module.associated.len(),
				module.names.len(),
				module.opaque.methods.len()
			)
		);
		assert!(module.opaque.method_errors.is_empty());
	}

	#[test]
	fn mismatched_and_duplicate_proofs_leave_the_original_association() {
		let mut module = Module::with_crate("opaque_test").unwrap();
		assert!(matches!(
			module.function_meta(make),
			Err(ContextError::OpaqueType {
				registered: None,
				..
			})
		));
		assert!(module.opaque.factories.is_empty());
		module.opaque_type::<Native>(|_| 0, |_, _| Ok(())).unwrap();
		assert_eq!(Native::HASH, Impostor::HASH);
		assert!(matches!(
			module.function_meta(impostor_factory),
			Err(ContextError::OpaqueType {
				registered: Some(_),
				..
			})
		));
		assert!(module.opaque.factories.is_empty());
		module.function_meta(make).unwrap();
		module.function_meta(get).unwrap();
		let before = (module.associated.len(), module.names.len());
		for meta in [make as FunctionMeta, get] {
			assert!(matches!(
				module.function_meta(meta),
				Err(ContextError::ConflictingInstanceFunction { .. })
			));
		}
		assert_eq!((module.associated.len(), module.names.len()), before);
		let associated = Hash::associated_function(Native::HASH, Hash::ident("make"));
		let path = ItemBuf::with_crate_item("opaque_test", ["Native", "make"]).unwrap();
		let path = Hash::type_hash(&path);
		let mut context = Context::new();
		context.install(module).unwrap();
		let binding = context.host(associated).unwrap();
		assert!(binding
			.handler
			.same_allocation(context.lookup_function(path).unwrap()));
		assert_eq!(binding.signature.output, HostOutputKind::OpaqueOwned);
	}
}
