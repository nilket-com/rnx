//! Mutations are confined to disposable IR. Never lower or execute a plant.
use super::*;
use crate::experimental_native::lower;
use cranelift_codegen::{
	cursor::{Cursor, FuncCursor},
	ir::InstBuilder,
};

std::thread_local! {
	static SKIP: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

pub(super) fn withhold() -> bool {
	let n = SKIP.get();
	SKIP.set(n.saturating_sub(1));
	n == 1
}

pub(in crate::experimental_native) fn exercise(name: &str, r: &Region) {
	let isa = lower::shared_isa().unwrap();
	let mut ctx = cranelift_codegen::Context::for_function(lower::build(r, &isa).unwrap());
	for optimized in [false, true] {
		if optimized {
			ctx.optimize(&*isa, &mut Default::default()).unwrap();
		}
		mutate(r, &ctx.func, optimized, name);
		if matches!(name, "one" | "two") {
			SKIP.set(if optimized { 2 } else { 1 });
			let compiled = lower::compile(r, 0);
			assert_eq!(SKIP.get(), 0);
			if r.writes_pair() {
				assert!(compiled.is_err());
			} else {
				let c = compiled.unwrap();
				assert!(!c.live_destination && !c.independent);
			}
		}
	}
}

fn mutate(r: &Region, f: &Function, optimized: bool, name: &str) {
	let mut p = Proof::derive(r).unwrap();
	let arity = p.arity;
	assert!(p.accepts(f, r));
	let entry = f.layout.entry_block().unwrap();
	let params = f.dfg.block_params(entry);
	let resolve = |v| f.dfg.resolve_aliases(v);
	let insts: Vec<_> = f
		.layout
		.blocks()
		.flat_map(|b| f.layout.block_insts(b))
		.collect();
	let by_op = |op| {
		insts
			.iter()
			.copied()
			.filter(move |&i| f.dfg.insts[i].opcode() == op)
	};
	let array = |v| !params[..2].contains(&resolve(v));
	let loads: Vec<_> = by_op(Opcode::Load)
		.filter(|&i| array(f.dfg.inst_args(i)[0]))
		.collect();
	let store = by_op(Opcode::Store)
		.find(|&i| array(f.dfg.inst_args(i)[1]))
		.unwrap();
	let mut reject = |label: &str, change: &dyn Fn(&mut Function)| {
		let mut m = f.clone();
		change(&mut m);
		assert!(!p.accepts(&m, r), "{name} optimized={optimized} {label}");
	};
	for op in [Opcode::Fadd, Opcode::Fmul, Opcode::Fsub, Opcode::Fdiv] {
		for i in by_op(op) {
			let [a, b] = f.dfg.inst_args(i) else {
				unreachable!()
			};
			if name == "repeat" && op == Opcode::Fmul {
				let mut m = f.clone();
				m.dfg.inst_args_mut(i).swap(0, 1);
				assert!(Proof::derive(r).unwrap().accepts(&m, r));
			} else if resolve(*a) != resolve(*b) {
				reject("ordered operands", &|m| m.dfg.inst_args_mut(i).swap(0, 1));
			}
			reject("changed leaf", &|m| {
				let mut cursor = FuncCursor::new(m);
				cursor.goto_inst(i);
				let v = cursor.ins().f64const(23.0);
				cursor.func.dfg.inst_args_mut(i)[0] = v;
			});
		}
	}
	if name == "negative_zero" {
		let div = by_op(Opcode::Fdiv).next().unwrap();
		reject("lost sign", &|m| {
			let mut c = FuncCursor::new(m);
			c.goto_inst(div);
			let zero = c.ins().f64const(0.0);
			c.func.dfg.inst_args_mut(div)[1] = zero;
		});
	}
	if matches!(name, "repeat" | "repeat2") && loads.len() > arity as usize {
		// Forward a redundant read of the first source, keeping its guard.
		let mut m = f.clone();
		let a = m.dfg.first_result(loads[0]);
		let last = *loads.last().unwrap();
		let b = m.dfg.first_result(last);
		for &i in &insts {
			for v in m.dfg.inst_args_mut(i) {
				if resolve(*v) == b {
					*v = a;
				}
			}
		}
		m.layout.remove_inst(last);
		assert!(Proof::derive(r).unwrap().accepts(&m, r));
	}
	if !matches!(name, "one" | "two") {
		return;
	}
	let branches: Vec<_> = by_op(Opcode::Brif).collect();
	let stop = branches[branches.len() - 3];
	for &i in &branches {
		reject("wrong edge", &|m| {
			let InstructionData::Brif { blocks, .. } = &mut m.dfg.insts[i] else {
				unreachable!()
			};
			blocks.swap(0, 1);
		});
		reject("bypassed charge, bounds or latch", &|m| {
			let InstructionData::Brif { blocks, .. } = m.dfg.insts[i] else {
				unreachable!()
			};
			let reject_true = i == branches[0] || i == stop || i == *branches.last().unwrap();
			m.dfg.insts[i] = InstructionData::Jump {
				opcode: Opcode::Jump,
				destination: blocks[usize::from(reject_true)],
			};
		});
	}
	let head = f.layout.next_block(entry).unwrap();
	let latch = by_op(Opcode::Jump)
		.find(|&i| {
			matches!(f.dfg.insts[i], InstructionData::Jump { destination, .. }
				if destination.block(&f.dfg.value_lists) == head
					&& f.layout.inst_block(i) != Some(entry))
		})
		.unwrap();
	reject("incorrect next fuel", &|m| {
		let InstructionData::Jump {
			mut destination, ..
		} = m.dfg.insts[latch]
		else {
			unreachable!()
		};
		let mut first = true;
		destination.update_args(&mut m.dfg.value_lists, |arg| {
			if core::mem::take(&mut first) {
				f.dfg.block_params(head)[0].into()
			} else {
				arg
			}
		});
	});
	for &i in &loads {
		reject("destination load", &|m| {
			m.dfg.inst_args_mut(i)[0] = params[2]
		});
		reject("neighboring element", &|m| {
			let InstructionData::Load { offset, .. } = &mut m.dfg.insts[i] else {
				unreachable!()
			};
			*offset = 8.into();
		});
	}
	for i in by_op(Opcode::Icmp) {
		if matches!(
			f.dfg.insts[i],
			InstructionData::IntCompare {
				cond: IntCC::UnsignedLessThan,
				..
			}
		) {
			reject("foreign length", &|m| {
				m.dfg.inst_args_mut(i)[1] = if resolve(f.dfg.inst_args(i)[1]) == params[3] {
					params[5]
				} else {
					params[3]
				};
			});
		}
	}
	for i in by_op(Opcode::Ishl) {
		let guard = f
			.dfg
			.value_def(resolve(f.dfg.inst_args(i)[0]))
			.inst()
			.unwrap();
		reject("missing clamp", &|m| {
			m.dfg.inst_args_mut(i)[0] = f.dfg.inst_args(guard)[1]
		});
		reject("late clamp", &|m| m.dfg.inst_args_mut(guard).swap(1, 2));
	}
	for i in by_op(Opcode::Iadd) {
		for (j, &arg) in f.dfg.inst_args(i).iter().enumerate() {
			if params[2..].contains(&resolve(arg)) {
				reject("changed base", &|m| {
					m.dfg.inst_args_mut(i)[j] = if arg == params[2] {
						params[4]
					} else {
						params[2]
					}
				});
			}
		}
	}
	reject("write source", &|m| {
		m.dfg.inst_args_mut(store)[1] = f.dfg.inst_args(loads[0])[0]
	});
	reject("store index", &|m| {
		let InstructionData::Store { offset, .. } = &mut m.dfg.insts[store] else {
			unreachable!()
		};
		*offset = 8.into();
	});
	reject("missing store", &|m| m.layout.remove_inst(store));
	reject("duplicate store", &|m| {
		let extra = m.dfg.clone_inst(store);
		m.layout.insert_inst(extra, store);
	});
	reject("constant", &|m| {
		let mut c = FuncCursor::new(m);
		c.goto_inst(store);
		let zero = c.ins().iconst(types::I64, 0);
		c.func.dfg.inst_args_mut(store)[0] = zero;
	});
	reject("escaped address", &|m| {
		m.dfg.inst_args_mut(store)[0] = params[2]
	});
	reject("unused load", &|m| {
		let mut c = FuncCursor::new(m);
		c.goto_inst(store);
		c.ins()
			.load(types::I64, ir::MemFlagsData::trusted(), params[2], 0);
	});
	reject("call", &|m| {
		let signature = m.import_signature(ir::Signature::new(f.signature.call_conv));
		let callee = m.import_function(ir::ExtFuncData {
			signature,
			name: ir::ExternalName::testcase("plant"),
			colocated: false,
			patchable: false,
		});
		let mut c = FuncCursor::new(m);
		c.goto_inst(store);
		c.ins().call(callee, &[]);
		let map = AccessMap::of(r);
		let map = if optimized { map.optimized() } else { map };
		assert!(super::super::ir(m, &map).is_err());
	});
	for i in by_op(Opcode::Store).filter(|&i| i != store) {
		reject("cold return field", &|m| {
			let mut c = FuncCursor::new(m);
			c.goto_inst(i);
			let ty = f.dfg.value_type(f.dfg.inst_args(i)[0]);
			let bad = c.ins().iconst(ty, -127);
			c.func.dfg.inst_args_mut(i)[0] = bad;
		});
		reject("cold pointer", &|m| m.dfg.inst_args_mut(i)[1] = params[4]);
	}
	for i in by_op(Opcode::Return) {
		reject("return pointer", &|m| m.dfg.inst_args_mut(i)[0] = params[2]);
		reject("side exit writes a row", &|m| {
			let mut c = FuncCursor::new(m);
			c.goto_inst(i);
			c.ins()
				.store(ir::MemFlagsData::trusted(), params[3], params[2], 0);
		});
	}
}
