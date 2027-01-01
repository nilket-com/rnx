//! A map or set owns one table of handles, a deque one ring. Vacant places
//! contain Unit so the store can visit and release every edge in one pass.
#[cfg(test)]
use super::super::arithmetic::Binary;
use super::super::error::{Detail, HostCause, MovedAccess, TypeName};
use super::boxed_iterator::Kind;
use super::*;
use crate::alloc::hash_map::RandomState;
use crate::function::collections::Operation;
use core::hash::{Hash, Hasher};

pub(super) mod cursor;

fn invalid() -> Error {
	err(ErrorKind::InvalidCode)
}
fn limit() -> Error {
	err(ErrorKind::StoreCapacity)
}
fn capacity_overflow() -> Error {
	err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow)
}
fn handle(v: Value) -> Result<Handle> {
	if let Value::Heap(h) = v {
		Ok(h)
	} else {
		Err(invalid())
	}
}
fn bounds(index: usize, length: usize) -> Error {
	err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange { index, length })
}

pub(super) struct Data {
	pub(super) tag: Type,
	pub(super) values: Vec<Value>,
	hashes: Vec<Option<u64>>,
	seed: Option<RandomState>,
	pub(super) len: usize,
	head: usize,
}

impl core::fmt::Debug for Data {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		f.debug_struct("Collection")
			.field("tag", &self.tag)
			.field("len", &self.len)
			.field("values", &self.values)
			.finish_non_exhaustive()
	}
}

