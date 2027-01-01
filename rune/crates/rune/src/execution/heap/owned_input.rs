//! Iterative, occurrence-counted export for the sealed owned input route.
use super::{Payload, Store};
use crate::execution::{
	error::{Error, ErrorKind, Result},
	value::{Type, Value},
};
use crate::function::host::owned_tree::{Capsule, TreeKind, TreeNode};
use crate::{alloc::String, runtime};
use core::fmt::Write;

pub(super) struct Budget {
	pub(super) used: usize,
	pub(super) limit: usize,
}
impl Budget {
	pub(super) fn charge(&mut self, n: usize) -> Result<()> {
		let used = self.used.checked_add(n).ok_or_else(limit)?;
		if used > self.limit {
			return Err(limit());
		}
		self.used = used;
		Ok(())
	}
	pub(super) fn room<T>(&mut self, v: &mut std::vec::Vec<T>, additional: usize) -> Result<()> {
		let need = v.len().checked_add(additional).ok_or_else(limit)?;
		if need <= v.capacity() {
			return Ok(());
		}
		let target = need.max(v.capacity().saturating_mul(2));
		let old = v.capacity() * size_of::<T>();
		let bytes = target.checked_mul(size_of::<T>()).ok_or_else(limit)?;
		self.charge(bytes)?; // Count old + replacement during reallocation.
		v.try_reserve_exact(target - v.len())
			.map_err(|_| Error::new(ErrorKind::Allocation, "owned host input"))?;
		let actual = v.capacity() * size_of::<T>();
		if actual > bytes {
			self.charge(actual - bytes)?;
		}
		self.used -= old;
		Ok(())
	}
	pub(super) fn text(&mut self, s: &str) -> Result<String> {
		self.charge(s.len())?;
		Ok(String::try_from(s)?)
	}
}
fn invalid() -> Error {
	Error::new(ErrorKind::InvalidCode, "owned host input invariant")
}
fn description_limit() -> Error {
	Error::new(
		ErrorKind::Unsupported,
		"owned host input diagnostic exceeds 1024 bytes",
	)
}
fn limit() -> Error {
	Error::new(ErrorKind::StoreCapacity, "owned host input bytes")
}
struct Frame {
	value: Value,
	node: usize,
	next: usize,
	len: usize,
	depth: usize,
}
fn track(value: Value, store: &Store) -> Result<bool> {
	Ok(matches!(
		store.host_tag(value)?,
		(Type::Vec | Type::Tuple | Type::Object, _)
	))
}
fn child(store: &Store, value: Value, index: usize) -> Result<(Option<&str>, Value)> {
	let Value::Heap(h) = value else {
		return Err(Error::new(ErrorKind::InvalidCode, "owned input child"));
	};
	Ok(match store.payload(h)? {
		Payload::List { values, .. } => (None, *values.get(index).ok_or_else(invalid)?),
		Payload::Record { fields, .. } | Payload::Object { fields, .. } => {
			let (k, v) = fields.get(index).ok_or_else(invalid)?;
			(Some(k.as_str()), *v)
		}
		Payload::Variant {
			payload: Some(v), ..
		} if index == 0 => (None, *v),
		_ => return Err(Error::new(ErrorKind::InvalidCode, "owned input child")),
	})
}
// Diagnostic rendering is bounded on the stack before allocating its owned copy.
struct Text {
	bytes: [u8; 1024],
	len: usize,
}
impl core::fmt::Write for Text {
	fn write_str(&mut self, s: &str) -> core::fmt::Result {
		let end = self.len.checked_add(s.len()).ok_or(core::fmt::Error)?;
		let out = self.bytes.get_mut(self.len..end).ok_or(core::fmt::Error)?;
		out.copy_from_slice(s.as_bytes());
		self.len = end;
		Ok(())
	}
}
fn description(store: &Store, value: Value, budget: &mut Budget) -> Result<String> {
	use crate::execution::{error::TypeName, nominal};
	let mut text = Text {
		bytes: [0; 1024],
		len: 0,
	};
	let name = store.diagnostic_type(value).ok_or_else(invalid)?;
	let write = match value {
		Value::Function { .. } => write!(text, "a function"),
		Value::Heap(_) => {
			let (tag, live) = store.host_tag(value)?;
			match (tag, live) {
				(Type::Result, true) => write!(text, "a result"),
				(Type::Function, true) => write!(text, "a function"),
				(Type::Struct(n), _) => {
					let mut buffer = [0; 256];
					let len = nominal::name_copy(n, &mut buffer).ok_or_else(invalid)?;
					let item = core::str::from_utf8(&buffer[..len]).map_err(|_| invalid())?;
					match nominal::shape_copy(n).ok_or_else(invalid)? {
						nominal::Shape::Empty => write!(text, "empty struct {item}"),
						_ if !live => write!(text, "{item} (an external reference)"),
						nominal::Shape::Tuple(_) => write!(text, "tuple struct {item}"),
						nominal::Shape::Named => write!(text, "struct {item}"),
					}
				}
				_ => {
					if let Some(full) = super::opaque::packet_name(name) {
						write!(text, "{full} (an external reference)")
					} else if matches!(name, TypeName::Struct(_)) {
						write!(text, "{name} (an external reference)")
					} else {
						write!(text, "::{name} (an external reference)")
					}
				}
			}
		}
		_ => write!(text, "::{name}"),
	};
	write.map_err(|_| description_limit())?;
	budget.text(core::str::from_utf8(&text.bytes[..text.len]).map_err(|_| invalid())?)
}

