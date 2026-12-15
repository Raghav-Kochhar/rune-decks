//! Deterministic vector charts rendered with Rune shapes and text.
//!
//! Each renderer returns a self-contained panel of `CONTENT_W` x 360 points that sits directly
//! under a slide title, matching the line chart's card, axes and type tokens.

use rune::{Color, El, Shape, col, el, row, text};

use crate::theme::{self, Pal};

const CHART_H: f32 = 360.0;
const PANEL_PAD: f32 = 20.0;
const GUTTER: f32 = 56.0;
const PLOT_TOP: f32 = 44.0;
const PLOT_BOTTOM: f32 = 28.0;
const PLOT_W: f32 = theme::CONTENT_W - PANEL_PAD * 2.0 - GUTTER;
const PLOT_H: f32 = CHART_H - PLOT_TOP - PLOT_BOTTOM;
const TICKS: usize = 5;
const X_LABEL_W: f32 = 88.0;
/// Stacked bars put a total label above the tallest bar, so their plot starts lower.
const STACK_TOP: f32 = 56.0;
const DONUT_SLICES: usize = 6;
const STACK_SERIES: usize = 4;
const STACK_LABELS: usize = 8;
const HEAT_ROWS: usize = 8;
const HEAT_COLS: usize = 8;
const HEAT_ROW_LABEL_W: f32 = 168.0;
const HEAT_COL_LABEL_H: f32 = 28.0;

// --- Shared helpers (local copies of the private render helpers, plus axis plumbing) ---------------

fn shadowed(node: El) -> El {
    node.shadow(2.0, 12.0, rune::hex("#000000").expect("black").alpha(0.05))
}

fn panel(pal: &Pal) -> El {
    shadowed(el())
        .w(theme::CONTENT_W)
        .h(CHART_H)
        .radius(12.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(12.0)
}

fn series_color(index: usize, pal: &Pal) -> Color {
    crate::theme::series_color(index, pal)
}

fn dot(center: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    (0..16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::TAU;
            [
                center[0] + libm::cosf(a) * radius,
                center[1] + libm::sinf(a) * radius,
            ]
        })
        .collect()
}

/// The next round number at or above `raw`: 1, 1.5, 2, 2.5, 3, 4, 5, 6, 8 times a power of ten.
fn nice_step(raw: f32) -> f32 {
    if !(raw.is_finite() && raw > 0.0) {
        return 1.0;
    }
    let magnitude = libm::powf(10.0, libm::floorf(libm::log10f(raw)));
    let normalized = raw / magnitude;
    [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0]
        .into_iter()
        .find(|s| normalized <= *s)
        .unwrap_or(10.0)
        * magnitude
}

/// Round `max` up to an axis top that splits into `TICKS` even steps (`1.0` when `max <= 0`).
fn nice_top(max: f32) -> f32 {
    if !(max.is_finite() && max > 0.0) {
        return 1.0;
    }
    (nice_step(max / TICKS as f32) * TICKS as f32).max(max)
}

/// Tick labels keep as many decimals as the step needs, so 0.25 never prints as 0.2.
fn tick_label(value: f32, step: f32) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    if step.abs() < 0.0005 || step.abs() >= 1_000_000.0 {
        return format!("{value:.1e}");
    }
    let step = format!("{step}");
    let decimals = step
        .split_once('.')
        .map(|(_, f)| f.len().min(4))
        .unwrap_or(0);
    format!("{value:.decimals$}")
}

fn format_number(value: f32) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    if (value - value.round()).abs() < 0.05 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// Evenly spaced tick values from `bottom` to `top` inclusive.
fn ticks_between(bottom: f32, top: f32, step: f32) -> Vec<f32> {
    let n = if step > 0.0 {
        ((top - bottom) / step).round().max(1.0) as usize
    } else {
        TICKS
    };
    (0..=n).map(|k| bottom + step * k as f32).collect()
}

/// Horizontal gridlines: zero is a stronger baseline, other levels are hairlines.
fn h_grid(
    mut shape: Shape,
    plot_w: f32,
    plot_h: f32,
    values: &[f32],
    bottom: f32,
    top: f32,
    pal: &Pal,
) -> Shape {
    let span = top - bottom;
    let span = if span > 0.0 { span } else { 1.0 };
    for value in values {
        let y = plot_h - ((value - bottom) / span).clamp(0.0, 1.0) * plot_h;
        shape = if *value == 0.0 {
            shape.rect(
                [0.0, (y - 0.75).max(0.0), plot_w, 1.5],
                pal.muted.alpha(0.45),
            )
        } else {
            shape.rect([0.0, (y - 0.5).max(0.0), plot_w, 1.0], pal.line)
        };
    }
    shape
}

