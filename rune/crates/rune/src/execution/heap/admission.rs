//! Cold external-entry graph validation. No retain, release or payload mutation.
use super::*;
use crate::alloc::HashSet;
use crate::execution::{nominal, value::Root};
use crate::function::formatting::Certificate;

// A monotone superset, not a liveness map. Failed constructions and dead types
// may cost the fallback walk, but can never grant a permission. No mutation or
// ownership operation maintains this metadata.
pub(super) struct StructCensus {
	words: [u64; nominal::MAX_ENTRIES.div_ceil(64)],
	used: usize,
	unknown: bool,
}

impl StructCensus {
	#[cfg(any(test, debug_assertions))]
	pub(super) fn contains(&self, nominal: super::super::value::Nominal) -> bool {
		let index = nominal.0 as usize;
		self.words
			.get(index / 64)
			.map_or(self.unknown, |word| word & (1 << (index % 64)) != 0)
	}

	fn permits(&self, certificate: &Certificate) -> bool {
		if self.unknown {
			return false;
		}
		for (index, word) in self.words[..self.used].iter().enumerate() {
			let mut remaining = *word;
			while remaining != 0 {
				let bit = remaining.trailing_zeros() as usize;
				let nominal = super::super::value::Nominal((index * 64 + bit) as u32);
				#[cfg(test)]
				WALKS.with(|p| {
					let (walks, nodes, types) = p.get();
					p.set((walks, nodes, types + 1));
				});
				if !nominal::hash_copy(nominal)
					.is_some_and(|hash| certificate.permits(crate::Hash::new(hash)))
				{
					return false;
				}
				remaining &= remaining - 1;
			}
		}
		true
	}
}

#[cfg(test)]
std::thread_local! {
	static PROBE: core::cell::Cell<(bool,usize)> = const { core::cell::Cell::new((false,0)) };
	static WALKS: core::cell::Cell<(usize,usize,usize)> = const { core::cell::Cell::new((0,0,0)) };
}
pub(super) enum AdmissionChildren<'a> {
	Small(core::array::IntoIter<Option<Value>, 3>),
	Values(core::slice::Iter<'a, Value>),
	Fields(core::slice::Iter<'a, (String, Value)>),
	ParentValues(Option<Value>, core::slice::Iter<'a, Value>),
}
impl Iterator for AdmissionChildren<'_> {
	type Item = Value;
	fn next(&mut self) -> Option<Value> {
		match self {
			Self::Small(values) => values.find_map(|v| v),
			Self::Values(values) => values.next().copied(),
			Self::Fields(fields) => fields.next().map(|(_, v)| *v),
			Self::ParentValues(parent, values) => parent.take().or_else(|| values.next().copied()),
		}
	}
}
impl Payload {
	// Deliberately separate from ownership/drop children. Every new payload
	// must classify all state that an admitted computation could later reach.
	pub(super) fn admission_children(&self) -> AdmissionChildren<'_> {
		let small = |a, b, c| AdmissionChildren::Small([a, b, c].into_iter());
		match self {
			Self::Host { .. }
			| Self::HostFunction { .. }
			| Self::Moved(_)
			| Self::String(_)
			| Self::Bytes(_)
			| Self::Range { .. }
			| Self::RangeIterator { .. } => small(None, None, None),
			Self::Variant { payload, .. } | Self::OptionIterator { payload } => {
				small(*payload, None, None)
			}
			Self::ValueRange { start, end } => small(Some(*start), Some(*end), None),
			Self::ValueRangeIterator { next, end } => small(Some(*next), Some(*end), None),
			Self::VectorIterator(iter) => small(Some(Value::Heap(iter.handle)), None, None),
			Self::Record { fields, .. } | Self::Object { fields, .. } => {
				AdmissionChildren::Fields(fields.iter())
			}
			Self::Snapshot(_) => small(None, None, None),
			Self::Packed { parts, .. } => AdmissionChildren::Values(parts.iter()),
			Self::Collection(d) => AdmissionChildren::Values(d.values.iter()),
			Self::List { values, .. } => AdmissionChildren::Values(values.iter()),
			Self::Closure { captures, .. } => AdmissionChildren::Values(captures.iter()),
			Self::SortGuard(state) => AdmissionChildren::ParentValues(
				Some(Value::Heap(state.parent)),
				state.values.iter(),
			),
			Self::OtherRange(shape) => small(shape.start, shape.end, None),
			Self::OtherRangeIterator { state, .. } => {
				let source = state.source.map(Value::Heap);
				match &state.kind {
					boxed_iterator::Kind::Range(cursor) => {
						small(source, Some(cursor.next), cursor.end)
					}
					boxed_iterator::Kind::Split(_)
					| boxed_iterator::Kind::Chars(_)
					| boxed_iterator::Kind::Skip(_)
					| boxed_iterator::Kind::Take(_)
					| boxed_iterator::Kind::Collection(_)
					| boxed_iterator::Kind::Missing(_)
					| boxed_iterator::Kind::Appending
					| boxed_iterator::Kind::Hold
					| boxed_iterator::Kind::Window(_)
					| boxed_iterator::Kind::Back
					| boxed_iterator::Kind::Once
					| boxed_iterator::Kind::Empty
					| boxed_iterator::Kind::Guard { .. }
					| boxed_iterator::Kind::Comparison(_)
					| boxed_iterator::Kind::Call(..) => small(source, None, None),
				}
			}
		}
	}
}
impl Store {
	#[cold]
	#[inline(never)]
	pub(super) fn record_struct_nominal(
		&mut self,
		nominal: super::super::value::Nominal,
	) -> Result<()> {
		let census = match self.struct_census {
			Some(ref mut census) => census,
			None => self.struct_census.insert(
				Box::try_new(StructCensus {
					words: [0; nominal::MAX_ENTRIES.div_ceil(64)],
					used: 0,
					unknown: false,
				})
				.map_err(crate::alloc::Error::from)?,
			),
		};
		let index = nominal.0 as usize;
		if let Some(word) = census.words.get_mut(index / 64) {
			*word |= 1 << (index % 64);
			census.used = census.used.max(index / 64 + 1);
		} else {
			// Keep malformed private construction on the exact validator; do not
			// turn an unknown/provisional id into a permission or a new error.
			census.unknown = true;
		}
		Ok(())
	}

