//! Admission and exit proof for the first staged packed write. The checked bytecode
//! remains the authority on charges, diagnostics and fallback.
use super::*;

mod carried;
mod fill;

/// The admitted loop increments one fixed index and stores one element per iteration.
/// Only the header and store are charged, plus the next instruction in the test fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WritePair {
	pub(crate) index: u32,
	pub(crate) limit: u32,
	store: u32,
	after_store_charge: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
	Entry,
	Unit,
	One,
	Coefficient,
	Destination,
	Source,
	Product,
	Sum,
}

impl budget::AnalysisPod for Origin {}

/// Project only the certified three-argument store. Its output local is already unit
/// and must be proven still unit by admission.
pub(super) fn packed_store(f: &Function, op: Op) -> Result<Option<(Op, u32)>, Error> {
	let Op::Call {
		out,
		function: code::ARRAY_SET,
		args_start,
		args_len,
	} = op
	else {
		return Ok(None);
	};
	let &[value, index, new] = call_args(f, args_start, args_len)? else {
		return Err(invalid());
	};
	Ok(Some((Op::Set { value, index, new }, out)))
}

impl FunctionContext<'_, '_> {
	#[cold]
	#[inline(never)]
	pub(super) fn prove_write_pair(
		&self,
		body: &[u32],
		header: u32,
		store_pc: u32,
		destination: u32,
		source: u32,
		reads_destination: bool,
	) -> Result<Option<WritePair>, Stop> {
		let Some((proof, back, test)) =
			self.write_header(body, header, store_pc, destination, [source])?
		else {
			return Ok(None);
		};
		let f = self.f;
		let op = |pc| f.operation(pc as usize);
		let charged = |pc| f.instructions()[pc as usize].is_charged();
		let index = proof.index;
		let fixed = [destination, source, index, proof.limit];
		let after_store_charge = proof.after_store_charge;
		if !reads_destination {
			return carried::prove(self, header, back, test, destination, [source], proof);
		}

		let mut facts = BVec::with_capacity(self.budget, f.slots as usize)?;
		for _ in 0..f.slots {
			facts.push(Origin::Entry)?;
		}
		let mut reads = [false; 2];
		let mut advanced = false;
		for pc in header + 1..=back {
			if charged(pc) && pc != store_pc && !(after_store_charge && pc == store_pc + 1) {
				return Ok(None);
			}
			let raw = op(pc)?;
			let get = |slot| facts[slot as usize];
			let (out, origin) = match raw {
				Op::Branch { .. } if pc == header + 1 => continue,
				Op::Jump { .. } if pc == back => break,
				Op::Literal {
					out,
					value: Value::I64(1),
				} => (out, Origin::One),
				Op::Literal {
					out,
					value: Value::F64(_),
				} if pc < store_pc => (out, Origin::Coefficient),
				Op::Literal {
					out,
					value: Value::Unit,
				}
				| Op::Release { value: out } => (out, Origin::Unit),
				Op::Binary {
					out,
					op: Binary::Mul,
					lhs,
					rhs,
				} if pc < store_pc => {
					let coefficient = get(lhs) == Origin::Coefficient
						|| (get(lhs) == Origin::Entry
							&& self.static_at(header).and_then(|at| at.get(lhs as usize))
								== Some(&Ty::F64)
							&& lhs != test
							&& !(header + 2..back).any(|at| {
								// Invalid operations also disqualify the entry coefficient.
								op(at).map_or(true, |op| write(op) == Some(lhs))
							}));
					if !coefficient || get(rhs) != Origin::Source {
						return Ok(None);
					}
					(out, Origin::Product)
				}
				Op::Binary {
					out,
					op: Binary::Add,
					lhs,
					rhs,
				} if pc < store_pc
					&& get(lhs) == Origin::Destination
					&& get(rhs) == Origin::Product =>
				{
					(out, Origin::Sum)
				}
				Op::Binary {
					out,
					op: Binary::Add,
					lhs,
					rhs,
				}
				| Op::AssignBinary {
					out,
					op: Binary::Add,
					lhs,
					rhs,
				} if pc > store_pc
					&& !advanced
					&& out == index
					&& lhs == index
					&& get(rhs) == Origin::One =>
				{
					advanced = true;
					continue;
				}
				Op::Call { .. } if pc == store_pc => {
					let Some((
						Op::Set {
							value,
							index: at,
							new,
						},
						out,
					)) = packed_store(f, raw)?
					else {
						return Ok(None);
					};
					if value != destination
						|| at != index
						|| get(new) != Origin::Sum
						|| get(out) != Origin::Unit
					{
						return Ok(None);
					}
					(out, Origin::Unit)
				}
				Op::Call { .. } if pc < store_pc => {
					let Some(Op::Get {
						out,
						value,
						index: at,
					}) = packed_read(f, raw)?
					else {
						return Ok(None);
					};
					let ordinal = usize::from(value != destination);
					if at != index || (value != destination && value != source) || reads[ordinal] {
						return Ok(None);
					}
					reads[ordinal] = true;
					(
						out,
						if ordinal == 0 {
							Origin::Destination
						} else {
							Origin::Source
						},
					)
				}
				_ => return Ok(None),
			};
			if fixed.contains(&out) {
				return Ok(None);
			}
			facts[out as usize] = origin;
		}
		Ok((advanced && reads == [true; 2]).then_some(proof))
	}

