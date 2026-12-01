//! Seal the only ingress to a generator step after all script bodies exist.
use super::super::error::{Location, Refusal, Result};
use super::{CompileTransaction, Function, Op};
use crate::alloc::Vec;
use crate::Hash;

pub(super) enum Drive {
	Source(u32, Location),
	Implicit(u32),
	Feedback(Hash, Location),
	ClosureCall {
		owner: Hash,
		pc: u32,
		target: Hash,
	},
	Consumer {
		owner: Hash,
		body: core::ops::Range<u32>,
		at: Location,
	},
}

type Entry = (Hash, Option<Function>, Option<Location>);

impl CompileTransaction {
	pub(in crate::experimental_core) fn generator_source(
		&mut self,
		step: u32,
		at: Location,
	) -> Result<()> {
		self.generator_drives.try_push(Drive::Source(step, at))?;
		Ok(())
	}

	pub(in crate::experimental_core) fn implicit_generator(&mut self, step: u32) -> Result<()> {
		self.generator_drives.try_push(Drive::Implicit(step))?;
		Ok(())
	}

	pub(in crate::experimental_core) fn generator_closure_call(
		&mut self,
		owner: Hash,
		pc: u32,
		target: Hash,
	) -> Result<()> {
		self.generator_drives
			.try_push(Drive::ClosureCall { owner, pc, target })?;
		Ok(())
	}

	pub(in crate::experimental_core) fn generator_feedback(
		&mut self,
		producer: Hash,
		at: Location,
	) -> Result<()> {
		self.generator_drives
			.try_push(Drive::Feedback(producer, at))?;
		Ok(())
	}

	pub(in crate::experimental_core) fn generator_consumer(
		&mut self,
		owner: Hash,
		body: core::ops::Range<u32>,
		at: Location,
	) -> Result<()> {
		self.generator_drives
			.try_push(Drive::Consumer { owner, body, at })?;
		Ok(())
	}

	pub(in crate::experimental_core) fn seal_generators(
		&self,
		entries: &[Entry],
		uses: &[Hash],
		context: &crate::Context,
		internal: &mut Vec<u32>,
	) -> Result<()> {
		if self.generators.is_empty() && self.generator_drives.is_empty() {
			return Ok(());
		}
		let mut steps = crate::alloc::HashSet::new();
		let mut jobs = Vec::new();
		for &(id, hash, at) in &self.generators {
			let sources = self
				.generator_drives
				.iter()
				.filter(|d| matches!(d, Drive::Source(step, _) if *step == id))
				.count();
			if sources == 0
				|| hash == Hash::type_hash(["main"])
				|| sources != uses.iter().filter(|&&used| used == hash).count()
			{
				return Err(super::Error::refused(Refusal::Yield).at(at));
			}
			if self
				.generator_drives
				.iter()
				.any(|d| matches!(d,Drive::Implicit(step) if *step==id))
			{
				if let Some(Drive::Feedback(_, site)) = self
					.generator_drives
					.iter()
					.find(|d| matches!(d, Drive::Feedback(producer, _) if *producer==hash))
				{
					return Err(super::Error::refused(Refusal::Yield).at(*site));
				}
			}
			internal.try_push(id)?;
			steps.try_insert(id)?;
			jobs.try_push((id, None, true))?;
		}
		let mut seen = crate::alloc::HashSet::new();
		// Consumer code can wait between yields. Only the transitive calls of
		// a producer must finish within its current step.
		let calls = GeneratorCalls {
			count: entries.len(),
			steps: &steps,
			wait_adapter: |id| {
				super::host_binding(&self.builder.hosts, id)
					.is_some_and(|binding| context.host_is_wait_adapter(binding.hash))
			},
		};
		let mut closures = crate::alloc::HashMap::new();
		for drive in &self.generator_drives {
			let (owner, range, at) = match drive {
				Drive::Source(step, at) => {
					if !steps.contains(step) {
						return Err(super::Error::refused(Refusal::Yield).at(*at));
					}
					continue;
				}
				Drive::ClosureCall { owner, pc, target } => {
					let id = entries
						.iter()
						.position(|e| e.0 == *target)
						.ok_or_else(super::invalid)?;
					closures.try_insert((*owner, *pc), id as u32)?;
					continue;
				}
				Drive::Implicit(_) | Drive::Feedback(..) => continue,
				Drive::Consumer { owner, body, at } => (owner, body, at),
			};
			let body = entries
				.iter()
				.find(|e| e.0 == *owner)
				.and_then(|e| e.1.as_ref())
				.ok_or_else(|| super::invalid().at(*at))?;
			// From the first yield until the body ends, another generator
			// cannot be driven, even through an indirect helper or recursion.
			for pc in range.clone() {
				calls.inspect(body, pc as usize, &mut jobs, false, None, None)?;
			}
		}
		while let Some((id, at, in_step)) = jobs.pop() {
			if !seen.try_insert((id, in_step))? {
				continue;
			}
			let entry = entries.get(id as usize).ok_or_else(super::invalid)?;
			let body = entry.1.as_ref().ok_or_else(super::invalid)?;
			for pc in 0..body.len() {
				let closure = closures.get(&(entry.0, pc as u32)).copied();
				calls.inspect(body, pc, &mut jobs, in_step, closure, at)?;
			}
		}
		Ok(())
	}
}

struct GeneratorCalls<'a, F> {
	count: usize,
	steps: &'a crate::alloc::HashSet<u32>,
	wait_adapter: F,
}

impl<F: Fn(u32) -> bool> GeneratorCalls<'_, F> {
	fn inspect(
		&self,
		body: &Function,
		pc: usize,
		jobs: &mut Vec<(u32, Option<Location>, bool)>,
		in_step: bool,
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
		if in_step && (self.wait_adapter)(function) {
			let site = *body.locations.get(pc).ok_or_else(super::invalid)?;
			return Err(super::Error::refused(Refusal::Await).at(site));
		}
		if self.steps.contains(&function) || function == super::INSTANCE_METHOD {
			let site = *body.locations.get(pc).ok_or_else(super::invalid)?;
			return Err(super::Error::refused(Refusal::Yield).at(at.unwrap_or(site)));
		}
		if (function as usize) < self.count {
			// Attribute a transitive refusal to the local call that needed the proof.
			jobs.try_push((function, at, in_step))?;
		}
		Ok(())
	}
}