	#[cfg(test)]
	pub(crate) fn format_admission_probe(fail: bool) -> usize {
		PROBE.with(|p| {
			let (_, n) = p.replace((fail, 0));
			n
		})
	}

	#[cfg(test)]
	pub(crate) fn format_walk_probe() -> (usize, usize, usize) {
		WALKS.with(|p| p.replace((0, 0, 0)))
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn validate_format_roots(
		&self,
		roots: &[&Root],
		certificate: &Certificate,
	) -> Result<()> {
		self.import_all(roots.iter().copied())?;
		#[cfg(test)]
		if PROBE.with(|p| {
			let (fail, n) = p.get();
			p.set((fail, n + 1));
			fail
		}) {
			return Err(err(ErrorKind::Allocation));
		}
		if self
			.struct_census
			.as_ref()
			.is_none_or(|census| census.permits(certificate))
		{
			return Ok(());
		}
		#[cfg(test)]
		WALKS.with(|p| {
			let (walks, nodes, types) = p.get();
			p.set((walks + 1, nodes, types));
		});

		let mut visited = HashSet::new();
		let mut nominals = HashSet::new();
		let mut pending = Vec::new();
		let discover = |value: Value,
		                visited: &mut HashSet<Handle>,
		                pending: &mut Vec<Handle>|
		 -> Result<()> {
			if let Value::Heap(handle) = value {
				if visited.try_insert(handle)? {
					pending.try_push(handle)?;
				}
			}
			Ok(())
		};
		for root in roots {
			discover(root.value, &mut visited, &mut pending)?;
		}
		while let Some(handle) = pending.pop() {
			#[cfg(test)]
			WALKS.with(|p| {
				let (walks, nodes, types) = p.get();
				p.set((walks, nodes + 1, types));
			});
			let payload = self
				.entry(handle)?
				.payload
				.as_ref()
				.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
			if let Type::Struct(nominal) = payload.tag() {
				let hash = crate::Hash::new(
					nominal::hash_copy(nominal).ok_or_else(|| err(ErrorKind::InvalidCode))?,
				);
				if nominals.try_insert(hash)? && !certificate.permits(hash) {
					return Err(Error::refused(super::super::error::Refusal::Entry));
				}
			}
			for child in payload.admission_children() {
				discover(child, &mut visited, &mut pending)?;
			}
		}
		Ok(())
	}
}

#[cfg(test)]
mod census_tests;

#[cfg(test)]
mod tests {
	use super::*;
	use crate as rune;
	use crate::function::formatting::State;
	use crate::runtime::Protocol;
	use crate::{Hash, Module};

	fn certificate(receiver: Hash) -> crate::sync::Arc<Certificate> {
		let mut state = State::default();
		state
			.begin(
				Hash::associated_function(receiver, &Protocol::DISPLAY_FMT),
				false,
			)
			.unwrap();
		state.snapshot().unwrap()
	}

