//! Cold absence proofs and the script method table, owned by the compile and
//! checked before execution.
use super::super::error::Refusal;
use super::*;
use crate::function::methods::ByteFunction;
use crate::{Context, Hash, TypeHash};

const BYTES: Hash = crate::runtime::Bytes::HASH;

fn byte_adapter(context: &Context, key: Hash) -> Option<NativeBody> {
	context.lookup_function(key)?;
	if ByteFunction::associated(key).is_some_and(|f| !f.certified(context)) {
		return None;
	}
	let method = crate::function::methods::ByteMethod::provider(key)?;
	context
		.byte_providers
		.certified(method)
		.then_some(NativeBody::Intrinsic(method.adapter()?, method.arity()))
}

fn absent(context: &Context, receiver: Hash, key: Hash) -> bool {
	context.lookup_function(key).is_none()
		&& (receiver != BYTES || context.byte_providers.untouched(key))
		&& (receiver != crate::alloc::String::HASH || context.byte_providers.never_registered(key))
}

/// A script method or an ordinary function adapting a certified native method.
pub(super) struct MethodEntry {
	hash: Hash,
	function: u32,
	native: Option<crate::runtime::FunctionHandler>,
}

pub(in crate::execution) struct FileMethods<'a>(&'a mut [MethodEntry]);

impl FileMethods<'_> {
	pub(in crate::execution) fn replace(
		&mut self,
		hash: Hash,
		original: &crate::runtime::FunctionHandler,
		file: &crate::runtime::FunctionHandler,
	) -> Result<()> {
		if let Ok(i) = self.0.binary_search_by_key(&hash, |m| m.hash) {
			let expected = self.0[i].native.as_mut().ok_or_else(invalid)?;
			if !expected.same_allocation(original) {
				return Err(invalid());
			}
			*expected = file.clone();
		}
		Ok(())
	}
}

pub(crate) enum NativeBody {
	Intrinsic(u32, u32),
	Sort,
	Extend,
	SplitOnce,
	/// A function that the compiler wrote for the site, shared by its hash.
	Generated(crate::alloc::Box<super::Function>),
	/// The functions that `Lower::prepare` wrote for the site.
	Iterator,
	OptionMethod,
	ResultMap,
	Library(crate::function::library::Body),
}

pub(crate) const VEC_SORT: Hash = crate::hash_in!(crate, ::std::vec::Vec.sort);

/// A native provider the core already implements, with its receiver included.
/// Other providers keep the whole dynamic site refused before execution.
pub(crate) fn native_method(
	context: &Context,
	receiver: Hash,
	name: Hash,
	files: bool,
	nominals: impl Iterator<Item = Hash>,
) -> Option<NativeBody> {
	use crate::function::{number, object, text, variant};
	let key = Hash::associated_function(receiver, name);
	let library =
		|| crate::function::library::body(context, receiver, name).map(NativeBody::Library);
	if receiver == crate::runtime::Stream::HASH {
		context.lookup_function(key)?;
		if name == Hash::ident("next") {
			return Some(NativeBody::Intrinsic(super::NEXT_METHOD, 1));
		}
		let resumed = crate::function::held::Operation::Resumed;
		if name == Hash::ident("resume") {
			return Some(NativeBody::Intrinsic(resumed.id(), resumed.arity()));
		}
		return library();
	}
	if crate::function::held::provided(context, receiver, name) {
		return Some(NativeBody::Iterator);
	}
	if crate::function::held::option_method(context, receiver, name) {
		return Some(NativeBody::OptionMethod);
	}
	if receiver == core::result::Result::<crate::runtime::Value, crate::runtime::Value>::HASH
		&& variant::Callback::from_name(name).is_some_and(|c| context.result_callback(c))
	{
		return Some(NativeBody::ResultMap);
	}
	if receiver == BYTES {
		return byte_adapter(context, key).or_else(library);
	}
	if receiver == crate::runtime::Vec::HASH
		&& Hash::associated_function(receiver, name) == VEC_SORT
		&& context.default_sort(nominals)
	{
		return Some(NativeBody::Sort);
	}
	if Hash::associated_function(receiver, name) == crate::function::object::VEC_EXTEND
		&& context.vec_extend()
	{
		return Some(NativeBody::Extend);
	}
	if Hash::associated_function(receiver, name) == crate::function::object::VEC_CAPACITY
		&& context.vec_capacity()
	{
		return Some(NativeBody::Intrinsic(super::VEC_CAPACITY, 1));
	}
	if name == crate::function::clone::RESIZE_NAME
		&& receiver == crate::function::clone::Provider::Vec.receiver()
		&& context.vec_resize()
	{
		return Some(NativeBody::Intrinsic(super::VEC_RESIZE, 3));
	}

	if receiver == crate::alloc::String::HASH && files {
		let key = Hash::associated_function(receiver, name);
		if let Some(function) = ByteFunction::associated(key) {
			let (id, arity) = function.intrinsic();
			return function
				.certified(context)
				.then_some(NativeBody::Intrinsic(id, arity));
		}
	}

	if let Some(method) = context.mutation(Hash::associated_function(receiver, name)) {
		return Some(NativeBody::Intrinsic(method.id(), method.arity()));
	}

	if receiver == crate::alloc::String::HASH {
		if let Some(target) = text::parse::Target::from_hash(name) {
			return context
				.numeric_string_parse(target)
				.then_some(NativeBody::Intrinsic(target.id(), 1));
		}
		if let Some(op) = crate::function::string_builder::Operation::method(name) {
			let open = crate::function::object::shared(name) || op.single_provider_name();
			if open && context.string_builder(op) {
				return Some(NativeBody::Intrinsic(op.id(), op.arity()));
			}
		}
	}
	if let Some(method) = variant::Method::from_hash(name) {
		if method.provider(receiver).is_some() && context.variant_method(method) {
			return Some(NativeBody::Intrinsic(method.id(), method.arity()));
		}
	}
	if let Some(method) = object::Method::for_receiver(name, receiver) {
		if method.provider(receiver).is_some() && context.object_method(method) {
			return Some(NativeBody::Intrinsic(method.id(), method.arity()));
		}
	}
	if let Some(method) = text::Method::from_hash(name) {
		let provider = receiver == crate::alloc::String::HASH
			|| (method == text::Method::Contains && text::range(receiver));
		if provider && context.text_method(method) {
			return Some(if method == text::Method::SplitOnce {
				NativeBody::SplitOnce
			} else {
				NativeBody::Intrinsic(method.id(), method.arity())
			});
		}
	}
	if let Some(method) = number::Method::from_hash(name) {
		let number = number::Receiver::from_hash(receiver);
		if let Some(receiver) =
			number.filter(|_| method.instance() && context.number_method(method))
		{
			if let Some(pair) = number::Pair::new(method, receiver) {
				return Some(NativeBody::Intrinsic(pair.id(), method.arity()));
			}
		}
	}
	library()
}

