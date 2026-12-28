//! Record 0509. Optional 2x PNG results. No image can replace the plain text.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

pub(crate) const BYTES: usize = 1 << 20;
pub(crate) const ENCODED: usize = BYTES.div_ceil(3) * 4;

// Check the envelope of the plot renderer's non-interlaced RGBA8 output.
// Do not decompress pixels in the kernel.
fn dimensions(encoded: &str) -> Option<(u32, u32)> {
	if encoded.len() > ENCODED {
		return None;
	}
	let png = STANDARD.decode(encoded).ok()?;
	if png.len() > BYTES
		|| !png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
		|| png.get(24..29)? != [8, 6, 0, 0, 0]
		|| !png.ends_with(b"\0\0\0\0IEND\xaeB`\x82")
	{
		return None;
	}
	let width = u32::from_be_bytes(png[16..20].try_into().ok()?);
	let height = u32::from_be_bytes(png[20..24].try_into().ok()?);
	if !(2..=40_000).contains(&width) || !(2..=40_000).contains(&height) || width * height > 1 << 25
	{
		return None;
	}
	let mut chunks = png.get(33..png.len() - 12)?;
	let mut data = false;
	while !chunks.is_empty() {
		let n = u32::from_be_bytes(chunks.get(..4)?.try_into().ok()?) as usize;
		if chunks.get(4..8)? != b"IDAT" {
			return None;
		}
		data |= n > 0;
		chunks = chunks.get(n.checked_add(12)?..)?;
	}
	data.then_some((width.div_ceil(2), height.div_ceil(2)))
}

pub(crate) fn result(reply: &Value) -> Option<(Value, Value)> {
	let mut data = crate::html::result_data(reply)?;
	let mut metadata = json!({});
	if let Some(image) = reply["image_png"].as_str()
		&& let Some((width, height)) = dimensions(image)
	{
		data["image/png"] = json!(image);
		metadata["image/png"] = json!({"width":width,"height":height});
	}
	Some((data, metadata))
}

#[cfg(test)]
mod tests {
	use super::*;

	// 4 by 2 RGBA8 pixels at 2x.
	const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAYAAAB/qH1jAAAAC0lEQVR4nGNgIAQAACIAAV64IdsAAAAASUVORK5CYII=";

	#[test]
	fn inline_output_keeps_text_and_html_and_uses_logical_size() {
		let reply = json!({"text_plain":"t","text_html":"<table><tr><td>ok</td></tr></table>","image_png":PNG});
		let (data, metadata) = result(&reply).unwrap();
		assert_eq!(
			data,
			json!({"text/plain":"t","text/html":"<table><tr><td>ok</td></tr></table>","image/png":PNG})
		);
		assert_eq!(metadata, json!({"image/png":{"width":2,"height":1}}));
		assert!(result(&json!({"image_png":PNG})).is_none());
	}

	#[test]
	fn largest_image_and_text_forms_fit_one_publication() {
		let mut parent = b"{}".to_vec();
		parent.resize(65536, b' ');
		let content = json!({
			"execution_count":1,
			"data":{
				"image/png":"A".repeat(ENCODED),
				"text/plain":"\0".repeat(crate::html::HTML_BYTES),
				"text/html":"x".repeat(crate::html::HTML_BYTES)
			},
			"metadata":{"image/png":{"width":20000,"height":1}}
		});
		crate::wire::Codec::new(vec![])
			.encode(
				&[b"execute_result".to_vec()],
				&parent,
				"execute_result",
				"2026-09-15T00:00:00Z",
				&json!({}),
				&content,
			)
			.unwrap();
	}

	#[test]
	fn replies_without_a_valid_image_keep_plain_text() {
		let plain = Some((json!({"text/plain":"t"}), json!({})));
		assert_eq!(result(&json!({"text_plain":"t"})), plain);
		let changed = |start: usize, bytes: &[u8]| {
			let mut png = STANDARD.decode(PNG).unwrap();
			png[start..start + bytes.len()].copy_from_slice(bytes);
			json!(STANDARD.encode(png))
		};
		for bad in [
			json!(true),
			json!("%%%"),
			json!("YQ=="),
			changed(0, b"_"),
			changed(12, b"IDAT"),
			changed(16, &0u32.to_be_bytes()),
			changed(20, &40_001u32.to_be_bytes()),
			changed(16, &[0, 0, 32, 0, 0, 0, 32, 0]),
			changed(33, &u32::MAX.to_be_bytes()),
			json!(STANDARD.encode(vec![0; BYTES + 1])),
			json!("Z".repeat(ENCODED + 4)),
		] {
			assert_eq!(result(&json!({"text_plain":"t","image_png":bad})), plain);
		}
	}
}
