//! Seal the only ingress to a generator step after all script bodies exist.
use super::super::error::{Location, Refusal, Result};
use super::{CompileTransaction, Function, Op};
use crate::alloc::Vec;
use crate::Hash;

pub(super) struct Drive {
	owner: Hash,
	step: u32,
	header: u32,
	end: u32,
	at: Location,
}

type Entry = (Hash, Option<Function>, Option<Location>);

impl CompileTransaction {
	pub(in crate::experimental_core) fn generator_drive(
		&mut self,
		owner: Hash,
		step: u32,
		header: u32,
		end: u32,
		at: Location,
	) -> Result<()> {
		self.generator_drives.try_push(Drive {
			owner,
			step,
			header,
			end,
			at,
		})?;
		Ok(())
	}

	pub(in crate::experimental_core) fn seal_generators(
		&self,
		entries: &[Entry],
		uses: &[Hash],
		internal: &mut Vec<u32>,
	) -> Result<()> {
		if self.generators.is_empty() && self.generator_drives.is_empty() {
			return Ok(());
		}
		let mut steps = crate::alloc::HashSet::new();
		let mut jobs = Vec::new();
		for &(id, hash, at) in &self.generators {
			let loops = self
				.generator_drives
				.iter()
				.filter(|d| d.step == id)
				.count();
			if loops == 0
				|| hash == Hash::type_hash(["main"])
				|| loops != uses.iter().filter(|&&used| used == hash).count()
			{
				return Err(super::Error::refused(Refusal::Yield).at(at));
			}
			internal.try_push(id)?;
			steps.try_insert(id)?;
			jobs.try_push(id)?;
		}
		let mut seen = crate::alloc::HashSet::new();
		for drive in &self.generator_drives {
			let body = entries
				.iter()
				.find(|e| e.0 == drive.owner)
				.and_then(|e| e.1.as_ref())
				.ok_or_else(super::invalid)?;
			if !steps.contains(&drive.step) {
				return Err(super::Error::refused(Refusal::Yield).at(drive.at));
			}
			// From the first yield until the body ends, another generator
			// cannot be driven, even through an indirect helper or recursion.
			for pc in drive.header + 1..drive.end {
				inspect(body, pc as usize, entries.len(), &steps, &mut jobs)?;
			}
		}
		while let Some(id) = jobs.pop() {
			if !seen.try_insert(id)? {
				continue;
			}
			let body = entries
				.get(id as usize)
				.and_then(|e| e.1.as_ref())
				.ok_or_else(super::invalid)?;
			for pc in 0..body.len() {
				inspect(body, pc, entries.len(), &steps, &mut jobs)?;
			}
		}
		Ok(())
	}
}

fn inspect(
	body: &Function,
	pc: usize,
	count: usize,
	steps: &crate::alloc::HashSet<u32>,
	jobs: &mut Vec<u32>,
) -> Result<()> {
	match body.operation(pc)? {
		Op::CallValue { .. }
		| Op::Call {
			function: super::INSTANCE_METHOD,
			..
		} => (),
		Op::Call { function, .. } if steps.contains(&function) => (),
		Op::Call { function, .. } if (function as usize) < count => {
			jobs.try_push(function)?;
			return Ok(());
		}
		_ => return Ok(()),
	}
	Err(super::Error::refused(Refusal::Yield)
		.at(*body.locations.get(pc).ok_or_else(super::invalid)?))
}
