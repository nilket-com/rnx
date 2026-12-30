//! Compile-time closure of unsupported method names. Never invokes a handler.
use crate::runtime as rt;
use crate::{hash, Hash, TypeHash};

const ASSOCIATED: u64 = 0x5ea7_7ffb_cdf5_f302;

macro_rules! receivers {
	($($name:ident: $ty:ty),* $(,)?) => {
		$(const $name: u64 = <$ty>::HASH.into_inner();)*
		pub(crate) const RECEIVERS: &[Hash] = &[$(<$ty>::HASH,)*];
		fn represented(receiver: Hash) -> bool {
			matches!(receiver.into_inner(), $($name)|*)
		}
	};
}
receivers! {
	TUPLE: rt::OwnedTuple, BOOL: bool, I64: i64, U64: u64, F64: f64, CHAR: char,
	ORDERING: core::cmp::Ordering, STRING: crate::alloc::String, VEC: rt::Vec,
	OBJECT: rt::Object, OPTION: Option<rt::Value>, RESULT: Result<rt::Value, rt::Value>,
	FUNCTION: rt::Function, TYPE: rt::Type, RANGE: rt::Range, FROM: rt::RangeFrom,
	FULL: rt::RangeFull, INCLUSIVE: rt::RangeInclusive, TO_INCLUSIVE: rt::RangeToInclusive,
	TO: rt::RangeTo, VEC_ITER: rt::slice::Iter, OBJECT_ITER: rt::object::RuneIter,
	OBJECT_KEYS: rt::object::RuneIterKeys, OBJECT_VALUES: rt::object::RuneValues,
	OPTION_ITER: crate::modules::option::Iter,
	SIGNED_ITER: rt::range::RangeIter<i64>, UNSIGNED_ITER: rt::range::RangeIter<u64>,
	CHAR_ITER: rt::range::RangeIter<char>,
	SIGNED_INCLUSIVE_ITER: rt::range_inclusive::RangeInclusiveIter<i64>,
	UNSIGNED_INCLUSIVE_ITER: rt::range_inclusive::RangeInclusiveIter<u64>,
	CHAR_INCLUSIVE_ITER: rt::range_inclusive::RangeInclusiveIter<char>,
	SIGNED_FROM_ITER: rt::range_from::RangeFromIter<i64>,
	UNSIGNED_FROM_ITER: rt::range_from::RangeFromIter<u64>,
	CHAR_FROM_ITER: rt::range_from::RangeFromIter<char>,
 CHARS: crate::modules::string::Chars, SKIP:crate::modules::iter::Skip, TAKE:crate::modules::iter::Take,
	MAP: crate::modules::iter::Map, FILTER: crate::modules::iter::Filter,
	FILTER_MAP: crate::modules::iter::FilterMap, FLAT_MAP: crate::modules::iter::FlatMap,
	ENUMERATE: crate::modules::iter::Enumerate, CHAIN: crate::modules::iter::Chain,
	REV: crate::modules::iter::Rev, PEEKABLE: crate::modules::iter::Peekable,
 SPLIT_STRING: crate::modules::string::Split<crate::alloc::String>,
 SPLIT_CHAR: crate::modules::string::Split<char>,
	SPLIT_FUNCTION: crate::modules::string::Split<rt::Function>,
 BYTES: rt::Bytes,
	GENERATOR: rt::Generator, GENERATOR_ITER: rt::generator::Iter,
	ONCE: crate::modules::iter::Once, EMPTY: crate::modules::iter::Empty,
	CONTROL_FLOW: rt::ControlFlow, GENERATOR_STATE: rt::GeneratorState, FUTURE: rt::Future, STREAM: rt::Stream,
	PARSE_INT_ERROR: core::num::ParseIntError, PARSE_FLOAT_ERROR: core::num::ParseFloatError,
	PARSE_CHAR_ERROR: core::char::ParseCharError, UTF8_ERROR: crate::alloc::string::FromUtf8Error,
}

