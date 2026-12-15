//! Bound data sources: CSV/JSON loading, filtering and assertions.

use crate::model::schema::{AssertFile, ColumnFile, DataFile, FilterOp, SeriesSpecFile, SortOrder};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A content violation discovered while resolving bound data files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFinding {
    /// 1-based slide number.
    pub slide: usize,
    pub pointer: String,
    pub rule_id: &'static str,
    pub message: String,
}

struct Dataset {
    headers: Vec<String>,
    rows: Vec<Vec<Value>>,
}

fn parse_csv(text: &str) -> Result<Dataset, String> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| format!("CSV: {e}"))?
        .iter()
        .map(str::to_string)
        .collect();
    if headers.iter().any(|header| header.trim().is_empty()) {
        return Err("CSV header cells must not be empty".into());
    }
    let width = headers.len();
    let mut data = Vec::new();
    for (k, record) in reader.records().enumerate() {
        let record = record.map_err(|e| format!("CSV row {}: {e}", k + 2))?;
        if record.len() != width {
            return Err(format!(
                "CSV row {} has {} cells for {width} headers",
                k + 2,
                record.len()
            ));
        }
        data.push(
            record
                .iter()
                .map(|cell| Value::String(cell.to_string()))
                .collect(),
        );
    }
    if width == 0 || data.is_empty() {
        return Err("CSV needs a header row and at least one data row".into());
    }
    Ok(Dataset {
        headers,
        rows: data,
    })
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                int.to_string()
            } else {
                number.to_string()
            }
        }
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn cell_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        Value::String(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite()),
        _ => None,
    }
}

fn apply_format(value: &Value, format: &str) -> String {
    if format.is_empty() {
        return cell_text(value);
    }
    if let Some((prefix, after)) = format.split_once("{:") {
        if let Some(close) = after.find('}') {
            let spec = &after[..close];
            let suffix = &after[close + 1..];
            if let Some(number) = cell_number(value) {
                let decimals = spec
                    .trim_end_matches('f')
                    .trim_start_matches('.')
                    .parse::<usize>()
                    .unwrap_or(0)
                    .min(8);
                return format!("{prefix}{number:.decimals$}{suffix}");
            }
            return format!("{prefix}{}{suffix}", cell_text(value));
        }
    }
    cell_text(value)
}

fn column_index(headers: &[String], field: &str) -> Result<usize, String> {
    headers
        .iter()
        .position(|header| header == field)
        .ok_or_else(|| format!("unknown field `{field}`"))
}

fn filter_matches(value: &Value, op: FilterOp, target: &Value) -> bool {
    let numeric = cell_number(value).zip(cell_number(target));
    let ordering = match numeric {
        Some((a, b)) => a.partial_cmp(&b),
        None => Some(cell_text(value).cmp(&cell_text(target))),
    };
    match op {
        FilterOp::Eq => ordering == Some(std::cmp::Ordering::Equal),
        FilterOp::Ne => ordering != Some(std::cmp::Ordering::Equal),
        FilterOp::Lt => ordering == Some(std::cmp::Ordering::Less),
        FilterOp::Lte => matches!(
            ordering,
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        ),
        FilterOp::Gt => ordering == Some(std::cmp::Ordering::Greater),
        FilterOp::Gte => matches!(
            ordering,
            Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
        ),
        FilterOp::Contains => cell_text(value).contains(&cell_text(target)),
    }
}

/// Parses a comma-separated tag list (used by env vars and CLI flags).
pub fn parse_tag_list(raw: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(raw) = raw {
        for tag in raw.split(',') {
            let tag = tag.trim().to_ascii_lowercase();
            if !tag.is_empty() && !out.contains(&tag) {
                out.push(tag);
            }
        }
    }
    out
}

