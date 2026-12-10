//! Recognize a length consumed by a signed loop bound. Only the checked
//! collection view can supply this value; an arbitrary U64 is never unboxed.
use super::super::value::Type;
use super::*;
use core::cell::Cell;

#[derive(Default)]
pub(super) struct Attempts {
	pub transfers: Cell<usize>,
	pub length: Cell<Option<Condition>>,
}

#[derive(Clone, Copy)]
pub(super) struct Condition {
	pub pc: u32,
	pub owner: u32,
	pub out: u32,
	pub storage: pair::Storage,
	cast: Option<u32>,
	consume: u32,
}

impl Condition {
	pub fn project(self, pc: u32, op: Op) -> Option<Op> {
		if pc == self.pc {
			return Some(Op::Len {
				out: self.out,
				value: self.owner,
			});
		}
		if Some(pc) == self.cast {
			if let Op::Cast { out, value, .. } = op {
				return Some(Op::Copy { out, value });
			}
		}
		None
	}
}

impl FunctionContext<'_, '_> {
	pub(super) fn condition_length(
		&self,
		body: &[u32],
		header: u32,
		pc: u32,
		out: u32,
		owner: u32,
		packed: bool,
	) -> Result<Option<Condition>, Error> {
		let f = self.f;
		if owner == out {
			return Ok(None);
		}
		let mut at = pc + 1;
		let mut bound = out;
		let mut cast = None;

		// Every instruction through the branch belongs to the natural loop and
		// can only be reached by falling through the matched sequence.
		let single = |at: u32| {
			body.binary_search(&at).is_ok()
				&& at != header
				&& self.preds(at).iter().all(|&(_, from)| from == at - 1)
		};
		if !single(at) {
			return Ok(None);
		}
		if let Op::Cast {
			out: dest,
			value,
			tag: Type::I64,
		} = f.operation(at as usize)?
		{
			if value != out || dest == out || dest == owner {
				return Ok(None);
			}
			bound = dest;
			cast = Some(at);
			at += 1;
			if !single(at) {
				return Ok(None);
			}
			if matches!(f.operation(at as usize)?, Op::Release { value } if value == out) {
				at += 1;
			}
		}
		if !single(at) {
			return Ok(None);
		}
		let Op::Binary {
			out: flag,
			op: Binary::Lt,
			lhs,
			rhs,
		} = f.operation(at as usize)?
		else {
			return Ok(None);
		};
		if rhs != bound || lhs == out || lhs == bound || flag == out || flag == owner {
			return Ok(None);
		}
		let consume = cast.unwrap_or(at);
		at += 1;
		while single(at) {
			let Op::Release { value } = f.operation(at as usize)? else {
				break;
			};
			if value == flag {
				return Ok(None);
			}

			at += 1;
		}
		if !single(at)
			|| !matches!(f.operation(at as usize)?, Op::Branch { condition, .. } if condition == flag)
		{
			return Ok(None);
		}
		// The condition starts at a back-edge target, optionally with straight-line
		// copies of the signed operand before the length. A comparison in an
		// unrelated if inside the loop is not a loop bound.
		let mut start = pc;
		while !self
			.preds(start)
			.iter()
			.any(|&(_, q)| q >= at && body.binary_search(&q).is_ok())
		{
			if start == 0
				|| !single(start)
				|| !matches!(f.operation(start as usize - 1)?, Op::Copy { .. })
			{
				return Ok(None);
			}
			start -= 1;
		}
		let mut indexed = false;
		let mut other = None;
		for &q in body {
			if q == pc {
				continue;
			}
			let mut op = f.operation(q as usize)?;
			if packed {
				if let Some(read) = packed_read(f, op)? {
					op = read;
				} else if matches!(op, Op::Get { .. }) {
					return Ok(None);
				}
			}
			match op {
				Op::Get { value, .. } if value == owner => indexed = true,
				Op::Get { value, .. } if other.is_none_or(|s| s == value) => other = Some(value),
				Op::Get { .. }
				| Op::Set { .. }
				| Op::Push { .. }
				| Op::Call { .. }
				| Op::IterNext { .. } => return Ok(None),
				_ => (),
			}
		}
		if packed
			&& other.is_some()
			&& !matches!(
				packed_kind_hint(self, pc, owner)?,
				Some(Scalar::I64 | Scalar::F64)
			) {
			return Ok(None);
		}
		Ok(indexed.then_some(Condition {
			pc,
			owner,
			out,
			storage: if packed {
				pair::Storage::Packed
			} else if other.is_some() {
				pair::Storage::Tagged
			} else {
				pair::Storage::Snapshot
			},
			cast,
			consume,
		}))
	}
}

// Provenance of the length temporary on each incoming edge. The frame's
// original value is preserved by the ordinary written mask. Only a written
// length needs U64 reconstruction; other writes keep their normal tags.
const ORIGINAL: u32 = 1;
const RAW: u32 = 2;
const OTHER: u32 = 4;
const RELEASED: u32 = 8;

pub(super) struct LengthFlow<'b> {
	incoming: BVec<'b, u32>,
	pub(super) local: u8,
}

pub(super) enum ExitLength {
	Scalar,
	Raw(u8),
	Joined(u8),
}

impl Condition {
	pub(super) fn splits_exits(self, collection: Collection) -> bool {
		self.cast.is_none()
			&& collection.storage == pair::Storage::Snapshot
			&& collection.ty == Scalar::Bool
			&& collection.slot == self.owner
			&& collection.second.is_none()
			&& !collection.writes
			&& !collection.iteration
	}

	fn after(self, pc: u32, op: Op, before: u32) -> u32 {
		if pc == self.pc {
			RAW
		} else if self.storage == pair::Storage::Tagged
			&& matches!(op, Op::Release { value } if value == self.out)
		{
			RELEASED
		} else if write(op) == Some(self.out) || matches!(op, Op::Get {out,..} if out == self.out) {
			OTHER
		} else {
			before
		}
	}