impl Builder {
	/// Records `hash` as proven absent, once. The absence list counts toward
	/// the code budget, so a full list is the [`Refusal::CodeLimit`] refusal.
	fn record_absent(&mut self, hash: Hash) -> Result<()> {
		if self.absent_seen.contains_key(&hash) {
			return Ok(());
		}
		if self.absent.len() >= MAX_CODE_BYTES / core::mem::size_of::<Hash>() {
			return Err(Error::refused(Refusal::CodeLimit));
		}
		self.absent_seen.try_insert(hash, ())?;
		self.absent.try_push(hash)?;
		Ok(())
	}

	/// Records the script instance function `id` at the associated hash `hash`.
	fn record_method(
		&mut self,
		hash: Hash,
		id: u32,
		native: Option<crate::runtime::FunctionHandler>,
	) -> Result<()> {
		match self.methods_seen.get(&hash) {
			Some(&old) if old == id => return Ok(()),
			Some(_) => return Err(invalid()),
			None => (),
		}
		self.methods_seen.try_insert(hash, id)?;
		self.methods.try_push(MethodEntry {
			hash,
			function: id,
			native,
		})?;
		Ok(())
	}

	/// Sorts both tables for binary search and checks that every method
	/// targets an ordinary function.
	pub(super) fn seal_method_tables(&mut self) -> Result<()> {
		self.absent.sort_unstable();
		self.methods.sort_unstable_by_key(|method| method.hash);
		for pair in self.methods.windows(2) {
			if pair[0].hash == pair[1].hash {
				return Err(invalid());
			}
		}
		for method in &self.methods {
			if method.function as usize >= self.functions.len() {
				return Err(invalid());
			}
			if method.native.is_some() && self.absent.is_empty() {
				return Err(invalid());
			}
		}
		self.absent_seen = crate::hash::Map::default();
		self.methods_seen = crate::hash::Map::default();
		Ok(())
	}
}

/// Every type that the value of an unproven receiver can have: those of the
/// engine and those of the program. The items of the source are more than its
/// types, which only makes a proof stricter. No other type of the context
/// counts. Packed arrays participate in the receiver proof. Only opaque
/// host values stay confined to the checked file and session operations.
fn receivers<'a, 'q>(
	query: &'a crate::query::QueryInner<'q>,
	pool: &'a crate::compile::Pool,
) -> impl Iterator<Item = Hash> + use<'a, 'q> {
	crate::function::methods::RECEIVERS
		.iter()
		.copied()
		.chain(query.items.keys().map(|id| pool.item_type_hash(*id)))
}

