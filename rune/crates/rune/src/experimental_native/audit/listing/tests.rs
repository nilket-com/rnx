use super::{scan, Counts, Patterns, PATTERNS};
use std::prelude::rust_2021::*;

// The listing predicates from the published audit, evaluated independently
// for every listing reaching check() in a test build.
pub(super) fn original(vcode: &str) -> Result<Counts, &str> {
	if vcode.is_empty() {
		return Err("no lowered listing");
	}
	let mut rip = 0;
	let mut stack = 0;
	for line in vcode.lines() {
		if line.contains("(%rip)") {
			rip += 1;
			if line.trim_start().starts_with("mov") && line.trim_end().ends_with("(%rip)") {
				return Err(line.trim());
			}
		}
		if line.contains("(%rsp)") || line.contains("(%rbp)") {
			stack += 1;
		}
		let lower = line.trim().to_ascii_lowercase();
		let mnemonic = lower.split_whitespace().next().unwrap_or("");
		if mnemonic.starts_with("ud2")
			|| mnemonic.contains("trap")
			|| mnemonic.starts_with("call")
			|| mnemonic.starts_with("idiv")
			|| (mnemonic.starts_with("div") && mnemonic != "divsd")
			|| mnemonic.contains("probestack")
			|| mnemonic.starts_with("jmp_unknown")
			|| mnemonic.starts_with("return_call")
		{
			return Err(line.trim());
		}
	}
	Ok(Counts {
		lines: vcode.lines().count(),
		rip,
		stack,
	})
}

#[test]
fn observations_include_refusal_order_original_spelling_and_line_endings() {
	for text in [
		"",
		"\n\n",
		"bare\r",
		"movQ x, (%rip)\r\nUD2",
		"MOVq x,(%rip)",
		"x (%rip) (%rip) (%rsp) (%rbp)\n  \t",
		"nop trap\nVÜTrAp_X\targ",
		"xxPrObEstAck2",
		"CaLl_indirect a",
		"\u{2003}IDIVq\u{a0}arg\r\n",
		"Div",
		"divsd %xmm0, %xmm1",
		"DIVSDx",
		"divq",
		"jMp_UnKnOwN_x",
		"ReTuRn_CaLl",
		"return-call",
		"uD2b",
		"mov x,(%rip)\ncall",
		"call\nmov x,(%rip)",
		"a (\n%rip)\u{a0}",
		"İDIV trap",
		"\n\r\n\n",
	] {
		assert_eq!(super::check(text), original(text), "{text:?}");
	}
}

// Callgrind toggles collection at this boundary. Allocation, placement,
// comparison with stock and assertion formatting are outside the count.
#[inline(never)]
fn measured_scan<'a>(text: &'a str, patterns: &Patterns) -> Result<Counts, &'a str> {
	scan(std::hint::black_box(text), std::hint::black_box(patterns))
}

#[test]
fn listing_and_patterns_at_page_offsets() {
	const PAGE: usize = 4096;
	let text = "block0:\r\n  movq (%rip), %rax\n\taddq 8(%rsp), (%rbp)\n\u{a0}return\n";
	let patterns = std::vec![PATTERNS; PAGE];
	let mut backing = std::vec![0; PAGE + text.len()];
	let offsets = [(0, 0), (1, 19), (31, 4092), (4081, 1), (4095, 4095)];
	let selected = std::env::var("RNX_AUDIT_OFFSET_CASE")
		.ok()
		.map(|s| s.parse::<usize>().unwrap());
	assert!(selected.is_none_or(|i| i < offsets.len()));
	for (i, (listing_offset, pattern_offset)) in offsets.into_iter().enumerate() {
		if selected.is_some_and(|n| n != i) {
			continue;
		}
		let start = (listing_offset + PAGE - backing.as_ptr() as usize % PAGE) % PAGE;
		let slice = &mut backing[start..start + text.len()];
		slice.copy_from_slice(text.as_bytes());
		let placed = std::str::from_utf8(slice).unwrap();
		let needles = patterns
			.iter()
			.find(|p| *p as *const Patterns as usize % PAGE == pattern_offset)
			.unwrap();
		assert_eq!(placed.as_ptr() as usize % PAGE, listing_offset);
		assert_eq!(measured_scan(placed, needles), original(text));
	}
}
