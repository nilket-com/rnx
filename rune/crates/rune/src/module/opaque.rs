//! Typed native-object enrollment; no owned or mutable receiver API is provided.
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
				await_only: false,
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
			await_only: false,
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
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, out| {
			Function::<(OwnedTreeInput,), Plain>::call(&checked, stack, addr, args, out)
		})?;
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
			await_only: false,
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
		let handler = FunctionHandler::new(move |stack, addr, args, out| {
			Function::<(ProducerReceiver, crate::host::ColumnSelection, ()), Plain>::call(
				&checked, stack, addr, args, out,
			)
		})?;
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
			await_only: false,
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
		let file = crate::runtime::FunctionHandler::new(move |stack, addr, args, out| {
			Function::<(ProducerReceiver,), Plain>::call(&checked, stack, addr, args, out)
		})?;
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
		let file = FunctionHandler::new(move |stack, addr, args, out| {
			Function::<(ProducerReceiver, Value), Plain>::call(&checked, stack, addr, args, out)
		})?;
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
		let file = crate::runtime::FunctionHandler::new(move |stack, addr, args, out| {
			Function::<(ProducerReceiver, NameSelection), Plain>::call(
				&checked, stack, addr, args, out,
			)
		})?;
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
			await_only: false,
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
		let handler = FunctionHandler::new(move |stack, addr, args, out| {
			Function::<(ProducerReceiver,), Plain>::call(&checked, stack, addr, args, out)
		})?;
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
			await_only: false,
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
	FunctionHandler::new(move |stack, addr, args, out| {
		Function::<(Ref<str>, OwnedTreeInput), Plain>::call(&checked, stack, addr, args, out)
	})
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