/// The value-axis gutter; `labels` run bottom-to-top and are laid out top-to-bottom.
fn axis_ticks(labels: &[String], top: f32, height: f32, pal: &Pal) -> El {
    let mut ticks = col()
        .absolute(PANEL_PAD, top)
        .w(GUTTER - 10.0)
        .h(height)
        .justify_between()
        .items_end();
    for label in labels.iter().rev() {
        ticks = ticks.child(text(label.as_str()).font(theme::NUM).color(pal.dim));
    }
    ticks
}

fn legend(names: &[&str], pal: &Pal) -> El {
    let mut strip = row().items_center().gap(18.0);
    for (s, name) in names.iter().enumerate() {
        strip = strip.child(
            row()
                .items_center()
                .gap(7.0)
                .child(el().size(9.0, 9.0).radius(4.5).fill(series_color(s, pal)))
                .child(text(*name).font(theme::SMALL).color(pal.muted)),
        );
    }
    strip
}

/// A centered x-axis label under `center_x` (plot coordinates).
fn x_label(label: &str, center_x: f32, width: f32, y: f32, pal: &Pal) -> El {
    row()
        .absolute(PANEL_PAD + GUTTER + center_x - width / 2.0, y)
        .w(width)
        .justify_center()
        .child(text(label).font(theme::SMALL).color(pal.dim))
}

fn bar_width(band: f32) -> f32 {
    (band * 0.56).clamp(8.0, 64.0)
}

// --- 1. Donut ----------------------------------------------------------------------------------

fn donut_color(index: usize, pal: &Pal) -> Color {
    [pal.accent, pal.good, pal.bad, pal.muted, pal.dim, pal.line][index % DONUT_SLICES]
}

/// Fractions of the whole and the share of the circle each slice sweeps. Non-positive values get
/// zero on both. Positive slices never sweep less than `min_sweep`, borrowed proportionally from
/// the larger slices, so a tiny slice stays visible without changing its reported percentage.
fn donut_fractions(values: &[f32], min_sweep: f32) -> Vec<(f32, f32)> {
    let positive = |v: &f32| v.is_finite() && *v > 0.0;
    let total: f32 = values.iter().filter(|v| positive(v)).copied().sum();
    if !(total > 0.0 && total.is_finite()) {
        return vec![(0.0, 0.0); values.len()];
    }
    let fracs: Vec<f32> = values
        .iter()
        .map(|v| if positive(v) { *v / total } else { 0.0 })
        .collect();
    let mut sweeps = fracs.clone();
    let (mut deficit, mut rest) = (0.0f32, 0.0f32);
    for (frac, sweep) in fracs.iter().zip(sweeps.iter_mut()) {
        if *frac > 0.0 && *frac < min_sweep {
            deficit += min_sweep - *frac;
            *sweep = min_sweep;
        } else if *frac > 0.0 {
            rest += *frac;
        }
    }
    if deficit > 0.0 && rest > 0.0 {
        let scale = ((rest - deficit) / rest).max(0.0);
        for (frac, sweep) in fracs.iter().zip(sweeps.iter_mut()) {
            if *frac >= min_sweep {
                *sweep *= scale;
            }
        }
    }
    let sum: f32 = sweeps.iter().sum();
    if sum > 0.0 {
        for sweep in &mut sweeps {
            *sweep /= sum;
        }
    }
    fracs.into_iter().zip(sweeps).collect()
}

/// Closed annular sector polygon: outer arc forward, inner arc reversed.
fn annulus(center: [f32; 2], r_out: f32, r_in: f32, a0: f32, a1: f32) -> Vec<[f32; 2]> {
    const SEG: usize = 32;
    let at = |i: usize, r: f32| {
        let a = a0 + (a1 - a0) * i as f32 / SEG as f32;
        [center[0] + libm::cosf(a) * r, center[1] + libm::sinf(a) * r]
    };
    (0..=SEG)
        .map(|i| at(i, r_out))
        .chain((0..=SEG).rev().map(|i| at(i, r_in)))
        .collect()
}