#[derive(Default)]
pub(crate) struct State {
	names: hash::Map<()>,
	all: bool,
}
impl State {
	pub(crate) fn close(&mut self, name: Hash) {
		if !self.all && self.names.try_insert(name, ()).is_err() {
			self.all = true;
		}
	}
	pub(crate) fn close_all(&mut self) {
		self.all = true;
	}
	pub(crate) fn closed(&self, name: Hash) -> bool {
		self.all || self.names.contains_key(&name)
	}
	/// `base` is the associated hash already computed by stock, before parameters.
	pub(crate) fn associated(&mut self, receiver: Hash, base: Hash) {
		if represented(receiver) {
			self.close(Hash::new(
				base.into_inner() ^ receiver.into_inner() ^ ASSOCIATED,
			));
		}
	}
}

/// Script instance functions by `Hash::associated_function(type, name)`, recorded
/// while indexing. A failed insert makes every lookup miss, so no target is guessed.
#[derive(Default)]
pub(crate) struct Instances {
	pub(crate) result_callback_site: bool,
	items: hash::Map<(Hash, usize)>,
	incomplete: bool,
}
impl Instances {
	/// The complete source index has at least one possible script target.
	pub(crate) fn has_functions(&self) -> bool {
		!self.incomplete && !self.items.is_empty()
	}

	pub(crate) fn insert(&mut self, associated: Hash, item: Hash, parameters: usize) {
		if !self.incomplete
			&& self
				.items
				.try_insert(associated, (item, parameters))
				.is_err()
		{
			self.incomplete = true;
		}
	}
	/// Records that some script instance function may be missing from the map.
	pub(crate) fn mark_incomplete(&mut self) {
		self.incomplete = true;
	}
	/// Whether every script instance function is in the map, so a miss proves
	/// that no script function sits at a key.
	pub(crate) fn complete(&self) -> bool {
		!self.incomplete
	}
	/// The item hash of the script instance function at `associated`.
	pub(crate) fn get(&self, associated: Hash) -> Option<Hash> {
		if self.incomplete {
			return None;
		}
		self.items.get(&associated).map(|&(item, _)| item)
	}

	pub(crate) fn parameters(&self, associated: Hash) -> Option<usize> {
		if self.incomplete {
			return None;
		}
		self.items
			.get(&associated)
			.map(|&(_, parameters)| parameters)
	}
}

/// Only the first nine providers use new intrinsic IDs. IsEmpty shares
/// the existing Object instruction. Other keys are certified for the
/// admission rules that will eventually let byte values reach these sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ByteMethod {
	First,
	Last,
	AsVec,
	IntoVec,
	FromVec,
	ExtendStr,
	Reserve,
	ReserveExact,
	ShrinkToFit,
	IsEmpty,
	Len,
	Push,
	Insert,
	Remove,
	Pop,
	Construct,
	WithCapacity,
	Extend,
	Capacity,
	Clear,
	IndexGet,
	IndexSet,
	Clone,
}

