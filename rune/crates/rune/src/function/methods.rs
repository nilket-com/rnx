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
 SPLIT_STRING: crate::modules::string::Split<crate::alloc::String>,
 SPLIT_CHAR: crate::modules::string::Split<char>,
 BYTES: rt::Bytes,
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
		if id == Self::Capacity.known_id() {
			return Some(Self::Capacity);
		}
		if id == Self::Clear.known_id() {
			return Some(Self::Clear);
		}
		Self::CALLS
			.get(id.checked_sub(Self::FIRST_ID)? as usize)
			.copied()
	}

	// Only emitted for a statically known Bytes receiver. Keep adapter()
	// closed for unknown receivers, including script-method collisions.
	pub(crate) fn known_id(self) -> u32 {
		Self::FIRST_ID + self as u32
	}
	pub(crate) fn adapter(self) -> Option<u32> {
		if self == Self::IsEmpty {
			return Some(super::object::Method::IsEmpty.id());
		}
		((self as usize) < Self::CALLS.len()).then_some(Self::FIRST_ID + self as u32)
	}

	pub(crate) fn arity(self) -> u32 {
		match self {
			Self::ExtendStr | Self::Reserve | Self::ReserveExact => 2,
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

	pub(crate) fn untouched(&self, key: Hash) -> bool {
		ByteMethod::provider(key).is_none_or(|method| (self.seen | self.closed) & method.bit() == 0)
	}
}

// The named comparison and clone forwards are checked separately from the
// protocol registrations. The conversion belongs to String, independently.
const BYTE_GROUP: u8 = 1;
const CONVERSION: u8 = 2;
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

	pub(crate) fn protects(key: Hash) -> bool {
		BYTE_KEYS.iter().any(|&(k, _)| k == key)
	}
}

impl ByteProviders {
	fn group(key: Hash) -> u8 {
		if key == INTO_BYTES {
			CONVERSION
		} else if ByteEvidence::protects(key) {
			BYTE_GROUP
		} else {
			0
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
			BYTE_GROUP
		} else if !module.byte_originals.is_empty() {
			CONVERSION
		} else {
			0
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
		if allowed!=0 && (module.byte_originals.len()!=if candidate==BYTE_GROUP {29} else {1}
            || !module.byte_originals.iter().all(|(position,key,original)| {
                module.associated.get(*position).is_some_and(|assoc| {
                    assoc.name.function_parameters==Hash::EMPTY
                    && assoc.name.kind.hash(assoc.container)==*key
                    && matches!(&assoc.kind, crate::module::ModuleAssociatedKind::Function(f)
                        if f.handler.same_allocation(original) && !f.asynchronous && f.trait_hash.is_none())
                })
            })) {allowed=0;}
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
			history: (
				self.attempted,
				self.valid,
				self.seen,
				self.closed,
				self.installed,
			),
			handlers,
		})?;
		Ok(self.snapshot.get_or_init(|| evidence).clone())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn identity_and_fail_closed() {
		assert_eq!(RECEIVERS.len(), 38);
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