fn slide_tags(value: &Value) -> Vec<String> {
    value
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(|tag| tag.trim().to_ascii_lowercase())
                .filter(|tag| !tag.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Filters slides by tags, applies `variants.<tag>` overrides and remaps slide-specific sources.
/// Returns `None` when no filters are active so the original text is parsed unchanged.
pub fn filter_source_text(
    text: &str,
    include_tags: &[String],
    exclude_tags: &[String],
) -> Result<Option<String>, String> {
    Ok(filter_source_text_keep(text, include_tags, exclude_tags)?.0)
}

/// Like [`filter_source_text`], also returning the expanded-slide indices that survived so
/// include-origin metadata can be filtered in lockstep.
pub fn filter_source_text_keep(
    text: &str,
    include_tags: &[String],
    exclude_tags: &[String],
) -> Result<(Option<String>, Option<Vec<usize>>), String> {
    if include_tags.is_empty() && exclude_tags.is_empty() {
        return Ok((None, None));
    }
    let include: Vec<String> = include_tags
        .iter()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let exclude: Vec<String> = exclude_tags
        .iter()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let mut root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Some(slides) = root.get("slides").and_then(Value::as_array).cloned() else {
        return Ok((None, None));
    };
    let mut kept: Vec<Value> = Vec::new();
    let mut kept_old_indices: Vec<usize> = Vec::new();
    for (index, slide) in slides.into_iter().enumerate() {
        let tags = slide_tags(&slide);
        if tags.iter().any(|tag| exclude.contains(tag)) {
            continue;
        }
        let untagged = tags.is_empty();
        if !include.is_empty() && !untagged && !tags.iter().any(|tag| include.contains(tag)) {
            continue;
        }
        let mut slide = slide;
        if !include.is_empty() {
            let variants = slide
                .get("variants")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for tag in &include {
                let overlay = variants
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(tag))
                    .and_then(|(_, value)| value.as_object());
                if let Some(overlay) = overlay {
                    if let Some(target) = slide.as_object_mut() {
                        for (key, value) in overlay {
                            if key != "tags" && key != "variants" {
                                target.insert(key.clone(), value.clone());
                            }
                        }
                    }
                }
            }
        }
        kept.push(slide);
        kept_old_indices.push(index);
    }
    if kept.is_empty() {
        return Err("tag filters left no slides".into());
    }
    let mapping: std::collections::HashMap<usize, usize> = kept_old_indices
        .iter()
        .enumerate()
        .map(|(new, old)| (*old + 1, new + 1))
        .collect();
    if let Some(sources) = root.get("sources").and_then(Value::as_array).cloned() {
        let mut remapped = Vec::new();
        for mut source in sources {
            let old = source
                .get("slides")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if old.is_empty() {
                remapped.push(source);
                continue;
            }
            let mapped: Vec<usize> = old
                .iter()
                .filter_map(Value::as_u64)
                .filter_map(|number| mapping.get(&(number as usize)).copied())
                .collect();
            if mapped.is_empty() {
                continue;
            }
            if let Some(target) = source.as_object_mut() {
                target.insert("slides".into(), serde_json::json!(mapped));
            }
            remapped.push(source);
        }
        root["sources"] = Value::Array(remapped);
    }
    root["slides"] = Value::Array(kept);
    Ok((
        Some(serde_json::to_string_pretty(&root).expect("filtered deck serializes") + "\n"),
        Some(kept_old_indices),
    ))
}

fn resolve_dataset_path(dir: &Path, src: &str) -> Result<PathBuf, String> {
    if src.is_empty() || src.contains('\\') || Path::new(src).is_absolute() {
        return Err(format!(
            "src `{src}` must be a relative path with forward slashes"
        ));
    }
    if Path::new(src)
        .components()
        .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(format!("src `{src}` must not contain `.` or `..`"));
    }
    let extension = Path::new(src)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("");
    if !matches!(extension, "csv" | "json") {
        return Err(format!("src `{src}` must be a .csv or .json file"));
    }
    let root = dir
        .canonicalize()
        .map_err(|e| format!("deck directory: {e}"))?;
    let path = dir.join(src);
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !canonical.starts_with(&root) {
        return Err(format!("src `{src}` resolves outside the deck directory"));
    }
    let size = std::fs::metadata(&canonical)
        .map_err(|e| format!("{src}: {e}"))?
        .len();
    if size > 8 * 1024 * 1024 {
        return Err(format!("{src}: {size} bytes, over the 8 MiB data cap"));
    }
    Ok(canonical)
}