impl ByteMethod {
	const FIRST_ID: u32 = 0x8000_3000;
	const CALLS: [Self; 9] = [
		Self::First,
		Self::Last,
		Self::AsVec,
		Self::IntoVec,
		Self::FromVec,
		Self::ExtendStr,
		Self::Reserve,
		Self::ReserveExact,
		Self::ShrinkToFit,
	];

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		if let Some(method) = [
			Self::Capacity,
			Self::Clear,
			Self::Construct,
			Self::WithCapacity,
			Self::Insert,
			Self::Remove,
			Self::Pop,
			Self::Extend,
		]
		.into_iter()
		.find(|method| method.known_id() == id)
		{
			return Some(method);
		}
		Self::CALLS
			.get(id.checked_sub(Self::FIRST_ID)? as usize)
			.copied()
	}

	// adapter() stays closed for the methods that only a known receiver has.
	pub(crate) fn known_id(self) -> u32 {
		Self::FIRST_ID + self as u32
	}
	pub(crate) fn adapter(self) -> Option<u32> {
		if self == Self::IsEmpty {
			return Some(super::object::Method::IsEmpty.id());
		}
		let shared = matches!(
			self,
			Self::Clear | Self::Insert | Self::Remove | Self::Pop | Self::Extend | Self::Capacity
		);
		(shared || (self as usize) < Self::CALLS.len()).then_some(self.known_id())
	}

	pub(crate) fn arity(self) -> u32 {
		match self {
			Self::Insert => 3,
			Self::Extend | Self::ExtendStr | Self::Reserve | Self::ReserveExact | Self::Remove => 2,
			Self::Construct => 0,
			_ => 1,
		}
	}

	pub(crate) fn protocol(self) -> bool {
		matches!(self, Self::IndexGet | Self::IndexSet | Self::Clone)
	}

	pub(crate) fn bit(self) -> u32 {
		1 << self as u32
	}

	#[inline(never)]
	pub(crate) fn provider(key: Hash) -> Option<Self> {
		macro_rules! names {
			($($key:ident => $variant:ident($name:ident)),* $(,)?) => {{
				$(const $key: u64 = crate::hash_in!(crate, ::std::bytes::Bytes.$name).into_inner();)*
				match key.into_inner() {
					$($key => Some(Self::$variant),)*
					GET => Some(Self::IndexGet),
					SET => Some(Self::IndexSet),
					CLONE => Some(Self::Clone),
					_ => None,
				}
			}};
		}
		const BASE: u64 = BYTES ^ ASSOCIATED;
		const GET: u64 = BASE ^ rt::Protocol::INDEX_GET.hash.into_inner();
		const SET: u64 = BASE ^ rt::Protocol::INDEX_SET.hash.into_inner();
		const CLONE: u64 = BASE ^ rt::Protocol::CLONE.hash.into_inner();
		names! {
			FIRST => First(first),
			LAST => Last(last),
			AS_VEC => AsVec(as_vec),
			INTO_VEC => IntoVec(into_vec),
			FROM_VEC => FromVec(from_vec),
			EXTEND_STR => ExtendStr(extend_str),
			RESERVE => Reserve(reserve),
			RESERVE_EXACT => ReserveExact(reserve_exact),
			SHRINK_TO_FIT => ShrinkToFit(shrink_to_fit),
			IS_EMPTY => IsEmpty(is_empty),
			LEN => Len(len),
			PUSH => Push(push),
			INSERT => Insert(insert),
			REMOVE => Remove(remove),
			POP => Pop(pop),
			NEW => Construct(new),
			WITH_CAPACITY => WithCapacity(with_capacity),
			EXTEND => Extend(extend),
			CAPACITY => Capacity(capacity),
			CLEAR => Clear(clear),
		}
	}
}

/// A failed installation can leave functions behind. Only publish bits
/// after the whole module succeeds, and never reopen a conflicting key.
#[derive(Default)]
pub(crate) struct ByteProviders {
	pub(crate) snapshot: std::sync::OnceLock<crate::sync::Arc<ByteEvidence>>,
	attempted: u8,
	valid: u8,
	pub(crate) installed: u32,
	seen: u32,
	closed: u32,
	/// A module added a function to `FromUtf8Error`, which has none.
	pub(crate) error_type: bool,
}

impl ByteProviders {
	// The named forward and its source protocol can each be replaced alone.
	pub(crate) const ORDER: u32 = 1 << 26;
	pub(crate) const FORWARD: u32 = 1 << 28;
	pub(crate) const NAMED: Hash = crate::hash_in!(crate, ::std::bytes::Bytes.cmp);

	#[inline(never)]
	pub(crate) fn operation(key: Hash) -> u32 {
		const BASE: u64 = BYTES ^ ASSOCIATED;
		const PARTIAL_EQ: u64 = BASE ^ rt::Protocol::PARTIAL_EQ.hash.into_inner();
		const EQ: u64 = BASE ^ rt::Protocol::EQ.hash.into_inner();
		const PARTIAL_CMP: u64 = BASE ^ rt::Protocol::PARTIAL_CMP.hash.into_inner();
		const CMP: u64 = BASE ^ rt::Protocol::CMP.hash.into_inner();
		const DEBUG: u64 = BASE ^ rt::Protocol::DEBUG_FMT.hash.into_inner();
		const NAMED: u64 = ByteProviders::NAMED.into_inner();
		match key.into_inner() {
			PARTIAL_EQ => 1 << 23,
			EQ => 1 << 24,
			PARTIAL_CMP => 1 << 25,
			CMP => Self::ORDER,
			DEBUG => 1 << 27,
			NAMED => Self::FORWARD,
			_ => 0,
		}
	}

