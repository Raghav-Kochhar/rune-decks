//! Data slides: line/bars, table, timeline, KPI grid, diagram, stat and flow.

use rune::{Color, El, Shape, col, el, row, text};

use super::*;
use crate::deck::{
    DeltaTone, DiagramDirection, DiagramEdge, DiagramNode, EdgeStyle, H, Milestone,
    MilestoneStatus, NodeShape, NodeTone, W,
};
use crate::theme::{self, Pal};
pub(super) fn series_color(index: usize, pal: &Pal) -> Color {
    theme::series_color(index, pal)
}

/// The next round number at or above `raw`: 1, 2, 5 times a power of ten.
pub(super) fn nice_step(raw: f32) -> f32 {
    if !(raw.is_finite() && raw > 0.0) {
        return 1.0;
    }
    let magnitude = libm::powf(10.0, libm::floorf(libm::log10f(raw)));
    let normalized = raw / magnitude;
    let step = if normalized <= 1.0 {
        1.0
    } else if normalized <= 1.5 {
        1.5
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 2.5 {
        2.5
    } else if normalized <= 3.0 {
        3.0
    } else if normalized <= 4.0 {
        4.0
    } else if normalized <= 5.0 {
        5.0
    } else if normalized <= 6.0 {
        6.0
    } else if normalized <= 8.0 {
        8.0
    } else {
        10.0
    };
    step * magnitude
}

/// Tick labels keep as many decimals as the step needs, so 0.25 never prints as 0.2.
pub(super) fn tick_label(value: f32, step: f32) -> String {
    let step = format!("{step}");
    let decimals = step
        .split_once('.')
        .map(|(_, fraction)| fraction.len().min(3))
        .unwrap_or(0);
    format!("{value:.decimals$}")
}

pub(super) fn dot(center: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    (0..16)
        .map(|i| {
            let angle = i as f32 / 16.0 * std::f32::consts::TAU;
            [
                center[0] + libm::cosf(angle) * radius,
                center[1] + libm::sinf(angle) * radius,
            ]
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn line(
    i: usize,
    kicker_s: &str,
    title: &str,
    unit: &str,
    labels: &[&str],
    series: &[(&str, &[f32])],
    scatter: bool,
    label_endpoints: bool,
    note: &str,
    pal: &Pal,
) -> El {
    let max = series
        .iter()
        .flat_map(|(_, values)| values.iter())
        .fold(0.0f32, |a, b| a.max(*b));
    let step = nice_step(max / theme::LINE_TICKS as f32);
    let top = if max > 0.0 {
        step * theme::LINE_TICKS as f32
    } else {
        1.0
    };
    let plot_w = theme::LINE_PLOT_W;
    let plot_h = theme::LINE_PLOT_H;
    // A 5% inner gutter keeps the first and last markers off the plot edges.
    let inset = plot_w * 0.05;
    let usable = plot_w - inset * 2.0;
    let x_at = |k: usize| -> f32 {
        if labels.len() <= 1 {
            plot_w / 2.0
        } else {
            inset + k as f32 / (labels.len() - 1) as f32 * usable
        }
    };

    let mut shape = Shape::new().view_box(plot_w, plot_h);
    for tick in 0..=theme::LINE_TICKS {
        let y = plot_h - tick as f32 / theme::LINE_TICKS as f32 * plot_h;
        if tick == 0 {
            shape = shape.rect(
                [0.0, (y - 0.75).max(0.0), plot_w, 1.5],
                pal.muted.alpha(0.45),
            );
        } else {
            shape = shape.rect([0.0, (y - 0.5).max(0.0), plot_w, 1.0], pal.line);
        }
    }
    for k in 0..labels.len() {
        let x = x_at(k);
        if scatter {
            shape = shape.rect([x - 0.5, 0.0, 1.0, plot_h], pal.line.alpha(0.35));
        }
        // A short tick under the baseline anchors each label to its column.
        shape = shape.rect([x - 0.5, plot_h - 5.0, 1.0, 5.0], pal.muted.alpha(0.35));
    }
    let mut coordinates: Vec<Vec<[f32; 2]>> = Vec::new();
    for (_, values) in series.iter() {
        let points: Vec<[f32; 2]> = values
            .iter()
            .enumerate()
            .map(|(k, value)| {
                let y = plot_h - (value / top).clamp(0.0, 1.0) * plot_h;
                [x_at(k), y]
            })
            .collect();
        coordinates.push(points);
    }
    for (s, points) in coordinates.iter().enumerate() {
        let color = series_color(s, pal);
        if !scatter {
            if series.len() == 1 && points.len() >= 2 {
                let mut area = points.clone();
                area.push([inset + usable, plot_h]);
                area.push([inset, plot_h]);
                shape = shape.fill(area, color.alpha(0.06));
            }
            shape = shape.stroke(points.clone(), 3.0, color);
        }
    }
    for points in &coordinates {
        for point in points {
            shape = shape.fill(dot(*point, 7.0), pal.panel);
        }
    }
    for (s, points) in coordinates.iter().enumerate() {
        let color = series_color(s, pal);
        for point in points {
            shape = shape.fill(dot(*point, 4.2), color);
        }
    }

    let mut legend = row().items_center().gap(18.0);
    for (s, (label, _)) in series.iter().enumerate() {
        legend = legend.child(
            row()
                .items_center()
                .gap(7.0)
                .child(el().size(9.0, 9.0).radius(4.5).fill(series_color(s, pal)))
                .child(text(*label).font(theme::SMALL).color(pal.muted)),
        );
    }

    let mut ticks = col()
        .absolute(theme::LINE_PANEL_PAD, theme::LINE_TOP - 8.0)
        .size(theme::LINE_GUTTER - 10.0, plot_h + 16.0)
        .justify_between()
        .items_end();
    for tick in (0..=theme::LINE_TICKS).rev() {
        ticks = ticks.child(
            text(tick_label(step * tick as f32, step))
                .font(theme::NUM)
                .color(pal.dim),
        );
    }

    let line_shape_key = format!("s{i}-line-shape");
    crate::pdf_vector::note_shape(&line_shape_key, &shape);
    let mut panel = shadowed(el())
        .w_full()
        .h(theme::LINE_PANEL_H)
        .radius(12.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(12.0)
        .child(
            row()
                .absolute(theme::LINE_PANEL_PAD, 14.0)
                .w(theme::CONTENT_W - theme::LINE_PANEL_PAD * 2.0)
                .justify_between()
                .items_center()
                .child(legend)
                .child(text(unit).font(theme::SMALL).color(pal.dim)),
        )
        .child(ticks)
        .child(
            el().absolute(theme::LINE_PANEL_PAD + theme::LINE_GUTTER, theme::LINE_TOP)
                .size(plot_w, plot_h)
                .key(line_shape_key)
                .shape(shape),
        );
    for (k, label) in labels.iter().enumerate() {
        let point_x = x_at(k);
        panel = panel.child(
            row()
                .absolute(
                    theme::LINE_PANEL_PAD + theme::LINE_GUTTER + point_x - 44.0,
                    theme::LINE_TOP + plot_h + 8.0,
                )
                .w(88.0)
                .justify_center()
                .child(text(*label).font(theme::SMALL).color(pal.dim)),
        );
    }
    if label_endpoints {
        for (s, points) in coordinates.iter().enumerate() {
            if let (Some(last), Some((_, values))) = (points.last(), series.get(s)) {
                if let Some(value) = values.last() {
                    let label = if unit.is_empty() {
                        format_number(*value)
                    } else {
                        format!("{}{unit}", format_number(*value))
                    };
                    panel = panel.child(
                        text(label)
                            .font(theme::SMALL)
                            .color(series_color(s, pal))
                            .absolute(
                                theme::LINE_PANEL_PAD + theme::LINE_GUTTER + last[0] + 8.0,
                                theme::LINE_TOP + last[1] - 9.0,
                            ),
                    );
                }
            }
        }
    }

    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(12.0))
        .child(panel)
        .child(el().h(12.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn timeline(
    i: usize,
    kicker_s: &str,
    title: &str,
    items: &[Milestone],
    note: &str,
    pal: &Pal,
) -> El {
    let n = items.len();
    let col_w = theme::CONTENT_W / n as f32;
    let rail_y = 118.0f32;
    let area_h = 300.0f32;
    let first_x = col_w / 2.0;
    let last_x = (n as f32 - 0.5) * col_w;
    let mut shape = Shape::new().view_box(theme::CONTENT_W, area_h);
    shape = shape.stroke(vec![[first_x, rail_y], [last_x, rail_y]], 2.0, pal.line);
    let progress_end = if let Some(k) = items
        .iter()
        .position(|item| item.status == MilestoneStatus::Active)
    {
        (k as f32 + 0.5) * col_w
    } else {
        let done = items
            .iter()
            .filter(|item| item.status == MilestoneStatus::Done)
            .count();
        if done > 0 {
            (done as f32 - 0.5) * col_w
        } else {
            first_x
        }
    };
    if progress_end > first_x {
        shape = shape.stroke(
            vec![[first_x, rail_y], [progress_end, rail_y]],
            3.0,
            pal.accent,
        );
    }
    for (k, item) in items.iter().enumerate() {
        let x = (k as f32 + 0.5) * col_w;
        match item.status {
            MilestoneStatus::Done => {
                shape = shape.fill(dot([x, rail_y], 7.5), pal.accent);
            }
            MilestoneStatus::Active => {
                shape = shape
                    .fill(dot([x, rail_y], 13.0), pal.accent.alpha(0.20))
                    .fill(dot([x, rail_y], 8.0), pal.accent)
                    .fill(dot([x, rail_y], 3.2), pal.panel);
            }
            MilestoneStatus::Planned => {
                shape = shape
                    .fill(dot([x, rail_y], 8.0), pal.line)
                    .fill(dot([x, rail_y], 5.5), pal.panel);
            }
        }
    }
    let timeline_shape_key = format!("s{i}-timeline-shape");
    crate::pdf_vector::note_shape(&timeline_shape_key, &shape);
    let mut area = el().w_full().h(area_h).child(
        el().absolute(0.0, 0.0)
            .size(theme::CONTENT_W, area_h)
            .key(timeline_shape_key)
            .shape(shape),
    );
    for (k, item) in items.iter().enumerate() {
        let x = (k as f32 + 0.5) * col_w;
        let status_color = match item.status {
            MilestoneStatus::Done | MilestoneStatus::Active => pal.accent,
            MilestoneStatus::Planned => pal.dim,
        };
        let title_lines = ((item.title.chars().count() as f32 * 0.56 * theme::ITEM.size)
            / (col_w - 16.0))
            .ceil()
            .max(1.0);
        let detail_y = 150.0 + title_lines * theme::ITEM.line_height + 9.0;
        area = area
            .child(
                row()
                    .absolute(x - 90.0, 60.0)
                    .w(180.0)
                    .justify_center()
                    .child(text(item.date).font(theme::NUM).color(status_color)),
            )
            .child(
                row()
                    .absolute(k as f32 * col_w + 8.0, 150.0)
                    .w(col_w - 16.0)
                    .justify_center()
                    .child(text(item.title).font(theme::ITEM).color(pal.text).wrap()),
            )
            .child(
                row()
                    .absolute(k as f32 * col_w + 8.0, detail_y)
                    .w(col_w - 16.0)
                    .justify_center()
                    .child(text(item.detail).font(theme::SMALL).color(pal.muted).wrap()),
            );
    }
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(24.0))
        .child(area)
        .child(el().h(18.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn tone_color(tone: DeltaTone, pal: &Pal) -> Color {
    match tone {
        DeltaTone::Good => pal.good,
        DeltaTone::Bad => pal.bad,
        DeltaTone::Accent => pal.accent,
        DeltaTone::Neutral => pal.muted,
    }
}

pub(super) fn mini_spark(
    values: &[f32],
    width: f32,
    height: f32,
    color: Color,
    background: Color,
) -> Shape {
    let min = values.iter().fold(f32::INFINITY, |a, b| a.min(*b));
    let max = values.iter().fold(f32::NEG_INFINITY, |a, b| a.max(*b));
    let span = max - min;
    let pad = if span > 0.0 {
        span * 0.12
    } else if max > 0.0 {
        max * 0.2
    } else {
        1.0
    };
    let low = min - pad;
    let high = max + pad;
    let range = (high - low).max(0.000_001);
    let points: Vec<[f32; 2]> = values
        .iter()
        .enumerate()
        .map(|(n, value)| {
            let x = if values.len() <= 1 {
                width / 2.0
            } else {
                n as f32 / (values.len() - 1) as f32 * width
            };
            let y = height - ((value - low) / range).clamp(0.0, 1.0) * height;
            [x, y]
        })
        .collect();
    let mut shape = Shape::new().view_box(width, height);
    if points.len() >= 2 {
        let mut area = points.clone();
        area.push([points[points.len() - 1][0], height]);
        area.push([points[0][0], height]);
        shape = shape.fill(area, color.alpha(0.10));
    }
    shape = shape.stroke(points.clone(), 2.2, color);
    if let Some(last) = points.last() {
        shape = shape
            .fill(dot(*last, 5.0), background)
            .fill(dot(*last, 3.2), color);
    }
    shape
}

pub(super) fn kpi_grid(
    i: usize,
    kicker_s: &str,
    title: &str,
    items: &[crate::deck::Kpi],
    note: &str,
    pal: &Pal,
) -> El {
    let n = items.len();
    let cols = if n == 4 { 2 } else { n };
    let rows = if n == 4 { 2 } else { 1 };
    let card_w = (theme::CONTENT_W - (cols as f32 - 1.0) * 16.0) / cols as f32;
    let card_h = if n == 4 {
        190.0
    } else if items.iter().any(|item| !item.trend.is_empty()) {
        190.0
    } else {
        140.0
    };
    let mut grid = col().w_full().gap(16.0);
    for r in 0..rows {
        let mut row_el = row().w_full().gap(16.0);
        let start = r * cols;
        let end = (start + cols).min(n);
        for (offset, item) in items[start..end].iter().enumerate() {
            let accent = tone_color(item.tone, pal);
            let mut headline = row().items_center().gap(10.0);
            if !item.icon.is_empty() {
                headline = headline.child(crate::icons::icon(&item.icon, 20.0, accent));
            }
            headline = headline.child(
                text(item.value)
                    .font(pal.display_font(theme::KPI_VALUE))
                    .color(pal.text)
                    .font_features([(*b"tnum", 1u16)]),
            );
            if !item.delta.is_empty() {
                headline = headline.child(
                    row()
                        .px(8.0)
                        .h(22.0)
                        .radius(11.0)
                        .fill(accent.alpha(0.14))
                        .items_center()
                        .child(text(item.delta).font(theme::SMALL).color(accent)),
                );
            }
            let mut card = shadowed(col())
                .w(card_w)
                .h(card_h)
                .padding(20.0)
                .radius(14.0)
                .fill(pal.panel)
                .border(1.0, pal.line)
                .justify_center()
                .gap(4.0)
                .child(headline)
                .child(text(item.label).font(theme::BODY).color(pal.muted).wrap());
            if !item.trend.is_empty() {
                let shape = mini_spark(&item.trend, card_w - 40.0, 26.0, accent, pal.panel);
                let spark_key = format!("s{i}-kpi-spark-{}", start + offset);
                crate::pdf_vector::note_shape(&spark_key, &shape);
                card = card.child(el().w(card_w - 40.0).h(26.0).shape(shape).key(spark_key));
            }
            row_el = row_el.child(card);
        }
        grid = grid.child(row_el);
    }
    let mut stack = content(i);
    if rows == 1 {
        stack = stack.justify_center();
    }
    stack
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(24.0))
        .child(grid)
        .child(el().h(20.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn arrow_head(shape: Shape, tip: [f32; 2], unit: [f32; 2], color: Color) -> Shape {
    let perp = [-unit[1], unit[0]];
    let base = [tip[0] - unit[0] * 8.0, tip[1] - unit[1] * 8.0];
    shape.fill(
        vec![
            tip,
            [base[0] + perp[0] * 4.5, base[1] + perp[1] * 4.5],
            [base[0] - perp[0] * 4.5, base[1] - perp[1] * 4.5],
        ],
        color,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn diagram(
    i: usize,
    kicker_s: &str,
    title: &str,
    direction: DiagramDirection,
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    note: &str,
    pal: &Pal,
) -> El {
    let (ranks, positions) = crate::deck::diagram_layout(nodes, edges);
    let max_within = positions.iter().map(|(_, row)| *row).max().unwrap_or(0) + 1;
    let (grid_cols, grid_rows) = if direction == DiagramDirection::Tb {
        (max_within, ranks)
    } else {
        (ranks, max_within)
    };
    let avail_w =
        theme::CONTENT_W - 24.0 - theme::DIAGRAM_GAP_X * (grid_cols as f32 - 1.0).max(0.0);
    let node_w = (avail_w / grid_cols as f32).min(theme::DIAGRAM_NODE_MAX_W);
    let avail_h =
        theme::DIAGRAM_H - 20.0 - theme::DIAGRAM_GAP_Y * (grid_rows as f32 - 1.0).max(0.0);
    let node_h =
        (avail_h / grid_rows as f32).clamp(theme::DIAGRAM_NODE_MIN_H, theme::DIAGRAM_NODE_MAX_H);
    let grid_w = grid_cols as f32 * node_w + (grid_cols as f32 - 1.0) * theme::DIAGRAM_GAP_X;
    let grid_h = grid_rows as f32 * node_h + (grid_rows as f32 - 1.0) * theme::DIAGRAM_GAP_Y;
    let off_x = (theme::CONTENT_W - grid_w) / 2.0;
    let off_y = (theme::DIAGRAM_H - grid_h) / 2.0;
    let rects: Vec<[f32; 4]> = (0..nodes.len())
        .map(|k| {
            let (col, row) = if direction == DiagramDirection::Tb {
                (positions[k].1, positions[k].0)
            } else {
                positions[k]
            };
            [
                off_x + col as f32 * (node_w + theme::DIAGRAM_GAP_X),
                off_y + row as f32 * (node_h + theme::DIAGRAM_GAP_Y),
                node_w,
                node_h,
            ]
        })
        .collect();

    let mut shape = Shape::new().view_box(theme::CONTENT_W, theme::DIAGRAM_H);
    let mut edge_labels: Vec<(usize, f32, f32, String)> = Vec::new();
    for (k, edge) in edges.iter().enumerate() {
        let Some(fi) = nodes.iter().position(|node| node.id == edge.from) else {
            continue;
        };
        let Some(ti) = nodes.iter().position(|node| node.id == edge.to) else {
            continue;
        };
        let ra = rects[fi];
        let rb = rects[ti];
        let ca = [ra[0] + ra[2] / 2.0, ra[1] + ra[3] / 2.0];
        let cb = [rb[0] + rb[2] / 2.0, rb[1] + rb[3] / 2.0];
        let (start, end) = if (cb[0] - ca[0]).abs() >= (cb[1] - ca[1]).abs() {
            if cb[0] >= ca[0] {
                ([ra[0] + ra[2], ca[1]], [rb[0], cb[1]])
            } else {
                ([ra[0], ca[1]], [rb[0] + rb[2], cb[1]])
            }
        } else if cb[1] >= ca[1] {
            ([ca[0], ra[1] + ra[3]], [cb[0], rb[1]])
        } else {
            ([ca[0], ra[1]], [cb[0], rb[1] + rb[3]])
        };
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let unit = [dx / len, dy / len];
        let line_end = [end[0] - unit[0] * 8.0, end[1] - unit[1] * 8.0];
        let line_start = if edge.bidirectional {
            [start[0] + unit[0] * 8.0, start[1] + unit[1] * 8.0]
        } else {
            start
        };
        let color = pal.muted;
        if edge.style == EdgeStyle::Dashed {
            let total = len - 8.0;
            let mut t = 0.0;
            while t < total {
                let t_end = (t + 6.0).min(total);
                shape = shape.stroke(
                    vec![
                        [line_start[0] + unit[0] * t, line_start[1] + unit[1] * t],
                        [
                            line_start[0] + unit[0] * t_end,
                            line_start[1] + unit[1] * t_end,
                        ],
                    ],
                    1.8,
                    color,
                );
                t += 10.0;
            }
        } else {
            shape = shape.stroke(vec![line_start, line_end], 1.8, color);
        }
        shape = arrow_head(shape, end, unit, color);
        if edge.bidirectional {
            shape = arrow_head(shape, start, [-unit[0], -unit[1]], color);
        }
        if !edge.label.is_empty() {
            edge_labels.push((
                k,
                (start[0] + end[0]) / 2.0,
                (start[1] + end[1]) / 2.0,
                edge.label.to_string(),
            ));
        }
    }

    let diagram_shape_key = format!("s{i}-diagram-shape");
    crate::pdf_vector::note_shape(&diagram_shape_key, &shape);
    let mut area = el()
        .key(format!("s{i}-diagram"))
        .w_full()
        .h(theme::DIAGRAM_H)
        .child(
            el().absolute(0.0, 0.0)
                .size(theme::CONTENT_W, theme::DIAGRAM_H)
                .key(diagram_shape_key)
                .shape(shape),
        );
    for (k, mx, my, label) in edge_labels {
        area = area.child(
            row()
                .absolute(mx - 44.0, my - 27.0)
                .w(88.0)
                .justify_center()
                .child(
                    row()
                        .h(20.0)
                        .px(4.0)
                        .radius(4.0)
                        .fill(pal.bg)
                        .items_center()
                        .child(text(label).font(theme::MONO_SMALL).color(pal.muted)),
                )
                .key(format!("s{i}-edge-{k}")),
        );
    }
    for (k, node) in nodes.iter().enumerate() {
        let r = rects[k];
        let (fill, border) = match node.tone {
            NodeTone::Neutral => (pal.panel, pal.line),
            NodeTone::Accent => (pal.accent.alpha(0.12), pal.accent),
            NodeTone::Good => (pal.good.alpha(0.10), pal.good),
            NodeTone::Bad => (pal.bad.alpha(0.10), pal.bad),
        };
        let radius = match node.shape {
            NodeShape::Pill => node_h / 2.0,
            NodeShape::Cylinder => 16.0,
            NodeShape::Box => 12.0,
        };
        let mut card = shadowed(col())
            .absolute(r[0], r[1])
            .w(r[2])
            .h(r[3])
            .justify_center()
            .items_center()
            .radius(radius)
            .fill(fill)
            .border(1.0, border);
        if node.shape == NodeShape::Cylinder {
            card = card.border_sides([3.0, 1.0, 1.0, 1.0], border);
        }
        card = card
            .child(text(node.label).font(theme::ITEM).color(pal.text))
            .key(format!("s{i}-node-{}", node.id));
        if !node.sublabel.is_empty() {
            card = card.child(
                text(node.sublabel)
                    .font(theme::SMALL)
                    .color(pal.muted)
                    .mt(2.0),
            );
        }
        area = area.child(card);
    }

    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(16.0))
        .child(area)
        .child(el().h(16.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn chart_frame(
    i: usize,
    kicker_s: &str,
    title: &str,
    note: &str,
    pal: &Pal,
    chart: El,
) -> El {
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(12.0))
        .child(chart)
        .child(el().h(12.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn bars(
    i: usize,
    kicker_s: &str,
    title: &str,
    unit: &str,
    items: &[(&str, f32)],
    note: &str,
    pal: &Pal,
) -> El {
    let max = items.iter().map(|(_, value)| *value).fold(0.0f32, f32::max);
    let scale = if max > 0.0 { 1.0 / max } else { 0.0 };
    let mut rows = col().w_full().gap(10.0);
    for (label, value) in items {
        let fraction = (value * scale).clamp(0.0, 1.0);
        let bar = el()
            .h(18.0)
            .w((theme::BAR_TRACK_W * fraction).max(2.0))
            .radius(9.0)
            .fill(pal.accent);
        rows = rows.child(
            row()
                .w_full()
                .h(theme::BAR_ROW_H)
                .items_center()
                .gap(16.0)
                .child(
                    text(*label)
                        .font(theme::BODY)
                        .color(pal.text)
                        .w(theme::BAR_LABEL_W),
                )
                .child(
                    col()
                        .w(theme::BAR_TRACK_W)
                        .h(18.0)
                        .radius(9.0)
                        .fill(pal.panel)
                        .justify_center()
                        .child(bar),
                )
                .child(
                    text(format!("{value:.0}{unit}"))
                        .font(theme::NUM)
                        .color(pal.muted)
                        .w(theme::BAR_VALUE_W),
                ),
        );
    }
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(28.0))
        .child(rows)
        .child(el().h(20.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn is_numeric_cell(cell: &str) -> bool {
    let text_s = cell.trim();
    let text_s = text_s.strip_prefix(['$', '€', '£']).unwrap_or(text_s);
    if text_s.is_empty() {
        return false;
    }
    let mut seen_digit = false;
    let mut end = text_s.len();
    for (i, ch) in text_s.char_indices() {
        if ch.is_ascii_digit() {
            seen_digit = true;
            continue;
        }
        if matches!(ch, '.' | ',' | '%' | '+' | '-') {
            continue;
        }
        end = i;
        break;
    }
    if !seen_digit {
        return false;
    }
    let prefix = text_s[..end].trim().trim_end_matches('%').trim();
    if prefix.replace(',', "").parse::<f64>().is_err() {
        return false;
    }
    let rest = text_s[end..].trim();
    rest.chars()
        .all(|c| c.is_ascii_alphabetic() || c.is_whitespace() || matches!(c, '/' | '°' | '×' | '%'))
}

pub(super) fn table(
    i: usize,
    kicker_s: &str,
    title: &str,
    headers: &[&str],
    rows: &[&[&str]],
    note: &str,
    pal: &Pal,
) -> El {
    let widths = crate::deck::table_column_widths(title, headers, rows);
    let numeric: Vec<bool> = (0..headers.len())
        .map(|column| {
            rows.iter()
                .all(|row| row.get(column).is_some_and(|cell| is_numeric_cell(cell)))
        })
        .collect();
    let card_w: f32 = widths.iter().sum();
    let mut body = shadowed(col())
        .w(card_w)
        .radius(12.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(12.0);
    let mut header_row = row().w_full().h(44.0);
    for (column, header) in headers.iter().enumerate() {
        header_row = header_row.child(table_cell(
            &header.to_uppercase(),
            true,
            pal,
            widths[column],
            numeric[column],
        ));
    }
    body = body.child(header_row);
    for row_data in rows {
        body = body.child(el().w_full().h(1.0).fill(pal.line));
        let mut row_el = row().w_full().h(44.0);
        for (column, cell) in row_data.iter().enumerate() {
            row_el = row_el.child(table_cell(
                cell,
                false,
                pal,
                widths[column],
                numeric[column],
            ));
        }
        body = body.child(row_el);
    }
    let mut stack = content(i);
    if rows.len() <= 4 {
        stack = stack.justify_center();
    }
    stack
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(24.0))
        .child(body)
        .child(el().h(20.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn table_cell(text_s: &str, header: bool, pal: &Pal, width: f32, right: bool) -> El {
    let mut cell = row().w(width).px(16.0).items_center();
    if right {
        cell = cell.justify_end();
    }
    let mut label = text(text_s)
        .font(if header {
            theme::TABLE_HEAD
        } else {
            theme::BODY
        })
        .color(if header { pal.muted } else { pal.text })
        .wrap();
    if right {
        label = label.font_features([(*b"tnum", 1u16)]);
    }
    cell.child(label)
}

pub(super) fn format_number(value: f32) -> String {
    if (value - value.round()).abs() < 0.05 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

pub(super) fn stat(i: usize, value: &str, label: &str, note: &str, trend: &[f32], pal: &Pal) -> El {
    let mut body = content(i).items_start().justify_center().child(
        text(value)
            .font(pal.display_font(theme::STAT))
            .color(pal.text)
            .font_features([(*b"tnum", 1u16)]),
    );
    if !trend.is_empty() {
        let min = trend.iter().fold(f32::INFINITY, |a, b| a.min(*b));
        let max = trend.iter().fold(f32::NEG_INFINITY, |a, b| a.max(*b));
        let span = max - min;
        let pad = if span > 0.0 {
            span * 0.1
        } else if max > 0.0 {
            max * 0.2
        } else {
            1.0
        };
        let low = min - pad;
        let high = max + pad;
        let range = (high - low).max(0.000_001);
        let points: Vec<[f32; 2]> = trend
            .iter()
            .enumerate()
            .map(|(n, value)| {
                let x = if trend.len() <= 1 {
                    theme::SPARK_W / 2.0
                } else {
                    n as f32 / (trend.len() - 1) as f32 * theme::SPARK_W
                };
                let y = theme::SPARK_H - ((value - low) / range).clamp(0.0, 1.0) * theme::SPARK_H;
                [x, y]
            })
            .collect();
        let mut shape = Shape::new().view_box(theme::SPARK_W, theme::SPARK_H);
        if points.len() >= 2 {
            let mut area = points.clone();
            area.push([points[points.len() - 1][0], theme::SPARK_H]);
            area.push([points[0][0], theme::SPARK_H]);
            shape = shape.fill(area, pal.accent.alpha(0.08));
        }
        shape = shape.stroke(points.clone(), 2.5, pal.accent);
        if let Some(last) = points.last() {
            shape = shape
                .fill(dot(*last, 6.5), pal.panel)
                .fill(dot(*last, 4.0), pal.accent);
        }
        let last_value = trend.last().copied().unwrap_or(0.0);
        body = body
            .child(el().h(10.0))
            .child(
                row()
                    .items_end()
                    .gap(10.0)
                    .child({
                        let spark_key = format!("s{i}-spark");
                        crate::pdf_vector::note_shape(&spark_key, &shape);
                        el().w(theme::SPARK_W)
                            .h(theme::SPARK_H)
                            .shape(shape)
                            .key(spark_key)
                    })
                    .child(
                        text(format_number(last_value))
                            .font(theme::NUM)
                            .color(pal.muted)
                            .pb(2.0),
                    ),
            )
            .child(el().h(18.0));
    } else {
        body = body
            .child(el().h(10.0))
            .child(el().w(72.0).h(3.0).fill(pal.accent))
            .child(el().h(26.0));
    }
    el().size(W, H).child(
        body.child(
            text(label)
                .font(pal.display_font(theme::H2))
                .color(pal.text)
                .wrap()
                .max_w(760.0),
        )
        .child(el().h(14.0))
        .child(
            rich_text(note, theme::BODY, pal.muted, pal)
                .wrap()
                .max_w(720.0),
        ),
    )
}

pub(super) fn flow(
    i: usize,
    kicker_s: &str,
    title: &str,
    steps: &[(&str, &str)],
    note: &str,
    pal: &Pal,
) -> El {
    let mut row_el = row().w_full().items_center().gap(theme::FLOW_GAP);
    for (i, (name, desc)) in steps.iter().enumerate() {
        if i > 0 {
            row_el = row_el.child(text(">").font(theme::MONO_SMALL).color(pal.dim));
        }
        row_el = row_el.child(
            col()
                .w(theme::FLOW_CARD_W)
                .h(theme::FLOW_CARD_H)
                .justify_center()
                .fill(pal.panel)
                .border(1.0, pal.line)
                .radius(14.0)
                .padding(20.0)
                .gap(4.0)
                .child(
                    text(format!("{:02}", i + 1))
                        .font(theme::NUM)
                        .color(pal.accent),
                )
                .child(
                    text(*name)
                        .font(pal.display_font(theme::H2))
                        .color(pal.text),
                )
                .child(text(*desc).font(theme::SMALL).color(pal.muted)),
        );
    }
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(40.0))
        .child(row_el)
        .child(el().h(32.0))
        .child(
            rich_text(note, theme::BODY, pal.muted, pal)
                .wrap()
                .max_w(900.0),
        )
}
