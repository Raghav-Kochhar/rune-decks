//! Static validation: slide structure, footnotes and Mermaid source checks.

use crate::deck::{SANS_EM, fits};
use crate::model::schema::{PaneFile, SlideFile, parse_ratio};
use crate::theme;

/// Validates Mermaid source through the same parser/layout the renderer uses.
pub(crate) fn validate_mermaid_source(source: &str) -> Result<(), String> {
    if source.len() > 32 * 1024 {
        return Err("mermaid source is over the 32 KiB cap".into());
    }
    rune_mermaid::try_render(source, &rune_mermaid::DiagramStyle::neutral(false))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Collect rich-text `[icon:name]` and `$math$` findings as contract violations (exit 1), with
/// exact JSON pointers into each slide and stable rule ids. Code, notes, paths and variants are
/// skipped because they are never parsed as rich copy.
pub(crate) fn inline_markup_findings(
    slides: &[SlideFile],
) -> Vec<crate::model::data_bind::DataFinding> {
    fn escape(token: &str) -> String {
        token.replace('~', "~0").replace('/', "~1")
    }
    fn pointer(slide_index: usize, segments: &[String]) -> String {
        if segments.is_empty() {
            format!("/slides/{slide_index}")
        } else {
            format!("/slides/{slide_index}/{}", segments.join("/"))
        }
    }
    fn walk(
        value: &serde_json::Value,
        slide_index: usize,
        segments: &mut Vec<String>,
        out: &mut Vec<crate::model::data_bind::DataFinding>,
    ) {
        match value {
            serde_json::Value::String(text) => {
                if let Err(message) = crate::rich::validate_icon_tokens(text) {
                    out.push(crate::model::data_bind::DataFinding {
                        slide: slide_index + 1,
                        pointer: pointer(slide_index, segments),
                        rule_id: "content/unknown_icon",
                        message,
                    });
                }
                if let Err(message) = crate::rich::validate_inline_math(text) {
                    out.push(crate::model::data_bind::DataFinding {
                        slide: slide_index + 1,
                        pointer: pointer(slide_index, segments),
                        rule_id: "content/invalid_math",
                        message,
                    });
                }
            }
            serde_json::Value::Array(items) => {
                for (k, item) in items.iter().enumerate() {
                    segments.push(k.to_string());
                    walk(item, slide_index, segments, out);
                    segments.pop();
                }
            }
            serde_json::Value::Object(map) => {
                for (key, item) in map {
                    if matches!(
                        key.as_str(),
                        "notes"
                            | "code"
                            | "filename"
                            | "asset"
                            | "id"
                            | "url"
                            | "src"
                            | "poster"
                            | "captions"
                            | "theme"
                            | "tags"
                            | "variants"
                    ) {
                        continue;
                    }
                    segments.push(escape(key));
                    walk(item, slide_index, segments, out);
                    segments.pop();
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (index, slide) in slides.iter().enumerate() {
        let value = serde_json::to_value(slide).expect("slide serializes");
        let mut segments = Vec::new();
        walk(&value, index, &mut segments, &mut out);
    }
    out
}

/// Every `[^n]` marker must point at a footnote and every footnote must be referenced.
pub(crate) fn validate_footnotes(slides: &[SlideFile]) -> Result<(), String> {
    /// Marker numbers in the keys we render as body copy; code, filenames and speaker notes are
    /// deliberately excluded so a regex `[^1]` in a code sample is not a citation.
    fn markers(value: &serde_json::Value, key: &str, out: &mut std::collections::BTreeSet<usize>) {
        match value {
            serde_json::Value::String(text) => {
                if !matches!(
                    key,
                    "code" | "filename" | "asset" | "id" | "notes" | "reveal"
                ) {
                    let bytes = text.as_bytes();
                    let mut i = 0;
                    while i + 2 < bytes.len() {
                        if &bytes[i..i + 2] == b"[^" {
                            let start = i + 2;
                            let mut end = start;
                            while end < bytes.len() && bytes[end].is_ascii_digit() {
                                end += 1;
                            }
                            if end > start && end < bytes.len() && bytes[end] == b']' {
                                if let Ok(number) = text[start..end].parse::<usize>() {
                                    out.insert(number);
                                }
                                i = end + 1;
                                continue;
                            }
                        }
                        i += 1;
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    markers(item, key, out);
                }
            }
            serde_json::Value::Object(map) => {
                for (name, item) in map {
                    markers(item, name, out);
                }
            }
            _ => {}
        }
    }

    for (index, slide) in slides.iter().enumerate() {
        let footnotes = slide.footnotes();
        if footnotes.len() > 3 {
            return Err(format!(
                "slides[{index}].footnotes: at most 3 per slide, found {}",
                footnotes.len()
            ));
        }
        for (n, footnote) in footnotes.iter().enumerate() {
            if footnote.trim().is_empty() {
                return Err(format!("slides[{index}].footnotes[{n}]: must not be empty"));
            }
        }
        let value = serde_json::to_value(slide).expect("slide serializes");
        let mut used = std::collections::BTreeSet::new();
        markers(&value, "", &mut used);
        for number in &used {
            if *number == 0 || *number > footnotes.len() {
                return Err(format!(
                    "slides[{index}]: [^{number}] has no matching footnote ({} defined)",
                    footnotes.len()
                ));
            }
        }
        for number in 1..=footnotes.len() {
            if !used.contains(&number) {
                return Err(format!(
                    "slides[{index}].footnotes[{number}]: never referenced by a [^{number}] marker"
                ));
            }
        }
        let line = footnotes
            .iter()
            .enumerate()
            .map(|(n, footnote)| format!("{}. {footnote}", n + 1))
            .collect::<Vec<_>>()
            .join("   ");
        if !fits(&line, SANS_EM, theme::SMALL.size, 820.0) {
            return Err(format!(
                "slides[{index}].footnotes: the footer line is wider than 820 pt"
            ));
        }
    }
    Ok(())
}

impl SlideFile {
    pub(crate) fn validate(&self, i: usize) -> Result<(), String> {
        let (total, reveal) = match self {
            SlideFile::Code { code, reveal, .. } => (code.len(), reveal.as_slice()),
            SlideFile::Bullets { items, reveal, .. } => (items.len(), reveal.as_slice()),
            _ => (0, &[][..]),
        };
        let mut previous = 0;
        for (k, &count) in reveal.iter().enumerate() {
            if count == 0 || count <= previous || count >= total {
                return Err(format!(
                    "slides[{i}].reveal[{k}]: {count} of {total} rows; thresholds must increase \
                     and leave a row for the final state"
                ));
            }
            previous = count;
        }
        match self {
            SlideFile::Cover { title, .. } | SlideFile::End { title, .. } if title.is_empty() => {
                Err(format!("slides[{i}]: `title` needs at least one line"))
            }
            SlideFile::Statement { lines, .. } if lines.is_empty() => {
                Err(format!("slides[{i}]: `lines` needs at least one line"))
            }
            SlideFile::Bullets { items, .. } if items.is_empty() => {
                Err(format!("slides[{i}]: `items` needs at least one row"))
            }
            SlideFile::Code {
                code, highlight, ..
            } => {
                if code.is_empty() {
                    return Err(format!("slides[{i}]: `code` needs at least one line"));
                }
                if let Some(k) = code.iter().position(|line| line.contains('\n')) {
                    return Err(format!(
                        "slides[{i}].code[{k}]: one array entry per line; newlines are not allowed"
                    ));
                }
                if let Some(bad) = highlight
                    .iter()
                    .find(|line| **line == 0 || **line > code.len())
                {
                    return Err(format!(
                        "slides[{i}].highlight: line {bad} is outside 1..={}",
                        code.len()
                    ));
                }
                let mut sorted = highlight.clone();
                sorted.sort_unstable();
                if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
                    return Err(format!(
                        "slides[{i}].highlight: line numbers must be unique"
                    ));
                }
                Ok(())
            }
            SlideFile::Compare { left, right, .. } => {
                if left.rows.is_empty() || right.rows.is_empty() {
                    Err(format!(
                        "slides[{i}]: both comparison sides need at least one row"
                    ))
                } else {
                    Ok(())
                }
            }
            SlideFile::Table { headers, rows, .. } => {
                if !(2..=4).contains(&headers.len()) {
                    return Err(format!(
                        "slides[{i}].headers: a table needs 2 to 4 columns, found {}",
                        headers.len()
                    ));
                }
                if rows.is_empty() || rows.len() > 6 {
                    return Err(format!(
                        "slides[{i}].rows: a table needs 1 to 6 rows, found {}",
                        rows.len()
                    ));
                }
                if let Some(row) = rows.iter().position(|r| r.len() != headers.len()) {
                    return Err(format!(
                        "slides[{i}].rows[{row}]: {} cells for {} columns",
                        rows[row].len(),
                        headers.len()
                    ));
                }
                Ok(())
            }
            SlideFile::Bars { items, .. } => {
                if !(2..=8).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: a bar chart needs 2 to 8 bars, found {}",
                        items.len()
                    ));
                }
                if let Some(k) = items
                    .iter()
                    .position(|bar| !bar.value.is_finite() || bar.value < 0.0)
                {
                    return Err(format!(
                        "slides[{i}].items[{k}].value: must be finite and non-negative"
                    ));
                }
                Ok(())
            }
            SlideFile::Line {
                labels,
                series,
                scatter,
                ..
            } => {
                if labels.is_empty() || labels.len() > 10 {
                    return Err(format!(
                        "slides[{i}].labels: a line chart needs 1 to 10 labels, found {}",
                        labels.len()
                    ));
                }
                if series.is_empty() || series.len() > 4 {
                    return Err(format!(
                        "slides[{i}].series: a line chart needs 1 to 4 series, found {}",
                        series.len()
                    ));
                }
                for (k, line) in series.iter().enumerate() {
                    if line.values.len() != labels.len() {
                        return Err(format!(
                            "slides[{i}].series[{k}]: {} values for {} labels",
                            line.values.len(),
                            labels.len()
                        ));
                    }
                    if let Some(v) = line
                        .values
                        .iter()
                        .position(|value| !value.is_finite() || *value < 0.0)
                    {
                        return Err(format!(
                            "slides[{i}].series[{k}].values[{v}]: must be finite and non-negative"
                        ));
                    }
                }
                let _ = scatter;
                Ok(())
            }
            SlideFile::Image {
                asset, alt, title, ..
            } => {
                crate::asset::validate_path(asset)
                    .map_err(|e| format!("slides[{i}].asset: {e}"))?;
                if alt.trim().is_empty() {
                    return Err(format!("slides[{i}].alt: must describe the image"));
                }
                if title.trim().is_empty() {
                    return Err(format!("slides[{i}].title: must not be empty"));
                }
                Ok(())
            }
            SlideFile::Quote { quote, author, .. } => {
                if quote.is_empty() || quote.len() > 4 {
                    return Err(format!(
                        "slides[{i}].quote: needs 1 to 4 lines, found {}",
                        quote.len()
                    ));
                }
                if author.trim().is_empty() {
                    return Err(format!("slides[{i}].author: must not be empty"));
                }
                Ok(())
            }
            SlideFile::Agenda { items, active, .. } => {
                if !(2..=7).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: an agenda needs 2 to 7 items, found {}",
                        items.len()
                    ));
                }
                if let Some(index) = active {
                    if *index == 0 || *index > items.len() {
                        return Err(format!(
                            "slides[{i}].active: {index} is outside 1..={}",
                            items.len()
                        ));
                    }
                }
                Ok(())
            }
            SlideFile::Timeline { items, .. } => {
                if !(3..=6).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: a timeline needs 3 to 6 milestones, found {}",
                        items.len()
                    ));
                }
                Ok(())
            }
            SlideFile::KpiGrid { items, .. } => {
                if !(2..=4).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: a kpi_grid needs 2 to 4 cards, found {}",
                        items.len()
                    ));
                }
                for (k, item) in items.iter().enumerate() {
                    if !item.trend.is_empty() && !(2..=24).contains(&item.trend.len()) {
                        return Err(format!(
                            "slides[{i}].items[{k}].trend: needs 2 to 24 values"
                        ));
                    }
                    if item.trend.iter().any(|v| !v.is_finite() || *v < 0.0) {
                        return Err(format!(
                            "slides[{i}].items[{k}].trend: values must be finite and non-negative"
                        ));
                    }
                }
                Ok(())
            }
            SlideFile::Media {
                src,
                poster,
                alt,
                captions,
                ..
            } => {
                crate::asset::validate_media_path(src)
                    .map_err(|e| format!("slides[{i}].src: {e}"))?;
                if !poster.is_empty() {
                    crate::asset::validate_path(poster)
                        .map_err(|e| format!("slides[{i}].poster: {e}"))?;
                }
                if !captions.is_empty() {
                    crate::asset::validate_caption_path(captions)
                        .map_err(|e| format!("slides[{i}].captions: {e}"))?;
                }
                if alt.trim().is_empty() {
                    return Err(format!("slides[{i}].alt: must describe the media"));
                }
                Ok(())
            }
            SlideFile::Math { tex, .. } => {
                if tex.trim().is_empty() {
                    return Err(format!("slides[{i}].tex: must not be empty"));
                }
                if tex.len() > 4000 {
                    return Err(format!(
                        "slides[{i}].tex: {} bytes, over the 4000-byte math budget",
                        tex.len()
                    ));
                }
                crate::math::validate(tex).map_err(|e| format!("slides[{i}].tex: {e}"))?;
                Ok(())
            }
            SlideFile::Diagram { nodes, edges, .. } => {
                if nodes.is_empty() || nodes.len() > 8 {
                    return Err(format!(
                        "slides[{i}].nodes: a diagram needs 1 to 8 nodes, found {}",
                        nodes.len()
                    ));
                }
                if edges.len() > 12 {
                    return Err(format!(
                        "slides[{i}].edges: a diagram takes at most 12 edges, found {}",
                        edges.len()
                    ));
                }
                let mut ids = std::collections::HashSet::new();
                for (k, node) in nodes.iter().enumerate() {
                    if node.id.trim().is_empty()
                        || !node
                            .id
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    {
                        return Err(format!(
                            "slides[{i}].nodes[{k}].id: use lowercase letters, digits and dashes"
                        ));
                    }
                    if !ids.insert(node.id.as_str()) {
                        return Err(format!(
                            "slides[{i}].nodes[{k}].id: `{}` is used twice",
                            node.id
                        ));
                    }
                    if node.label.trim().is_empty() {
                        return Err(format!("slides[{i}].nodes[{k}].label: must not be empty"));
                    }
                    if node.col.is_some_and(|col| col > 5) {
                        return Err(format!("slides[{i}].nodes[{k}].col: must be 0..=5"));
                    }
                    if node.row.is_some_and(|row| row > 5) {
                        return Err(format!("slides[{i}].nodes[{k}].row: must be 0..=5"));
                    }
                }
                for (k, edge) in edges.iter().enumerate() {
                    if !ids.contains(edge.from.as_str()) {
                        return Err(format!(
                            "slides[{i}].edges[{k}].from: unknown node `{}`",
                            edge.from
                        ));
                    }
                    if !ids.contains(edge.to.as_str()) {
                        return Err(format!(
                            "slides[{i}].edges[{k}].to: unknown node `{}`",
                            edge.to
                        ));
                    }
                    if edge.from == edge.to {
                        return Err(format!(
                            "slides[{i}].edges[{k}]: a node cannot connect to itself"
                        ));
                    }
                }
                Ok(())
            }
            SlideFile::Donut { items, .. } => {
                if !(2..=6).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: a donut needs 2 to 6 slices, found {}",
                        items.len()
                    ));
                }
                if let Some(k) = items
                    .iter()
                    .position(|s| !s.value.is_finite() || s.value < 0.0)
                {
                    return Err(format!(
                        "slides[{i}].items[{k}].value: must be finite and non-negative"
                    ));
                }
                Ok(())
            }
            SlideFile::Stacked { labels, series, .. } | SlideFile::Area { labels, series, .. } => {
                if !(1..=8).contains(&labels.len()) {
                    return Err(format!(
                        "slides[{i}].labels: needs 1 to 8 labels, found {}",
                        labels.len()
                    ));
                }
                if !(1..=4).contains(&series.len()) {
                    return Err(format!(
                        "slides[{i}].series: needs 1 to 4 series, found {}",
                        series.len()
                    ));
                }
                for (k, line) in series.iter().enumerate() {
                    if line.values.len() != labels.len() {
                        return Err(format!(
                            "slides[{i}].series[{k}]: {} values for {} labels",
                            line.values.len(),
                            labels.len()
                        ));
                    }
                    if let Some(v) = line.values.iter().position(|v| !v.is_finite() || *v < 0.0) {
                        return Err(format!(
                            "slides[{i}].series[{k}].values[{v}]: must be finite and non-negative"
                        ));
                    }
                }
                Ok(())
            }
            SlideFile::Heatmap {
                rows, cols, values, ..
            } => {
                if !(1..=8).contains(&rows.len()) || !(1..=8).contains(&cols.len()) {
                    return Err(format!(
                        "slides[{i}]: heatmap needs 1 to 8 rows and columns"
                    ));
                }
                if values.len() != rows.len() || values.iter().any(|row| row.len() != cols.len()) {
                    return Err(format!(
                        "slides[{i}].values: must match {} rows x {} cols",
                        rows.len(),
                        cols.len()
                    ));
                }
                if values.iter().flatten().any(|v| !v.is_finite() || *v < 0.0) {
                    return Err(format!(
                        "slides[{i}].values: must be finite and non-negative"
                    ));
                }
                Ok(())
            }
            SlideFile::Waterfall { steps, .. } => {
                if !(2..=8).contains(&steps.len()) {
                    return Err(format!(
                        "slides[{i}].steps: a waterfall needs 2 to 8 steps, found {}",
                        steps.len()
                    ));
                }
                if let Some(k) = steps.iter().position(|s| !s.value.is_finite()) {
                    return Err(format!("slides[{i}].steps[{k}].value: must be finite"));
                }
                Ok(())
            }
            SlideFile::Mermaid { source, .. } => {
                if source.trim().is_empty() {
                    return Err(format!("slides[{i}].source: must not be empty"));
                }
                validate_mermaid_source(source).map_err(|e| format!("slides[{i}].source: {e}"))
            }
            SlideFile::Section { title, number, .. } => {
                if title.is_empty() || number.is_empty() {
                    return Err(format!(
                        "slides[{i}]: a section needs a `number` and a `title`"
                    ));
                }
                Ok(())
            }
            SlideFile::Stat {
                value,
                label,
                trend,
                ..
            } => {
                if value.is_empty() || label.is_empty() {
                    return Err(format!("slides[{i}]: a stat needs a `value` and a `label`"));
                }
                if !trend.is_empty() && !(2..=24).contains(&trend.len()) {
                    return Err(format!(
                        "slides[{i}].trend: needs 2 to 24 values, found {}",
                        trend.len()
                    ));
                }
                if let Some(k) = trend.iter().position(|v| !v.is_finite() || *v < 0.0) {
                    return Err(format!(
                        "slides[{i}].trend[{k}]: must be finite and non-negative"
                    ));
                }
                Ok(())
            }
            SlideFile::Flow { steps, .. } => {
                if !(2..=4).contains(&steps.len()) {
                    Err(format!(
                        "slides[{i}].steps: a flow needs 2 to 4 nodes, found {}",
                        steps.len()
                    ))
                } else {
                    Ok(())
                }
            }
            SlideFile::Split {
                title,
                ratio,
                left,
                right,
                ..
            } => {
                if title.trim().is_empty() {
                    return Err(format!("slides[{i}].title: must not be empty"));
                }
                parse_ratio(ratio).map_err(|e| format!("slides[{i}].ratio: {e}"))?;
                left.validate(i, "left")?;
                right.validate(i, "right")?;
                Ok(())
            }
            SlideFile::Bento {
                title,
                cols,
                rows,
                cells,
                ..
            } => {
                if title.trim().is_empty() {
                    return Err(format!("slides[{i}].title: must not be empty"));
                }
                if !(6..=12).contains(cols) {
                    return Err(format!(
                        "slides[{i}].cols: must be between 6 and 12, got {cols}"
                    ));
                }
                if !(3..=8).contains(rows) {
                    return Err(format!(
                        "slides[{i}].rows: must be between 3 and 8, got {rows}"
                    ));
                }
                if cells.is_empty() || cells.len() > 8 {
                    return Err(format!(
                        "slides[{i}].cells: a bento needs 1 to 8 cells, found {}",
                        cells.len()
                    ));
                }
                let mut used = vec![false; cols * rows];
                for (k, cell) in cells.iter().enumerate() {
                    let at = format!("slides[{i}].cells[{k}]");
                    if cell.col == 0 || cell.col > *cols {
                        return Err(format!(
                            "{at}.col: must be between 1 and {cols}, got {}",
                            cell.col
                        ));
                    }
                    if cell.row == 0 || cell.row > *rows {
                        return Err(format!(
                            "{at}.row: must be between 1 and {rows}, got {}",
                            cell.row
                        ));
                    }
                    let (min_cols, min_rows, pane_name) = match cell.pane.as_ref() {
                        PaneFile::Code { .. } => (5, 3, "code"),
                        PaneFile::Table { .. } => (5, 3, "table"),
                        PaneFile::Mermaid { .. } => (5, 3, "mermaid"),
                        PaneFile::Line { .. } => (4, 3, "line"),
                        other => (3, 2, other.pane_name()),
                    };
                    if cell.col_span < min_cols {
                        return Err(format!(
                            "{at}.col_span: a {pane_name} pane needs at least {min_cols} columns, got {}",
                            cell.col_span
                        ));
                    }
                    if cell.row_span < min_rows {
                        return Err(format!(
                            "{at}.row_span: a {pane_name} pane needs at least {min_rows} rows, got {}",
                            cell.row_span
                        ));
                    }
                    let last_col = cell.col - 1 + cell.col_span;
                    let last_row = cell.row - 1 + cell.row_span;
                    if last_col > *cols {
                        return Err(format!("{at}: spans past the {cols} columns"));
                    }
                    if last_row > *rows {
                        return Err(format!("{at}: spans past the {rows} rows"));
                    }
                    for row in cell.row - 1..last_row {
                        for col in cell.col - 1..last_col {
                            let slot = row * cols + col;
                            if used[slot] {
                                return Err(format!("{at}: overlaps another cell"));
                            }
                            used[slot] = true;
                        }
                    }
                    cell.pane.validate_at(&format!("{at}.pane"))?;
                }
                Ok(())
            }
            SlideFile::Cards { title, items, .. } => {
                if title.trim().is_empty() {
                    return Err(format!("slides[{i}].title: must not be empty"));
                }
                if !(2..=6).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: a cards slide needs 2 to 6 cards, found {}",
                        items.len()
                    ));
                }
                for (k, item) in items.iter().enumerate() {
                    if item.title.trim().is_empty() {
                        return Err(format!("slides[{i}].items[{k}].title: must not be empty"));
                    }
                    if !item.icon.is_empty() {
                        crate::icons::validate(&item.icon)
                            .map_err(|e| format!("slides[{i}].items[{k}].icon: {e}"))?;
                    }
                }
                Ok(())
            }
            SlideFile::Matrix2x2 {
                title,
                x_axis,
                y_axis,
                quadrants,
                items,
                ..
            } => {
                if title.trim().is_empty() {
                    return Err(format!("slides[{i}].title: must not be empty"));
                }
                if x_axis.len() != 2 || x_axis.iter().any(|label| label.trim().is_empty()) {
                    return Err(format!(
                        "slides[{i}].x_axis: needs exactly 2 non-empty labels `[low, high]`"
                    ));
                }
                if y_axis.len() != 2 || y_axis.iter().any(|label| label.trim().is_empty()) {
                    return Err(format!(
                        "slides[{i}].y_axis: needs exactly 2 non-empty labels `[low, high]`"
                    ));
                }
                if quadrants.len() != 4 || quadrants.iter().any(|label| label.trim().is_empty()) {
                    return Err(format!(
                        "slides[{i}].quadrants: needs 4 non-empty labels `[top-left, top-right, bottom-left, bottom-right]`"
                    ));
                }
                if !(1..=8).contains(&items.len()) {
                    return Err(format!(
                        "slides[{i}].items: a matrix needs 1 to 8 items, found {}",
                        items.len()
                    ));
                }
                for (k, item) in items.iter().enumerate() {
                    let at = format!("slides[{i}].items[{k}]");
                    if item.label.trim().is_empty() {
                        return Err(format!("{at}.label: must not be empty"));
                    }
                    if !item.x.is_finite() || !(0.0..=1.0).contains(&item.x) {
                        return Err(format!("{at}.x: must be between 0 and 1, got {}", item.x));
                    }
                    if !item.y.is_finite() || !(0.0..=1.0).contains(&item.y) {
                        return Err(format!("{at}.y: must be between 0 and 1, got {}", item.y));
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

impl PaneFile {
    pub(crate) fn pane_name(&self) -> &'static str {
        match self {
            PaneFile::Code { .. } => "code",
            PaneFile::Bullets { .. } => "bullets",
            PaneFile::Bars { .. } => "bars",
            PaneFile::Line { .. } => "line",
            PaneFile::Table { .. } => "table",
            PaneFile::Mermaid { .. } => "mermaid",
            PaneFile::Image { .. } => "image",
            PaneFile::KpiGrid { .. } => "kpi_grid",
            PaneFile::Stat { .. } => "stat",
            PaneFile::Callout { .. } => "callout",
        }
    }

    pub(crate) fn validate(&self, slide: usize, side: &str) -> Result<(), String> {
        self.validate_at(&format!("slides[{slide}].{side}"))
    }

    pub(crate) fn validate_at(&self, base: &str) -> Result<(), String> {
        let at = |field: &str| format!("{base}.{field}");
        match self {
            PaneFile::Code {
                code, highlight, ..
            } => {
                if code.is_empty() || code.len() > 12 {
                    return Err(format!(
                        "{}: a code pane needs 1 to 12 lines, found {}",
                        at("code"),
                        code.len()
                    ));
                }
                if let Some(k) = code.iter().position(|line| line.contains('\n')) {
                    return Err(format!(
                        "{}[{k}]: one array entry per line; newlines are not allowed",
                        at("code")
                    ));
                }
                if let Some(bad) = highlight
                    .iter()
                    .find(|line| **line == 0 || **line > code.len())
                {
                    return Err(format!(
                        "{}: line {bad} is outside 1..={}",
                        at("highlight"),
                        code.len()
                    ));
                }
                let mut sorted = highlight.clone();
                sorted.sort_unstable();
                if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
                    return Err(format!("{}: line numbers must be unique", at("highlight")));
                }
                Ok(())
            }
            PaneFile::Bullets { items } => {
                if !(1..=4).contains(&items.len()) {
                    return Err(format!(
                        "{}: a bullets pane needs 1 to 4 rows, found {}",
                        at("items"),
                        items.len()
                    ));
                }
                Ok(())
            }
            PaneFile::Bars { items, .. } => {
                if !(2..=6).contains(&items.len()) {
                    return Err(format!(
                        "{}: a bar pane needs 2 to 6 bars, found {}",
                        at("items"),
                        items.len()
                    ));
                }
                if items
                    .iter()
                    .any(|bar| !bar.value.is_finite() || bar.value < 0.0)
                {
                    return Err(format!(
                        "{}: values must be finite and non-negative",
                        at("items")
                    ));
                }
                Ok(())
            }
            PaneFile::Line { labels, series, .. } => {
                if !(1..=6).contains(&labels.len()) {
                    return Err(format!(
                        "{}: a line pane needs 1 to 6 labels, found {}",
                        at("labels"),
                        labels.len()
                    ));
                }
                if !(1..=2).contains(&series.len()) {
                    return Err(format!(
                        "{}: a line pane needs 1 to 2 series, found {}",
                        at("series"),
                        series.len()
                    ));
                }
                for (k, line) in series.iter().enumerate() {
                    if line.values.len() != labels.len() {
                        return Err(format!(
                            "{}[{k}]: {} values for {} labels",
                            at("series"),
                            line.values.len(),
                            labels.len()
                        ));
                    }
                    if line
                        .values
                        .iter()
                        .any(|value| !value.is_finite() || *value < 0.0)
                    {
                        return Err(format!(
                            "{}[{k}]: values must be finite and non-negative",
                            at("series")
                        ));
                    }
                }
                Ok(())
            }
            PaneFile::Table { headers, rows } => {
                if !(2..=3).contains(&headers.len()) {
                    return Err(format!(
                        "{}: a table pane needs 2 to 3 columns, found {}",
                        at("headers"),
                        headers.len()
                    ));
                }
                if !(1..=4).contains(&rows.len()) {
                    return Err(format!(
                        "{}: a table pane needs 1 to 4 rows, found {}",
                        at("rows"),
                        rows.len()
                    ));
                }
                if let Some(k) = rows.iter().position(|row| row.len() != headers.len()) {
                    return Err(format!(
                        "{}[{k}]: {} cells for {} columns",
                        at("rows"),
                        rows[k].len(),
                        headers.len()
                    ));
                }
                Ok(())
            }
            PaneFile::Mermaid { source } => {
                if source.trim().is_empty() {
                    return Err(format!("{}: must not be empty", at("source")));
                }
                validate_mermaid_source(source).map_err(|e| format!("{}: {e}", at("source")))
            }
            PaneFile::Image { asset, alt, .. } => {
                crate::asset::validate_path(asset).map_err(|e| format!("{}: {e}", at("asset")))?;
                if alt.trim().is_empty() {
                    return Err(format!("{}: must describe the image", at("alt")));
                }
                Ok(())
            }
            PaneFile::KpiGrid { items } => {
                if !(1..=2).contains(&items.len()) {
                    return Err(format!(
                        "{}: a kpi pane needs 1 to 2 cards, found {}",
                        at("items"),
                        items.len()
                    ));
                }
                Ok(())
            }
            PaneFile::Stat {
                value,
                label,
                trend,
            } => {
                if value.trim().is_empty() || label.trim().is_empty() {
                    return Err(format!("{base}: a stat needs a `value` and `label`"));
                }
                if !trend.is_empty() && !(2..=24).contains(&trend.len()) {
                    return Err(format!("{}: needs 2 to 24 values", at("trend")));
                }
                if trend.iter().any(|v| !v.is_finite() || *v < 0.0) {
                    return Err(format!(
                        "{}: values must be finite and non-negative",
                        at("trend")
                    ));
                }
                Ok(())
            }
            PaneFile::Callout {
                icon, title, body, ..
            } => {
                if title.trim().is_empty() {
                    return Err(format!("{}: must not be empty", at("title")));
                }
                if body.trim().is_empty() {
                    return Err(format!("{}: must not be empty", at("body")));
                }
                if !icon.is_empty() {
                    crate::icons::validate(icon).map_err(|e| format!("{}: {e}", at("icon")))?;
                }
                Ok(())
            }
        }
    }
}