fn load_dataset(dir: &Path, src: &str) -> Result<Dataset, String> {
    let extension = Path::new(src)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("");
    let canonical = resolve_dataset_path(dir, src)?;
    let text = std::fs::read_to_string(&canonical).map_err(|e| format!("{src}: {e}"))?;
    if extension == "csv" {
        return parse_csv(&text).map_err(|e| format!("{src}: {e}"));
    }
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("{src}: {e}"))?;
    let objects: Vec<&serde_json::Map<String, Value>> = match &value {
        Value::Array(items) => items
            .iter()
            .map(|item| {
                item.as_object()
                    .ok_or_else(|| format!("{src}: every array item must be an object"))
            })
            .collect::<Result<_, _>>()?,
        Value::Object(map) => vec![map],
        _ => return Err(format!("{src}: expected a JSON object or array of objects")),
    };
    if objects.is_empty() {
        return Err(format!("{src}: no rows"));
    }
    let mut headers: Vec<String> = Vec::new();
    for object in &objects {
        for key in object.keys() {
            if !headers.contains(key) {
                headers.push(key.clone());
            }
        }
    }
    if headers.is_empty() {
        return Err(format!("{src}: no columns"));
    }
    let rows = objects
        .iter()
        .map(|object| {
            headers
                .iter()
                .map(|header| object.get(header).cloned().unwrap_or(Value::Null))
                .collect()
        })
        .collect();
    Ok(Dataset { headers, rows })
}

fn transform_dataset(mut data: Dataset, spec: &DataFile) -> Result<Dataset, String> {
    if let Some(filter) = &spec.filter {
        let column = column_index(&data.headers, &filter.field)?;
        data.rows
            .retain(|row| filter_matches(&row[column], filter.op, &filter.value));
    }
    if let Some(sort) = &spec.sort {
        let column = column_index(&data.headers, &sort.by)?;
        data.rows.sort_by(|a, b| {
            let ordering = match (cell_number(&a[column]), cell_number(&b[column])) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                _ => cell_text(&a[column]).cmp(&cell_text(&b[column])),
            };
            if sort.order == SortOrder::Desc {
                ordering.reverse()
            } else {
                ordering
            }
        });
    }
    if let Some(limit) = spec.limit {
        data.rows.truncate(limit);
    }
    if data.rows.is_empty() {
        return Err("the filter left no rows".into());
    }
    Ok(data)
}

fn dynamic_cell(value: &Value) -> rhai::Dynamic {
    match value {
        Value::Null => rhai::Dynamic::UNIT,
        Value::Bool(flag) => rhai::Dynamic::from_bool(*flag),
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                rhai::Dynamic::from_int(int)
            } else if let Some(float) = number.as_f64() {
                rhai::Dynamic::from_float(float)
            } else {
                rhai::Dynamic::UNIT
            }
        }
        Value::String(text) => {
            let trimmed = text.trim();
            if let Ok(int) = trimmed.parse::<i64>() {
                rhai::Dynamic::from_int(int)
            } else if let Ok(float) = trimmed.parse::<f64>() {
                if float.is_finite() {
                    rhai::Dynamic::from_float(float)
                } else {
                    rhai::Dynamic::from(text.clone())
                }
            } else {
                rhai::Dynamic::from(text.clone())
            }
        }
        other => rhai::Dynamic::from(other.to_string()),
    }
}

fn dataset_rows_dynamic(data: &Dataset) -> rhai::Dynamic {
    let rows: Vec<rhai::Dynamic> = data
        .rows
        .iter()
        .map(|row| {
            let mut map = rhai::Map::new();
            for (header, cell) in data.headers.iter().zip(row.iter()) {
                map.insert(header.as_str().into(), dynamic_cell(cell));
            }
            rhai::Dynamic::from_map(map)
        })
        .collect();
    rhai::Dynamic::from_array(rows)
}