fn nominal_info(
	n: crate::execution::value::Nominal,
	budget: &mut Budget,
) -> Result<runtime::TypeInfo> {
	use crate::execution::nominal;
	if let Some(rtti) = nominal::variant_rtti(n) {
		return Ok(runtime::TypeInfo::rtti(rtti));
	}
	let mut bytes = [0; 256];
	let len = nominal::name_copy(n, &mut bytes).ok_or_else(invalid)?;
	let name = core::str::from_utf8(&bytes[..len]).map_err(|_| invalid())?;
	let hash = nominal::hash_copy(n).ok_or_else(invalid)?;
	// Name, ItemBuf growth, RTTI and Arc allocation are bounded by this reserve.
	budget.charge(2048)?;
	let kind = match nominal::shape_copy(n).ok_or_else(invalid)? {
		nominal::Shape::Tuple(_) => runtime::RttiKind::Tuple,
		nominal::Shape::Empty | nominal::Shape::Named => runtime::RttiKind::Empty,
	};
	Ok(runtime::TypeInfo::rtti(crate::sync::Arc::try_new(
		runtime::Rtti {
			variant_index: 0,
			kind,
			hash: crate::Hash::new(hash),
			variant_hash: crate::Hash::EMPTY,
			item: crate::ItemBuf::with_item(name.trim_start_matches("::").split("::"))?,
			fields: runtime::new_field_map(),
		},
	)?))
}
fn type_info(
	name: crate::execution::error::TypeName,
	budget: &mut Budget,
) -> Result<runtime::TypeInfo> {
	use crate::execution::error::TypeName;
	use crate::runtime::{self as rt, TypeInfo};
	Ok(match name {
		TypeName::Chars => TypeInfo::named::<crate::modules::string::Chars>(),
		TypeName::Skip => TypeInfo::named::<crate::modules::iter::Skip>(),
		TypeName::Take => TypeInfo::named::<crate::modules::iter::Take>(),
		TypeName::Map => TypeInfo::named::<crate::modules::iter::Map>(),
		TypeName::Filter => TypeInfo::named::<crate::modules::iter::Filter>(),
		TypeName::FilterMap => TypeInfo::named::<crate::modules::iter::FilterMap>(),
		TypeName::FlatMap => TypeInfo::named::<crate::modules::iter::FlatMap>(),
		TypeName::Enumerate => TypeInfo::named::<crate::modules::iter::Enumerate>(),
		TypeName::Chain => TypeInfo::named::<crate::modules::iter::Chain>(),
		TypeName::Rev => TypeInfo::named::<crate::modules::iter::Rev>(),
		TypeName::Peekable => TypeInfo::named::<crate::modules::iter::Peekable>(),
		TypeName::Once => TypeInfo::named::<crate::modules::iter::Once>(),
		TypeName::Empty => TypeInfo::named::<crate::modules::iter::Empty>(),
		TypeName::Array => TypeInfo::any::<crate::packed_array::Array>(),
		TypeName::ArrayIter => TypeInfo::any::<crate::modules::num::array::iterator::ArrayIter>(),
		TypeName::Snapshot => TypeInfo::any::<crate::modules::mem::Snapshot>(),
		TypeName::HashMap => TypeInfo::any::<crate::modules::collections::hash_map::HashMap>(),
		TypeName::HashSet => TypeInfo::any::<crate::modules::collections::hash_set::HashSet>(),
		TypeName::VecDeque => TypeInfo::any::<crate::modules::collections::vec_deque::VecDeque>(),
		TypeName::HashMapIter => TypeInfo::any::<crate::modules::collections::hash_map::Iter>(),
		TypeName::HashMapKeys => TypeInfo::any::<crate::modules::collections::hash_map::Keys>(),
		TypeName::HashMapValues => TypeInfo::any::<crate::modules::collections::hash_map::Values>(),
		TypeName::HashSetIter => TypeInfo::any::<crate::modules::collections::hash_set::Iter>(),
		TypeName::Difference => {
			TypeInfo::any::<crate::modules::collections::hash_set::Difference>()
		}
		TypeName::Intersection => {
			TypeInfo::any::<crate::modules::collections::hash_set::Intersection>()
		}
		TypeName::Union => TypeInfo::any::<crate::modules::collections::hash_set::Union>(),
		TypeName::VecDequeIter => TypeInfo::any::<crate::modules::collections::vec_deque::Iter>(),
		TypeName::GeneratorIter => TypeInfo::any::<rt::generator::Iter>(),
		TypeName::Generator => TypeInfo::any::<rt::Generator>(),
		TypeName::GeneratorState => TypeInfo::any::<rt::GeneratorState>(),
		TypeName::ControlFlow => TypeInfo::any::<rt::ControlFlow>(),
		TypeName::Future => TypeInfo::any::<rt::Future>(),
		TypeName::Stream => TypeInfo::any::<rt::Stream>(),
		TypeName::Unit | TypeName::Tuple => TypeInfo::any::<rt::OwnedTuple>(),
		TypeName::Bool => TypeInfo::named::<bool>(),
		TypeName::Function => TypeInfo::any::<rt::Function>(),
		TypeName::Type => TypeInfo::named::<rt::Type>(),
		TypeName::Struct(nominal) => return nominal_info(nominal, budget),
		TypeName::Ordering => TypeInfo::named::<core::cmp::Ordering>(),
		TypeName::I64 => TypeInfo::named::<i64>(),
		TypeName::U64 => TypeInfo::named::<u64>(),
		TypeName::F64 => TypeInfo::named::<f64>(),
		TypeName::Char => TypeInfo::named::<char>(),
		TypeName::String => TypeInfo::any::<crate::alloc::String>(),
		TypeName::Bytes => TypeInfo::any::<rt::Bytes>(),
		TypeName::Vec => TypeInfo::any::<rt::Vec>(),
		TypeName::Object => TypeInfo::any::<rt::Object>(),
		TypeName::Option => TypeInfo::any::<Option<rt::Value>>(),
		TypeName::Result => TypeInfo::any::<core::result::Result<rt::Value, rt::Value>>(),
		TypeName::Range => TypeInfo::named::<rt::Range>(),
		TypeName::VecIter => TypeInfo::named::<rt::slice::Iter>(),
		TypeName::ObjectIter => TypeInfo::named::<rt::object::RuneIter>(),
		TypeName::ObjectKeys => TypeInfo::named::<rt::object::RuneIterKeys>(),
		TypeName::ObjectValues => TypeInfo::named::<rt::object::RuneValues>(),
		TypeName::OptionIter => TypeInfo::named::<crate::modules::option::Iter>(),
		TypeName::StringSplit => {
			TypeInfo::named::<crate::modules::string::Split<crate::alloc::String>>()
		}
		TypeName::CharSplit => TypeInfo::named::<crate::modules::string::Split<char>>(),
		TypeName::FunctionSplit => TypeInfo::named::<crate::modules::string::Split<rt::Function>>(),
		TypeName::RangeIter => TypeInfo::named::<rt::range::RangeIter<i64>>(),
		TypeName::UnsignedRangeIter => TypeInfo::named::<rt::range::RangeIter<u64>>(),
		TypeName::CharRangeIter => TypeInfo::named::<rt::range::RangeIter<char>>(),
		TypeName::RangeInclusiveIter => {
			TypeInfo::named::<rt::range_inclusive::RangeInclusiveIter<i64>>()
		}
		TypeName::UnsignedRangeInclusiveIter => {
			TypeInfo::named::<rt::range_inclusive::RangeInclusiveIter<u64>>()
		}
		TypeName::CharRangeInclusiveIter => {
			TypeInfo::named::<rt::range_inclusive::RangeInclusiveIter<char>>()
		}
		TypeName::RangeFromIter => TypeInfo::named::<rt::range_from::RangeFromIter<i64>>(),
		TypeName::UnsignedRangeFromIter => TypeInfo::named::<rt::range_from::RangeFromIter<u64>>(),
		TypeName::CharRangeFromIter => TypeInfo::named::<rt::range_from::RangeFromIter<char>>(),

		TypeName::RangeTo => TypeInfo::named::<rt::RangeTo>(),
		TypeName::RangeToInclusive => TypeInfo::named::<rt::RangeToInclusive>(),
		TypeName::RangeInclusive => TypeInfo::named::<rt::RangeInclusive>(),
		TypeName::RangeFull => TypeInfo::named::<rt::RangeFull>(),
		TypeName::RangeFrom => TypeInfo::named::<rt::RangeFrom>(),
	})
}

