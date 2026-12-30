//! Each cursor owns a read lease. Set operations hold a pair of cursors
//! and release the lookup side when the difference or intersection ends.
use super::*;

#[derive(Debug, Clone, Copy)]
pub(in crate::execution::heap) struct Cursor {
	pub(in crate::execution::heap) name: TypeName,
	pub(in crate::execution::heap) next: usize,
	pub(in crate::execution::heap) left: usize,
}

impl Cursor {
	pub(in crate::execution::heap) fn exact(self) -> bool {
		matches!(self.name, TypeName::HashSetIter | TypeName::VecDequeIter)
	}
	pub(in crate::execution::heap) fn hint(self) -> (usize, Option<usize>) {
		match self.name {
			TypeName::Union => (0, None),
			TypeName::Intersection | TypeName::Difference => (0, Some(self.left)),
			_ => (self.left, Some(self.left)),
		}
	}
	pub(in crate::execution::heap) fn pair(self) -> bool {
		matches!(
			self.name,
			TypeName::Union | TypeName::Difference | TypeName::Intersection
		)
	}
}

impl Store {
	pub(in crate::execution::heap) fn collection_iter(
		&mut self,
		v: Value,
		op: Operation,
	) -> Result<Value> {
		let d = self.collection(handle(v)?)?;
		let name = match (d.tag, op) {
			(Type::HashMap, Operation::Keys) => TypeName::HashMapKeys,
			(Type::HashMap, Operation::Values) => TypeName::HashMapValues,
			(Type::HashMap, _) => TypeName::HashMapIter,
			(Type::HashSet, _) => TypeName::HashSetIter,
			(Type::VecDeque, _) => TypeName::VecDequeIter,
			_ => return Err(invalid()),
		};
		let state = Cursor {
			name,
			next: 0,
			left: d.len,
		};
		self.pipeline_admit(v, Kind::Collection(state), 0, true)
	}
	pub(super) fn set_iterator(&mut self, a: Value, b: Value, op: Operation) -> Result<Value> {
		let b_handle = self.collection_argument(b, Type::HashSet, 1, MovedAccess::Read)?;
		let n = self.collection(handle(a)?)?.len;
		let m = self.collection(b_handle)?.len;
		let (name, swap) = match op {
			Operation::Union => (TypeName::Union, n < m),
			Operation::Intersection => (TypeName::Intersection, n > m),
			Operation::Difference => (TypeName::Difference, false),
			_ => return Err(invalid()),
		};
		let (a, b) = if swap { (b, a) } else { (a, b) };
		let first = self.collection_iter(a, Operation::Iter)?;
		let second = self.collection_iter(b, Operation::Iter);
		let second = match second {
			Ok(v) => v,
			Err(e) => {
				self.release(first)?;
				return Err(e);
			}
		};
		let pair = self.list(Type::Tuple, &[first, second]);
		self.release(first)?;
		self.release(second)?;
		let pair = pair?;
		let state = Cursor {
			name,
			next: 0,
			left: if swap { m } else { n },
		};
		let result = self.pipeline_admit(pair, Kind::Collection(state), 0, false);
		self.release(pair)?;
		result
	}
	fn cursor(&self, h: Handle) -> Result<(Cursor, Handle)> {
		let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		let Kind::Collection(c) = state.kind else {
			return Err(invalid());
		};
		Ok((c, state.source.ok_or_else(invalid)?))
	}
	fn save_cursor(&mut self, h: Handle, c: Cursor) -> Result<()> {
		let Payload::OtherRangeIterator { state, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		state.kind = Kind::Collection(c);
		Ok(())
	}
	pub(in crate::execution::heap) fn collection_next(
		&mut self,
		h: Handle,
		back: bool,
	) -> Result<Option<Value>> {
		self.mutable(h)?;
		let (mut c, parent) = self.cursor(h)?;
		if c.pair() {
			return self.set_next(h, c, parent);
		}
		if c.left == 0 {
			return Ok(None);
		}
		let d = self.collection(parent)?;
		let item = if d.tag == Type::VecDeque {
			let v = d
				.element(if back { c.next + c.left - 1 } else { c.next })
				.ok_or_else(invalid)?;
			if !back {
				c.next += 1;
			}
			self.retain(v)?;
			v
		} else {
			let i = d.bucket(c.next).ok_or_else(invalid)?;
			c.next = i + 1;
			let (key, value) = d.pair(i);
			if c.name == TypeName::HashMapIter {
				self.list(Type::Tuple, &[key, value])?
			} else {
				let v = if c.name == TypeName::HashMapValues {
					value
				} else {
					key
				};
				self.retain(v)?;
				v
			}
		};
		c.left -= 1;
		self.save_cursor(h, c)?;
		Ok(Some(item))
	}
	fn set_next(&mut self, h: Handle, mut c: Cursor, parent: Handle) -> Result<Option<Value>> {
		let Payload::List { values, .. } = self.payload(parent)? else {
			return Err(invalid());
		};
		let &[a, b] = values.as_slice() else {
			return Err(invalid());
		};
		if b == Value::Unit {
			return Ok(None);
		}
		let (driver, other) = if c.name == TypeName::Union {
			if let Some(x) = self.iterator_next(a)? {
				return Ok(Some(x));
			}
			(b, a)
		} else {
			(a, b)
		};
		let (_, other) = self.cursor(handle(other)?)?;
		while let Some(key) = self.iterator_next(driver)? {
			c.left = self.cursor(handle(driver)?)?.0.left;
			self.save_cursor(h, c)?;
			let found = self.lookup(self.collection(other)?, key);
			match found {
				Ok(i) if i.is_some() == (c.name == TypeName::Intersection) => return Ok(Some(key)),
				Ok(_) => self.release(key)?,
				Err(e) => {
					self.release(key)?;
					return Err(e);
				}
			}
		}
		if c.name != TypeName::Union {
			self.tuple_set(Value::Heap(parent), 1, Value::Unit)?;
		}
		Ok(None)
	}
}