	pub(crate) fn touch(&mut self, key: Hash) {
		let bit = ByteMethod::provider(key).map_or_else(|| Self::operation(key), ByteMethod::bit);
		self.closed |= self.seen & bit;
		self.seen |= bit;
	}

	pub(crate) fn close(&mut self, base: Hash) {
		self.closed |=
			ByteMethod::provider(base).map_or_else(|| Self::operation(base), ByteMethod::bit);
	}

	pub(crate) fn open(&self, bit: u32) -> bool {
		self.closed & bit == 0
	}

	pub(crate) fn certified(&self, method: ByteMethod) -> bool {
		self.installed & !self.closed & method.bit() != 0
	}

	/// Whether nothing ever registered the byte function of `String` with the
	/// method's key `key`. A removed one is not known to be absent.
	pub(crate) fn never_registered(&self, key: Hash) -> bool {
		ByteFunction::associated(key).is_none_or(|f| self.attempted & f.groups() == 0)
	}

	pub(crate) fn untouched(&self, key: Hash) -> bool {
		ByteMethod::provider(key).is_none_or(|method| (self.seen | self.closed) & method.bit() == 0)
	}
}

// The named comparison and clone forwards are checked separately from the
// protocol registrations. The conversion belongs to String, independently.
const BYTE_GROUP: u8 = 1;
const CONVERSION: u8 = 2;
const FROM_UTF8: u8 = 4;
const AS_BYTES: u8 = 8;
// The qualified names of the constructors and of the conversion. Only a use
// of one of those functions depends on these.
const CONSTRUCTOR_PATHS: u8 = 16;
const CONVERSION_PATH: u8 = 32;
pub(crate) const INTO_BYTES: Hash = crate::hash_in!(crate, ::std::string::String.into_bytes);
pub(crate) const BYTE_KEYS: &[(Hash, bool)] = &[
	(crate::hash_in!(crate, ::std::bytes::Bytes.is_empty), true),
	(
		crate::hash_in!(crate, ::std::bytes::Bytes.reserve_exact),
		true,
	),
	(
		crate::hash_in!(crate, ::std::bytes::Bytes.shrink_to_fit),
		true,
	),
	(crate::hash_in!(crate, ::std::bytes::Bytes.first), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.last), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.as_vec), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.into_vec), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.extend_str), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.from_vec), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.reserve), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.clear), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.capacity), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.pop), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.extend), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.insert), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.remove), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.new), true),
	(
		crate::hash_in!(crate, ::std::bytes::Bytes.with_capacity),
		true,
	),
	(crate::hash_in!(crate, ::std::bytes::Bytes.len), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.push), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.clone), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.eq), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.ne), true),
	(
		crate::hash_in!(crate, ::std::bytes::Bytes.partial_cmp),
		true,
	),
	(crate::hash_in!(crate, ::std::bytes::Bytes.lt), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.le), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.gt), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.ge), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.cmp), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.min), true),
	(crate::hash_in!(crate, ::std::bytes::Bytes.max), true),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::GET.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SET.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::INDEX_GET.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::INDEX_SET.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::PARTIAL_EQ.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::EQ.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::PARTIAL_CMP.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::GT.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::GE.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::LT.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::LE.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::MAX.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::MIN.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::CMP.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::NEG.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::NOT.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::ADD.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::ADD_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SUB.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SUB_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::MUL.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::MUL_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::DIV.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::DIV_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::REM.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::REM_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::BIT_AND.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::BIT_AND_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::BIT_XOR.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::BIT_XOR_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::BIT_OR.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::BIT_OR_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SHL.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SHL_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SHR.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SHR_ASSIGN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::DISPLAY_FMT.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::DEBUG_FMT.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::INTO_ITER.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::NEXT.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::NTH.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::NTH_BACK.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::SIZE_HINT.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::LEN.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::NEXT_BACK.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::INTO_FUTURE.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::INTO_TYPE_NAME.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::IS_VARIANT.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::TRY.hash.into_inner()),
		false,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::HASH.hash.into_inner()),
		true,
	),
	(
		Hash::new(BYTES ^ ASSOCIATED ^ rt::Protocol::CLONE.hash.into_inner()),
		true,
	),
	(
		crate::hash_in!(crate, ::std::string::String.into_bytes),
		true,
	),
];

