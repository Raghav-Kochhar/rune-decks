//! The deck itself: fourteen slides as data, plus the content-budget audit that fails a build
//! before a human has to notice an overflow.

use crate::model::data_bind::{DataFinding, resolve_data};
pub use crate::model::data_bind::{filter_source_text, parse_tag_list};
use crate::model::expand::{SlideOrigin, apply_vars, expand_includes};
use crate::model::schema::{DeckFile, SlideFile, ThemeChoice};
pub use crate::model::style::{Background, BackgroundKind, ChromeMode, SlideStyle};
use crate::model::validate::{validate_footnotes, validate_mermaid_source};
use crate::model::{leak, leak_strings};
use crate::theme;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const W: f32 = 1280.0;
pub const H: f32 = 720.0;

#[derive(
    Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Bad,
    Good,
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
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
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
pub enum MilestoneStatus {
    Done,
    Active,
    #[default]
    Planned,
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
pub enum MediaKind {
    #[default]
    Video,
    Audio,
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
pub enum DeltaTone {
    #[default]
    Neutral,
    Good,
    Bad,
    Accent,
}

#[derive(Clone, Copy, Debug)]
pub struct Milestone {
    pub date: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub status: MilestoneStatus,
}

#[derive(Clone, Copy, Debug)]
pub struct Kpi {
    pub value: &'static str,
    pub label: &'static str,
    pub delta: &'static str,
    pub tone: DeltaTone,
    pub trend: &'static [f32],
    pub icon: &'static str,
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
pub enum WaterfallKind {
    #[default]
    Delta,
    Total,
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
pub enum DiagramDirection {
    #[default]
    Lr,
    Tb,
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
pub enum NodeShape {
    #[default]
    Box,
    Pill,
    Cylinder,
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
pub enum NodeTone {
    #[default]
    Neutral,
    Accent,
    Good,
    Bad,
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
pub enum EdgeStyle {
    #[default]
    Solid,
    Dashed,
}

#[derive(Clone, Copy, Debug)]
pub struct DiagramNode {
    pub id: &'static str,
    pub label: &'static str,
    pub sublabel: &'static str,
    pub shape: NodeShape,
    pub tone: NodeTone,
    pub col: Option<usize>,
    pub row: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct DiagramEdge {
    pub from: &'static str,
    pub to: &'static str,
    pub label: &'static str,
    pub style: EdgeStyle,
    pub bidirectional: bool,
}

/// Grid placement for a diagram: rank count and one `(column, row)` per node.
/// Explicit `col`/`row` wins; otherwise longest-path rank layering (capped at 6 columns so a
/// cycle cannot grow the diagram forever), declaration order within a rank.
pub fn diagram_layout(
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
) -> (usize, Vec<(usize, usize)>) {
    let explicit = nodes.iter().any(|node| node.col.is_some());
    let mut columns = vec![0usize; nodes.len()];
    if explicit {
        for (k, node) in nodes.iter().enumerate() {
            columns[k] = node.col.unwrap_or(0).min(5);
        }
    } else {
        for _ in 0..nodes.len() {
            let mut changed = false;
            for edge in edges {
                let from = nodes.iter().position(|node| node.id == edge.from);
                let to = nodes.iter().position(|node| node.id == edge.to);
                if let (Some(from), Some(to)) = (from, to) {
                    if from != to {
                        let candidate = (columns[from] + 1).min(5);
                        if candidate > columns[to] {
                            columns[to] = candidate;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
    let rank_count = columns.iter().copied().max().unwrap_or(0) + 1;
    let mut per_column = vec![0usize; rank_count];
    let mut rows = vec![0usize; nodes.len()];
    for (k, node) in nodes.iter().enumerate() {
        if explicit {
            if let Some(row) = node.row {
                rows[k] = row;
                per_column[columns[k]] = per_column[columns[k]].max(row + 1);
                continue;
            }
        }
        rows[k] = per_column[columns[k]];
        per_column[columns[k]] += 1;
    }
    (rank_count, columns.into_iter().zip(rows).collect())
}

#[derive(Clone, Copy, Debug)]
pub struct CompareSide {
    pub title: &'static str,
    pub tone: Tone,
    pub rows: &'static [&'static str],
}

#[derive(Clone, Copy, Debug)]
pub enum Slide {
    Cover {
        kicker: &'static str,
        title: &'static [&'static str],
        lead: &'static str,
        meta: &'static str,
    },
    Statement {
        lines: &'static [&'static str],
        note: &'static str,
    },
    Bullets {
        kicker: &'static str,
        title: &'static str,
        items: &'static [(&'static str, &'static str)],
        /// How many items are visible after each reveal press. Empty means all at once.
        steps: &'static [usize],
    },
    Code {
        kicker: &'static str,
        title: &'static str,
        lang: crate::code::Lang,
        label: &'static str,
        lines: &'static str,
        note: &'static str,
        diff: bool,
        /// How many code lines are visible after each reveal press. Empty means all at once.
        steps: &'static [usize],
        filename: &'static str,
        /// 1-based line numbers drawn with an emphasis tint.
        highlight: &'static [usize],
    },
    Compare {
        kicker: &'static str,
        title: &'static str,
        left: CompareSide,
        right: CompareSide,
        note: &'static str,
    },
    Table {
        kicker: &'static str,
        title: &'static str,
        headers: &'static [&'static str],
        rows: &'static [&'static [&'static str]],
        note: &'static str,
    },
    Bars {
        kicker: &'static str,
        title: &'static str,
        unit: &'static str,
        items: &'static [(&'static str, f32)],
        note: &'static str,
    },
    Line {
        kicker: &'static str,
        title: &'static str,
        unit: &'static str,
        labels: &'static [&'static str],
        series: &'static [(&'static str, &'static [f32])],
        scatter: bool,
        label_endpoints: bool,
        note: &'static str,
    },
    Image {
        kicker: &'static str,
        title: &'static str,
        asset: &'static str,
        alt: &'static str,
        fit: ImageFit,
        /// Image beside the copy instead of below it.
        side: bool,
        note: &'static str,
    },
    Quote {
        kicker: &'static str,
        lines: &'static [&'static str],
        author: &'static str,
        role: &'static str,
        note: &'static str,
    },
    Agenda {
        kicker: &'static str,
        title: &'static str,
        items: &'static [(&'static str, &'static str)],
        /// 1-based highlighted item; 0 highlights none.
        active: usize,
        note: &'static str,
    },
    Timeline {
        kicker: &'static str,
        title: &'static str,
        items: &'static [Milestone],
        note: &'static str,
    },
    KpiGrid {
        kicker: &'static str,
        title: &'static str,
        items: &'static [Kpi],
        note: &'static str,
    },
    Diagram {
        kicker: &'static str,
        title: &'static str,
        direction: DiagramDirection,
        nodes: &'static [DiagramNode],
        edges: &'static [DiagramEdge],
        note: &'static str,
    },
    Math {
        kicker: &'static str,
        title: &'static str,
        tex: &'static str,
        note: &'static str,
    },
    Media {
        kicker: &'static str,
        title: &'static str,
        kind: MediaKind,
        src: &'static str,
        poster: &'static str,
        alt: &'static str,
        waveform: bool,
        captions: &'static str,
        note: &'static str,
    },
    Donut {
        kicker: &'static str,
        title: &'static str,
        items: &'static [(&'static str, f32)],
        center_value: &'static str,
        center_label: &'static str,
        note: &'static str,
    },
    Stacked {
        kicker: &'static str,
        title: &'static str,
        unit: &'static str,
        labels: &'static [&'static str],
        series: &'static [(&'static str, &'static [f32])],
        note: &'static str,
    },
    Area {
        kicker: &'static str,
        title: &'static str,
        unit: &'static str,
        labels: &'static [&'static str],
        series: &'static [(&'static str, &'static [f32])],
        note: &'static str,
    },
    Heatmap {
        kicker: &'static str,
        title: &'static str,
        rows: &'static [&'static str],
        cols: &'static [&'static str],
        values: &'static [&'static [f32]],
        unit: &'static str,
        show_values: bool,
        note: &'static str,
    },
    Waterfall {
        kicker: &'static str,
        title: &'static str,
        unit: &'static str,
        steps: &'static [(&'static str, f32, bool)],
        note: &'static str,
    },
    Mermaid {
        kicker: &'static str,
        title: &'static str,
        source: &'static str,
        note: &'static str,
    },
    Section {
        kicker: &'static str,
        number: &'static str,
        title: &'static str,
        note: &'static str,
    },
    Stat {
        value: &'static str,
        label: &'static str,
        note: &'static str,
        /// Optional sparkline values, oldest first.
        trend: &'static [f32],
    },
    Flow {
        kicker: &'static str,
        title: &'static str,
        steps: &'static [(&'static str, &'static str)],
        note: &'static str,
    },
    Split {
        kicker: &'static str,
        title: &'static str,
        /// Left percentage, 1..=99; right is `100 - left`.
        left_pct: u8,
        left: Pane,
        right: Pane,
        note: &'static str,
    },
    Bento {
        kicker: &'static str,
        title: &'static str,
        cols: usize,
        rows: usize,
        cells: &'static [BentoCell],
        note: &'static str,
    },
    Cards {
        kicker: &'static str,
        title: &'static str,
        items: &'static [CardItem],
        note: &'static str,
    },
    Matrix2x2 {
        kicker: &'static str,
        title: &'static str,
        x_axis: &'static [&'static str],
        y_axis: &'static [&'static str],
        quadrants: &'static [&'static str],
        items: &'static [MatrixItem],
        note: &'static str,
    },
    End {
        title: &'static [&'static str],
        lead: &'static str,
        url: &'static str,
    },
}

/// One cell on a `bento` grid. Coordinates are zero-based after lowering; the schema is 1-based.
#[derive(Clone, Copy, Debug)]
pub struct BentoCell {
    pub col: usize,
    pub row: usize,
    pub col_span: usize,
    pub row_span: usize,
    pub pane: Pane,
}

/// One icon-headed pillar card.
#[derive(Clone, Copy, Debug)]
pub struct CardItem {
    pub icon: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub tone: DeltaTone,
    pub badge: &'static str,
    pub featured: bool,
}

/// One point in a 2x2 priority matrix; `x` and `y` are normalized to `0.0..=1.0`.
#[derive(Clone, Copy, Debug)]
pub struct MatrixItem {
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub tone: DeltaTone,
}

/// One compact pane in a `split` or `bento` slide. The allowlist keeps panes contract-safe: no
/// freeform coordinates, no nested splits and no arbitrary text blobs.
#[derive(Clone, Copy, Debug)]
pub enum Pane {
    Code {
        lang: crate::code::Lang,
        label: &'static str,
        lines: &'static str,
        filename: &'static str,
        diff: bool,
        highlight: &'static [usize],
    },
    Bullets {
        items: &'static [(&'static str, &'static str)],
    },
    Bars {
        unit: &'static str,
        items: &'static [(&'static str, f32)],
    },
    Line {
        unit: &'static str,
        labels: &'static [&'static str],
        series: &'static [(&'static str, &'static [f32])],
        scatter: bool,
    },
    Table {
        headers: &'static [&'static str],
        rows: &'static [&'static [&'static str]],
    },
    Mermaid {
        source: &'static str,
    },
    Image {
        asset: &'static str,
        alt: &'static str,
        fit: ImageFit,
    },
    KpiGrid {
        items: &'static [Kpi],
    },
    Stat {
        value: &'static str,
        label: &'static str,
        trend: &'static [f32],
    },
    Callout {
        tone: DeltaTone,
        icon: &'static str,
        title: &'static str,
        body: &'static str,
    },
}