fn node(
	store: &Store,
	value: Value,
	depth: usize,
	cycle: bool,
	b: &mut Budget,
	delivered: &mut Option<bool>,
) -> Result<(TreeNode, usize)> {
	let mut len = 0;
	let kind = if depth > runtime::MAX_VALUE_DEPTH {
		TreeKind::DepthCut
	} else {
		match value {
			Value::Unit => TreeKind::Scalar(runtime::Value::unit()),
			Value::Bool(v) => TreeKind::Scalar(v.into()),
			Value::I64(v) => TreeKind::Scalar(v.into()),
			Value::U64(v) => TreeKind::Scalar(v.into()),
			Value::F64(v) => TreeKind::Scalar(v.into()),
			Value::Char(v) => TreeKind::Scalar(v.into()),
			Value::Ordering(v) => TreeKind::Scalar(v.into()),
			// A tombstone retains its type but cannot be read. Exclusive
			// leases still reach payload() and report their access conflict.
			Value::Heap(_) if delivered.is_some() && !store.host_tag(value)?.1 => {
				TreeKind::Unsupported(description(store, value, b)?)
			}
			Value::Heap(h) => match store.payload(h)? {
				Payload::Bytes(data) if delivered.is_some() => {
					b.charge(data.len())?;
					let copy = runtime::Bytes::from_slice(data.as_slice())?;
					*delivered = Some(true);
					TreeKind::Bytes(copy)
				}
				Payload::String(s) => TreeKind::String(b.text(s)?),
				Payload::List {
					tag: Type::Vec,
					values,
				} => {
					len = values.len();
					TreeKind::Vec
				}
				Payload::List {
					tag: Type::Tuple,
					values,
				} => {
					len = values.len();
					TreeKind::Tuple
				}
				Payload::Object { fields, .. } => {
					len = fields.len();
					TreeKind::Object
				}
				Payload::Variant {
					tag: Type::Option,
					success,
					payload,
				} => {
					len = usize::from(payload.is_some());
					TreeKind::Option(*success)
				}
				_ => TreeKind::Unsupported(description(store, value, b)?),
			},
			_ => TreeKind::Unsupported(description(store, value, b)?),
		}
	};
	// Option needs one more entry to let the shared walk report at depth+1.
	let frontier =
		depth >= runtime::MAX_VALUE_DEPTH && len > 0 && !matches!(kind, TreeKind::Option(_));
	let traverse = if cycle || frontier { 0 } else { len };
	Ok((
		TreeNode {
			type_info: type_info(store.diagnostic_type(value).ok_or_else(invalid)?, b)?,
			kind,
			edges: std::vec::Vec::new(),
			cycle,
			frontier,
		},
		traverse,
	))
}
impl Store {
	/// Concrete stock identity for a rejected host argument, without copying its payload.
	pub(crate) fn host_diagnostic_type(&self, value: Value) -> Result<runtime::TypeInfo> {
		let Some(name) = self.diagnostic_type(value) else {
			// An adapter value retains its native identity in the host wrapper.
			return Ok(self.host_snapshot(value)?.type_info());
		};
		type_info(
			name,
			&mut Budget {
				used: 0,
				limit: self.limits.bytes,
			},
		)
	}

