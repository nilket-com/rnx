//! The step functions of generators and streams. A stream has to finish each
//! step without a wait, which this proves after all script bodies exist.
use super::super::error::{Location, Refusal, Result};
use super::{CompileTransaction, Function, Op};
use crate::alloc::Vec;
use crate::Hash;

/// A call of a closure in the step of a stream, whose target is proven.
pub(super) struct ClosureCall {
	owner: Hash,
	pc: u32,
	target: Hash,
}

/// The step function of a generator or stream.
pub(super) struct Step {
	id: u32,
	hash: Hash,
	at: Location,
	stream: bool,
}

type Entry = (Hash, Option<Function>, Option<Location>);

impl CompileTransaction {
	pub(in crate::execution) fn generator_step(
		&mut self,
		id: u32,
		hash: Hash,
		at: Location,
		stream: bool,
	) -> Result<()> {
		self.generators.try_push(Step {
			id,
			hash,
			at,
			stream,
		})?;
		Ok(())
	}

	pub(in crate::execution) fn generator_closure_call(
		&mut self,
		owner: Hash,
		pc: u32,
		target: Hash,
	) -> Result<()> {
		self.generator_calls
			.try_push(ClosureCall { owner, pc, target })?;
		Ok(())
	}

	pub(in crate::execution) fn seal_generators(
		&self,
		entries: &[Entry],
		context: &crate::Context,
		internal: &mut Vec<u32>,
	) -> Result<()> {
		let mut streams = crate::alloc::HashSet::new();
		let mut jobs = Vec::new();
		for step in &self.generators {
			// `main` is run by its caller, which no generator waits for.
			if step.hash == Hash::type_hash(["main"]) {
				return Err(super::Error::refused(Refusal::Yield).at(step.at));
			}
			internal.try_push(step.id)?;
			if step.stream {
				streams.try_insert(step.id)?;
				jobs.try_push((step.id, None))?;
			}
		}
		if jobs.is_empty() {
			return Ok(());
		}
		let mut closures = crate::alloc::HashMap::new();
		for call in &self.generator_calls {
			let id = entries
				.iter()
				.position(|e| e.0 == call.target)
				.ok_or_else(super::invalid)?;
			closures.try_insert((call.owner, call.pc), id as u32)?;
		}
		// The transitive calls of a stream must finish within its step.
		let calls = StreamCalls {
			count: entries.len(),
			streams: &streams,
			wait_adapter: |id| {
				super::host_binding(&self.builder.hosts, id)
					.is_some_and(|binding| context.host_is_wait_adapter(binding.hash))
			},
		};
		let mut seen = crate::alloc::HashSet::new();
		while let Some((id, at)) = jobs.pop() {
			if !seen.try_insert(id)? {
				continue;
			}
			let entry = entries.get(id as usize).ok_or_else(super::invalid)?;
			let body = entry.1.as_ref().ok_or_else(super::invalid)?;
			for pc in 0..body.len() {
				let closure = closures.get(&(entry.0, pc as u32)).copied();
				calls.inspect(body, pc, &mut jobs, closure, at)?;
			}
		}
		Ok(())
	}
}

struct StreamCalls<'a, F> {
	count: usize,
	streams: &'a crate::alloc::HashSet<u32>,
	wait_adapter: F,
}

impl<F: Fn(u32) -> bool> StreamCalls<'_, F> {
	fn inspect(
		&self,
		body: &Function,
		pc: usize,
		jobs: &mut Vec<(u32, Option<Location>)>,
		closure: Option<u32>,
		at: Option<Location>,
	) -> Result<()> {
		let (function, at) = match body.operation(pc)? {
			Op::CallValue { .. } => {
				let site = *body.locations.get(pc).ok_or_else(super::invalid)?;
				let target = closure
					.ok_or_else(|| super::Error::refused(Refusal::Yield).at(at.unwrap_or(site)))?;
				(target, Some(site))
			}
			Op::Call { function, .. } => (function, at),
			_ => return Ok(()),
		};
		if (self.wait_adapter)(function) {
			let site = *body.locations.get(pc).ok_or_else(super::invalid)?;
			return Err(super::Error::refused(Refusal::Await).at(site));
		}
		if self.streams.contains(&function) || function == super::INSTANCE_METHOD {
			let site = *body.locations.get(pc).ok_or_else(super::invalid)?;
			return Err(super::Error::refused(Refusal::Yield).at(at.unwrap_or(site)));
		}
		if (function as usize) < self.count {
			// Attribute a transitive refusal to the local call that needed the proof.
			jobs.try_push((function, at))?;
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
			.is_some_and(|op| matches!(op, Op::Call { function, .. } if function == restore))
	}
}