impl Pane {
    pub fn kind(&self) -> &'static str {
        match self {
            Pane::Code { .. } => "code",
            Pane::Bullets { .. } => "bullets",
            Pane::Bars { .. } => "bars",
            Pane::Line { .. } => "line",
            Pane::Table { .. } => "table",
            Pane::Mermaid { .. } => "mermaid",
            Pane::Image { .. } => "image",
            Pane::KpiGrid { .. } => "kpi_grid",
            Pane::Stat { .. } => "stat",
            Pane::Callout { .. } => "callout",
        }
    }

    pub fn words(&self) -> usize {
        let count = |text: &str| text.split_whitespace().count();
        match self {
            Pane::Code { .. } | Pane::Bars { .. } | Pane::Line { .. } | Pane::Image { .. } => 0,
            Pane::Bullets { items } => items
                .iter()
                .map(|(term, desc)| count(term) + count(desc))
                .sum(),
            Pane::Table { headers, rows } => {
                headers.iter().map(|h| count(h)).sum::<usize>()
                    + rows
                        .iter()
                        .flat_map(|row| row.iter())
                        .map(|c| count(c))
                        .sum::<usize>()
            }
            Pane::Mermaid { .. } => 0,
            Pane::KpiGrid { items } => items
                .iter()
                .map(|item| count(item.value) + count(item.label) + count(item.delta))
                .sum(),
            Pane::Stat { value, label, .. } => count(value) + count(label),
            Pane::Callout { title, body, .. } => count(title) + count(body),
        }
    }

    pub fn plain_text(&self) -> String {
        match self {
            Pane::Code { lines, .. } => (*lines).to_string(),
            Pane::Bullets { items } => items
                .iter()
                .map(|(term, desc)| {
                    format!("{}: {}", crate::rich::copy(term), crate::rich::copy(desc))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Pane::Bars { items, .. } => items
                .iter()
                .map(|(label, value)| format!("{label} {value}"))
                .collect::<Vec<_>>()
                .join("\n"),
            Pane::Line { labels, series, .. } => {
                let mut out = labels.join(" ");
                for (name, values) in *series {
                    out.push_str(&format!("\n{name}: {values:?}"));
                }
                out
            }
            Pane::Table { headers, rows } => {
                let mut out = headers.join(" | ");
                for row in *rows {
                    out.push('\n');
                    out.push_str(&row.join(" | "));
                }
                out
            }
            Pane::Mermaid { source } => (*source).to_string(),
            Pane::Image { alt, .. } => (*alt).to_string(),
            Pane::KpiGrid { items } => items
                .iter()
                .map(|item| format!("{} {}", item.value, item.label))
                .collect::<Vec<_>>()
                .join("\n"),
            Pane::Stat { value, label, .. } => format!("{value} {label}"),
            Pane::Callout { title, body, .. } => {
                format!("{}: {}", crate::rich::copy(title), crate::rich::copy(body))
            }
        }
    }
}

const HELLO: &str = r#"struct State { on: bool }

fn view(s: &State, _: &mut Cx<State>) -> El {
    let knob = el().size(18.0, 18.0).radius(9.0)
        .absolute(if s.on { 18.0 } else { 2.0 }, 2.0);
    let switch = el().key("switch").size(38.0, 22.0)
        .radius(11.0)
        .on_press(|s: &mut State| s.on = !s.on)
        .child(knob);
    col().w_full().h_full().center()
        .child(text(if s.on { "On" } else { "Off" }))
        .child(switch)
}"#;

const INSTANCE: &str = r#"#[repr(C)]
#[derive(Clone, Copy)]
pub struct Instance {
    pub rect:   [f32; 4],  // device pixels
    pub radii:  [f32; 4],
    pub fill:   [f32; 4],
    pub border: [f32; 4],
    pub params: [f32; 4],
    pub uv:     [f32; 4],
    pub clip:   [f32; 4],
    pub fade:   [f32; 4],
}
// eight lanes of four floats: 128 bytes"#;

const CLI: &str = r#"# one slide, no display server, fixed clock
deck app --scene 04-hello --snap slide.png \
     --size 1280x720 --scale 1.5 --settle

# the same slide as four seconds of motion
deck app --scene 04-hello --video slide.mp4 \
     --fps 120 --video-fps 60 --until-idle 0.4

# and the layout contract, failing CI on overflow
cargo run --bin deck -- check"#;

pub static DECK: &[Slide] = &[
    Slide::Cover {
        kicker: "RUNE DECK  /  2026",
        title: &["Pixels you", "can prove."],
        lead: "A native technical deck. One renderer, one instance stream, and a machine that checks \
               the result before a person has to.",
        meta: "Raghav Kochhar   /   December 2026",
    },
    Slide::Statement {
        lines: &["Most interfaces are", "verified by being looked at."],
        note: "This one can be verified by a machine.",
    },
    Slide::Bullets {
        kicker: "THE STACK",
        title: "A framework built to be checked",
        steps: &[2, 3],
        items: &[
            (
                "Own renderer",
                "One 128-byte instance stream feeds every platform.",
            ),
            (
                "Own text stack",
                "CoreGraphics-matched smoothing, GPU outline coverage.",
            ),
            ("Analytic springs", "Views never run just to animate."),
            (
                "Headless first",
                "PNG, element tree and scripted input are part of the API.",
            ),
        ],
    },
    Slide::Code {
        kicker: "THE WHOLE SURFACE",
        title: "One state type. One view function.",
        lang: crate::code::Lang::Rust,
        label: "rust",
        lines: HELLO,
        note: "Layout, springs, GPU, accessibility and input are the framework's problem.",
        steps: &[3, 9],
        diff: false,
        filename: "",
        highlight: &[],
    },
    Slide::Stat {
        value: "0",
        label: "web views, JS bridges or DOM nodes",
        note: "D3D12, Metal, Vulkan and WebGPU targets, all from one Rust crate.",
        trend: &[],
    },
    Slide::Compare {
        kicker: "THE TRADE",
        title: "What Electron asks for",
        left: CompareSide {
            title: "Electron",
            tone: Tone::Bad,
            rows: &[
                "100-300 MB before your first line",
                "Chromium owns the frame budget",
                "Visual tests need a browser harness",
                "One renderer, but not the OS's",
            ],
        },
        right: CompareSide {
            title: "Rune",
            tone: Tone::Good,
            rows: &[
                "A few MB, no runtime to ship",
                "Your code owns the frame",
                "Visual tests are a built-in flag",
                "One renderer, native on six targets",
            ],
        },
        note: "The trade is real. Choose the side your product can afford.",
    },
    Slide::Flow {
        kicker: "ONE FRAME",
        title: "Where the pixels come from",
        steps: &[
            ("view", "pure Rust"),
            ("layout", "Taffy"),
            ("paint", "instances"),
            ("present", "GPU"),
        ],
        note: "Motion between commits never re-runs the view: springs move retained values.",
    },
    Slide::Code {
        kicker: "THE CONTRACT",
        title: "One record draws all of it",
        lang: crate::code::Lang::Rust,
        label: "rust",
        lines: INSTANCE,
        note: "Rects, shadows, gradients, glyphs and images share one uber-quad pipeline.",
        steps: &[3, 11],
        diff: false,
        filename: "",
        highlight: &[],
    },
    Slide::Bullets {
        kicker: "IN THE BOX",
        title: "The unglamorous ninety percent",
        steps: &[2, 3],
        items: &[
            (
                "Text and editing",
                "IME on five platforms, rich text, multi-caret, spellcheck.",
            ),
            (
                "Accessibility",
                "AccessKit trees on every target, diffed per frame.",
            ),
            (
                "Media",
                "Zero-copy video surfaces on Metal, D3D12 and dmabuf.",
            ),
            (
                "Components",
                "Markdown, seventeen diagram types, code editor, diff views.",
            ),
        ],
    },
    Slide::Statement {
        lines: &["The export is not a", "reimplementation."],
        note: "It is the same instance stream, rendered offscreen on a fixed clock.",
    },
    Slide::Code {
        kicker: "HEADLESS IS A HOST",
        title: "Every app is born with a machine API",
        lang: crate::code::Lang::Shell,
        label: "shell",
        lines: CLI,
        note: "Frames, trees, input and video: all of it addressable from a build script.",
        steps: &[4, 8],
        diff: false,
        filename: "",
        highlight: &[],
    },
    Slide::Stat {
        value: "1.5\u{00d7}",
        label: "the deck you are reading, exported from the build",
        note: "1280x720 points at 1.5 scale is a 1920x1080 slide from the same binary.",
        trend: &[],
    },
    Slide::Compare {
        kicker: "HONESTLY",
        title: "What you give up today",
        left: CompareSide {
            title: "The cost",
            tone: Tone::Bad,
            rows: &[
                "Pre-release: pin a revision",
                "No general render thread yet",
                "A young ecosystem",
            ],
        },
        right: CompareSide {
            title: "When it pays",
            tone: Tone::Good,
            rows: &[
                "When pixels are the product",
                "When you ship on five platforms",
                "When an agent maintains the UI",
            ],
        },
        note: "The trade is real. Choose the side your product can afford.",
    },
    Slide::End {
        title: &["Build the thing", "that can check itself."],
        lead: "Rune is MIT licensed. This deck is about 2,000 lines of Rust.",
        url: "github.com/anomalyco/rune",
    },
];

/// Average advance in em for the bundled sans face at mixed case. Deliberately conservative:
/// the audit should fire before a real overflow does.
pub(crate) const SANS_EM: f32 = 0.56;
const MONO_EM: f32 = 0.60;

/// Blocks the bundled Inter family does not cover, so the runtime must borrow a system face.
fn needs_font_fallback(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0900..=0x097F // Devanagari
        | 0x0E00..=0x0E7F // Thai
        | 0x1100..=0x11FF // Hangul Jamo
        | 0x2E80..=0xA4CF // CJK radicals through Yi
        | 0xAC00..=0xD7AF // Hangul syllables
        | 0xF900..=0xFAFF // CJK compatibility ideographs
        | 0xFE30..=0xFE4F // CJK compatibility forms
        | 0xFF00..=0xFFEF // full-width and half-width forms
        | 0x1F000..=0x1FAFF // emoji and pictographs
        | 0x20000..=0x2FA1F // CJK extensions
    )
}

/// Wide glyphs (CJK, Hangul, full-width forms) take about an em; Latin takes the face's average.
fn estimated_em(text: &str, base: f32) -> f32 {
    text.chars()
        .map(|c| {
            match c as u32 {
                0x2E80..=0x9FFF // CJK radicals through unified ideographs
                | 0xAC00..=0xD7A3 // Hangul syllables
                | 0xF900..=0xFAFF // CJK compatibility ideographs
                | 0xFE30..=0xFE4F // CJK compatibility forms
                | 0xFF00..=0xFF60 // full-width forms
                | 0x1F300..=0x1FAFF // emoji
                | 0x20000..=0x2FA1F => 1.0,
                _ => base,
            }
        })
        .sum()
}

pub(crate) fn fits(text: &str, em: f32, size: f32, avail: f32) -> bool {
    estimated_em(text, em) * size <= avail
}

/// Column widths proportional to their widest cell, clamped so no column becomes a sliver or a
/// desert, then scaled to the content width. Shared by the renderer and the audit.
pub fn table_column_widths(title: &str, headers: &[&str], rows: &[&[&str]]) -> Vec<f32> {
    let mut desired = vec![0.0f32; headers.len()];
    for (column, header) in headers.iter().enumerate() {
        desired[column] = estimated_em(header, SANS_EM) * theme::BODY.size + 32.0;
    }
    for row in rows {
        for (column, cell) in row.iter().enumerate().take(headers.len()) {
            desired[column] =
                desired[column].max(estimated_em(cell, SANS_EM) * theme::BODY.size + 32.0);
        }
    }
    // Natural widths, each with a readable floor. Narrow tables shrink-wrap to at least 560 pt
    // instead of stretching a two-column list across the whole frame.
    let natural: Vec<f32> = desired.into_iter().map(|width| width.max(120.0)).collect();
    let total: f32 = natural.iter().sum();
    if total <= 0.0 {
        return vec![theme::CONTENT_W / headers.len() as f32; headers.len()];
    }
    let title_w =
        (estimated_em(&crate::rich::copy(title), SANS_EM) * theme::H1.size).min(theme::CONTENT_W);
    let floor = 560.0f32.max(title_w);
    let target = total.clamp(floor, theme::CONTENT_W);
    natural.iter().map(|width| width / total * target).collect()
}

/// How many lines a paragraph needs in a column of `width`, at the same conservative estimate.
fn wrapped_lines(text: &str, em: f32, size: f32, width: f32) -> usize {
    let est = estimated_em(text, em) * size;
    (est / width).ceil().max(1.0) as usize
}

fn longest<'a>(lines: &[&'a str]) -> &'a str {
    lines
        .iter()
        .max_by_key(|l| l.chars().count())
        .copied()
        .unwrap_or("")
}

/// Height of an `H1` title at the content width, counting its wrapped lines.
fn title_height(title: &str) -> f32 {
    wrapped_lines(
        &crate::rich::copy(title),
        SANS_EM,
        theme::H1.size,
        theme::CONTENT_W,
    ) as f32
        * theme::H1.line_px()
}

/// Pane height for a split slide, leaving room for a wrapped title and optional note.
pub fn split_pane_height(title: &str) -> f32 {
    let lines = wrapped_lines(
        &crate::rich::copy(title),
        SANS_EM,
        theme::H1.size,
        theme::CONTENT_W,
    ) as f32;
    (382.0 - (lines - 1.0) * theme::H1.line_px()).max(220.0)
}

/// Grid and card geometry shared by cards, bento, matrix and their audits.
pub const CARD_GAP: f32 = 16.0;

pub fn cards_grid(count: usize) -> (usize, usize) {
    match count {
        2 | 3 => (count.max(1), 1),
        4 => (2, 2),
        5 | 6 => (3, 2),
        other => (other.clamp(1, 3), 1),
    }
}

pub fn card_size(cols: usize, rows: usize) -> (f32, f32) {
    let w = (theme::CONTENT_W - CARD_GAP * cols.saturating_sub(1) as f32) / cols.max(1) as f32;
    let h = if rows <= 1 { 264.0 } else { 200.0 };
    (w, h)
}

pub fn matrix_plot_height(title: &str) -> f32 {
    let lines = wrapped_lines(
        &crate::rich::copy(title),
        SANS_EM,
        theme::H1.size,
        theme::CONTENT_W,
    ) as f32;
    (344.0 - (lines - 1.0) * theme::H1.line_px()).max(260.0)
}

/// Gap between bento cells and grid units.
pub const BENTO_GAP: f32 = 16.0;

/// Pixel rect of a bento cell relative to the 1088 pt content area. Shared by paint and audit.
pub fn bento_cell_rect(
    cols: usize,
    rows: usize,
    title: &str,
    col: usize,
    row: usize,
    col_span: usize,
    row_span: usize,
) -> (f32, f32, f32, f32) {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let col_w = (theme::CONTENT_W - BENTO_GAP * (cols - 1) as f32) / cols as f32;
    let body_h = split_pane_height(title);
    let row_h = (body_h - BENTO_GAP * (rows - 1) as f32) / rows as f32;
    let x = col as f32 * (col_w + BENTO_GAP);
    let y = row as f32 * (row_h + BENTO_GAP);
    let w = col_span as f32 * col_w + col_span.saturating_sub(1) as f32 * BENTO_GAP;
    let h = row_span as f32 * row_h + row_span.saturating_sub(1) as f32 * BENTO_GAP;
    (x, y, w, h)
}

fn audit_pane(pane: &Pane, width: f32, height: f32, fail: &mut impl FnMut(String)) {
    let inner_w = width - 36.0;
    match pane {
        Pane::Code { lines, label, .. } => {
            let count = lines.lines().count() as f32;
            let used = 34.0 + 20.0 + count * theme::MONO_DENSE.line_px();
            if used > height {
                fail(format!(
                    "code pane needs {used:.0} pt of height, {height:.0} available"
                ));
            }
            let avail = inner_w - 28.0;
            for line in lines.lines() {
                if !fits(line, MONO_EM, theme::MONO_DENSE.size, avail) {
                    fail(format!("code pane line `{line}` exceeds {avail:.0} pt"));
                }
            }
            if !label.is_empty() && !fits(label, MONO_EM, theme::MONO_SMALL.size, 140.0) {
                fail("code pane label is too wide".into());
            }
        }
        Pane::Bullets { items } => {
            let used = items.len() as f32 * (theme::ITEM.line_px() + theme::SMALL.line_px() + 16.0);
            if used > height - 36.0 {
                fail(format!(
                    "bullets pane needs {used:.0} pt of height, {:.0} available",
                    height - 36.0
                ));
            }
            for (term, desc) in *items {
                if wrapped_lines(term, SANS_EM, theme::ITEM.size, inner_w) > 1 {
                    fail(format!("bullets pane term `{term}` is too wide"));
                }
                let plain_desc = crate::rich::copy(desc);
                let desc_lines = wrapped_lines(&plain_desc, SANS_EM, theme::SMALL.size, inner_w);
                if desc_lines > 2 {
                    fail(format!(
                        "bullets pane description `{term}` wraps to {desc_lines} lines"
                    ));
                }
            }
        }
        Pane::Bars { items, .. } => {
            let used = items.len() as f32 * 34.0;
            if used > height - 36.0 {
                fail("bars pane needs too many rows for its height".into());
            }
            let label_w = 104.0;
            for (label, _) in *items {
                if !fits(label, SANS_EM, theme::SMALL.size, label_w) {
                    fail(format!("bar pane label `{label}` exceeds {label_w:.0} pt"));
                }
            }
            if inner_w - label_w - 64.0 < 80.0 {
                fail("bars pane is too narrow for its track and values".into());
            }
        }
        Pane::Line { labels, series, .. } => {
            if inner_w < 220.0 {
                fail("line pane needs at least 220 pt of width".into());
            }
            if labels.len() > 6 {
                fail("line pane has more than six labels".into());
            }
            let _ = series;
        }
        Pane::Table { headers, rows } => {
            let col_w = (inner_w / headers.len() as f32).max(1.0);
            let used = 34.0 + 28.0 + rows.len() as f32 * 30.0 + 8.0;
            if used > height {
                fail(format!(
                    "table pane needs {used:.0} pt of height, {height:.0} available"
                ));
            }
            for (k, header) in headers.iter().enumerate() {
                if !fits(header, SANS_EM, theme::SMALL.size, col_w - 16.0) {
                    fail(format!("table pane header {k} is too wide"));
                }
            }
            for row in *rows {
                for cell in *row {
                    if !fits(cell, SANS_EM, theme::SMALL.size, col_w - 16.0) {
                        fail(format!("table pane cell `{cell}` is too wide"));
                    }
                }
            }
        }
        Pane::Mermaid { .. } => {
            if inner_w < 220.0 {
                fail("mermaid pane needs at least 220 pt of width".into());
            }
        }
        Pane::Image { alt, .. } => {
            if alt.trim().is_empty() {
                fail("image pane needs alt text".into());
            }
        }
        Pane::KpiGrid { items } => {
            let used = items.len() as f32 * 118.0 + (items.len().saturating_sub(1) as f32) * 12.0;
            if used > height - 36.0 {
                fail("kpi pane cards need more height than the pane offers".into());
            }
            let single_hero =
                items.len() == 1 && items[0].trend.is_empty() && height - 36.0 >= 150.0;
            let value_size = if single_hero {
                theme::KPI_VALUE.size
            } else {
                theme::H2.size
            };
            for item in items.iter() {
                if !fits(item.value, SANS_EM, value_size, inner_w - 80.0) {
                    fail(format!("kpi pane value `{}` is too wide", item.value));
                }
            }
        }
        Pane::Stat {
            value,
            label,
            trend,
        } => {
            let available = height - 36.0;
            let (value_size, label_style, trend_h) = if available >= 240.0 {
                (theme::DISPLAY.size, theme::BODY, 44.0)
            } else if available >= 150.0 {
                (theme::KPI_VALUE.size, theme::SMALL, 30.0)
            } else {
                (theme::H2.size, theme::SMALL, 16.0)
            };
            if !fits(value, SANS_EM, value_size, inner_w) {
                fail(format!("stat pane value `{value}` is too wide"));
            }
            let label_lines =
                wrapped_lines(label, SANS_EM, label_style.size, inner_w).max(1) as f32;
            let used = value_size * 1.05
                + 6.0
                + label_lines * label_style.line_px()
                + if trend.is_empty() { 0.0 } else { 6.0 + trend_h };
            if used > available {
                fail(format!(
                    "stat pane needs {used:.0} pt of height, {available:.0} available"
                ));
            }
        }
        Pane::Callout {
            title, body, icon, ..
        } => {
            let text_w = inner_w;
            let available = height - 36.0;
            let title_lines =
                wrapped_lines(&crate::rich::copy(title), SANS_EM, theme::ITEM.size, text_w).max(1)
                    as f32;
            let body_lines = wrapped_lines(body, SANS_EM, theme::SMALL.size, text_w).max(1) as f32;
            let header_h =
                (title_lines * theme::ITEM.line_px()).max(if icon.is_empty() { 0.0 } else { 22.0 });
            let used = header_h + 6.0 + body_lines * theme::SMALL.line_px();
            if used > available {
                fail(format!(
                    "callout pane needs {used:.0} pt of height, {available:.0} available"
                ));
            }
        }
    }
}