impl CompileTransaction {
	pub(crate) fn missing_nominal_method(
		&mut self,
		context: &Context,
		query: &crate::query::QueryInner<'_>,
		receiver: Hash,
		name: Hash,
		effective: Hash,
	) -> Result<()> {
		// This proof applies only to a statically closed source nominal receiver.
		// A script method of the name elsewhere is no target here when the
		// complete instance index has no function at this receiver's key.
		let hash = Hash::associated_function(receiver, effective);
		if query.method_script.closed(name)
			&& (!query.instances.complete() || query.instances.get(hash).is_some())
		{
			return Err(Error::refused(Refusal::Method));
		}
		if context.lookup_function(hash).is_some() {
			return Err(Error::refused(Refusal::Method));
		}
		self.builder.record_absent(hash)?;
		Ok(())
	}

	fn bind_bytes(
		&mut self,
		context: &Context,
		name: Hash,
		plain: bool,
		resolve: &mut dyn FnMut(Hash, NativeBody) -> Result<u32>,
	) -> Result<bool> {
		let key = Hash::associated_function(BYTES, name);
		if absent(context, BYTES, key) {
			self.builder.record_absent(key)?;
			return Ok(false);
		}
		if !plain {
			return Err(Error::refused(Refusal::Method));
		}
		let handler = context
			.lookup_function(key)
			.ok_or_else(|| Error::refused(Refusal::Method))?;
		let body = byte_adapter(context, key).ok_or_else(|| Error::refused(Refusal::Method))?;
		let function = resolve(key, body)?;
		self.builder
			.record_method(key, function, Some(handler.clone()))?;
		Ok(true)
	}

	pub(crate) fn missing_method(
		&mut self,
		context: &Context,
		query: &crate::query::QueryInner<'_>,
		pool: &crate::compile::Pool,
		name: Hash,
		effective: Hash,
		resolve: &mut dyn FnMut(Hash, NativeBody) -> Result<u32>,
	) -> Result<bool> {
		// A script method takes the plain name only.
		if !query.instances.complete() || (name == effective && query.method_script.closed(name)) {
			return Err(Error::refused(Refusal::Method));
		}
		if self.checked_absent.contains(&effective) {
			return Ok(context
				.lookup_function(Hash::associated_function(BYTES, effective))
				.is_some());
		}
		for receiver in receivers(query, pool) {
			if receiver == BYTES {
				continue;
			}
			let hash = Hash::associated_function(receiver, effective);
			if !absent(context, receiver, hash) {
				return Err(Error::refused(Refusal::Method));
			}
			self.builder.record_absent(hash)?;
		}
		// A later veto can recover as an exact script call. Resolve only after the scan.
		let dispatch = self.bind_bytes(context, effective, name == effective, resolve)?;
		self.checked_absent.try_push(effective)?;
		Ok(dispatch)
	}
}

impl CompileTransaction {
	/// Proves that no native function takes the script instance function's
	/// place at `associated`: stock looks in the context first.
	pub(crate) fn static_method(&mut self, context: &Context, associated: Hash) -> Result<()> {
		if context.lookup_function(associated).is_some() {
			return Err(Error::refused(Refusal::Method));
		}
		self.builder.record_absent(associated)
	}
}

impl Code {
	#[cold]
	#[inline(never)]
	pub(crate) fn validate_absence(
		&self,
		runtime: Option<&crate::runtime::RuntimeContext>,
	) -> Result<()> {
		if self.produces_bytes && !self.permits_bytes(runtime) {
			return Err(invalid());
		}
		if let Some(runtime) = runtime {
			for hash in self.absent.iter() {
				if runtime.function(hash).is_some() {
					return Err(invalid());
				}
			}
		}
		self.validate_method_providers(runtime)
	}

	pub(crate) fn absent_method(&self, hash: Hash) -> bool {
		self.absent.binary_search(&hash).is_ok()
	}

	/// The script instance function at the associated hash `hash`.
	pub(crate) fn method(&self, hash: Hash) -> Option<u32> {
		let at = self
			.methods
			.binary_search_by_key(&hash, |method| method.hash)
			.ok()?;
		Some(self.methods[at].function)
	}

	/// Native method closures use script bodies only. Certified native adapters preserve their
	/// ordinary dispatch and cannot become private method-closure callees.
	#[cfg(feature = "native-code")]
	pub(crate) fn region_script_method(&self, hash: Hash) -> Option<u32> {
		if !self.absent_method(hash) {
			return None;
		}
		let at = self
			.methods
			.binary_search_by_key(&hash, |method| method.hash)
			.ok()?;
		self.methods[at]
			.native
			.is_none()
			.then_some(self.methods[at].function)
	}

