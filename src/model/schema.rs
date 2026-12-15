//! Serde schema types for deck.json, generated schema, and lowering into runtime `Slide`s.

use crate::deck::{
    BentoCell, CardItem, CompareSide, DeltaTone, DiagramDirection, DiagramEdge, DiagramNode,
    EdgeStyle, ImageFit, Kpi, MatrixItem, MediaKind, Milestone, MilestoneStatus, NodeShape,
    NodeTone, Pane, Slide, Tone, WaterfallKind,
};
use crate::deck::{default_schema_version, is_false};
use crate::model::style::StyleFile;
use crate::model::{
    leak, leak_nodes, leak_rows, leak_series, leak_steps, leak_strings, leak_table,
};
use serde_json::{Value, json};

/// The JSON Schema generated from the typed deck model with `schemars`.
pub fn schema() -> Value {
    serde_json::to_value(schemars::schema_for!(DeckFile)).expect("deck schema serializes")
}

fn variant_for<'a>(
    defs: &'a serde_json::Map<String, Value>,
    def: &str,
    name: &str,
) -> Option<&'a Value> {
    defs.get(def)?
        .get("oneOf")?
        .as_array()?
        .iter()
        .find(|variant| {
            variant
                .pointer("/properties/type/const")
                .and_then(Value::as_str)
                == Some(name)
        })
}

fn collect_ref_defs(
    value: &Value,
    source: &serde_json::Map<String, Value>,
    out: &mut std::collections::BTreeMap<String, Value>,
) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "$ref" {
                    if let Some(name) = child
                        .as_str()
                        .and_then(|reference| reference.strip_prefix("#/$defs/"))
                    {
                        if !out.contains_key(name) {
                            if let Some(def) = source.get(name) {
                                out.insert(name.to_string(), def.clone());
                                collect_ref_defs(def, source, out);
                            }
                        }
                    }
                } else {
                    collect_ref_defs(child, source, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_ref_defs(item, source, out);
            }
        }
        _ => {}
    }
}

fn scoped_variant(def: &str, kind: &str, name: &str) -> Result<Value, String> {
    let full = schema();
    let defs = full
        .get("$defs")
        .and_then(Value::as_object)
        .ok_or_else(|| "generated schema has no $defs".to_string())?;
    let variant = variant_for(defs, def, name).ok_or_else(|| {
        format!("unknown {kind} `{name}`; run `deck schema --list` for available names")
    })?;
    let mut required_defs = std::collections::BTreeMap::new();
    collect_ref_defs(variant, defs, &mut required_defs);
    let mut root = serde_json::Map::new();
    if let Some(meta) = full.get("$schema") {
        root.insert("$schema".to_string(), meta.clone());
    }
    root.insert(
        "title".to_string(),
        Value::String(format!("Rune Deck {kind}: {name}")),
    );
    root.insert(
        "$defs".to_string(),
        Value::Object(required_defs.into_iter().collect()),
    );
    if let Value::Object(fields) = variant.clone() {
        for (key, value) in fields {
            root.insert(key, value);
        }
    }
    Ok(Value::Object(root))
}

/// JSON Schema for one layout variant from `SlideFile`, with only the definitions it needs.
pub fn schema_for_layout(name: &str) -> Result<Value, String> {
    scoped_variant("SlideFile", "layout", name)
}

/// JSON Schema for one pane variant from `PaneFile`, with only the definitions it needs.
pub fn schema_for_pane(name: &str) -> Result<Value, String> {
    scoped_variant("PaneFile", "pane", name)
}

/// A compact index of layout and pane names with their required fields.
pub fn schema_index() -> Value {
    let full = schema();
    let defs = full.get("$defs").and_then(Value::as_object);
    let index_group = |def: &str, defs: &serde_json::Map<String, Value>| -> Value {
        let mut group = serde_json::Map::new();
        if let Some(variants) = defs
            .get(def)
            .and_then(|value| value.get("oneOf"))
            .and_then(Value::as_array)
        {
            for variant in variants {
                let Some(name) = variant
                    .pointer("/properties/type/const")
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                let required: Vec<Value> = variant
                    .get("required")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                group.insert(name.to_string(), Value::Array(required));
            }
        }
        Value::Object(group)
    };
    let (layouts, panes) = match defs {
        Some(defs) => (
            index_group("SlideFile", defs),
            index_group("PaneFile", defs),
        ),
        None => (json!({}), json!({})),
    };
    json!({
        "schema_version": crate::deck::SCHEMA_VERSION,
        "layouts": layouts,
        "panes": panes,
    })
}