	pub fn flow<'b>(
		self,
		cx: &FunctionContext<'_, 'b>,
		body: &[u32],
		ops: &[Op],
		slots: &[u32],
		header: usize,
		transfers: &Cell<usize>,
	) -> Result<Result<LengthFlow<'b>, RegionRefusal>, Stop> {
		let mut incoming = BVec::new(cx.budget);
		let limit = cutoff(cx.factor, body.len(), slots.len());
		incoming.resize(body.len(), 0u32)?;
		incoming[header] = ORIGINAL;
		loop {
			let mut changed = false;
			for (i, &op) in ops.iter().enumerate() {
				let before = incoming[i];
				if before == 0 {
					continue;
				}
				if transfers.get() >= limit {
					return Ok(Err(RegionRefusal::Steps));
				}
				transfers.set(transfers.get() + 1);
				cx.max_transfers
					.set(cx.max_transfers.get().max(transfers.get()));
				let after = self.after(body[i], op, before);
				for q in successors(cx.f, body[i] as usize)?.into_iter().flatten() {
					if let Some(j) = index_of(body, q) {
						let joined = incoming[j] | after;
						changed |= joined != incoming[j];
						incoming[j] = joined;
					}
				}
			}
			if !changed {
				break;
			}
		}
		for (i, &op) in ops.iter().enumerate() {
			if body[i] == self.consume || incoming[i] & RAW == 0 {
				continue;
			}
			if reads(op, Scalar::I64)
				.iter()
				.flatten()
				.any(|&(s, _)| s == self.out)
				|| copy_source(op) == Some(self.out)
			{
				return Ok(Err(RegionRefusal::Type { pc: body[i] }));
			}
		}
		let local = slots.binary_search(&self.out).map_err(|_| invalid())? as u8;
		Ok(Ok(LengthFlow { incoming, local }))
	}

	pub fn exit(
		self,
		flow: &LengthFlow<'_>,
		i: usize,
		pc: u32,
		op: Op,
		status: Status,
	) -> ExitLength {
		let before = flow.incoming[i];
		let state = if status == Status::Continue {
			self.after(pc, op, before)
		} else {
			before
		};
		if state & RAW == 0 {
			ExitLength::Scalar
		} else if state & OTHER == 0 {
			// At a tagged pair exit the dynamic unit bit distinguishes a released
			// length temporary from a raw U64. Other numeric writes still refuse.
			ExitLength::Raw(flow.local)
		} else {
			ExitLength::Joined(flow.local)
		}
	}
}

/// Split only the graph of an admitted bare Boolean snapshot. Each copy of a
/// node has a known length provenance before executing it. No flag crosses the
/// native boundary: both paths use ordinary nodes and static exit descriptors.
#[inline(never)]
pub(super) fn split_paths<'b>(
	budget: &'b budget::Budget,
	nodes: &[Node],
	header: u32,
	local: u32,
	length_exits: &[(u32, u32)],
) -> Result<Result<BVec<'b, Node>, RegionRefusal>, Stop> {
	let capacity = nodes.len() * 2;
	if capacity > MAX_REGION_NODES {
		return Ok(Err(RegionRefusal::Size));
	}
	let mut ids = BVec::new(budget);
	ids.resize(capacity, None)?;
	let mut states = BVec::new(budget);
	let mut expanded = BVec::new(budget);
	let mut add = |states: &mut BVec<'_, usize>, node: u32, raw: bool| -> Result<u32, Stop> {
		let key = node as usize * 2 + usize::from(raw);
		let entry = ids.get_mut(key).ok_or_else(invalid)?;
		if let Some(id) = *entry {
			return Ok(id);
		}
		let id = states.len() as u32;
		states.push(key)?;
		*entry = Some(id);
		Ok(id)
	};
	add(&mut states, header, false)?;

	let exit = |id: u32, raw: bool| {
		if !raw {
			return id;
		}
		length_exits
			.binary_search_by_key(&id, |&(scalar, _)| scalar)
			.map_or(id, |i| length_exits[i].1)
	};

	while let Some(&key) = states.get(expanded.len()) {
		let mut node = nodes[key / 2];
		let raw = key % 2 != 0;
		let mut target = |target, raw| -> Result<Target, Stop> {
			match target {
				Target::Node(node) => Ok(Target::Node(add(&mut states, node, raw)?)),
				Target::Exit(id) => Ok(Target::Exit(exit(id, raw))),
			}
		};
		node.charged = node.charged.map(|id| exit(id, raw));
		let after = match &mut node.op {
			NodeOp::Length { out } if *out == local => true,
			NodeOp::Get { out, retry, .. } => {
				*retry = exit(*retry, raw);
				raw && *out != local
			}
			NodeOp::Arith { out, retry, .. } | NodeOp::Neg { out, retry, .. } => {
				*retry = retry.map(|id| exit(id, raw));
				raw && *out != local
			}
			NodeOp::Literal { out, .. }
			| NodeOp::Copy { out, .. }
			| NodeOp::Float { out, .. }
			| NodeOp::Compare { out, .. } => raw && *out != local,
			NodeOp::Branch { yes, no, .. } => {
				*yes = target(*yes, raw)?;
				*no = target(*no, raw)?;
				raw
			}
			NodeOp::Jump { target: next } => {
				*next = target(*next, raw)?;
				raw
			}
			_ => return Ok(Err(RegionRefusal::Op { pc: node.pc })),
		};
		node.next = node.next.map(|next| target(next, after)).transpose()?;
		expanded.push(node)?;
	}
	Ok(Ok(expanded))
}