pub(crate) struct ByteEvidence {
	pub(crate) complete: bool,
	pub(crate) conversion: bool,
	/// The groups whose only registration is the standard one. `matches`
	/// ignores it: only a use of a `ByteFunction` depends on it.
	standard: u8,
	history: (u8, u8, u32, u32, u32),
	handlers: crate::alloc::Vec<(Hash, rt::FunctionHandler)>,
}

impl ByteEvidence {
	pub(crate) fn matches(&self, other: &Self) -> bool {
		core::ptr::eq(self, other)
			|| (self.history == other.history
				&& self.complete == other.complete
				&& self.conversion == other.conversion
				&& self.handlers.len() == other.handlers.len()
				&& self
					.handlers
					.iter()
					.zip(&other.handlers)
					.all(|((ka, a), (kb, b))| ka == kb && a.same_allocation(b)))
	}

	fn provides(&self, function: ByteFunction) -> bool {
		self.standard & function.groups() == function.groups()
	}

	pub(crate) fn protects(key: Hash) -> bool {
		BYTE_KEYS.iter().any(|&(k, _)| k == key)
	}
}

impl ByteProviders {
	fn group(key: Hash) -> u8 {
		match ByteFunction::named(key) {
			Some(ByteFunction::FromUtf8) => FROM_UTF8,
			Some(ByteFunction::AsBytes) => AS_BYTES,
			Some(ByteFunction::IntoBytes) if key == INTO_BYTES => CONVERSION,
			Some(ByteFunction::IntoBytes) => CONVERSION_PATH,
			_ if ByteEvidence::protects(key) => BYTE_GROUP,
			Some(_) => CONSTRUCTOR_PATHS,
			None => 0,
		}
	}

	#[cfg(test)]
	pub(crate) fn invalidate(&mut self, key: Hash) {
		let group = Self::group(key);
		if group != 0 {
			self.snapshot.take();
			self.valid &= !group;
			self.attempted |= group;
		}
	}

	// Begin before preflight and unique-module deduplication. Only a complete,
	// first installation can publish an original group again at the end.
	pub(crate) fn begin_module(&mut self, module: &crate::Module, trusted: bool) -> u8 {
		self.snapshot.take();
		let candidate = if module.bytes_prefix != 0 {
			BYTE_GROUP | CONSTRUCTOR_PATHS
		} else {
			module
				.byte_originals
				.iter()
				.filter_map(|(_, key, _)| ByteFunction::associated(*key))
				.fold(0, |groups, function| groups | function.groups())
		};
		let mut touched = candidate;
		let mut allowed = candidate & !self.attempted;
		if !trusted {
			for item in &module.items {
				let group = Self::group(item.hash);
				touched |= group;
				allowed &= !group;
			}
			for (position, assoc) in module.associated.iter().enumerate() {
				let key = assoc.name.kind.hash(assoc.container);
				let group =
					if assoc.container == rt::Bytes::HASH {
						BYTE_GROUP
					} else {
						Self::group(key)
					} | Self::group(key.with_function_parameters(assoc.name.function_parameters));
				touched |= group;
				if group != 0 && !module.byte_originals.iter().any(|(i, _, _)| *i == position) {
					allowed &= !group;
				}
			}
			if module.trait_impls.iter().any(|t| t.hash == rt::Bytes::HASH) {
				touched |= BYTE_GROUP;
				if module.trait_impls.len() != 5 {
					allowed &= !BYTE_GROUP;
				}
			}
		}
		if candidate & BYTE_GROUP != 0 && module.byte_originals.len() != 29 {
			allowed = 0;
		}
		if allowed != 0 {
			for (position, key, original) in &module.byte_originals {
				let genuine = module.associated.get(*position).is_some_and(|assoc| {
					assoc.name.function_parameters == Hash::EMPTY
						&& assoc.name.kind.hash(assoc.container) == *key
						&& matches!(&assoc.kind, crate::module::ModuleAssociatedKind::Function(f)
							if f.handler.same_allocation(original) && !f.asynchronous && f.trait_hash.is_none())
				});
				if !genuine {
					allowed &= !Self::group(*key);
				}
			}
		}
		self.attempted |= touched;
		self.valid &= !touched;
		allowed
	}

