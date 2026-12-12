//! Track the certified coefficient along the pinned backend's entry and pair edges.
use super::super::super::lower::VectorCoefficient;
use super::*;
use std::collections::BTreeMap;

#[derive(Copy, Clone, PartialEq, Eq)]
enum Origin {
	Scalar,
	Pair,
}

fn block_number(label: &str) -> Option<usize> {
	label.strip_prefix("block")?.strip_suffix(':')?.parse().ok()
}

fn target(word: &str) -> Option<usize> {
	word.trim_end_matches(';')
		.strip_prefix("label")?
		.parse()
		.ok()
}

fn edges(block: &[&str]) -> Vec<usize> {
	block
		.last()
		.into_iter()
		.flat_map(|line| line.split_whitespace().filter_map(target))
		.collect()
}

fn register_key(reg: &str) -> &str {
	match reg {
		"%eax" | "%ax" | "%al" | "%ah" => "%rax",
		"%ecx" | "%cx" | "%cl" | "%ch" => "%rcx",
		"%ebx" | "%bx" | "%bl" | "%bh" => "%rbx",
		"%edx" | "%dx" | "%dl" | "%dh" => "%rdx",
		"%edi" | "%di" | "%dil" => "%rdi",
		"%esi" | "%si" | "%sil" => "%rsi",
		"%ebp" | "%bp" | "%bpl" => "%rbp",
		"%esp" | "%sp" | "%spl" => "%rsp",
		_ if reg.starts_with("%r") && reg.as_bytes().get(2).is_some_and(u8::is_ascii_digit) => {
			reg.trim_end_matches(['d', 'w', 'b'])
		}
		_ => reg,
	}
}

fn xmm(reg: &str) -> bool {
	reg.strip_prefix("%xmm")
		.and_then(|n| n.parse::<u8>().ok())
		.is_some_and(|n| n < 16)
}

fn loop_ops(block: &[&str]) -> bool {
	block.iter().all(|line| {
		!line.contains("(%rip)")
			&& !line.starts_with("cmovae")
			&& !line.starts_with("cmpq $0x2,")
			&& !(line.contains("%xmm")
				&& line
					.split_whitespace()
					.next()
					.is_some_and(|op| op.contains("xor")))
	})
}

struct Trace<'a> {
	values: BTreeMap<&'a str, Origin>,
	slot: String,
	frame_valid: bool,
	materializations: usize,
	multiplies: usize,
}

