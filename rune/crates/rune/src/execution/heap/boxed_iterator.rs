//! Cold iterator kinds share the pre-existing boxed payload discriminant.
use super::*;
use crate::execution::error::{Error, TypeName};
#[derive(Debug)]
pub(super) struct State {
	pub(super) source: Option<Handle>,
	pub(super) kind: Kind,
}
#[derive(Debug)]
pub(super) enum Kind {
	Range(ranges::RangeCursor),
	Split(Box<text_methods::Split>),
	Chars(Box<text_pipeline::Chars>),
	Skip(Box<text_pipeline::Adapter>),
	Take(Box<text_pipeline::Adapter>),
	/// Gives nothing: keeps a function from being moved while it is called.
	Hold,
	/// The elements `index..end` of a list, once its iterator was read from its
	/// back.
	Window(Window),
	/// A view of the source from its back.
	Back,
	/// The one element of `once`: the source is an option until it is drawn.
	Once,
	/// The iterator of `empty`.
	Empty,
	/// A held adapter. The source is the tuple of its parts, see `heap::held`.
	Call(Step, Held),
	/// The lock of a held adapter while its step runs.
	Guard {
		back: bool,
	},
	/// A comparison that waits for the step of an adapter. The source is the
	/// tuple of all that it holds.
	Comparison(crate::alloc::Box<super::comparison::Comparison>),
	Collection(super::collections::cursor::Cursor),
	Appending,
	/// Private source of an adapter called by path with a non-iterator.
	/// Its only edge owns the supplied value until the adapter is dropped.
	Missing(TypeName),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Window {
	pub(super) index: usize,
	pub(super) end: usize,
}
/// The kinds of held adapters, by the number of `function::held::Method::kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Held {
	Map,
	Filter,
	FilterMap,
	FlatMap,
	Enumerate,
	Chain,
	Skip,
	Take,
	Peekable,
	/// `iter()` of a generator.
	GeneratorIter,
	Generator,
	/// A call that has not started: its parts are the function to call.
	Future,
	/// Its parts are those of a generator, whose body can wait, and the step that
	/// has started: see `heap::streams`.
	Stream,
	/// A split by a function. Its source is the cursor.
	Split,
}
impl Held {
	const ALL: [(Self, TypeName); 14] = [
		(Self::Map, TypeName::Map),
		(Self::Filter, TypeName::Filter),
		(Self::FilterMap, TypeName::FilterMap),
		(Self::FlatMap, TypeName::FlatMap),
		(Self::Enumerate, TypeName::Enumerate),
		(Self::Chain, TypeName::Chain),
		(Self::Skip, TypeName::Skip),
		(Self::Take, TypeName::Take),
		(Self::Peekable, TypeName::Peekable),
		(Self::GeneratorIter, TypeName::GeneratorIter),
		(Self::Generator, TypeName::Generator),
		(Self::Future, TypeName::Future),
		(Self::Stream, TypeName::Stream),
		(Self::Split, TypeName::FunctionSplit),
	];
	/// Whether the iterator can only be drawn from its front.
	pub(super) fn forward_only(self) -> bool {
		matches!(
			self,
			Self::GeneratorIter | Self::Generator | Self::Future | Self::Stream | Self::Split
		)
	}
	pub(super) fn new(kind: u64) -> Option<Self> {
		Self::ALL.get(usize::try_from(kind).ok()?).map(|(h, _)| *h)
	}
	fn type_name(self) -> TypeName {
		Self::ALL[self as usize].1
	}
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
	Idle,
	/// Asked for an element that only the step function can make.
	Wanted {
		back: bool,
	},
	Ready,
	End,
}
impl State {
	/// A generator is no iterator, `iter` makes one of it, and a future or a
	/// stream is none.
	#[cold]
	#[inline(never)]
	pub(super) fn tag(&self) -> Type {
		match self.kind {
			Kind::Call(_, Held::Generator) => Type::Generator,
			Kind::Call(_, Held::Future) => Type::Future,
			Kind::Call(_, Held::Stream) => Type::Stream,
			_ => Type::Iterator,
		}
	}
	#[cold]
	pub(super) fn diagnostic_type(&self) -> TypeName {
		match &self.kind {
			Kind::Collection(c) => c.name,
			Kind::Missing(name) => *name,
			Kind::Appending => TypeName::Function,
			Kind::Range(state) => state.diagnostic_type(),
			Kind::Split(state) => state.kind(),
			Kind::Chars(_) => TypeName::Chars,
			Kind::Skip(_) => TypeName::Skip,
			Kind::Take(_) => TypeName::Take,
			Kind::Hold | Kind::Guard { .. } | Kind::Comparison(_) => TypeName::Function,
			Kind::Window(_) => TypeName::VecIter,
			Kind::Back => TypeName::Rev,
			Kind::Once => TypeName::Once,
			Kind::Empty => TypeName::Empty,
			Kind::Call(_, held) => held.type_name(),
		}
	}
	pub(super) fn is_split(&self) -> bool {
		matches!(
			self.kind,
			Kind::Split(_) | Kind::Chars(_) | Kind::Skip(_) | Kind::Take(_)
		)
	}
}
impl Store {
	#[cold]
	#[inline(never)]
	pub(super) fn prepare_boxed_detach(&mut self, payload: &mut Payload) -> Result<Option<Error>> {
		match payload {
			Payload::Host { value: host, .. } => Ok(host.dispose().err()),
			Payload::SortGuard(state) if state.active => {
				self.sort_restore(state)?;
				Ok(None)
			}
			Payload::OtherRangeIterator { state, .. } => Ok(self.detach_boxed_lease(state).err()),
			_ => Ok(None),
		}
	}
	#[cold]
	#[inline(never)]
	pub(super) fn detach_boxed_lease(&mut self, state: &State) -> Result<()> {
		if matches!(
			state.kind,
			Kind::Chars(_) | Kind::Split(_) | Kind::Hold | Kind::Window(_)
		) || matches!(state.kind,Kind::Collection(c) if !c.pair())
		{
			if let Some(h) = state.source {
				let entry = self.entry_mut(h)?;
				entry.readers = entry
					.readers
					.checked_sub(1)
					.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
			}
			return Ok(());
		}
		match (&state.kind, state.source) {
			(Kind::Appending, Some(h)) => {
				let entry = self.entry_mut(h)?;
				if entry.readers != sorting::EXCLUSIVE {
					return Err(err(ErrorKind::InvalidHandle));
				}
				entry.readers = 0;
				Ok(())
			}
			(Kind::Guard { .. }, Some(cell)) => self.step_unlock(cell),
			(Kind::Comparison(comparison), _) => self.comparison_leases(comparison, false),
			_ => Ok(()),
		}
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn boxed_layout_charges_the_common_source_prefix() {
		assert_eq!(size_of::<State>(), 56);
		assert_eq!(size_of::<ranges::RangeCursor>(), 40);
		assert_eq!(size_of::<text_methods::Split>(), 48);
	}
}