fn evaluate_assertions(
    index: usize,
    data: &Dataset,
    assertions: &[AssertFile],
    findings: &mut Vec<DataFinding>,
) -> Result<(), String> {
    if assertions.is_empty() {
        return Ok(());
    }
    let mut engine = rhai::Engine::new();
    engine.set_max_operations(20_000);
    engine.set_max_expr_depths(32, 16);
    engine.set_max_string_size(16_000);
    engine.set_max_array_size(10_000);
    engine.set_max_map_size(10_000);
    let mut scope = rhai::Scope::new();
    scope.push_dynamic("rows", dataset_rows_dynamic(data));
    for (k, assertion) in assertions.iter().enumerate() {
        let value = engine
            .eval_with_scope::<rhai::Dynamic>(&mut scope, &assertion.expr)
            .map_err(|e| {
                format!(
                    "slides[{index}].assert[{k}].expr: {}",
                    e.to_string().lines().next().unwrap_or("invalid expression")
                )
            })?;
        let passed = value
            .as_bool()
            .map_err(|_| format!("slides[{index}].assert[{k}].expr: must evaluate to a boolean"))?;
        if !passed {
            findings.push(DataFinding {
                slide: index + 1,
                pointer: format!("/slides/{index}/assert/{k}"),
                rule_id: "data/assertion_failed",
                message: if assertion.message.is_empty() {
                    format!("assertion failed: `{}`", assertion.expr)
                } else {
                    assertion.message.clone()
                },
            });
        }
    }
    Ok(())
}

fn check_data_freshness(
    index: usize,
    dir: &Path,
    spec: &DataFile,
    findings: &mut Vec<DataFinding>,
) -> Result<(), String> {
    let Some(limit) = spec.fresh_within_secs else {
        return Ok(());
    };
    let path =
        resolve_dataset_path(dir, &spec.src).map_err(|e| format!("slides[{index}].data: {e}"))?;
    let modified = std::fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .map_err(|e| format!("slides[{index}].data: {}: {e}", spec.src))?;
    let age = std::time::SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default()
        .as_secs();
    if age > limit {
        findings.push(DataFinding {
            slide: index + 1,
            pointer: format!("/slides/{index}/data"),
            rule_id: "data/stale",
            message: format!(
                "data source `{}` is {}s old, past the {}s freshness limit",
                spec.src, age, limit
            ),
        });
    }
    Ok(())
}