	/// A checked file can replace an ordinary handler with a credited
	/// producer. The host binding and dynamic method must then certify
	/// the same allocation in the file's private runtime.
	pub(in crate::execution) fn file_host_bindings_mut(
		&mut self,
	) -> (&mut [crate::function::host::HostBinding], FileMethods<'_>) {
		(&mut self.hosts, FileMethods(&mut self.methods))
	}

	/// A supplied runtime must retain the native handlers certified at compile.
	/// With no runtime the core uses the compiled builtin implementations, as
	/// for its other certified native operations.
	#[cold]
	#[inline(never)]
	pub(super) fn validate_method_providers(
		&self,
		runtime: Option<&crate::runtime::RuntimeContext>,
	) -> Result<()> {
		if let Some(runtime) = runtime {
			for method in &self.methods {
				if let Some(expected) = &method.native {
					let actual = runtime.function(&method.hash).ok_or_else(invalid)?;
					if !expected.same_allocation(actual) {
						return Err(invalid());
					}
					if ByteFunction::named(method.hash)
						.is_some_and(|f| !f.matches_runtime(runtime, expected))
					{
						return Err(invalid());
					}
				}
			}
		}
		Ok(())
	}
}

impl CompileTransaction {
	pub(crate) fn text_method(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		m: crate::function::text::Method,
	) -> Result<()> {
		if self.checked_text & m.bit() != 0 {
			return Ok(());
		}
		if !c.text_method(m) || q.method_script.closed(m.hash()) {
			return Err(Error::refused(Refusal::Method));
		}
		self.text_name(
			c,
			q,
			p,
			m.hash(),
			m == crate::function::text::Method::Contains,
		)?;
		self.checked_text |= m.bit();
		Ok(())
	}

	/// `parse` with the type parameter `target`.
	pub(crate) fn text_parse(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		target: crate::function::text::parse::Target,
	) -> Result<()> {
		if self.checked_text & target.bit() != 0 {
			return Ok(());
		}
		// A script method has no type parameters, so it never takes this name.
		if !c.numeric_string_parse(target) {
			return Err(Error::refused(Refusal::Method));
		}
		self.text_name(c, q, p, target.hash(), false)?;
		self.checked_text |= target.bit();
		Ok(())
	}

	/// Proves that no receiver but a string has the method `name`. `ranges`
	/// leaves out the six range types, which the caller certified.
	fn text_name(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		name: Hash,
		ranges: bool,
	) -> Result<()> {
		for receiver in receivers(q, p) {
			if receiver == crate::alloc::String::HASH
				|| (ranges
					&& receiver == crate::modules::collections::HashSet::HASH
					&& c.default_function(Hash::associated_function(receiver, name)))
				|| (ranges && crate::function::text::range(receiver))
			{
				continue;
			}
			let h = Hash::associated_function(receiver, name);
			if c.lookup_function(h).is_some() {
				return Err(Error::refused(Refusal::Method));
			}
			self.builder.record_absent(h)?;
		}
		Ok(())
	}
}

impl CompileTransaction {
	pub(crate) fn pipeline_method(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		m: crate::function::pipeline::Method,
	) -> Result<()> {
		if self.checked_pipeline & (1 << m as u8) != 0 {
			return Ok(());
		}
		if !c.pipeline_method(m) || q.method_script.closed(m.hash()) {
			return Err(Error::refused(Refusal::Method));
		}
		// Non-origin registered iterator methods remain outside this new surface. For the
		// two plain native names, close over every representable receiver before effects.
		if matches!(
			m,
			crate::function::pipeline::Method::Chars | crate::function::pipeline::Method::Unwrap
		) {
			for receiver in receivers(q, p) {
				if m.provider(receiver).is_some() {
					continue;
				}
				let h = Hash::associated_function(receiver, m.hash());
				if c.lookup_function(h).is_some() {
					return Err(Error::refused(Refusal::Method));
				}
				self.builder.record_absent(h)?;
			}
		}
		self.checked_pipeline |= 1 << m as u8;
		Ok(())
	}
}

impl CompileTransaction {
	/// Proves that only the certified std Option and Result registrations provide
	/// `m` for every receiver a new value or a source item can have.
	pub(crate) fn variant_method(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		m: crate::function::variant::Method,
	) -> Result<()> {
		if self.checked_variant & m.bit() != 0 {
			return Ok(());
		}
		if !c.variant_method(m) || q.method_script.closed(m.hash()) {
			return Err(Error::refused(Refusal::Method));
		}
		for receiver in receivers(q, p) {
			if m.provider(receiver).is_some() {
				continue;
			}
			let h = Hash::associated_function(receiver, m.hash());
			if c.lookup_function(h).is_some() {
				return Err(Error::refused(Refusal::Method));
			}
			self.builder.record_absent(h)?;
		}
		self.checked_variant |= m.bit();
		Ok(())
	}
}

