//! Inspect the lowered text without allocating a lowercase copy or using
//! substring routines whose short-input paths depend on operand alignment.
use std::prelude::rust_2021::*;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
	pub(super) lines: usize,
	pub(super) rip: usize,
	pub(super) stack: usize,
}

// Fixed-size comparisons can load just the specified bytes, including at a
// page boundary. Keeping the text together also lets the offset control move
// the actual search operands independently of the listing.
#[derive(Clone, Copy)]
struct Patterns {
	rip: [u8; 6],
	rsp: [u8; 6],
	rbp: [u8; 6],
	mov: [u8; 3],
	ud2: [u8; 3],
	trap: [u8; 4],
	call: [u8; 4],
	idiv: [u8; 4],
	div: [u8; 3],
	probestack: [u8; 10],
	jmp_unknown: [u8; 11],
	return_call: [u8; 11],
}

const PATTERNS: Patterns = Patterns {
	rip: *b"(%rip)",
	rsp: *b"(%rsp)",
	rbp: *b"(%rbp)",
	mov: *b"mov",
	ud2: *b"ud2",
	trap: *b"trap",
	call: *b"call",
	idiv: *b"idiv",
	div: *b"div",
	probestack: *b"probestack",
	jmp_unknown: *b"jmp_unknown",
	return_call: *b"return_call",
};

fn starts_folded<const N: usize>(text: &[u8], lowercase: &[u8; N]) -> bool {
	text.first_chunk::<N>().is_some_and(|prefix| {
		prefix
			.iter()
			.zip(lowercase)
			.all(|(a, b)| a.to_ascii_lowercase() == *b)
	})
}

fn forbidden(word: &[u8], p: &Patterns) -> bool {
	let prefix = match word.first().map(u8::to_ascii_lowercase) {
		Some(b'u') => starts_folded(word, &p.ud2),
		Some(b'c') => starts_folded(word, &p.call),
		Some(b'i') => starts_folded(word, &p.idiv),
		Some(b'd') => starts_folded(word, &p.div) && !word.eq_ignore_ascii_case(b"divsd"),
		Some(b'j') => starts_folded(word, &p.jmp_unknown),
		Some(b'r') => starts_folded(word, &p.return_call),
		_ => false,
	};
	prefix
		|| word
			.iter()
			.enumerate()
			.any(|(i, byte)| match byte.to_ascii_lowercase() {
				b't' => starts_folded(&word[i..], &p.trap),
				b'p' => starts_folded(&word[i..], &p.probestack),
				_ => false,
			})
}

impl Counts {
	fn line<'a, const VECTOR: bool>(
		&mut self,
		line: &'a str,
		rip: bool,
		stack: bool,
		p: &Patterns,
	) -> Result<(), &'a str> {
		let trimmed = line.trim();
		if rip
			&& trimmed.as_bytes().first_chunk() == Some(&p.mov)
			&& trimmed.as_bytes().last_chunk() == Some(&p.rip)
		{
			return Err(trimmed);
		}
		let mnemonic = trimmed.split_whitespace().next().unwrap_or("");
		if forbidden(mnemonic.as_bytes(), p) && !(VECTOR && mnemonic.eq_ignore_ascii_case("divpd"))
		{
			return Err(trimmed);
		}
		self.lines += 1;
		self.rip += usize::from(rip);
		self.stack += usize::from(stack);
		Ok(())
	}
}

fn scan<'a>(text: &'a str, p: &Patterns) -> Result<Counts, &'a str> {
	scan_for::<false>(text, p)
}
pub(super) fn vector_division(text: &str) -> Result<Counts, &str> {
	scan_for::<true>(text, &PATTERNS)
}
fn scan_for<'a, const VECTOR: bool>(text: &'a str, p: &Patterns) -> Result<Counts, &'a str> {
	if text.is_empty() {
		return Err("no lowered listing");
	}
	let mut counts = Counts::default();
	let mut start = 0;
	let mut rip = false;
	let mut stack = false;
	// LF and '(' are single-byte UTF-8 characters. A register marker
	// contains no LF, so a match cannot straddle two lines.
	for (i, &byte) in text.as_bytes().iter().enumerate() {
		match byte {
			b'(' => {
				if let Some(marker) = text.as_bytes()[i..].first_chunk::<6>() {
					rip |= marker == &p.rip;
					stack |= marker == &p.rsp || marker == &p.rbp;
				}
			}
			b'\n' => {
				counts.line::<VECTOR>(&text[start..i], rip, stack, p)?;
				start = i + 1;
				rip = false;
				stack = false;
			}
			_ => {}
		}
	}
	if start < text.len() {
		counts.line::<VECTOR>(&text[start..], rip, stack, p)?;
	}
	Ok(counts)
}

pub(super) fn check(text: &str) -> Result<Counts, &str> {
	let result = scan(text, &PATTERNS);
	#[cfg(test)]
	assert_eq!(result, tests::original(text));
	result
}

#[cfg(test)]
mod tests;