	pub(crate) fn finish_group(&mut self, pending: u8) {
		self.valid |= pending;
	}

	pub(crate) fn evidence(
		&self,
		context: &crate::Context,
	) -> crate::alloc::Result<crate::sync::Arc<ByteEvidence>> {
		if let Some(evidence) = self.snapshot.get() {
			return Ok(evidence.clone());
		}
		let mut complete =
			self.valid & BYTE_GROUP != 0 && self.installed == (1 << 29) - 1 && self.closed == 0;
		let mut conversion = self.valid & CONVERSION != 0;
		// Reserve for the standard context. Unexpected keys still enter
		// the evidence through try_push and invalidate the record.
		const PRESENT: usize = {
			let mut count = 0;
			let mut i = 0;
			while i < BYTE_KEYS.len() {
				count += BYTE_KEYS[i].1 as usize;
				i += 1;
			}
			count
		};
		let mut handlers = crate::alloc::Vec::try_with_capacity(PRESENT)?;
		for &(key, expected) in BYTE_KEYS {
			let function = context.lookup_function(key);
			if key == INTO_BYTES {
				conversion &= function.is_some();
			} else {
				complete &= expected == function.is_some();
			}
			if let Some(f) = function {
				handlers.try_push((key, f.clone()))?;
			}
		}
		for (named, protocol) in [
			(Self::NAMED, rt::Protocol::CMP.hash),
			(
				crate::hash_in!(crate, ::std::bytes::Bytes.clone),
				rt::Protocol::CLONE.hash,
			),
		] {
			complete &= context
				.lookup_function(named)
				.zip(context.lookup_function(Hash::associated_function(rt::Bytes::HASH, protocol)))
				.is_some_and(|(a, b)| a.same_allocation(b));
		}
		let evidence = crate::sync::Arc::try_new(ByteEvidence {
			complete,
			conversion,
			// A function on `FromUtf8Error` spoils only the one that makes it.
			standard: self.valid & if self.error_type { !FROM_UTF8 } else { !0 },
			history: (
				self.attempted & (BYTE_GROUP | CONVERSION),
				self.valid & (BYTE_GROUP | CONVERSION),
				self.seen,
				self.closed,
				self.installed,
			),
			handlers,
		})?;
		Ok(self.snapshot.get_or_init(|| evidence).clone())
	}
}

/// The functions that build a byte string or convert one, by either of the two
/// keys of a registration: the method's and that of its qualified name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ByteFunction {
	Construct,
	WithCapacity,
	FromVec,
	FromUtf8,
	AsBytes,
	IntoBytes,
}

impl ByteFunction {
	pub(crate) const FROM_UTF8_ID: u32 = 0x8000_3018;
	pub(crate) const AS_BYTES_ID: u32 = 0x8000_3019;

	/// The function registered under the method key `key`.
	pub(crate) fn associated(key: Hash) -> Option<Self> {
		Some(match key {
			crate::hash_in!(crate, ::std::bytes::Bytes.new) => Self::Construct,
			crate::hash_in!(crate, ::std::bytes::Bytes.with_capacity) => Self::WithCapacity,
			crate::hash_in!(crate, ::std::bytes::Bytes.from_vec) => Self::FromVec,
			crate::hash_in!(crate, ::std::string::String.from_utf8) => Self::FromUtf8,
			crate::hash_in!(crate, ::std::string::String.as_bytes) => Self::AsBytes,
			INTO_BYTES => Self::IntoBytes,
			_ => return None,
		})
	}