impl CompileTransaction {
	/// Certifies a C17b Object method site. A site whose receiver is statically
	/// proven Object needs only the certified std provider; any other site also
	/// needs proof that no other receiver a new value or a source item can
	/// have provides `m`.
	pub(crate) fn object_method(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		m: crate::function::object::Method,
		proven_object: bool,
		resolve: &mut dyn FnMut(Hash, NativeBody) -> Result<u32>,
	) -> Result<()> {
		if !c.object_method(m) {
			return Err(Error::refused(Refusal::Method));
		}
		if proven_object || self.checked_object & m.bit() != 0 {
			return Ok(());
		}
		if q.method_script.closed(m.hash()) {
			return Err(Error::refused(Refusal::Method));
		}
		for receiver in receivers(q, p) {
			if receiver == BYTES && m == crate::function::object::Method::IsEmpty {
				continue;
			}
			// These two direct operations also handle hash tables. Require
			// the default provider before skipping the absence check.
			use crate::function::object::Method;
			use crate::modules::collections::{HashMap, HashSet};
			if (receiver == HashMap::HASH && matches!(m, Method::IsEmpty | Method::ContainsKey)
				|| receiver == HashSet::HASH && m == Method::IsEmpty)
				&& c.default_function(Hash::associated_function(receiver, m.hash()))
			{
				continue;
			}
			if m.provider(receiver).is_some() {
				continue;
			}
			let h = Hash::associated_function(receiver, m.hash());
			if c.lookup_function(h).is_some() {
				return Err(Error::refused(Refusal::Method));
			}
			self.builder.record_absent(h)?;
		}
		if m == crate::function::object::Method::IsEmpty {
			// Direct is_empty never calls this target, but runtime validation needs its handler pin.
			self.bind_bytes(c, m.hash(), true, resolve)?;
		}
		self.checked_object |= m.bit();
		Ok(())
	}
}

impl CompileTransaction {
	/// Certifies a C17c numeric method site whose receiver type is not proven:
	/// every stock provider is its std registration, and no other receiver a
	/// new value or a source item can have provides `m`.
	pub(crate) fn number_method(
		&mut self,
		c: &Context,
		q: &crate::query::QueryInner<'_>,
		p: &crate::compile::Pool,
		m: crate::function::number::Method,
	) -> Result<()> {
		use crate::function::number::{Pair, Receiver};
		if m.shared_name() || !m.instance() || !c.number_method(m) {
			return Err(Error::refused(Refusal::Method));
		}
		if self.checked_number & m.bit() != 0 {
			return Ok(());
		}
		if q.method_script.closed(m.hash()) {
			return Err(Error::refused(Refusal::Method));
		}
		for receiver in receivers(q, p) {
			if Receiver::from_hash(receiver).is_some_and(|r| Pair::new(m, r).is_some()) {
				continue;
			}
			let h = Hash::associated_function(receiver, m.hash());
			if c.lookup_function(h).is_some() {
				return Err(Error::refused(Refusal::Method));
			}
			self.builder.record_absent(h)?;
		}
		self.checked_number |= m.bit();
		Ok(())
	}
}

impl CompileTransaction {
	/// Certifies a C17d terminal or adapter on its first use in this compile.
	pub(crate) fn iter_terminal(
		&mut self,
		c: &Context,
		t: crate::function::iter_terminal::Terminal,
	) -> Result<()> {
		if self.checked_terminal & t.bit() != 0 {
			return Ok(());
		}
		if !crate::function::iter_terminal::provided(c, t) {
			return Err(Error::refused(Refusal::Method));
		}
		self.checked_terminal |= t.bit();
		Ok(())
	}

	/// Certifies a C17e closure adapter or consumer on its first use in this
	/// compile. `rev` also proves the std iterators without one still lack it.
	pub(crate) fn iter_closure(
		&mut self,
		c: &Context,
		f: crate::function::iter_terminal::Closure,
	) -> Result<()> {
		use crate::function::iter_terminal::{closure_provided, Closure, IRREVERSIBLE};
		if self.checked_closure & f.bit() != 0 {
			return Ok(());
		}
		if !closure_provided(c, f) {
			return Err(Error::refused(Refusal::Method));
		}
		if f == Closure::Rev {
			for receiver in IRREVERSIBLE {
				let h = Hash::associated_function(receiver, f.hash());
				if c.lookup_function(h).is_some() {
					return Err(Error::refused(Refusal::Method));
				}
				self.builder.record_absent(h)?;
			}
		}
		self.checked_closure |= f.bit();
		Ok(())
	}

