//! Compile-only tests of the P0 backend: lowering, the verifier, and the lowered-code audit.
//! Nothing here loads code into executable memory or calls it.
//!
//! With `RUNE_P0_AUDIT_DIR` set, each compiled region's IR, optimized IR, VCode listing and
//! raw machine code are written there for an external disassembly.
use super::audit::{self, Finding};
use super::lower::{self, compile, diagnose_machine_only};
use super::{NativeRefusal, MAX_PROGRAM_CODE_BYTES};
use crate::execution::region::{analyze, Region};
use crate::execution::{frontend, region::abi::ExitRecord};
use crate::{Context, Diagnostics, Source, Sources};
use cranelift_codegen::ir::{self, types, InstBuilder, MemFlagsData, UserFuncName};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use std::format;
use std::panic;
use std::prelude::rust_2021::*;

fn regions(text: &str) -> Vec<Region> {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	let mut diagnostics = Diagnostics::new();
	let program = frontend::compile(&mut sources, &context, &mut diagnostics, 7).unwrap();
	let mut out = Vec::new();
	for id in 0..program.code.functions() as u32 {
		for (_, region) in analyze(&program.code, id).unwrap() {
			if let Ok(region) = region {
				out.push(region);
			}
		}
	}
	out
}

pub(super) fn dump(name: &str, compiled: &lower::Compiled) {
	let Some(dir) = std::env::var_os("RUNE_P0_AUDIT_DIR") else {
		return;
	};
	let dir = std::path::PathBuf::from(dir);
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join(format!("{name}.clif")), &compiled.listing().clif).unwrap();
	std::fs::write(
		dir.join(format!("{name}.opt.clif")),
		&compiled.listing().optimized,
	)
	.unwrap();
	std::fs::write(dir.join(format!("{name}.vcode")), &compiled.listing().vcode).unwrap();
	std::fs::write(dir.join(format!("{name}.bin")), compiled.bytes()).unwrap();
}

