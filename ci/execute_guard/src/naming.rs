use proc_macro2::{Span, TokenStream, TokenTree};
use quote::ToTokens;
use std::{collections::BTreeMap, collections::HashSet};
use syn::{
	visit::{self, Visit},
	*,
};

struct Scan {
	impl_type: Option<String>,
	hits: Vec<(String, String, String)>,
	owners: Vec<String>,
	kind: &'static str,
	seen: HashSet<(usize, usize, String)>,
}
fn constructor(s: &Signature, imp: Option<&str>) -> bool {
	let name = s.ident.to_string();
	let raw = name.strip_prefix("r#").unwrap_or(&name);
	if s.receiver().is_some() || !(raw == "new" || raw.starts_with("new_")) {
		return false;
	}
	let ReturnType::Type(_, ty) = &s.output else {
		return false;
	};
	let matches = |t: &Type| {
		t.to_token_stream().to_string() == "Self"
			|| Some(t.to_token_stream().to_string().as_str()) == imp
	};
	if matches(ty) {
		return true;
	}
	if let Type::Path(p) = ty.as_ref() {
		if let Some(last) = p.path.segments.last() {
			if matches!(last.ident.to_string().as_str(), "Option" | "Result") {
				if let PathArguments::AngleBracketed(args) = &last.arguments {
					if let Some(GenericArgument::Type(inner)) = args.args.first() {
						return matches(inner);
					}
				}
			}
		}
	}
	false
}
fn compact(s: &str) -> String {
	s.split_whitespace().collect::<Vec<_>>().join(" ")
}
impl Scan {
	fn record(&mut self, sp: Span, s: String, k: &str) {
		let loc = sp.start();
		if self.seen.insert((loc.line, loc.column, s.clone())) {
			self.hits
				.push((self.owners.join("::"), format!("rust.{k}"), s));
		}
	}
	fn id(&mut self, i: &Ident, k: &str) {
		self.record(i.span(), i.to_string(), k)
	}
	fn literal(&mut self, l: &LitStr, extra: Option<&str>) {
		let s = l.value();
		let k = if s.starts_with("--") && s.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) {
			"cli"
		} else if s.starts_with("RNX_") || s.starts_with("RUNE_") {
			"env"
		} else if let Some(k) = extra {
			k
		} else {
			return;
		};
		self.record(l.span(), s, k)
	}
	fn macro_body(&mut self, ts: TokenStream) {
		if ts.is_empty() {
			return;
		}
		if let Ok(f) = parse2::<File>(ts.clone()) {
			self.visit_file(&f);
			return;
		}
		if let Ok(block) = parse2::<Block>(quote::quote!({#ts})) {
			self.visit_block(&block);
			return;
		}
		for tt in ts {
			if let TokenTree::Group(g) = tt {
				self.macro_body(g.stream());
			}
		}
	}
	fn raw(&mut self, ts: TokenStream, env: bool) {
		let mut prev = String::new();
		let mut prev2 = String::new();
		let mut prev3 = String::new();
		let mut prev4 = String::new();
		for (n, tt) in ts.into_iter().enumerate() {
			match &tt {
				TokenTree::Ident(_) => (),
				TokenTree::Literal(_) => {
					if let Ok(l) = parse2::<LitStr>(TokenStream::from(tt.clone())) {
						self.literal(
							&l,
							if env && n == 0 {
								Some("env")
							} else if prev == "=" && matches!(&*prev2, "export_name" | "link_name")
							{
								Some("link")
							} else {
								None
							},
						);
					}
				}
				TokenTree::Group(g) => self.raw(
					g.stream(),
					(prev == "!" && matches!(&*prev2, "env" | "option_env"))
						|| prev == "env" && prev2 == "."
						|| matches!(&*prev, "var" | "var_os")
							&& prev2 == ":"
							&& prev3 == ":"
							&& prev4 == "env",
				),
				_ => (),
			}
			prev4 = prev3;
			prev3 = prev2;
			prev2 = prev;
			prev = if matches!(tt, TokenTree::Group(_)) {
				String::new()
			} else {
				tt.to_string()
			};
		}
	}
}
macro_rules! scoped {
	($f:ident,$t:ident,$key:ident) => {
		fn $f(&mut self, it: &'ast $t) {
			self.id(&it.$key, stringify!($t));
			self.owners.push(it.$key.to_string());
			visit::$f(self, it);
			self.owners.pop();
		}
	};
}
impl<'ast> Visit<'ast> for Scan {
	scoped!(visit_item_struct, ItemStruct, ident);
	scoped!(visit_item_enum, ItemEnum, ident);
	scoped!(visit_item_union, ItemUnion, ident);
	scoped!(visit_item_trait, ItemTrait, ident);
	scoped!(visit_item_type, ItemType, ident);
	scoped!(visit_item_mod, ItemMod, ident);
	scoped!(visit_item_const, ItemConst, ident);
	scoped!(visit_item_static, ItemStatic, ident);
	scoped!(visit_variant, Variant, ident);
	scoped!(visit_trait_item_type, TraitItemType, ident);
	scoped!(visit_impl_item_type, ImplItemType, ident);
	scoped!(visit_trait_item_const, TraitItemConst, ident);
	scoped!(visit_impl_item_const, ImplItemConst, ident);
	fn visit_item_impl(&mut self, it: &'ast ItemImpl) {
		let parent = self
			.impl_type
			.replace(it.self_ty.to_token_stream().to_string());
		let name = if let Some((_, path, _)) = &it.trait_ {
			format!("{} for ", path.to_token_stream())
		} else {
			String::new()
		};
		self.owners.push(compact(&format!(
			"impl {}{}",
			name,
			it.self_ty.to_token_stream()
		)));
		visit::visit_item_impl(self, it);
		self.owners.pop();
		self.impl_type = parent;
	}
	fn visit_item_fn(&mut self, f: &'ast ItemFn) {
		self.id(&f.sig.ident, "fn");
		self.owners.push(f.sig.ident.to_string());
		visit::visit_item_fn(self, f);
		self.owners.pop();
	}
	fn visit_impl_item_fn(&mut self, f: &'ast ImplItemFn) {
		self.id(
			&f.sig.ident,
			if constructor(&f.sig, self.impl_type.as_deref()) {
				"constructor"
			} else {
				"method"
			},
		);
		self.owners.push(f.sig.ident.to_string());
		visit::visit_impl_item_fn(self, f);
		self.owners.pop();
	}
	fn visit_trait_item_fn(&mut self, f: &'ast TraitItemFn) {
		self.id(&f.sig.ident, "trait-method");
		self.owners.push(f.sig.ident.to_string());
		visit::visit_trait_item_fn(self, f);
		self.owners.pop();
	}
	fn visit_foreign_item_fn(&mut self, f: &'ast ForeignItemFn) {
		self.id(&f.sig.ident, "extern-fn");
		self.owners.push(f.sig.ident.to_string());
		visit::visit_foreign_item_fn(self, f);
		self.owners.pop();
	}
	fn visit_fn_arg(&mut self, p: &'ast FnArg) {
		let k = self.kind;
		self.kind = "parameter";
		visit::visit_fn_arg(self, p);
		self.kind = k;
	}
	fn visit_pat_ident(&mut self, p: &'ast PatIdent) {
		self.id(
			&p.ident,
			if self.kind == "parameter" {
				"parameter"
			} else {
				"binding"
			},
		);
		visit::visit_pat_ident(self, p)
	}
	fn visit_field(&mut self, p: &'ast Field) {
		if let Some(i) = &p.ident {
			self.id(i, "field")
		}
		visit::visit_field(self, p)
	}

	fn visit_expr_method_call(&mut self, m: &'ast ExprMethodCall) {
		if m.method == "env" {
			if let Some(Expr::Lit(ExprLit {
				lit: Lit::Str(s), ..
			})) = m.args.first()
			{
				self.literal(s, Some("env"))
			}
		}
		visit::visit_expr_method_call(self, m)
	}
	fn visit_expr_call(&mut self, c: &'ast ExprCall) {
		if let Expr::Path(p) = &*c.func {
			let path = p.path.to_token_stream().to_string().replace(' ', "");
			if ["env::var", "env::var_os", "Command::env"]
				.iter()
				.any(|k| path == *k || path.ends_with(&format!("::{k}")))
			{
				let arg = if path.ends_with("Command::env") { 1 } else { 0 };
				if let Some(Expr::Lit(ExprLit {
					lit: Lit::Str(s), ..
				})) = c.args.get(arg)
				{
					self.literal(s, Some("env"))
				}
			}
		}
		visit::visit_expr_call(self, c)
	}
	fn visit_lit_str(&mut self, l: &'ast LitStr) {
		self.literal(l, None)
	}
	fn visit_attribute(&mut self, a: &'ast Attribute) {
		if a.path().is_ident("doc") {
			return;
		}
		self.raw(a.meta.to_token_stream(), false)
	}
	fn visit_macro(&mut self, m: &'ast Macro) {
		self.macro_body(m.tokens.clone());
		self.raw(
			m.tokens.clone(),
			m.path
				.segments
				.last()
				.is_some_and(|s| s.ident == "env" || s.ident == "option_env"),
		)
	}
	fn visit_ident(&mut self, _: &'ast Ident) {}
	fn visit_item_macro(&mut self, m: &'ast ItemMacro) {
		if let Some(i) = &m.ident {
			self.id(i, "macro-decl")
		}
		visit::visit_item_macro(self, m)
	}
	fn visit_use_rename(&mut self, u: &'ast UseRename) {
		self.id(&u.rename, "alias")
	}
	fn visit_item_extern_crate(&mut self, u: &'ast ItemExternCrate) {
		if let Some((_, i)) = &u.rename {
			self.id(i, "alias")
		}
	}
	fn visit_generic_param(&mut self, g: &'ast GenericParam) {
		match g {
			GenericParam::Type(t) => self.id(&t.ident, "type-param"),
			GenericParam::Const(t) => self.id(&t.ident, "const-param"),
			GenericParam::Lifetime(t) => self.id(&t.lifetime.ident, "lifetime"),
		}
		visit::visit_generic_param(self, g)
	}
	fn visit_foreign_item_static(&mut self, x: &'ast ForeignItemStatic) {
		self.id(&x.ident, "extern-static");
		visit::visit_foreign_item_static(self, x)
	}
	fn visit_foreign_item_type(&mut self, x: &'ast ForeignItemType) {
		self.id(&x.ident, "extern-type");
		visit::visit_foreign_item_type(self, x)
	}
	fn visit_item_trait_alias(&mut self, x: &'ast ItemTraitAlias) {
		self.id(&x.ident, "alias");
		visit::visit_item_trait_alias(self, x)
	}
}

// The file is part of the key. A rename is the only permitted substitution.
type Key = [String; 5];
type Debt = BTreeMap<Key, usize>;
type Check<T> = std::result::Result<T, String>;
const VM: &[(&str, &str)] = &[
	("src/runner.rs", "file::legacy_file"),
	(
		"rune/crates/rune/src/execution/tests/differential.rs",
		"file::legacy_encode",
	),
];

fn components(name: &str) -> Vec<String> {
	let mut words = Vec::new();
	for piece in name
		.trim_start_matches("r#")
		.split(|c: char| !c.is_ascii_alphanumeric())
	{
		let bytes = piece.as_bytes();
		let mut start = 0;
		for i in 1..bytes.len() {
			let (a, b) = (bytes[i - 1], bytes[i]);
			if a.is_ascii_digit() != b.is_ascii_digit()
				|| b.is_ascii_uppercase()
					&& (a.is_ascii_lowercase()
						|| bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase))
			{
				words.push(piece[start..i].to_ascii_lowercase());
				start = i;
			}
		}
		if start < piece.len() {
			words.push(piece[start..].to_ascii_lowercase())
		}
	}
	if let [.., v, n] = words.as_slice() {
		if v == "v" && n.bytes().all(|b| b.is_ascii_digit()) {
			let version = format!("v{n}");
			words.truncate(words.len() - 2);
			words.push(version);
		}
	}
	words.retain(|w| {
		matches!(
			w.as_str(),
			"experimental"
				| "fresh"
				| "new"
				| "old"
				| "stock"
				| "legacy"
				| "compat"
				| "shim"
				| "temporary"
				| "temp"
				| "tmp"
		) || w
			.strip_prefix('v')
			.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
	});
	words
}
fn add(d: &mut Debt, path: &str, owner: &str, kind: &str, s: &str) {
	let ctor = kind == "rust.constructor";
	let kind = if ctor { "rust.method" } else { kind };
	for hit in components(s).into_iter().skip(usize::from(ctor)) {
		*d.entry([path.into(), owner.into(), kind.into(), s.into(), hit])
			.or_default() += 1;
	}
}
fn inspect(d: &mut Debt, path: &str, source: &str) -> Check<()> {
	if !valid_path(path) {
		return Err(format!("bad-path {path}"));
	}
	let mut segs = path.split('/').peekable();
	while let Some(s) = segs.next() {
		if segs.peek().is_some() {
			add(d, path, "file", "path.directory", s)
		} else {
			add(
				d,
				path,
				"file",
				"path.file",
				std::path::Path::new(s)
					.file_stem()
					.unwrap()
					.to_str()
					.unwrap(),
			)
		}
	}
	if path.ends_with(".rs") {
		let file =
			parse_file(source).map_err(|e| format!("{path}: {:?}: {e}", e.span().start()))?;
		let mut scan = Scan {
			impl_type: None,
			hits: vec![],
			owners: vec!["file".into()],
			kind: "ident",
			seen: HashSet::new(),
		};
		scan.visit_file(&file);
		for (owner, k, s) in scan.hits {
			add(d, path, &owner, &k, &s)
		}
	}
	Ok(())
}
fn valid_path(s: &str) -> bool {
	!s.contains(['*', '?', '[', ']', '\\', '\0'])
		&& s.split('/').all(|x| !matches!(x, "" | "." | ".."))
}
fn escape(s: &str) -> String {
	s.replace('%', "%25")
		.replace('\t', "%09")
		.replace('\n', "%0A")
		.replace('\r', "%0D")
}
fn decode(s: &str) -> Check<String> {
	let v = s
		.replace("%09", "\t")
		.replace("%0A", "\n")
		.replace("%0D", "\r")
		.replace("%25", "%");
	if escape(&v) != s {
		return Err("bad-escape".into());
	}
	Ok(v)
}
fn encode(d: &Debt) -> String {
	use std::fmt::Write;
	let mut s = String::new();
	let mut group = "";
	for ([file, owner, k, name, c], n) in d {
		if file != group {
			writeln!(s, "@\t{}", escape(file)).unwrap();
			group = file
		}
		writeln!(
			s,
			"{}\t{}\t{}\t{}\t{n}",
			escape(owner),
			escape(k),
			escape(name),
			escape(c)
		)
		.unwrap();
	}
	s
}
fn count(n: &str) -> Check<usize> {
	n.parse::<usize>()
		.ok()
		.filter(|v| *v > 0 && v.to_string() == n)
		.ok_or_else(|| "bad-count".into())
}
fn parse_debt(s: &str) -> Check<Debt> {
	if s.len() >= 800_000 {
		return Err("size cap".into());
	}
	let mut d = Debt::new();
	let mut file = String::new();
	for row in s.lines() {
		match row.split('\t').collect::<Vec<_>>().as_slice() {
			["@", p] => {
				file = decode(p)?;
				if !valid_path(&file) {
					return Err("bad-path".into());
				}
			}
			[owner, k, name, c, n] if !file.is_empty() && ![owner, k, name, c].contains(&&"") => {
				let key = [
					file.clone(),
					decode(owner)?,
					decode(k)?,
					decode(name)?,
					decode(c)?,
				];
				if d.insert(key, count(n)?).is_some() {
					return Err("duplicate".into());
				}
			}
			_ => return Err("bad-row".into()),
		}
	}
	if encode(&d) != s {
		return Err("noncanonical".into());
	}
	Ok(d)
}
fn check_entries(mut need: Debt, entries: &str, vm: &[(&str, &str)]) -> Check<()> {
	let mut seen = HashSet::new();
	if !entries.is_empty() && !entries.ends_with('\n') || entries.contains('\r') {
		return Err("noncanonical".into());
	}
	for row in entries.lines() {
		let fields = row.split('\t').map(decode).collect::<Check<Vec<_>>>()?;
		let [path, owner, k, name, c, n, category, reason] = fields.as_slice() else {
			return Err("bad-entry".into());
		};
		if !valid_path(path) {
			return Err("bad-path".into());
		}
		if reason.trim().is_empty() {
			return Err("missing-reason".into());
		}
		let key = [
			path.clone(),
			owner.clone(),
			k.clone(),
			name.clone(),
			c.clone(),
		];
		if !seen.insert(key.clone()) {
			return Err("duplicate".into());
		}
		let expected = need.remove(&key).ok_or_else(|| format!("stale {key:?}"))?;
		if count(n)? != expected {
			return Err("bad-count".into());
		}
		match category.as_str() {
			"vm" if c == "legacy" => {
				if !vm.contains(&(path, owner)) {
					return Err("unlisted-owner".into());
				}
			}
			"states" if matches!(c.as_str(), "old" | "new") && reason.contains(c) => (),
			"storage" if matches!(c.as_str(), "temporary" | "temp" | "tmp") => (),
			"format" | "abi" if c.starts_with('v') && reason.contains(c) => (),
			"upstream" if c != "legacy" => (),
			_ => return Err("bad-category".into()),
		}
	}
	if need.is_empty() {
		Ok(())
	} else {
		Err(format!("uncovered {need:?}"))
	}
}
fn carry(prior: &Debt, current: &Debt, diff: &str) -> Check<(Debt, Debt)> {
	let mut moves = BTreeMap::new();
	let mut ends = HashSet::new();
	let mut fields = diff.split_terminator('\0');
	let mut take = || fields.next().ok_or("short diff");
	// Git emits NUL-delimited status, source and (for a rename) destination.
	while let Ok(status) = take() {
		let src = take()?;
		if !ends.insert(src) {
			return Err("duplicate endpoint".into());
		}
		if status.starts_with('R')
			&& status.len() == 4
			&& status[1..]
				.parse::<u8>()
				.is_ok_and(|n| (50..=100).contains(&n))
		{
			let dst = take()?;
			if !ends.insert(dst) {
				return Err("duplicate endpoint".into());
			}
			moves.insert(src, dst);
		} else if !matches!(status, "A" | "M" | "D" | "T") {
			return Err("bad diff".into());
		}
	}
	let mut debt = Debt::new();
	let mut need = current.clone();
	for (key, n) in prior {
		let mut key = key.clone();
		if let Some(dst) = moves.get(key[0].as_str()) {
			key[0] = dst.to_string()
		}
		if let Some(left) = need.get_mut(&key) {
			let used = (*left).min(*n);
			*left -= used;
			debt.insert(key, used);
		}
	}
	need.retain(|_, v| *v > 0);
	Ok((debt, need))
}

pub fn check(data: &str) -> Check<()> {
	let mut fields = data.split_terminator('\0');
	let mut take = || fields.next().ok_or("short naming stream");
	let mut prior = None;
	let mut current = Debt::new();
	loop {
		match take()? {
			"tree" => {
				let rev = take()?;
				let diff = take()?.replace('\u{1f}', "\0");
				let names = take()?.split_terminator('\n').collect::<HashSet<_>>();
				current.retain(|k, _| !names.contains(k[0].as_str()));
				let total = take()?.parse::<usize>().map_err(|_| "bad inventory size")?;
				let mut seen = HashSet::new();
				for _ in 0..total {
					let path = take()?;
					if !seen.insert(path) {
						return Err("duplicate file".into());
					}
					inspect(&mut current, path, take()?)?;
					loop {
						match take()? {
							"done" => break,
							"decl" => (),
							_ => return Err("bad declaration frame".into()),
						}
						let owner = take()?;
						let kind = take()?;
						let spelling = take()?;
						let _line = take()?;
						add(&mut current, path, owner, kind, spelling);
					}
				}
				let mode = take()?;
				let baseline = take()?;
				let entries = take()?;
				let debt = if let Some(last) = &prior {
					let (survives, need) = carry(last, &current, &diff)?;
					if mode == "generate" {
						print!("{}", encode(&survives));
					} else if mode != "plan" && parse_debt(baseline)? != survives {
						return Err(format!("{rev}: baseline differs from surviving debt"));
					}
					check_entries(need, entries, VM).map_err(|e| format!("{rev}: {e}"))?;
					survives
				} else {
					current.clone()
				};
				eprintln!(
					"naming {rev}: {} keys, {} bytes",
					debt.len(),
					encode(&debt).len()
				);
				prior = Some(debt);
			}
			"end" if prior.is_some() && take().is_err() => return Ok(()),
			_ => return Err("bad naming stream".into()),
		}
	}
}

#[test]
fn differential_vm_owner_follows_the_module() {
	let path = "rune/crates/rune/src/execution/tests/differential.rs";
	let owner = "file::legacy_encode";
	let check = |file: &str, scope: &str| {
		let key = [file, scope, "rust.binding", "legacy_buffer", "legacy"].map(String::from);
		let entry =
			format!("{file}\t{scope}\trust.binding\tlegacy_buffer\tlegacy\t1\tvm\tdifferential\n");
		check_entries(Debt::from([(key, 1)]), &entry, VM)
	};
	check(path, owner).unwrap();
	assert_eq!(check("src/runner.rs", owner).unwrap_err(), "unlisted-owner");
	assert_eq!(
		check(path, "file::legacy_file").unwrap_err(),
		"unlisted-owner"
	);
}