/// Ring chart: up to 6 slices, a legend on the right and optional hero copy in the hole.
/// Zero or negative totals render an empty ring in `pal.line`.
pub fn donut(
    i: usize,
    items: &[(&str, f32)],
    center_value: &str,
    center_label: &str,
    pal: &Pal,
) -> El {
    let items = &items[..items.len().min(DONUT_SLICES)];
    let values: Vec<f32> = items.iter().map(|(_, value)| *value).collect();
    let shares = donut_fractions(&values, 0.008);
    let center = [306.0, CHART_H / 2.0];
    let (r_out, r_in) = (124.0, 124.0 * 0.58);
    let (tau, start) = (std::f32::consts::TAU, -std::f32::consts::FRAC_PI_2);

    let mut shape = Shape::new().view_box(theme::CONTENT_W, CHART_H);
    // The track doubles as the empty ring and hides any hairline seam between slices. A full
    // circle polygon can triangulate as a disk, so clear the hole explicitly with the panel fill.
    shape = shape.fill(annulus(center, r_out, r_in, start, start + tau), pal.line);
    shape = shape.fill(dot(center, r_in), pal.panel);
    let (mut angle, mut drawn) = (start, false);
    for (i, (_, sweep)) in shares.iter().enumerate() {
        if *sweep <= 0.0 {
            continue;
        }
        let end = angle + *sweep * tau;
        // Each later slice starts a hair early so it covers the antialiased edge before it.
        let a0 = if drawn { angle - 0.003 } else { angle };
        shape = shape.fill(annulus(center, r_out, r_in, a0, end), donut_color(i, pal));
        angle = end;
        drawn = true;
    }

    let (legend_x, row_h, gap) = (486.0, 32.0, 12.0);
    let legend_w = 420.0;
    let n = items.len();
    let total_h = if n == 0 {
        0.0
    } else {
        n as f32 * row_h + (n as f32 - 1.0) * gap
    };
    let shape_key = format!("s{i}-donut-shape");
    crate::pdf_vector::note_shape(&shape_key, &shape);
    let mut chart = panel(pal).child(
        el().absolute(0.0, 0.0)
            .size(theme::CONTENT_W, CHART_H)
            .key(shape_key)
            .shape(shape),
    );
    if !center_value.is_empty() || !center_label.is_empty() {
        let inner_w = r_in * 2.0 - 16.0;
        let mut hero = col()
            .absolute(center[0] - inner_w / 2.0, center[1] - 34.0)
            .w(inner_w)
            .h(68.0)
            .justify_center()
            .items_center()
            .gap(2.0);
        if !center_value.is_empty() {
            hero = hero.child(
                text(center_value)
                    .font(pal.display_font(theme::H2))
                    .color(pal.text)
                    .font_features([(*b"tnum", 1u16)]),
            );
        }
        if !center_label.is_empty() {
            hero = hero.child(
                text(center_label)
                    .font(theme::SMALL)
                    .color(pal.muted)
                    .wrap()
                    .max_w(inner_w),
            );
        }
        chart = chart.child(hero);
    }
    for (i, (label, _)) in items.iter().enumerate() {
        let top = (CHART_H - total_h) / 2.0 + i as f32 * (row_h + gap);
        let pct = format!("{:.0}%", shares[i].0 * 100.0);
        chart = chart.child(
            row()
                .absolute(legend_x, top)
                .w(legend_w)
                .h(row_h)
                .items_center()
                .gap(12.0)
                .child(el().size(10.0, 10.0).radius(5.0).fill(donut_color(i, pal)))
                .child(text(*label).font(theme::BODY).color(pal.text).grow(1.0))
                .child(
                    text(pct)
                        .font(theme::BODY)
                        .color(pal.muted)
                        .font_features([(*b"tnum", 1u16)]),
                ),
        );
    }
    chart
}

// --- 2. Stacked bars ---------------------------------------------------------------------------