const WHILE: &str = "pub fn main(_a) { let n = 0; while n < 10000 { n += 1; } n }";
const NUMERIC: &str =
	"pub fn main(_a) { let n = 0; let total = 0; while n < 10000 { total += n % 17; n += 1; } total }";

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn kernel_regions_compile_and_pass_the_audit() {
	for (name, src) in [("while", WHILE), ("numeric", NUMERIC)] {
		let found = regions(src);
		assert_eq!(found.len(), 1, "{name}");
		let compiled = compile(&found[0], 0).unwrap();
		dump(name, &compiled);
		assert_eq!(compiled.listing().report.code_bytes, compiled.bytes().len());
		assert_eq!(compiled.cells(), found[0].cells());
		assert!(compiled.alignment().is_power_of_two());
		assert!(
			compiled.bytes().len() < 4096,
			"{name}: {} bytes",
			compiled.bytes().len()
		);
		// Deterministic: a fixed baseline ISA, no host feature detection.
		assert_eq!(compile(&found[0], 0).unwrap().bytes(), compiled.bytes());
		if name == "numeric" {
			// `% 17` became a multiply/shift sequence: no divide survived the mid-end. Its
			// magic multiplier is read from the constant pool (one RIP-relative operand).
			assert!(
				!compiled.listing().optimized.contains("srem"),
				"{}",
				compiled.listing().optimized
			);
			assert!(
				compiled.listing().optimized.contains("smulhi"),
				"{}",
				compiled.listing().optimized
			);
			assert_eq!(
				compiled.listing().report.rip_relative,
				1,
				"{}",
				compiled.listing().vcode
			);
		} else {
			assert_eq!(
				compiled.listing().report.rip_relative,
				0,
				"{}",
				compiled.listing().vcode
			);
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn runtime_divisors_are_refused_by_the_ir_gate_and_lower_to_trapping_divides() {
	for (name, src) in [
		(
			"div_runtime",
			"pub fn main(a, b) { let t = 0; let i = 0; while i < 3 { t += a / b; i += 1; } t }",
		),
		(
			"rem_runtime",
			"pub fn main(a, b) { let t = 0; let i = 0; while i < 3 { t += a % b; i += 1; } t }",
		),
	] {
		let found = regions(src);
		assert_eq!(found.len(), 1);
		assert!(
			matches!(
				compile(&found[0], 0),
				Err(NativeRefusal::Audit(Finding::Division(_)))
			),
			"{name}"
		);
		// Without the IR gate the machine audit still refuses: the backend emits an idiv
		// with trap metadata even behind our explicit zero and MIN/-1 branches.
		match diagnose_machine_only(&found[0]) {
			Err(NativeRefusal::Audit(Finding::Traps(sites))) => {
				assert!(!sites.is_empty());
				if let Some(dir) = std::env::var_os("RUNE_P0_AUDIT_DIR") {
					std::fs::create_dir_all(&dir).unwrap();
					std::fs::write(
						std::path::Path::new(&dir).join(format!("{name}.traps.txt")),
						sites.join("\n"),
					)
					.unwrap();
				}
			}
			other => panic!("{name}: expected trap sites, got {:?}", other.err()),
		}
	}
	// Constant divisors 0 and -1 are never folded into the infallible path: they keep their
	// Retry exits and so are refused like runtime divisors.
	for src in [
		"pub fn main(a) { let t = 0; let i = 0; while i < 3 { t += a % 0; i += 1; } t }",
		"pub fn main(a) { let t = 0; let i = 0; while i < 3 { t += a / -1; i += 1; } t }",
	] {
		for region in regions(src) {
			assert!(matches!(
				compile(&region, 0),
				Err(NativeRefusal::Audit(Finding::Division(_)))
			));
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn every_region_of_the_test_programs_compiles_or_is_refused_by_the_audit() {
	let programs = [
		WHILE,
		NUMERIC,
		"pub fn main(a, b) { let x = a; let i = 0; while i < 4 { x *= b; i += 1; } x }",
		"pub fn main(a, b) { let x = a; let i = 0; while i < 4 { x -= b; i += 1; } x }",
		"pub fn main(a, b) { let x = a; let i = 0; while i < 4 { x += x; i += b; } x }",
		"pub fn main(a) { let i = 0; let s = 0; while i < a { if i % 3 == 0 { s += i; } else { s -= 1; } i += 1; } s }",
		"pub fn main(a, flag) { let i = 0; let s = 0; while i < a { if flag { s += 2; } else { s += 1; } i += 1; } s }",
		"pub fn main(a) { let i = 0; let s = 0; let j = 0; while i < a { j -= j; while j < i { s += j; j += 1; } i += 1; } s }",
		"pub fn main(a) { let i = 0; let s = 0; while i < a { if i > 3 { if i < 9 { s += 1; } } i += 1; } s }",
		"pub fn main(a) { let n = 0; let q = 0; while n < a { q += n / 7; n += 1; } q }",
	];
	let mut compiled = 0;
	for (p, src) in programs.iter().enumerate() {
		for (r, region) in regions(src).iter().enumerate() {
			let result = compile(region, 0);
			match result {
				Ok(code) => {
					dump(&format!("program{p}_region{r}"), &code);
					compiled += 1;
				}
				Err(e) => panic!("{src}: {e:?}"),
			}
		}
	}
	assert_eq!(compiled, 11);
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn code_cache_bound_refuses_without_publishing() {
	let found = regions(WHILE);
	assert_eq!(
		compile(&found[0], MAX_PROGRAM_CODE_BYTES).err(),
		Some(NativeRefusal::Size)
	);
}

/// A hand-built function with one extra instruction, for the IR audit's negative cases.
pub(super) fn with_extra(
	extra: impl FnOnce(&mut FunctionBuilder<'_>, ir::Value, ir::Value),
) -> ir::Function {
	let mut func = ir::Function::with_name_signature(UserFuncName::user(0, 0), lower::signature());
	let mut fctx = FunctionBuilderContext::new();
	let mut b = FunctionBuilder::new(&mut func, &mut fctx);
	let entry = b.create_block();
	b.append_block_params_for_function_params(entry);
	b.switch_to_block(entry);
	let (buf, rec) = (b.block_params(entry)[0], b.block_params(entry)[1]);
	extra(&mut b, buf, rec);
	let zero = b.ins().iconst(types::I32, 0);
	b.ins().return_(&[zero]);
	b.seal_all_blocks();
	b.finalize(lower::isa().unwrap().frontend_config());
	func
}

#[test]
fn ir_audit_negative_cases() {
	let trusted = |_: &mut FunctionBuilder<'_>| MemFlagsData::trusted();
	// In bounds: buf[1] of 2 slots, and the record's last u32 field.
	let ok = with_extra(|b, buf, rec| {
		let mem = trusted(b);
		let v = b.ins().load(types::I64, mem, buf, 8);
		b.ins().store(mem, v, buf, 8);
		let s = b.ins().iconst(types::I32, 1);
		b.ins().store(mem, s, rec, ExitRecord::PC);
	});
	assert_eq!(
		audit::ir(&ok, &audit::AccessMap::uniform_for_test(2)),
		Ok(())
	);
	// buf[2] of 2 slots, a negative offset, a record overrun, and a derived address.
	for case in [
		with_extra(|b, buf, _| {
			let mem = trusted(b);
			b.ins().load(types::I64, mem, buf, 16);
		}),
		with_extra(|b, buf, _| {
			let mem = trusted(b);
			b.ins().load(types::I64, mem, buf, -8);
		}),
		with_extra(|b, _, rec| {
			let mem = trusted(b);
			let v = b.ins().iconst(types::I64, 0);
			// 44 + 8 overruns the record under both the 40-byte (P0) and 48-byte (P2b) layouts.
			b.ins().store(mem, v, rec, 44);
		}),
		with_extra(|b, buf, _| {
			let mem = trusted(b);
			let p = b.ins().iadd_imm_s(buf, 8);
			b.ins().load(types::I64, mem, p, 0);
		}),
		// An in-bounds access that may trap (default flags carry a heap-out-of-bounds code).
		with_extra(|b, buf, _| {
			let mem = MemFlagsData::new();
			b.ins().load(types::I64, mem, buf, 0);
		}),
	] {
		assert!(
			matches!(
				audit::ir(&case, &audit::AccessMap::uniform_for_test(2)),
				Err(Finding::Memory(_))
			),
			"{}",
			case.display()
		);
	}
	// A trap and a stack-slot address are outside the allowlist.
	let trap = with_extra(|b, _, _| {
		b.ins().trap(ir::TrapCode::INTEGER_OVERFLOW);
		let next = b.create_block();
		b.switch_to_block(next);
	});
	assert!(matches!(
		audit::ir(&trap, &audit::AccessMap::uniform_for_test(2)),
		Err(Finding::Opcode(_))
	));
	let global = with_extra(|b, _, _| {
		let fp = b.ins().get_frame_pointer(types::I64);
		let _ = fp;
	});
	assert!(matches!(
		audit::ir(&global, &audit::AccessMap::uniform_for_test(2)),
		Err(Finding::Opcode(_))
	));
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn n2_snapshot_audit_rejects_unchecked_addresses() {
	let mut regions = regions(crate::execution::region::snapshot_transaction_tests::INTEGER);
	let region = regions.pop().unwrap();
	snapshot_audit_rejects_unchecked_addresses(&region);
}

fn snapshot_audit_rejects_unchecked_addresses(region: &crate::execution::region::Region) {
	use cranelift_codegen::ir::condcodes::IntCC;
	let map = audit::AccessMap::of(region);
	for fault in 0..12 {
		let mut func = ir::Function::with_name_signature(
			UserFuncName::user(0, 0),
			lower::collection_signature(),
		);
		let mut fctx = FunctionBuilderContext::new();
		let mut b = FunctionBuilder::new(&mut func, &mut fctx);
		let entry = b.create_block();
		b.append_block_params_for_function_params(entry);
		b.switch_to_block(entry);
		let params = b.block_params(entry).to_vec();
		let index = if fault == 8 {
			b.ins().iconst(types::I64, 1)
		} else {
			params[0]
		};
		let len = if fault == 1 {
			b.ins().iconst(types::I64, i64::MAX)
		} else {
			params[3]
		};
		let cond = if fault == 2 {
			IntCC::SignedLessThan
		} else {
			IntCC::UnsignedLessThan
		};
		let valid = if fault == 8 {
			let separate_one = b.ins().iconst(types::I64, 1);
			b.ins().icmp(IntCC::UnsignedGreaterThan, len, separate_one)
		} else {
			b.ins().icmp(cond, index, len)
		};
		let fallback = b.ins().iconst(types::I64, if fault == 3 { 1 } else { 0 });
		let safe = if fault == 4 {
			index
		} else {
			b.ins().select_spectre_guard(valid, index, fallback)
		};
		let scaled = b.ins().ishl_imm_s(safe, if fault == 5 { 2 } else { 3 });
		let base = if fault == 6 { params[1] } else { params[2] };
		let address = if fault >= 9 {
			params[2]
		} else {
			b.ins().iadd(base, scaled)
		};
		let ty = if fault == 7 { types::I32 } else { types::I64 };
		let _ = b.ins().load(
			ty,
			MemFlagsData::trusted(),
			address,
			if fault == 10 { 8 } else { 0 },
		);
		if fault == 11 && region.collection.is_some_and(|c| !c.writes) {
			let value = b.ins().iconst(types::I64, 1);
			b.ins().store(MemFlagsData::trusted(), value, params[2], 0);
		}
		let status = b.ins().iconst(types::I32, 0);
		b.ins().return_(&[status]);
		b.seal_all_blocks();
		b.finalize(lower::isa().unwrap().frontend_config());
		let result = audit::ir(&func, &map);
		if matches!(fault, 0 | 8 | 9)
			|| (fault == 11 && region.collection.is_some_and(|c| c.writes))
		{
			assert_eq!(result, Ok(()));
		} else {
			assert!(
				matches!(result, Err(Finding::Memory(_))),
				"fault {fault}: {result:?}"
			);
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn n3_snapshot_audit_rejects_unchecked_addresses_and_writes() {
	let region = regions(crate::execution::region::vector_iteration_tests::BOOLEAN)
		.pop()
		.unwrap();
	assert!(!region.collection.unwrap().writes);
	assert!(lower::compile(&region, 0).is_ok());
	snapshot_audit_rejects_unchecked_addresses(&region);
}

/// Optimizers may duplicate a pure index addition at the clamp. Only an
/// identical sum is admitted; mutable reads and differing operands stay refused.
#[test]
#[cfg_attr(miri, ignore = "Miri: Cranelift IR audit")]
fn n5_snapshot_audit_matches_only_duplicate_pure_index_adds() {
	use cranelift_codegen::ir::condcodes::IntCC;
	for case in 0..9 {
		let mut func = ir::Function::with_name_signature(
			UserFuncName::user(1, 0),
			lower::collection_signature(),
		);
		let mut fctx = FunctionBuilderContext::new();
		let mut b = FunctionBuilder::new(&mut func, &mut fctx);
		let entry = b.create_block();
		b.append_block_params_for_function_params(entry);
		b.switch_to_block(entry);
		let params = b.block_params(entry).to_vec();
		let six = b.ins().iconst(types::I64, 6);
		let checked = match case {
			5 => b
				.ins()
				.load(types::I64, MemFlagsData::trusted(), params[0], 0),
			6 => b.ins().imul(params[0], six),
			7 => {
				let inner = b.ins().iadd(params[0], six);
				b.ins().iadd(inner, six)
			}
			_ => b.ins().iadd(params[0], six),
		};
		let bound = if case == 8 { params[0] } else { params[3] };
		let valid = b.ins().icmp(IntCC::UnsignedLessThan, checked, bound);
		let other = b.ins().iconst(types::I64, if case == 3 { 7 } else { 6 });
		let guarded = match case {
			0 => checked,
			2 => b.ins().iadd(other, params[0]),
			4 => b.ins().iadd(params[1], other),
			5 => b
				.ins()
				.load(types::I64, MemFlagsData::trusted(), params[0], 0),
			6 => b.ins().imul(params[0], other),
			7 => {
				let inner = b.ins().iadd(params[0], other);
				b.ins().iadd(inner, other)
			}
			_ => b.ins().iadd(params[0], other),
		};
		let zero = b.ins().iconst(types::I64, 0);
		let safe = b.ins().select_spectre_guard(valid, guarded, zero);
		let bytes = b.ins().ishl_imm_s(safe, 3);
		let address = b.ins().iadd(params[2], bytes);
		b.ins().store(MemFlagsData::trusted(), zero, address, 0);
		let status = b.ins().iconst(types::I32, 0);
		b.ins().return_(&[status]);
		b.seal_all_blocks();
		b.finalize(lower::isa().unwrap().frontend_config());
		cranelift_codegen::verify_function(&func, &*lower::isa().unwrap()).unwrap();
		let audited = audit::ir(&func, &audit::AccessMap::recursion());
		if case <= 2 {
			assert_eq!(audited, Ok(()), "case{case}");
		} else {
			assert!(
				matches!(audited, Err(Finding::Memory(_))),
				"case{case}: {audited:?}"
			);
		}
	}
}

#[test]
fn float_audit_accepts_only_enrolled_scalar_double_operations() {
	let map = audit::AccessMap::uniform_for_test(1);
	let check = |build: fn(&mut FunctionBuilder<'_>, ir::Value, ir::Value)| {
		audit::ir(&with_extra(build), &map)
	};
	assert_eq!(
		check(|b, bits, _| {
			let f = b.ins().bitcast(types::F64, MemFlagsData::new(), bits);
			let p = b.ins().fmul(f, f);
			let s = b.ins().fadd(p, f);
			b.ins().bitcast(types::I64, MemFlagsData::new(), s);
		}),
		Ok(())
	);
	use cranelift_codegen::ir::condcodes::FloatCC;
	for cc in [
		FloatCC::Equal,
		FloatCC::NotEqual,
		FloatCC::LessThan,
		FloatCC::LessThanOrEqual,
		FloatCC::GreaterThan,
		FloatCC::GreaterThanOrEqual,
		FloatCC::Unordered,
	] {
		let f = with_extra(|b, bits, _| {
			let x = b.ins().bitcast(types::F64, MemFlagsData::new(), bits);
			let y = b.ins().fneg(x);
			let z = b.ins().fsub(x, y);
			let q = b.ins().fdiv(z, x);
			let c = b.ins().fcmp(cc, q, x);
			b.ins().uextend(types::I64, c);
		});
		assert_eq!(
			audit::ir(&f, &map).is_ok(),
			cc != FloatCC::Unordered,
			"{cc:?}"
		);
	}
	let vector = check(|b, _, _| {
		let v = b.ins().f64const(0.0);
		let lanes = b.ins().splat(types::F64X2, v);
		b.ins().fdiv(lanes, lanes);
	});
	assert!(matches!(vector, Err(Finding::Opcode(_))));
	let f32_add = check(|b, bits, _| {
		let i = b.ins().ireduce(types::I32, bits);
		let f = b.ins().bitcast(types::F32, MemFlagsData::new(), i);
		b.ins().fadd(f, f);
	});
	assert!(matches!(f32_add, Err(Finding::Opcode(_))));
	for fused in [true, false] {
		let f = with_extra(|b, bits, _| {
			let x = b.ins().bitcast(types::F64, MemFlagsData::new(), bits);
			if fused {
				b.ins().fma(x, x, x);
			} else {
				b.ins().sqrt(x);
			}
		});
		assert!(matches!(audit::ir(&f, &map), Err(Finding::Opcode(_))));
	}
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles a Cranelift fixture")]
fn packed_operands_have_independent_read_permissions() {
	use cranelift_codegen::ir::condcodes::IntCC;
	let mut region = regions(crate::execution::region::snapshot_transaction_tests::INTEGER)
		.pop()
		.unwrap();
	let c = region.collection.as_mut().unwrap();
	c.second = Some(c.slot + 1);
	c.writes = false;
	use crate::execution::region::pair::Storage;
	for storage in [Storage::Packed, Storage::Tagged] {
		region.collection.as_mut().unwrap().storage = storage;
		let map = audit::AccessMap::of(&region);
		for operand in [0, 1] {
			for fault in [
				"none",
				"crossed",
				"unchecked",
				"store",
				"wrong_stride",
				"offset",
			] {
				let mut func = ir::Function::with_name_signature(
					UserFuncName::user(0, 0),
					lower::packed_signature(),
				);
				let mut ctx = FunctionBuilderContext::new();
				let mut b = FunctionBuilder::new(&mut func, &mut ctx);
				let entry = b.create_block();
				b.append_block_params_for_function_params(entry);
				b.switch_to_block(entry);
				let p = b.block_params(entry).to_vec();
				let base = p[2 + 2 * operand];
				let bound_operand = if fault == "crossed" {
					1 - operand
				} else {
					operand
				};
				let index = p[0];
				let cond = b
					.ins()
					.icmp(IntCC::UnsignedLessThan, index, p[3 + 2 * bound_operand]);
				let zero = b.ins().iconst(types::I64, 0);
				let safe = if fault == "unchecked" {
					index
				} else {
					b.ins().select_spectre_guard(cond, index, zero)
				};
				let shift = if fault == "wrong_stride" {
					if storage == Storage::Tagged {
						3
					} else {
						4
					}
				} else {
					storage.shift()
				};
				let bytes = b.ins().ishl_imm_s(safe, i64::from(shift));
				let address = b.ins().iadd(base, bytes);
				if fault == "store" {
					b.ins().store(MemFlagsData::trusted(), zero, address, 0);
				} else {
					let read = b.ins().load(
						types::I64,
						MemFlagsData::trusted(),
						address,
						if fault == "offset" { 8 } else { 0 },
					);
					b.ins().store(MemFlagsData::trusted(), read, p[1], 0);
				}
				let status = b.ins().iconst(types::I32, 0);
				b.ins().return_(&[status]);
				b.seal_all_blocks();
				b.finalize(lower::isa().unwrap().frontend_config());
				let check = |f: &ir::Function| {
					let got = audit::ir(f, &map);
					if fault == "none" {
						assert_eq!(got, Ok(()));
					} else {
						assert!(
							matches!(got, Err(Finding::Memory(_))),
							"{operand}: {fault}: {got:?}"
						);
					}
				};
				check(&func);
				let mut ctx = cranelift_codegen::Context::for_function(func);
				ctx.compile(
					&*lower::isa().unwrap(),
					&mut cranelift_codegen::control::ControlPlane::default(),
				)
				.unwrap();
				check(&ctx.func);
			}
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "Miri: compiles a Cranelift fixture")]
fn packed_bitmap_load_permission() {
	use crate::execution::region::{pair::Storage, Scalar};
	use cranelift_codegen::ir::condcodes::IntCC;
	let mut region = regions(crate::execution::region::snapshot_transaction_tests::INTEGER)
		.pop()
		.unwrap();
	let c = region.collection.as_mut().unwrap();
	c.storage = Storage::Packed;
	c.ty = Scalar::Bool;
	c.second = Some(c.slot);
	c.writes = false;
	let bitmap = audit::AccessMap::of(&region);
	let mut other = regions(crate::execution::region::snapshot_transaction_tests::INTEGER)
		.pop()
		.unwrap();
	other.collection = region.collection;
	other.collection.as_mut().unwrap().ty = Scalar::I64;
	let numeric = audit::AccessMap::of(&other);
	for fault in [
		"none",
		"no branch",
		"no clamp",
		"wrong base",
		"frame byte",
		"record byte",
		"wrong length",
		"wide",
		"store",
		"numeric",
	] {
		let mut func =
			ir::Function::with_name_signature(UserFuncName::user(0, 0), lower::packed_signature());
		let mut ctx = FunctionBuilderContext::new();
		let mut b = FunctionBuilder::new(&mut func, &mut ctx);
		let entry = b.create_block();
		let access = b.create_block();
		let done = b.create_block();
		b.append_block_params_for_function_params(entry);
		b.switch_to_block(entry);
		let p = b.block_params(entry).to_vec();
		let index = p[0];
		let length = if fault == "wrong length" { p[5] } else { p[3] };
		let cond = b.ins().icmp(IntCC::UnsignedLessThan, index, length);
		let zero = b.ins().iconst(types::I64, 0);
		let safe = if fault == "no clamp" {
			index
		} else {
			b.ins().select_spectre_guard(cond, index, zero)
		};
		if fault == "no branch" {
			b.ins().jump(access, &[]);
		} else {
			b.ins().brif(cond, access, &[], done, &[]);
		}
		b.switch_to_block(access);
		let offset = b.ins().ushr_imm_s(safe, 3);
		let base = if fault == "wrong base" { p[4] } else { p[2] };
		let addr = match fault {
			"frame byte" => p[0],
			"record byte" => p[1],
			_ => b.ins().iadd(base, offset),
		};
		let mem = MemFlagsData::trusted();
		if fault == "store" {
			let byte = b.ins().iconst(types::I8, 1);
			b.ins().store(mem, byte, addr, 0);
		} else {
			let word = if fault == "wide" {
				b.ins().load(types::I64, mem, addr, 0)
			} else {
				let word = b.ins().uload8(types::I32, mem, addr, 0);
				b.ins().uextend(types::I64, word)
			};
			b.ins().store(mem, word, p[1], 0);
		}
		b.ins().jump(done, &[]);
		b.switch_to_block(done);
		let status = b.ins().iconst(types::I32, 0);
		b.ins().return_(&[status]);
		b.seal_all_blocks();
		b.finalize(lower::isa().unwrap().frontend_config());
		let map = if fault == "numeric" {
			&numeric
		} else {
			&bitmap
		};
		let check = |f: &ir::Function| {
			let result = audit::ir(f, map);
			if fault == "none" {
				assert_eq!(result, Ok(()));
			} else {
				assert!(
					matches!(result, Err(Finding::Memory(_))),
					"{fault}: {result:?}"
				);
			}
		};
		check(&func);
		let mut ctx = cranelift_codegen::Context::for_function(func);
		ctx.compile(
			&*lower::isa().unwrap(),
			&mut cranelift_codegen::control::ControlPlane::default(),
		)
		.unwrap();
		check(&ctx.func);
	}
}
