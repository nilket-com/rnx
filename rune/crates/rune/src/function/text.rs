//! C14 closed provider policy. Registration is constant work; no handler is invoked.
use crate::runtime as rt;
use crate::{Hash, TypeHash};
pub(crate) mod parse;

// The Method bits occupy the positions below this one.
const PARSE: u16 = 1 << 15;

/// Private provider markers of the std modules.
pub(crate) mod marker {
	pub(crate) const STRING: u8 = 1;
	pub(crate) const RANGES: u8 = 1 << 1;
}

/// `split_once` asks these about its operands before it calls a function.
pub(crate) const SPLITS_BY_FUNCTION: u32 = 0x8000_3210;
/// Splits at the character that a `Chars` iterator gave last.
pub(crate) const SPLIT_AT_CHAR: u32 = 0x8000_3211;
/// Holds the function of `split_once` for as long as its result lives.
pub(crate) const HOLD_FUNCTION: u32 = 0x8000_3214;
/// Checks the string of a split that is named by its path.
pub(crate) const SPLIT_OPERAND: u32 = 0x8000_3213;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Method {
	Split,
	Replace,
	StartsWith,
	EndsWith,
	Contains,
	Trim,
	TrimEnd,
	ToLowercase,
	ToUppercase,
	CharAt,
	SplitOnce,
	SplitStr,
}
impl Method {
	pub(crate) const ALL: [Self; 12] = [
		Self::Split,
		Self::Replace,
		Self::StartsWith,
		Self::EndsWith,
		Self::Contains,
		Self::Trim,
		Self::TrimEnd,
		Self::ToLowercase,
		Self::ToUppercase,
		Self::CharAt,
		Self::SplitOnce,
		Self::SplitStr,
	];
	#[cfg(test)]
	pub(crate) const fn name(self) -> &'static str {
		match self {
			Self::Split => "split",
			Self::Replace => "replace",
			Self::StartsWith => "starts_with",
			Self::EndsWith => "ends_with",
			Self::Contains => "contains",
			Self::Trim => "trim",
			Self::TrimEnd => "trim_end",
			Self::ToLowercase => "to_lowercase",
			Self::ToUppercase => "to_uppercase",
			Self::CharAt => "char_at",
			Self::SplitOnce => "split_once",
			Self::SplitStr => "split_str",
		}
	}
	#[inline]
	pub(crate) fn from_name(s: &str) -> Option<Self> {
		Some(match s.as_bytes() {
			b"split" => Self::Split,
			b"replace" => Self::Replace,
			b"starts_with" => Self::StartsWith,
			b"ends_with" => Self::EndsWith,
			b"contains" => Self::Contains,
			b"trim" => Self::Trim,
			b"trim_end" => Self::TrimEnd,
			b"to_lowercase" => Self::ToLowercase,
			b"to_uppercase" => Self::ToUppercase,
			b"char_at" => Self::CharAt,
			b"split_once" => Self::SplitOnce,
			b"split_str" => Self::SplitStr,
			_ => return None,
		})
	}
	pub(crate) const fn hash(self) -> Hash {
		let a = match self {
			Self::Split => crate::hash_in!(crate, ::std::string::String.split),
			Self::Replace => crate::hash_in!(crate, ::std::string::String.replace),
			Self::StartsWith => crate::hash_in!(crate, ::std::string::String.starts_with),
			Self::EndsWith => crate::hash_in!(crate, ::std::string::String.ends_with),
			Self::Contains => crate::hash_in!(crate, ::std::string::String.contains),
			Self::Trim => crate::hash_in!(crate, ::std::string::String.trim),
			Self::TrimEnd => crate::hash_in!(crate, ::std::string::String.trim_end),
			Self::ToLowercase => crate::hash_in!(crate, ::std::string::String.to_lowercase),
			Self::ToUppercase => crate::hash_in!(crate, ::std::string::String.to_uppercase),
			Self::CharAt => crate::hash_in!(crate, ::std::string::String.char_at),
			Self::SplitOnce => crate::hash_in!(crate, ::std::string::String.split_once),
			Self::SplitStr => crate::hash_in!(crate, ::std::string::String.split_str),
		};
		Hash::new(a.into_inner() ^ crate::alloc::String::HASH.into_inner() ^ 0x5ea7_7ffb_cdf5_f302)
	}
	pub(crate) fn from_hash(h: Hash) -> Option<Self> {
		Self::ALL.into_iter().find(|m| m.hash() == h)
	}
	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::ALL.into_iter().find(|m| m.id() == id)
	}
	/// `split_str` is another name of `split`.
	pub(crate) const fn splits(self) -> bool {
		matches!(self, Self::Split | Self::SplitStr)
	}
	pub(crate) fn split_name(name: Hash) -> bool {
		name == Self::Split.hash() || name == Self::SplitStr.hash()
	}
	/// `String::split` or `String::split_str`.
	pub(crate) fn split_path(hash: Hash) -> Option<Self> {
		[Self::Split, Self::SplitStr]
			.into_iter()
			.find(|m| hash == Hash::associated_function(crate::alloc::String::HASH, m.hash()))
	}
	pub(crate) const fn bit(self) -> u16 {
		1 << self as u8
	}
	pub(crate) const fn arity(self) -> u32 {
		match self {
			Self::Trim | Self::TrimEnd | Self::ToLowercase | Self::ToUppercase => 1,
			Self::Replace => 3,
			_ => 2,
		}
	}
	pub(crate) const fn id(self) -> u32 {
		if self as u32 <= Self::Trim as u32 {
			0x8000_0060 + self as u32
		} else {
			0x8000_3200 + self as u32
		}
	}
}
pub(crate) const fn split_hash(string: bool) -> Hash {
	if string {
		crate::modules::string::Split::<crate::alloc::String>::HASH
	} else {
		crate::modules::string::Split::<char>::HASH
	}
}
/// The position of a range type among the six.
fn range_position(h: Hash) -> Option<usize> {
	const R: [Hash; 6] = [
		rt::Range::HASH,
		rt::RangeFrom::HASH,
		rt::RangeFull::HASH,
		rt::RangeInclusive::HASH,
		rt::RangeTo::HASH,
		rt::RangeToInclusive::HASH,
	];
	R.iter().position(|r| *r == h)
}
pub(crate) fn range(h: Hash) -> bool {
	range_position(h).is_some()
}
pub(crate) fn collect_hash() -> Hash {
	Hash::ident("collect").with_function_parameters(Hash::parameters([rt::Vec::HASH]))
}
#[derive(Default)]
pub(crate) struct State {
	pending: u8,
	certified: u16,
	closed: u16,
	/// The range types whose `contains` is the std registration.
	ranges: u8,
	collect: u8,
}
impl State {
	pub(crate) fn parse_ready(&self) -> bool {
		self.pending == 0 && self.certified & PARSE != 0
	}

