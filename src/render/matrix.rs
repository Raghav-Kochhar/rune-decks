//! 2x2 decision matrix: normalized item coordinates with deterministic label nudging.

use rune::{El, el, row, text};

use super::*;
use crate::deck::MatrixItem;

#[allow(clippy::too_many_arguments)]
pub(super) fn matrix_slide(
    i: usize,
    kicker_s: &str,
    title: &str,
    x_axis: &[&str],
    y_axis: &[&str],
    quadrants: &[&str],
    items: &[MatrixItem],
    note: &str,
    pal: &Pal,
) -> El {
    let plot_h = crate::deck::matrix_plot_height(title);
    let plot_w = theme::CONTENT_W;

    let mut stack = content(i);
    if !kicker_s.is_empty() {
        stack = stack.child(kicker(pal, kicker_s)).child(el().h(16.0));
    }
    stack = stack
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(14.0))
        .child(
            row()
                .w_full()
                .justify_between()
                .child(
                    text(format!("{} ↑", y_axis[1]))
                        .font(theme::SMALL)
                        .color(pal.muted),
                )
                .child(
                    text(format!("{} ↓", y_axis[0]))
                        .font(theme::SMALL)
                        .color(pal.muted),
                ),
        )
        .child(el().h(8.0));

    let mut area = el().w_full().h(plot_h + 28.0);
    let mut plot = el()
        .key(format!("s{i}-matrix"))
        .absolute(0.0, 0.0)
        .w(plot_w)
        .h(plot_h)
        .radius(12.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(12.0);
    plot = plot
        .child(
            el().absolute(plot_w / 2.0 - 0.5, 0.0)
                .w(1.0)
                .h(plot_h)
                .fill(pal.line),
        )
        .child(
            el().absolute(0.0, plot_h / 2.0 - 0.5)
                .w(plot_w)
                .h(1.0)
                .fill(pal.line),
        );

    let mut obstacles: Vec<(f32, f32, f32, f32)> = Vec::new();
    let qpos = [
        (0.0, 0.0),
        (plot_w / 2.0, 0.0),
        (0.0, plot_h / 2.0),
        (plot_w / 2.0, plot_h / 2.0),
    ];
    for (idx, label) in quadrants.iter().enumerate() {
        let (qx, qy) = qpos[idx];
        let upper = label.to_uppercase();
        let est_w = (upper.chars().count() as f32 * 9.2 + 8.0).min(plot_w / 2.0 - 28.0);
        obstacles.push((qx + 14.0, qy + 12.0, est_w, 14.0));
        plot = plot.child(
            row()
                .absolute(qx + 14.0, qy + 12.0)
                .w(plot_w / 2.0 - 28.0)
                .child(text(upper).font(theme::KICKER).color(pal.dim)),
        );
    }

    let pad = 28.0f32;
    let usable_w = plot_w - 2.0 * pad;
    let usable_h = plot_h - 2.0 * pad;
    let dots: Vec<(f32, f32)> = items
        .iter()
        .map(|item| {
            (
                pad + item.x.clamp(0.0, 1.0) * usable_w,
                pad + (1.0 - item.y.clamp(0.0, 1.0)) * usable_h,
            )
        })
        .collect();
    for dot in &dots {
        obstacles.push((dot.0 - 7.0, dot.1 - 7.0, 14.0, 14.0));
    }
    for (k, item) in items.iter().enumerate() {
        let (dx, dy) = dots[k];
        let label_w = (item.label.chars().count() as f32 * 7.2 + 12.0).min(190.0);
        let label_h = 18.0f32;
        let candidates = [
            (12.0, -9.0),
            (-label_w - 12.0, -9.0),
            (-label_w / 2.0, -28.0),
            (-label_w / 2.0, 12.0),
            (10.0, -30.0),
            (-label_w - 10.0, -30.0),
            (10.0, 12.0),
            (-label_w - 10.0, 12.0),
            (16.0, -26.0),
            (-label_w - 16.0, -26.0),
            (16.0, 9.0),
            (-label_w - 16.0, 9.0),
            (18.0, -2.0),
            (-label_w - 18.0, -2.0),
        ];
        let mut chosen = None;
        for (ox, oy) in candidates {
            let x = dx + ox;
            let y = dy + oy;
            if x < 4.0 || y < 4.0 || x + label_w > plot_w - 4.0 || y + label_h > plot_h - 4.0 {
                continue;
            }
            let overlaps = obstacles.iter().any(|br| {
                x < br.0 + br.2 && br.0 < x + label_w && y < br.1 + br.3 && br.1 < y + label_h
            });
            if !overlaps {
                chosen = Some((x, y));
                break;
            }
        }
        let (lx, ly) = chosen.unwrap_or_else(|| {
            (
                (dx + 12.0).min(plot_w - label_w - 4.0).max(4.0),
                (dy - 9.0).clamp(4.0, plot_h - label_h - 4.0),
            )
        });
        obstacles.push((lx, ly, label_w, label_h));
        let tone = tone_color(item.tone, pal);
        plot = plot
            .child(
                el().absolute(dx - 6.0, dy - 6.0)
                    .w(12.0)
                    .h(12.0)
                    .radius(6.0)
                    .fill(tone)
                    .border(2.0, pal.panel),
            )
            .child(
                text(item.label)
                    .font(theme::SMALL)
                    .color(pal.text)
                    .absolute(lx, ly),
            );
    }
    area = area.child(plot).child(
        row()
            .absolute(0.0, plot_h + 6.0)
            .w(plot_w)
            .justify_between()
            .child(text(x_axis[0]).font(theme::SMALL).color(pal.muted))
            .child(text(x_axis[1]).font(theme::SMALL).color(pal.muted)),
    );
    stack = stack.child(area);
    if !note.is_empty() {
        stack = stack
            .child(el().h(10.0))
            .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap());
    }
    stack
}