pub fn parse_ratio(ratio: &str) -> Result<u8, String> {
    let Some((left, right)) = ratio.split_once(':') else {
        return Err("ratio must be `LEFT:RIGHT`, for example `45:55`".into());
    };
    let left: u8 = left
        .trim()
        .parse()
        .map_err(|_| "ratio left side must be an integer".to_string())?;
    let right: u8 = right
        .trim()
        .parse()
        .map_err(|_| "ratio right side must be an integer".to_string())?;
    if left == 0 || right == 0 || left as u16 + right as u16 != 100 {
        return Err("ratio sides must be positive and add up to 100".into());
    }
    Ok(left)
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum ThemeChoice {
    Preset(crate::theme::ThemeKind),
    File(String),
}

impl serde::Serialize for ThemeChoice {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ThemeChoice::Preset(kind) => kind.serialize(serializer),
            ThemeChoice::File(path) => serializer.serialize_str(path),
        }
    }
}

impl<'de> serde::Deserialize<'de> for ThemeChoice {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        match serde_json::from_value::<crate::theme::ThemeKind>(Value::String(text.clone())) {
            Ok(kind) => Ok(ThemeChoice::Preset(kind)),
            Err(_) => Ok(ThemeChoice::File(text)),
        }
    }
}

fn deserialize_schema_version<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct SchemaVersionVisitor;
    impl<'de> serde::de::Visitor<'de> for SchemaVersionVisitor {
        type Value = String;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("schema version `\"1.0\"` or legacy integer `1`")
        }
        fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<String, E> {
            let value = value.trim();
            Ok(if value == "1" {
                "1.0".to_string()
            } else {
                value.to_string()
            })
        }
        fn visit_string<E: serde::de::Error>(self, value: String) -> Result<String, E> {
            self.visit_str(&value)
        }
        fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<String, E> {
            Ok(format!("{value}.0"))
        }
        fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<String, E> {
            if value < 0 {
                return Err(E::custom("schema version must not be negative"));
            }
            Ok(format!("{value}.0"))
        }
    }
    deserializer.deserialize_any(SchemaVersionVisitor)
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeckFile {
    /// Schema version string. Legacy decks using integer `"version": 1` still load and
    /// canonicalize to `"schema_version": "1.0"`.
    #[serde(
        default = "default_schema_version",
        alias = "version",
        deserialize_with = "deserialize_schema_version"
    )]
    pub(crate) schema_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub(crate) theme: Option<ThemeChoice>,
    /// Deck-wide variables substituted into `{{name}}` placeholders across every string.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) vars: std::collections::BTreeMap<String, Value>,
    /// Deck-wide style cascade defaults (theme, accent, chrome, background).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) style: Option<StyleFile>,
    /// An optional author-chosen maximum slide count, so a team can enforce a length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) max_slides: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) sources: Vec<SourceFile>,
    pub(crate) slides: Vec<SlideFile>,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceFile {
    pub(crate) label: String,
    /// 1-based slide numbers; empty means every slide.
    #[serde(default)]
    pub(crate) slides: Vec<usize>,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum SlideFile {
    Cover {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: Vec<String>,
        lead: String,
        meta: String,
    },
    Statement {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        lines: Vec<String>,
        note: String,
    },
    Bullets {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        items: Vec<ItemFile>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        reveal: Vec<usize>,
    },
    Code {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[schemars(with = "String")]
        lang: crate::code::Lang,
        label: String,
        code: Vec<String>,
        note: String,
        #[serde(default)]
        diff: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        reveal: Vec<usize>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        filename: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        highlight: Vec<usize>,
    },
    Compare {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        left: SideFile,
        right: SideFile,
        note: String,
    },
    Table {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        headers: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<DataFile>,
        #[serde(default, rename = "assert", skip_serializing_if = "Vec::is_empty")]
        assertions: Vec<AssertFile>,
        note: String,
    },
    Bars {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        unit: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<BarFile>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<DataFile>,
        #[serde(default, rename = "assert", skip_serializing_if = "Vec::is_empty")]
        assertions: Vec<AssertFile>,
        note: String,
    },
    Line {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        unit: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        series: Vec<SeriesFile>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<DataFile>,
        #[serde(default, rename = "assert", skip_serializing_if = "Vec::is_empty")]
        assertions: Vec<AssertFile>,
        #[serde(default)]
        scatter: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        label_endpoints: bool,
        note: String,
    },
    Image {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        asset: String,
        alt: String,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default)]
        side: bool,
        note: String,
    },
    Quote {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        quote: Vec<String>,
        author: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        role: String,
        note: String,
    },
    Agenda {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        items: Vec<AgendaItemFile>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active: Option<usize>,
        note: String,
    },
    Timeline {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        items: Vec<TimelineItemFile>,
        note: String,
    },
    #[serde(rename = "kpi_grid", alias = "kpi-grid")]
    KpiGrid {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        items: Vec<KpiItemFile>,
        note: String,
    },
    Diagram {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        direction: DiagramDirection,
        nodes: Vec<DiagramNodeFile>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        edges: Vec<DiagramEdgeFile>,
        note: String,
    },
    Math {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        tex: String,
        note: String,
    },
    Media {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        kind: MediaKind,
        src: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        poster: String,
        alt: String,
        #[serde(default, skip_serializing_if = "is_false")]
        waveform: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        captions: String,
        note: String,
    },
    Donut {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        items: Vec<SliceFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        center_value: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        center_label: String,
        note: String,
    },
    Stacked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        unit: String,
        labels: Vec<String>,
        series: Vec<SeriesFile>,
        note: String,
    },
    Area {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        unit: String,
        labels: Vec<String>,
        series: Vec<SeriesFile>,
        note: String,
    },
    Heatmap {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        rows: Vec<String>,
        cols: Vec<String>,
        values: Vec<Vec<f32>>,
        #[serde(default)]
        unit: String,
        #[serde(default, skip_serializing_if = "is_false")]
        show_values: bool,
        note: String,
    },
    Waterfall {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        #[serde(default)]
        unit: String,
        steps: Vec<WaterfallStepFile>,
        note: String,
    },
    Mermaid {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        source: String,
        note: String,
    },
    Section {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        number: String,
        title: String,
        note: String,
    },
    Stat {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        value: String,
        label: String,
        note: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        trend: Vec<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<DataFile>,
        #[serde(default, rename = "assert", skip_serializing_if = "Vec::is_empty")]
        assertions: Vec<AssertFile>,
    },
    Flow {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        kicker: String,
        title: String,
        steps: Vec<NodeFile>,
        note: String,
    },
    Split {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        kicker: String,
        title: String,
        #[serde(default = "default_ratio", skip_serializing_if = "is_default_ratio")]
        ratio: String,
        left: Box<PaneFile>,
        right: Box<PaneFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    Bento {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        kicker: String,
        title: String,
        #[serde(
            default = "default_bento_cols",
            skip_serializing_if = "is_default_bento_cols"
        )]
        cols: usize,
        #[serde(
            default = "default_bento_rows",
            skip_serializing_if = "is_default_bento_rows"
        )]
        rows: usize,
        cells: Vec<BentoCellFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    Cards {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        kicker: String,
        title: String,
        items: Vec<CardFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    #[serde(rename = "matrix_2x2")]
    Matrix2x2 {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        kicker: String,
        title: String,
        x_axis: Vec<String>,
        y_axis: Vec<String>,
        quadrants: Vec<String>,
        items: Vec<MatrixItemFile>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    End {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        footnotes: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        variants: std::collections::BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<StyleFile>,
        title: Vec<String>,
        lead: String,
        url: String,
    },
}

fn default_ratio() -> String {
    "50:50".to_string()
}

fn default_bento_cols() -> usize {
    12
}

fn default_bento_rows() -> usize {
    6
}

fn is_default_bento_cols(cols: &usize) -> bool {
    *cols == 12
}

fn is_default_bento_rows(rows: &usize) -> bool {
    *rows == 6
}

fn is_default_ratio(ratio: &str) -> bool {
    ratio == "50:50"
}

/// Typed allowlist of compact panes for `split` slides.
#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum PaneFile {
    Code {
        #[schemars(with = "String")]
        lang: crate::code::Lang,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        code: Vec<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        diff: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        filename: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        highlight: Vec<usize>,
    },
    Bullets {
        items: Vec<ItemFile>,
    },
    Bars {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        unit: String,
        items: Vec<BarFile>,
    },
    Line {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        unit: String,
        labels: Vec<String>,
        series: Vec<SeriesFile>,
        #[serde(default, skip_serializing_if = "is_false")]
        scatter: bool,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Mermaid {
        source: String,
    },
    Image {
        asset: String,
        alt: String,
        #[serde(default)]
        fit: ImageFit,
    },
    #[serde(rename = "kpi_grid", alias = "kpi-grid", alias = "kpi")]
    KpiGrid {
        items: Vec<KpiItemFile>,
    },
    Stat {
        value: String,
        label: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        trend: Vec<f32>,
    },
    Callout {
        #[serde(default)]
        tone: DeltaTone,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        title: String,
        body: String,
    },
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CardFile {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) icon: String,
    pub(crate) title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) body: String,
    #[serde(default = "default_choice_tone")]
    pub(crate) tone: DeltaTone,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) badge: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) featured: bool,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct MatrixItemFile {
    pub(crate) label: String,
    pub(crate) x: f32,
    pub(crate) y: f32,
    #[serde(default = "default_choice_tone")]
    pub(crate) tone: DeltaTone,
}