	pub(crate) fn begin_module(&mut self, p: u8) -> u8 {
		core::mem::replace(&mut self.pending, p)
	}
	pub(crate) fn finish_module(&mut self, p: u8) {
		// The marked String module installs the parse methods together.
		if self.pending & marker::STRING != 0 {
			self.certified |= PARSE;
		}
		self.pending = p;
	}
	pub(crate) fn begin(&mut self, m: Method, receiver: Hash, plain: bool) -> bool {
		let marker = if m == Method::Contains && range(receiver) {
			marker::RANGES
		} else if receiver == crate::alloc::String::HASH {
			marker::STRING
		} else {
			0
		};
		let builtin = plain && self.pending & marker != 0;
		if !builtin && crate::function::iter::representable(receiver) {
			self.closed |= m.bit();
		}
		builtin
	}
	pub(crate) fn installed(&mut self, m: Method, receiver: Hash) {
		match range_position(receiver) {
			Some(at) => self.ranges |= 1 << at,
			None => self.certified |= m.bit(),
		}
	}
	pub(crate) fn ready(&self, m: Method) -> bool {
		self.pending == 0
			&& self.closed & m.bit() == 0
			&& self.certified & m.bit() != 0
			&& (m != Method::Contains || self.ranges == 0x3f)
	}
	pub(crate) fn collect_installed(&mut self, receiver: Hash, plain_trait: bool) {
		if self.pending & marker::STRING != 0 && plain_trait {
			if receiver == split_hash(true) {
				self.collect |= 1;
			}
			if receiver == split_hash(false) {
				self.collect |= 2;
			}
		}
	}
	pub(crate) fn collect_ready(&self) -> bool {
		self.pending == 0 && self.collect == 3
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn hashes() {
		for m in Method::ALL {
			assert_eq!(m.hash(), Hash::ident(m.name()));
		}
		assert_ne!(split_hash(true), split_hash(false));
	}
}