impl Slide {
    /// Reveal thresholds: how many items (code lines or bullet rows) each step shows.
    /// Empty for slides that reveal all at once.
    pub fn steps(&self) -> &'static [usize] {
        match self {
            Slide::Bullets { steps, .. } | Slide::Code { steps, .. } => steps,
            _ => &[],
        }
    }

    /// The number of extra presses this slide takes beyond its first state.
    pub fn max_step(&self) -> usize {
        self.steps().len()
    }

    /// How many items are visible at `step`: the threshold for that step, else everything.
    pub fn visible(&self, step: usize) -> usize {
        let total = match self {
            Slide::Bullets { items, .. } => items.len(),
            Slide::Code { lines, .. } => lines.lines().count(),
            _ => 0,
        };
        self.steps().get(step).copied().unwrap_or(total).min(total)
    }

    /// Everything a reader would read on this slide, without layout. Used by `deck text` so a
    /// text-only agent can review copy without spending vision tokens.
    pub fn plain_text(&self) -> String {
        match self {
            Slide::Cover {
                title, lead, meta, ..
            } => format!(
                "{}\n{}\n{meta}",
                crate::rich::copy(&title.join(" ")),
                crate::rich::copy(lead)
            ),
            Slide::Statement { lines, note } => format!(
                "{}\n{}",
                lines
                    .iter()
                    .map(|line| crate::rich::copy(line))
                    .collect::<Vec<_>>()
                    .join(" "),
                crate::rich::copy(note)
            ),
            Slide::Bullets { title, items, .. } => {
                let mut out = crate::rich::copy(title);
                for (term, desc) in items.iter() {
                    out.push_str(&format!(
                        "\n- {}: {}",
                        crate::rich::copy(term),
                        crate::rich::copy(desc)
                    ));
                }
                out
            }
            Slide::Code {
                title, lines, note, ..
            } => format!(
                "{}\n{lines}\n{}",
                crate::rich::copy(title),
                crate::rich::copy(note)
            ),
            Slide::Compare {
                title,
                left,
                right,
                note,
                ..
            } => format!(
                "{}\n{}: {}\n{}: {}\n{}",
                crate::rich::copy(title),
                left.title,
                left.rows
                    .iter()
                    .map(|row| crate::rich::copy(row))
                    .collect::<Vec<_>>()
                    .join("; "),
                right.title,
                right
                    .rows
                    .iter()
                    .map(|row| crate::rich::copy(row))
                    .collect::<Vec<_>>()
                    .join("; "),
                crate::rich::copy(note)
            ),
            Slide::Stat {
                value,
                label,
                note,
                trend,
            } => {
                let mut out = format!(
                    "{value}\n{}\n{}",
                    crate::rich::copy(label),
                    crate::rich::copy(note)
                );
                if !trend.is_empty() {
                    let points: Vec<String> = trend.iter().map(|v| format!("{v}")).collect();
                    out.push_str(&format!("\nTrend: {}", points.join(", ")));
                }
                out
            }
            Slide::Table {
                title,
                headers,
                rows,
                note,
                ..
            } => {
                let mut out = format!("{}\n{}", crate::rich::copy(title), headers.join(" | "));
                for row in rows.iter() {
                    out.push_str(&format!("\n{}", row.join(" | ")));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Flow {
                title, steps, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for (name, desc) in steps.iter() {
                    out.push_str(&format!("\n{name}: {desc}"));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Bars {
                title,
                unit,
                items,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                for (label, value) in items.iter() {
                    out.push_str(&format!("\n{label}: {value}{unit}"));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Line {
                title,
                unit,
                labels,
                series,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                for (label, values) in series.iter() {
                    let points: Vec<String> = labels
                        .iter()
                        .zip(values.iter())
                        .map(|(x, y)| format!("{x}={y}{unit}"))
                        .collect();
                    out.push_str(&format!("\n{label}: {}", points.join(", ")));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Image {
                title, alt, note, ..
            } => format!(
                "{}\n{alt}\n{}",
                crate::rich::copy(title),
                crate::rich::copy(note)
            ),
            Slide::Quote {
                lines,
                author,
                role,
                note,
                ..
            } => {
                let mut out = lines
                    .iter()
                    .map(|line| crate::rich::copy(line))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!("\n— {author}"));
                if !role.is_empty() {
                    out.push_str(&format!(", {role}"));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Agenda {
                title,
                items,
                active,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                for (n, (item, detail)) in items.iter().enumerate() {
                    let marker = if *active == n + 1 { ">" } else { "-" };
                    if detail.is_empty() {
                        out.push_str(&format!("\n{marker} {:02} {item}", n + 1));
                    } else {
                        out.push_str(&format!("\n{marker} {:02} {item}: {detail}", n + 1));
                    }
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Timeline {
                title, items, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for item in items.iter() {
                    let status = match item.status {
                        MilestoneStatus::Done => "done",
                        MilestoneStatus::Active => "active",
                        MilestoneStatus::Planned => "planned",
                    };
                    out.push_str(&format!(
                        "\n{} {}: {} [{status}]",
                        item.date, item.title, item.detail
                    ));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::KpiGrid {
                title, items, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for item in items.iter() {
                    let delta = if item.delta.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", item.delta)
                    };
                    out.push_str(&format!("\n{} {}{delta}", item.value, item.label));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Math {
                title, tex, note, ..
            } => format!(
                "{}
{tex}
{}",
                crate::rich::copy(title),
                crate::rich::copy(note)
            ),
            Slide::Media {
                title,
                kind,
                src,
                alt,
                note,
                ..
            } => format!(
                "{}
{}: {src} ({alt})
{}",
                crate::rich::copy(title),
                match kind {
                    MediaKind::Video => "video",
                    MediaKind::Audio => "audio",
                },
                crate::rich::copy(note)
            ),
            Slide::Donut {
                title, items, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for (label, value) in items.iter() {
                    out.push_str(&format!("\n{label}: {value}"));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Stacked {
                title,
                unit,
                labels,
                series,
                note,
                ..
            }
            | Slide::Area {
                title,
                unit,
                labels,
                series,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                for (label, values) in series.iter() {
                    let points: Vec<String> = labels
                        .iter()
                        .zip(values.iter())
                        .map(|(x, y)| format!("{x}={y}{unit}"))
                        .collect();
                    out.push_str(&format!("\n{label}: {}", points.join(", ")));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Heatmap {
                title,
                rows,
                cols,
                values,
                note,
                ..
            } => {
                let mut out = format!("{}\n{}", crate::rich::copy(title), cols.join(" | "));
                for (name, row) in rows.iter().zip(values.iter()) {
                    out.push_str(&format!(
                        "\n{name}: {}",
                        row.iter()
                            .map(|v| v.to_string())
                            .collect::<Vec<_>>()
                            .join(" | ")
                    ));
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Waterfall {
                title, steps, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for (label, value, total) in steps.iter() {
                    out.push_str(&if *total {
                        format!("\n{label}: {value}")
                    } else {
                        format!("\n{label}: {value:+}")
                    });
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Mermaid {
                title,
                source,
                note,
                ..
            } => {
                format!(
                    "{}\n{source}\n{}",
                    crate::rich::copy(title),
                    crate::rich::copy(note)
                )
            }
            Slide::Diagram {
                title,
                nodes,
                edges,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                for node in nodes.iter() {
                    if node.sublabel.is_empty() {
                        out.push_str(&format!("\n[{}]", node.label));
                    } else {
                        out.push_str(&format!("\n[{}: {}]", node.label, node.sublabel));
                    }
                }
                for edge in edges.iter() {
                    let arrow = if edge.bidirectional { "<->" } else { "->" };
                    if edge.label.is_empty() {
                        out.push_str(&format!("\n{} {arrow} {}", edge.from, edge.to));
                    } else {
                        out.push_str(&format!(
                            "\n{} {arrow} {} ({})",
                            edge.from, edge.to, edge.label
                        ));
                    }
                }
                out.push_str(&format!("\n{}", crate::rich::copy(note)));
                out
            }
            Slide::Section {
                number,
                title,
                note,
                ..
            } => format!(
                "{number}\n{}\n{}",
                crate::rich::copy(title),
                crate::rich::copy(note)
            ),
            Slide::Split {
                title,
                left,
                right,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                out.push_str(&format!("\n[left: {}]\n{}", left.kind(), left.plain_text()));
                out.push_str(&format!(
                    "\n[right: {}]\n{}",
                    right.kind(),
                    right.plain_text()
                ));
                if !note.is_empty() {
                    out.push('\n');
                    out.push_str(&crate::rich::copy(note));
                }
                out
            }
            Slide::Bento {
                title, cells, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for (k, cell) in cells.iter().enumerate() {
                    out.push_str(&format!(
                        "\n[cell {}: {}]\n{}",
                        k + 1,
                        cell.pane.kind(),
                        cell.pane.plain_text()
                    ));
                }
                if !note.is_empty() {
                    out.push('\n');
                    out.push_str(&crate::rich::copy(note));
                }
                out
            }
            Slide::Cards {
                title, items, note, ..
            } => {
                let mut out = crate::rich::copy(title);
                for item in items.iter() {
                    out.push_str(&format!(
                        "\n{}: {}",
                        crate::rich::copy(item.title),
                        crate::rich::copy(item.body)
                    ));
                }
                if !note.is_empty() {
                    out.push('\n');
                    out.push_str(&crate::rich::copy(note));
                }
                out
            }
            Slide::Matrix2x2 {
                title,
                quadrants,
                items,
                note,
                ..
            } => {
                let mut out = crate::rich::copy(title);
                out.push_str(&format!("\n{}", quadrants.join(" | ")));
                for item in items.iter() {
                    out.push_str(&format!("\n{} ({:.2}, {:.2})", item.label, item.x, item.y));
                }
                if !note.is_empty() {
                    out.push('\n');
                    out.push_str(&crate::rich::copy(note));
                }
                out
            }
            Slide::End { title, lead, url } => {
                format!(
                    "{}\n{}\n{url}",
                    crate::rich::copy(&title.join(" ")),
                    crate::rich::copy(lead)
                )
            }
        }
    }

    /// Words the audience reads on the slide, excluding speaker notes and markup.
    pub fn words(&self) -> usize {
        self.plain_text().split_whitespace().count()
    }

    /// A 150-words-per-minute pacing estimate, rounded up.
    pub fn reading_seconds(&self) -> usize {
        ((self.words() as f32 / 2.5).ceil() as usize).max(1)
    }

    /// Advisory content findings that are not layout failures. `deck check --strict` turns them
    /// into failures, so a CI gate can choose how opinionated it wants to be.
    pub fn warnings(&self, index: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut warn = |message: String| out.push(format!("slide {:02}: {message}", index + 1));
        let title = self.label();
        let copy = self.plain_text();
        let mut fallback: Vec<char> = copy.chars().filter(|ch| needs_font_fallback(*ch)).collect();
        fallback.sort_unstable();
        fallback.dedup();
        if !fallback.is_empty() {
            let sample: String = fallback.iter().take(8).collect();
            warn(format!(
                "`{sample}` needs system font fallback; glyphs vary by machine"
            ));
        }
        let words = self.words();
        if words > 110 {
            warn(format!(
                "{words} words read in about {}s; split the slide",
                self.reading_seconds()
            ));
        }
        if let Slide::Bullets { items, .. } = self {
            let mut seen = std::collections::HashSet::new();
            for (term, _) in items.iter() {
                if !seen.insert(term.to_lowercase()) {
                    warn(format!("bullet `{term}` is repeated"));
                }
            }
        }
        let characters = title.chars().count();
        if characters > 60 {
            warn(format!(
                "title is {characters} characters; 60 or fewer reads better on a projector"
            ));
        }
        match self {
            Slide::Bullets { items, .. } if items.len() > 6 => warn(format!(
                "{} bullet rows; split the slide after six",
                items.len()
            )),
            Slide::Code { lines, .. } if lines.lines().count() > 20 => warn(format!(
                "{} code lines; split the block after twenty",
                lines.lines().count()
            )),
            Slide::Statement { lines, .. } if lines.len() > 3 => warn(format!(
                "{} statement lines; three is the limit for one thought",
                lines.len()
            )),
            Slide::Compare { left, right, .. } if left.rows.len() > 5 || right.rows.len() > 5 => {
                warn("comparison has more than five rows a side".into());
            }
            Slide::Flow { steps, .. } if steps.len() > 4 => {
                warn("flow has more than four nodes".into());
            }
            _ => {}
        }
        out
    }

    /// The layout name used by the CLI and the manifest.
    pub fn kind(&self) -> &'static str {
        match self {
            Slide::Cover { .. } => "cover",
            Slide::Statement { .. } => "statement",
            Slide::Bullets { .. } => "bullets",
            Slide::Code { .. } => "code",
            Slide::Compare { .. } => "compare",
            Slide::Table { .. } => "table",
            Slide::Bars { .. } => "bars",
            Slide::Line { .. } => "line",
            Slide::Image { .. } => "image",
            Slide::Quote { .. } => "quote",
            Slide::Agenda { .. } => "agenda",
            Slide::Timeline { .. } => "timeline",
            Slide::KpiGrid { .. } => "kpi_grid",
            Slide::Diagram { .. } => "diagram",
            Slide::Math { .. } => "math",
            Slide::Media { .. } => "media",
            Slide::Donut { .. } => "donut",
            Slide::Stacked { .. } => "stacked",
            Slide::Area { .. } => "area",
            Slide::Heatmap { .. } => "heatmap",
            Slide::Waterfall { .. } => "waterfall",
            Slide::Mermaid { .. } => "mermaid",
            Slide::Section { .. } => "section",
            Slide::Stat { .. } => "stat",
            Slide::Flow { .. } => "flow",
            Slide::Split { .. } => "split",
            Slide::Bento { .. } => "bento",
            Slide::Cards { .. } => "cards",
            Slide::Matrix2x2 { .. } => "matrix_2x2",
            Slide::End { .. } => "end",
        }
    }

    /// The slide's full title, joined into one accessible name.
    pub fn label(&self) -> String {
        crate::rich::copy(&self.raw_label())
    }

    fn raw_label(&self) -> String {
        match self {
            Slide::Cover { title, .. } => title.join(" "),
            Slide::Statement { lines, .. } => lines.join(" "),
            Slide::Bullets { title, .. }
            | Slide::Code { title, .. }
            | Slide::Compare { title, .. }
            | Slide::Flow { title, .. } => (*title).to_string(),
            Slide::Table { title, .. }
            | Slide::Bars { title, .. }
            | Slide::Line { title, .. }
            | Slide::Image { title, .. }
            | Slide::Agenda { title, .. }
            | Slide::Timeline { title, .. }
            | Slide::KpiGrid { title, .. }
            | Slide::Diagram { title, .. }
            | Slide::Math { title, .. }
            | Slide::Media { title, .. }
            | Slide::Donut { title, .. }
            | Slide::Stacked { title, .. }
            | Slide::Area { title, .. }
            | Slide::Heatmap { title, .. }
            | Slide::Waterfall { title, .. }
            | Slide::Mermaid { title, .. }
            | Slide::Split { title, .. }
            | Slide::Bento { title, .. }
            | Slide::Cards { title, .. }
            | Slide::Matrix2x2 { title, .. }
            | Slide::Section { title, .. } => (*title).to_string(),
            Slide::Quote { lines, .. } => lines.join(" "),
            Slide::Stat { label, .. } => (*label).to_string(),
            Slide::End { title, .. } => title.join(" "),
        }
    }

    /// Content that cannot fit its frame. Empty means the layout budgets hold.
    pub fn audit(&self, index: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut fail = |what: String| out.push(format!("slide {:02}: {what}", index + 1));
        let total = match self {
            Slide::Bullets { items, .. } => items.len(),
            Slide::Code { lines, .. } => lines.lines().count(),
            _ => 0,
        };
        let mut previous = 0usize;
        for (k, &count) in self.steps().iter().enumerate() {
            // A threshold at or past the last item would be a dead press: the implicit final
            // state already shows everything.
            if count <= previous || count >= total {
                fail(format!(
                    "reveal step {k} shows {count} of {total} items; every threshold must increase and leave at least one item for the next press"
                ));
            }
            previous = count;
        }
        match *self {
            Slide::Cover {
                kicker,
                title,
                lead,
                meta,
            } => {
                for line in title.iter().copied() {
                    if !fits(
                        &crate::rich::plain(line),
                        SANS_EM,
                        theme::DISPLAY.size,
                        theme::COVER_COL_W,
                    ) {
                        fail(format!("display line `{line}` exceeds the title column"));
                    }
                }
                if !fits(kicker, SANS_EM, theme::KICKER.size, theme::COVER_COL_W) {
                    fail("cover kicker exceeds the title column".into());
                }
                let lead_plain = crate::rich::plain(lead);
                let lead_lines =
                    wrapped_lines(&lead_plain, SANS_EM, theme::LEAD.size, theme::COVER_COL_W)
                        as f32;
                let stack = theme::KICKER.line_px()
                    + 26.0
                    + title.len() as f32 * theme::DISPLAY.line_px()
                    + 30.0
                    + lead_lines * theme::LEAD.line_px();
                if stack > theme::COVER_COL_H {
                    fail(format!(
                        "cover stack needs {stack:.0} pt, {:.0} available",
                        theme::COVER_COL_H
                    ));
                }
                if !fits(meta, SANS_EM, theme::SMALL.size, theme::CONTENT_W) {
                    fail(format!("cover byline `{meta}` exceeds the content width"));
                }
            }
            Slide::Statement { lines, .. } => {
                let plain: Vec<String> =
                    lines.iter().map(|line| crate::rich::plain(line)).collect();
                let longest = plain
                    .iter()
                    .map(String::as_str)
                    .max_by_key(|line| line.len());
                if !fits(
                    longest.unwrap_or(""),
                    SANS_EM,
                    theme::STATEMENT.size,
                    1000.0,
                ) {
                    fail(format!(
                        "statement line `{}` exceeds 1000 pt",
                        longest.unwrap_or("")
                    ));
                }
            }
            Slide::Bullets { title, items, .. } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                let desc_avail = theme::CONTENT_W - 48.0 - 28.0;
                for (term, desc) in items.iter() {
                    if !fits(
                        &crate::rich::plain(term),
                        SANS_EM,
                        theme::ITEM.size,
                        desc_avail,
                    ) {
                        fail(format!("item `{term}` does not fit its row"));
                    }
                    if !fits(
                        &crate::rich::plain(desc),
                        SANS_EM,
                        theme::BODY.size,
                        desc_avail,
                    ) {
                        fail(format!("description of `{term}` does not fit its row"));
                    }
                }
                let rows =
                    items.len() as f32 * theme::BULLET_ROW_H + items.len().saturating_sub(1) as f32;
                let used = 14.0 + 16.0 + title_height(title) + 26.0 + rows;
                if used > theme::CONTENT_H {
                    fail(format!(
                        "bullet list needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Code {
                title,
                lines,
                note,
                highlight,
                diff,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                let n = lines.lines().count();
                if let Some(bad) = highlight.iter().find(|line| **line == 0 || **line > n) {
                    fail(format!("highlight line {bad} is outside 1..={n}"));
                }
                let panel = theme::code_panel_height(n);
                let note_lines =
                    wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) as f32;
                let used = theme::CODE_STACK_BASE
                    + title_height(title)
                    + panel
                    + theme::CODE_NOTE_GAP
                    + note_lines * theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "{n} code lines and a {note_lines:.0}-line note need {used:.0} pt, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
                let mono_size = theme::code_style(n).size;
                let unified = diff && crate::diff::parse_unified(lines).is_some();
                let width = if unified {
                    theme::code_text_width() - 46.0
                } else {
                    theme::code_text_width()
                };
                if let Some(line) = lines.lines().find(|l| !fits(l, MONO_EM, mono_size, width)) {
                    fail(format!("code line `{line}` runs past the panel"));
                }
            }
            Slide::Compare {
                title,
                left,
                right,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                let card_text =
                    (theme::CONTENT_W - theme::COMPARE_GAP) / 2.0 - theme::COMPARE_INSET;
                for side in [left, right] {
                    for row in side.rows {
                        if !fits(
                            &crate::rich::plain(row),
                            SANS_EM,
                            theme::BODY.size,
                            card_text,
                        ) {
                            fail(format!("`{row}` does not fit a comparison card"));
                        }
                    }
                }
                let rows = left.rows.len().max(right.rows.len()) as f32;
                let card = theme::CARD_PAD * 2.0
                    + theme::H2.line_px()
                    + 22.0
                    + rows * theme::BODY.line_px()
                    + (rows - 1.0).max(0.0) * theme::COMPARE_ROWS_GAP;
                if card > theme::COMPARE_CARD_H {
                    fail(format!(
                        "{rows:.0} comparison rows need {card:.0} pt of card, {:.0} available",
                        theme::COMPARE_CARD_H
                    ));
                }
                let note_lines =
                    wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) as f32;
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 28.0
                    + theme::COMPARE_CARD_H
                    + 32.0
                    + note_lines * theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "comparison block needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Quote {
                lines,
                author,
                role,
                note,
                ..
            } => {
                if !(1..=4).contains(&lines.len()) {
                    fail("a quote needs 1 to 4 lines".into());
                }
                let short = lines.iter().map(|line| line.chars().count()).sum::<usize>() <= 70;
                let (style, max_w) = if short {
                    (theme::QUOTE_SHORT, 1100.0)
                } else {
                    (theme::QUOTE, 1000.0)
                };
                for line in lines.iter() {
                    if !fits(line, SANS_EM, style.size, max_w) {
                        fail(format!("quote line `{line}` exceeds {max_w:.0} pt"));
                    }
                }
                if author.is_empty() {
                    fail("a quote needs an author".into());
                }
                if !fits(author, SANS_EM, theme::ITEM.size, 700.0) {
                    fail("quote author is too wide".into());
                }
                if !role.is_empty() && !fits(role, SANS_EM, theme::SMALL.size, 700.0) {
                    fail("quote role is too wide".into());
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("quote notes must fit one line".into());
                }
            }
            Slide::Agenda {
                title,
                items,
                active,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(2..=7).contains(&items.len()) {
                    fail("agenda needs 2 to 7 items".into());
                }
                if active > items.len() {
                    fail("agenda active index is past the last item".into());
                }
                for (item, detail) in items.iter() {
                    if !fits(item, SANS_EM, theme::ITEM.size, 760.0) {
                        fail(format!("agenda item `{item}` is too wide"));
                    }
                    if !fits(detail, SANS_EM, theme::SMALL.size, 760.0) {
                        fail(format!("agenda detail `{detail}` is too wide"));
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("agenda notes must fit one line".into());
                }
                let used =
                    14.0 + 16.0 + title_height(title) + 24.0 + items.len() as f32 * 54.0 + 18.0;
                if used > theme::CONTENT_H {
                    fail(format!(
                        "agenda needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Timeline {
                title, items, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(3..=6).contains(&items.len()) {
                    fail("timeline needs 3 to 6 milestones".into());
                }
                let col_w = theme::CONTENT_W / items.len() as f32 - 16.0;
                for item in items.iter() {
                    if !fits(item.date, SANS_EM, theme::NUM.size, col_w) {
                        fail(format!("milestone date `{}` is too wide", item.date));
                    }
                    if wrapped_lines(item.title, SANS_EM, theme::ITEM.size, col_w) > 2 {
                        fail(format!(
                            "milestone title `{}` needs more than two lines",
                            item.title
                        ));
                    }
                    if wrapped_lines(item.detail, SANS_EM, theme::SMALL.size, col_w) > 2 {
                        fail(format!(
                            "milestone detail `{}` needs more than two lines",
                            item.detail
                        ));
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("timeline notes must fit one line".into());
                }
            }
            Slide::KpiGrid {
                title, items, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(2..=4).contains(&items.len()) {
                    fail("kpi_grid needs 2 to 4 cards".into());
                }
                let cols = if items.len() == 4 { 2 } else { items.len() };
                let card_w = (theme::CONTENT_W - (cols as f32 - 1.0) * 16.0) / cols as f32;
                let rows = items.len().div_ceil(cols);
                let card_h = if items.len() == 4 {
                    190.0
                } else if items.iter().any(|item| !item.trend.is_empty()) {
                    190.0
                } else {
                    140.0
                };
                for item in items.iter() {
                    let icon_w = if item.icon.is_empty() { 0.0 } else { 30.0 };
                    if !fits(
                        item.value,
                        SANS_EM,
                        theme::KPI_VALUE.size,
                        card_w - 44.0 - icon_w,
                    ) {
                        fail(format!(
                            "KPI value `{}` is too wide for its card",
                            item.value
                        ));
                    }
                    if wrapped_lines(item.label, SANS_EM, theme::BODY.size, card_w - 44.0) > 2 {
                        fail(format!(
                            "KPI label `{}` needs more than two lines",
                            item.label
                        ));
                    }
                    if !fits(item.delta, SANS_EM, theme::SMALL.size, card_w - 60.0) {
                        fail(format!("KPI delta `{}` is too wide", item.delta));
                    }
                    if !item.trend.is_empty() && !(2..=24).contains(&item.trend.len()) {
                        fail("KPI trend needs 2 to 24 values".into());
                    }
                    if item.trend.iter().any(|v| !v.is_finite() || *v < 0.0) {
                        fail("KPI trend values must be finite and non-negative".into());
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("kpi_grid notes must fit one line".into());
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 24.0
                    + rows as f32 * card_h
                    + (rows as f32 - 1.0).max(0.0) * 16.0
                    + 20.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "kpi_grid needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Diagram {
                title,
                direction,
                nodes,
                edges,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if nodes.is_empty() || nodes.len() > 8 {
                    fail("a diagram needs 1 to 8 nodes".into());
                }
                if edges.len() > 12 {
                    fail("a diagram takes at most 12 edges".into());
                }
                let (ranks, positions) = diagram_layout(nodes, edges);
                let grid_cols = if direction == DiagramDirection::Tb {
                    positions.iter().map(|(_, row)| *row).max().unwrap_or(0) + 1
                } else {
                    ranks
                };
                let grid_rows = if direction == DiagramDirection::Tb {
                    ranks
                } else {
                    positions.iter().map(|(_, row)| *row).max().unwrap_or(0) + 1
                };
                let available_w = theme::CONTENT_W
                    - 24.0
                    - theme::DIAGRAM_GAP_X * (grid_cols as f32 - 1.0).max(0.0);
                let node_w = (available_w / grid_cols as f32).min(theme::DIAGRAM_NODE_MAX_W);
                let available_h = theme::DIAGRAM_H
                    - 20.0
                    - theme::DIAGRAM_GAP_Y * (grid_rows as f32 - 1.0).max(0.0);
                let node_h = (available_h / grid_rows as f32)
                    .clamp(theme::DIAGRAM_NODE_MIN_H, theme::DIAGRAM_NODE_MAX_H);
                if node_w < 96.0 {
                    fail("diagram has too many columns for legible node labels".into());
                }
                for node in nodes.iter() {
                    if !fits(node.label, SANS_EM, theme::ITEM.size, node_w - 20.0) {
                        fail(format!("diagram node `{}` label is too wide", node.id));
                    }
                    if !node.sublabel.is_empty()
                        && !fits(node.sublabel, SANS_EM, theme::SMALL.size, node_w - 20.0)
                    {
                        fail(format!("diagram node `{}` sublabel is too wide", node.id));
                    }
                }
                for (k, edge) in edges.iter().enumerate() {
                    if !edge.label.is_empty()
                        && !fits(edge.label, SANS_EM, theme::MONO_SMALL.size, 76.0)
                    {
                        fail(format!("diagram edge {k} label is too wide"));
                    }
                }
                let _ = node_h;
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("diagram notes must fit one line".into());
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 16.0
                    + theme::DIAGRAM_H
                    + 16.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "diagram needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Math {
                title, tex, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if let Err(e) = crate::math::parse(tex) {
                    fail(e);
                }
                if let Ok((w, h)) = crate::math::estimate_size(tex, true) {
                    let avail_w = theme::CONTENT_W - 48.0;
                    let avail_h = theme::MATH_H - 48.0;
                    if w > avail_w || h > avail_h {
                        fail(format!(
                            "math expression needs {w:.0}x{h:.0} pt, fits {avail_w:.0}x{avail_h:.0}"
                        ));
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("math notes must fit one line".into());
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 16.0
                    + theme::MATH_H
                    + 16.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "math slide needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Media {
                title, alt, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if alt.trim().is_empty() {
                    fail("media slides need a non-empty `alt`".into());
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("media notes must fit one line".into());
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 12.0
                    + theme::IMAGE_PANEL_H
                    + 12.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "media slide needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Donut {
                title, items, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(2..=6).contains(&items.len()) {
                    fail("donut needs 2 to 6 slices".into());
                }
                if items.iter().any(|(_, v)| !v.is_finite() || *v < 0.0) {
                    fail("donut values must be finite and non-negative".into());
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("donut notes must fit one line".into());
                }
            }
            Slide::Stacked {
                title,
                labels,
                series,
                note,
                ..
            }
            | Slide::Area {
                title,
                labels,
                series,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(1..=8).contains(&labels.len()) {
                    fail("chart needs 1 to 8 labels".into());
                }
                if !(1..=4).contains(&series.len()) {
                    fail("chart needs 1 to 4 series".into());
                }
                for (label, values) in series.iter() {
                    if values.len() != labels.len() {
                        fail(format!(
                            "series `{label}` has {} values for {} labels",
                            values.len(),
                            labels.len()
                        ));
                    }
                    if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
                        fail(format!(
                            "series `{label}` has a non-finite or negative value"
                        ));
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("chart notes must fit one line".into());
                }
            }
            Slide::Heatmap {
                title,
                rows,
                cols,
                values,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(1..=8).contains(&rows.len()) || !(1..=8).contains(&cols.len()) {
                    fail("heatmap must be at most 8x8".into());
                }
                if values.len() != rows.len() || values.iter().any(|r| r.len() != cols.len()) {
                    fail("heatmap values must match rows x cols".into());
                }
                if values
                    .iter()
                    .flat_map(|row| row.iter())
                    .any(|v| !v.is_finite() || *v < 0.0)
                {
                    fail("heatmap values must be finite and non-negative".into());
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("heatmap notes must fit one line".into());
                }
            }
            Slide::Waterfall {
                title, steps, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if !(2..=8).contains(&steps.len()) {
                    fail("waterfall needs 2 to 8 steps".into());
                }
                for (label, value, _) in steps.iter() {
                    if !fits(label, SANS_EM, theme::SMALL.size, 96.0) {
                        fail(format!("waterfall label `{label}` is too wide"));
                    }
                    if !value.is_finite() {
                        fail(format!("waterfall step `{label}` is not finite"));
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("waterfall notes must fit one line".into());
                }
            }
            Slide::Mermaid {
                title,
                source,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if source.trim().is_empty() {
                    fail("mermaid slides need a non-empty `source`".into());
                } else if let Err(e) = validate_mermaid_source(source) {
                    fail(format!("mermaid source: {e}"));
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("mermaid notes must fit one line".into());
                }
            }
            Slide::Section {
                number,
                title,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::STATEMENT.size,
                    900.0,
                ) {
                    fail(format!("section title `{title}` exceeds 900 pt"));
                }
                if !fits(number, SANS_EM, theme::SECTION_NUM.size, 900.0) {
                    fail("section number is too wide".into());
                }
                if wrapped_lines(note, SANS_EM, theme::LEAD.size, 820.0) > 2 {
                    fail("section note needs more than two lines".into());
                }
            }
            Slide::Line {
                title,
                labels,
                series,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                if labels.len() > 10 {
                    fail("line charts take at most 10 labels".into());
                }
                for label in labels.iter() {
                    if !fits(label, SANS_EM, theme::SMALL.size, 110.0) {
                        fail(format!("x label `{label}` is too wide"));
                    }
                }
                if series.is_empty() || series.len() > 4 {
                    fail("line charts take 1 to 4 series".into());
                }
                for (label, values) in series.iter() {
                    if !fits(label, SANS_EM, theme::SMALL.size, 160.0) {
                        fail(format!("series label `{label}` is too wide"));
                    }
                    if values.len() != labels.len() {
                        fail(format!(
                            "series `{label}` has {} values for {} labels",
                            values.len(),
                            labels.len()
                        ));
                    }
                    for value in values.iter() {
                        if !value.is_finite() || *value < 0.0 {
                            fail(format!(
                                "series `{label}` has a non-finite or negative value"
                            ));
                        }
                    }
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 12.0
                    + theme::LINE_PANEL_H
                    + 12.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "line chart needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("line chart notes must fit one line".into());
                }
            }
            Slide::Image {
                title,
                alt,
                side,
                note,
                ..
            } => {
                if alt.is_empty() {
                    fail("image slides need a non-empty `alt`".into());
                }
                if wrapped_lines(alt, SANS_EM, theme::SMALL.size, 820.0) > 2 {
                    fail("image alt text needs more than two lines".into());
                }
                if side {
                    if !fits(
                        &crate::rich::plain(title),
                        SANS_EM,
                        theme::H1.size,
                        theme::IMAGE_SIDE_TEXT_W,
                    ) {
                        fail(format!("title `{title}` exceeds the side text column"));
                    }
                    if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::IMAGE_SIDE_TEXT_W) > 3
                    {
                        fail("side image note needs more than three lines".into());
                    }
                    let lines = wrapped_lines(
                        &crate::rich::plain(title),
                        SANS_EM,
                        theme::H1.size,
                        theme::IMAGE_SIDE_TEXT_W,
                    ) as f32;
                    let used = 14.0 + 16.0 + lines * theme::H1.line_px();
                    if used > theme::CONTENT_H {
                        fail("side image copy is taller than the content area".into());
                    }
                } else {
                    if !fits(
                        &crate::rich::plain(title),
                        SANS_EM,
                        theme::H1.size,
                        theme::CONTENT_W,
                    ) {
                        fail(format!("title `{title}` exceeds the content width"));
                    }
                    if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                        fail("image notes must fit one line".into());
                    }
                    let used = 14.0
                        + 16.0
                        + title_height(title)
                        + 12.0
                        + theme::IMAGE_PANEL_H
                        + 12.0
                        + theme::SMALL.line_px();
                    if used > theme::CONTENT_H {
                        fail(format!(
                            "image slide needs {used:.0} pt of height, {:.0} available",
                            theme::CONTENT_H
                        ));
                    }
                }
            }
            Slide::Bars {
                title, items, note, ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                for (label, value) in items.iter() {
                    if !fits(label, SANS_EM, theme::BODY.size, theme::BAR_LABEL_W - 16.0) {
                        fail(format!("bar label `{label}` is too wide"));
                    }
                    if !value.is_finite() || *value < 0.0 {
                        fail(format!("bar `{label}` has a non-finite or negative value"));
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("bar chart notes must fit one line".into());
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 28.0
                    + items.len() as f32 * theme::BAR_ROW_H
                    + 20.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "bar chart needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Table {
                title,
                headers,
                rows,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                let widths = table_column_widths(title, headers, rows);
                for (column, header) in headers.iter().enumerate() {
                    let avail = widths[column] - 32.0;
                    if !fits(header, SANS_EM, theme::TABLE_HEAD.size, avail) {
                        fail(format!("table header `{header}` does not fit its column"));
                    }
                }
                for row in rows.iter() {
                    for (column, cell) in row.iter().enumerate() {
                        let avail = widths[column] - 32.0;
                        if !fits(cell, SANS_EM, theme::BODY.size, avail) {
                            fail(format!("table cell `{cell}` does not fit its column"));
                        }
                    }
                }
                if wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1 {
                    fail("table notes must fit one line".into());
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 24.0
                    + 44.0
                    + rows.len() as f32 * 45.0
                    + 20.0
                    + theme::SMALL.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "table block needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Stat {
                value,
                label,
                note,
                trend,
            } => {
                if !fits(value, SANS_EM, theme::STAT.size, 900.0) {
                    fail(format!("stat `{value}` is wider than the frame"));
                }
                if let Some(bad) = trend.iter().find(|v| !v.is_finite() || **v < 0.0) {
                    fail(format!(
                        "stat trend has a non-finite or negative value: {bad}"
                    ));
                }
                if !fits(label, SANS_EM, theme::H2.size, 900.0) {
                    fail(format!("stat label `{label}` is wider than the frame"));
                }
                let label_lines = wrapped_lines(label, SANS_EM, theme::H2.size, 760.0) as f32;
                let note_lines = wrapped_lines(note, SANS_EM, theme::BODY.size, 720.0) as f32;
                let used = theme::STAT_VALUE_H
                    + 10.0
                    + 3.0
                    + 26.0
                    + if trend.is_empty() {
                        0.0
                    } else {
                        theme::SPARK_H + 14.0
                    }
                    + label_lines * theme::H2.line_px()
                    + 14.0
                    + note_lines * theme::BODY.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "stat block needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Flow { title, steps, .. } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                for (name, desc) in steps {
                    if !fits(desc, SANS_EM, theme::SMALL.size, 168.0) {
                        fail(format!("flow step `{name}` description is too wide"));
                    }
                }
                // n cards and n-1 arrows share 2n-2 gaps across the content width.
                let cards = steps.len() as f32;
                let gaps = (2.0 * cards - 2.0).max(0.0);
                let width = cards * theme::FLOW_CARD_W
                    + gaps * theme::FLOW_GAP
                    + (cards - 1.0).max(0.0) * theme::FLOW_ARROW_W;
                if width > theme::CONTENT_W {
                    fail(format!(
                        "{cards:.0} flow steps need {width:.0} pt of width, {:.0} available",
                        theme::CONTENT_W
                    ));
                }
                let used = 14.0
                    + 16.0
                    + title_height(title)
                    + 40.0
                    + theme::FLOW_CARD_H
                    + 32.0
                    + theme::BODY.line_px();
                if used > theme::CONTENT_H {
                    fail(format!(
                        "flow row needs {used:.0} pt of height, {:.0} available",
                        theme::CONTENT_H
                    ));
                }
            }
            Slide::Split {
                title,
                left_pct,
                left,
                right,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                let pane_h = split_pane_height(title);
                let usable = theme::CONTENT_W - 20.0;
                let left_w = usable * left_pct as f32 / 100.0;
                let right_w = usable - left_w;
                audit_pane(&left, left_w, pane_h, &mut fail);
                audit_pane(&right, right_w, pane_h, &mut fail);
                if !note.is_empty()
                    && wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1
                {
                    fail("split note needs more than one line".into());
                }
            }
            Slide::Bento {
                title,
                cols,
                rows,
                cells,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                for (k, cell) in cells.iter().enumerate() {
                    let (_, _, w, h) = bento_cell_rect(
                        cols,
                        rows,
                        title,
                        cell.col,
                        cell.row,
                        cell.col_span,
                        cell.row_span,
                    );
                    audit_pane(&cell.pane, w, h, &mut |message| {
                        fail(format!("cell {}: {message}", k + 1))
                    });
                }
                if !note.is_empty()
                    && wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1
                {
                    fail("bento note needs more than one line".into());
                }
            }
            Slide::Cards {
                kicker,
                title,
                items,
                note,
                ..
            } => {
                if !fits(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) {
                    fail(format!("title `{title}` exceeds the content width"));
                }
                let (cols, rows) = cards_grid(items.len());
                let (card_w, card_h) = card_size(cols, rows);
                let inner_w = card_w - 44.0;
                let inner_h = card_h - 44.0;
                let body_font = if rows == 1 { theme::BODY } else { theme::SMALL };
                for (k, item) in items.iter().enumerate() {
                    let title_plain = crate::rich::plain(item.title);
                    let body_plain = crate::rich::plain(item.body);
                    let title_lines = wrapped_lines(&title_plain, SANS_EM, theme::H2.size, inner_w);
                    let max_title = if rows == 1 { 2 } else { 1 };
                    if title_lines > max_title {
                        fail(format!(
                            "card {} title `{}` wraps to {title_lines} lines; {max_title} allowed",
                            k + 1,
                            item.title
                        ));
                    }
                    let body_lines =
                        wrapped_lines(&body_plain, SANS_EM, body_font.size, inner_w).max(1);
                    if body_lines > 3 {
                        fail(format!(
                            "card {} body needs {body_lines} lines; 3 allowed",
                            k + 1
                        ));
                    }
                    let top_h = if item.icon.is_empty() && item.badge.is_empty() {
                        0.0
                    } else if rows == 1 {
                        28.0
                    } else {
                        24.0
                    };
                    let used = top_h
                        + if top_h > 0.0 { 12.0 } else { 0.0 }
                        + title_lines as f32 * theme::H2.line_px()
                        + if item.body.is_empty() { 0.0 } else { 10.0 }
                        + body_lines as f32 * body_font.line_px();
                    if used > inner_h {
                        fail(format!(
                            "card {} content needs {used:.0} pt of height, {inner_h:.0} available",
                            k + 1
                        ));
                    }
                    if item.badge.chars().count() > 18 {
                        fail(format!("card {} badge is longer than 18 characters", k + 1));
                    }
                }
                let header =
                    (if kicker.is_empty() { 0.0 } else { 30.0 }) + theme::H1.line_px() + 24.0;
                let note_h = if note.is_empty() {
                    0.0
                } else {
                    12.0 + theme::SMALL.line_px()
                };
                let grid_h = rows as f32 * card_h + (rows.saturating_sub(1)) as f32 * CARD_GAP;
                if header + grid_h + note_h > theme::CONTENT_H + 0.5 {
                    fail(format!(
                        "cards block needs {:.0} pt of height, {:.0} available",
                        header + grid_h + note_h,
                        theme::CONTENT_H
                    ));
                }
                if !note.is_empty()
                    && wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1
                {
                    fail("cards note needs more than one line".into());
                }
            }
            Slide::Matrix2x2 {
                title,
                x_axis,
                y_axis,
                quadrants,
                items,
                note,
                ..
            } => {
                if wrapped_lines(
                    &crate::rich::plain(title),
                    SANS_EM,
                    theme::H1.size,
                    theme::CONTENT_W,
                ) > 2
                {
                    fail(format!("title `{title}` wraps past two lines"));
                }
                for item in items.iter() {
                    if !fits(item.label, SANS_EM, theme::SMALL.size, 190.0) {
                        fail(format!("matrix label `{}` is too wide", item.label));
                    }
                }
                for label in x_axis.iter().chain(y_axis.iter()).chain(quadrants.iter()) {
                    if !fits(label, SANS_EM, theme::SMALL.size, 360.0) {
                        fail(format!("matrix axis label `{label}` is too wide"));
                    }
                }
                if !note.is_empty()
                    && wrapped_lines(note, SANS_EM, theme::SMALL.size, theme::CONTENT_W) > 1
                {
                    fail("matrix note needs more than one line".into());
                }
            }
            Slide::End { title, lead, .. } => {
                if !fits(longest(title), SANS_EM, theme::STATEMENT.size, 900.0) {
                    fail(format!("closing line `{}` exceeds 900 pt", longest(title)));
                }
                if wrapped_lines(lead, SANS_EM, theme::LEAD.size, 800.0) > 3 {
                    fail("closing lead needs more than the three lines its column allows".into());
                }
            }
        }
        out
    }
}

/// Every slide must fit its frame, and the deck must be non-empty.
/// A deck: a title and its slides.
#[derive(Debug)]
pub struct Deck {
    pub title: &'static str,
    pub theme: crate::theme::ThemeKind,
    /// "paper" for a preset, or "brand:<name>" for an external kit.
    pub theme_label: &'static str,
    pub theme_blake3: Option<&'static str>,
    pub brand: Option<&'static crate::theme_file::BrandKit>,
    /// A stable id per slide, in the same order as `slides`.
    pub ids: &'static [&'static str],
    /// Speaker notes per slide. Never rendered; carried in the manifest for a presenter surface.
    pub notes: &'static [&'static str],
    /// Provenance lines and the 1-based slides they support (empty means every slide).
    pub sources: &'static [(&'static str, &'static [usize])],
    /// Per-slide footnotes, referenced from copy as `[^1]`, `[^2]`, ...
    pub footnotes: &'static [&'static [&'static str]],
    /// Directory of the deck file; image assets resolve against it. None for stdin and built-ins.
    pub dir: Option<&'static Path>,
    pub slides: &'static [Slide],
    /// Deck-wide style cascade defaults.
    pub style: SlideStyle,
    /// Per-slide style overrides, in the same order as `slides`.
    pub styles: &'static [SlideStyle],
    /// Data assertions and freshness findings collected while resolving bound files.
    pub data_findings: &'static [DataFinding],
    /// Invalid inline icon/math markup findings, reported as content violations with pointers.
    pub markup_findings: &'static [DataFinding],
    /// Origin file/pointer for slides spliced via `include`; inline slides are all `None`.
    pub origins: &'static [SlideOrigin],
}

impl Deck {
    pub fn id(&self, index: usize) -> &'static str {
        self.ids.get(index).copied().unwrap_or("")
    }

    pub fn note(&self, index: usize) -> &'static str {
        self.notes.get(index).copied().unwrap_or("")
    }

    pub fn origin(&self, index: usize) -> SlideOrigin {
        self.origins.get(index).copied().unwrap_or_default()
    }

    /// The effective style for one slide: deck defaults merged with its own override.
    pub fn style(&self, index: usize) -> SlideStyle {
        let own = self.styles.get(index).copied().unwrap_or_default();
        self.style.merge(own)
    }

    fn validate_style_accents(&self) -> Result<(), String> {
        let base = match self.brand {
            Some(kit) => kit.palette,
            None => theme::palette(self.theme),
        };
        if let Some(accent) = self.style.accent {
            let palette = match self.style.theme {
                Some(kind) => theme::palette(kind),
                None => base,
            };
            crate::model::style::validate_accent(accent, &palette)
                .map_err(|e| format!("style.accent: {e}"))?;
        }
        for index in 0..self.slides.len() {
            let own = self.styles.get(index).copied().unwrap_or_default();
            if let Some(accent) = own.accent {
                let merged = self.style(index);
                let palette = match merged.theme {
                    Some(kind) => theme::palette(kind),
                    None => base,
                };
                crate::model::style::validate_accent(accent, &palette)
                    .map_err(|e| format!("slides[{index}].style.accent: {e}"))?;
            }
        }
        Ok(())
    }

    /// Per-slide footnotes, or an empty slice.
    pub fn footnotes(&self, index: usize) -> &'static [&'static str] {
        self.footnotes.get(index).copied().unwrap_or(&[])
    }

    /// The provenance line for a slide: labels joined in one footer-sized string.
    pub fn citations(&self, index: usize) -> String {
        let slide = index + 1;
        self.sources
            .iter()
            .filter(|(_, slides)| slides.is_empty() || slides.contains(&slide))
            .map(|(label, _)| *label)
            .collect::<Vec<_>>()
            .join("  ·  ")
    }
}

static BUILTIN_IDS: &[&str] = &[
    "cover",
    "statement",
    "stack",
    "hello",
    "zero",
    "trade",
    "frame",
    "instance",
    "box",
    "export",
    "headless",
    "scale",
    "cost",
    "end",
];

static BUILTIN: Deck = Deck {
    title: "Rune Deck",
    theme: crate::theme::ThemeKind::Dark,
    theme_label: "dark",
    theme_blake3: None,
    brand: None,
    ids: BUILTIN_IDS,
    notes: &[],
    sources: &[],
    footnotes: &[],
    dir: None,
    slides: DECK,
    style: SlideStyle {
        theme: None,
        accent: None,
        chrome: None,
        background: None,
        transition: None,
        reveal_style: None,
        dir: None,
    },
    styles: &[],
    data_findings: &[],
    markup_findings: &[],
    origins: &[],
};

/// The fourteen-slide deck compiled into the binary.
pub fn builtin() -> &'static Deck {
    &BUILTIN
}

/// The overview fits eighteen cards (six rows of three); larger decks are rejected rather than
/// silently drawing a card off the artboard.
pub const MAX_SLIDES: usize = 18;

static LOADED: OnceLock<Result<&'static Deck, String>> = OnceLock::new();

/// The deck the process runs on: `DECK_FILE`, else `./deck.json`, else the built-in deck.
/// The result is cached so a scene and the checker agree on one deck.
pub fn startup() -> Result<&'static Deck, String> {
    LOADED
        .get_or_init(|| {
            let path = std::env::var_os("DECK_FILE")
                .map(PathBuf::from)
                .or_else(|| {
                    Path::new("deck.json")
                        .exists()
                        .then(|| PathBuf::from("deck.json"))
                });
            match path {
                Some(path) => {
                    let include =
                        parse_tag_list(std::env::var("DECK_INCLUDE_TAGS").ok().as_deref());
                    let exclude =
                        parse_tag_list(std::env::var("DECK_EXCLUDE_TAGS").ok().as_deref());
                    let theme = std::env::var("DECK_THEME").ok();
                    Deck::load_with_options(&path, theme.as_deref(), &include, &exclude)
                        .map(|deck| &*Box::leak(Box::new(deck)))
                }
                None => Ok(builtin()),
            }
        })
        .clone()
}

impl Deck {
    /// Parse a JSON deck. Errors carry serde's line and column, so an author or agent can fix
    /// the file without reading a stack trace.
    pub fn parse(text: &str) -> Result<Deck, String> {
        let (expanded, origins) = expand_includes(text, None)?;
        let base = expanded.as_deref().unwrap_or(text);
        let with_vars = apply_vars(base, None)?;
        let source = with_vars.as_deref().unwrap_or(base);
        let deck = Self::parse_impl(source, None, Vec::new(), origins)?;
        deck.validate_style_accents()?;
        Ok(deck)
    }

    fn parse_impl(
        text: &str,
        brand_kind: Option<crate::theme::ThemeKind>,
        data_findings: Vec<DataFinding>,
        mut origins: Vec<SlideOrigin>,
    ) -> Result<Deck, String> {
        let file: DeckFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(index) = file.slides.iter().position(|slide| slide.has_data()) {
            return Err(format!(
                "slides[{index}]: data binding needs a deck file path so its source can be resolved"
            ));
        }
        if file.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "this deck uses schema version {}; this tool understands {SCHEMA_VERSION}. Run `deck migrate` or update the tool",
                file.schema_version
            ));
        }
        if file.slides.is_empty() {
            return Err("the deck has no slides".into());
        }
        if let Some(cap) = file.max_slides {
            if !(1..=MAX_SLIDES).contains(&cap) {
                return Err(format!(
                    "max_slides must be between 1 and {MAX_SLIDES}, got {cap}"
                ));
            }
            if file.slides.len() > cap {
                return Err(format!(
                    "max_slides is {cap}; the deck has {} slides",
                    file.slides.len()
                ));
            }
        }
        if file.slides.len() > MAX_SLIDES {
            return Err(format!(
                "this version renders at most {MAX_SLIDES} slides; the deck has {}",
                file.slides.len()
            ));
        }
        let slide_count = file.slides.len();
        origins.resize(slide_count, SlideOrigin::default());
        origins.truncate(slide_count);
        for (k, source) in file.sources.iter().enumerate() {
            if source.label.is_empty() {
                return Err(format!("sources[{k}].label: must not be empty"));
            }
            if let Some(bad) = source
                .slides
                .iter()
                .find(|slide| **slide == 0 || **slide > slide_count)
            {
                return Err(format!(
                    "sources[{k}].slides: {bad} is outside 1..={slide_count}"
                ));
            }
            if !fits(&source.label, SANS_EM, theme::SMALL.size, 820.0) {
                return Err(format!(
                    "sources[{k}].label: longer than the 820 pt citation line"
                ));
            }
        }
        for index in 0..slide_count {
            let line = file
                .sources
                .iter()
                .filter(|source| source.slides.is_empty() || source.slides.contains(&(index + 1)))
                .map(|source| source.label.as_str())
                .collect::<Vec<_>>()
                .join("  ·  ");
            if !fits(&line, SANS_EM, theme::SMALL.size, 820.0) {
                return Err(format!(
                    "slides[{}]: its citations need more than the 820 pt footer line",
                    index + 1
                ));
            }
        }
        let mut ids: Vec<&'static str> = Vec::with_capacity(file.slides.len());
        let mut seen = std::collections::HashSet::new();
        for (i, slide) in file.slides.iter().enumerate() {
            slide.validate(i)?;
            let id = slide
                .id()
                .map(str::to_string)
                .unwrap_or_else(|| format!("s{:02}", i + 1));
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                return Err(format!(
                    "slides[{i}].id: `{id}` must be lowercase letters, digits and dashes"
                ));
            }
            if !seen.insert(id.clone()) {
                return Err(format!("slides[{i}].id: `{id}` is used twice"));
            }
            ids.push(leak(id));
        }
        validate_footnotes(&file.slides)?;
        let markup_findings = crate::model::validate::inline_markup_findings(&file.slides);
        let notes: Vec<&'static str> = file
            .slides
            .iter()
            .map(|slide| leak(slide.note().unwrap_or("").to_string()))
            .collect();
        let notes: &'static [&'static str] = Box::leak(notes.into_boxed_slice());
        let footnotes: Vec<&'static [&'static str]> = file
            .slides
            .iter()
            .map(|slide| leak_strings(slide.footnotes().to_vec()))
            .collect();
        let footnotes: &'static [&'static [&'static str]] = Box::leak(footnotes.into_boxed_slice());
        let ids: &'static [&'static str] = Box::leak(ids.into_boxed_slice());
        let deck_style = match &file.style {
            Some(style) => style.to_style().map_err(|e| format!("style: {e}"))?,
            None => SlideStyle::default(),
        };
        let mut slide_styles: Vec<SlideStyle> = Vec::with_capacity(file.slides.len());
        for (index, slide) in file.slides.iter().enumerate() {
            let style = match slide.style() {
                Some(style) => style
                    .to_style()
                    .map_err(|e| format!("slides[{index}].style: {e}"))?,
                None => SlideStyle::default(),
            };
            slide_styles.push(style);
        }
        let slide_styles: &'static [SlideStyle] = Box::leak(slide_styles.into_boxed_slice());
        let slides: Vec<Slide> = file.slides.into_iter().map(SlideFile::into_slide).collect();
        let slides: &'static [Slide] = Box::leak(slides.into_boxed_slice());
        let sources: Vec<(&'static str, &'static [usize])> = file
            .sources
            .into_iter()
            .map(|source| {
                let slides: &'static [usize] = Box::leak(source.slides.into_boxed_slice());
                (leak(source.label), slides)
            })
            .collect();
        let sources: &'static [(&'static str, &'static [usize])] =
            Box::leak(sources.into_boxed_slice());
        let title = leak(file.title.unwrap_or_else(|| "Deck".into()));
        let theme = match file.theme {
            None => crate::theme::ThemeKind::default(),
            Some(ThemeChoice::Preset(kind)) => kind,
            Some(ThemeChoice::File(path)) => match brand_kind {
                Some(kind) => kind,
                None => {
                    return Err(format!(
                        "theme `{path}` is a brand kit file; load the deck from a file path so it can be resolved"
                    ));
                }
            },
        };
        let theme_label: &'static str = match theme {
            crate::theme::ThemeKind::Dark => "dark",
            crate::theme::ThemeKind::Paper => "paper",
            crate::theme::ThemeKind::Light => "light",
            crate::theme::ThemeKind::HighContrast => "high-contrast",
        };
        Ok(Deck {
            title,
            theme,
            theme_label,
            theme_blake3: None,
            brand: None,
            ids,
            notes,
            sources,
            footnotes,
            dir: None,
            slides,
            style: deck_style,
            styles: slide_styles,
            data_findings: Box::leak(data_findings.into_boxed_slice()),
            markup_findings: Box::leak(markup_findings.into_boxed_slice()),
            origins: Box::leak(origins.into_boxed_slice()),
        })
    }

    /// Rewrite a deck with the field order and indentation this binary writes. Stable, readable,
    /// and independent of how an agent or tool ordered the keys.
    pub fn canonical(text: &str) -> Result<String, String> {
        if let Some(canonical) = crate::model::expand::canonical_with_includes(text)? {
            return Ok(canonical);
        }
        let file: DeckFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(serde_json::to_string_pretty(&file).expect("canonical deck")
            + "
")
    }

    pub fn load(path: &Path) -> Result<Deck, String> {
        Self::load_with_theme(path, None)
    }

    /// Load a deck from `path`, optionally overriding its theme with a preset name or a brand
    /// kit JSON path relative to the deck directory.
    pub fn load_with_theme(path: &Path, theme_override: Option<&str>) -> Result<Deck, String> {
        Self::load_with_options(path, theme_override, &[], &[])
    }

    /// Load a deck with optional tag filtering and variant overlays.
    pub fn load_with_options(
        path: &Path,
        theme_override: Option<&str>,
        include_tags: &[String],
        exclude_tags: &[String],
    ) -> Result<Deck, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Self::from_text_in_with_options(&text, dir, theme_override, include_tags, exclude_tags)
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Parse deck text whose relative assets and data sources resolve against `dir`.
    pub fn from_text_in(text: &str, dir: &Path) -> Result<Deck, String> {
        Self::from_text_in_with_theme(text, dir, None)
    }

    /// As [`Self::from_text_in`], with an optional preset-name or brand-kit-path theme override.
    pub fn from_text_in_with_theme(
        text: &str,
        dir: &Path,
        theme_override: Option<&str>,
    ) -> Result<Deck, String> {
        Self::from_text_in_with_options(text, dir, theme_override, &[], &[])
    }

    /// Full loader: tag filtering, variant overlays, theme override and data resolution.
    pub fn from_text_in_with_options(
        text: &str,
        dir: &Path,
        theme_override: Option<&str>,
        include_tags: &[String],
        exclude_tags: &[String],
    ) -> Result<Deck, String> {
        let (expanded, mut origins) = expand_includes(text, Some(dir))?;
        let expanded_text = expanded.as_deref().unwrap_or(text);
        let (filtered, kept) = crate::model::data_bind::filter_source_text_keep(
            expanded_text,
            include_tags,
            exclude_tags,
        )?;
        if let Some(kept) = kept {
            origins = kept
                .into_iter()
                .map(|index| origins.get(index).copied().unwrap_or_default())
                .collect();
        }
        let selected = filtered.as_deref().unwrap_or(expanded_text);
        let with_vars = apply_vars(selected, theme_override)?;
        let selected = with_vars.as_deref().unwrap_or(selected);
        let resolved = resolve_data(selected, dir)?;
        let (source_text, data_findings) = match resolved {
            Some((text, findings)) => (Some(text), findings),
            None => (None, Vec::new()),
        };
        let source_text = source_text.as_deref().unwrap_or(selected);
        let raw: Value = serde_json::from_str(source_text).map_err(|e| e.to_string())?;
        let raw_theme = raw.get("theme").and_then(Value::as_str).map(str::to_string);
        let theme_spec = theme_override.map(str::to_string).or(raw_theme);
        enum ThemeLoad {
            Preset(crate::theme::ThemeKind),
            Brand(Box<crate::theme_file::BrandKit>, &'static str),
        }
        let preset = |name: &str| match name {
            "dark" => Some(crate::theme::ThemeKind::Dark),
            "paper" => Some(crate::theme::ThemeKind::Paper),
            "light" => Some(crate::theme::ThemeKind::Light),
            "high-contrast" => Some(crate::theme::ThemeKind::HighContrast),
            _ => None,
        };
        let loaded = match theme_spec.as_deref() {
            None => None,
            Some(name) => match preset(name) {
                Some(kind) => Some(ThemeLoad::Preset(kind)),
                None => {
                    let kit = crate::theme_file::load_brand(dir, name)?;
                    let bytes =
                        std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
                    let mut hasher = blake3::Hasher::new();
                    hasher.update(&bytes);
                    for face in kit.fonts.iter() {
                        hasher.update(face.bytes);
                    }
                    let hash: &'static str =
                        Box::leak(hasher.finalize().to_hex().to_string().into_boxed_str());
                    Some(ThemeLoad::Brand(Box::new(kit), hash))
                }
            },
        };
        let brand_kind = match &loaded {
            Some(ThemeLoad::Preset(kind)) => Some(*kind),
            Some(ThemeLoad::Brand(kit, _)) => Some(kit.kind),
            None => None,
        };
        let mut deck = Deck::parse_impl(source_text, brand_kind, data_findings, origins)?;
        match loaded {
            Some(ThemeLoad::Preset(kind)) => {
                deck.theme = kind;
                deck.theme_label = match kind {
                    crate::theme::ThemeKind::Dark => "dark",
                    crate::theme::ThemeKind::Paper => "paper",
                    crate::theme::ThemeKind::Light => "light",
                    crate::theme::ThemeKind::HighContrast => "high-contrast",
                };
                deck.theme_blake3 = None;
                deck.brand = None;
            }
            Some(ThemeLoad::Brand(kit, hash)) => {
                let label: &'static str = Box::leak(format!("brand:{}", kit.name).into_boxed_str());
                deck.theme = kit.kind;
                deck.theme_label = label;
                deck.theme_blake3 = Some(hash);
                deck.brand = Some(Box::leak(kit));
            }
            None => {}
        }
        let dir: &'static Path = Box::leak(dir.to_path_buf().into_boxed_path());
        deck.dir = Some(dir);
        deck.validate_style_accents()?;
        deck.check_assets()?;
        Ok(deck)
    }

    /// Every image path resolves inside the deck directory and decodes as a sane PNG.
    fn check_assets(&self) -> Result<(), String> {
        let Some(dir) = self.dir else {
            return Ok(());
        };
        for (i, slide) in self.slides.iter().enumerate() {
            match slide {
                Slide::Image { asset, .. } => {
                    crate::asset::check_file(dir, asset)
                        .map_err(|e| format!("slides[{i}].asset: {e}"))?;
                }
                Slide::Media {
                    src,
                    poster,
                    captions,
                    ..
                } => {
                    crate::asset::check_media_file(dir, src)
                        .map_err(|e| format!("slides[{i}].src: {e}"))?;
                    if !poster.is_empty() {
                        crate::asset::check_file(dir, poster)
                            .map_err(|e| format!("slides[{i}].poster: {e}"))?;
                    }
                    if !captions.is_empty() {
                        crate::asset::check_caption_file(dir, captions)
                            .map_err(|e| format!("slides[{i}].captions: {e}"))?;
                    }
                }
                Slide::Split { left, right, .. } => {
                    for (side, pane) in [("left", left), ("right", right)] {
                        if let Pane::Image { asset, .. } = pane {
                            crate::asset::check_file(dir, asset)
                                .map_err(|e| format!("slides[{i}].{side}.asset: {e}"))?;
                        }
                    }
                }
                Slide::Bento { cells, .. } => {
                    for (k, cell) in cells.iter().enumerate() {
                        if let Pane::Image { asset, .. } = &cell.pane {
                            crate::asset::check_file(dir, asset)
                                .map_err(|e| format!("slides[{i}].cells[{k}].pane.asset: {e}"))?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Advisory content findings across the deck.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, slide) in self.slides.iter().enumerate() {
            out.extend(slide.warnings(i));
        }
        if self.slides.len() > 12 {
            out.push(format!(
                "deck has {} slides; the overview stays readable up to twelve",
                self.slides.len()
            ));
        }
        let seconds: usize = self.slides.iter().map(Slide::reading_seconds).sum();
        if seconds > 1800 {
            out.push(format!(
                "deck reads for about {} minutes at 150 words per minute; trim the copy",
                seconds / 60
            ));
        }
        for (i, slide) in self.slides.iter().enumerate() {
            if slide.kind() == "cover" && i > 0 {
                out.push(format!(
                    "slide {:02}: a cover appears mid-deck; covers normally open",
                    i + 1
                ));
            }
            if slide.kind() == "end" && i + 1 != self.slides.len() {
                out.push(format!(
                    "slide {:02}: an end slide appears before the last slide",
                    i + 1
                ));
            }
        }
        out
    }

    /// Total words and a 150-wpm reading estimate for the whole deck.
    pub fn pacing(&self) -> (usize, usize) {
        let words = self.slides.iter().map(Slide::words).sum();
        (words, ((words as f32 / 2.5).ceil() as usize).max(1))
    }

    /// Every slide's content budgets. Empty means the deck fits.
    pub fn audit(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.slides.is_empty() {
            out.push("the deck has no slides".into());
        }
        for (i, slide) in self.slides.iter().enumerate() {
            out.extend(slide.audit(i));
        }
        out
    }
}

/// Audit the built-in deck.
pub fn audit() -> Vec<String> {
    builtin().audit()
}

// A loaded deck is leaked once per process: `Slide` stores `&'static str`, and a changed file is
// picked up by restarting the process, so the leak is bounded by one deck at a time.
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

/// The deck schema this binary writes and accepts (v1.0, locked for the 1.0 release).
pub const SCHEMA_VERSION: &str = "1.0";

pub use crate::model::schema::{parse_ratio, schema};

/// The Rune revision this build was verified on, recorded in every build manifest.
pub const RUNE_REV: &str = "9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776";

pub(crate) fn default_schema_version() -> String {
    SCHEMA_VERSION.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slide_fits_its_frame() {
        let v = audit();
        assert!(v.is_empty(), "content budgets failed:\n{}", v.join("\n"));
    }

    #[test]
    fn the_deck_is_a_talk_not_a_fragment() {
        assert!(
            DECK.len() >= 10,
            "expected a full deck, found {}",
            DECK.len()
        );
    }

    #[test]
    fn audit_catches_a_title_that_does_not_fit() {
        let long = "This title is deliberately far too long to fit the artboard at the deck's type scale, which is exactly the failure the audit exists to catch before anybody projects it";
        let bad = Slide::Bullets {
            kicker: "TEST",
            title: long,
            items: &[("a", "b")],
            steps: &[],
        };
        let failures = bad.audit(0);
        assert!(
            !failures.is_empty(),
            "an oversized title must fail the audit"
        );
        assert!(
            failures[0].contains("exceeds the content width"),
            "{failures:?}"
        );
    }

    #[test]
    fn audit_catches_a_flow_row_that_does_not_fit() {
        const STEPS: [(&str, &str); 5] =
            [("a", "x"), ("b", "x"), ("c", "x"), ("d", "x"), ("e", "x")];
        let bad = Slide::Flow {
            kicker: "TEST",
            title: "Five steps",
            steps: &STEPS,
            note: "",
        };
        let failures = bad.audit(0);
        assert!(
            failures.iter().any(|f| f.contains("flow steps need")),
            "a five-card flow row must fail the width budget: {failures:?}"
        );
    }

    #[test]
    fn audit_catches_a_comparison_row_that_would_wrap() {
        const LONG_ROW: [&str; 1] = ["Chromium owns the frame budget and the memory budget"];
        const SHORT_ROW: [&str; 1] = ["short"];
        let bad = Slide::Compare {
            kicker: "TEST",
            title: "Two cards",
            left: CompareSide {
                title: "Left",
                tone: Tone::Bad,
                rows: &LONG_ROW,
            },
            right: CompareSide {
                title: "Right",
                tone: Tone::Good,
                rows: &SHORT_ROW,
            },
            note: "",
        };
        let failures = bad.audit(0);
        assert!(
            failures
                .iter()
                .any(|f| f.contains("does not fit a comparison card")),
            "a 50-character row must fail the card width: {failures:?}"
        );
    }

    #[test]
    fn audit_catches_a_cover_that_stacks_past_its_column() {
        let bad = Slide::Cover {
            kicker: "TEST",
            title: &["one", "two", "three", "four"],
            lead: "a lead",
            meta: "a byline",
        };
        assert!(
            bad.audit(0).iter().any(|f| f.contains("cover stack")),
            "four display lines must fail the cover stack budget"
        );
    }

    #[test]
    fn audit_catches_a_byline_that_runs_past_the_frame() {
        const LONG: &str = "Raghav Kochhar, Anomaly, December 2026, presented at a conference with a very long byline that should have been wrapped before it reached a projector, and then kept going for another two hundred characters to be certain that the audit rejects it rather than letting it run off the right edge of the slide";
        let bad = Slide::Cover {
            kicker: "TEST",
            title: &["one"],
            lead: "a lead",
            meta: LONG,
        };
        assert!(
            bad.audit(0).iter().any(|f| f.contains("byline")),
            "an oversized byline must fail the width budget"
        );
    }

    #[test]
    fn audit_catches_a_code_slide_whose_note_runs_past_the_frame() {
        const LONG: &str = "This note is deliberately enormous. It exists to prove that the code-slide budget counts the note as well as the panel, so a paragraph that wraps to many lines fails the build instead of sliding under the footer and off the slide. Nothing about this sentence is necessary except its length, which is the point: the audit must measure what the renderer will draw, not just the parts that were convenient to measure.";
        let bad = Slide::Code {
            kicker: "TEST",
            title: "One line",
            lang: crate::code::Lang::Rust,
            label: "rust",
            lines: INSTANCE,
            note: LONG,
            steps: &[],
            diff: false,
            filename: "",
            highlight: &[],
        };
        assert!(
            bad.audit(0).iter().any(|f| f.contains("note need")),
            "a note that wraps past the frame must fail the height budget"
        );
    }

    #[test]
    fn audit_catches_a_malformed_reveal_threshold() {
        const LINES: &str = "a
b
c
d
e
";
        const OUT_OF_ORDER: [usize; 2] = [4, 2];
        const BEYOND: [usize; 1] = [9];
        const ALL: [usize; 1] = [5];
        let make = |steps: &'static [usize]| Slide::Code {
            kicker: "TEST",
            title: "Five lines",
            lang: crate::code::Lang::Rust,
            label: "rust",
            lines: LINES,
            note: "",
            steps,
            diff: false,
            filename: "",
            highlight: &[],
        };
        assert!(
            make(&OUT_OF_ORDER)
                .audit(0)
                .iter()
                .any(|f| f.contains("reveal step")),
            "a decreasing threshold must fail the audit"
        );
        assert!(
            make(&BEYOND).audit(0).iter().any(|f| f.contains("9 of 5")),
            "a threshold past the last item must fail the audit"
        );
        assert!(
            make(&ALL).audit(0).iter().any(|f| f.contains("5 of 5")),
            "a threshold equal to the last item would be a dead press"
        );
    }

    #[test]
    fn audit_catches_a_code_block_taller_than_its_panel_budget() {
        // 24 lines is well past the artboard's code-panel budget.
        let src: String = (0..24).map(|i| format!("line {i}\n")).collect();
        let bad = Slide::Code {
            kicker: "TEST",
            title: "Too much code",
            lang: crate::code::Lang::Rust,
            label: "rust",
            lines: Box::leak(src.into_boxed_str()),
            note: "",
            steps: &[],
            diff: false,
            filename: "",
            highlight: &[],
        };
        let failures = bad.audit(0);
        assert!(
            failures
                .iter()
                .any(|f| f.contains("code lines") && f.contains("available")),
            "a tall code block must fail the audit: {failures:?}"
        );
    }
}

#[cfg(test)]
mod loading_tests {
    use super::*;

    const MINIMAL: &str = r#"{
        "title": "A test deck",
        "slides": [
            {"type":"cover","kicker":"K","title":["Hello"],"lead":"L","meta":"M"},
            {"type":"end","title":["Bye"],"lead":"L","url":"u"}
        ]
    }"#;

    #[test]
    fn a_json_deck_parses_and_audits() {
        let deck = Deck::parse(MINIMAL).expect("valid deck");
        assert_eq!(deck.title, "A test deck");
        assert_eq!(deck.slides.len(), 2);
        assert!(deck.audit().is_empty(), "{:?}", deck.audit());
        assert_eq!(deck.slides[0].label(), "Hello");
    }

    #[test]
    fn malformed_json_names_a_position() {
        let err = Deck::parse("{").unwrap_err();
        assert!(err.contains("line 1"), "serde should name the line: {err}");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let err = Deck::parse(
            r#"{"slides":[{"type":"stat","value":"1","label":"l","note":"n","typo":1}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("unknown field"), "{err}");
    }

    #[test]
    fn an_empty_deck_is_rejected() {
        let err = Deck::parse(r#"{"slides":[]}"#).unwrap_err();
        assert!(err.contains("no slides"), "{err}");
    }

    #[test]
    fn an_empty_code_block_is_rejected() {
        let err = Deck::parse(
            r#"{"slides":[{"type":"code","kicker":"K","title":"T","lang":"rust","label":"rust","code":[],"note":""}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("at least one line"), "{err}");
    }

    #[test]
    fn json_reveal_thresholds_are_rejected_before_render() {
        let err = Deck::parse(
            r#"{"slides":[{"type":"code","kicker":"K","title":"T","lang":"rust","label":"rust","code":["a","b","c","d","e"],"note":"","reveal":[9]}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("reveal[0]"), "{err}");
    }
}

#[cfg(test)]
mod structure_tests {
    use super::*;

    fn deck_with(slide: &str) -> Result<Deck, String> {
        Deck::parse(&format!(r#"{{"slides":[{slide}]}}"#))
    }

    #[test]
    fn a_deck_over_the_overview_limit_is_rejected() {
        let slides: Vec<String> = (0..19)
            .map(|i| format!(r#"{{"type":"stat","value":"{i}","label":"l","note":"n"}}"#))
            .collect();
        let err = Deck::parse(&format!(r#"{{"slides":[{}]}}"#, slides.join(","))).unwrap_err();
        assert!(err.contains("at most 18 slides"), "{err}");
    }

    #[test]
    fn a_bad_reveal_threshold_fails_at_parse_not_at_render() {
        let err = deck_with(
            r#"{"type":"code","kicker":"K","title":"T","lang":"rust","label":"rust","code":["a","b","c"],"note":"","reveal":[3]}"#,
        )
        .unwrap_err();
        assert!(err.contains("leave a row"), "{err}");
    }

    #[test]
    fn a_newline_inside_a_code_line_is_rejected() {
        let err = deck_with(
            r#"{"type":"code","kicker":"K","title":"T","lang":"rust","label":"rust","code":["fn main() {\n}"],"note":""}"#,
        )
        .unwrap_err();
        assert!(err.contains("newlines are not allowed"), "{err}");
    }

    #[test]
    fn empty_sections_are_rejected() {
        for slide in [
            r#"{"type":"statement","lines":[],"note":"n"}"#,
            r#"{"type":"compare","kicker":"K","title":"T","left":{"title":"L","tone":"bad","rows":[]},"right":{"title":"R","tone":"good","rows":["r"]},"note":""}"#,
            r#"{"type":"flow","kicker":"K","title":"T","steps":[{"name":"a","desc":"b"}],"note":""}"#,
        ] {
            assert!(deck_with(slide).is_err(), "{slide} should be rejected");
        }
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    fn deck_with(slide: &str) -> Result<Deck, String> {
        Deck::parse(&format!(r#"{{"slides":[{slide}]}}"#))
    }

    #[test]
    fn a_short_row_is_rejected() {
        let err = deck_with(
            r#"{"type":"table","kicker":"K","title":"T","headers":["a","b"],"rows":[["only-one"]],"note":""}"#,
        )
        .unwrap_err();
        assert!(err.contains("cells for 2 columns"), "{err}");
    }

    #[test]
    fn too_many_rows_are_rejected() {
        let rows = vec![r#"["a","b"]"#; 7].join(",");
        let err = deck_with(&format!(
            r#"{{"type":"table","kicker":"K","title":"T","headers":["a","b"],"rows":[{rows}],"note":""}}"#
        ))
        .unwrap_err();
        assert!(err.contains("1 to 6 rows"), "{err}");
    }

    #[test]
    fn a_cell_wider_than_its_share_fails_the_audit() {
        let wide = "This cell is deliberately far too wide for its proportional share of the content width";
        let deck = deck_with(&format!(
            r#"{{"type":"table","kicker":"K","title":"T","headers":["a","b"],"rows":[["{wide}","{wide}"]],"note":""}}"#
        ))
        .expect("structure is valid");
        assert!(
            deck.audit()
                .iter()
                .any(|f| f.contains("does not fit its column")),
            "{:?}",
            deck.audit()
        );
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn deck_with(extra: &str) -> Result<Deck, String> {
        Deck::parse(&format!(
            r#"{{"version":1,"slides":[{{"type":"stat","value":"1","label":"l","note":"n"}}{extra}]}}"#
        ))
    }

    #[test]
    fn ids_are_kept_or_defaulted_per_index() {
        let deck = Deck::parse(
            r#"{"slides":[{"id":"intro","type":"stat","value":"1","label":"l","note":"n"},{"type":"stat","value":"2","label":"l","note":"n"}]}"#,
        )
        .unwrap();
        assert_eq!(deck.ids, &["intro", "s02"]);
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let err = Deck::parse(
            r#"{"slides":[{"id":"same","type":"stat","value":"1","label":"l","note":"n"},{"id":"same","type":"stat","value":"2","label":"l","note":"n"}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("used twice"), "{err}");
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let err = Deck::parse(
            r#"{"slides":[{"id":"Not A Slug","type":"stat","value":"1","label":"l","note":"n"}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("lowercase letters"), "{err}");
    }

    #[test]
    fn a_newer_schema_version_is_rejected_with_a_migrate_hint() {
        let err = Deck::parse(
            r#"{"version":99,"slides":[{"type":"stat","value":"1","label":"l","note":"n"}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("schema version 99.0"), "{err}");
        assert!(err.contains("understands 1.0"), "{err}");
        assert!(err.contains("deck migrate"), "{err}");
    }

    #[test]
    fn canonical_output_is_idempotent_and_adds_the_schema_version() {
        let text = r#"{"slides":[{"type":"stat","value":"1","label":"l","note":"n"}]}"#;
        let once = Deck::canonical(text).unwrap();
        assert!(once.contains("\"schema_version\": \"1.0\""), "{once}");
        let twice = Deck::canonical(&once).unwrap();
        assert_eq!(once, twice);

        let legacy =
            r#"{"version":1,"slides":[{"type":"stat","value":"1","label":"l","note":"n"}]}"#;
        assert!(Deck::parse(legacy).is_ok());
        let migrated = Deck::canonical(legacy).unwrap();
        assert!(
            migrated.contains("\"schema_version\": \"1.0\"") && !migrated.contains("\"version\""),
            "{migrated}"
        );
        assert_eq!(Deck::canonical(&migrated).unwrap(), migrated);

        let with_id = Deck::parse(
            r#"{"slides":[{"id":"one","type":"stat","value":"1","label":"l","note":"n"}]}"#,
        )
        .unwrap();
        assert_eq!(with_id.id(0), "one");
        assert!(deck_with("").unwrap().audit().is_empty());
    }
}

#[cfg(test)]
mod note_tests {
    use super::*;

    #[test]
    fn notes_are_carried_beside_the_slides_not_rendered() {
        let deck = Deck::parse(
            r#"{"slides":[{"type":"stat","value":"1","label":"l","note":"n","notes":"say this"}]}"#,
        )
        .unwrap();
        assert_eq!(deck.note(0), "say this");
        assert_eq!(deck.note(9), "");
        assert!(!deck.slides[0].plain_text().contains("say this"));
        let canonical = Deck::canonical(
            r#"{"slides":[{"type":"stat","value":"1","label":"l","note":"n","notes":"say this"}]}"#,
        )
        .unwrap();
        assert!(canonical.contains("\"notes\": \"say this\""), "{canonical}");
    }
}

#[cfg(test)]
mod bars_tests {
    use super::*;

    fn deck_with(slide: &str) -> Result<Deck, String> {
        Deck::parse(&format!(r#"{{"slides":[{slide}]}}"#))
    }

    #[test]
    fn a_negative_bar_is_rejected() {
        let err = deck_with(
            r#"{"type":"bars","kicker":"K","title":"T","items":[{"label":"a","value":1},{"label":"b","value":-1}],"note":""}"#,
        )
        .unwrap_err();
        assert!(err.contains("non-negative"), "{err}");
    }

    #[test]
    fn a_chart_needs_two_to_eight_bars() {
        let one = deck_with(
            r#"{"type":"bars","kicker":"K","title":"T","items":[{"label":"a","value":1}],"note":""}"#,
        )
        .unwrap_err();
        assert!(one.contains("2 to 8 bars"), "{one}");
    }

    #[test]
    fn a_wide_label_fails_the_audit() {
        let deck = deck_with(
            r#"{"type":"bars","kicker":"K","title":"T","items":[{"label":"a label that is much too wide for the fixed label column","value":1},{"label":"b","value":2}],"note":""}"#,
        )
        .expect("structure is valid");
        assert!(
            deck.audit().iter().any(|f| f.contains("too wide")),
            "{:?}",
            deck.audit()
        );
    }
}

#[cfg(test)]
mod script_tests {
    use super::*;

    fn cjk(count: usize) -> String {
        "漢".repeat(count)
    }

    #[test]
    fn cjk_is_measured_at_an_em_not_a_latin_average() {
        // 30 CJK glyphs at 46 pt need 1380 pt, past the 1088 pt content width, even though a
        // Latin-average estimate (30 * 0.56 * 46 = 773) would wave it through.
        let bad = Slide::Bullets {
            kicker: "K",
            title: Box::leak(cjk(30).into_boxed_str()),
            items: &[("a", "b")],
            steps: &[],
        };
        assert!(
            bad.audit(0).iter().any(|f| f.contains("exceeds")),
            "{:?}",
            bad.audit(0)
        );

        let ok = Slide::Bullets {
            kicker: "K",
            title: Box::leak(cjk(15).into_boxed_str()),
            items: &[("a", "b")],
            steps: &[],
        };
        assert!(ok.audit(0).is_empty(), "{:?}", ok.audit(0));
    }
}

#[cfg(test)]
mod cap_tests {
    use super::*;

    fn deck_text(cap: usize, slides: usize) -> String {
        let items: Vec<String> = (0..slides)
            .map(|i| format!(r#"{{"type":"statement","lines":["Slide {i}"],"note":"One line"}}"#))
            .collect();
        format!(
            r#"{{"version":1,"title":"Capped","max_slides":{cap},"slides":[{}]}}"#,
            items.join(",")
        )
    }

    #[test]
    fn an_author_can_set_a_stricter_slide_cap() {
        assert!(Deck::parse(&deck_text(2, 2)).is_ok());
        let err = Deck::parse(&deck_text(1, 2)).unwrap_err();
        assert!(err.contains("max_slides is 1"), "{err}");
    }

    #[test]
    fn the_cap_cannot_exceed_the_renderer_or_be_zero() {
        let err = Deck::parse(&deck_text(19, 1)).unwrap_err();
        assert!(err.contains("between 1 and 18"), "{err}");
        let err = Deck::parse(&deck_text(0, 1)).unwrap_err();
        assert!(err.contains("between 1 and 18"), "{err}");
    }
}

#[cfg(test)]
mod line_tests {
    use super::*;

    const HEAD: &str = r#"{"version":1,"title":"Line","slides":[{"type":"line","kicker":"K","title":"T","labels":["a","b"],"series":"#;
    const TAIL: &str = r#"],"note":""}]}"#;

    #[test]
    fn series_length_must_match_the_labels() {
        let text = format!(r#"{HEAD}[{{"label":"p50","values":[1,2,3]}}{TAIL}"#);
        let err = Deck::parse(&text).unwrap_err();
        assert!(err.contains("3 values for 2 labels"), "{err}");
    }

    #[test]
    fn negative_values_are_rejected() {
        let text = format!(r#"{HEAD}[{{"label":"p50","values":[1,-2]}}{TAIL}"#);
        let err = Deck::parse(&text).unwrap_err();
        assert!(err.contains("finite and non-negative"), "{err}");
    }

    #[test]
    fn an_all_zero_series_is_allowed_and_draws_a_flat_line() {
        let text = format!(r#"{HEAD}[{{"label":"p50","values":[0,0]}}{TAIL}"#);
        let deck = Deck::parse(&text).expect("all-zero series is a valid flat line");
        assert!(deck.audit().is_empty(), "{:?}", deck.audit());
    }
}

#[cfg(test)]
mod citation_tests {
    use super::*;

    fn deck_with(sources: &str, slides: usize) -> String {
        let items: Vec<String> = (0..slides)
            .map(|i| format!(r#"{{"type":"statement","lines":["Slide {i}"],"note":""}}"#))
            .collect();
        format!(
            r#"{{"version":1,"title":"Cited","sources":{sources},"slides":[{}]}}"#,
            items.join(",")
        )
    }

    #[test]
    fn citations_join_for_the_slides_they_support() {
        let deck = Deck::parse(&deck_with(
            r#"[{"label":"Source A","slides":[1]},{"label":"Source B","slides":[]}]"#,
            2,
        ))
        .unwrap();
        assert_eq!(deck.citations(0), "Source A  ·  Source B");
        assert_eq!(deck.citations(1), "Source B");
    }

    #[test]
    fn a_source_slide_out_of_range_is_rejected() {
        let err = Deck::parse(&deck_with(r#"[{"label":"A","slides":[3]}]"#, 2)).unwrap_err();
        assert!(err.contains("outside 1..=2"), "{err}");
    }

    #[test]
    fn a_citation_line_must_fit_the_footer() {
        let long = "x".repeat(200);
        let err = Deck::parse(&deck_with(
            &format!(r#"[{{"label":"{long}","slides":[]}}]"#),
            1,
        ))
        .unwrap_err();
        assert!(err.contains("820 pt"), "{err}");
    }
}

#[cfg(test)]
mod fallback_tests {
    use super::*;

    #[test]
    fn non_latin_copy_earns_a_fallback_warning() {
        let cjk = Slide::Statement {
            lines: &["日本語"],
            note: "short",
        };
        let warnings = cjk.warnings(0);
        assert!(
            warnings.iter().any(|w| w.contains("font fallback")),
            "{warnings:?}"
        );

        let latin = Slide::Statement {
            lines: &["Plain Latin"],
            note: "short",
        };
        assert!(latin.warnings(0).is_empty());
    }
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    fn a_missing_asset_fails_to_load() {
        let dir = std::env::temp_dir().join(format!("rune-deck-missing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("deck.json");
        std::fs::write(
            &path,
            r#"{"version":1,"title":"Image","slides":[{"type":"image","kicker":"K","title":"T","asset":"assets/missing.png","alt":"A missing image","note":""}]}"#,
        )
        .unwrap();
        let err = Deck::load(&path).unwrap_err();
        assert!(err.contains("missing.png"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod pacing_tests {
    use super::*;

    #[test]
    fn words_and_seconds_count_visible_copy() {
        let slide = Slide::Statement {
            lines: &["One two three four five"],
            note: "six seven eight nine ten",
        };
        assert_eq!(slide.words(), 10);
        assert_eq!(slide.reading_seconds(), 4);
    }

    #[test]
    fn repeated_bullets_and_mid_deck_covers_are_findings() {
        let repeated = Slide::Bullets {
            kicker: "K",
            title: "T",
            items: &[("Same", "a"), ("Same", "b")],
            steps: &[],
        };
        assert!(
            repeated.warnings(0).iter().any(|w| w.contains("repeated")),
            "{:?}",
            repeated.warnings(0)
        );
    }
}

#[cfg(test)]
mod footnote_tests {
    use super::*;

    fn statement(footnotes: &str, note: &str, marker: &str) -> String {
        format!(
            r#"{{"version":1,"title":"F","slides":[{{"type":"statement","lines":["{marker}"],"note":"{note}","footnotes":{footnotes}}}]}}"#
        )
    }

    #[test]
    fn a_marker_without_a_footnote_is_rejected() {
        let err = Deck::parse(&statement("[]", "note", "A claim.[^1]")).unwrap_err();
        assert!(err.contains("no matching footnote"), "{err}");
    }

    #[test]
    fn an_unreferenced_footnote_is_rejected() {
        let err = Deck::parse(&statement(r#"["Source."]"#, "note", "A claim.")).unwrap_err();
        assert!(err.contains("never referenced"), "{err}");
    }

    #[test]
    fn a_referenced_footnote_becomes_a_superscript_in_plain_text() {
        let deck = Deck::parse(&statement(
            r#"["Measured on hardware.","Second source."]"#,
            "note",
            "A claim.[^1] Again.[^2]",
        ))
        .unwrap();
        assert!(deck.slides[0].plain_text().contains("A claim.¹ Again.²"));
        assert_eq!(deck.footnotes(0).len(), 2);
    }
}