impl Data {
	fn buckets(tag: Type, n: usize) -> Result<usize> {
		if tag == Type::VecDeque || n == 0 {
			return Ok(n);
		}
		if n <= 3 {
			return Ok(4);
		}
		if n <= 7 {
			return Ok(8);
		}
		n.checked_mul(8)
			.and_then(|x| (x / 7).checked_next_power_of_two())
			.ok_or_else(capacity_overflow)
	}
	fn capacity(&self) -> usize {
		if self.tag == Type::VecDeque {
			return self.values.len();
		}
		let size = self.hashes.len();
		size.saturating_sub((size / 8).max(1))
	}
	fn width(&self) -> usize {
		if self.tag == Type::HashMap {
			2
		} else {
			1
		}
	}
	pub(super) fn allocate(tag: Type, n: usize, room: usize) -> Result<Self> {
		let size = Self::buckets(tag, n)?;
		// Check the library layout before the store budget. An open range
		// promises usize::MAX elements. Tables have power-of-two buckets
		// and one control byte per bucket.
		let width = match tag {
			Type::VecDeque => size_of::<crate::runtime::Value>(),
			Type::HashSet => size_of::<crate::runtime::Value>() + 1,
			Type::HashMap => size_of::<(crate::runtime::Value, crate::runtime::Value)>() + 1,
			_ => return Err(invalid()),
		};
		if size > isize::MAX as usize / width {
			return Err(capacity_overflow());
		}
		let slots = size
			.checked_mul(if tag == Type::HashMap { 2 } else { 1 })
			.ok_or_else(limit)?;
		let count = if tag == Type::VecDeque { 0 } else { size };
		let bytes = slots
			.checked_mul(size_of::<Value>())
			.and_then(|b| b.checked_add(count.checked_mul(size_of::<Option<u64>>())?))
			.and_then(|b| b.checked_add(size_of::<Self>()))
			.ok_or_else(limit)?;
		if bytes > room {
			return Err(limit());
		}
		let mut values = Vec::try_with_capacity(slots)?;
		values.try_resize_with(slots, || Value::Unit)?;
		let mut hashes = Vec::try_with_capacity(count)?;
		hashes.try_resize(count, None)?;
		Ok(Self {
			tag,
			values,
			hashes,
			seed: (tag != Type::VecDeque).then(RandomState::new),
			len: 0,
			head: 0,
		})
	}
	pub(super) fn bytes(&self) -> usize {
		size_of::<Self>()
			+ self.values.capacity() * size_of::<Value>()
			+ self.hashes.capacity() * size_of::<Option<u64>>()
	}
	pub(super) fn copy(&self) -> Result<Box<Self>> {
		let mut data = Self::allocate(self.tag, self.capacity(), self.bytes())?;
		data.values.copy_from_slice(&self.values);
		data.hashes.copy_from_slice(&self.hashes);
		data.seed = self.seed.clone();
		data.head = self.head;
		data.len = self.len;
		Ok(Box::try_new(data).map_err(crate::alloc::Error::from)?)
	}
	fn physical(&self, i: usize) -> usize {
		(self.head + i) % self.values.len()
	}
	pub(super) fn element(&self, i: usize) -> Option<Value> {
		(i < self.len).then(|| self.values[self.physical(i)])
	}
	/// The next live bucket at or after the cursor.
	pub(super) fn bucket(&self, i: usize) -> Option<usize> {
		self.hashes
			.get(i..)?
			.iter()
			.position(Option::is_some)
			.map(|p| p + i)
	}
	pub(super) fn pair(&self, i: usize) -> (Value, Value) {
		if self.tag == Type::HashMap {
			(self.values[2 * i], self.values[2 * i + 1])
		} else {
			(self.values[i], Value::Unit)
		}
	}
	fn vacant(&self, hash: u64) -> usize {
		let mask = self.hashes.len() - 1;
		let mut p = hash as usize & mask;
		while self.hashes[p].is_some() {
			p = (p + 1) & mask;
		}
		p
	}
	fn install(&mut self, hash: u64, key: Value, value: Value) {
		let i = self.vacant(hash);
		self.hashes[i] = Some(hash);
		let at = i * self.width();
		self.values[at] = key;
		if self.tag == Type::HashMap {
			self.values[at + 1] = value;
		}
		self.len += 1;
	}
	/// Close a hole in a run of occupied buckets. An entry moves only when
	/// its probe would otherwise stop at the hole before reaching it.
	fn erase(&mut self, mut hole: usize) {
		let width = self.width();
		let mask = self.hashes.len() - 1;
		let mut p = (hole + 1) & mask;
		while let Some(hash) = self.hashes[p] {
			let home = hash as usize & mask;
			if (hole.wrapping_sub(home) & mask) < (p.wrapping_sub(home) & mask) {
				self.hashes[hole] = Some(hash);
				for j in 0..width {
					self.values[hole * width + j] = self.values[p * width + j];
				}
				hole = p;
			}
			p = (p + 1) & mask;
		}
		self.hashes[hole] = None;
		self.values[hole * width..(hole + 1) * width].fill(Value::Unit);
		self.len -= 1;
	}
	fn insert_at(&mut self, i: usize, v: Value) {
		let size = self.values.len();
		if i < self.len - i {
			self.head = (self.head + size - 1) % size;
			for j in 0..i {
				let p = self.physical(j);
				self.values[p] = self.values[(p + 1) % size];
			}
		} else {
			for j in (i..self.len).rev() {
				let p = self.physical(j);
				self.values[(p + 1) % size] = self.values[p];
			}
		}
		let p = self.physical(i);
		self.values[p] = v;
		self.len += 1;
	}
	fn remove_at(&mut self, i: usize) -> Value {
		let size = self.values.len();
		let p = self.physical(i);
		let value = self.values[p];
		self.len -= 1;
		if i < self.len - i {
			for j in (0..i).rev() {
				let p = self.physical(j);
				self.values[(p + 1) % size] = self.values[p];
			}
			self.values[self.head] = Value::Unit;
			self.head = (self.head + 1) % size;
		} else {
			for j in i..self.len {
				let p = self.physical(j);
				self.values[p] = self.values[(p + 1) % size];
			}
			let p = self.physical(self.len);
			self.values[p] = Value::Unit;
		}
		value
	}
}