fn default_choice_tone() -> DeltaTone {
    DeltaTone::Accent
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BentoCellFile {
    pub(crate) col: usize,
    pub(crate) row: usize,
    pub(crate) col_span: usize,
    pub(crate) row_span: usize,
    pub(crate) pane: Box<PaneFile>,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BarFile {
    pub(crate) label: String,
    pub(crate) value: f64,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeriesFile {
    pub(crate) label: String,
    pub(crate) values: Vec<f32>,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgendaItemFile {
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) detail: String,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimelineItemFile {
    pub(crate) date: String,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) detail: String,
    #[serde(default)]
    pub(crate) status: MilestoneStatus,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SliceFile {
    pub(crate) label: String,
    pub(crate) value: f64,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct WaterfallStepFile {
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) value: f64,
    #[serde(default)]
    pub(crate) kind: WaterfallKind,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KpiItemFile {
    pub(crate) value: String,
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) delta: String,
    #[serde(default)]
    pub(crate) tone: DeltaTone,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) trend: Vec<f32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) icon: String,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DiagramNodeFile {
    pub(crate) id: String,
    pub(crate) label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) sublabel: String,
    #[serde(default)]
    pub(crate) shape: NodeShape,
    #[serde(default)]
    pub(crate) tone: NodeTone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) col: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) row: Option<usize>,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DiagramEdgeFile {
    pub(crate) from: String,
    pub(crate) to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) style: EdgeStyle,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) bidirectional: bool,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AssertFile {
    pub(crate) expr: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) message: String,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DataFile {
    pub(crate) src: String,
    /// Fail `deck check` when the data file's mtime is older than this many seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fresh_within_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sort: Option<SortFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) limit: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) filter: Option<FilterFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) columns: Vec<ColumnFile>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) x: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) series: Vec<SeriesSpecFile>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) label_field: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) value_field: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) pointer: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) format: String,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SortFile {
    pub(crate) by: String,
    #[serde(default)]
    pub(crate) order: SortOrder,
}