impl<'a> Trace<'a> {
	fn visit(
		&mut self,
		lines: &[&'a str],
		coefficient: VectorCoefficient,
		entry: bool,
	) -> Option<()> {
		for line in lines {
			let (op, operands) = line.split_once(char::is_whitespace)?;
			let operands = operands.trim();
			if op.starts_with('j') || op.starts_with("cmp") || op.starts_with("test") {
				continue;
			}
			let (src, dst) = operands.rsplit_once(", ").unwrap_or(("", operands));
			let origin = self.values.get(src).copied();
			let new = match (op, coefficient.literal) {
				("movupd", Some(bits)) if entry && bits != 0 && src == "(%rip)" => {
					Some(Origin::Pair)
				}
				("xorpd", Some(0)) if entry && src == dst && xmm(dst) => Some(Origin::Pair),
				("movq", None) if entry && self.frame_valid && src == self.slot => {
					Some(Origin::Scalar)
				}
				("pshufd", None)
					if entry
						&& src
							.strip_prefix("$0x44, ")
							.is_some_and(|reg| self.values.get(reg) == Some(&Origin::Scalar)) =>
				{
					Some(Origin::Pair)
				}
				("movq", _) if origin == Some(Origin::Scalar) => origin,
				("movdqa" | "movapd" | "movdqu" | "movupd", _) if xmm(src) && xmm(dst) => origin,
				("mulpd", _) if !entry => {
					if !xmm(src)
						|| !xmm(dst)
						|| self.values.get(dst) != Some(&Origin::Pair)
						|| src == dst
						|| self.values.contains_key(src)
					{
						return None;
					}
					self.multiplies += 1;
					None
				}
				_ => None,
			};
			if new == Some(Origin::Pair) && matches!(op, "xorpd" | "pshufd")
				|| new == Some(Origin::Pair) && src == "(%rip)"
			{
				self.materializations += 1;
			}
			let key = register_key(dst);
			if key == "%rdi" {
				self.frame_valid = false;
			}
			self.values.remove(key);
			if let Some(v) = new {
				self.values.insert(dst, v);
			}
		}
		Some(())
	}
}

pub(super) fn check(listing: &str, coefficient: Option<VectorCoefficient>) -> Option<()> {
	let mut blocks: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
	let mut current = None;
	for line in listing.lines().map(str::trim).filter(|s| !s.is_empty()) {
		if let Some(n) = block_number(line) {
			if blocks.insert(n, Vec::new()).is_some() {
				return None;
			}
			current = Some(n);
		} else if let Some(n) = current {
			blocks.get_mut(&n)?.push(line);
		}
	}
	let mut bodies = blocks
		.iter()
		.filter(|(_, lines)| lines.iter().any(|l| l.starts_with("mulpd ")));
	let (&body, inner) = bodies.next()?;
	if bodies.next().is_some() {
		return None;
	}
	let [header] = <[usize; 1]>::try_from(edges(inner)).ok()?;
	let test = blocks.get(&header)?;
	let succ = edges(test);
	if succ.len() != 2 || succ[1] != body || succ[0] == body || !loop_ops(test) || !loop_ops(inner)
	{
		return None;
	}
	let preds = |n| {
		blocks
			.iter()
			.filter_map(|(b, lines)| edges(lines).contains(&n).then_some(*b))
			.collect::<Vec<_>>()
	};
	if preds(body) != [header] {
		return None;
	}
	let mut incoming = preds(header);
	incoming.retain(|&b| b != body);
	let [bridge] = incoming.as_slice() else {
		return None;
	};
	let start = blocks.get(&0)?;
	let via = if *bridge == 0 {
		&[][..]
	} else {
		if preds(*bridge) != [0] || edges(blocks.get(bridge)?) != [header] {
			return None;
		}
		blocks.get(bridge)?.as_slice()
	};
	if !edges(start).contains(bridge) && *bridge != 0 {
		return None;
	}
	for lines in [start.as_slice(), via, test.as_slice(), inner.as_slice()] {
		if let Some((_, instructions)) = lines.split_last() {
			if instructions
				.iter()
				.any(|line| line.starts_with('j') || line.starts_with("ret"))
			{
				return None;
			}
		}
	}
	let Some(c) = coefficient else {
		return Some(());
	};
	let mut trace = Trace {
		values: BTreeMap::new(),
		slot: match c.offset {
			0 => "(%rdi)".into(),
			1..=9 => format!("{}(%rdi)", c.offset),
			_ => format!("{:#x}(%rdi)", c.offset),
		},
		frame_valid: true,
		materializations: 0,
		multiplies: 0,
	};
	trace.visit(start, c, true)?;
	trace.visit(via, c, false)?;
	if trace.materializations != 1 {
		return None;
	}
	// The source register must remain certified at the latch. This establishes
	// the same invariant on every subsequent visit to the loop header.
	let saved: Vec<_> = trace
		.values
		.iter()
		.filter_map(|(&r, &v)| (v == Origin::Pair).then_some(r))
		.collect();
	if saved.is_empty() {
		return None;
	}
	trace.visit(test, c, false)?;
	trace.visit(inner, c, false)?;
	if trace.multiplies != 1
		|| saved
			.iter()
			.any(|r| trace.values.get(r) != Some(&Origin::Pair))
	{
		return None;
	}
	Some(())
}

#[cfg(test)]
pub(in crate::experimental_native) fn fixture(listing: &str, ceiling: usize) {
	let mut blocks = BTreeMap::new();
	let mut number = None;
	for line in listing.lines().map(str::trim) {
		if let Some(n) = block_number(line) {
			number = Some(n);
			blocks.insert(n, Vec::new());
		} else if let Some(n) = number {
			if !line.is_empty() {
				blocks.get_mut(&n).unwrap().push(line);
			}
		}
	}
	let body = blocks
		.values()
		.find(|lines| lines.iter().any(|l| l.starts_with("mulpd ")))
		.unwrap();
	let head = blocks.get(&edges(body)[0]).unwrap();
	// These fixtures fall through to the body on a successful pair and
	// jump back to the header. Uninit directives do not emit an instruction.
	let count = |body: &[&str]| {
		head.iter()
			.chain(body)
			.filter(|l| !l.starts_with("uninit "))
			.count()
	};
	let shorter = |body: &[&str]| count(body) < ceiling;
	if ceiling == 20 {
		let no_reload = |lines: &[&str]| {
			head.iter().chain(lines).all(|line| {
				!line
					.split_once(',')
					.is_some_and(|(src, _)| src.contains("(%rsp)") || src.contains("(%rbp)"))
			})
		};
		assert!(no_reload(body));
		let mut reloaded = body.clone();
		reloaded.insert(0, "movq 8(%rsp), %r10");
		assert!(!no_reload(&reloaded));
	}
	assert!(shorter(body), "fixture must improve on {ceiling}");
	let mut padded = body.clone();
	padded.resize(body.len() + ceiling - count(body), "nop");
	assert_eq!(count(&padded), ceiling);
	assert!(!shorter(&padded));
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(
	listing: &str,
	coefficient: Option<VectorCoefficient>,
) {
	assert!(check(listing, coefficient).is_some());
	let before_mul = |op: &str| listing.replace("mulpd ", &format!("{op}\n  mulpd "));
	for instruction in [
		"cmpq $0x2, %rax",
		"cmovaeq %rax, %rdx",
		"movupd (%rip), %xmm0",
		"xorpd %xmm0, %xmm0",
	] {
		assert!(
			check(&before_mul(instruction), coefficient).is_none(),
			"{instruction}"
		);
	}
	if coefficient.is_some() {
		let at = listing.find("mulpd ").unwrap();
		let copy = listing[..at]
			.lines()
			.rev()
			.map(str::trim)
			.find(|line| line.starts_with("movdqa %xmm"))
			.unwrap();
		let (saved, temporary) = copy
			.strip_prefix("movdqa ")
			.unwrap()
			.split_once(", ")
			.unwrap();
		let clobbered = listing.replace(copy, &format!("movupd (%rax), {saved}\n  {copy}"));
		assert!(check(&clobbered, coefficient).is_none());
		let (mul, rest) = listing[at..].split_once('\n').unwrap();
		let feedback = format!(
			"{}{mul}\n  movdqa {temporary}, {saved}\n{rest}",
			&listing[..at]
		);
		assert!(check(&feedback, coefficient).is_none());
		for changed in [
			listing.replace(mul, &format!("mulpd {temporary}, {temporary}")),
			listing.replace(mul, &format!("mulpd {temporary}, {saved}")),
			listing.replace(copy, &format!("jmp label0\n  {copy}")),
			listing.replace(copy, &format!("block9999:\n  {copy}")),
		] {
			assert!(check(&changed, coefficient).is_none());
		}
		if coefficient.and_then(|c| c.literal) == Some(0) {
			let zero = format!("xorpd {saved}, {saved}");
			for replacement in [
				String::new(),
				format!("orpd {saved}, {saved}"),
				format!("xorpd {temporary}, {saved}"),
				format!("{zero}\n  {zero}"),
			] {
				assert!(check(&listing.replacen(&zero, &replacement, 1), coefficient).is_none());
			}
		}
	}
}