/// Resolve every `data` block into the inline fields the runtime layouts already understand.
/// Returns None when no slide binds data.
pub(crate) fn resolve_data(
    text: &str,
    dir: &Path,
) -> Result<Option<(String, Vec<DataFinding>)>, String> {
    let mut root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Some(slides) = root.get_mut("slides").and_then(Value::as_array_mut) else {
        return Ok(None);
    };
    let mut touched = false;
    let mut findings: Vec<DataFinding> = Vec::new();
    for (index, slide) in slides.iter_mut().enumerate() {
        let assertions: Vec<AssertFile> = match slide.get("assert") {
            Some(value) if !value.is_null() => serde_json::from_value(value.clone())
                .map_err(|e| format!("slides[{index}].assert: {e}"))?,
            _ => Vec::new(),
        };
        if !assertions.is_empty() && slide.get("data").is_none() {
            return Err(format!(
                "slides[{index}].assert: assertions need a `data` source on the same slide"
            ));
        }
        let Some(data_val) = slide.get("data").cloned() else {
            continue;
        };
        touched = true;
        let wrap = |message: String| format!("slides[{index}].data: {message}");
        let spec: DataFile = serde_json::from_value(data_val).map_err(|e| wrap(e.to_string()))?;
        check_data_freshness(index, dir, &spec, &mut findings)?;
        let dataset = load_dataset(dir, &spec.src).map_err(wrap)?;
        let dataset = transform_dataset(dataset, &spec).map_err(wrap)?;
        evaluate_assertions(index, &dataset, &assertions, &mut findings)?;
        let kind = slide
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let object = slide.as_object_mut().expect("slide is an object");
        object.remove("data");
        match kind.as_str() {
            "table" => {
                let columns: Vec<ColumnFile> = if spec.columns.is_empty() {
                    dataset
                        .headers
                        .iter()
                        .map(|field| ColumnFile {
                            field: field.clone(),
                            label: String::new(),
                            format: String::new(),
                        })
                        .collect()
                } else {
                    spec.columns.clone()
                };
                let mut headers = Vec::new();
                let mut indices = Vec::new();
                for column in &columns {
                    indices.push(column_index(&dataset.headers, &column.field).map_err(wrap)?);
                    headers.push(if column.label.is_empty() {
                        column.field.clone()
                    } else {
                        column.label.clone()
                    });
                }
                let rows: Vec<Vec<String>> = dataset
                    .rows
                    .iter()
                    .map(|row| {
                        columns
                            .iter()
                            .zip(indices.iter())
                            .map(|(column, column_index)| {
                                apply_format(&row[*column_index], &column.format)
                            })
                            .collect()
                    })
                    .collect();
                object.insert("headers".into(), json!(headers));
                object.insert("rows".into(), json!(rows));
            }
            "bars" => {
                let label_field = if spec.label_field.is_empty() {
                    dataset.headers[0].clone()
                } else {
                    spec.label_field.clone()
                };
                let value_field = if spec.value_field.is_empty() {
                    dataset
                        .headers
                        .iter()
                        .find(|header| **header != label_field)
                        .cloned()
                        .ok_or_else(|| wrap("bars needs a numeric value column".into()))?
                } else {
                    spec.value_field.clone()
                };
                let label_col = column_index(&dataset.headers, &label_field).map_err(wrap)?;
                let value_col = column_index(&dataset.headers, &value_field).map_err(wrap)?;
                let mut items = Vec::new();
                for row in &dataset.rows {
                    let number = cell_number(&row[value_col]).ok_or_else(|| {
                        wrap(format!("field `{value_field}` has a non-numeric value"))
                    })?;
                    items.push(json!({"label": cell_text(&row[label_col]), "value": number}));
                }
                object.insert("items".into(), json!(items));
            }
            "line" => {
                let x_field = if spec.x.is_empty() {
                    dataset.headers[0].clone()
                } else {
                    spec.x.clone()
                };
                let x_col = column_index(&dataset.headers, &x_field).map_err(wrap)?;
                let specs: Vec<SeriesSpecFile> = if spec.series.is_empty() {
                    dataset
                        .headers
                        .iter()
                        .filter(|header| **header != x_field)
                        .map(|field| SeriesSpecFile {
                            field: field.clone(),
                            label: String::new(),
                        })
                        .collect()
                } else {
                    spec.series.clone()
                };
                if specs.is_empty() {
                    return Err(wrap("line binding needs at least one series".into()));
                }
                let labels: Vec<String> = dataset
                    .rows
                    .iter()
                    .map(|row| cell_text(&row[x_col]))
                    .collect();
                let mut series = Vec::new();
                for series_spec in &specs {
                    let column =
                        column_index(&dataset.headers, &series_spec.field).map_err(wrap)?;
                    let mut values = Vec::new();
                    for row in &dataset.rows {
                        let number = cell_number(&row[column]).ok_or_else(|| {
                            wrap(format!(
                                "field `{}` has a non-numeric value",
                                series_spec.field
                            ))
                        })?;
                        values.push(number);
                    }
                    series.push(json!({
                        "label": if series_spec.label.is_empty() {
                            series_spec.field.clone()
                        } else {
                            series_spec.label.clone()
                        },
                        "values": values,
                    }));
                }
                object.insert("labels".into(), json!(labels));
                object.insert("series".into(), json!(series));
            }
            "stat" => {
                let field = if spec.pointer.is_empty() {
                    dataset.headers[0].clone()
                } else {
                    spec.pointer.trim_start_matches('/').to_string()
                };
                let column = column_index(&dataset.headers, &field).map_err(wrap)?;
                let formatted = apply_format(&dataset.rows[0][column], &spec.format);
                object.insert("value".into(), json!(formatted));
            }
            other => {
                return Err(wrap(format!(
                    "data binding is not supported on `{other}` slides"
                )));
            }
        }
    }
    if !touched {
        return Ok(None);
    }
    Ok(Some((
        serde_json::to_string_pretty(&root).expect("deck serializes") + "\n",
        findings,
    )))
}