/// Vertical stacked bars, bottom-up in declaration order, with totals above each bar.
/// Uses at most 4 series and 8 labels; short value arrays read as zero, negatives clamp to 0.
pub fn stacked(i: usize, labels: &[&str], series: &[(&str, &[f32])], pal: &Pal) -> El {
    let labels = &labels[..labels.len().min(STACK_LABELS)];
    let series = &series[..series.len().min(STACK_SERIES)];
    let n = labels.len();
    let value_at = |s: usize, k: usize| -> f32 {
        let v = series[s].1.get(k).copied().unwrap_or(0.0);
        if v.is_finite() && v > 0.0 { v } else { 0.0 }
    };
    let totals: Vec<f32> = (0..n)
        .map(|k| (0..series.len()).map(|s| value_at(s, k)).sum())
        .collect();
    let max_total = totals.iter().copied().fold(0.0f32, f32::max);
    let base_top = nice_top(max_total);
    let base_step = base_top / TICKS as f32;
    let top = if max_total > base_top - base_step * 0.4 {
        base_top + base_step
    } else {
        base_top
    };
    let step = top / TICKS as f32;
    let plot_h = CHART_H - STACK_TOP - PLOT_BOTTOM;
    let ticks = ticks_between(0.0, top, step);
    let tick_texts: Vec<String> = ticks.iter().map(|v| tick_label(*v, step)).collect();
    let y_at = |v: f32| plot_h - (v / top).clamp(0.0, 1.0) * plot_h;
    let band = PLOT_W / n.max(1) as f32;
    let bar_w = bar_width(band);
    let mut shape = h_grid(
        Shape::new().view_box(PLOT_W, plot_h),
        PLOT_W,
        plot_h,
        &ticks,
        0.0,
        top,
        pal,
    );
    for k in 0..n {
        let cx = (k as f32 + 0.5) * band;
        shape = shape.rect([cx - 0.5, plot_h - 5.0, 1.0, 5.0], pal.muted.alpha(0.35));
        let mut running = 0.0f32;
        for s in 0..series.len() {
            let value = value_at(s, k);
            if value <= 0.0 {
                continue;
            }
            let y_bottom = y_at(running);
            running += value;
            let y_top = y_at(running);
            if y_bottom > y_top {
                shape = shape.rect(
                    [cx - bar_w / 2.0, y_top, bar_w, y_bottom - y_top],
                    series_color(s, pal),
                );
            }
        }
    }
    let names: Vec<&str> = series.iter().map(|(name, _)| *name).collect();
    let shape_key = format!("s{i}-stacked-shape");
    crate::pdf_vector::note_shape(&shape_key, &shape);
    let mut chart = panel(pal)
        .child(legend(&names, pal).absolute(PANEL_PAD, 14.0))
        .child(axis_ticks(&tick_texts, STACK_TOP - 8.0, plot_h + 16.0, pal))
        .child(
            el().absolute(PANEL_PAD + GUTTER, STACK_TOP)
                .size(PLOT_W, plot_h)
                .key(shape_key)
                .shape(shape),
        );
    for k in 0..n {
        let cx = (k as f32 + 0.5) * band;
        let total_y = STACK_TOP + y_at(totals[k]) - 22.0;
        chart = chart
            .child(
                row()
                    .absolute(PANEL_PAD + GUTTER + cx - 48.0, total_y)
                    .w(96.0)
                    .justify_center()
                    .child(
                        text(format_number(totals[k]))
                            .font(theme::NUM)
                            .color(pal.text),
                    ),
            )
            .child(x_label(labels[k], cx, band, STACK_TOP + plot_h + 8.0, pal));
    }
    chart
}

// --- 3. Area -----------------------------------------------------------------------------------

/// Filled area chart sharing the line chart's axes: 5 ticks, 5% x inset, markers and legend.
pub fn area(i: usize, labels: &[&str], series: &[(&str, &[f32])], pal: &Pal) -> El {
    let n = labels.len();
    let max = series
        .iter()
        .flat_map(|(_, vs)| vs.iter().take(n))
        .filter(|v| v.is_finite())
        .fold(0.0f32, |a, b| a.max(*b));
    let top = nice_top(max);
    let step = top / TICKS as f32;
    let ticks = ticks_between(0.0, top, step);
    let tick_texts: Vec<String> = ticks.iter().map(|v| tick_label(*v, step)).collect();
    // A 5% inner gutter keeps the first and last markers off the plot edges.
    let inset = PLOT_W * 0.05;
    let usable = PLOT_W - inset * 2.0;
    let x_at = |k: usize| -> f32 {
        if n <= 1 {
            PLOT_W / 2.0
        } else {
            inset + k as f32 / (n - 1) as f32 * usable
        }
    };
    let y_at = |v: f32| PLOT_H - (v / top).clamp(0.0, 1.0) * PLOT_H;

    let mut shape = Shape::new().view_box(PLOT_W, PLOT_H);
    shape = h_grid(shape, PLOT_W, PLOT_H, &ticks, 0.0, top, pal);
    for k in 0..n {
        shape = shape.rect(
            [x_at(k) - 0.5, PLOT_H - 5.0, 1.0, 5.0],
            pal.muted.alpha(0.35),
        );
    }
    let coordinates: Vec<Vec<[f32; 2]>> = series
        .iter()
        .map(|(_, vs)| {
            vs.iter()
                .take(n)
                .enumerate()
                .map(|(k, v)| [x_at(k), y_at(if v.is_finite() { *v } else { 0.0 })])
                .collect()
        })
        .collect();
    for (s, points) in coordinates.iter().enumerate() {
        if points.len() >= 2 {
            let mut fill = points.clone();
            fill.push([points[points.len() - 1][0], PLOT_H]);
            fill.push([points[0][0], PLOT_H]);
            shape = shape.fill(fill, series_color(s, pal).alpha(0.14));
        }
    }
    for (s, points) in coordinates.iter().enumerate() {
        if points.len() >= 2 {
            shape = shape.stroke(points.clone(), 2.5, series_color(s, pal));
        }
    }
    for points in &coordinates {
        for point in points {
            shape = shape.fill(dot(*point, 6.5), pal.panel);
        }
    }
    for (s, points) in coordinates.iter().enumerate() {
        for point in points {
            shape = shape.fill(dot(*point, 4.0), series_color(s, pal));
        }
    }

    let names: Vec<&str> = series.iter().map(|(name, _)| *name).collect();
    let shape_key = format!("s{i}-area-shape");
    crate::pdf_vector::note_shape(&shape_key, &shape);
    let mut chart = panel(pal)
        .child(legend(&names, pal).absolute(PANEL_PAD, 14.0))
        .child(axis_ticks(&tick_texts, PLOT_TOP - 8.0, PLOT_H + 16.0, pal))
        .child(
            el().absolute(PANEL_PAD + GUTTER, PLOT_TOP)
                .size(PLOT_W, PLOT_H)
                .key(shape_key)
                .shape(shape),
        );
    for (k, label) in labels.iter().enumerate() {
        chart = chart.child(x_label(
            label,
            x_at(k),
            X_LABEL_W,
            PLOT_TOP + PLOT_H + 8.0,
            pal,
        ));
    }
    chart
}