impl Store {
	pub(super) fn collection(&self, h: Handle) -> Result<&Data> {
		self.unlocked(h)?;
		let Payload::Collection(d) = self.payload(h)? else {
			return Err(invalid());
		};
		Ok(d)
	}
	fn collection_mut(&mut self, h: Handle) -> Result<&mut Data> {
		let Payload::Collection(d) = self.mutable(h)? else {
			return Err(invalid());
		};
		Ok(d)
	}
	fn make_collection(&mut self, tag: Type, cap: usize) -> Result<Value> {
		let d = Data::allocate(tag, cap, self.limits.bytes.saturating_sub(self.bytes))?;
		self.admit(Payload::Collection(
			Box::try_new(d).map_err(crate::alloc::Error::from)?,
		))
	}
	fn grow_collection(&mut self, h: Handle, needed: usize) -> Result<()> {
		let d = self.collection(h)?;
		if needed <= d.capacity() {
			return Ok(());
		}
		let n = if d.tag == Type::VecDeque {
			growth::Growth::to(d.capacity(), needed)
				.map_err(|_| capacity_overflow())?
				.capacity
		} else {
			needed
		};
		let mut next = Data::allocate(
			d.tag,
			n,
			self.limits
				.bytes
				.saturating_sub(self.bytes)
				.saturating_add(d.bytes()),
		)?;
		if d.tag == Type::VecDeque {
			for i in 0..d.len {
				next.values[i] = d.values[d.physical(i)];
			}
			next.len = d.len;
		} else {
			next.seed = d.seed.clone();
			for (i, &hash) in d.hashes.iter().enumerate() {
				if let Some(hash) = hash {
					let (key, value) = d.pair(i);
					next.install(hash, key, value);
				}
			}
		}
		let charge = next.bytes();
		let total = self.replacement_bytes(h, charge)?;
		*self.collection_mut(h)? = next;
		self.entry_mut(h)?.set_charged_bytes(charge);
		self.bytes = total;
		Ok(())
	}
	/// Script records use structural keys, even when they have methods
	/// named hash and eq. No script code runs while the store is borrowed.
	fn key_hash(&self, d: &Data, key: Value, parent_depth: usize) -> Result<u64> {
		self.structural_hash(d.seed.as_ref().ok_or_else(invalid)?, key, parent_depth)
	}

	pub(super) fn protocol_hash(&self, key: Value) -> Result<u64> {
		self.structural_hash(crate::modules::ops::value_hash_seed(), key, 0)
	}

	/// Keys of two types with the same bytes must have equal hashes, so that
	/// a lookup compares them and reports the unlike types.
	fn structural_hash(&self, seed: &RandomState, key: Value, parent_depth: usize) -> Result<u64> {
		let mut state = crate::runtime::Hasher::new_with(seed);
		let mut stack = Vec::new();
		let mut current = Some(key);
		loop {
			if let Some(v) = current.take() {
				if parent_depth + stack.len() >= crate::runtime::MAX_VALUE_DEPTH {
					return Err(err(ErrorKind::ValueDepth).with_detail(Detail::ValueDepth));
				}
				let missing = || {
					err(ErrorKind::Type).with_detail(Detail::Unhashable {
						found: self.diagnostic_type(v).unwrap_or(TypeName::Unit),
					})
				};
				match v {
					Value::I64(x) => x.hash(&mut state),
					Value::U64(x) => x.hash(&mut state),
					Value::F64(x) => {
						if x.is_nan() {
							return Err(err(ErrorKind::Type).with_detail(Detail::HashNan));
						}
						(if x == 0.0 { 0 } else { x.to_bits() }).hash(&mut state);
					}
					Value::Heap(h) => {
						if !matches!(
							self.entry(h)?.tag()?,
							Type::String
								| Type::Bytes
								| Type::Vec
								| Type::Tuple
								| Type::Host(_)
								| Type::Struct(_)
								| Type::Option
								| Type::Result
						) {
							return Err(missing());
						}
						let payload = self.payload(h)?;
						match payload {
							Payload::Host { value, .. } => {
								let handler = self
									.file_protocol(value, &crate::runtime::Protocol::HASH)
									.ok_or_else(missing)?;
								let native = value.value()?.clone();
								self.shared_protocol(|| handler.call::<()>((native, &mut state)))?;
							}
							Payload::String(s) => state.write_str(s.as_str()),
							Payload::Bytes(b) => state.write(b.as_slice()),
							Payload::Variant {
								tag: Type::Option | Type::Result,
								success,
								..
							} => {
								state.write_u64(u64::from(!*success));
								stack.try_push(payload.children())?;
							}
							Payload::List {
								tag: Type::Tuple | Type::Vec,
								..
							} => stack.try_push(payload.children())?,
							Payload::List {
								tag: Type::Struct(n),
								..
							}
							| Payload::Record {
								tag: Type::Struct(n),
								..
							} => {
								use crate::execution::nominal::{hash_copy, variant_info};
								state.write_u64(hash_copy(*n).ok_or_else(invalid)?);
								state.write_u64(variant_info(*n).ok_or_else(invalid)?.0);
								stack.try_push(payload.children())?;
							}
							_ => return Err(missing()),
						}
					}
					_ => return Err(missing()),
				}
			}
			while let Some(top) = stack.last_mut() {
				if let Some(child) = top.next() {
					current = Some(child);
					break;
				}
				stack.pop();
			}
			if current.is_none() {
				break;
			}
		}
		Ok(state.finish())
	}

