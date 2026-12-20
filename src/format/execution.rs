//! Borrow the execution heap while using the existing output policy and tokens.
use super::*;
use rune::execution::heap::{ValueView, ViewKind};

pub(crate) fn render(
	node: ValueView<'_, '_>,
	fields: Option<&Fields>,
	limits: &Limits,
	styled: bool,
) -> Result<String, String> {
	let (text, spans) = document(node, fields, limits, styled)?;
	Ok(presentation::paint(&text, &spans, styled).into_owned())
}

pub(crate) fn document(
	node: ValueView<'_, '_>,
	fields: Option<&Fields>,
	limits: &Limits,
	styled: bool,
) -> Result<(String, Vec<presentation::Span>), String> {
	document_with(fields, limits, styled, |r| r.node(Node::Execution(node), 1))
}

pub(crate) fn file_result(
	value: rune::execution::execute::FileResult<'_>,
	limits: &Limits,
	styled: bool,
) -> Result<String, String> {
	use rune::execution::execute::FileResult;
	let text = match value {
		FileResult::Bytes(prefix, len) => return file_bytes(prefix, len, limits, styled),
		FileResult::Signed(n) => n.to_string(),
		FileResult::Unsigned(n) => n.to_string(),
	};
	let (text, spans) = document_with(None, limits, styled, |r| {
		r.token(&text, Style::Number);
		Ok(())
	})?;
	Ok(presentation::paint(&text, &spans, styled).into_owned())
}

pub(crate) fn file_bytes(
	bytes: &[u8],
	len: usize,
	limits: &Limits,
	styled: bool,
) -> Result<String, String> {
	let (text, spans) = document_with(None, limits, styled, |r| {
		r.marked(Style::Literal, |r| r.bytes(bytes, len));
		Ok(())
	})?;
	Ok(presentation::paint(&text, &spans, styled).into_owned())
}

