use core::marker::PhantomData;

use crate as rune;
use crate::alloc::prelude::*;
use crate::alloc::{self, HashMap, HashSet};
use crate::compile::context::{AttributeMacroHandler, MacroHandler};
use crate::compile::{self, meta, ContextError, Docs, Named};
use crate::function::{Function, FunctionKind, InstanceFunction, Plain};
use crate::function_meta::{
	Associated, AssociatedFunctionData, AssociatedName, FunctionArgs, FunctionBuilder,
	FunctionData, FunctionMeta, FunctionMetaKind, MacroMeta, MacroMetaKind, ToFieldFunction,
	ToInstance,
};
use crate::item::IntoComponent;
use crate::macros::{MacroContext, TokenStream};
use crate::module::DocFunction;
use crate::runtime::{
	Address, AnyTypeInfo, ConstConstructImpl, MaybeTypeOf, Memory, Output, Protocol, ToConstValue,
	TypeHash, TypeOf, VmError,
};
use crate::{Hash, Item, ItemBuf};

use super::{
	AssociatedKey, InstallWith, ItemFnMut, ItemMut, ModuleAssociated, ModuleAssociatedKind,
	ModuleAttributeMacro, ModuleConstantBuilder, ModuleFunction, ModuleFunctionBuilder, ModuleItem,
	ModuleItemCommon, ModuleItemKind, ModuleMacro, ModuleMeta, ModuleRawFunctionBuilder,
	ModuleReexport, ModuleTrait, ModuleTraitImpl, ModuleType, TraitMut, TypeMut, TypeSpecification,
	VariantMut,
};

#[cfg(feature = "execution")]
#[path = "opaque.rs"]
mod opaque_api;

#[derive(Debug, TryClone, PartialEq, Eq, Hash)]
enum Name {
	/// An associated key.
	Associated(AssociatedKey),
	/// A regular item.
	Item(Hash),
	/// A macro.
	Macro(Hash),
	/// An attribute macro.
	AttributeMacro(Hash),
	/// A conflicting trait implementation.
	TraitImpl(Hash, Hash),
}

/// A [`Module`] that is a collection of native functions and types.
///
/// Needs to be installed into a [Context][crate::compile::Context] using
/// [Context::install][crate::compile::Context::install].
#[derive(Default)]
pub struct Module {
	/// Candidates consumed only by the checked-file installer.
	#[cfg(feature = "execution")]
	pub(crate) file_readers: Vec<crate::execution::domain::file::Reader>,
	#[cfg(feature = "execution")]
	pub(crate) opaque: crate::function::host::opaque::State,
	/// Uniqueness checks.
	names: HashSet<Name>,
	/// A special identifier for this module, which will cause it to not conflict if installed multiple times.
	pub(crate) unique: Option<&'static str>,
	/// The name of the module.
	pub(crate) item: ItemBuf,
	/// Modules of this one that are written in Rune, by name.
	pub(crate) scripts: Vec<(&'static str, &'static str)>,
	/// Functions.
	pub(crate) items: Vec<ModuleItem>,
	/// Associated items.
	pub(crate) associated: Vec<ModuleAssociated>,
	/// Registered types.
	pub(crate) types: Vec<ModuleType>,
	/// Type hash to types mapping.
	pub(crate) types_hash: HashMap<Hash, usize>,
	/// A trait registered in the current module.
	pub(crate) traits: Vec<ModuleTrait>,
	/// A trait implementation registered in the current module.
	pub(crate) trait_impls: Vec<ModuleTraitImpl>,
	/// A re-export in the current module.
	pub(crate) reexports: Vec<ModuleReexport>,
	/// Execution core: this module registers the std stdio `println` builtin.
	#[cfg(feature = "execution")]
	pub(crate) stdio_println: bool,
	#[cfg(feature = "execution")]
	pub(crate) stdio_print: bool,
	#[cfg(feature = "execution")]
	pub(crate) stdio_dbg: bool,
	/// Execution core: this module/context certifies the std panic builtin.
	#[cfg(feature = "execution")]
	pub(crate) panic: bool,
	/// Execution core: this module/context certifies String::from.
	#[cfg(feature = "execution")]
	pub(crate) string_from: bool,
	#[cfg(feature = "execution")]
	pub(crate) vec_constructors: bool,
	#[cfg(feature = "execution")]
	pub(crate) vec_resize: bool,
	#[cfg(feature = "execution")]
	pub(crate) bytes_prefix: usize,
	#[cfg(feature = "execution")]
	pub(crate) byte_originals: Vec<(usize, Hash, crate::runtime::FunctionHandler)>,
	#[cfg(feature = "execution")]
	pub(crate) clone: u8,
	/// Private stock numeric pair markers, never set by user registration APIs.
	#[cfg(feature = "execution")]
	pub(crate) numeric: u8,
	#[cfg(feature = "execution")]
	pub(crate) sort_by: bool,
	/// Private C12 iterator provider markers (`function::iter::marker`), never set by
	/// user registration APIs.
	#[cfg(feature = "execution")]
	pub(crate) iter: u8,
	#[cfg(feature = "execution")]
	pub(crate) text: u8,
	#[cfg(feature = "execution")]
	pub(crate) pipeline: u8,
	/// Private C17a provider markers (`function::variant::marker`), never set by
	/// user registration APIs.
	#[cfg(feature = "execution")]
	pub(crate) variant: u8,
	/// Private C17b provider markers (`function::object::marker`), never set by
	/// user registration APIs.
	#[cfg(feature = "execution")]
	pub(crate) object: u8,
	/// Private C17c receiver markers (`function::number::marker`), never set by
	/// user registration APIs.
	#[cfg(feature = "execution")]
	pub(crate) number: u8,
	/// Constant constructors.
	pub(crate) construct: Vec<(Hash, AnyTypeInfo, ConstConstructImpl)>,
	/// Defines construct hashes.
	pub(crate) construct_hash: HashSet<Hash>,
	/// Module level metadata.
	pub(crate) common: ModuleItemCommon,
}