	#[test]
	fn bounded_enum_parent_authority_distinguishes_safe_variants() {
		let unsafe_hash = Hash::type_hash(["S7b2UnsafeEnumWalk"]);
		let safe_hash = Hash::type_hash(["S7b2SafeEnumWalk"]);
		let mut staged = nominal::Staging::default();
		for (hash, name) in [
			(unsafe_hash, "S7b2UnsafeEnumWalk::A"),
			(safe_hash, "S7b2SafeEnumWalk::A"),
		] {
			staged
				.stage_variant(
					Hash::type_hash([name]).into_inner(),
					format_args!("{name}"),
					nominal::Shape::Empty,
					hash.into_inner(),
				)
				.unwrap();
		}
		let mut remap = staged.prepare_remap().unwrap();
		staged.commit(&mut remap).unwrap();
		let authority = certificate(unsafe_hash);
		let mut store = Store::new(Limits {
			entries: 8,
			bytes: 4096,
		})
		.unwrap();
		let bad = store.list(Type::Struct(remap[0]), &[]).unwrap();
		let bad = store.export(bad);
		let safe = store.list(Type::Struct(remap[1]), &[]).unwrap();
		let safe = store.export(safe);
		store.validate_format_roots(&[&safe], &authority).unwrap();
		assert_eq!(
			store
				.validate_format_roots(&[&bad], &authority)
				.unwrap_err()
				.refusal,
			Some(crate::execution::error::Refusal::Entry)
		);
		store.root_release(bad).unwrap();
		store.root_release(safe).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}

	#[test]
	fn bounded_shared_and_cyclic_graphs_preserve_inputs() {
		let hash = Hash::type_hash(["S7b2AdmissionMiri"]);
		let nominal = nominal::intern(hash.into_inner(), "S7b2AdmissionMiri").unwrap();
		let certificate = certificate(hash);
		let mut store = Store::new(Limits {
			entries: 32,
			bytes: 4096,
		})
		.unwrap();
		let bad = store.root_record(Some(nominal), &[]).unwrap();
		let cycle = store.root_list(Type::Vec, &[]).unwrap();
		store.root_push(&cycle, &cycle).unwrap();
		store.root_push(&cycle, &cycle).unwrap();
		store.root_push(&cycle, &bad).unwrap();
		let before = (store.live_entries(), store.payload_bytes());
		assert_eq!(
			store
				.validate_format_roots(&[&cycle], &certificate)
				.unwrap_err()
				.refusal,
			Some(crate::execution::error::Refusal::Entry)
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), before);
		assert_eq!(store.root_len(&cycle).unwrap(), 3);
		let _ = store.close();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}

	#[test]
	fn bounded_deep_and_shared_safe_graphs_complete_without_a_depth_limit() {
		let certificate = certificate(Hash::type_hash(["S7b2OtherMiri"]));
		let mut store = Store::new(Limits {
			entries: 32,
			bytes: 16384,
		})
		.unwrap();
		let mut current = store.root_string("leaf").unwrap();
		for _ in 0..8 {
			let parent = store.root_list(Type::Vec, &[&current]).unwrap();
			store.root_release(current).unwrap();
			current = parent;
		}
		let references = [&current; 64];
		let graph = store.root_list(Type::Tuple, &references).unwrap();
		let before = (store.live_entries(), store.payload_bytes());
		store
			.validate_format_roots(&[&graph, &graph], &certificate)
			.unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), before);
		store.root_release(graph).unwrap();
		store.root_release(current).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}

	#[test]
	fn bounded_authority_snapshots_share_identity_until_native_mutation() {
		let mut context = crate::Context::new();
		let mut first = Module::with_crate("authority_miri_a").unwrap();
		first.host_function("a", || 1i64).unwrap();
		context.install(first).unwrap();
		let snapshot = context.format_snapshot().unwrap();
		let runtime = context.runtime().unwrap();
		assert!(crate::sync::Arc::ptr_eq(
			&snapshot,
			runtime.formatting.as_ref().unwrap()
		));
		let mut second = Module::with_crate("authority_miri_b").unwrap();
		second.host_function("b", || 2i64).unwrap();
		context.install(second).unwrap();
		let updated = context.format_snapshot().unwrap();
		assert!(!crate::sync::Arc::ptr_eq(&snapshot, &updated));
		let second_key = Hash::type_hash(crate::item!(::authority_miri_b::b));
		// associated_function is its own inverse when the protocol is fixed.
		let receiver = Hash::associated_function(second_key, &Protocol::DISPLAY_FMT);
		assert!(snapshot.permits(receiver));
		assert!(!updated.permits(receiver));
	}
}
