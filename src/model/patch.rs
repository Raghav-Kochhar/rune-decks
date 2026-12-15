//! RFC 6902 JSON Patch application for `deck patch`.

use serde_json::Value;

/// Applies a JSON Patch document to deck text and returns pretty JSON.
pub fn apply_patch(source: &str, patch: &json_patch::Patch) -> Result<String, String> {
    let mut root: Value = serde_json::from_str(source).map_err(|e| e.to_string())?;
    json_patch::patch(&mut root, patch).map_err(|e| format!("patch failed: {e}"))?;
    Ok(serde_json::to_string_pretty(&root).expect("patched deck serializes") + "\n")
}

/// Builds the single-slide replace patch used by `deck patch --slide N --set FILE`.
pub fn replace_slide_patch(slide: usize, value: Value) -> json_patch::Patch {
    let pointer = json_patch::jsonptr::PointerBuf::parse(&format!("/slides/{}", slide - 1))
        .expect("generated slide pointer is valid")
        .to_buf();
    json_patch::Patch(vec![json_patch::PatchOperation::Replace(
        json_patch::ReplaceOperation {
            path: pointer,
            value,
        },
    )])
}