	/// Certifies a C17d terminal or adapter, or `next` (`None`), on the
	/// iterators only a C17e chain reaches.
	pub(crate) fn iter_extended(
		&mut self,
		c: &Context,
		t: Option<crate::function::iter_terminal::Terminal>,
	) -> Result<()> {
		let bit = t.map_or(1 << 15, |t| t.bit());
		if self.checked_extended & bit != 0 {
			return Ok(());
		}
		let provided = match t {
			Some(t) => crate::function::iter_terminal::extended_provided(c, t),
			None => crate::function::iter_terminal::extended_next_provided(c),
		};
		if !provided {
			return Err(Error::refused(Refusal::Method));
		}
		self.checked_extended |= bit;
		Ok(())
	}

	/// Certifies `::std::iter::range` on its first use in this compile.
	pub(crate) fn iter_range(&mut self, c: &Context) -> Result<()> {
		const RANGE: u16 = 1 << 13;
		if self.checked_terminal & RANGE != 0 {
			return Ok(());
		}
		if !crate::function::iter_terminal::range_provided(c) {
			return Err(Error::refused(Refusal::Native));
		}
		self.checked_terminal |= RANGE;
		Ok(())
	}
}

impl CompileTransaction {
	/// Whether adding dynamic dispatch can preserve every native provider.
	/// A failed probe must leave existing proven native fast paths available.
	pub(crate) fn supports_dynamic_method(
		&self,
		context: &Context,
		query: &crate::query::QueryInner<'_>,
		pool: &crate::compile::Pool,
		name: Hash,
	) -> bool {
		if self.checked_dynamic.contains(&name) {
			return true;
		}
		query.instances.complete()
			&& receivers(query, pool).all(|receiver| {
				absent(context, receiver, Hash::associated_function(receiver, name))
					|| native_method(
						context,
						receiver,
						name,
						self.files,
						query.items.keys().map(|id| pool.item_type_hash(*id)),
					)
					.is_some()
			})
	}

	/// Proves stock's dispatch over builtin and source types. A native provider
	/// must have a certified core implementation; otherwise the site is refused.
	/// Native adapters take precedence over script instance methods.
	/// Missing keys carry an absence proof. Once per name.
	pub(crate) fn dynamic_method(
		&mut self,
		context: &Context,
		query: &crate::query::QueryInner<'_>,
		pool: &crate::compile::Pool,
		name: Hash,
		resolve: &mut dyn FnMut(Hash, Option<NativeBody>) -> Result<u32>,
	) -> Result<()> {
		if self.checked_dynamic.contains(&name) {
			return Ok(());
		}
		if !query.instances.complete() {
			return Err(Error::refused(Refusal::Method));
		}
		for receiver in receivers(query, pool) {
			let hash = Hash::associated_function(receiver, name);
			if let Some(handler) = context.lookup_function(hash) {
				let native = native_method(
					context,
					receiver,
					name,
					self.files,
					query.items.keys().map(|id| pool.item_type_hash(*id)),
				)
				.ok_or_else(|| Error::refused(Refusal::Method))?;
				if receiver == crate::alloc::String::HASH
					&& ByteFunction::associated(hash).is_some()
				{
					self.byte_producer(context, false)?;
				}
				// The certified Object adapter handles both receivers. Share its
				// code, keeping each handler pinned under its own method hash.
				let contains = crate::function::object::Method::ContainsKey;
				let id = if receiver == crate::modules::collections::HashMap::HASH
					&& name == contains.hash()
					&& context.object_method(contains)
					&& context.default_function(hash)
				{
					resolve(
						Hash::associated_function(crate::runtime::Object::HASH, name),
						Some(NativeBody::Intrinsic(contains.id(), contains.arity())),
					)?
				} else {
					resolve(hash, Some(native))?
				};
				self.builder
					.record_method(hash, id, Some(handler.clone()))?;
				continue;
			}
			if !absent(context, receiver, hash) {
				return Err(Error::refused(Refusal::Method));
			}
			self.builder.record_absent(hash)?;
			if let Some(item) = query.instances.get(hash) {
				let id = resolve(item, None)?;
				self.builder.record_method(hash, id, None)?;
			}
		}
		self.checked_dynamic.try_push(name)?;
		Ok(())
	}
}

impl CompileTransaction {
	/// Admits the use of `function` under `key`, bound to its registration.
	/// `target` is an ordinary function that runs it.
	pub(crate) fn byte_function(
		&mut self,
		context: &Context,
		key: Hash,
		target: u32,
	) -> Result<()> {
		let handler = context.lookup_function(key).ok_or_else(invalid)?.clone();
		self.byte_producer(context, false)?;
		self.builder.record_method(key, target, Some(handler))
	}