	fn find_hash(
		&self,
		d: &Data,
		key: Value,
		hash: u64,
		parent_depth: usize,
	) -> Result<Option<usize>> {
		if d.len == 0 {
			return Ok(None);
		}
		let mask = d.hashes.len() - 1;
		let mut i = hash as usize & mask;
		while let Some(other) = d.hashes[i] {
			if hash == other && self.protocol_eq_at(key, d.pair(i).0, parent_depth)? {
				return Ok(Some(i));
			}
			i = (i + 1) & mask;
		}
		Ok(None)
	}
	pub(super) fn lookup(&self, d: &Data, key: Value) -> Result<Option<usize>> {
		self.lookup_at(d, key, 0)
	}

	/// Hashing and comparing a key share the enclosing value walk's depth limit.
	pub(super) fn lookup_at(
		&self,
		d: &Data,
		key: Value,
		parent_depth: usize,
	) -> Result<Option<usize>> {
		if d.len == 0 {
			return Ok(None);
		}
		self.find_hash(d, key, self.key_hash(d, key, parent_depth)?, parent_depth)
	}
	fn put_key(&mut self, h: Handle, key: Value, value: Value, answer: bool) -> Result<Value> {
		let d = self.collection(h)?;
		let map = d.tag == Type::HashMap;
		let hash = self.key_hash(d, key, 0)?;
		let found = self.find_hash(d, key, hash, 0)?;
		let len = d.len;
		if let Some(i) = found {
			if !map {
				return Ok(Value::Bool(false));
			}
			let prior = d.pair(i).1;

			let out = if answer {
				self.variant(Type::Option, true, Some(prior))?
			} else {
				Value::Unit
			};
			let edges = match self.replacement_edges(prior, value) {
				Ok(n) => n,
				Err(e) => {
					self.release(out)?;
					return Err(e);
				}
			};
			if let Err(e) = self.retain(value) {
				self.release(out)?;
				return Err(e);
			}
			self.collection_mut(h)?.values[i * 2 + 1] = value;
			self.edges = edges;
			self.release(prior)?;
			return Ok(out);
		}
		let edge = Self::heap_edge(key) + Self::heap_edge(value);
		self.reserve_work(edge, 0)?;
		let out = if !map {
			Value::Bool(true)
		} else if answer {
			self.variant(Type::Option, false, None)?
		} else {
			Value::Unit
		};
		if let Err(e) = self.grow_collection(h, len + 1) {
			self.release(out)?;
			return Err(e);
		}
		if let Err(e) = self.retain(key) {
			self.release(out)?;
			return Err(e);
		}
		if let Err(e) = self.retain(value) {
			self.release(key)?;
			self.release(out)?;
			return Err(e);
		}
		self.collection_mut(h)?.install(hash, key, value);
		self.edges += edge;
		Ok(out)
	}
	fn remove_key(&mut self, h: Handle, key: Value) -> Result<Value> {
		let d = self.collection(h)?;
		let map = d.tag == Type::HashMap;
		let found = self.find_hash(d, key, self.key_hash(d, key, 0)?, 0)?;
		let Some(i) = found else {
			return if map {
				self.variant(Type::Option, false, None)
			} else {
				Ok(Value::Bool(false))
			};
		};
		let (k, v) = d.pair(i);
		let out = if map {
			self.variant(Type::Option, true, Some(v))?
		} else {
			Value::Bool(true)
		};
		self.collection_mut(h)?.erase(i);
		self.edges -= Self::heap_edge(k) + Self::heap_edge(v);
		self.release(k)?;
		self.release(v)?;
		Ok(out)
	}
	fn clear_table(&mut self, h: Handle) -> Result<Value> {
		let d = self.collection_mut(h)?;
		d.hashes.fill(None);
		d.len = 0;
		for i in 0..d.values.len() {
			let v = core::mem::replace(&mut self.collection_mut(h)?.values[i], Value::Unit);
			self.edges -= Self::heap_edge(v);
			self.release(v)?;
		}
		Ok(Value::Unit)
	}
	fn deque_insert(&mut self, h: Handle, i: usize, v: Value) -> Result<Value> {
		let len = self.collection(h)?.len;
		if i > len {
			return Err(bounds(i, len));
		}
		let edges = self.replacement_edges(Value::Unit, v)?;
		self.grow_collection(h, len + 1)?;
		self.retain(v)?;
		self.collection_mut(h)?.insert_at(i, v);
		self.edges = edges;
		Ok(Value::Unit)
	}
	fn deque_remove(&mut self, h: Handle, i: usize) -> Result<Value> {
		let v = self.collection(h)?.element(i);
		let out = self.variant(Type::Option, v.is_some(), v)?;
		if let Some(v) = v {
			self.collection_mut(h)?.remove_at(i);
			self.edges -= Self::heap_edge(v);
			self.release(v)?;
		}
		Ok(out)
	}
	pub(super) fn collection_index(
		&mut self,
		value: Value,
		key: Value,
		set: Option<Value>,
	) -> Result<Value> {
		if set.is_none()
			&& matches!(
				key,
				Value::Unit
					| Value::Bool(_)
					| Value::Char(_)
					| Value::I64(_)
					| Value::U64(_)
					| Value::F64(_)
					| Value::Type(_)
					| Value::Ordering(_)
			) {
			self.get_index(key)?;
		}
		let h = handle(value)?;
		self.argument(
			value,
			0,
			if set.is_some() {
				MovedAccess::Write
			} else {
				MovedAccess::Read
			},
		)?;
		let d = self.collection(h)?;
		let result = if d.tag == Type::HashMap {
			if let Some(v) = set {
				return self.put_key(h, key, v, false);
			}
			let i = self.lookup(d, key)?.ok_or_else(|| {
				err(ErrorKind::IndexOutOfBounds).with_detail(Detail::MissingIndex {
					target: TypeName::HashMap,
				})
			})?;
			d.pair(i).1
		} else {
			let i = self.usize_argument(key, 1)?;
			let prior = d.element(i).ok_or_else(|| bounds(i, d.len))?;
			if let Some(v) = set {
				let at = d.physical(i);
				let edges = self.replacement_edges(prior, v)?;
				self.retain(v)?;
				self.collection_mut(h)?.values[at] = v;
				self.edges = edges;
				self.release(prior)?;
				return Ok(Value::Unit);
			}
			prior
		};
		self.retain(result)?;
		Ok(result)
	}
}