	#[cold]
	#[inline(never)]
	pub(super) fn prove_write_three(
		&self,
		body: &[u32],
		header: u32,
		store_pc: u32,
		destination: u32,
		sources: [u32; 2],
	) -> Result<Option<Collection>, Stop> {
		let Some((proof, back, test)) =
			self.write_header(body, header, store_pc, destination, sources)?
		else {
			return Ok(None);
		};
		let Some(proof) = carried::prove(self, header, back, test, destination, sources, proof)?
		else {
			return Ok(None);
		};
		let [first, source] = sources;
		Ok(Some(Collection {
			storage: pair::Storage::Packed,
			slot: destination,
			second: Some(first),
			access: CollectionAccess::WriteThree { source, proof },
			iteration: false,
			ty: Scalar::F64,
			writes: true,
			scratch_bytes: cache::MAX_TRANSIENT_ANALYSIS_BYTES,
		}))
	}

	#[inline(always)]
	fn write_header<const N: usize>(
		&self,
		body: &[u32],
		header: u32,
		store_pc: u32,
		destination: u32,
		sources: [u32; N],
	) -> Result<Option<(WritePair, u32, u32)>, Stop> {
		let f = self.f;
		let op = |pc| f.operation(pc as usize);
		let charged = |pc| f.instructions()[pc as usize].is_charged();
		let Some(&back) = body.last() else {
			return Ok(None);
		};
		if body.first() != Some(&header)
			|| body.len() != (back - header + 1) as usize
			|| !(header + 2..back).contains(&store_pc)
			|| !matches!(op(back)?, Op::Jump { target } if target == header)
			|| !charged(store_pc)
		{
			return Ok(None);
		}
		let Op::Binary {
			out: test,
			op: Binary::Lt,
			lhs: index,
			rhs: limit,
		} = op(header)?
		else {
			return Ok(None);
		};
		if !matches!(op(header + 1)?, Op::Branch { condition, yes, no }
			if condition == test && yes == header + 2 && no == back + 1)
		{
			return Ok(None);
		}
		let mut entry = self
			.preds(header)
			.iter()
			.filter(|&&(_, pc)| self.reachable[pc as usize] && pc != back);
		let Some(&(_, before)) = entry.next() else {
			return Ok(None);
		};
		if entry.next().is_some()
			|| before + 1 != header
			|| !matches!(op(before)?, Op::Literal {out, value: Value::I64(0)} if out == index)
			|| packed_kind_hint(self, header, destination)? != Some(Scalar::F64)
		{
			return Ok(None);
		}
		let fixed = [destination, index, limit];
		if fixed.contains(&test)
			|| fixed
				.iter()
				.enumerate()
				.any(|(i, slot)| fixed[..i].contains(slot))
		{
			return Ok(None);
		}
		for (i, &slot) in sources.iter().enumerate() {
			if slot == test
				|| fixed.contains(&slot)
				|| sources[..i].contains(&slot)
				|| packed_kind_hint(self, header, slot)? != Some(Scalar::F64)
			{
				return Ok(None);
			}
		}

		let after_store_charge = cfg!(test) && charged(store_pc + 1);
		let proof = WritePair {
			index,
			limit,
			store: store_pc,
			after_store_charge,
		};
		Ok(Some((proof, back, test)))
	}
}

impl WritePair {
	pub(super) fn charges(self, iterations: usize) -> Option<u64> {
		u64::try_from(iterations)
			.ok()?
			.checked_mul(2 + u64::from(self.after_store_charge))
	}

	/// A fill may retry an integer fault in the straight-line RHS before its store.
	pub(super) fn fill_retry(
		self,
		region: &Region,
		limit: usize,
		row: i64,
		count: i64,
		offered: u64,
		record: &abi::ExitRecord,
	) -> Option<usize> {
		let row = usize::try_from(row).ok()?;
		let count = usize::try_from(count).ok()?;
		let spent = offered.checked_sub(record.fuel)?;
		let exit = region.exits.get(record.exit as usize)?;
		if row >= limit
			|| count != row
			|| spent != self.charges(row)?.checked_add(1)?
			|| exit.status != Status::Retry
			|| exit.pc != record.pc
			|| exit.restore
			|| !(region.header + 2..self.store).contains(&exit.pc)
		{
			return None;
		}
		// Admission gives only uncharged integer RHS faults a Retry in this
		// interval. The production cache retains the sealed exits after
		// releasing the analysis nodes.
		Some(count)
	}

	/// Validate native progress independently against the exact number of bytecode charges.
	/// Runtime entry proves all logical accesses in range and the increment cannot overflow.
	pub(super) fn prefix(
		self,
		header: u32,
		limit: usize,
		index: i64,
		count: i64,
		initial_fuel: u64,
		exit: &abi::ExitRecord,
	) -> Option<usize> {
		let j = usize::try_from(index).ok()?;
		let count = usize::try_from(count).ok()?;
		let spent = initial_fuel.checked_sub(exit.fuel)?;
		let iterations = self.charges(j)?;
		let (want_count, want_spent) = match Status::from_u32(exit.status)? {
			Status::Fuel if exit.pc == header && j <= limit => (j, iterations),
			Status::Fuel if exit.pc == self.store && j < limit => (j, iterations.checked_add(1)?),
			Status::Fuel if self.after_store_charge && exit.pc == self.store + 1 && j < limit => {
				(j.checked_add(1)?, iterations.checked_add(2)?)
			}
			Status::Continue if j == limit => (j, iterations.checked_add(1)?),
			_ => return None,
		};
		(count == want_count && spent == want_spent).then_some(count)
	}
}
