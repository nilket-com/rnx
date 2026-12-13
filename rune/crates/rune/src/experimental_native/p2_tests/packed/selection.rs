//! Compare the selected prefix to the scalar simulator, including raw exit state.
use super::*;
use crate::experimental_core::region::abi::ExitRecord;
use crate::experimental_core::region::simulate::simulate_three;
use crate::experimental_native::{boundary::NativeRegion, lower};
use crate::packed_array::NumericSlice;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn selected_prefix() {
	run_child("packed::selection::child_selected_prefix");
}

#[test]
#[ignore = "three-read selection worker"]
fn child_selected_prefix() {
	require_child();
	let bits = [
		0x7ff0000000000001u64,
		0x7ff8abcd00000042,
		0xfff8000000000099,
		0x7ff0000000000000,
		0xfff0000000000000,
		1,
		0x8000000000000001,
		0,
		1 << 63,
		2.5f64.to_bits(),
	];
	for (name, expr) in [
		("original", ""),
		("hoisted", ""),
		("product", "x[j]*y[j]"),
		("difference", "x[j]-y[j]*0.25"),
		("division", "x[j]/y[j]"),
		("two", "x[j]*y[j]"),
	] {
		let body = match name {
			"original" => "total += x[j]*y[j]+0.5*x[j]-y[j];".to_owned(),
			"hoisted" => "let a=x[j]; let b=y[j]; total += a*b+0.5*a-b;".to_owned(),
			_ => format!("total += {expr};"),
		};
		let step = if name == "two" { 2 } else { 1 };
		let text = format!(
			r#"pub fn main(seed) {{
	let x=std::num::Array::from_f64_vec([2.0,3.0]);
	let y=std::num::Array::from_f64_vec([4.0,5.0]);
	let s=std::num::Array::from_i64_vec([1,99]);
	let n=2; let t=50; let count=0; let total=0.0; let pass=0;
	while pass < 64 {{
		let j=0;
		while j<n {{
			if s[j]<t {{ {body} count+={step}; }}
			j+=1;
		}}
		pass+=1;
	}}
	println!("{{}} {{}}", count, total);
}}"#
		);
		let p = program(&text);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let mut regions = analyze(&p.code, main).unwrap();
		let region = regions
			.iter_mut()
			.find(|(_, r)| r.as_ref().is_ok_and(|r| r.reads_three().is_some()))
			.unwrap()
			.1
			.as_mut()
			.unwrap();
		let admitted = lower::selection::analyze(region).is_some();
		assert_eq!(admitted, !matches!(name, "division" | "two"), "{name}");
		if name == "original" {
			plants(region);
			use crate::experimental_core::region::NodeOp;
			let first = region.nodes[10];
			region.nodes[10].charged = region.nodes[4].charged;
			assert!(lower::selection::analyze(region).is_none());
			region.nodes[10] = first;
			let NodeOp::Get {
				retry: predicate_retry,
				..
			} = region.nodes[6].op
			else {
				unreachable!()
			};
			let NodeOp::Get { retry, .. } = &mut region.nodes[10].op else {
				unreachable!()
			};
			*retry = predicate_retry;
			assert!(lower::selection::analyze(region).is_none());
			region.nodes[10] = first;
		}
		let compiled = lower::compile(region, 0).unwrap();
		if !admitted {
			assert!(!compiled.listing().vcode.contains("  orpd "));
			assert!(compiled.listing().clif.contains("brif"));
		}
		let worker = NativeRegion::load(&compiled).unwrap();
		assert_eq!(
			format!("{:?}", &region.entry[..5]),
			"[Guard(I64), Guard(I64), Guard(I64), Guard(F64), Guard(I64)]"
		);
		let run = |case: &str,
		           n: i64,
		           t: i64,
		           count: i64,
		           total: u64,
		           pass: i64,
		           s: &[i64],
		           x: &[f64],
		           y: &[f64],
		           fuel: u64| {
			let mut buf = vec![0; compiled.cells()];
			buf[..5].copy_from_slice(&[n, t, count, total as i64, pass]);
			let mut rec = ExitRecord::new(fuel);
			let mut expected = buf.clone();
			let mut record = rec;
			let result = simulate_three(
				region,
				&mut expected,
				&mut record,
				[
					NumericSlice::I64(s),
					NumericSlice::F64(x),
					NumericSlice::F64(y),
				],
			);
			let status = worker
				.call_three(
					&mut buf,
					&mut rec,
					[
						NumericSlice::I64(s),
						NumericSlice::F64(x),
						NumericSlice::F64(y),
					],
				)
				.unwrap();
			assert_eq!(status, rec.status);
			assert_eq!(rec.pc, region.exits[rec.exit as usize].pc);
			assert_eq!(
				(status, rec, buf.as_slice()),
				(result, record, expected.as_slice()),
				"{name} {case} t={t} fuel={fuel}"
			);
			(status, buf[2], buf[3] as u64)
		};
		let s = [1, 99, 8, 49, 50];
		let x = [2.0, -3.0, 4.0, 1.5, 0.25];
		let y = [-7.0, 8.0, 3.0, 0.5, -2.0];
		for t in [0, 5, 50, 100] {
			for fuel in 0..=23 {
				run("fuel", 5, t, 1, 0, 61, &s, &x, &y, fuel);
			}
			for &b in &bits {
				let r = run("seed", 5, t, 1, b, 61, &s, &x, &y, 100);
				if t == 0 {
					assert_eq!(r, (1, 1, b));
				}
				let mut z = x;
				z[0] = f64::from_bits(b);
				z[1] = z[0];
				run("input-x", 5, t, 1, 0, 61, &s, &z, &y, 100);
				run("input-y", 5, t, 1, 0, 61, &s, &x, &z, 100);
			}
			let ss: Vec<i64> = (0..20).map(|j| 5 * j).collect();
			run(
				"fraction", 20, t, 0, 0, 61, &ss, &[1.5; 20], &[2.5; 20], 100,
			);
		}
		for (label, a, b, c) in [
			("short-s", 2, 5, 5),
			("short-x", 5, 2, 5),
			("short-y", 5, 5, 2),
			("both", 5, 2, 2),
			("one-row-prefix", 5, 1, 1),
		] {
			for t in [0, 5, 50, 100] {
				for fuel in 0..=23 {
					run(label, 5, t, 1, 1 << 63, 61, &s[..a], &x[..b], &y[..c], fuel);
				}
			}
		}
		for count in [
			i64::MIN,
			-1,
			i64::MAX - 5,
			i64::MAX - 4,
			i64::MAX - 1,
			i64::MAX,
		] {
			for t in [0, 5, 50, 100] {
				for fuel in 0..=23 {
					run("count", 5, t, count, 0, 61, &s, &x, &y, fuel);
				}
			}
		}
		for f in 0..=23 {
			run(
				"prior-pass",
				5,
				5,
				1,
				bits[1],
				61,
				&[99, 1, 8, 49, 50],
				&x,
				&y,
				f,
			);
			run("snan-fuel", 5, 50, 1, bits[0], 61, &s, &x, &y, f);
			run("late-overflow", 5, 50, i64::MAX - 1, 0, 61, &s, &x, &y, f);
			run("hit-miss", 5, 5, 1, bits[1], 61, &s, &x, &y, f);
		}
		for n in [-1, 0, 1, i64::MAX - 1, i64::MAX] {
			run("limit", n, 50, 0, 0, 61, &s, &x, &y, 100);
		}
		for pass in [63, 64, i64::MAX - 1, i64::MAX] {
			run("pass", 5, 50, 0, 0, pass, &s, &x, &y, 100);
		}
		run("alias", 5, 50, 0, 0, 61, &s, &x, &x, 100);
		if !expr.is_empty() {
			continue;
		}
		for (kind, body) in [
			("call", "helper(x[j])*y[j]"),
			("store", "x[j]*y[j]"),
			("unproven", "x[j+1]*y[j]"),
			("branch", "x[j]*y[j]"),
			("exit", "x[j]*y[j]"),
			("charge", "x[j]*y[j]"),
			("reassoc", "(x[j]+y[j])-0.25"),
		] {
			let extra = match kind {
				"store" => "x[j]=y[j];",
				"branch" => "if s[j]<2 { count+=1; }",
				"exit" => "if s[j]<2 { break; }",
				"charge" => "while count<0 {count+=1;}",
				_ => "",
			};
			let src=format!("fn helper(a) {{a+1.0}} pub fn main(n) {{let x=std::num::Array::from_f64_vec([2.0,3.0]); let y=std::num::Array::from_f64_vec([4.0,5.0]); let s=std::num::Array::from_i64_vec([1,99]);let t=50;let count=0;let total=0.0;let pass=0;while pass<3{{let j=0;while j<n{{if s[j]<t{{{extra} total+={body};count+=1;}}j+=1;}}pass+=1;}}total}}");
			let qp = program(&src);
			let id = qp.function(Hash::type_hash(["main"])).unwrap();
			let regs = analyze(&qp.code, id).unwrap();
			let admitted = regs
				.iter()
				.filter_map(|(_, r)| r.as_ref().ok())
				.any(|r| lower::selection::analyze(r).is_some());
			assert_eq!(admitted, kind == "reassoc", "{kind}");
			execution();
			let args = [Arg::I(2)];
			let got = native(&qp.code, id, &args, BIG_FUEL);
			assert_eq!(got, plain(&qp.code, id, &args, BIG_FUEL));
		}
		let tail = &text[text.find("while pass <").unwrap()..];
		for init in ["seed", "x[0]"] {
			for t in [0, 5, 50, 100] {
				let src=format!("pub fn main(seed) {{ let s=std::num::Array::from_i64_vec([1,99,8,49,50]); let x=std::num::Array::from_f64_vec([seed,-3.0,4.0,1.5,0.25]); let y=std::num::Array::from_f64_vec([-7.0,8.0,3.0,0.5,-2.0]); let n=5; let t={t}; let count=1; let total={init}; let pass=61; {tail}");
				let ret = src.replace("println!(\"{} {}\", count, total);", "total");
				assert_ne!(ret, src);
				let returns = program(&ret);
				let rid = returns.function(Hash::type_hash(["main"])).unwrap();
				execution();
				for &b in &bits {
					let args = [Arg::F(f64::from_bits(b))];
					let read = |r: Observed| match r.outcome {
						Outcome::Value(Some(crate::experimental_core::value::Scalar::F64(v))) => {
							v.to_bits()
						}
						bad => std::panic!("{bad:?}"),
					};
					let expected = read(plain(&returns.code, rid, &args, BIG_FUEL));
					let got = read(native(&returns.code, rid, &args, BIG_FUEL));
					assert_eq!(expected, got);
					if t == 0 {
						assert_eq!(got, b);
					}
				}
				assert!(totals(&returns.code).entries > 0);
				let q = program(&src);
				let id = q.function(Hash::type_hash(["main"])).unwrap();
				execution();
				for &b in &bits {
					let mut outputs = Vec::new();
					for enabled in [false, true] {
						let mut st = store();
						let arg = st.root_f64(f64::from_bits(b));
						let mut ex = Executor::new().unwrap();
						ex.set_native_enabled(enabled);
						ex.test_output = Some(Vec::new());
						let v = ex
							.invoke_code(&q.code, &mut st, id, &[&arg], BIG_FUEL)
							.unwrap();
						st.root_release(v).unwrap();
						st.root_release(arg).unwrap();
						outputs.push(String::from_utf8(ex.test_output.take().unwrap()).unwrap());
					}
					assert_eq!(outputs[0], outputs[1]);
				}
				assert!(totals(&q.code).entries > 0);
				if t == 50 {
					let args = [Arg::F(2.5)];
					let done = plain(&q.code, id, &args, BIG_FUEL);
					let cost = BIG_FUEL - done.fuel_left.unwrap();
					for f in 0..=cost + 1 {
						let a = plain(&q.code, id, &args, f);
						let b = native(&q.code, id, &args, f);
						assert_eq!(a, b);

						cancel_at_charge_for_test(Some(f));
						let a = plain(&q.code, id, &args, BIG_FUEL);
						let before = totals(&q.code);
						cancel_at_charge_for_test(Some(f));
						let b = native(&q.code, id, &args, BIG_FUEL);
						cancel_at_charge_for_test(None);
						assert_eq!(a, b);
						assert_eq!(minus(totals(&q.code), before), Totals::default());
					}
				}
			}
		}
	}
}