	/// Admits the use of the shared method `name` of a type by its path, bound
	/// to its registration under `key`. `target` is an ordinary function that
	/// runs it.
	pub(crate) fn shared_method(
		&mut self,
		context: &Context,
		key: Hash,
		name: Hash,
		target: u32,
	) -> Result<()> {
		let handler = context.lookup_function(key).ok_or_else(invalid)?.clone();
		// Only a program with an absence proof has its runtime checked.
		let missing = crate::function::methods::RECEIVERS
			.iter()
			.copied()
			.find(|&receiver| absent(context, receiver, Hash::associated_function(receiver, name)))
			.ok_or_else(|| Error::refused(Refusal::Native))?;
		self.builder
			.record_absent(Hash::associated_function(missing, name))?;
		self.builder.record_method(key, target, Some(handler))
	}

	pub(crate) fn byte_producer(&mut self, context: &Context, conversion: bool) -> Result<()> {
		let evidence = context.byte_providers.evidence(context)?;
		if !evidence.complete || (conversion && !evidence.conversion) {
			return Err(Error::refused(if conversion {
				Refusal::Method
			} else {
				Refusal::ByteStr
			}));
		}
		// Route producers through the existing cold runtime validation,
		// including programs that otherwise have no host dependencies.
		if !self.produces_bytes {
			self.builder.record_absent(Hash::associated_function(
				BYTES,
				crate::runtime::Protocol::DISPLAY_FMT.hash,
			))?;
			self.produces_bytes = true;
		}
		Ok(())
	}
}

impl Code {
	pub(crate) fn matches_byte_runtime(&self, runtime: &crate::runtime::RuntimeContext) -> bool {
		self.byte_evidence
			.as_ref()
			.zip(runtime.bytes.as_ref())
			.is_some_and(|(a, b)| a.matches(b))
	}

	pub(crate) fn permits_bytes(&self, runtime: Option<&crate::runtime::RuntimeContext>) -> bool {
		self.byte_evidence.as_ref().is_some_and(|e| e.complete)
			&& runtime.is_none_or(|r| self.matches_byte_runtime(r))
	}
}