// Keep examples aligned with the repository's tab indentation convention.
#[allow(clippy::tabs_in_doc_comments)]
impl Module {
	/// Enroll an environment-free synchronous Rust Fn for the unstable execution core.
	/// The host promises no callbacks, stock interface-environment use or reentry.
	/// No certificate is published until the complete Context installation succeeds.
	/// Host duration and capture allocations are outside script fuel/store budgets.
	/// Borrowed strings use call-local snapshots; pointer identity across calls is not promised.
	/// Dynamic Value outputs install the stock handler but remain undeclared for new.
	/// Use [`Self::host_function_with_output`] to certify every possible output.
	/// An undeclared host binding refuses before argument arity or type checks.
	///
	/// The closed signature excludes owned input.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |s: std::string::String| -> i64 { s.len() as i64 }).unwrap();
	/// ```
	///
	/// The closed signature excludes mutable input.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |s: &mut str| -> i64 { s.len() as i64 }).unwrap();
	/// ```
	///
	/// The closed signature excludes aggregate input.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |v: std::vec::Vec<i64>| -> i64 { v.len() as i64 }).unwrap();
	/// ```
	///
	/// The closed signature excludes nested output.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || -> Option<Option<i64>> { Some(Some(1)) }).unwrap();
	/// ```
	///
	/// The closed signature excludes async output.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || async { 1i64 }).unwrap();
	/// ```
	///
	/// The closed signature excludes optional dynamic output.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || -> Option<rune::Value> { None }).unwrap();
	/// ```
	///
	/// The closed signature excludes dynamic non-String error.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || -> Result<rune::Value, bool> { Err(false) }).unwrap();
	/// ```
	///
	/// The closed signature excludes dynamic error payload.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || -> Result<rune::Value, rune::Value> { Err(rune::Value::from(())) }).unwrap();
	/// ```
	///
	/// The closed signature excludes nested dynamic output.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || -> Result<Result<rune::Value, std::string::String>, std::string::String> { Err("no".into()) }).unwrap();
	/// ```
	///
	/// The closed signature excludes owned dynamic input.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |_: rune::Value| ()).unwrap();
	/// ```
	///
	/// The closed signature excludes borrowed dynamic input.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |_: &rune::Value| ()).unwrap();
	/// ```
	///
	/// The closed signature excludes mutable dynamic input.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |_: &mut rune::Value| ()).unwrap();
	/// ```
	///
	/// The closed signature excludes async dynamic output.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", || async { rune::Value::from(()) }).unwrap();
	/// ```
	///
	/// The closed signature excludes five inputs.
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function("unsupported", |a: i64, b: i64, c: i64, d: i64, e: i64| a+b+c+d+e).unwrap();
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function<F, A, N>(&mut self, name: N, f: F) -> Result<ItemFnMut<'_>, ContextError>
	where
		F: crate::function::host::HostFunction<A, Return: MaybeTypeOf>,
		A: FunctionArgs,
		N: IntoComponent,
	{
		let signature = F::signature();
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, f)?;
		data.host = Some(crate::function::host::HostEnrollment {
			signature,
			certificate: None,
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Enroll a dynamic output with an immutable, trusted shape certificate.
	/// Every declared shape must be importable. `Result<Value, String>` requires
	/// an explicit outer `Result(shape, String)` node. Invalid declarations still
	/// install the runtime handler; execution calls refuse before execution.
	///
	/// The host promises readable, owned, acyclic snapshots with no externally
	/// mutable aliases. Internal DAG sharing is preserved. Contract violations
	/// detected by the cold importer are Host errors after the host call, never
	/// unsupported-program signals and never permission to retry on the legacy VM.
	///
	/// ```
	/// # fn main() -> Result<(), rune::ContextError> {
	/// let mut module = rune::Module::new();
	/// module.host_function_with_output(
	/// 	"document",
	/// 	|| Ok::<rune::Value, std::string::String>(rune::Value::from(())),
	/// 	rune::host::OutputCertificate::JSON_RESULT,
	/// )?;
	/// # Ok(())
	/// # }
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function_with_output<F, A, N>(
		&mut self,
		name: N,
		f: F,
		certificate: crate::function::host::OutputCertificate,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		F: crate::function::host::HostFunction<A, Return: MaybeTypeOf>,
		A: FunctionArgs,
		N: IntoComponent,
	{
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, f)?;
		data.host = Some(crate::function::host::HostEnrollment {
			signature: F::signature(),
			certificate: Some(certificate),
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Keep the legacy handler and consume a closed document directly into the
	/// execution Store. Only one borrowed string is admitted as input; the return
	/// packet is transport, never a script-visible native object.
	/// ```
	/// use rune::host::{OwnedOutputSource, OwnedTreeOutput, OutputNode};
	/// struct Document(bool);
	/// impl OwnedOutputSource for Document {
	///     type Array = std::iter::Empty<Self>;
	///     type Object = std::iter::Empty<(String, Self)>;
	///     fn into_node(self) -> OutputNode<Self> {
	///         if self.0 { OutputNode::Result { success: true, value: Self(false) } }
	///         else { OutputNode::I64(7) }
	///     }
	/// }
	/// let mut module = rune::Module::new();
	/// module.host_function_owned_output("document", |_: &str| 7i64,
	///     |_: &str| -> Result<OwnedTreeOutput, rune::runtime::VmError> {
	///         Ok(OwnedTreeOutput::new(Document(true))?)
	///     }).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function_owned_output("document", |_: &str| (),
	///     |_: i64| -> Result<rune::host::OwnedTreeOutput, rune::runtime::VmError> { todo!() });
	/// ```
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function_owned_output("document", |_: &str| (),
	///     |_: &str, _: &str| -> Result<rune::host::OwnedTreeOutput, rune::runtime::VmError> { todo!() });
	/// ```
	/// ```compile_fail,E0277
	/// let mut module = rune::Module::new();
	/// module.host_function_owned_output("document", |_: &str| (), |_: &str| 7i64);
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function_owned_output<N, F, A, G>(
		&mut self,
		name: N,
		legacy: F,
		adapter: G,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::HostFunction<
			(crate::function::Ref<str>,),
			Return = Result<crate::function::host::OwnedTreeOutput, crate::runtime::VmError>,
		>,
	{
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, legacy)?;
		let signature = G::signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate: None,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Keep the legacy handler and enroll a separate string-only execution adapter.
	/// The adapter accepts only a final StringOrRejected argument, optionally
	/// preceded by a borrowed path or an i64. The output promise is independent.
	/// The compiling twin differs only in the adapter argument order.
	/// ```
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: &str, _: rune::Value| (),
	///     |_: &str, _: StringOrRejected| (), None).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: &str, _: rune::Value| (),
	///     |_: StringOrRejected, _: &str| (), None).unwrap();
	/// ```
	/// ```
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: i64, _: rune::Value| (),
	///     |_: i64, _: StringOrRejected| (), None).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: i64, _: rune::Value| (),
	///     |_: StringOrRejected, _: i64| (), None).unwrap();
	/// ```
	/// ```
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: i64, _: rune::Value| (),
	///     |_: i64, _: StringOrRejected| (), None).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: i64, _: rune::Value| (),
	///     |_: i64, _: StringOrRejected, _: i64| (), None).unwrap();
	/// ```
	/// ```
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: i64, _: rune::Value| (),
	///     |_: i64, _: StringOrRejected| (), None).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::StringOrRejected;
	/// let mut m = rune::Module::new();
	/// m.host_function_string_input("input", |_: i64, _: rune::Value| (),
	///     |_: bool, _: StringOrRejected| (), None).unwrap();
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function_string_input<N, F, A, G, B>(
		&mut self,
		name: N,
		legacy: F,
		adapter: G,
		certificate: Option<crate::function::host::OutputCertificate>,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::StringInputFunction<B, Return: MaybeTypeOf>,
		B: FunctionArgs,
	{
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, legacy)?;
		let signature = G::string_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: crate::function::host::InputPolicy::TextLast,
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_binary_input<N, F, A, G, B>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
		certificate: Option<crate::function::host::OutputCertificate>,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::BinaryInputFunction<B, Return: MaybeTypeOf>,
		B: FunctionArgs,
	{
		use crate::function::host::InputPolicy;
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, vm_handler)?;
		let signature = G::binary_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: if certificate == Some(crate::host::OutputCertificate::WEB_RESPONSE) {
				InputPolicy::WebLast
			} else {
				InputPolicy::BytesLast
			},
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Keep the legacy handler and enroll a sealed, single owned-tree adapter.
	/// The packet is input-only and cannot be combined with other arguments.
	///
	/// ```
	/// use rune::host::OwnedTreeInput;
	/// let mut m = rune::Module::new();
	/// m.host_function_tree_input("tree", |_: rune::Value| (),
	///     |_: OwnedTreeInput| ()).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::OwnedTreeInput;
	/// let mut m = rune::Module::new();
	/// m.host_function_tree_input("tree", |_: rune::Value| (),
	///     |_: OwnedTreeInput, _: i64| ()).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::OwnedTreeInput;
	/// let mut m = rune::Module::new();
	/// m.host_function_tree_input("tree", |_: rune::Value| (),
	///     |value: OwnedTreeInput| value).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::host::OwnedTreeInput;
	/// let mut m = rune::Module::new();
	/// m.host_function("tree", |_: OwnedTreeInput| ()).unwrap();
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function_tree_input<N, F, A, G>(
		&mut self,
		name: N,
		legacy: F,
		adapter: G,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::TreeInputFunction<
			(crate::function::host::OwnedTreeInput,),
			Return: MaybeTypeOf,
		>,
	{
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, legacy)?;
		let signature = G::tree_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate: None,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_binary_tree<N, F, A, G>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::TreeInputFunction<
			(crate::function::host::OwnedTreeInput,),
			Return: MaybeTypeOf,
		>,
	{
		use crate::function::host::InputPolicy;
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, vm_handler)?;
		let signature = G::tree_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: InputPolicy::TreeBytes,
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate: None,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Enroll one of the sealed mixed owned-tree input signatures.
	/// Packets remain input-only; dynamic outputs require a certificate.
	/// ```compile_fail,E0277
	/// use rune::{Module, Value};
	/// use rune::host::OwnedTreeInput;
	/// let mut m = Module::new();
	/// m.host_function_tree_inputs("bad", |_: Value| (),
	///     |_: i64, _: OwnedTreeInput| (), None).unwrap();
	/// ```
	/// ```compile_fail,E0277
	/// use rune::{Module, Value};
	/// use rune::host::OwnedTreeInput;
	/// let mut m = Module::new();
	/// m.host_function_tree_inputs("bad", |_: Value| (),
	///     |tree: OwnedTreeInput, _: &str| tree, None);
	/// ```
	/// ```compile_fail,E0277
	/// use rune::{Module, Value, VmError};
	/// use rune::host::OwnedTreeInput;
	/// let mut m = Module::new();
	/// m.host_function_tree_inputs("nested", |_: Value| (),
	///     |_: OwnedTreeInput, _: &str| -> Result<Result<bool, String>, VmError> { Ok(Ok(true)) }, None);
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function_tree_inputs<N, F, A, G, B>(
		&mut self,
		name: N,
		legacy: F,
		adapter: G,
		certificate: Option<crate::function::host::OutputCertificate>,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::MixedTreeInputFunction<B, Return: MaybeTypeOf>,
		B: FunctionArgs,
	{
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, legacy)?;
		let signature = G::tree_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_binary_trees<N, F, A, G, B>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
		certificate: Option<crate::function::host::OutputCertificate>,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::MixedTreeInputFunction<B, Return: MaybeTypeOf>,
		B: FunctionArgs,
	{
		use crate::function::host::InputPolicy;
		let mut data = FunctionData::new::<N, F, A, crate::function::Plain>(name, vm_handler)?;
		let signature = G::tree_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: if certificate == Some(crate::host::OutputCertificate::WEB_RESPONSE) {
				InputPolicy::WebTree
			} else if signature.arity == 2
				&& signature.arguments[0] == crate::host::HostType::OwnedTreeInput
				&& signature.arguments[1] == crate::host::HostType::String
			{
				InputPolicy::ObjectFirst
			} else {
				InputPolicy::TreeBytes
			},
			wait: None,
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate,
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Declare a synchronous byte producer.
	/// The alternate must return an owned snapshot matching the certificate,
	/// rooted at Result(ok, String) with at least one Bytes node.
	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_producer<N, F, A, G, B>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
		certificate: crate::host::OutputCertificate,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::HostFunction<B>,
		B: FunctionArgs,
	{
		let data = FunctionData::new::<N, F, A, crate::function::Plain>(name, vm_handler)?;
		self.install_producer(data, adapter, G::signature(), certificate, None)
	}

	/// Declare a synchronous byte producer with owned tree arguments.
	/// The alternate must return an owned snapshot matching the certificate,
	/// rooted at Result(ok, String) with at least one Bytes node.
	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_producer_trees<N, F, A, G, B>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
		certificate: crate::host::OutputCertificate,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::MixedTreeInputFunction<B>,
		B: FunctionArgs,
	{
		let data = FunctionData::new::<N, F, A, crate::function::Plain>(name, vm_handler)?;
		self.install_producer(data, adapter, G::tree_signature(), certificate, None)
	}

	/// Declare a byte producer for an immediate await.
	/// The alternate must return an owned snapshot matching the certificate,
	/// rooted at Result(ok, String) with at least one Bytes node.
	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_producer_await<N, F, A, G, B>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
		certificate: crate::host::OutputCertificate,
		wait: crate::function::host::HostWait,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Async, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::AwaitHostFunction<B>,
		B: FunctionArgs,
	{
		let data = FunctionData::new::<N, F, A, crate::function::Async>(name, vm_handler)?;
		self.install_producer(data, adapter, G::await_signature(), certificate, Some(wait))
	}

	#[cfg(feature = "execution")]
	fn install_producer<G, B, K>(
		&mut self,
		mut data: FunctionData,
		adapter: G,
		signature: crate::function::host::HostSignature,
		certificate: crate::host::OutputCertificate,
		wait: Option<crate::function::host::HostWait>,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		G: Function<B, K>,
		B: FunctionArgs,
		K: 'static,
	{
		use crate::function::host::{AlternateHost, HostEnrollment, HostType, InputPolicy};
		let policy = if signature.arguments.contains(&HostType::OwnedTreeInput) {
			InputPolicy::ProducerTree
		} else {
			InputPolicy::Producer
		};
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(AlternateHost {
			policy,
			wait,
			handler,
			enrollment: HostEnrollment {
				signature,
				certificate: Some(certificate),
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Enroll an async host function. A call checks its arguments and starts the
	/// work, which owns its input and cannot call back into the script. The
	/// engine drives the future of the adapter with `wait`, and drops it to end
	/// it. The embedder's `wait` finds the runtime of the invocation itself.
	///
	/// ```
	/// # use rune::{Module, Value, VmError};
	/// # fn main() -> Result<(), rune::ContextError> {
	/// let mut m = Module::new();
	/// m.host_function_await("f", |n: i64| async move { n },
	///     |n: i64| async move { Ok::<_, VmError>(Value::from(n)) },
	///     rune::host::OutputCertificate {
	///         nodes: &[rune::host::OutputShape::Scalar(rune::host::HostType::I64)],
	///         root: 0,
	///     }, rune::host::without_waiting)?;
	/// # Ok(()) }
	/// ```
	///
	/// The original function must really be asynchronous, independently of its docs.
	/// ```compile_fail
	/// # use rune::{Module, Value, VmError};
	/// # let mut m = Module::new();
	/// m.host_function_await("f", |n: i64| n,
	///     |n: i64| async move { Ok::<_, VmError>(Value::from(n)) },
	///     rune::host::OutputCertificate::JSON_RESULT, rune::host::without_waiting);
	/// ```
	/// The adapter must give a future too, with a terminal result.
	/// ```compile_fail
	/// # use rune::{Module, Value, VmError};
	/// # let mut m = Module::new();
	/// m.host_function_await("f", |n: i64| async move { n },
	///     |n: i64| Ok::<_, VmError>(Value::from(n)),
	///     rune::host::OutputCertificate::JSON_RESULT, rune::host::without_waiting);
	/// ```
	/// The input set is closed; an arbitrary dynamic value is not a waiting input.
	/// ```compile_fail
	/// # use rune::{Module, Value, VmError};
	/// # let mut m = Module::new();
	/// m.host_function_await("f", |n: Value| async move { n },
	///     |n: Value| async move { Ok::<_, VmError>(n) },
	///     rune::host::OutputCertificate::JSON_RESULT, rune::host::without_waiting);
	/// ```
	#[cfg(feature = "execution")]
	pub fn host_function_await<N, F, A, G, B>(
		&mut self,
		name: N,
		legacy: F,
		adapter: G,
		certificate: crate::function::host::OutputCertificate,
		wait: crate::function::host::HostWait,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Async, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::AwaitHostFunction<B>,
		B: FunctionArgs,
	{
		let mut data = FunctionData::new::<N, F, A, crate::function::Async>(name, legacy)?;
		let signature = G::await_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: crate::function::host::InputPolicy::Ordinary,
			wait: Some(wait),
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate: Some(certificate),
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	#[doc(hidden)]
	#[cfg(feature = "execution")]
	pub fn host_function_binary_await<N, F, A, G>(
		&mut self,
		name: N,
		vm_handler: F,
		adapter: G,
		certificate: crate::function::host::OutputCertificate,
		wait: crate::function::host::HostWait,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: IntoComponent,
		F: Function<A, crate::function::Async, Return: MaybeTypeOf>,
		A: FunctionArgs,
		G: crate::function::host::AwaitHostFunction<(
			crate::function::Ref<str>,
			crate::function::Ref<str>,
			crate::host::OwnedTreeInput,
		)>,
	{
		use crate::function::host::InputPolicy;
		let mut data = FunctionData::new::<N, F, A, crate::function::Async>(name, vm_handler)?;
		let signature = G::await_signature();
		let handler = crate::runtime::FunctionHandler::new(move |stack, addr, args, output| {
			adapter.call(stack, addr, args, output)
		})?;
		data.alternate_host = Some(crate::function::host::AlternateHost {
			policy: InputPolicy::TreeBytes,
			wait: Some(wait),
			handler,
			enrollment: crate::function::host::HostEnrollment {
				signature,
				certificate: Some(certificate),
			},
		});
		self.function_inner(data, Docs::EMPTY, None)
	}

	/// Create an empty module for the root path.
	pub fn new() -> Self {
		Self::default()
	}

	/// Modify the current module to utilize a special identifier.
	///
	/// TODO: Deprecate after next major release.
	#[doc(hidden)]
	pub fn with_unique(self, id: &'static str) -> Self {
		Self {
			unique: Some(id),
			..self
		}
	}

	/// Construct a new module for the given item.
	pub fn with_item(iter: impl IntoIterator<Item: IntoComponent>) -> Result<Self, ContextError> {
		Ok(Self::inner_new(ItemBuf::with_item(iter)?))
	}

	/// Construct a new module for the given crate.
	pub fn with_crate(name: &str) -> Result<Self, ContextError> {
		Ok(Self::inner_new(ItemBuf::with_crate(name)?))
	}

	/// Construct a new module for the given crate.
	pub fn with_crate_item(
		name: &str,
		iter: impl IntoIterator<Item: IntoComponent>,
	) -> Result<Self, ContextError> {
		Ok(Self::inner_new(ItemBuf::with_crate_item(name, iter)?))
	}

	/// Construct a new module from the given module meta.
	pub fn from_meta(module_meta: ModuleMeta) -> Result<Self, ContextError> {
		let meta = module_meta()?;
		let mut m = Self::inner_new(meta.item.try_to_owned()?);
		m.item_mut().static_docs(meta.docs)?;
		Ok(m)
	}

	fn inner_new(item: ItemBuf) -> Self {
		Self {
			#[cfg(feature = "execution")]
			file_readers: Vec::new(),
			#[cfg(feature = "execution")]
			opaque: Default::default(),
			names: HashSet::new(),
			unique: None,
			item,
			scripts: Vec::new(),
			items: Vec::new(),
			associated: Vec::new(),
			types: Vec::new(),
			traits: Vec::new(),
			trait_impls: Vec::new(),
			types_hash: HashMap::new(),
			reexports: Vec::new(),
			#[cfg(feature = "execution")]
			stdio_println: false,
			#[cfg(feature = "execution")]
			stdio_print: false,
			#[cfg(feature = "execution")]
			stdio_dbg: false,
			#[cfg(feature = "execution")]
			panic: false,
			#[cfg(feature = "execution")]
			string_from: false,
			#[cfg(feature = "execution")]
			vec_constructors: false,
			#[cfg(feature = "execution")]
			vec_resize: false,
			#[cfg(feature = "execution")]
			bytes_prefix: 0,
			#[cfg(feature = "execution")]
			byte_originals: Vec::new(),
			#[cfg(feature = "execution")]
			clone: 0,
			#[cfg(feature = "execution")]
			numeric: 0,
			#[cfg(feature = "execution")]
			sort_by: false,
			#[cfg(feature = "execution")]
			iter: 0,
			#[cfg(feature = "execution")]
			text: 0,
			#[cfg(feature = "execution")]
			pipeline: 0,
			#[cfg(feature = "execution")]
			variant: 0,
			#[cfg(feature = "execution")]
			object: 0,
			#[cfg(feature = "execution")]
			number: 0,
			construct: Vec::new(),
			construct_hash: HashSet::new(),
			common: ModuleItemCommon {
				docs: Docs::EMPTY,
				deprecated: None,
			},
		}
	}

	/// Add a module that is written in Rune to the crate of this module.
	///
	/// Its source is compiled with each program that names it, and is no part
	/// of any other. It can use the native items of the crate through `super`
	/// or by their full path. Installing it is refused if this module is not
	/// the root of a crate, or if the crate has another item of that name.
	///
	/// # Examples
	///
	/// ```
	/// use rune::Module;
	///
	/// let mut module = Module::with_crate("shapes")?;
	/// module.script("square", "pub fn area(side) { side * side }")?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn script(&mut self, name: &'static str, source: &'static str) -> Result<(), ContextError> {
		self.scripts.try_push((name, source))?;
		Ok(())
	}

	/// Mutate item-level properties for this module.
	pub fn item_mut(&mut self) -> ItemMut<'_> {
		ItemMut {
			docs: &mut self.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut self.common.deprecated,
		}
	}

	/// Register a type. Registering a type is mandatory in order to register
	/// instance functions using that type.
	///
	/// This will allow the type to be used within scripts, using the item named
	/// here.
	///
	/// # Examples
	///
	/// ```
	/// use rune::{Any, Context, Module};
	///
	/// #[derive(Any)]
	/// struct MyBytes {
	/// 	queue: Vec<String>,
	/// }
	///
	/// impl MyBytes {
	/// 	#[rune::function]
	/// 	fn len(&self) -> usize {
	/// 		self.queue.len()
	/// 	}
	/// }
	///
	/// // Register `len` without registering a type.
	/// let mut m = Module::default();
	/// // Note: cannot do this until we have registered a type.
	/// m.function_meta(MyBytes::len)?;
	///
	/// let mut context = rune::Context::new();
	/// assert!(context.install(m).is_err());
	///
	/// // Register `len` properly.
	/// let mut m = Module::default();
	///
	/// m.ty::<MyBytes>()?;
	/// m.function_meta(MyBytes::len)?;
	///
	/// let mut context = Context::new();
	/// assert!(context.install(m).is_ok());
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn ty<T>(&mut self) -> Result<TypeMut<'_, T>, ContextError>
	where
		T: ?Sized + TypeOf + Named + InstallWith,
	{
		if !self.names.try_insert(Name::Item(T::HASH))? {
			return Err(ContextError::ConflictingType {
				item: T::ITEM.try_to_owned()?,
				type_info: T::type_info(),
				hash: T::HASH,
			});
		}

		let index = self.types.len();
		self.types_hash.try_insert(T::HASH, index)?;

		self.types.try_push(ModuleType {
			item: T::ITEM.try_to_owned()?,
			hash: T::HASH,
			common: ModuleItemCommon {
				docs: Docs::EMPTY,
				deprecated: None,
			},
			type_parameters: T::PARAMETERS,
			type_info: T::type_info(),
			spec: None,
			constructor: None,
		})?;

		T::install_with(self)?;

		let ty = self.types.last_mut().unwrap();

		Ok(TypeMut {
			docs: &mut ty.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut ty.common.deprecated,
			spec: &mut ty.spec,
			constructor: &mut ty.constructor,
			item: &ty.item,
			_marker: PhantomData,
		})
	}

	/// Accessor to modify type metadata such as documentaiton, fields, variants.
	pub fn type_meta<T>(&mut self) -> Result<TypeMut<'_, T>, ContextError>
	where
		T: ?Sized + TypeOf + Named,
	{
		let type_hash = T::HASH;

		let Some(ty) = self.types_hash.get(&type_hash).map(|&i| &mut self.types[i]) else {
			let full_name = T::display().try_to_string()?;

			return Err(ContextError::MissingType {
				item: ItemBuf::with_item(&[full_name])?,
				type_info: T::type_info(),
			});
		};

		Ok(TypeMut {
			docs: &mut ty.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut ty.common.deprecated,
			spec: &mut ty.spec,
			constructor: &mut ty.constructor,
			item: &ty.item,
			_marker: PhantomData,
		})
	}

	/// Access variant metadata for the given type and the index of its variant.
	pub fn variant_meta<T>(&mut self, index: usize) -> Result<VariantMut<'_, T>, ContextError>
	where
		T: ?Sized + TypeOf + Named,
	{
		let type_hash = T::HASH;

		let Some(ty) = self.types_hash.get(&type_hash).map(|&i| &mut self.types[i]) else {
			let full_name = T::display().try_to_string()?;

			return Err(ContextError::MissingType {
				item: ItemBuf::with_item(&[full_name])?,
				type_info: T::type_info(),
			});
		};

		let Some(TypeSpecification::Enum(en)) = &mut ty.spec else {
			let full_name = T::display().try_to_string()?;

			return Err(ContextError::MissingEnum {
				item: ItemBuf::with_item(&[full_name])?,
				type_info: T::type_info(),
			});
		};

		let Some(variant) = en.variants.get_mut(index) else {
			return Err(ContextError::MissingVariant {
				type_info: T::type_info(),
				index,
			});
		};

		Ok(VariantMut {
			name: variant.name,
			docs: &mut variant.docs,
			fields: &mut variant.fields,
			constructor: &mut variant.constructor,
			_marker: PhantomData,
		})
	}

	/// Register a constant value, at a crate, module or associated level.
	///
	/// # Examples
	///
	/// ```
	/// use rune::{docstring, Any, Module};
	///
	/// let mut module = Module::default();
	///
	/// #[derive(Any)]
	/// struct MyType;
	///
	/// module.constant("TEN", 10)
	/// 	.build()?
	/// 	.docs(docstring! {
	/// 		/// A global ten value.
	/// 	});
	///
	/// module.constant("VEC", [1, 2, 3].as_slice())
	/// 	.build()?;
	///
	/// module.constant("TEN", 10)
	/// 	.build_associated::<MyType>()?
	/// 	.docs(docstring! {
	/// 		/// Ten which looks like an associated constant.
	/// 	});
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn constant<N, V>(&mut self, name: N, value: V) -> ModuleConstantBuilder<'_, N, V>
	where
		V: TypeHash + TypeOf + ToConstValue,
	{
		ModuleConstantBuilder {
			module: self,
			name,
			value,
		}
	}

	pub(super) fn insert_constant<N, V>(
		&mut self,
		name: N,
		value: V,
	) -> Result<ItemMut<'_>, ContextError>
	where
		N: IntoComponent,
		V: TypeHash + TypeOf + ToConstValue,
	{
		let item = self.item.join([name])?;
		let hash = Hash::type_hash(&item);

		let value = match value.to_const_value() {
			Ok(value) => value,
			Err(error) => {
				return Err(ContextError::InvalidConstValue {
					item,
					error: Box::try_new(error)?,
				});
			}
		};

		if !self.names.try_insert(Name::Item(hash))? {
			return Err(ContextError::ConflictingConstantName { item, hash });
		}

		self.items.try_push(ModuleItem {
			item,
			hash,
			common: ModuleItemCommon {
				docs: Docs::EMPTY,
				deprecated: None,
			},
			kind: ModuleItemKind::Constant(value),
		})?;

		self.insert_const_construct::<V>()?;

		let c = self.items.last_mut().unwrap();

		Ok(ItemMut {
			docs: &mut c.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut c.common.deprecated,
		})
	}

	pub(super) fn insert_associated_constant<V>(
		&mut self,
		associated: Associated,
		value: V,
	) -> Result<ItemMut<'_>, ContextError>
	where
		V: TypeHash + TypeOf + ToConstValue,
	{
		let value = match value.to_const_value() {
			Ok(value) => value,
			Err(error) => {
				return Err(ContextError::InvalidAssociatedConstValue {
					container: associated.container_type_info,
					kind: Box::try_new(associated.name.kind)?,
					error: Box::try_new(error)?,
				});
			}
		};

		self.insert_associated_name(&associated)?;

		self.associated.try_push(ModuleAssociated {
			container: associated.container,
			container_type_info: associated.container_type_info,
			name: associated.name,
			common: ModuleItemCommon {
				docs: Docs::EMPTY,
				deprecated: None,
			},
			kind: ModuleAssociatedKind::Constant(value),
		})?;

		self.insert_const_construct::<V>()?;

		let last = self.associated.last_mut().unwrap();

		Ok(ItemMut {
			docs: &mut last.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut last.common.deprecated,
		})
	}

	fn insert_const_construct<V>(&mut self) -> alloc::Result<()>
	where
		V: TypeHash + TypeOf + ToConstValue,
	{
		if self.construct_hash.try_insert(V::HASH)? {
			if let Some(construct) = V::construct()? {
				self.construct
					.try_push((V::HASH, V::STATIC_TYPE_INFO, construct))?;
			}
		}

		Ok(())
	}

	/// Register a native macro handler through its meta.
	///
	/// The metadata must be provided by annotating the function with
	/// [`#[rune::macro_]`][crate::macro_].
	///
	/// This has the benefit that it captures documentation comments which can
	/// be used when generating documentation or referencing the function
	/// through code sense systems.
	///
	/// # Examples
	///
	/// ```
	/// use rune::Module;
	/// use rune::ast;
	/// use rune::compile;
	/// use rune::macros::{quote, MacroContext, TokenStream};
	/// use rune::parse::Parser;
	/// use rune::alloc::prelude::*;
	///
	/// /// Takes an identifier and converts it into a string.
	/// ///
	/// /// # Examples
	/// ///
	/// /// ```rune
	/// /// assert_eq!(ident_to_string!(Hello), "Hello");
	/// /// ```
	/// #[rune::macro_]
	/// fn ident_to_string(cx: &mut MacroContext<'_, '_, '_>, stream: &TokenStream) -> compile::Result<TokenStream> {
	/// 	let mut p = Parser::from_token_stream(stream, cx.input_span());
	/// 	let ident = p.parse_all::<ast::Ident>()?;
	/// 	let ident = cx.resolve(ident)?.try_to_owned()?;
	/// 	let string = cx.lit(&ident)?;
	/// 	Ok(quote!(#string).into_token_stream(cx)?)
	/// }
	///
	/// let mut m = Module::new();
	/// m.macro_meta(ident_to_string)?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	#[inline]
	pub fn macro_meta(&mut self, meta: MacroMeta) -> Result<ItemMut<'_>, ContextError> {
		let meta = meta()?;

		let item = match meta.kind {
			MacroMetaKind::Function(data) => {
				let item = self.item.join(&data.item)?;
				let hash = Hash::type_hash(&item);

				if !self.names.try_insert(Name::Macro(hash))? {
					return Err(ContextError::ConflictingMacroName { item, hash });
				}

				let mut docs = Docs::EMPTY;
				docs.set_docs(meta.docs)?;

				self.items.try_push(ModuleItem {
					item,
					hash,
					common: ModuleItemCommon {
						docs,
						deprecated: None,
					},
					kind: ModuleItemKind::Macro(ModuleMacro {
						handler: data.handler,
						#[cfg(feature = "execution")]
						builtin_macro: false,
					}),
				})?;

				self.items.last_mut().unwrap()
			}
			MacroMetaKind::Attribute(data) => {
				let item = self.item.join(&data.item)?;
				let hash = Hash::type_hash(&item);

				if !self.names.try_insert(Name::AttributeMacro(hash))? {
					return Err(ContextError::ConflictingMacroName { item, hash });
				}

				let mut docs = Docs::EMPTY;
				docs.set_docs(meta.docs)?;

				self.items.try_push(ModuleItem {
					item,
					hash,
					common: ModuleItemCommon {
						docs,
						deprecated: None,
					},
					kind: ModuleItemKind::AttributeMacro(ModuleAttributeMacro {
						handler: data.handler,
					}),
				})?;

				self.items.last_mut().unwrap()
			}
		};

		Ok(ItemMut {
			docs: &mut item.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut item.common.deprecated,
		})
	}

	/// Register a native macro handler.
	///
	/// If possible, [`Module::macro_meta`] should be used since it includes more
	/// useful information about the macro.
	///
	/// # Examples
	///
	/// ```
	/// use rune::Module;
	/// use rune::ast;
	/// use rune::compile;
	/// use rune::macros::{quote, MacroContext, TokenStream};
	/// use rune::parse::Parser;
	/// use rune::alloc::prelude::*;
	///
	/// fn ident_to_string(cx: &mut MacroContext<'_, '_, '_>, stream: &TokenStream) -> compile::Result<TokenStream> {
	/// 	let mut p = Parser::from_token_stream(stream, cx.input_span());
	/// 	let ident = p.parse_all::<ast::Ident>()?;
	/// 	let ident = cx.resolve(ident)?.try_to_owned()?;
	/// 	let string = cx.lit(&ident)?;
	/// 	Ok(quote!(#string).into_token_stream(cx)?)
	/// }
	///
	/// let mut m = Module::new();
	/// m.macro_(["ident_to_string"], ident_to_string)?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn macro_<N, M>(&mut self, name: N, f: M) -> Result<ItemMut<'_>, ContextError>
	where
		M: 'static
			+ Send
			+ Sync
			+ Fn(&mut MacroContext<'_, '_, '_>, &TokenStream) -> compile::Result<TokenStream>,
		N: IntoComponent,
	{
		let item = self.item.join([name])?;
		let hash = Hash::type_hash(&item);

		if !self.names.try_insert(Name::Macro(hash))? {
			return Err(ContextError::ConflictingMacroName { item, hash });
		}

		let handler = MacroHandler::new(f)?;

		self.items.try_push(ModuleItem {
			item,
			hash,
			common: ModuleItemCommon::default(),
			kind: ModuleItemKind::Macro(ModuleMacro {
				handler,
				#[cfg(feature = "execution")]
				builtin_macro: false,
			}),
		})?;

		let m = self.items.last_mut().unwrap();

		Ok(ItemMut {
			docs: &mut m.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut m.common.deprecated,
		})
	}

	/// Register a native attribute macro handler.
	///
	/// If possible, [`Module::macro_meta`] should be used since it includes more
	/// useful information about the function.
	///
	/// # Examples
	///
	/// ```
	/// use rune::Module;
	/// use rune::ast;
	/// use rune::compile;
	/// use rune::macros::{quote, MacroContext, TokenStream, ToTokens};
	/// use rune::parse::Parser;
	///
	/// fn rename_fn(cx: &mut MacroContext<'_, '_, '_>, input: &TokenStream, item: &TokenStream) -> compile::Result<TokenStream> {
	/// 	let mut item = Parser::from_token_stream(item, cx.macro_span());
	/// 	let mut fun = item.parse_all::<ast::ItemFn>()?;
	///
	/// 	let mut input = Parser::from_token_stream(input, cx.input_span());
	/// 	fun.name = input.parse_all::<ast::EqValue<_>>()?.value;
	/// 	Ok(quote!(#fun).into_token_stream(cx)?)
	/// }
	///
	/// let mut m = Module::new();
	/// m.attribute_macro(["rename_fn"], rename_fn)?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn attribute_macro<N, M>(&mut self, name: N, f: M) -> Result<ItemMut<'_>, ContextError>
	where
		M: 'static
			+ Send
			+ Sync
			+ Fn(
				&mut MacroContext<'_, '_, '_>,
				&TokenStream,
				&TokenStream,
			) -> compile::Result<TokenStream>,
		N: IntoComponent,
	{
		let item = self.item.join([name])?;
		let hash = Hash::type_hash(&item);

		if !self.names.try_insert(Name::AttributeMacro(hash))? {
			return Err(ContextError::ConflictingMacroName { item, hash });
		}

		let handler = AttributeMacroHandler::new(f)?;

		self.items.try_push(ModuleItem {
			item,
			hash,
			common: ModuleItemCommon {
				docs: Docs::EMPTY,
				deprecated: None,
			},
			kind: ModuleItemKind::AttributeMacro(ModuleAttributeMacro { handler }),
		})?;

		let m = self.items.last_mut().unwrap();

		Ok(ItemMut {
			docs: &mut m.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut m.common.deprecated,
		})
	}

	/// Register a function handler through its meta.
	///
	/// The metadata must be provided by annotating the function with
	/// [`#[rune::function]`][macro@crate::function].
	///
	/// This has the benefit that it captures documentation comments which can
	/// be used when generating documentation or referencing the function
	/// through code sense systems.
	///
	/// # Examples
	///
	/// ```
	/// use rune::{ContextError, Module, Ref};
	///
	/// /// This is a pretty neat function.
	/// #[rune::function]
	/// fn to_string(string: &str) -> String {
	/// 	string.to_string()
	/// }
	///
	/// /// This is a pretty neat download function
	/// #[rune::function]
	/// async fn download(url: Ref<str>) -> rune::support::Result<String> {
	/// 	# todo!()
	/// }
	///
	/// fn module() -> Result<Module, ContextError> {
	/// 	let mut m = Module::new();
	/// 	m.function_meta(to_string)?;
	/// 	m.function_meta(download)?;
	/// 	Ok(m)
	/// }
	/// ```
	///
	/// Registering instance functions:
	///
	/// ```
	/// use rune::{Any, Module, Ref};
	///
	/// #[derive(Any)]
	/// struct MyBytes {
	/// 	queue: Vec<String>,
	/// }
	///
	/// impl MyBytes {
	/// 	fn new() -> Self {
	/// 		Self {
	/// 			queue: Vec::new(),
	/// 		}
	/// 	}
	///
	/// 	#[rune::function]
	/// 	fn len(&self) -> usize {
	/// 		self.queue.len()
	/// 	}
	///
	/// 	#[rune::function(instance, path = Self::download)]
	/// 	async fn download(this: Ref<Self>, url: Ref<str>) -> rune::support::Result<()> {
	/// 		# todo!()
	/// 	}
	/// }
	///
	/// let mut m = Module::default();
	///
	/// m.ty::<MyBytes>()?;
	/// m.function_meta(MyBytes::len)?;
	/// m.function_meta(MyBytes::download)?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	#[inline]
	pub fn function_meta(&mut self, meta: FunctionMeta) -> Result<ItemFnMut<'_>, ContextError> {
		let meta = meta()?;

		let mut docs = Docs::EMPTY;
		docs.set_docs(meta.statics.docs)?;
		docs.set_arguments(meta.statics.arguments)?;
		let deprecated = meta.statics.deprecated.map(TryInto::try_into).transpose()?;

		match meta.kind {
			FunctionMetaKind::Function(data) => self.function_inner(data, docs, deprecated),
			FunctionMetaKind::AssociatedFunction(data) => {
				self.insert_associated_function(data, docs, deprecated)
			}
			#[cfg(feature = "execution")]
			FunctionMetaKind::OpaqueAssociated(data) => {
				self.insert_opaque_associated(Box::into_inner(data), docs, deprecated)
			}
		}
	}

	pub(super) fn function_from_meta_kind(
		&mut self,
		kind: FunctionMetaKind,
	) -> Result<ItemFnMut<'_>, ContextError> {
		match kind {
			FunctionMetaKind::Function(data) => self.function_inner(data, Docs::EMPTY, None),
			FunctionMetaKind::AssociatedFunction(data) => {
				self.insert_associated_function(data, Docs::EMPTY, None)
			}
			#[cfg(feature = "execution")]
			FunctionMetaKind::OpaqueAssociated(data) => {
				self.insert_opaque_associated(Box::into_inner(data), Docs::EMPTY, None)
			}
		}
	}

	/// Register a function.
	///
	/// If possible, [`Module::function_meta`] should be used since it includes more
	/// useful information about the function.
	///
	/// # Examples
	///
	/// ```
	/// use rune::{docstring, Module};
	///
	/// fn add_ten(value: i64) -> i64 {
	/// 	value + 10
	/// }
	///
	/// let mut module = Module::default();
	///
	/// module.function("add_ten", add_ten)
	/// 	.build()?
	/// 	.docs(docstring! {
	/// 		/// Adds 10 to any integer passed in.
	/// 	});
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	///
	/// Asynchronous function:
	///
	/// ```
	/// use rune::{docstring, Any, Module};
	/// # async fn download(url: &str) -> Result<String, DownloadError> { Ok(String::new()) }
	///
	/// #[derive(Any)]
	/// struct DownloadError {
	/// 	/* .. */
	/// }
	///
	/// async fn download_quote() -> Result<String, DownloadError> {
	/// 	download("https://api.quotable.io/random").await
	/// }
	///
	/// let mut module = Module::default();
	///
	/// module.function("download_quote", download_quote)
	/// 	.build()?
	/// 	.docs(docstring! {
	/// 		/// Download a random quote from the internet.
	/// 	});
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn function<F, A, N, K>(&mut self, name: N, f: F) -> ModuleFunctionBuilder<'_, F, A, N, K>
	where
		F: Function<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		ModuleFunctionBuilder {
			module: self,
			inner: FunctionBuilder::new(name, f),
		}
	}

	/// Register an instance function.
	///
	/// If possible, [`Module::function_meta`] should be used since it includes
	/// more useful information about the function.
	///
	/// This returns a [`ItemMut`], which is a handle that can be used to
	/// associate more metadata with the inserted item.
	///
	/// # Replacing this with `function_meta` and `#[rune::function]`
	///
	/// This is how you declare an instance function which takes `&self` or
	/// `&mut self`:
	///
	/// ```rust
	/// # use rune::Any;
	/// #[derive(Any)]
	/// struct Struct {
	/// 	/* .. */
	/// }
	///
	/// impl Struct {
	/// 	/// Get the length of the `Struct`.
	/// 	#[rune::function]
	/// 	fn len(&self) -> usize {
	/// 		/* .. */
	/// 		# todo!()
	/// 	}
	/// }
	/// ```
	///
	/// If a function does not take `&self` or `&mut self`, you must specify that
	/// it's an instance function using `#[rune::function(instance)]`. The first
	/// argument is then considered the instance the function gets associated with:
	///
	/// ```rust
	/// # use rune::Any;
	/// #[derive(Any)]
	/// struct Struct {
	/// 	/* .. */
	/// }
	///
	/// /// Get the length of the `Struct`.
	/// #[rune::function(instance)]
	/// fn len(this: &Struct) -> usize {
	/// 	/* .. */
	/// 	# todo!()
	/// }
	/// ```
	///
	/// To declare an associated function which does not receive the type we
	/// must specify the path to the function using `#[rune::function(path =
	/// Self::<name>)]`:
	///
	/// ```rust
	/// # use rune::Any;
	/// #[derive(Any)]
	/// struct Struct {
	/// 	/* .. */
	/// }
	///
	/// impl Struct {
	/// 	/// Construct a new [`Struct`].
	/// 	#[rune::function(path = Self::new)]
	/// 	fn new() -> Struct {
	/// 		Struct {
	/// 		   /* .. */
	/// 		}
	/// 	}
	/// }
	/// ```
	///
	/// Or externally like this:
	///
	/// ```rust
	/// # use rune::Any;
	/// #[derive(Any)]
	/// struct Struct {
	/// 	/* .. */
	/// }
	///
	/// /// Construct a new [`Struct`].
	/// #[rune::function(free, path = Struct::new)]
	/// fn new() -> Struct {
	/// 	Struct {
	/// 	   /* .. */
	/// 	}
	/// }
	/// ```
	///
	/// The first part `Struct` in `Struct::new` is used to determine the type
	/// the function is associated with.
	///
	/// Protocol functions can either be defined in an impl block or externally.
	/// To define a protocol externally, you can simply do this:
	///
	/// ```rust
	/// # use rune::Any;
	/// # use rune::runtime::Formatter;
	/// #[derive(Any)]
	/// struct Struct {
	/// 	/* .. */
	/// }
	///
	/// #[rune::function(instance, protocol = DISPLAY_FMT)]
	/// fn display_fmt(this: &Struct, f: &mut Formatter) -> std::fmt::Result {
	/// 	/* .. */
	/// 	# todo!()
	/// }
	/// ```
	///
	/// # Examples
	///
	/// ```
	/// use rune::{Any, Module};
	///
	/// #[derive(Any)]
	/// struct MyBytes {
	/// 	queue: Vec<String>,
	/// }
	///
	/// impl MyBytes {
	/// 	/// Construct a new empty bytes container.
	/// 	#[rune::function(path = Self::new)]
	/// 	fn new() -> Self {
	/// 		Self {
	/// 			queue: Vec::new(),
	/// 		}
	/// 	}
	///
	/// 	/// Get the number of bytes.
	/// 	#[rune::function]
	/// 	fn len(&self) -> usize {
	/// 		self.queue.len()
	/// 	}
	/// }
	///
	/// let mut m = Module::default();
	///
	/// m.ty::<MyBytes>()?;
	/// m.function_meta(MyBytes::new)?;
	/// m.function_meta(MyBytes::len)?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	///
	/// Asynchronous function:
	///
	/// ```
	/// use std::sync::atomic::AtomicU32;
	/// use std::sync::Arc;
	///
	/// use rune::{Any, Module, Ref};
	///
	/// #[derive(Clone, Debug, Any)]
	/// struct Client {
	/// 	value: Arc<AtomicU32>,
	/// }
	///
	/// #[derive(Any)]
	/// struct DownloadError {
	/// 	/* .. */
	/// }
	///
	/// impl Client {
	/// 	/// Download a thing.
	/// 	#[rune::function(instance, path = Self::download)]
	/// 	async fn download(this: Ref<Self>) -> Result<(), DownloadError> {
	/// 		/* .. */
	/// 		# Ok(())
	/// 	}
	/// }
	///
	/// let mut module = Module::default();
	///
	/// module.ty::<Client>()?;
	/// module.function_meta(Client::download)?;
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn associated_function<N, F, A, K>(
		&mut self,
		name: N,
		f: F,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: ToInstance,
		F: InstanceFunction<A, K, Return: MaybeTypeOf>,
		A: FunctionArgs,
		K: FunctionKind,
	{
		self.insert_associated_function(
			AssociatedFunctionData::from_instance_function(name.to_instance()?, f)?,
			Docs::EMPTY,
			None,
		)
	}

	/// Install a protocol function that interacts with the given field.
	///
	/// This returns a [`ItemMut`], which is a handle that can be used to
	/// associate more metadata with the inserted item.
	pub fn field_function<N, F, A>(
		&mut self,
		protocol: &'static Protocol,
		name: N,
		f: F,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		N: ToFieldFunction,
		F: InstanceFunction<A, Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
	{
		self.insert_associated_function(
			AssociatedFunctionData::from_instance_function(name.to_field_function(protocol)?, f)?,
			Docs::EMPTY,
			None,
		)
	}

	/// Install a protocol function that interacts with the given index.
	///
	/// An index can either be a field inside a tuple or the equivalent inside
	/// of a variant.
	pub fn index_function<F, A>(
		&mut self,
		protocol: &'static Protocol,
		index: usize,
		f: F,
	) -> Result<ItemFnMut<'_>, ContextError>
	where
		F: InstanceFunction<A, Plain, Return: MaybeTypeOf>,
		A: FunctionArgs,
	{
		let name = AssociatedName::index(protocol, index);
		self.insert_associated_function(
			AssociatedFunctionData::from_instance_function(name, f)?,
			Docs::EMPTY,
			None,
		)
	}

	/// Register a raw function which interacts directly with the virtual
	/// machine.
	///
	/// This returns a [`ItemMut`], which is a handle that can be used to
	/// associate more metadata with the inserted item.
	///
	/// # Examples
	///
	/// ```
	/// use rune::Module;
	/// use rune::runtime::{Output, Memory, ToValue, VmError, Address};
	/// use rune::{docstring, vm_try};
	///
	/// fn sum(memory: &mut dyn Memory, addr: Address, args: usize, out: Output) -> Result<(), VmError> {
	/// 	let mut number = 0;
	///
	/// 	for value in memory.slice_at(addr, args)? {
	/// 		number += value.as_integer::<i64>()?;
	/// 	}
	///
	/// 	memory.store(out, number)?;
	/// 	Ok(())
	/// }
	///
	/// let mut module = Module::default();
	///
	/// module.raw_function("sum", sum)
	/// 	.build()?
	/// 	.docs(docstring! {
	/// 		/// Sum all numbers provided to the function.
	/// 	})?;
	///
	/// # Ok::<_, rune::support::Error>(())
	/// ```
	pub fn raw_function<N, F>(&mut self, name: N, handler: F) -> ModuleRawFunctionBuilder<'_, N, F>
	where
		F: 'static
			+ Fn(&mut dyn Memory, Address, usize, Output) -> Result<(), VmError>
			+ Send
			+ Sync,
	{
		ModuleRawFunctionBuilder {
			module: self,
			name,
			handler,
		}
	}

	fn function_inner(
		&mut self,
		data: FunctionData,
		docs: Docs,
		#[allow(unused)] deprecated: Option<Box<str>>,
	) -> Result<ItemFnMut<'_>, ContextError> {
		let item = self.item.join(&data.item)?;
		let hash = Hash::type_hash(&item);
		self.insert_function_item(data, docs, deprecated, item, hash)
	}

	fn insert_function_item(
		&mut self,
		data: FunctionData,
		docs: Docs,
		deprecated: Option<Box<str>>,
		item: ItemBuf,
		hash: Hash,
	) -> Result<ItemFnMut<'_>, ContextError> {
		if !self.names.try_insert(Name::Item(hash))? {
			return Err(ContextError::ConflictingFunctionName { item, hash });
		}

		self.items.try_push(ModuleItem {
			item,
			hash,
			common: ModuleItemCommon { docs, deprecated },
			kind: ModuleItemKind::Function(ModuleFunction {
				#[cfg(feature = "execution")]
				asynchronous: data.asynchronous,
				#[cfg(feature = "execution")]
				format_default: None,
				handler: data.handler,
				#[cfg(feature = "execution")]
				host: data.host,
				#[cfg(feature = "execution")]
				alternate_host: data.alternate_host,
				trait_hash: None,
				doc: DocFunction {
					#[cfg(feature = "doc")]
					is_async: data.is_async,
					#[cfg(feature = "doc")]
					args: data.args,
					#[cfg(feature = "doc")]
					return_type: data.return_type,
					#[cfg(feature = "doc")]
					argument_types: data.argument_types,
				},
			}),
		})?;

		let last = self.items.last_mut().unwrap();

		#[cfg(feature = "doc")]
		let last_fn = match &mut last.kind {
			ModuleItemKind::Function(f) => f,
			_ => unreachable!(),
		};

		Ok(ItemFnMut {
			docs: &mut last.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut last.common.deprecated,
			#[cfg(feature = "doc")]
			is_async: &mut last_fn.doc.is_async,
			#[cfg(feature = "doc")]
			args: &mut last_fn.doc.args,
			#[cfg(feature = "doc")]
			return_type: &mut last_fn.doc.return_type,
			#[cfg(feature = "doc")]
			argument_types: &mut last_fn.doc.argument_types,
		})
	}

	/// Install an associated function.
	fn insert_associated_function(
		&mut self,
		data: AssociatedFunctionData,
		docs: Docs,
		#[allow(unused)] deprecated: Option<Box<str>>,
	) -> Result<ItemFnMut<'_>, ContextError> {
		self.insert_associated_name(&data.associated)?;
		self.push_associated_function(
			data,
			docs,
			deprecated,
			#[cfg(feature = "execution")]
			None,
			#[cfg(feature = "execution")]
			None,
		)
	}

	fn push_associated_function(
		&mut self,
		data: AssociatedFunctionData,
		docs: Docs,
		deprecated: Option<Box<str>>,
		#[cfg(feature = "execution")] host: Option<crate::function::host::HostEnrollment>,
		#[cfg(feature = "execution")] alternate_host: Option<crate::function::host::AlternateHost>,
	) -> Result<ItemFnMut<'_>, ContextError> {
		self.associated.try_push(ModuleAssociated {
			container: data.associated.container,
			container_type_info: data.associated.container_type_info,
			name: data.associated.name,
			common: ModuleItemCommon { docs, deprecated },
			kind: ModuleAssociatedKind::Function(ModuleFunction {
				#[cfg(feature = "execution")]
				asynchronous: false,
				#[cfg(feature = "execution")]
				format_default: None,
				#[cfg(feature = "execution")]
				host,
				#[cfg(feature = "execution")]
				alternate_host,
				handler: data.handler,
				trait_hash: None,
				doc: DocFunction {
					#[cfg(feature = "doc")]
					is_async: data.is_async,
					#[cfg(feature = "doc")]
					args: data.args,
					#[cfg(feature = "doc")]
					return_type: data.return_type,
					#[cfg(feature = "doc")]
					argument_types: data.argument_types,
				},
			}),
		})?;

		let last = self.associated.last_mut().unwrap();

		#[cfg(feature = "doc")]
		let last_fn = match &mut last.kind {
			ModuleAssociatedKind::Function(f) => f,
			_ => unreachable!(),
		};

		Ok(ItemFnMut {
			docs: &mut last.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut last.common.deprecated,
			#[cfg(feature = "doc")]
			is_async: &mut last_fn.doc.is_async,
			#[cfg(feature = "doc")]
			args: &mut last_fn.doc.args,
			#[cfg(feature = "doc")]
			return_type: &mut last_fn.doc.return_type,
			#[cfg(feature = "doc")]
			argument_types: &mut last_fn.doc.argument_types,
		})
	}

	fn insert_associated_name(&mut self, associated: &Associated) -> Result<(), ContextError> {
		if !self
			.names
			.try_insert(Name::Associated(associated.as_key()?))?
		{
			return Err(Self::associated_conflict(associated)?);
		}
		Ok(())
	}

	fn associated_conflict(associated: &Associated) -> alloc::Result<ContextError> {
		Ok(match &associated.name.kind {
			meta::AssociatedKind::Protocol(protocol) => ContextError::ConflictingProtocolFunction {
				type_info: associated.container_type_info.try_clone()?,
				name: protocol.name.try_into()?,
			},
			meta::AssociatedKind::FieldFn(protocol, field) => {
				ContextError::ConflictingFieldFunction {
					type_info: associated.container_type_info.try_clone()?,
					name: protocol.name.try_into()?,
					field: field.as_ref().try_into()?,
				}
			}
			meta::AssociatedKind::IndexFn(protocol, index) => {
				ContextError::ConflictingIndexFunction {
					type_info: associated.container_type_info.try_clone()?,
					name: protocol.name.try_into()?,
					index: *index,
				}
			}
			meta::AssociatedKind::Instance(name) => ContextError::ConflictingInstanceFunction {
				type_info: associated.container_type_info.try_clone()?,
				name: name.as_ref().try_into()?,
			},
		})
	}

	/// Define a new trait.
	pub fn define_trait(
		&mut self,
		item: impl IntoIterator<Item: IntoComponent>,
	) -> Result<TraitMut<'_>, ContextError> {
		let item = self.item.join(item)?;
		let hash = Hash::type_hash(&item);

		if !self.names.try_insert(Name::Item(hash))? {
			return Err(ContextError::ConflictingTrait { item, hash });
		}

		self.traits.try_push(ModuleTrait {
			item,
			hash,
			common: ModuleItemCommon::default(),
			handler: None,
			functions: Vec::new(),
		})?;

		let t = self.traits.last_mut().unwrap();

		Ok(TraitMut {
			docs: &mut t.common.docs,
			#[cfg(feature = "doc")]
			deprecated: &mut t.common.deprecated,
			handler: &mut t.handler,
			functions: &mut t.functions,
		})
	}

	/// Implement the trait `trait_item` for the type `T`.
	pub fn implement_trait<T>(&mut self, trait_item: &Item) -> Result<(), ContextError>
	where
		T: ?Sized + TypeOf + Named,
	{
		let hash = T::HASH;
		let type_info = T::type_info();
		let trait_hash = Hash::type_hash(trait_item);

		if !self.names.try_insert(Name::TraitImpl(hash, trait_hash))? {
			return Err(ContextError::ConflictingTraitImpl {
				trait_item: trait_item.try_to_owned()?,
				trait_hash,
				item: T::ITEM.try_to_owned()?,
				hash,
			});
		}

		self.trait_impls.try_push(ModuleTraitImpl {
			item: T::ITEM.try_to_owned()?,
			hash,
			type_info,
			trait_item: trait_item.try_to_owned()?,
			trait_hash,
		})?;

		Ok(())
	}

	/// Define a re-export.
	pub fn reexport(
		&mut self,
		item: impl IntoIterator<Item: IntoComponent>,
		to: &Item,
	) -> Result<(), ContextError> {
		let item = self.item.join(item)?;
		let hash = Hash::type_hash(&item);

		if !self.names.try_insert(Name::Item(hash))? {
			return Err(ContextError::ConflictingReexport {
				item,
				hash,
				to: to.try_to_owned()?,
			});
		}

		self.reexports.try_push(ModuleReexport {
			item,
			hash,
			to: to.try_to_owned()?,
		})?;

		Ok(())
	}
}

impl AsRef<Module> for Module {
	#[inline]
	fn as_ref(&self) -> &Module {
		self
	}
}

impl Module {
	// Each std factory marks only handlers already registered before returning.
	// Later public registrations retain false, even on a returned std module.
	#[cfg(feature = "execution")]
	pub(crate) fn mark_format_defaults(&mut self) {
		for assoc in &mut self.associated {
			if matches!(&assoc.name.kind, meta::AssociatedKind::Protocol(p) if p.hash == Protocol::DEBUG_FMT.hash || p.hash == Protocol::DISPLAY_FMT.hash)
			{
				if let ModuleAssociatedKind::Function(f) = &mut assoc.kind {
					f.format_default = Some(
						assoc
							.name
							.kind
							.hash(assoc.container)
							.with_function_parameters(assoc.name.function_parameters),
					);
				}
			}
		}
	}

	// Called immediately after a pinned std formatting or assertion macro registration.
	// External macro registration APIs never set this marker.
	#[cfg(feature = "execution")]
	pub(crate) fn mark_builtin_macro(&mut self) {
		if let Some(ModuleItem {
			kind: ModuleItemKind::Macro(macro_),
			..
		}) = self.items.last_mut()
		{
			macro_.builtin_macro = true;
		}
	}

	// Called only by `modules::io::module(true)` after registering `println_impl`.
	// External registration APIs never set this; `Context::install` certifies it
	// per item (see `Context::stdio_println`).
	#[cfg(feature = "execution")]
	pub(crate) fn mark_stdio_println(&mut self) {
		self.stdio_println = true;
	}
}

#[cfg(feature = "execution")]
impl Module {
	// Called only at the two factories, before embedders can extend the module.
	pub(crate) fn remember_byte_handlers(&mut self, start: usize) -> alloc::Result<()> {
		self.byte_originals
			.try_reserve(self.associated.len() - start)?;
		for (position, assoc) in self.associated.iter().enumerate().skip(start) {
			if let ModuleAssociatedKind::Function(f) = &assoc.kind {
				self.byte_originals.try_push((
					position,
					assoc.name.kind.hash(assoc.container),
					f.handler.clone(),
				))?;
			}
		}
		Ok(())
	}
}