fn plants(r: &crate::experimental_core::region::Region) {
	use crate::experimental_native::audit;
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		ir::{InstBuilder, InstructionData, Opcode},
	};
	let map = audit::AccessMap::of(r);
	let compiled = lower::compile(r, 0).unwrap();
	let text = &compiled.listing().vcode;
	assert!(audit::selection::machine(text));
	assert!(!audit::selection::machine(&text.replacen(
		"  orpd ",
		"  cmpq %rdi, %rsi; jnl $next; movaps %xmm1, %xmm2\n  orpd ",
		1
	)));
	let isa = lower::shared_isa().unwrap();
	let func = lower::build(r, &isa).unwrap();
	let mut context = cranelift_codegen::Context::for_function(func.clone());
	context.optimize(&*isa, &mut Default::default()).unwrap();
	lower::selection::place(&mut context.func).unwrap();
	for (label, base) in [("raw", &func), ("opt", &context.func)] {
		audit::ir(base, &map).unwrap();
		let select = |b, op| {
			base.layout
				.block_insts(b)
				.filter(move |i| base.dfg.insts[*i].opcode() == op)
				.collect::<Vec<_>>()
		};
		let hot = base
			.layout
			.blocks()
			.find(|&b| !select(b, Opcode::Bnot).is_empty())
			.unwrap();
		let pre = base
			.layout
			.blocks()
			.find(|&b| !select(b, Opcode::Umin).is_empty())
			.unwrap();
		let after = base.layout.next_block(hot).unwrap();
		let v = |i| base.dfg.first_result(i);
		let args = |i| base.dfg.inst_args(i);
		let reject = |name: &str, f: cranelift_codegen::ir::Function| {
			cranelift_codegen::verify_function(&f, &*isa)
				.unwrap_or_else(|err| std::panic!("{name}: {err:?}"));
			assert!(audit::ir(&f, &map).is_err(), "{label} accepted {name}");
		};
		let mutate = |name: &str, i, at: usize, value| {
			let mut f = base.clone();
			assert_ne!(args(i)[at], value);
			f.dfg.inst_args_mut(i)[at] = value;
			reject(name, f)
		};
		let params = base.dfg.block_params(hot);
		let [j, old, count, last, ..] = *params else {
			unreachable!()
		};
		let min = select(pre, Opcode::Umin);
		for (i, name) in ["fuel", "s", "x", "y"].iter().enumerate() {
			mutate(name, min[i], 1, args(min[i])[0]);
		}
		let guard = *select(pre, Opcode::Band).last().unwrap();
		mutate("no headroom", guard, 1, args(guard)[0]);
		let clamp = select(hot, Opcode::SelectSpectreGuard)[0];
		mutate("wrong index", clamp, 1, last);
		mutate("unchecked address", select(hot, Opcode::Ishl)[0], 0, j);
		let post = select(after, Opcode::SelectSpectreGuard)[0];
		mutate("last mismatch", post, 1, j);
		let load = select(hot, Opcode::Load);
		mutate("wrong base", load[1], 0, args(load[0])[0]);
		let add = select(hot, Opcode::Iadd);
		let k = v(select(hot, Opcode::Uextend)[0]);
		let step = *add.iter().find(|&&i| args(i)[0] == j).unwrap();
		mutate("stride", step, 1, count);
		let increment = *add.iter().find(|&&i| args(i)[0] == count).unwrap();
		mutate("wrong count", increment, 1, j);
		let mut f = base.clone();
		let two = FuncCursor::new(&mut f)
			.at_inst(increment)
			.ins()
			.ishl_imm_s(k, 1);
		f.dfg.inst_args_mut(increment)[1] = two;
		reject("count by two", f);
		let mul = select(hot, Opcode::Fmul)[0];
		let mut f = base.clone();
		f.dfg.inst_args_mut(mul).swap(0, 1);
		reject("swapped", f);
		let sum = select(hot, Opcode::Fadd)[0];
		let sub = select(hot, Opcode::Fsub)[0];
		let cand = select(hot, Opcode::Fadd)[1];
		let mut f = base.clone();
		let diff = FuncCursor::new(&mut f)
			.at_inst(sub)
			.ins()
			.fsub(args(sum)[1], args(sub)[1]);
		f.replace(sub).fadd(args(sum)[0], diff);
		reject("reassociation", f);
		let mut f = base.clone();
		f.replace(sum).fma(args(mul)[0], args(mul)[1], args(sum)[1]);
		reject("fma", f);
		let bands = select(hot, Opcode::Band);
		mutate("reversed polarity", bands[1], 1, args(bands[0])[1]);
		mutate("stale total", bands[1], 0, v(cand));
		let final_or = select(hot, Opcode::Bor)[0];
		let keep = args(select(hot, Opcode::Uextend)[0])[0];
		let mut f = base.clone();
		let mut cur = FuncCursor::new(&mut f).at_inst(final_or);
		let zero = cur.ins().f64const(0.0);
		let neutral = cur.ins().select(keep, v(sub), zero);
		f.replace(final_or).fadd(old, neutral);
		reject("neutral add", f);
		let mut f = base.clone();
		f.replace(final_or).select(keep, v(cand), old);
		reject("direct float select", f);
		let mut f = base.clone();
		let term = f.layout.last_inst(hot).unwrap();
		let InstructionData::Brif { arg, .. } = &mut f.dfg.insts[term] else {
			unreachable!()
		};
		*arg = keep;
		reject("predicate escape", f);
		let mut f = base.clone();
		let debit = select(after, Opcode::Isub)[0];
		f.dfg.inst_args_mut(debit)[1] = j;
		reject("short fuel debit", f);
	}
}
