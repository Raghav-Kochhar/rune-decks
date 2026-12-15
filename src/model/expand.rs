//! Deck source expansion: `vars` placeholders and sandboxed `include` slide fragments.
//!
//! Both run before tag filtering, data binding and schema parsing, so included slides behave
//! exactly like inline slides and variables work in every authored string.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

const MAX_INCLUDE_BYTES: u64 = 256 * 1024;
const MAX_INCLUDE_DEPTH: usize = 8;

/// Where an expanded slide came from. `None` for inline slides in the root deck.
#[derive(Clone, Copy, Debug, Default)]
pub struct SlideOrigin {
    pub file: Option<&'static str>,
    pub pointer: Option<&'static str>,
}

fn leak(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

/// Replace `{"include": "shared/slide.json", "id_prefix": "sec-"}` entries with the slides
/// stored in that file. Returns the rewritten text (None when unchanged) plus one origin per
/// expanded slide, aligned with the deck's final slide list before tag filtering.
pub fn expand_includes(
    text: &str,
    dir: Option<&Path>,
) -> Result<(Option<String>, Vec<SlideOrigin>), String> {
    let mut root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let slides = match root.get_mut("slides").and_then(Value::as_array_mut) {
        Some(slides) => slides,
        None => return Ok((None, Vec::new())),
    };
    let mut changed = false;
    let mut stack: Vec<PathBuf> = Vec::new();
    let mut origins: Vec<SlideOrigin> = Vec::new();
    let expanded = expand_list(
        std::mem::take(slides),
        dir,
        0,
        &mut stack,
        &mut changed,
        &mut origins,
        None,
        None,
    )?;
    if !changed {
        return Ok((None, origins));
    }
    *root.get_mut("slides").expect("slides exists") = Value::Array(expanded);
    Ok((
        Some(serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n"),
        origins,
    ))
}

#[allow(clippy::too_many_arguments)]
fn expand_list(
    slides: Vec<Value>,
    dir: Option<&Path>,
    depth: usize,
    stack: &mut Vec<PathBuf>,
    changed: &mut bool,
    origins: &mut Vec<SlideOrigin>,
    current_file: Option<&'static str>,
    pointers: Option<&[String]>,
) -> Result<Vec<Value>, String> {
    if depth > MAX_INCLUDE_DEPTH {
        return Err(format!(
            "includes: nested deeper than {MAX_INCLUDE_DEPTH} files"
        ));
    }
    let mut out = Vec::with_capacity(slides.len());
    for (index, slide) in slides.into_iter().enumerate() {
        let some_origin = SlideOrigin {
            file: current_file,
            pointer: pointers
                .and_then(|list| list.get(index))
                .map(|ptr| leak(ptr.clone())),
        };
        let Some(object) = slide.as_object() else {
            origins.push(some_origin);
            out.push(slide);
            continue;
        };
        let Some(include) = object.get("include") else {
            origins.push(some_origin);
            out.push(slide);
            continue;
        };
        if let Some(bad) = object
            .keys()
            .find(|key| !matches!(key.as_str(), "include" | "id_prefix"))
        {
            return Err(format!(
                "slides[{index}]: include entries only accept `include` and `id_prefix`, found `{bad}`"
            ));
        }
        let Some(dir) = dir else {
            return Err(format!(
                "slides[{index}].include: includes need a deck file path so relative files can be resolved"
            ));
        };
        let src = include
            .as_str()
            .ok_or_else(|| format!("slides[{index}].include: must be a string"))?;
        let path = resolve_include_path(dir, src)
            .map_err(|e| format!("slides[{index}].include: `{src}`: {e}"))?;
        if stack.contains(&path) {
            return Err(format!(
                "slides[{index}].include: `{src}` forms an include cycle"
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() as u64 > MAX_INCLUDE_BYTES {
            return Err(format!(
                "slides[{index}].include: `{src}` is {} bytes, over the 256 KiB include cap",
                bytes.len()
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("slides[{index}].include: `{src}` is not UTF-8"))?;
        let content: Value = serde_json::from_str(&text)
            .map_err(|e| format!("slides[{index}].include: `{src}`: {e}"))?;
        let (mut values, pointers) = match content {
            Value::Array(items) => {
                let pointers: Vec<String> = (0..items.len()).map(|k| format!("/{k}")).collect();
                (items, pointers)
            }
            Value::Object(mut map) if map.contains_key("slides") => {
                let items = match map.remove("slides") {
                    Some(Value::Array(items)) => items,
                    _ => {
                        return Err(format!(
                            "slides[{index}].include: `{src}`: `slides` must be an array"
                        ));
                    }
                };
                let pointers: Vec<String> =
                    (0..items.len()).map(|k| format!("/slides/{k}")).collect();
                (items, pointers)
            }
            Value::Object(map) => (vec![Value::Object(map)], vec![String::new()]),
            _ => {
                return Err(format!(
                    "slides[{index}].include: `{src}` must contain a slide object, an array of slides, or a `slides` array"
                ));
            }
        };
        if let Some(prefix) = object.get("id_prefix") {
            let prefix = prefix
                .as_str()
                .ok_or_else(|| format!("slides[{index}].id_prefix: must be a string"))?;
            if !prefix.is_empty() {
                for value in &mut values {
                    if let Some(id) = value
                        .as_object_mut()
                        .and_then(|map| map.get_mut("id"))
                        .and_then(|value| value.as_str())
                        .map(str::to_string)
                    {
                        value
                            .as_object_mut()
                            .expect("object")
                            .insert("id".into(), Value::String(format!("{prefix}{id}")));
                    }
                }
            }
        }
        stack.push(path);
        let nested = expand_list(
            values,
            Some(dir),
            depth + 1,
            stack,
            changed,
            origins,
            Some(leak(src.to_string())),
            Some(&pointers),
        );
        stack.pop();
        out.extend(nested?);
        *changed = true;
    }
    Ok(out)
}

fn resolve_include_path(dir: &Path, src: &str) -> Result<PathBuf, String> {
    if src.is_empty() {
        return Err("must not be empty".into());
    }
    if src.contains('\\') {
        return Err("use forward slashes".into());
    }
    let path = Path::new(src);
    if path.is_absolute() {
        return Err("must be relative to the deck".into());
    }
    if path
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("must not contain `.` or `..`".into());
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if extension != "json" {
        return Err("must be a .json file".into());
    }
    let root = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let canonical = dir
        .join(path)
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !canonical.starts_with(&root) {
        return Err("resolves outside the deck directory".into());
    }
    let meta =
        std::fs::metadata(&canonical).map_err(|e| format!("{}: {e}", canonical.display()))?;
    if !meta.is_file() {
        return Err("must be a regular file".into());
    }
    Ok(canonical)
}

/// Substitute `{{name}}` placeholders using deck `vars` plus built-ins (`slide_count`, `title`,
/// `theme`, `version`). `\{{` escapes a literal `{{`. Returns `None` when nothing changed.
pub fn apply_vars(text: &str, theme_override: Option<&str>) -> Result<Option<String>, String> {
    let mut root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Some(object) = root.as_object_mut() else {
        return Ok(None);
    };
    let builtins = builtin_vars(object, theme_override);
    let declared: BTreeMap<String, String> = match object.get("vars") {
        Some(Value::Object(map)) => {
            let mut out = BTreeMap::new();
            for (key, value) in map {
                if !valid_name(key) {
                    return Err(format!(
                        "vars.{key}: variable names use letters, digits and underscores"
                    ));
                }
                if builtins.contains_key(key) {
                    return Err(format!(
                        "vars.{key}: `{key}` is a reserved built-in variable"
                    ));
                }
                let text = match value {
                    Value::String(text) => text.clone(),
                    Value::Number(number) => number.to_string(),
                    Value::Bool(flag) => flag.to_string(),
                    _ => {
                        return Err(format!(
                            "vars.{key}: values must be strings, numbers or booleans"
                        ));
                    }
                };
                out.insert(key.clone(), text);
            }
            out
        }
        Some(Value::Null) | None => BTreeMap::new(),
        Some(_) => return Err("vars: must be an object".into()),
    };
    let mut resolved_vars: BTreeMap<String, String> = BTreeMap::new();
    for key in declared.keys() {
        let mut visiting = BTreeSet::new();
        let value = resolve_var(key, &declared, &builtins, &mut resolved_vars, &mut visiting)?;
        resolved_vars.insert(key.clone(), value);
    }
    let mut values = builtins;
    values.extend(resolved_vars);
    let mut changed = false;
    for (key, value) in object.iter_mut() {
        if key == "vars" {
            continue;
        }
        substitute_value(value, &values, &mut changed)?;
    }
    if !changed {
        return Ok(None);
    }
    Ok(Some(
        serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n",
    ))
}

fn builtin_vars(
    object: &serde_json::Map<String, Value>,
    theme_override: Option<&str>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    out.insert(
        "title".into(),
        object
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Deck")
            .to_string(),
    );
    let version = object
        .get("schema_version")
        .and_then(Value::as_str)
        .map(|value| {
            if value == "1" {
                "1.0".to_string()
            } else {
                value.to_string()
            }
        })
        .or_else(|| {
            object
                .get("version")
                .and_then(Value::as_u64)
                .map(|value| format!("{value}.0"))
        })
        .unwrap_or_else(|| crate::deck::SCHEMA_VERSION.to_string());
    out.insert("version".into(), version);
    out.insert(
        "slide_count".into(),
        object
            .get("slides")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0)
            .to_string(),
    );
    out.insert(
        "theme".into(),
        theme_override
            .map(str::to_string)
            .or_else(|| {
                object
                    .get("theme")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "dark".into()),
    );
    out
}

fn resolve_var(
    key: &str,
    declared: &BTreeMap<String, String>,
    builtins: &BTreeMap<String, String>,
    resolved: &mut BTreeMap<String, String>,
    visiting: &mut BTreeSet<String>,
) -> Result<String, String> {
    if let Some(value) = resolved.get(key) {
        return Ok(value.clone());
    }
    if !visiting.insert(key.to_string()) {
        return Err(format!("vars.{key}: cyclic variable reference"));
    }
    let raw = declared
        .get(key)
        .ok_or_else(|| format!("vars.{key}: undefined"))?;
    let (out, _) = interpolate(raw, |name| {
        if let Some(value) = builtins.get(name) {
            return Ok(value.clone());
        }
        if declared.contains_key(name) {
            return resolve_var(name, declared, builtins, resolved, visiting);
        }
        Err(format!("variables: undefined `{{{{{name}}}}}`"))
    })?;
    visiting.remove(key);
    Ok(out)
}

fn substitute_value(
    value: &mut Value,
    vars: &BTreeMap<String, String>,
    changed: &mut bool,
) -> Result<(), String> {
    match value {
        Value::String(text) => {
            let (out, touched) = interpolate(text, |name| {
                vars.get(name)
                    .cloned()
                    .ok_or_else(|| format!("variables: undefined `{{{{{name}}}}}`"))
            })?;
            if touched {
                *text = out;
                *changed = true;
            }
        }
        Value::Array(items) => {
            for item in items {
                substitute_value(item, vars, changed)?;
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                substitute_value(item, vars, changed)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Interpolates `{{name}}` placeholders; returns the rendered text and whether it changed.
fn interpolate(
    text: &str,
    mut lookup: impl FnMut(&str) -> Result<String, String>,
) -> Result<(String, bool), String> {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut touched = false;
    while i < bytes.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1..i + 3) == Some(b"{{") {
            out.push_str("{{");
            i += 3;
            touched = true;
            continue;
        }
        if bytes.get(i..i + 2) == Some(b"{{") {
            if let Some(rel_end) = text[i + 2..].find("}}") {
                let end = i + 2 + rel_end;
                let name = text[i + 2..end].trim();
                if !valid_name(name) {
                    return Err(format!("variables: malformed placeholder `{name}`"));
                }
                out.push_str(&lookup(name)?);
                i = end + 2;
                touched = true;
                continue;
            }
        }
        let ch = text[i..].chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    if !touched {
        out.clear();
        out.push_str(text);
    }
    Ok((out, touched))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Canonical formatting for decks that keep raw `{"include": ...}` entries. Returns `None`
/// when the deck has no includes so the normal `DeckFile` serializer stays authoritative.
pub fn canonical_with_includes(text: &str) -> Result<Option<String>, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Some(object) = root.as_object() else {
        return Ok(None);
    };
    let Some(slides) = object.get("slides").and_then(Value::as_array) else {
        return Ok(None);
    };
    let has_include = slides.iter().any(|slide| {
        slide
            .as_object()
            .is_some_and(|map| map.contains_key("include"))
    });
    if !has_include {
        return Ok(None);
    }
    let mut fields: Vec<String> = Vec::new();
    fn pretty_field(key: &str, value: &Value) -> Result<String, String> {
        let rendered = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        Ok(format!("  \"{key}\": {}", rendered.replace('\n', "\n  ")))
    }
    let schema_version = match object.get("schema_version") {
        Some(Value::String(value)) => {
            if value.trim() == "1" {
                "1.0".to_string()
            } else {
                value.trim().to_string()
            }
        }
        Some(_) => return Err("schema_version must be a string like `\"1.0\"`".into()),
        None => match object.get("version") {
            Some(Value::Number(number)) => match number.as_u64() {
                Some(value) => format!("{value}.0"),
                None => return Err("version must be a non-negative integer".into()),
            },
            Some(_) => return Err("version must be an integer".into()),
            None => crate::deck::SCHEMA_VERSION.to_string(),
        },
    };
    fields.push(pretty_field(
        "schema_version",
        &Value::String(schema_version),
    )?);
    for key in ["title", "theme", "vars", "style", "max_slides", "sources"] {
        if let Some(value) = object.get(key) {
            if key == "vars" && value.as_object().is_some_and(|map| map.is_empty()) {
                continue;
            }
            if key == "sources" && value.as_array().is_some_and(|items| items.is_empty()) {
                continue;
            }
            if value.is_null() {
                continue;
            }
            fields.push(pretty_field(key, value)?);
        }
    }
    let mut chunks: Vec<String> = Vec::new();
    for slide in slides {
        if let Some(map) = slide.as_object() {
            if let Some(include) = map.get("include") {
                let include = include
                    .as_str()
                    .ok_or_else(|| "slides[].include: must be a string".to_string())?;
                if let Some(bad) = map
                    .keys()
                    .find(|key| !matches!(key.as_str(), "include" | "id_prefix"))
                {
                    return Err(format!(
                        "include entries only accept `include` and `id_prefix`, found `{bad}`"
                    ));
                }
                let mut chunk = String::from("{\n");
                chunk.push_str(&format!(
                    "      \"include\": {}",
                    serde_json::to_string(include).map_err(|e| e.to_string())?
                ));
                if let Some(prefix) = map.get("id_prefix") {
                    chunk.push_str(",\n      \"id_prefix\": ");
                    chunk.push_str(&serde_json::to_string(prefix).map_err(|e| e.to_string())?);
                }
                chunk.push_str("\n    }");
                chunks.push(chunk);
                continue;
            }
        }
        let typed: crate::model::schema::SlideFile =
            serde_json::from_value(slide.clone()).map_err(|e| e.to_string())?;
        let pretty = serde_json::to_string_pretty(&typed).map_err(|e| e.to_string())?;
        chunks.push(pretty.replace('\n', "\n    ").to_string());
    }
    let slides_field = format!("  \"slides\": [\n{}\n  ]", {
        let indented: Vec<String> = chunks.into_iter().map(|c| format!("    {c}")).collect();
        indented.join(",\n")
    });
    fields.push(slides_field);
    Ok(Some(format!("{{\n{}\n}}\n", fields.join(",\n"))))
}
