//! Private, fixed-signature ArrayIter chunk kernels.
mod proof;
use super::{lower, NativeRefusal};
use crate::experimental_core::{
	arithmetic::Binary,
	array_iter::{Node, Site},
};
use cranelift_codegen::{
	control::ControlPlane,
	ir::{self, condcodes::IntCC, types::*, AbiParam, InstBuilder, MemFlagsData, Signature, Value},
	isa::CallConv,
	Context,
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use std::prelude::rust_2021::*;

pub(super) fn signature() -> Signature {
	let mut sig = Signature::new(CallConv::SystemV);
	sig.params.extend([AbiParam::new(I64); 5]);
	sig.returns.push(AbiParam::new(I64));
	sig
}
pub(crate) struct Kernel {
	bytes: Vec<u8>,
	alignment: u64,
	collect: bool,
}
impl Kernel {
	pub(crate) fn bytes(&self) -> &[u8] {
		&self.bytes
	}
	pub(super) fn alignment(&self) -> u64 {
		self.alignment
	}
	pub(super) fn collect(&self) -> bool {
		self.collect
	}
}
fn row(
	b: &mut FunctionBuilder<'_>,
	site: &Site,
	bases: [Value; 2],
	caps: Value,
	offset: i32,
	wide: bool,
) -> Value {
	let ty = if wide { F64X2 } else { F64 };
	let mem = MemFlagsData::new().with_notrap();
	let mut regs = [caps; 74];
	let mut last = caps;
	for (i, &(node, _)) in site.nodes.iter().enumerate() {
		last = match node {
			Node::X => b.ins().load(ty, mem, bases[0], offset),
			Node::Y => b.ins().load(ty, mem, bases[1], offset),
			Node::Constant(_) | Node::Capture(_) => {
				let scalar = match node {
					Node::Constant(v) => b
						.ins()
						.f64const(ir::immediates::Ieee64::with_bits(v.to_bits())),
					Node::Capture(j) => {
						b.ins()
							.load(F64, mem.with_readonly(), caps, i32::from(j) * 8)
					}
					_ => unreachable!(),
				};
				if wide {
					b.ins().splat(ty, scalar)
				} else {
					scalar
				}
			}
			Node::Neg(a) => b.ins().fneg(regs[a as usize]),
			Node::Binary(op, a, c) => {
				let (x, y) = (regs[a as usize], regs[c as usize]);
				match op {
					Binary::Add => b.ins().fadd(x, y),
					Binary::Sub => b.ins().fsub(x, y),
					Binary::Mul => b.ins().fmul(x, y),
					Binary::Div => b.ins().fdiv(x, y),
					_ => unreachable!(),
				}
			}
			Node::Stage(a) => regs[a as usize],
		};
		regs[i] = last;
	}
	last
}

fn build(site: &Site, isa: &cranelift_codegen::isa::OwnedTargetIsa) -> ir::Function {
	let mut f = ir::Function::with_name_signature(ir::UserFuncName::user(0, 0), signature());
	let mut ctx = FunctionBuilderContext::new();
	let mut b = FunctionBuilder::new(&mut f, &mut ctx);
	let entry = b.create_block();

	b.append_block_params_for_function_params(entry);
	b.switch_to_block(entry);
	let [x, y, n, caps, out] = b.block_params(entry).try_into().unwrap();
	let mem = MemFlagsData::new().with_notrap();
	let zero = b.ins().iconst(I64, 0);
	let scratch = if site.collect {
		let slot = b.create_sized_stack_slot(ir::StackSlotData::new(
			ir::StackSlotKind::ExplicitSlot,
			64,
			3,
		));
		Some(b.ins().stack_addr(I64, slot, 0))
	} else {
		None
	};
	let mut results = Vec::new();
	if !site.collect {
		let seed = b.ins().f64const(-0.0);
		let init = b.ins().splat(F64X2, seed);
		results.resize(4, init);
	}
	let step = if site.collect { 2 } else { 8 };
	let mut stop = zero;
	let groups = if site.zip && !site.collect { 2 } else { 4 };
	for copies in [groups, 1] {
		let body = b.create_block();
		let tail = b.create_block();
		let stride = step * copies;
		let start = stop;
		stop = b.ins().band_imm_s(n, -stride);
		let room = b
			.ins()
			.icmp_imm_s(IntCC::UnsignedGreaterThanOrEqual, n, stride);
		let run = if copies > 1 {
			room
		} else {
			b.ins().icmp(IntCC::UnsignedLessThan, start, stop)
		};
		let safe_start = if copies > 1 {
			zero
		} else {
			b.ins().select_spectre_guard(run, start, zero)
		};
		let bases = [x, y].map(|p| b.ins().select_spectre_guard(room, p, caps));
		let target = scratch.map(|addr| b.ins().select_spectre_guard(room, out, addr));
		let mut initial = std::vec![start.into(), safe_start.into()];
		let i = b.append_block_param(body, I64);
		let safe = b.append_block_param(body, I64);
		let mut lanes = Vec::new();
		for v in &mut results {
			initial.push((*v).into());
			lanes.push(b.append_block_param(body, F64X2));
			*v = b.append_block_param(tail, F64X2);
		}
		b.ins().brif(run, body, &initial, tail, &initial[2..]);
		b.switch_to_block(body);
		let bytes = b.ins().ishl_imm_s(safe, 3);
		let src = bases.map(|p| b.ins().iadd(p, bytes));
		let next = b.ins().iadd_imm_s(i, stride);
		let more = b.ins().icmp(IntCC::UnsignedLessThan, next, stop);
		let bounded = b.ins().select_spectre_guard(more, next, zero);
		let mut back = std::vec![next.into(), bounded.into()];
		if let Some(target) = target {
			let dst = b.ins().iadd(target, bytes);
			for j in 0..copies {
				let offset = j as i32 * 16;
				let v = row(&mut b, site, src, caps, offset, true);
				b.ins().store(mem, v, dst, offset);
			}
		} else {
			// Carry the same four lane pairs through each consecutive octet.
			for j in 0..copies {
				for (k, lane) in lanes.iter_mut().enumerate() {
					let v = row(&mut b, site, src, caps, j as i32 * 64 + k as i32 * 16, true);
					*lane = b.ins().fadd(*lane, v);
				}
			}
			for v in lanes {
				back.push(v.into());
			}
		}
		b.ins().brif(more, body, &back, tail, &back[2..]);
		b.switch_to_block(tail);
	}
	for (k, &lane) in results.iter().enumerate() {
		b.ins().store(mem, lane, out, k as i32 * 16);
	}
	// At most three complete pairs and one odd row remain in a sum.
	if !site.collect {
		let even = b.ins().band_imm_s(n, -2);
		for k in 0..3 {
			let pair = b.create_block();
			let after = b.create_block();
			let j = b.ins().iadd_imm_s(stop, k * 2);
			let take = b.ins().icmp(IntCC::UnsignedLessThan, j, even);
			let off = b.ins().ishl_imm_s(j, 3);
			let src = [x, y].map(|p| {
				let a = b.ins().iadd(p, off);
				b.ins().select_spectre_guard(take, a, caps)
			});
			b.ins().brif(take, pair, &[], after, &[]);
			b.switch_to_block(pair);
			let v = row(&mut b, site, src, caps, 0, true);
			let offset = k as i32 * 16;
			let a = b.ins().load(F64X2, mem, out, offset);
			let v = b.ins().fadd(a, v);
			b.ins().store(mem, v, out, offset);
			b.ins().jump(after, &[]);
			b.switch_to_block(after);
		}
	}
	let odd = b.create_block();
	let done = b.create_block();
	let j = b.ins().band_imm_s(n, -2);
	let take = b.ins().icmp(IntCC::UnsignedLessThan, j, n);
	let safe = b.ins().select_spectre_guard(take, j, zero);
	b.ins().brif(take, odd, &[], done, &[]);
	b.switch_to_block(odd);
	let off = b.ins().ishl_imm_s(safe, 3);
	let src = [x, y].map(|p| b.ins().iadd(p, off));
	let v = row(&mut b, site, src, caps, 0, false);
	let offset = if site.collect {
		off
	} else {
		b.ins().band_imm_s(off, 56)
	};
	let dst = b.ins().iadd(out, offset);
	let v = if site.collect {
		v
	} else {
		let a = b.ins().load(F64, mem, dst, 0);
		b.ins().fadd(a, v)
	};
	b.ins().store(mem, v, dst, 0);
	b.ins().jump(done, &[]);
	b.switch_to_block(done);
	b.ins().return_(&[n]);
	b.seal_all_blocks();
	b.finalize(isa.frontend_config());
	f
}

// E-graph extraction can sink cheap entry expressions into the loop.
// Move only pure operations already dominated by entry values.
fn hoist(f: &mut ir::Function) -> Option<()> {
	use ir::{Opcode as O, ValueDef};
	let entry = f.layout.entry_block()?;

	let caps = f.dfg.block_params(entry)[3];
	let [entry, wide, between, rest]: [_; 4] = f
		.layout
		.blocks()
		.take(4)
		.collect::<Vec<_>>()
		.try_into()
		.ok()?;
	for (pre, body) in [(entry, wide), (between, rest)] {
		let end = f.layout.last_inst(pre)?;
		// A collect store separates the optimizer's copies of each
		// immutable capture. Share one load and splat per capture.
		let mut loads = std::collections::HashMap::new();
		let mut splats = std::collections::HashMap::new();
		let mut same = std::collections::HashMap::new();
		for inst in f.layout.block_insts(body).collect::<Vec<_>>() {
			for v in f.dfg.inst_args_mut(inst) {
				if let Some(&old) = same.get(v) {
					*v = old;
				}
			}
			// The dedicated capture frame is initialized even on a short prefix.
			let capture = matches!(f.dfg.insts[inst], ir::InstructionData::Load {arg, flags, ..} if arg == caps && f.dfg.mem_flags[flags].readonly());
			if (capture
				|| matches!(
					f.dfg.insts[inst].opcode(),
					O::Iconst
						| O::Band
						| O::Icmp
						| O::SelectSpectreGuard
						| O::Vconst
						| O::Splat
						| O::StackAddr
				))
				&& f.dfg
					.inst_args(inst)
					.iter()
					.all(|&v| match f.dfg.value_def(v) {
						ValueDef::Param(b, _) => b == entry,
						ValueDef::Result(d, _) => {
							matches!(f.layout.inst_block(d),Some(b) if b==entry || b==pre)
						}
						_ => false,
					}) {
				let first = match f.dfg.insts[inst] {
					ir::InstructionData::Load { offset, .. } if capture => {
						Some(loads.entry(i32::from(offset)).or_insert(inst))
					}
					ir::InstructionData::Unary {
						opcode: O::Splat,
						arg,
					} => Some(splats.entry(arg).or_insert(inst)),
					_ => None,
				};
				if let Some(&mut old) = first {
					if old != inst {
						same.insert(f.dfg.first_result(inst), f.dfg.first_result(old));
						// Keep the definition available to uses in successor blocks.
					}
				}
				f.layout.remove_inst(inst);
				f.layout.insert_inst(inst, end);
			}
		}
	}
	Some(())
}

// Schedule one pair at a time. E-graph extraction otherwise keeps
// every input in a wide group live until the first lane update.
// The reduction body has no stores. Keep the recurrence edges intact.
fn schedule_sum(f: &mut ir::Function, zipped: bool) -> Option<()> {
	use ir::ValueDef;
	let body = f.layout.blocks().nth(1)?;
	let end = f.layout.last_inst(body)?;
	let ir::InstructionData::Brif {
		blocks: [back, _], ..
	} = f.dfg.insts[end]
	else {
		return None;
	};
	let mut storage = [[None; 4]; 4];
	let lanes = &mut storage[..if zipped { 2 } else { 4 }];
	for (k, arg) in back.args(&f.dfg.value_lists).skip(2).enumerate() {
		let mut v = arg.as_value()?;
		for round in lanes.iter_mut().rev() {
			let ValueDef::Result(inst, _) = f.dfg.value_def(v) else {
				return None;
			};
			if f.dfg.insts[inst].opcode() != ir::Opcode::Fadd {
				return None;
			}
			*round.get_mut(k)? = Some(v);
			v = f.dfg.inst_args(inst)[0];
		}
	}
	let mut seen = std::collections::HashSet::new();
	let mut order = Vec::new();
	for root in lanes.iter().flatten().copied() {
		let mut stack = std::vec![(root?, false)];
		while let Some((v, expanded)) = stack.pop() {
			let ValueDef::Result(inst, _) = f.dfg.value_def(v) else {
				continue;
			};
			if expanded {
				order.push(inst);
			} else if f.layout.inst_block(inst) == Some(body) && seen.insert(inst) {
				stack.push((v, true));
				stack.extend(f.dfg.inst_args(inst).iter().rev().map(|&a| (a, false)));
			}
		}
	}
	for inst in order {
		f.layout.remove_inst(inst);
		f.layout.insert_inst(inst, end);
	}
	Some(())
}

fn generate(site: &Site) -> Result<(Kernel, String, String, String), NativeRefusal> {
	if site.predicate().is_some() {
		return Err(NativeRefusal::Shape);
	}
	let isa = lower::shared_isa()?;
	let f = build(site, &isa);
	cranelift_codegen::verify_function(&f, &*isa)
		.map_err(|e| NativeRefusal::Verifier(e.to_string()))?;
	let pre = f.display().to_string();
	proof::check(&f, site).ok_or_else(|| NativeRefusal::Codegen(std::format!("pre {pre}")))?;
	let mut ctx = Context::for_function(f);
	let mut control = ControlPlane::default();
	ctx.optimize(&*isa, &mut control)
		.map_err(|e| NativeRefusal::Codegen(std::format!("{e:?}")))?;
	hoist(&mut ctx.func).ok_or(NativeRefusal::Shape)?;
	if !site.collect {
		schedule_sum(&mut ctx.func, site.zip).ok_or(NativeRefusal::Shape)?;
	}
	cranelift_codegen::verify_function(&ctx.func, &*isa)
		.map_err(|e| NativeRefusal::Verifier(e.to_string()))?;
	let post = ctx.func.display().to_string();
	proof::check(&ctx.func, site)
		.ok_or_else(|| NativeRefusal::Codegen(std::format!("post {post}")))?;
	let code = isa
		.compile_function(
			&ctx.func,
			&ctx.domtree,
			&mut Default::default(),
			true,
			&mut control,
		)
		.map_err(|e| NativeRefusal::Codegen(std::format!("{e:?}")))?
		.apply_params(&ctx.func.params);
	let vcode = code.vcode.as_deref().ok_or(NativeRefusal::Shape)?;
	let division = site
		.nodes
		.iter()
		.any(|(n, _)| matches!(n, Node::Binary(Binary::Div, _, _)));
	let report =
		super::audit::iterator_machine(&code, vcode, division).map_err(NativeRefusal::Audit)?;
	if report.stack > 4096
		|| vcode.lines().any(|l| {
			let Some(amount) = l
				.trim()
				.strip_prefix("subq $")
				.and_then(|s| s.strip_suffix(", %rsp"))
			else {
				return false;
			};
			usize::from_str_radix(amount.trim_start_matches("0x"), 16).map_or(true, |v| v > 4096)
		}) {
		return Err(NativeRefusal::Shape);
	}
	if code.code_buffer().len() > super::MAX_REGION_CODE_BYTES {
		return Err(NativeRefusal::Shape);
	}
	Ok((
		Kernel {
			bytes: code.code_buffer().to_vec(),
			alignment: u64::from(code.buffer.alignment),
			collect: site.collect,
		},
		pre,
		post,
		vcode.to_string(),
	))
}

pub(crate) fn compile(site: &Site) -> Result<Kernel, NativeRefusal> {
	generate(site).map(|v| v.0)
}
#[cfg(test)]
pub(crate) fn capture(s: &Site, dir: &std::path::Path) {
	let (kernel, pre, post, vcode) = generate(s).unwrap();
	for (ext, data) in [
		("clif", pre.as_bytes()),
		("opt.clif", post.as_bytes()),
		("vcode", vcode.as_bytes()),
		("bin", kernel.bytes()),
	] {
		std::fs::write(dir.with_extension(ext), data).unwrap();
	}
	use cranelift_codegen::cursor::{Cursor, FuncCursor};
	use ir::Opcode;
	let isa = lower::shared_isa().unwrap();
	let original = build(s, &isa);
	let blocks = original.layout.blocks().collect::<Vec<_>>();
	let body = blocks[1];
	let at = original.layout.last_inst(body).unwrap();
	let entry = original.dfg.block_params(blocks[0]);
	let mut call = original.clone();
	let sig = call.import_signature(Signature::new(CallConv::SystemV));
	FuncCursor::new(&mut call)
		.at_inst(at)
		.ins()
		.call_indirect(sig, entry[0], &[]);
	let mut temp = original.clone();
	let slot = temp.create_sized_stack_slot(ir::StackSlotData::new(
		ir::StackSlotKind::ExplicitSlot,
		16,
		3,
	));
	let mut cursor = FuncCursor::new(&mut temp).at_inst(at);
	let zero = cursor.ins().f64const(0.);
	cursor.ins().stack_store(I64, zero, slot, 0);
	cursor.ins().stack_load(I64, F64, slot, 0);
	let mut tail = original.clone();
	let guard = original
		.layout
		.block_insts(blocks[blocks.len() - 3])
		.find(|&i| original.dfg.insts[i].opcode() == Opcode::Icmp)
		.unwrap();
	let n = FuncCursor::new(&mut tail)
		.at_inst(guard)
		.ins()
		.iadd_imm_s(entry[2], 1);
	tail.dfg.inst_args_mut(guard)[1] = n;
	for plant in [call, temp, tail] {
		cranelift_codegen::verify_function(&plant, &*isa).unwrap();
		assert!(proof::check(&plant, s).is_none());
	}
	if !s.collect {
		let mut lane = original.clone();
		let store = original
			.layout
			.block_insts(blocks[4])
			.find(|&i| original.dfg.insts[i].opcode() == Opcode::Store)
			.unwrap();
		lane.dfg.inst_args_mut(store)[0] = original.dfg.block_params(blocks[4])[1];
		cranelift_codegen::verify_function(&lane, &*isa).unwrap();
		assert!(proof::check(&lane, s).is_none());
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn iterator_listing() {
		use crate::experimental_core::error::Location;
		let at = Location {
			source: 0,
			revision: 0,
			start: 0,
			end: 1,
		};
		for collect in [true, false] {
			let mut site = Site {
				start: 0,
				pc: 0,
				collect,
				zip: true,
				ops: 2,
				captures: 0,
				nodes: crate::alloc::Vec::new(),
			};
			for node in [
				Node::X,
				Node::Y,
				Node::Binary(Binary::Mul, 0, 1),
				Node::Binary(Binary::Add, 2, 0),
				Node::Stage(3),
			] {
				site.nodes.try_push((node, at)).unwrap();
			}
			let (_, pre, post, vcode) = generate(&site).unwrap();
			std::println!("{pre}\n{post}\n{vcode}");
		}
	}
}