fn document_with(
	fields: Option<&Fields>,
	limits: &Limits,
	styled: bool,
	write: impl FnOnce(&mut Renderer<'_>) -> Result<(), String>,
) -> Result<(String, Vec<presentation::Span>), String> {
	let mut renderer = Renderer {
		out: String::new(),
		spans: Vec::new(),
		styled,
		fields,
		limits,
		path: Vec::new(),
		truncated: false,
		work: Work::default(),
		failure: None,
	};
	write(&mut renderer)?;
	if let Some(reason) = renderer.failure {
		return Err(reason);
	}
	if renderer.truncated {
		renderer.out.push_str(&format!(
			" …(output truncated at {} bytes)",
			limits.total_bytes
		));
	}
	Ok((renderer.out, renderer.spans))
}

/// A propagated error is the whole entry result, outside the session tuple.
pub(crate) fn entry_error<'v, 's>(
	root: &ValueView<'v, 's>,
) -> rune::execution::error::Result<Option<ValueView<'v, 's>>> {
	if matches!(root.kind()?, ViewKind::Result { ok: false }) {
		Ok(Some(root.child(0)?))
	} else {
		Ok(None)
	}
}

/// Registered native errors can provide a checked display. Other values use
/// the same bounded diagnostic text as file execution.
pub(crate) fn entry_error_text(
	payload: ValueView<'_, '_>,
	fields: &Fields,
) -> Result<String, String> {
	let fault = |e: rune::execution::error::Error| format!("{e:?}");
	if matches!(
		payload.kind().map_err(fault)?,
		ViewKind::Opaque(rune::execution::value::Type::Host(_))
	) {
		return checked_host_display(&payload, Limits::preview().total_bytes);
	}
	error_text(payload, Some(fields))
}

pub(crate) fn checked_host_display(
	value: &ValueView<'_, '_>,
	budget: usize,
) -> Result<String, String> {
	let outcome = value
		.display_host(budget)
		.map(|s| s.to_string())
		.map_err(|e| format!("{e:?}"));
	let label = format!(
		"<{}>",
		value.host_type_name().map_err(|e| format!("{e:?}"))?
	);
	Ok(crate::present::finish(outcome, &label, budget))
}

pub(crate) fn error_text(
	node: ValueView<'_, '_>,
	fields: Option<&Fields>,
) -> Result<String, String> {
	let limits = Limits::preview();
	if let ViewKind::String(text) = node
		.kind()
		.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?
	{
		let mut out = String::new();
		let consumed = terminal_safe_into(text, limits.string_bytes, &mut out);
		if consumed < text.len() {
			out.push_str(&format!("…(+{} bytes)", text.len() - consumed));
		}
		Ok(out)
	} else {
		render(node, fields, &limits, false)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rune::execution::{
		execute::Executor,
		frontend,
		heap::{FormatLimits, Limits as HeapLimits, Store, ViewLimits},
		value::Type,
	};
	use rune::{Context, Diagnostics, Hash, Source, Sources};
	#[test]
	fn file_byte_prefix_uses_stock_escaping_and_omitted_length() {
		let bytes = [b'a', b'"', b'\\', 0, 255];
		let limits = Limits::complete();
		assert_eq!(
			file_bytes(&bytes, bytes.len(), &limits, false).unwrap(),
			r#"b"a\"\\\x00\xff""#
		);
		let short = Limits {
			string_bytes: 1,
			..limits
		};
		assert_eq!(
			file_bytes(&bytes[..1], bytes.len(), &short, false).unwrap(),
			"b\"a\"…(+4 bytes)"
		);
	}

	fn sources(text: &str) -> Sources {
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		sources
	}
	#[test]
	fn borrowed_shapes_share_legacy_rendering_for_full_preview_and_styled_output() {
		let context = Context::with_default_modules().unwrap();
		for body in [
			"i64",
			"()",
			"true",
			"-7",
			"2.5",
			"-0.0",
			"'界'",
			"\"hello\\n界\\u{1b}\"",
			"[1,2,3]",
			"(1,)",
			"(1,2)",
			"#{z:2,a:1}",
			"Some(None)",
			"Ok(Err(\"error\"))",
			"||42",
			"1..4",
			"[1,2].iter()",
			"std::cmp::Ordering::Less",
			"struct P;P",
			"struct P;P()",
			"struct PPair(a,b);PPair(1,2)",
			"struct PFields{value}PFields{value:3}",
			"enum E{V{value}}E::V{value:3}",
			"let a=[1,2];[a,a]",
			"let a=[];a.push(a);a",
			"let a=[];let b=[];a.push(b);b.push(a);a",
			"let a=[1];drop(a);a",
			"let a=\"ab\";drop(a);a",
			"let a=#{f:[1]};drop(a);a",
			"let a=([1],);drop(a);a",
			"let a=Some([1]);drop(a);a",
			"let a=Ok([1]);drop(a);a",
			"struct P{f}let a=P{f:[1]};drop(a);a",
			"let a=[1];let b=[a];drop(a);b",
			"let a=[1];drop(a);Err(a)",
			"let a=[1,2].iter();drop(a);a",
			"let a=(0..4).iter();drop(a);a",
		] {
			let text = format!("pub fn main(args){{{body}}}");
			let mut legacy = rune::prepare(&mut sources(&text))
				.with_context(&context)
				.build_vm()
				.unwrap();
			let legacy = legacy
				.call(["main"], (rune::to_value(Vec::<String>::new()).unwrap(),))
				.unwrap();
			let program =
				frontend::compile(&mut sources(&text), &context, &mut Diagnostics::new(), 1)
					.unwrap();
			let mut fields = Fields::default();
			crate::declared::into_fields(&text, &mut fields);
			for native in [false, true] {
				let mut store = Store::new(HeapLimits::default()).unwrap();
				let args = store.root_list(Type::Vec, &[]).unwrap();
				let mut executor = Executor::new().unwrap();
				executor.set_native_enabled(native);
				executor.set_format_limits(FormatLimits::permissive());
				executor
					.set_host_runtime(Some(context.execution_runtime().unwrap()))
					.unwrap();
				let root = executor
					.prepare(
						&program,
						&mut store,
						program.function(Hash::type_hash(["main"])).unwrap(),
						&[&args],
					)
					.unwrap()
					.invoke(100_000)
					.unwrap();
				for limits in [Limits::preview(), Limits::complete()] {
					for styled in [false, true] {
						let view = store
							.root_view(
								&root,
								ViewLimits {
									nodes: usize::MAX,
									depth: usize::MAX,
								},
							)
							.unwrap();
						let actual =
							render(view.root().unwrap(), Some(&fields), &limits, styled).unwrap();
						let expected = render_styled(&legacy, Some(&fields), &limits, styled);
						assert_eq!(actual, expected, "{body}; native={native}, styled={styled}");
					}
				}
				store.root_release(root).unwrap();
				store.root_release(args).unwrap();
				store.close().unwrap();
			}
		}
	}
}