impl Store {
	fn collection_argument(
		&mut self,
		value: Value,
		ty: Type,
		arg: u8,
		access: MovedAccess,
	) -> Result<Handle> {
		if self.tag(value).ok() != Some(ty) {
			let found = self.diagnostic_type(value).ok_or_else(invalid)?;
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
					cause: HostCause::ExpectedType,
					arg,
					expected: TypeName::from_type(ty),
					found,
				}),
			);
		}
		self.argument(value, arg, access)?;
		handle(value)
	}
	fn deque_from_vector(&mut self, v: Value) -> Result<Value> {
		let h = self.collection_argument(v, Type::Vec, 0, MovedAccess::Take)?;
		let Payload::List { values, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		let mut d = Data::allocate(
			Type::VecDeque,
			values.capacity(),
			self.limits.bytes.saturating_sub(self.bytes),
		)?;
		d.values[..values.len()].copy_from_slice(values);
		d.len = values.len();
		let out = self.admit(Payload::Collection(
			Box::try_new(d).map_err(crate::alloc::Error::from)?,
		))?;
		if let Err(e) = self.invalidate(v) {
			self.release(out)?;
			return Err(e);
		}
		Ok(out)
	}
	#[cold]
	#[inline(never)]
	pub(crate) fn collection_call(&mut self, op: Operation, args: [Value; 3]) -> Result<Value> {
		use Operation::*;
		let [a, b, c] = args;
		match op {
			Map | Set | Deque | MapCapacity | SetCapacity | DequeCapacity | MapHint | SetHint
			| DequeHint | SetFrom | DequeFrom => {
				let tag = match op {
					Map | MapCapacity | MapHint => Type::HashMap,
					Set | SetCapacity | SetHint | SetFrom => Type::HashSet,
					_ => Type::VecDeque,
				};
				let n = match op {
					Map | Set | Deque => 0,
					MapCapacity | SetCapacity | DequeCapacity => self.usize_argument(a, 0)?,
					SetFrom | DequeFrom => self.held_promise(a)? as usize,
					_ => crate::runtime::hint_capacity(self.held_promise(a)? as usize),
				};
				return self.make_collection(tag, n);
			}
			FromVector => return self.deque_from_vector(a),
			_ => (),
		}
		let tag = self.tag(a)?;
		let write = match op {
			Capacity => tag == Type::VecDeque,
			Len | IsEmpty | Get | Contains | Iter | Keys | Values | Difference | Intersection
			| Union | Back => false,
			_ => true,
		};
		self.argument(
			a,
			0,
			if write {
				MovedAccess::Write
			} else {
				MovedAccess::Read
			},
		)?;
		let h = handle(a)?;
		let d = self.collection(h)?;
		let len = d.len;
		match op {
			Len => Ok(Value::U64(len as u64)),
			IsEmpty => Ok(Value::Bool(len == 0)),
			Capacity => Ok(Value::U64(d.capacity() as u64)),
			Clear => self.clear_table(h),
			MapInsert => self.put_key(h, b, c, true),
			SetInsert => self.put_key(h, b, Value::Unit, true),
			Get | Contains => {
				let found = self.lookup(d, b)?;
				if op == Contains {
					return Ok(Value::Bool(found.is_some()));
				}
				let v = found.map(|i| d.pair(i).1);
				self.variant(Type::Option, v.is_some(), v)
			}
			Remove if tag != Type::VecDeque => self.remove_key(h, b),
			Iter | Keys | Values => self.collection_iter(a, op),
			Difference | Intersection | Union => self.set_iterator(a, b, op),
			DequeInsert => self.deque_insert(h, self.usize_argument(b, 1)?, c),
			PushFront | PushBack => self.deque_insert(h, if op == PushBack { len } else { 0 }, b),
			PopFront => self.deque_remove(h, 0),
			PopBack => self.deque_remove(h, len.saturating_sub(1)),
			Remove => self.deque_remove(h, self.usize_argument(b, 1)?),
			Front | Back => {
				let v = d.element(if op == Front {
					0
				} else {
					len.saturating_sub(1)
				});
				self.variant(Type::Option, v.is_some(), v)
			}
			Reserve => {
				self.grow_collection(
					h,
					len.checked_add(self.usize_argument(b, 1)?)
						.ok_or_else(capacity_overflow)?,
				)?;
				Ok(Value::Unit)
			}
			RotateLeft | RotateRight => {
				let n = self.usize_argument(b, 1)?;
				if n > len {
					return Err(bounds(n, len));
				}
				let left = if op == RotateLeft { n } else { len - n };
				let d = self.collection_mut(h)?;
				if left <= len - left {
					for _ in 0..left {
						let v = d.remove_at(0);
						d.insert_at(len - 1, v);
					}
				} else {
					for _ in 0..len - left {
						let v = d.remove_at(len - 1);
						d.insert_at(0, v);
					}
				}
				Ok(Value::Unit)
			}
			_ => Err(invalid()),
		}
	}

	/// The guard is the only writer during extend. Its frame releases the
	/// lock even on a failed draw, cancellation or exhausted budget.
	pub(super) fn hold_collection(&mut self, v: Value) -> Result<Value> {
		self.argument(v, 0, MovedAccess::Write)?;
		let guard = self.pipeline_admit(v, Kind::Appending, 0, false)?;
		self.entry_mut(handle(v)?)?.readers = sorting::EXCLUSIVE;
		Ok(guard)
	}
	pub(super) fn append_collection(&mut self, h: Handle, element: Value) -> Result<()> {
		let source = self.entry_mut(h)?;
		if source.readers != sorting::EXCLUSIVE {
			return Err(invalid());
		}
		source.readers = 0;
		let result = self.append_one(h, element);
		self.entry_mut(h)?.readers = sorting::EXCLUSIVE;
		result
	}
	fn append_one(&mut self, h: Handle, element: Value) -> Result<()> {
		let d = self.collection(h)?;
		match d.tag {
			Type::HashSet => {
				self.put_key(h, element, Value::Unit, false)?;
			}
			Type::HashMap => {
				let (key, value) = self.collection_pair(element)?;
				self.put_key(h, key, value, false)?;
			}
			Type::VecDeque => {
				self.deque_insert(h, d.len, element)?;
			}
			_ => return Err(invalid()),
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::collections::VecDeque;

	#[test]
	fn panicking_key_handler_keeps_table_and_releases_leases() {
		use crate as rune;
		use crate::runtime::{Hasher, Protocol};
		#[derive(crate::Any)]
		#[rune(item = ::fixture)]
		struct PanicKey(i64);
		let mut context = crate::Context::with_default_modules().unwrap();
		let mut m = crate::Module::with_crate("fixture").unwrap();
		m.ty::<PanicKey>().unwrap();
		m.associated_function(&Protocol::HASH, |k: &PanicKey, h: &mut Hasher| {
			assert_ne!(k.0, -1, "HASH");
			core::hash::Hasher::write_i64(h, 42);
		})
		.unwrap();
		m.associated_function(&Protocol::EQ, |a: &PanicKey, b: &PanicKey| {
			assert!(a.0 != -2 && b.0 != -2, "EQ");
			a.0 == b.0
		})
		.unwrap();
		m.file_group_type::<PanicKey>().unwrap();
		m.file_typed_calls().unwrap();
		context.install(m).unwrap();
		let runtime = context.execution_runtime().unwrap();
		let desc = runtime
			.inner
			.opaque
			.types
			.get(&<PanicKey as crate::TypeHash>::HASH)
			.unwrap()
			.descriptor
			.clone();
		let mut s = Store::new(Limits::default()).unwrap();
		s.file_protocols = Some(runtime.inner.clone());
		let key = |s: &mut Store, n| {
			s.host_value(
				&crate::runtime::Value::new(PanicKey(n)).unwrap(),
				desc.clone(),
			)
			.unwrap()
		};
		for tag in [Type::HashMap, Type::HashSet] {
			let table = s.make_collection(tag, 0).unwrap();
			let h = handle(table).unwrap();
			let good = key(&mut s, 1);
			let value = if tag == Type::HashMap {
				Value::I64(42)
			} else {
				Value::Unit
			};
			s.put_key(h, good, value, false).unwrap();
			for n in [-1, -2] {
				let bad = key(&mut s, n);
				let err = s.put_key(h, bad, Value::Unit, true).unwrap_err();
				assert!(matches!(err.detail, Detail::HostPanicked));
				for v in [good, bad] {
					assert!(s.host_snapshot(v).unwrap().is_writable());
				}
				let d = s.collection(h).unwrap();
				assert_eq!(d.len, 1);
				let i = s.lookup(d, good).unwrap().unwrap();
				assert_eq!(d.pair(i), (good, value));
				s.release(bad).unwrap();
			}
			s.release(good).unwrap();
			s.release(table).unwrap();
			assert_eq!((s.live_entries(), s.bytes, s.edges), (0, 0, 0));
		}
	}

	#[test]
	fn collection_capacity_overflow_precedes_the_store_budget() {
		for tag in [Type::HashMap, Type::HashSet, Type::VecDeque] {
			for n in [
				usize::MAX,
				isize::MAX as usize / size_of::<crate::runtime::Value>() + 1,
			] {
				let e = Data::allocate(tag, n, 0).unwrap_err();
				assert_eq!(
					(e.kind, e.detail),
					(ErrorKind::Allocation, Detail::CapacityOverflow)
				);
			}
			assert_eq!(
				Data::allocate(tag, 1, 0).unwrap_err().kind,
				ErrorKind::StoreCapacity
			);
		}
	}
	#[test]
	fn collection_ring_matches_deque_at_every_wrap() {
		let mut ring = Data::allocate(Type::VecDeque, 31, usize::MAX).unwrap();
		let mut model = VecDeque::new();
		let mut n = 109usize;
		for round in 0..8000 {
			n = n.wrapping_mul(48271).wrapping_add(353);
			if ring.len == 0 || ring.len < 31 && n % 11 < 6 {
				let at = n % (ring.len + 1);
				let value = Value::I64(round);
				ring.insert_at(at, value);
				model.insert(at, value);
			} else {
				let at = n % ring.len;
				assert_eq!(Some(ring.remove_at(at)), model.remove(at));
			}
			assert_eq!(model.len(), ring.len);
			for (i, v) in model.iter().enumerate() {
				assert_eq!(Some(*v), ring.element(i));
			}
			assert_eq!(
				ring.values.iter().filter(|v| **v != Value::Unit).count(),
				ring.len
			);
		}
	}

	#[test]
	fn collection_probe_chains_survive_wrap_and_erasure() {
		for tag in [Type::HashSet, Type::HashMap] {
			let mut data = Data::allocate(tag, 14, usize::MAX).unwrap();
			for k in 0..14 {
				data.install(15 + k % 3, Value::U64(k), Value::U64(k + 1));
			}
			for k in [1, 0, 8, 5, 9, 2, 6, 11, 4, 12, 3, 10, 7, 13] {
				let i = (0..16).find(|&i| data.pair(i).0 == Value::U64(k)).unwrap();
				data.erase(i);
				assert_eq!(data.len, data.hashes.iter().flatten().count());
				for (i, bucket) in data.hashes.iter().enumerate() {
					let (key, value) = data.pair(i);
					let Some(hash) = bucket else {
						assert_eq!((key, value), (Value::Unit, Value::Unit));
						continue;
					};
					let mut p = (*hash as usize) & 15;
					while p != i {
						assert!(data.hashes[p].is_some());
						p = (p + 1) & 15;
					}
					let Value::U64(j) = key else { panic!() };
					assert_ne!(j, k);
					assert_eq!(
						value,
						if tag == Type::HashMap {
							Value::U64(j + 1)
						} else {
							Value::Unit
						}
					);
				}
			}
		}
	}

	#[test]
	fn collection_ownership_survives_failed_growth_and_replacement() {
		let mut s = Store::new(Limits::default()).unwrap();
		let table = s.make_collection(Type::HashMap, 3).unwrap();
		let h = handle(table).unwrap();
		let child = s.list(Type::Vec, &[Value::I64(7)]).unwrap();
		for i in 0..3 {
			s.put_key(h, Value::I64(i), child, false).unwrap();
		}
		let copy = s.clone_value(table).unwrap();
		let answer = s.put_key(h, Value::I64(0), child, true).unwrap();
		s.release(answer).unwrap();
		let bytes = s.bytes;
		let edges = s.edges;
		s.limits.bytes = bytes;
		assert_eq!(
			s.put_key(h, Value::I64(3), child, false).unwrap_err().kind,
			ErrorKind::StoreCapacity
		);
		assert_eq!((s.bytes, s.edges), (bytes, edges));
		assert_eq!(
			s.compare(Binary::Eq, table, copy).unwrap(),
			Value::Bool(true)
		);
		s.clear_table(h).unwrap();
		s.release(child).unwrap();
		s.release(table).unwrap();
		s.release(copy).unwrap();
		assert_eq!((s.live_entries(), s.bytes, s.edges), (0, 0, 0));
	}

	#[test]
	fn collection_exclusive_lease_and_cursor_release() {
		let mut s = Store::new(Limits::default()).unwrap();
		let q = s.make_collection(Type::VecDeque, 0).unwrap();
		let guard = s.hold_collection(q).unwrap();
		assert!(s.collection_iter(q, Operation::Iter).is_err());
		s.push_held(guard, Value::I64(2)).unwrap();
		s.release(guard).unwrap();
		let cursor = s.collection_iter(q, Operation::Iter).unwrap();
		assert!(s.hold_collection(q).is_err());
		s.release(q).unwrap();
		assert_eq!(s.iterator_next(cursor).unwrap(), Some(Value::I64(2)));
		assert_eq!(s.iterator_next(cursor).unwrap(), None);
		s.release(cursor).unwrap();
		assert_eq!((s.live_entries(), s.bytes, s.edges), (0, 0, 0));
	}
}