// --- 4. Heatmap --------------------------------------------------------------------------------

/// Linear-light channel mix from `a` (t = 0) to `b` (t = 1), matching `Color::mix`.
fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: f32, y: f32| x + (y - x) * t;
    Color {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
}

fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

fn contrast_ratio(a: f32, b: f32) -> f32 {
    let (light, dark) = if a > b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}

/// Pick whichever of the theme's ink and paper colours reads better on `fill`.
fn cell_ink(fill: Color, pal: &Pal) -> Color {
    let l = luminance(fill);
    if contrast_ratio(l, luminance(pal.text)) >= contrast_ratio(l, luminance(pal.bg)) {
        pal.text
    } else {
        pal.bg
    }
}

/// Normalised 0..=1 position of `value` inside `lo..=hi`; a flat grid is full or empty.
fn heat_fraction(value: f32, lo: f32, hi: f32) -> f32 {
    if hi > lo {
        // Keep the lightest cell visibly bounded: never drop below 6% accent.
        let t = ((value - lo) / (hi - lo)).clamp(0.0, 1.0);
        0.06 + 0.94 * t
    } else if hi > 0.0 {
        1.0
    } else {
        0.0
    }
}

/// Grid of up to 8x8 cells coloured from `pal.panel` to `pal.accent` across the value range.
/// Row labels sit on the left, column labels on top; cell values (with `unit`) use whichever of
/// `pal.text` or `pal.bg` contrasts better with the cell fill.
pub fn heatmap(
    i: usize,
    rows: &[&str],
    cols: &[&str],
    values: &[&[f32]],
    unit: &str,
    show_values: bool,
    pal: &Pal,
) -> El {
    let rows = &rows[..rows.len().min(HEAT_ROWS)];
    let cols = &cols[..cols.len().min(HEAT_COLS)];
    let (nr, nc) = (rows.len(), cols.len());
    if nr == 0 || nc == 0 {
        return panel(pal);
    }
    let cell_at = |r: usize, c: usize| -> f32 {
        values
            .get(r)
            .and_then(|row| row.get(c))
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for r in 0..nr {
        for c in 0..nc {
            let v = cell_at(r, c);
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let grid_x = PANEL_PAD + HEAT_ROW_LABEL_W;
    let grid_y = PANEL_PAD + HEAT_COL_LABEL_H;
    let grid_w = theme::CONTENT_W - PANEL_PAD * 2.0 - HEAT_ROW_LABEL_W;
    let grid_h = CHART_H - PANEL_PAD * 2.0 - HEAT_COL_LABEL_H;
    let (cell_w, cell_h) = (grid_w / nc as f32, grid_h / nr as f32);

    let mut shape = Shape::new().view_box(theme::CONTENT_W, CHART_H);
    for r in 0..nr {
        for c in 0..nc {
            let fill = mix_color(pal.panel, pal.accent, heat_fraction(cell_at(r, c), lo, hi));
            let rect = [
                grid_x + c as f32 * cell_w,
                grid_y + r as f32 * cell_h,
                cell_w,
                cell_h,
            ];
            shape = shape.rect(rect, fill);
        }
    }
    for c in 0..=nc {
        shape = shape.rect(
            [grid_x + c as f32 * cell_w - 0.5, grid_y, 1.0, grid_h],
            pal.line,
        );
    }
    for r in 0..=nr {
        shape = shape.rect(
            [grid_x, grid_y + r as f32 * cell_h - 0.5, grid_w, 1.0],
            pal.line,
        );
    }

    let shape_key = format!("s{i}-heatmap-shape");
    crate::pdf_vector::note_shape(&shape_key, &shape);
    let mut chart = panel(pal).child(
        el().absolute(0.0, 0.0)
            .size(theme::CONTENT_W, CHART_H)
            .key(shape_key)
            .shape(shape),
    );
    for (c, label) in cols.iter().enumerate() {
        chart = chart.child(
            row()
                .absolute(grid_x + c as f32 * cell_w, PANEL_PAD)
                .w(cell_w)
                .h(HEAT_COL_LABEL_H)
                .justify_center()
                .items_center()
                .child(text(*label).font(theme::SMALL).color(pal.dim)),
        );
    }
    for (r, label) in rows.iter().enumerate() {
        let top = grid_y + r as f32 * cell_h;
        chart = chart.child(
            row()
                .absolute(PANEL_PAD, top)
                .w(HEAT_ROW_LABEL_W - 12.0)
                .h(cell_h)
                .justify_end()
                .items_center()
                .child(text(*label).font(theme::SMALL).color(pal.muted)),
        );
        if !show_values {
            continue;
        }
        for c in 0..nc {
            let v = cell_at(r, c);
            let fill = mix_color(pal.panel, pal.accent, heat_fraction(v, lo, hi));
            let ink = cell_ink(fill, pal);
            chart = chart.child(
                row()
                    .absolute(grid_x + c as f32 * cell_w, top)
                    .w(cell_w)
                    .h(cell_h)
                    .justify_center()
                    .items_center()
                    .child(
                        text(format!("{}{unit}", format_number(v)))
                            .font(theme::SMALL)
                            .color(ink)
                            .font_features([(*b"tnum", 1u16)]),
                    ),
            );
        }
    }
    chart
}

// --- 5. Waterfall ------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
struct WfBar {
    start: f32,
    end: f32,
    is_total: bool,
    value: f32,
}

/// Walk the steps: totals span 0..value and reset the running total; deltas span
/// running..running+value.
fn waterfall_bars(steps: &[(&str, f32, bool)]) -> Vec<WfBar> {
    let (mut running, mut bars) = (0.0f32, Vec::with_capacity(steps.len()));
    for (_, value, is_total) in steps {
        let value = if value.is_finite() { *value } else { 0.0 };
        if *is_total {
            bars.push(WfBar {
                start: 0.0,
                end: value,
                is_total: true,
                value,
            });
            running = value;
        } else {
            bars.push(WfBar {
                start: running,
                end: running + value,
                is_total: false,
                value,
            });
            running += value;
        }
    }
    bars
}

fn waterfall_labels(steps: &[(&str, f32, bool)], unit: &str) -> Vec<String> {
    steps
        .iter()
        .map(|(_, value, is_total)| {
            let value = if value.is_finite() { *value } else { 0.0 };
            let number = format_number(value);
            if *is_total || value < 0.0 {
                format!("{number}{unit}")
            } else {
                format!("+{number}{unit}")
            }
        })
        .collect()
}

/// A y range covering `lo..=hi` and zero on even ticks. Returns `(bottom, top, step)`.
fn waterfall_scale(lo: f32, hi: f32) -> (f32, f32, f32) {
    let lo = if lo.is_finite() { lo.min(0.0) } else { 0.0 };
    let hi = if hi.is_finite() { hi.max(0.0) } else { 0.0 };
    if lo == 0.0 && hi == 0.0 {
        return (0.0, 1.0, 1.0 / TICKS as f32);
    }
    if lo >= 0.0 {
        let top = nice_top(hi);
        return (0.0, top, top / TICKS as f32);
    }
    if hi <= 0.0 {
        let bottom = -nice_top(-lo);
        return (bottom, 0.0, -bottom / TICKS as f32);
    }
    let step = nice_step((hi - lo) / TICKS as f32);
    let n_top = ((hi / step) - 1e-4).ceil().max(1.0);
    let n_bot = ((-lo / step) - 1e-4).ceil().max(1.0);
    (-n_bot * step, n_top * step, step)
}

/// Waterfall bars: `(label, value, is_total)`. Totals in `pal.accent`, deltas in `pal.good`
/// (positive) or `pal.bad` (negative), with connectors at each running level.
pub fn waterfall(i: usize, steps: &[(&str, f32, bool)], unit: &str, pal: &Pal) -> El {
    let n = steps.len();
    let bars = waterfall_bars(steps);
    let labels = waterfall_labels(steps, unit);
    let (mut lo, mut hi) = (0.0f32, 0.0f32);
    for bar in &bars {
        lo = lo.min(bar.start).min(bar.end);
        hi = hi.max(bar.start).max(bar.end);
    }
    let (bottom, top, step) = waterfall_scale(lo, hi);
    let ticks = ticks_between(bottom, top, step);
    let tick_texts: Vec<String> = ticks.iter().map(|v| tick_label(*v, step)).collect();
    // Downward bars carry their value label underneath, so reserve room above the x labels.
    let reserve = if bars.iter().any(|bar| bar.end < bar.start) {
        22.0
    } else {
        0.0
    };
    let plot_h = CHART_H - PLOT_TOP - PLOT_BOTTOM - reserve;
    let span = if top > bottom { top - bottom } else { 1.0 };
    let y_at = |v: f32| -> f32 { (top - v) / span * plot_h };
    let band = PLOT_W / n.max(1) as f32;
    let bar_w = bar_width(band);
    let center_x = |k: usize| (k as f32 + 0.5) * band;

    let mut shape = h_grid(
        Shape::new().view_box(PLOT_W, plot_h),
        PLOT_W,
        plot_h,
        &ticks,
        bottom,
        top,
        pal,
    );
    for (k, bar) in bars.iter().enumerate().take(n.saturating_sub(1)) {
        let y = y_at(bar.end);
        let x0 = center_x(k) + bar_w / 2.0;
        let x1 = center_x(k + 1) - bar_w / 2.0;
        shape = shape.stroke(vec![[x0, y], [x1, y]], 1.0, pal.muted.alpha(0.55));
    }
    for k in 0..n {
        shape = shape.rect(
            [center_x(k) - 0.5, plot_h - 5.0, 1.0, 5.0],
            pal.muted.alpha(0.35),
        );
    }
    for (k, bar) in bars.iter().enumerate() {
        let y_top = y_at(bar.end.max(bar.start));
        let y_bottom = y_at(bar.end.min(bar.start));
        let color = if bar.is_total {
            pal.accent
        } else if bar.value >= 0.0 {
            pal.good
        } else {
            pal.bad
        };
        let rect = [
            center_x(k) - bar_w / 2.0,
            y_top,
            bar_w,
            (y_bottom - y_top).max(1.0),
        ];
        shape = shape.rect(rect, color);
    }

    let shape_key = format!("s{i}-waterfall-shape");
    crate::pdf_vector::note_shape(&shape_key, &shape);
    let mut chart = panel(pal)
        .child(axis_ticks(&tick_texts, PLOT_TOP - 8.0, plot_h + 16.0, pal))
        .child(
            el().absolute(PANEL_PAD + GUTTER, PLOT_TOP)
                .size(PLOT_W, plot_h)
                .key(shape_key)
                .shape(shape),
        );
    let x_y = PLOT_TOP + plot_h + 8.0 + reserve;
    for (k, bar) in bars.iter().enumerate() {
        let cx = center_x(k);
        let label_y = if bar.end >= bar.start {
            y_at(bar.end) - 22.0
        } else {
            y_at(bar.end) + 3.0
        };
        let color = if bar.is_total {
            pal.text
        } else if bar.value >= 0.0 {
            pal.good
        } else {
            pal.bad
        };
        chart = chart
            .child(
                row()
                    .absolute(PANEL_PAD + GUTTER + cx - 48.0, PLOT_TOP + label_y)
                    .w(96.0)
                    .justify_center()
                    .child(text(labels[k].as_str()).font(theme::NUM).color(color)),
            )
            .child(x_label(steps[k].0, cx, (band - 4.0).max(24.0), x_y, pal));
    }
    chart
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_top_gives_round_steps() {
        assert_eq!(
            (nice_top(0.0), nice_top(-5.0), nice_top(f32::NAN)),
            (1.0, 1.0, 1.0)
        );
        for m in [
            0.0003f32, 0.07, 1.0, 1.2, 7.4, 26.0, 48.0, 120.0, 333.0, 9876.0,
        ] {
            let top = nice_top(m);
            assert!(top >= m, "max {m} exceeds top {top}");
            let step = top / TICKS as f32;
            let norm = step / 10f32.powf(step.log10().floor());
            let clean = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];
            assert!(
                clean.iter().any(|c| (norm - c).abs() < 1e-3),
                "max {m}: top {top}, step {step}"
            );
        }
    }

    #[test]
    fn tick_labels_keep_the_decimals_the_step_needs() {
        let cases = [
            (50.0, 50.0, "50"),
            (0.5, 0.5, "0.5"),
            (0.25, 0.25, "0.25"),
            (2.5, 2.5, "2.5"),
            (-0.0, 25.0, "0"),
            (-25.0, 25.0, "-25"),
        ];
        for (v, step, want) in cases {
            assert_eq!(tick_label(v, step), want);
        }
    }

    #[test]
    fn donut_fractions_sum_to_one_and_keep_tiny_slices_visible() {
        let shares = donut_fractions(&[50.0, 30.0, 20.0, 0.0, -4.0], 0.01);
        assert!((shares[0].0 - 0.5).abs() < 1e-6 && (shares[1].0 - 0.3).abs() < 1e-6);
        assert!(
            (shares[2].0 - 0.2).abs() < 1e-6 && shares[3] == (0.0, 0.0) && shares[4] == (0.0, 0.0)
        );
        let sweep: f32 = shares.iter().map(|(_, s)| *s).sum();
        assert!((sweep - 1.0).abs() < 1e-5);

        let tiny = donut_fractions(&[99.9, 0.1], 0.02);
        assert!((tiny[0].0 - 0.999).abs() < 1e-4 && (tiny[1].0 - 0.001).abs() < 1e-4);
        assert!(tiny[1].1 >= 0.02 - 1e-6, "tiny sweep {}", tiny[1].1);
        assert!((tiny.iter().map(|(_, s)| *s).sum::<f32>() - 1.0).abs() < 1e-5);
        let empty = donut_fractions(&[0.0, -1.0], 0.02);
        assert!(empty.iter().all(|(f, s)| *f == 0.0 && *s == 0.0));
        assert!(donut_fractions(&[], 0.02).is_empty());
    }

    #[test]
    fn waterfall_walks_running_totals() {
        let steps = [
            ("Start", 120.0, true),
            ("New", 35.0, false),
            ("Churn", -40.0, false),
            ("End", 115.0, true),
            ("More", 5.0, false),
        ];
        let bars = waterfall_bars(&steps);
        assert_eq!((bars[0].start, bars[0].end), (0.0, 120.0));
        assert_eq!((bars[1].start, bars[1].end), (120.0, 155.0));
        assert_eq!((bars[2].start, bars[2].end), (155.0, 115.0));
        assert_eq!((bars[3].start, bars[3].end), (0.0, 115.0));
        assert_eq!((bars[4].start, bars[4].end), (115.0, 120.0));
        assert_eq!(
            waterfall_labels(&steps, "%"),
            ["120%", "+35%", "-40%", "115%", "+5%"]
        );
    }

    #[test]
    fn waterfall_scale_covers_zero_and_the_bars() {
        let (b, t, s) = waterfall_scale(0.0, 0.0);
        assert!((b - 0.0).abs() < 1e-6 && (t - 1.0).abs() < 1e-6 && (s - 0.2).abs() < 1e-6);
        assert_eq!(
            (waterfall_scale(0.0, 48.0).0, waterfall_scale(0.0, 48.0).1),
            (0.0, 50.0)
        );
        for (lo, hi) in [(-18.0, 40.0), (-5.0, 5.0), (-120.0, 3.0), (-0.2, 0.7)] {
            let (b, t, s) = waterfall_scale(lo, hi);
            assert!(
                b <= lo && t >= hi && b < 0.0 && t > 0.0,
                "{lo}..{hi} -> {b}..{t}"
            );
            let ticks = ticks_between(b, t, s);
            assert!(ticks.contains(&0.0), "zero must be a tick: {ticks:?}");
            assert!(ticks.windows(2).all(|w| (w[1] - w[0] - s).abs() < 1e-4));
            assert!(ticks.len() > TICKS && ticks.len() <= TICKS + 3);
        }
    }

    #[test]
    fn heat_fraction_and_contrast_are_sane() {
        assert!((heat_fraction(5.0, 0.0, 10.0) - 0.53).abs() < 1e-6);
        let (low, high) = (
            heat_fraction(0.0, 0.0, 10.0),
            heat_fraction(10.0, 0.0, 10.0),
        );
        assert!((low - 0.06).abs() < 1e-6 && (high - 1.0).abs() < 1e-6);
        assert_eq!(
            (heat_fraction(7.0, 7.0, 7.0), heat_fraction(0.0, 0.0, 0.0)),
            (1.0, 0.0)
        );
        assert_eq!(
            (
                heat_fraction(12.0, 0.0, 10.0),
                heat_fraction(-3.0, 0.0, 10.0)
            ),
            (1.0, 0.06)
        );
        assert!((contrast_ratio(1.0, 0.0) - 21.0).abs() < 1e-4);
        assert!((contrast_ratio(0.0, 1.0) - 21.0).abs() < 1e-4);
        assert!((contrast_ratio(0.5, 0.5) - 1.0).abs() < 1e-6);
    }
}
