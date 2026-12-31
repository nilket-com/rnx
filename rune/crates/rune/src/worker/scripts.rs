//! Which modules in Rune, of those that the context brings, a source names.

use crate::alloc::prelude::*;
use crate::alloc::{self, Vec};
use crate::ast::Kind;
use crate::compile::Script;
use crate::grammar::Tree;

/// The scripts that paths and imports in `tree` can lead to.
///
/// A path to one starts with the name of its crate. After `plot::` this is the
/// one that is named next, or each one that a group names, and all of them
/// after `*`. An import of the crate itself can give it another name, so it
/// leads to all of them too. A name in a comment or in a string is none.
pub(super) fn named<'a>(
	scripts: &'a [Script],
	source: &str,
	tree: &Tree,
) -> alloc::Result<Vec<&'a Script>> {
	let mut named = Vec::new();
	let mut tokens = tree
		.walk()
		.filter(|node| !node.has_children())
		.map(|node| (node.kind(), node.span()))
		.peekable();
	let text = |span: crate::ast::Span| source.get(span.range()).unwrap_or_default();
	let mut import = false;

	while let Some((kind, span)) = tokens.next() {
		match kind {
			K![use] => import = true,
			K![;] => import = false,
			_ => {}
		}

		if !matches!(kind, K![ident]) || !scripts.iter().any(|s| *s.krate == *text(span)) {
			continue;
		}

		let krate = text(span);
		let of_crate = scripts.iter().filter(|s| *s.krate == *krate);

		if tokens.next_if(|(kind, _)| matches!(kind, K![::])).is_none() {
			if import {
				named.try_extend(of_crate)?;
			}

			continue;
		}

		let mut depth = 0usize;

		while let Some(&(kind, span)) = tokens.peek() {
			match kind {
				Kind::Open(..) => depth += 1,
				Kind::Close(..) => depth = depth.saturating_sub(1),
				K![*] => named.try_extend(of_crate.clone())?,
				K![ident] => {
					let name = text(span);
					named.try_extend(of_crate.clone().filter(|s| *s.name == *name))?;
				}
				_ if depth == 0 => break,
				_ => {}
			}

			tokens.next();

			if depth == 0 {
				break;
			}
		}
	}

	Ok(named)
}
