//! The step functions of generators and streams.
use super::super::error::{Location, Refusal, Result};
use super::CompileTransaction;
use crate::alloc::Vec;
use crate::Hash;

/// The step function of a generator or stream.
pub(super) struct Step {
	id: u32,
	hash: Hash,
	at: Location,
}

impl CompileTransaction {
	pub(in crate::execution) fn generator_step(
		&mut self,
		id: u32,
		hash: Hash,
		at: Location,
	) -> Result<()> {
		self.generators.try_push(Step { id, hash, at })?;
		Ok(())
	}

	pub(in crate::execution) fn seal_generators(&self, internal: &mut Vec<u32>) -> Result<()> {
		for step in &self.generators {
			// `main` is run by its caller, which no generator waits for.
			if step.hash == Hash::type_hash(["main"]) {
				return Err(super::Error::refused(Refusal::Yield).at(step.at));
			}
			internal.try_push(step.id)?;
		}
		Ok(())
	}
}

impl super::Code {
	/// Whether `function` is the body of a generator, which restores its locals
	/// first. A resume point leads into its loops, so it has no native code.
	#[cfg(any(test, feature = "native-code"))]
	pub(in crate::execution) fn is_step(&self, function: u32) -> bool {
		let restore = crate::function::held::Operation::Restore.id();
		self.function(function)
			.and_then(|f| f.operation(1).ok())
			.is_some_and(|op| matches!(op, super::Op::Call { function, .. } if function == restore))
	}
}