	/// The function that `hash` names in a path.
	pub(crate) fn named(hash: Hash) -> Option<Self> {
		Some(match hash {
			crate::hash_in!(crate, ::std::bytes::Bytes::new) => Self::Construct,
			crate::hash_in!(crate, ::std::bytes::Bytes::with_capacity) => Self::WithCapacity,
			crate::hash_in!(crate, ::std::bytes::Bytes::from_vec) => Self::FromVec,
			crate::hash_in!(crate, ::std::string::String::from_utf8) => Self::FromUtf8,
			crate::hash_in!(crate, ::std::string::String::as_bytes) => Self::AsBytes,
			crate::hash_in!(crate, ::std::string::String::into_bytes) => Self::IntoBytes,
			_ => return Self::associated(hash),
		})
	}

	/// The method's key and that of the qualified name.
	pub(crate) fn keys(self) -> [Hash; 2] {
		match self {
			Self::Construct => [
				crate::hash_in!(crate, ::std::bytes::Bytes.new),
				crate::hash_in!(crate, ::std::bytes::Bytes::new),
			],
			Self::WithCapacity => [
				crate::hash_in!(crate, ::std::bytes::Bytes.with_capacity),
				crate::hash_in!(crate, ::std::bytes::Bytes::with_capacity),
			],
			Self::FromVec => [
				crate::hash_in!(crate, ::std::bytes::Bytes.from_vec),
				crate::hash_in!(crate, ::std::bytes::Bytes::from_vec),
			],
			Self::FromUtf8 => [
				crate::hash_in!(crate, ::std::string::String.from_utf8),
				crate::hash_in!(crate, ::std::string::String::from_utf8),
			],
			Self::AsBytes => [
				crate::hash_in!(crate, ::std::string::String.as_bytes),
				crate::hash_in!(crate, ::std::string::String::as_bytes),
			],
			Self::IntoBytes => [
				INTO_BYTES,
				crate::hash_in!(crate, ::std::string::String::into_bytes),
			],
		}
	}

	/// Every group of its keys.
	fn groups(self) -> u8 {
		match self {
			Self::Construct | Self::WithCapacity | Self::FromVec => BYTE_GROUP | CONSTRUCTOR_PATHS,
			Self::FromUtf8 => FROM_UTF8,
			Self::AsBytes => AS_BYTES,
			Self::IntoBytes => CONVERSION | CONVERSION_PATH,
		}
	}

	/// The engine's operation and its number of arguments.
	pub(crate) fn intrinsic(self) -> (u32, u32) {
		match self {
			Self::Construct => (ByteMethod::Construct.known_id(), 0),
			Self::WithCapacity => (ByteMethod::WithCapacity.known_id(), 1),
			Self::FromVec => (ByteMethod::FromVec.known_id(), 1),
			Self::FromUtf8 => (Self::FROM_UTF8_ID, 1),
			Self::AsBytes => (Self::AS_BYTES_ID, 1),
			Self::IntoBytes => (crate::execution::code::STRING_INTO_LOCAL_BYTES, 1),
		}
	}

	/// Whether this is still the standard function under both of its keys, in a
	/// context whose byte strings are the standard ones.
	pub(crate) fn certified(self, context: &crate::Context) -> bool {
		let [method, path] = self.keys().map(|key| context.lookup_function(key));
		method.zip(path).is_some_and(|(a, b)| a.same_allocation(b))
			&& context
				.byte_providers
				.evidence(context)
				.is_ok_and(|evidence| evidence.complete && evidence.provides(self))
	}

	/// Whether `runtime` has `expected` under both keys, registered once.
	pub(crate) fn matches_runtime(
		self,
		runtime: &rt::RuntimeContext,
		expected: &rt::FunctionHandler,
	) -> bool {
		self.keys().iter().all(|key| {
			runtime
				.function(key)
				.is_some_and(|actual| expected.same_allocation(actual))
		}) && runtime.bytes.as_ref().is_some_and(|b| b.provides(self))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn identity_and_fail_closed() {
		assert_eq!(RECEIVERS.len(), 61);
		for receiver in RECEIVERS {
			assert!(represented(*receiver));
			for name in ["unrecognized", "parse", "next_back"] {
				let hash = Hash::ident(name);
				let mut state = State::default();
				state.associated(*receiver, Hash::associated_function(*receiver, hash));
				assert!(state.closed(hash));
				assert!(!state.closed(Hash::ident("another")));
				state.close_all();
				assert!(state.closed(Hash::ident("another")));
			}
		}
	}
}