	pub(crate) fn owned_host_input(&self, value: Value) -> Result<runtime::Value> {
		self.host_packet(value, &mut None)
	}
	pub(crate) fn host_packet(
		&self,
		value: Value,
		delivered: &mut Option<bool>,
	) -> Result<runtime::Value> {
		let mut budget = Budget {
			used: size_of::<Capsule>(),
			limit: self.limits.bytes,
		};
		budget.charge(0)?;
		let mut nodes = std::vec::Vec::new();
		let mut frames: std::vec::Vec<Frame> = std::vec::Vec::new();
		budget.room(&mut nodes, 1)?;
		let (root, len) = node(self, value, 1, false, &mut budget, delivered)?;
		nodes.push(root);
		budget.room(&mut frames, 1)?;
		frames.push(Frame {
			value,
			node: 0,
			next: 0,
			len,
			depth: 1,
		});
		// Bound validation path/identity capacities (power-of-two growth), descriptor
		// copies and serializer traversal. No additional tree materialization.
		budget.charge((runtime::MAX_VALUE_DEPTH + 1).next_power_of_two() * 64)?;
		while let Some(frame) = frames.last_mut() {
			if frame.next == frame.len {
				frames.pop();
				continue;
			}
			let (parent, index, depth, value) =
				(frame.node, frame.next, frame.depth + 1, frame.value);
			frame.next += 1;
			let (key, value) = child(self, value, index)?;
			// Reserve validation's path-key copy as well as the packet key.
			if let Some(key) = key {
				budget.charge(key.len())?;
			}
			let key = key.map(|s| budget.text(s)).transpose()?;
			let cycle = matches!(value, Value::Heap(_))
				&& track(value, self)?
				&& frames.iter().any(|f| f.value == value);
			budget.room(&mut nodes, 1)?;
			let (next, len) = node(self, value, depth, cycle, &mut budget, delivered)?;
			let at = nodes.len();
			nodes.push(next);
			budget.room(&mut nodes[parent].edges, 1)?;
			nodes[parent].edges.push((key, at));
			if len > 0 {
				budget.room(&mut frames, 1)?;
				frames.push(Frame {
					value,
					node: at,
					next: 0,
					len,
					depth,
				});
			}
		}
		// The remaining allocations are the owned capsule/value box, not a second tree.
		budget.charge(size_of::<Capsule>() + 256)?;
		let remaining_bytes = self.host_remaining_bytes()?.saturating_sub(budget.used);
		Ok(runtime::Value::new(Capsule {
			nodes,
			remaining_bytes,
		})?)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::host::OwnedTreeInput;
	use crate::runtime::FromValue;

	#[test]
	fn packet_survives_store_release_and_expands_aliases() {
		let mut store = Store::new(super::super::Limits::default()).unwrap();
		let text = store.root_string("owned").unwrap();
		let inner = store.root_list(Type::Vec, &[&text]).unwrap();
		let outer = store.root_list(Type::Vec, &[&inner, &inner]).unwrap();
		let packet =
			OwnedTreeInput::from_value(store.owned_host_input(outer.value).unwrap()).unwrap();
		store.root_release(outer).unwrap();
		store.root_release(inner).unwrap();
		store.root_release(text).unwrap();
		assert_eq!(store.live_entries(), 0);
		drop(store);
		let root = packet.node(0).unwrap();
		let a = root.child(0).unwrap().1;
		let b = root.child(1).unwrap().1;
		assert_ne!(a, b);
		for at in [a, b] {
			let child = packet.node(at).unwrap().child(0).unwrap().1;
			let TreeKind::String(text) = packet.node(child).unwrap().kind() else {
				panic!("owned text")
			};
			assert_eq!(text.as_str(), "owned");
		}
	}

	#[test]
	fn expanded_aliases_exceed_the_input_store_bytes() {
		let mut store = Store::new(super::super::Limits {
			entries: 100,
			bytes: 20_000,
		})
		.unwrap();
		let mut root = store.root_string("leaf").unwrap();
		for _ in 0..9 {
			let next = store.root_list(Type::Vec, &[&root, &root]).unwrap();
			store.root_release(root).unwrap();
			root = next;
		}
		assert!(store.payload_bytes() < 20_000);
		let failure = store.owned_host_input(root.value).unwrap_err();
		assert_eq!(failure.kind, ErrorKind::StoreCapacity);
		assert_eq!(failure.operation, "owned host input bytes");
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
	}

	#[test]
	fn reservation_failure_and_peak_accounting() {
		let mut store = Store::new(super::super::Limits::default()).unwrap();
		let empty = store.root_list(Type::Vec, &[]).unwrap();
		assert_eq!(
			child(&store, empty.value, 0).unwrap_err().kind,
			ErrorKind::InvalidCode
		);
		let mut budget = Budget {
			used: 0,
			limit: usize::MAX,
		};
		let (cut, children) = node(
			&store,
			Value::Unit,
			runtime::MAX_VALUE_DEPTH + 1,
			false,
			&mut budget,
			&mut None,
		)
		.unwrap();
		assert!(matches!(cut.kind(), TreeKind::DepthCut));
		assert_eq!(children, 0);
		assert_ne!(description_limit().kind, ErrorKind::StoreCapacity);
		store.root_release(empty).unwrap();
		let mut budget = Budget { used: 0, limit: 16 };
		let mut values = std::vec::Vec::<u64>::new();
		budget.room(&mut values, 1).unwrap();
		values.push(1);
		let capacity = values.capacity();
		let failure = budget.room(&mut values, capacity + 1).unwrap_err();
		assert_eq!(failure.kind, ErrorKind::StoreCapacity);
		assert_eq!(values, [1]);
		assert_eq!(values.capacity(), capacity);
		// A deterministic capacity-overflow failure exercises fallible reservation
		// without relying on the allocator or asking the OS for a huge mapping.
		let mut budget = Budget {
			used: 0,
			limit: usize::MAX,
		};
		let mut bytes = std::vec::Vec::<u8>::new();
		let failure = budget.room(&mut bytes, usize::MAX).unwrap_err();
		assert_eq!(failure.kind, ErrorKind::Allocation);
		assert_eq!(bytes.capacity(), 0);
	}
}

#[cfg(test)]
#[test]
fn binary_arguments_keep_iterator_names_and_packet_charges() {
	use crate::execution::heap::Limits;
	use crate::function::text::Method;
	use crate::host::OwnedTreeInput;
	use crate::runtime::FromValue;
	let mut s = Store::new(Limits::default()).unwrap();
	fn verify(s: &mut Store, v: Value, name: &str) {
		for moved in [false, true] {
			if moved {
				s.invalidate(v).unwrap();
			}
			let packet =
				OwnedTreeInput::from_value(s.host_packet(v, &mut Some(false)).unwrap()).unwrap();
			let TreeKind::Unsupported(text) = packet.node(0).unwrap().kind() else {
				panic!("missing diagnostic")
			};
			assert_eq!(text.as_str(), format!("{name} (an external reference)"));
		}
		s.release(v).unwrap();
	}
	for (start, end, name) in [
		(Value::I64(1), Value::I64(2), "i64"),
		(Value::U64(1), Value::U64(2), "u64"),
		(Value::Char('a'), Value::Char('b'), "char"),
	] {
		for (tag, kind) in [
			(Type::Range, "RangeIter"),
			(Type::RangeInclusive, "RangeInclusiveIter"),
			(Type::RangeFrom, "RangeFromIter"),
		] {
			let range = match tag {
				Type::Range => s.range_values(start, end),
				Type::RangeFrom => s.other_range(tag, &[start]),
				_ => s.other_range(tag, &[start, end]),
			}
			.unwrap();
			let it = s.iterator(range).unwrap();
			verify(&mut s, it, &format!("::std::ops::{kind}<::std::{name}>"));
			s.release(range).unwrap();
		}
	}
	let vector = s.list(Type::Vec, &[]).unwrap();
	let object = s.record(Type::Object, &[]).unwrap();
	let option = s.variant(Type::Option, false, None).unwrap();
	for (v, name) in [
		(vector, "::std::slice::Iter"),
		(object, "::std::object::Iter"),
		(option, "::std::option::Iter"),
	] {
		let it = s.iterator(v).unwrap();
		verify(&mut s, it, name);
		s.release(v).unwrap();
	}
	let text = s.string("a,b").unwrap();
	let separator = s.string(",").unwrap();
	let chars = s.pipeline_chars(text).unwrap();
	verify(&mut s, chars, "::std::string::Chars");
	for (sep, name) in [
		(separator, "::std::string::Split<::std::string::String>"),
		(Value::Char(','), "::std::string::Split<::std::char>"),
	] {
		let split = s.text_method(Method::Split, &[text, sep]).unwrap();
		for (take, kind) in [(true, "::std::iter::Take"), (false, "::std::iter::Skip")] {
			let it = s.pipeline_adapter(split, Value::I64(1), take).unwrap();
			verify(&mut s, it, kind);
		}
		verify(&mut s, split, name);
	}
	s.release(text).unwrap();
	s.release(separator).unwrap();
	let data = s.materialize_literal_bytes(&[1], 3).unwrap();
	let list = s.list(Type::Vec, &[data, data]).unwrap();
	let mut evidence = Some(false);
	let packet = OwnedTreeInput::from_value(s.host_packet(list, &mut evidence).unwrap()).unwrap();
	assert_eq!(evidence, Some(true));
	for i in [1, 2] {
		assert!(
			matches!(packet.node(i).unwrap().kind(),TreeKind::Bytes(b) if b.as_slice()==[1,0,0])
		);
	}
	let exact = s.host_remaining_bytes().unwrap() - packet.remaining_bytes().unwrap();
	for n in [exact - 1, exact] {
		let mut other = Store::new(Limits {
			bytes: n,
			..Limits::default()
		})
		.unwrap();
		let leaf = other.materialize_literal_bytes(&[1], 3).unwrap();
		let pair = other.list(Type::Vec, &[leaf, leaf]).unwrap();
		assert_eq!(
			other.host_packet(pair, &mut Some(false)).is_ok(),
			n == exact
		);
		other.release(pair).unwrap();
		other.release(leaf).unwrap();
		assert_eq!(other.payload_bytes(), 0);
	}
	let mut b = Budget { used: 0, limit: 2 };
	let mut seen = Some(false);
	assert_eq!(
		node(&s, data, 1, false, &mut b, &mut seen)
			.err()
			.unwrap()
			.kind,
		ErrorKind::StoreCapacity
	);
	assert_eq!(seen, Some(false));
	b.limit = 3;
	assert!(node(&s, data, 1, false, &mut b, &mut seen).is_ok());
	assert_eq!(seen, Some(true));
	s.release(list).unwrap();
	s.release(data).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}