#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SortOrder {
    #[default]
    Asc,
    Desc,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FilterFile {
    pub(crate) field: String,
    pub(crate) op: FilterOp,
    pub(crate) value: Value,
}

#[derive(
    Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FilterOp {
    Eq,
    Ne,
    Lt,
    Lte,
    Gt,
    Gte,
    Contains,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ColumnFile {
    pub(crate) field: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) format: String,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeriesSpecFile {
    pub(crate) field: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) label: String,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemFile {
    pub(crate) term: String,
    pub(crate) desc: String,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NodeFile {
    pub(crate) name: String,
    pub(crate) desc: String,
}

#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SideFile {
    pub(crate) title: String,
    pub(crate) tone: Tone,
    pub(crate) rows: Vec<String>,
}

impl SideFile {
    fn into_side(self) -> CompareSide {
        CompareSide {
            title: leak(self.title),
            tone: self.tone,
            rows: leak_strings(self.rows),
        }
    }
}

impl SlideFile {
    pub(crate) fn note(&self) -> Option<&str> {
        match self {
            SlideFile::Cover { notes, .. }
            | SlideFile::Statement { notes, .. }
            | SlideFile::Bullets { notes, .. }
            | SlideFile::Code { notes, .. }
            | SlideFile::Compare { notes, .. }
            | SlideFile::Table { notes, .. }
            | SlideFile::Bars { notes, .. }
            | SlideFile::Line { notes, .. }
            | SlideFile::Image { notes, .. }
            | SlideFile::Quote { notes, .. }
            | SlideFile::Agenda { notes, .. }
            | SlideFile::Timeline { notes, .. }
            | SlideFile::KpiGrid { notes, .. }
            | SlideFile::Diagram { notes, .. }
            | SlideFile::Math { notes, .. }
            | SlideFile::Media { notes, .. }
            | SlideFile::Donut { notes, .. }
            | SlideFile::Stacked { notes, .. }
            | SlideFile::Area { notes, .. }
            | SlideFile::Heatmap { notes, .. }
            | SlideFile::Waterfall { notes, .. }
            | SlideFile::Mermaid { notes, .. }
            | SlideFile::Section { notes, .. }
            | SlideFile::Stat { notes, .. }
            | SlideFile::Flow { notes, .. }
            | SlideFile::Split { notes, .. }
            | SlideFile::Bento { notes, .. }
            | SlideFile::Cards { notes, .. }
            | SlideFile::Matrix2x2 { notes, .. }
            | SlideFile::End { notes, .. } => notes.as_deref(),
        }
    }

    pub(crate) fn id(&self) -> Option<&str> {
        match self {
            SlideFile::Cover { id, .. }
            | SlideFile::Statement { id, .. }
            | SlideFile::Bullets { id, .. }
            | SlideFile::Code { id, .. }
            | SlideFile::Compare { id, .. }
            | SlideFile::Table { id, .. }
            | SlideFile::Bars { id, .. }
            | SlideFile::Line { id, .. }
            | SlideFile::Image { id, .. }
            | SlideFile::Quote { id, .. }
            | SlideFile::Agenda { id, .. }
            | SlideFile::Timeline { id, .. }
            | SlideFile::KpiGrid { id, .. }
            | SlideFile::Diagram { id, .. }
            | SlideFile::Math { id, .. }
            | SlideFile::Media { id, .. }
            | SlideFile::Donut { id, .. }
            | SlideFile::Stacked { id, .. }
            | SlideFile::Area { id, .. }
            | SlideFile::Heatmap { id, .. }
            | SlideFile::Waterfall { id, .. }
            | SlideFile::Mermaid { id, .. }
            | SlideFile::Section { id, .. }
            | SlideFile::Stat { id, .. }
            | SlideFile::Flow { id, .. }
            | SlideFile::Split { id, .. }
            | SlideFile::Bento { id, .. }
            | SlideFile::Cards { id, .. }
            | SlideFile::Matrix2x2 { id, .. }
            | SlideFile::End { id, .. } => id.as_deref(),
        }
    }

    pub(crate) fn has_data(&self) -> bool {
        match self {
            SlideFile::Table { data, .. }
            | SlideFile::Bars { data, .. }
            | SlideFile::Line { data, .. }
            | SlideFile::Stat { data, .. } => data.is_some(),
            _ => false,
        }
    }

    pub(crate) fn footnotes(&self) -> &[String] {
        match self {
            SlideFile::Cover { footnotes, .. }
            | SlideFile::Statement { footnotes, .. }
            | SlideFile::Bullets { footnotes, .. }
            | SlideFile::Code { footnotes, .. }
            | SlideFile::Compare { footnotes, .. }
            | SlideFile::Table { footnotes, .. }
            | SlideFile::Bars { footnotes, .. }
            | SlideFile::Line { footnotes, .. }
            | SlideFile::Image { footnotes, .. }
            | SlideFile::Quote { footnotes, .. }
            | SlideFile::Agenda { footnotes, .. }
            | SlideFile::Timeline { footnotes, .. }
            | SlideFile::KpiGrid { footnotes, .. }
            | SlideFile::Diagram { footnotes, .. }
            | SlideFile::Math { footnotes, .. }
            | SlideFile::Media { footnotes, .. }
            | SlideFile::Donut { footnotes, .. }
            | SlideFile::Stacked { footnotes, .. }
            | SlideFile::Area { footnotes, .. }
            | SlideFile::Heatmap { footnotes, .. }
            | SlideFile::Waterfall { footnotes, .. }
            | SlideFile::Mermaid { footnotes, .. }
            | SlideFile::Section { footnotes, .. }
            | SlideFile::Stat { footnotes, .. }
            | SlideFile::Flow { footnotes, .. }
            | SlideFile::Split { footnotes, .. }
            | SlideFile::Bento { footnotes, .. }
            | SlideFile::Cards { footnotes, .. }
            | SlideFile::Matrix2x2 { footnotes, .. }
            | SlideFile::End { footnotes, .. } => footnotes,
        }
    }

    pub(crate) fn style(&self) -> Option<&StyleFile> {
        match self {
            SlideFile::Cover { style, .. }
            | SlideFile::Statement { style, .. }
            | SlideFile::Bullets { style, .. }
            | SlideFile::Code { style, .. }
            | SlideFile::Compare { style, .. }
            | SlideFile::Table { style, .. }
            | SlideFile::Bars { style, .. }
            | SlideFile::Line { style, .. }
            | SlideFile::Image { style, .. }
            | SlideFile::Quote { style, .. }
            | SlideFile::Agenda { style, .. }
            | SlideFile::Timeline { style, .. }
            | SlideFile::KpiGrid { style, .. }
            | SlideFile::Diagram { style, .. }
            | SlideFile::Math { style, .. }
            | SlideFile::Media { style, .. }
            | SlideFile::Donut { style, .. }
            | SlideFile::Stacked { style, .. }
            | SlideFile::Area { style, .. }
            | SlideFile::Heatmap { style, .. }
            | SlideFile::Waterfall { style, .. }
            | SlideFile::Mermaid { style, .. }
            | SlideFile::Section { style, .. }
            | SlideFile::Stat { style, .. }
            | SlideFile::Flow { style, .. }
            | SlideFile::Split { style, .. }
            | SlideFile::Bento { style, .. }
            | SlideFile::Cards { style, .. }
            | SlideFile::Matrix2x2 { style, .. }
            | SlideFile::End { style, .. } => style.as_ref(),
        }
    }

    /// Structural errors an author can fix before any rendering: empties, newlines inside a code
    /// line, malformed reveal thresholds, a flow that cannot fit.

    pub(crate) fn into_slide(self) -> Slide {
        match self {
            SlideFile::Cover {
                kicker,
                title,
                lead,
                meta,
                ..
            } => Slide::Cover {
                kicker: leak(kicker),
                title: leak_strings(title),
                lead: leak(lead),
                meta: leak(meta),
            },
            SlideFile::Statement { lines, note, .. } => Slide::Statement {
                lines: leak_strings(lines),
                note: leak(note),
            },
            SlideFile::Bullets {
                kicker,
                title,
                items,
                reveal,
                ..
            } => Slide::Bullets {
                kicker: leak(kicker),
                title: leak(title),
                items: leak_rows(items),
                steps: leak_steps(reveal),
            },
            SlideFile::Code {
                kicker,
                title,
                lang,
                label,
                code,
                note,
                reveal,
                diff,
                filename,
                highlight,
                ..
            } => Slide::Code {
                kicker: leak(kicker),
                title: leak(title),
                lang,
                label: leak(label),
                lines: leak(code.join("\n")),
                note: leak(note),
                steps: leak_steps(reveal),
                diff,
                filename: leak(filename),
                highlight: Box::leak(highlight.into_boxed_slice()),
            },
            SlideFile::Compare {
                kicker,
                title,
                left,
                right,
                note,
                ..
            } => Slide::Compare {
                kicker: leak(kicker),
                title: leak(title),
                left: left.into_side(),
                right: right.into_side(),
                note: leak(note),
            },
            SlideFile::Table {
                kicker,
                title,
                headers,
                rows,
                note,
                ..
            } => Slide::Table {
                kicker: leak(kicker),
                title: leak(title),
                headers: leak_strings(headers),
                rows: leak_table(rows),
                note: leak(note),
            },
            SlideFile::Bars {
                kicker,
                title,
                unit,
                items,
                note,
                ..
            } => {
                let items: Vec<(&'static str, f32)> = items
                    .into_iter()
                    .map(|bar| (leak(bar.label), bar.value as f32))
                    .collect();
                Slide::Bars {
                    kicker: leak(kicker),
                    title: leak(title),
                    unit: leak(unit),
                    items: Box::leak(items.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::Line {
                kicker,
                title,
                unit,
                labels,
                series,
                scatter,
                label_endpoints,
                note,
                ..
            } => {
                let labels: &'static [&'static str] = Box::leak(
                    labels
                        .into_iter()
                        .map(|label| leak(label))
                        .collect::<Vec<&'static str>>()
                        .into_boxed_slice(),
                );
                let series: Vec<(&'static str, &'static [f32])> = series
                    .into_iter()
                    .map(|line| {
                        let values: &'static [f32] = Box::leak(line.values.into_boxed_slice());
                        (leak(line.label), values)
                    })
                    .collect();
                Slide::Line {
                    kicker: leak(kicker),
                    title: leak(title),
                    unit: leak(unit),
                    labels,
                    series: Box::leak(series.into_boxed_slice()),
                    scatter,
                    label_endpoints,
                    note: leak(note),
                }
            }
            SlideFile::Image {
                kicker,
                title,
                asset,
                alt,
                fit,
                side,
                note,
                ..
            } => Slide::Image {
                kicker: leak(kicker),
                title: leak(title),
                asset: leak(asset),
                alt: leak(alt),
                fit,
                side,
                note: leak(note),
            },
            SlideFile::Quote {
                kicker,
                quote,
                author,
                role,
                note,
                ..
            } => Slide::Quote {
                kicker: leak(kicker),
                lines: leak_strings(quote),
                author: leak(author),
                role: leak(role),
                note: leak(note),
            },
            SlideFile::Agenda {
                kicker,
                title,
                items,
                active,
                note,
                ..
            } => {
                let items: Vec<(&'static str, &'static str)> = items
                    .into_iter()
                    .map(|item| (leak(item.title), leak(item.detail)))
                    .collect();
                Slide::Agenda {
                    kicker: leak(kicker),
                    title: leak(title),
                    items: Box::leak(items.into_boxed_slice()),
                    active: active.unwrap_or(0),
                    note: leak(note),
                }
            }
            SlideFile::Timeline {
                kicker,
                title,
                items,
                note,
                ..
            } => {
                let items: Vec<Milestone> = items
                    .into_iter()
                    .map(|item| Milestone {
                        date: leak(item.date),
                        title: leak(item.title),
                        detail: leak(item.detail),
                        status: item.status,
                    })
                    .collect();
                Slide::Timeline {
                    kicker: leak(kicker),
                    title: leak(title),
                    items: Box::leak(items.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::KpiGrid {
                kicker,
                title,
                items,
                note,
                ..
            } => {
                let items: Vec<Kpi> = items
                    .into_iter()
                    .map(|item| Kpi {
                        value: leak(item.value),
                        label: leak(item.label),
                        delta: leak(item.delta),
                        tone: item.tone,
                        trend: Box::leak(item.trend.into_boxed_slice()),
                        icon: leak(item.icon),
                    })
                    .collect();
                Slide::KpiGrid {
                    kicker: leak(kicker),
                    title: leak(title),
                    items: Box::leak(items.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::Diagram {
                kicker,
                title,
                direction,
                nodes,
                edges,
                note,
                ..
            } => {
                let nodes: Vec<DiagramNode> = nodes
                    .into_iter()
                    .map(|node| DiagramNode {
                        id: leak(node.id),
                        label: leak(node.label),
                        sublabel: leak(node.sublabel),
                        shape: node.shape,
                        tone: node.tone,
                        col: node.col,
                        row: node.row,
                    })
                    .collect();
                let edges: Vec<DiagramEdge> = edges
                    .into_iter()
                    .map(|edge| DiagramEdge {
                        from: leak(edge.from),
                        to: leak(edge.to),
                        label: leak(edge.label),
                        style: edge.style,
                        bidirectional: edge.bidirectional,
                    })
                    .collect();
                Slide::Diagram {
                    kicker: leak(kicker),
                    title: leak(title),
                    direction,
                    nodes: Box::leak(nodes.into_boxed_slice()),
                    edges: Box::leak(edges.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::Math {
                kicker,
                title,
                tex,
                note,
                ..
            } => Slide::Math {
                kicker: leak(kicker),
                title: leak(title),
                tex: leak(tex),
                note: leak(note),
            },
            SlideFile::Media {
                kicker,
                title,
                kind,
                src,
                poster,
                alt,
                waveform,
                captions,
                note,
                ..
            } => Slide::Media {
                kicker: leak(kicker),
                title: leak(title),
                kind,
                src: leak(src),
                poster: leak(poster),
                alt: leak(alt),
                waveform,
                captions: leak(captions),
                note: leak(note),
            },
            SlideFile::Donut {
                kicker,
                title,
                items,
                center_value,
                center_label,
                note,
                ..
            } => {
                let items: Vec<(&'static str, f32)> = items
                    .into_iter()
                    .map(|slice| (leak(slice.label), slice.value as f32))
                    .collect();
                Slide::Donut {
                    kicker: leak(kicker),
                    title: leak(title),
                    items: Box::leak(items.into_boxed_slice()),
                    center_value: leak(center_value),
                    center_label: leak(center_label),
                    note: leak(note),
                }
            }
            SlideFile::Stacked {
                kicker,
                title,
                unit,
                labels,
                series,
                note,
                ..
            } => Slide::Stacked {
                kicker: leak(kicker),
                title: leak(title),
                unit: leak(unit),
                labels: leak_strings(labels),
                series: leak_series(series),
                note: leak(note),
            },
            SlideFile::Area {
                kicker,
                title,
                unit,
                labels,
                series,
                note,
                ..
            } => Slide::Area {
                kicker: leak(kicker),
                title: leak(title),
                unit: leak(unit),
                labels: leak_strings(labels),
                series: leak_series(series),
                note: leak(note),
            },
            SlideFile::Heatmap {
                kicker,
                title,
                rows,
                cols,
                values,
                unit,
                show_values,
                note,
                ..
            } => {
                let values: Vec<&'static [f32]> = values
                    .into_iter()
                    .map(|row| Box::leak(row.into_boxed_slice()) as &'static [f32])
                    .collect();
                Slide::Heatmap {
                    kicker: leak(kicker),
                    title: leak(title),
                    rows: leak_strings(rows),
                    cols: leak_strings(cols),
                    values: Box::leak(values.into_boxed_slice()),
                    unit: leak(unit),
                    show_values,
                    note: leak(note),
                }
            }
            SlideFile::Waterfall {
                kicker,
                title,
                unit,
                steps,
                note,
                ..
            } => {
                let steps: Vec<(&'static str, f32, bool)> = steps
                    .into_iter()
                    .map(|step| {
                        (
                            leak(step.label),
                            step.value as f32,
                            step.kind == WaterfallKind::Total,
                        )
                    })
                    .collect();
                Slide::Waterfall {
                    kicker: leak(kicker),
                    title: leak(title),
                    unit: leak(unit),
                    steps: Box::leak(steps.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::Mermaid {
                kicker,
                title,
                source,
                note,
                ..
            } => Slide::Mermaid {
                kicker: leak(kicker),
                title: leak(title),
                source: leak(source),
                note: leak(note),
            },
            SlideFile::Section {
                kicker,
                number,
                title,
                note,
                ..
            } => Slide::Section {
                kicker: leak(kicker),
                number: leak(number),
                title: leak(title),
                note: leak(note),
            },
            SlideFile::Stat {
                value,
                label,
                note,
                trend,
                ..
            } => Slide::Stat {
                value: leak(value),
                label: leak(label),
                note: leak(note),
                trend: Box::leak(trend.into_boxed_slice()),
            },
            SlideFile::Flow {
                kicker,
                title,
                steps,
                note,
                ..
            } => Slide::Flow {
                kicker: leak(kicker),
                title: leak(title),
                steps: leak_nodes(steps),
                note: leak(note),
            },
            SlideFile::Split {
                kicker,
                title,
                ratio,
                left,
                right,
                note,
                ..
            } => {
                let left_pct =
                    parse_ratio(&ratio).expect("validated ratio parses during slide lowering");
                Slide::Split {
                    kicker: leak(kicker),
                    title: leak(title),
                    left_pct,
                    left: left.into_pane(),
                    right: right.into_pane(),
                    note: leak(note),
                }
            }
            SlideFile::Bento {
                kicker,
                title,
                cols,
                rows,
                cells,
                note,
                ..
            } => {
                let cells: Vec<BentoCell> = cells
                    .into_iter()
                    .map(|cell| BentoCell {
                        col: cell.col - 1,
                        row: cell.row - 1,
                        col_span: cell.col_span,
                        row_span: cell.row_span,
                        pane: (*cell.pane).into_pane(),
                    })
                    .collect();
                Slide::Bento {
                    kicker: leak(kicker),
                    title: leak(title),
                    cols,
                    rows,
                    cells: Box::leak(cells.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::Cards {
                kicker,
                title,
                items,
                note,
                ..
            } => {
                let items: Vec<CardItem> = items
                    .into_iter()
                    .map(|item| CardItem {
                        icon: leak(item.icon),
                        title: leak(item.title),
                        body: leak(item.body),
                        tone: item.tone,
                        badge: leak(item.badge),
                        featured: item.featured,
                    })
                    .collect();
                Slide::Cards {
                    kicker: leak(kicker),
                    title: leak(title),
                    items: Box::leak(items.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::Matrix2x2 {
                kicker,
                title,
                x_axis,
                y_axis,
                quadrants,
                items,
                note,
                ..
            } => {
                let items: Vec<MatrixItem> = items
                    .into_iter()
                    .map(|item| MatrixItem {
                        label: leak(item.label),
                        x: item.x,
                        y: item.y,
                        tone: item.tone,
                    })
                    .collect();
                Slide::Matrix2x2 {
                    kicker: leak(kicker),
                    title: leak(title),
                    x_axis: leak_strings(x_axis),
                    y_axis: leak_strings(y_axis),
                    quadrants: leak_strings(quadrants),
                    items: Box::leak(items.into_boxed_slice()),
                    note: leak(note),
                }
            }
            SlideFile::End {
                title, lead, url, ..
            } => Slide::End {
                title: leak_strings(title),
                lead: leak(lead),
                url: leak(url),
            },
        }
    }
}

impl PaneFile {
    pub(crate) fn into_pane(self) -> Pane {
        match self {
            PaneFile::Code {
                lang,
                label,
                code,
                diff,
                filename,
                highlight,
            } => Pane::Code {
                lang,
                label: leak(if label.is_empty() {
                    lang.name().to_string()
                } else {
                    label
                }),
                lines: leak(code.join("\n")),
                filename: leak(filename),
                diff,
                highlight: Box::leak(highlight.into_boxed_slice()),
            },
            PaneFile::Bullets { items } => Pane::Bullets {
                items: leak_rows(items),
            },
            PaneFile::Bars { unit, items } => {
                let items: Vec<(&'static str, f32)> = items
                    .into_iter()
                    .map(|bar| (leak(bar.label), bar.value as f32))
                    .collect();
                Pane::Bars {
                    unit: leak(unit),
                    items: Box::leak(items.into_boxed_slice()),
                }
            }
            PaneFile::Line {
                unit,
                labels,
                series,
                scatter,
            } => {
                let labels: &'static [&'static str] = Box::leak(
                    labels
                        .into_iter()
                        .map(leak)
                        .collect::<Vec<&'static str>>()
                        .into_boxed_slice(),
                );
                let series: Vec<(&'static str, &'static [f32])> = series
                    .into_iter()
                    .map(|line| {
                        let values: &'static [f32] = Box::leak(line.values.into_boxed_slice());
                        (leak(line.label), values)
                    })
                    .collect();
                Pane::Line {
                    unit: leak(unit),
                    labels,
                    series: Box::leak(series.into_boxed_slice()),
                    scatter,
                }
            }
            PaneFile::Table { headers, rows } => Pane::Table {
                headers: leak_strings(headers),
                rows: leak_table(rows),
            },
            PaneFile::Mermaid { source } => Pane::Mermaid {
                source: leak(source),
            },
            PaneFile::Image { asset, alt, fit } => Pane::Image {
                asset: leak(asset),
                alt: leak(alt),
                fit,
            },
            PaneFile::KpiGrid { items } => {
                let items: Vec<Kpi> = items
                    .into_iter()
                    .map(|item| Kpi {
                        value: leak(item.value),
                        label: leak(item.label),
                        delta: leak(item.delta),
                        tone: item.tone,
                        trend: Box::leak(item.trend.into_boxed_slice()),
                        icon: leak(item.icon),
                    })
                    .collect();
                Pane::KpiGrid {
                    items: Box::leak(items.into_boxed_slice()),
                }
            }
            PaneFile::Stat {
                value,
                label,
                trend,
            } => Pane::Stat {
                value: leak(value),
                label: leak(label),
                trend: Box::leak(trend.into_boxed_slice()),
            },
            PaneFile::Callout {
                tone,
                icon,
                title,
                body,
            } => Pane::Callout {
                tone,
                icon: leak(icon),
                title: leak(title),
                body: leak(body),
            },
        }
    }
}