impl CompileTransaction {
	/// Start with the actual calls in this file. A method body can introduce
	/// further native receivers, including an error arm never taken in a run.
	/// Walk the growing host list once, then seal it through the same reader
	/// and descriptor checks as the calls written directly in the source.
	pub(in crate::execution) fn seal_file_methods(
		&mut self,
		context: &Context,
		missing: &mut Option<Hash>,
		operators: &mut super::file_operators::Operators,
		add: &mut dyn FnMut(Function) -> Result<u32>,
	) -> Result<()> {
		use crate::runtime::conversion::Conversion as C;
		fn outputs(c: C, into: &mut Vec<Hash>) -> Result<()> {
			match c {
				C::Value => (),
				c if c.is_bytes() => (),
				C::Any(h, _) => into.try_push(h)?,
				C::Option(v) | C::Vector(v) => outputs(*v, into)?,
				C::Tuple(items) => {
					for v in items {
						outputs(*v, into)?;
					}
				}
				C::Result(ok, err) => {
					outputs(*ok, into)?;
					outputs(*err, into)?;
				}
				C::Unit | C::Scalar(_) | C::Text | C::CopyText => (),
				_ => return Err(Error::refused(Refusal::Native)),
			}
			Ok(())
		}
		let state = &context.opaque;
		let mut seen = crate::hash::Map::<()>::default();
		let mut pending = Vec::new();
		let mut i = 0;
		while let Some(binding) = self.builder.hosts.get(i) {
			i += 1;
			let key = binding.hash;
			if binding.policy == crate::host::InputPolicy::TypedFile {
				let plan = context
					.lookup_function(key)
					.and_then(|h| state.typed_call(h))
					.ok_or_else(|| {
						// An optional producer dependency may be absent from
						// this installation. Refuse before any file effects.
						*missing = Some(key);
						Error::refused(Refusal::Native)
					})?;
				outputs(*plan.output.success().ok_or_else(invalid)?, &mut pending)?;
			} else {
				for output in [
					state.factories.get(&key),
					state.producer_outputs.get(&key),
					state.method_errors.get(&key),
				]
				.into_iter()
				.flatten()
				{
					pending.try_push(output.hash)?;
				}
			}
			while let Some(receiver) = pending.pop() {
				if seen.try_insert(receiver, ())?.is_some() {
					continue;
				}
				use crate::runtime::Protocol;
				for op in [
					&Protocol::HASH,
					&Protocol::EQ,
					&Protocol::CMP,
					&Protocol::PARTIAL_CMP,
					&Protocol::PARTIAL_EQ,
					&Protocol::CLONE,
					&Protocol::DEBUG_FMT,
					&Protocol::DISPLAY_FMT,
				] {
					let key = Hash::associated_function(receiver, op);
					// The implicit protocols can run inside a container or
					// library call. Absence is a language error, but a present
					// handler without a checked binding must refuse the file.
					match (context.lookup_function(key), state.file_protocols.get(&key)) {
						(None, None) => continue,
						(Some(f), Some(handler)) if f.same_allocation(handler) => (),
						// A producer can return a type from a different module.
						// opaque_type pins its bounded display directly, even
						// when that module has no typed file calls of its own.
						(Some(f), None)
							if op.hash == Protocol::DISPLAY_FMT.hash
								&& state.types.get(&receiver).is_some_and(|r| {
									r.descriptor.display.is_some()
										&& r.witness_key == key
										&& f.same_allocation(&r.witness)
								}) => {}
						_ => {
							*missing = Some(key);
							return Err(Error::refused(if op.hash == Protocol::HASH.hash {
								Refusal::OpaqueArgument
							} else {
								Refusal::Native
							}));
						}
					}
					// A key may reach a table through a held function or
					// iterator. Require EQ on every hashable owner here.
					// Its installed handler is checked on the next iteration.
					if op.hash == Protocol::HASH.hash
						&& !state
							.file_protocols
							.contains_key(&Hash::associated_function(receiver, &Protocol::EQ))
					{
						return Err(Error::refused(Refusal::OpaqueArgument));
					}
				}
				for (name, (_, at)) in &self.file_names {
					let key = Hash::associated_function(receiver, *name);
					if absent(context, receiver, key) {
						self.builder.record_absent(key)?;
					} else if !state
						.methods
						.get(&key)
						.is_some_and(|owner| owner.hash == receiver)
						|| context.host(key).is_none()
					{
						*missing = Some(key);
						return Err(Error::refused(Refusal::Native).at(*at));
					}
				}
				operators.admit(self, context, receiver)?;
				for &name in &self.checked_dynamic {
					let hash = Hash::associated_function(receiver, name);
					let Some(handler) = context.lookup_function(hash) else {
						continue;
					};
					let owner = state
						.methods
						.get(&hash)
						.filter(|o| o.hash == receiver)
						.ok_or_else(|| Error::refused(Refusal::Native))?;
					if !state
						.types
						.get(&receiver)
						.is_some_and(|t| t.descriptor.type_id == owner.id)
					{
						return Err(Error::refused(Refusal::Native));
					}
					let target = context
						.host(hash)
						.ok_or_else(|| Error::refused(Refusal::Native))?;
					let slot = self.builder.host(target)?;
					let wrapper = super::super::lower::native_method_function(
						slot,
						target.signature.arity.into(),
					)?;
					let id = add(wrapper)?;
					self.builder
						.record_method(hash, id, Some(handler.clone()))?;
				}
			}
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::compile::meta::{AssociatedKind, Kind};
	use std::collections::BTreeSet;
	use std::string::{String, ToString};

	/// Methods of types that a value can have, without a body here. A call of
	/// such a name is refused wherever the receiver's type is not proven.
	const WITHOUT_BODY: &[(&str, &str)] = &[];

	/// Library types that still have no ordinary engine value.
	const NOT_CALLED: &[&str] = &["std::fmt::Format", "std::test::Bencher"];

	/// A method that the library gains fails here until it has a body or is
	/// named above. So does a name above that has one.
	#[test]
	fn every_library_method_has_a_body_or_a_reason() {
		let context = Context::with_default_modules().unwrap();
		let metas = context.file_inventory_metas();
		let types: std::vec::Vec<(Hash, String)> = metas
			.iter()
			.filter(|m| !matches!(m.kind, Kind::Function { .. }))
			.filter_map(|m| Some((m.hash, m.item.as_ref()?.to_string())))
			.map(|(hash, item)| (hash, item.trim_start_matches("::").to_string()))
			.collect();
		let (mut bodies, mut methods, mut valueless) = (0, BTreeSet::new(), BTreeSet::new());
		for meta in metas {
			let Kind::Function {
				associated: Some(AssociatedKind::Instance(name)),
				parameters: Hash::EMPTY,
				..
			} = &meta.kind
			else {
				continue;
			};
			let hash = Hash::ident(name.as_ref());
			let (receiver, owner) = types
				.iter()
				.find(|t| Hash::associated_function(t.0, hash) == meta.hash)
				.unwrap_or_else(|| panic!("no type has the method {name}"));
			if !crate::function::methods::RECEIVERS.contains(receiver) {
				let is_trait = metas
					.iter()
					.any(|m| m.hash == *receiver && matches!(m.kind, Kind::Trait));
				if !is_trait && !crate::execution::receiver_domain::unreachable(*receiver) {
					valueless.insert(owner.as_str());
				}
			} else if native_method(&context, *receiver, hash, true, core::iter::empty()).is_some()
			{
				bodies += 1;
			} else {
				methods.insert((owner.as_str(), name.as_ref()));
			}
		}
		assert!(bodies > 500, "{bodies}");
		assert_eq!(methods, WITHOUT_BODY.iter().copied().collect());
		assert_eq!(valueless, NOT_CALLED.iter().copied().collect());
	}
}
