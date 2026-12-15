//! Rendering: one function per slide shape, plus the stage, the paged transition and the chrome.

use rune::{Anim, Curve, Cx, Easing, El, Shape, Spring, SurfaceFit, col, el, row, text};

use crate::State;
use crate::deck::{Background, BackgroundKind, Deck, H, Slide, W};
use crate::model::style::{TransitionKind, resolve_direction};
use crate::theme::{self, Pal, Syn};

mod bento;
mod cards;
mod chrome;
mod data;
pub(crate) mod geometry;
mod matrix;
mod media;
mod panes;
mod text_slides;

use bento::*;
use cards::*;
use chrome::*;
use data::*;
use matrix::*;
use media::*;
use panes::*;
use text_slides::*;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (pal, _syn) = palette_syntax(s.deck, s.idx);
    if s.blackout || !matches!(s.deck.slides[s.idx], Slide::Media { .. }) {
        media_pause_all();
    }

    // Fit the fixed artboard to the window with Rune's page zoom, so text is rasterized at the
    // device resolution rather than scaled as a bitmap.
    let k = fit_zoom(cx.window_size(), s.zoom.get());
    cx.zoom(k);
    s.zoom.set(k);

    if s.blackout {
        return col()
            .key("blackout")
            .w_full()
            .h_full()
            .fill(rune::hex("#000000").expect("black is valid"))
            .clip_soft(0.0);
    }

    let mut stage = col()
        .size(W, H)
        .fill(pal.bg)
        .clip_soft(0.0)
        .dir(slide_direction(s.deck, s.idx))
        .child(slide_layer(s))
        .child(chrome(s, &pal));
    if s.overview.is_some() {
        stage = stage.child(overview(s, &pal));
    }
    if let Some(logo) = s.deck.brand.and_then(|brand| brand.logo.as_ref()) {
        if s.idx != 0 || logo.show_on_cover {
            if let Some((pixels, pw, ph)) = cached_pixels(s.deck, &logo.src) {
                crate::pdf_vector::note_image("brand-logo", &pixels);
                let logo_w = (pw as f32 * logo.max_height_px / (ph.max(1) as f32)).min(280.0);
                stage = stage.child(
                    el().key("brand-logo")
                        .absolute(W - theme::MARGIN_X - logo_w, 34.0)
                        .w(logo_w)
                        .h(logo.max_height_px)
                        .pixels_fit(&pixels, SurfaceFit::Fit)
                        .role("img")
                        .label("brand logo"),
                );
            }
        }
    }
    if let Some(buffer) = &s.goto {
        let label = if buffer.is_empty() {
            "GO TO _".to_string()
        } else {
            format!("GO TO {buffer}")
        };
        stage = stage.child(
            row()
                .key("goto")
                .absolute(W / 2.0 - 96.0, H / 2.0 - 24.0)
                .w(192.0)
                .h(48.0)
                .radius(24.0)
                .fill(pal.panel)
                .border(1.5, pal.accent)
                .shadow(6.0, 20.0, rune::hex("#000000").expect("black").alpha(0.24))
                .center()
                .child(text(label).font(theme::MONO_SMALL).color(pal.accent)),
        );
    }

    // Letterbox: the deck has one artboard, centred in whatever window it is given.
    col()
        .w_full()
        .h_full()
        .center()
        .fill(pal.bg)
        .clip_soft(0.0)
        .child(stage)
}

/// The current slide alone, unclipped and without chrome: the view the layout contract measures.
///
/// Clipped ancestors make Rune skip escape checks for everything beneath them, so overflow is
/// invisible in the interactive view. This one has no clip, so a card that runs off the artboard
/// is reported.
pub fn view_audit(s: &State, _: &mut Cx<State>) -> El {
    let (pal, syn) = palette_syntax(s.deck, s.idx);
    col()
        .size(W, H)
        .child(slide(s.idx, 0, s.deck, &pal, &syn, false).key(format!("slide-{}", s.idx)))
}

/// Resolve the palette and syntax colours for one slide, applying any style cascade override.
pub(crate) fn palette_syntax(deck: &Deck, index: usize) -> (Pal, Syn) {
    let style = deck.style(index);
    let palette = crate::model::style::resolve_palette(deck.theme, deck.brand, style);
    let kind = style.theme.unwrap_or(deck.theme);
    (palette, theme::syntax_for(kind))
}

/// Only the current slide and its two neighbours are mounted, so a deck of any length costs
/// three slides of layout. Neighbours park exactly one frame width off-stage.
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 10.0;

/// The zoom that fits the fixed artboard into `window_pts`, given the zoom already applied.
///
/// `Cx::window_size` is reported in view points (`window / zoom`), so multiplying back recovers
/// the window and lets the commit's second pass agree with the first. The dead band matters: the
/// recovered size can differ by one ulp, and a second request would change the zoom on the next
/// interaction, clearing flights and snapping the layout. Within the band the applied zoom stands.
pub(crate) fn fit_zoom(window_pts: (f32, f32), applied: f32) -> f32 {
    let (ww, wh) = window_pts;
    let (dw, dh) = (ww * applied, wh * applied);
    if !(dw.is_finite() && dh.is_finite() && dw > 0.0 && dh > 0.0) {
        return applied.clamp(MIN_ZOOM, MAX_ZOOM);
    }
    let k = (dw / W).min(dh / H).clamp(MIN_ZOOM, MAX_ZOOM);
    if (k - applied).abs() <= 1e-5 * k.max(1.0) {
        applied.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        k
    }
}

fn slide_layer(s: &State) -> El {
    let n = s.deck.slides.len();
    let lo = s.idx.saturating_sub(1);
    let hi = (s.idx + 1).min(n.saturating_sub(1));
    let transition = s.deck.style(s.idx).transition.unwrap_or_default();
    // Fade paints the incoming slide last so it dissolves over the still-opaque outgoing one;
    // other transitions keep document order (active slide between its neighbours).
    let order: Vec<usize> = if transition == TransitionKind::Fade {
        (lo..=hi)
            .filter(|i| *i != s.idx)
            .chain(std::iter::once(s.idx))
            .collect()
    } else {
        (lo..=hi).collect()
    };
    let mut layer = el().absolute(0.0, 0.0).size(W, H).clip_soft(0.0);
    for i in order {
        let d = i as f32 - s.idx as f32;
        let (pal, syn) = palette_syntax(s.deck, i);
        // Each mounted slide keeps its own state: the outgoing one stays fully revealed, the
        // incoming one starts at its first step, and only the current slide follows `s.step`.
        // Otherwise a slide leaving the stage would fade its revealed rows mid-transition.
        let step = if i < s.idx {
            s.deck.slides[i].max_step()
        } else if i > s.idx {
            0
        } else {
            s.step
        };
        let active = i == s.idx;
        let mut node = slide(i, step, s.deck, &pal, &syn, active).key(format!("slide-{i}"));
        node = match transition {
            TransitionKind::Slide => node.absolute(d * W, 0.0).motion(Spring::new(0.38, 0.0)),
            TransitionKind::Fade => {
                let visible = if active || s.previous == Some(i) {
                    1.0
                } else {
                    0.0
                };
                node.absolute(0.0, 0.0)
                    .opacity(visible)
                    .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT))
                    .transition(rune::Transition::opacity())
            }
            TransitionKind::Push => node
                .absolute(0.0, 0.0)
                .offset(d * W, 0.0)
                .offset_motion(Curve::tween(0.24, Easing::EASE_OUT))
                .transition(rune::Transition::none()),
            TransitionKind::None => node
                .absolute(0.0, 0.0)
                .opacity(if active { 1.0 } else { 0.0 })
                .opacity_motion(Anim::INSTANT)
                .transition(rune::Transition::none()),
        };
        layer = layer.child(node);
    }
    layer
}

fn circle_points(center: [f32; 2], radius: f32, sides: usize) -> Vec<[f32; 2]> {
    (0..sides)
        .map(|k| {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            [
                center[0] + libm::cosf(a) * radius,
                center[1] + libm::sinf(a) * radius,
            ]
        })
        .collect()
}

fn background_layer(i: usize, bg: Background, pal: &Pal) -> El {
    let color = bg.color.unwrap_or(pal.accent);
    let x0 = theme::MARGIN_X;
    let y0 = theme::MARGIN_TOP;
    let w = theme::CONTENT_W;
    let h = theme::CONTENT_H;
    match bg.kind {
        BackgroundKind::None => el().size(0.0, 0.0),
        BackgroundKind::Tint => el()
            .key(format!("s{i}-bg"))
            .absolute(x0, y0)
            .size(w, h)
            .fill(color.alpha(bg.opacity))
            .inert(),
        BackgroundKind::Dots | BackgroundKind::Grid => {
            let mut shape = Shape::new().view_box(w, h);
            let ink = color.alpha(bg.opacity);
            if bg.kind == BackgroundKind::Grid {
                let mut x = 0.0;
                while x <= w {
                    shape = shape.stroke(vec![[x, 0.0], [x, h]], 1.0, ink);
                    x += 56.0;
                }
                let mut y = 0.0;
                while y <= h {
                    shape = shape.stroke(vec![[0.0, y], [w, y]], 1.0, ink);
                    y += 56.0;
                }
            } else {
                let mut y = 16.0;
                while y < h {
                    let mut x = 16.0;
                    while x < w {
                        shape = shape.fill(circle_points([x, y], 1.5, 10), ink);
                        x += 40.0;
                    }
                    y += 40.0;
                }
            }
            let key = format!("s{i}-bg");
            crate::pdf_vector::note_shape(&key, &shape);
            el().key(key)
                .absolute(x0, y0)
                .size(w, h)
                .shape(shape)
                .inert()
        }
    }
}

/// Effective base direction of a slide: its style `dir` wins; `auto` follows the first strong
/// character of the slide copy, falling back to LTR for neutral-only slides.
pub(crate) fn slide_direction(deck: &Deck, index: usize) -> rune::Direction {
    let style = deck.style(index);
    resolve_direction(
        style.dir.unwrap_or_default(),
        &deck.slides[index].plain_text(),
    )
}

fn slide(i: usize, step: usize, deck: &Deck, pal: &Pal, syn: &Syn, live: bool) -> El {
    let base = col()
        .size(W, H)
        .fill(pal.bg)
        .dir(slide_direction(deck, i))
        .role("group")
        .label(format!(
            "Slide {} of {}: {}",
            i + 1,
            deck.slides.len(),
            deck.slides[i].label()
        ));
    let base = match deck.style(i).background {
        Some(bg) if bg.kind != BackgroundKind::None => base.child(background_layer(i, bg, pal)),
        _ => base,
    };
    match &deck.slides[i] {
        Slide::Cover {
            kicker,
            title,
            lead,
            meta,
        } => base.child(cover(*kicker, title, lead, *meta, pal)),
        Slide::Statement { lines, note } => base.child(statement(lines, note, pal)),
        Slide::Bullets {
            kicker,
            title,
            items,
            ..
        } => base.child(bullets(deck, i, step, *kicker, title, items, pal)),
        Slide::Code {
            kicker,
            title,
            lang,
            label,
            lines,
            note,
            diff,
            filename,
            highlight,
            ..
        } => base.child(code(
            deck, i, step, *kicker, title, *lang, *label, lines, note, *diff, filename, highlight,
            pal, syn,
        )),
        Slide::Compare {
            kicker,
            title,
            left,
            right,
            note,
        } => base.child(compare(i, *kicker, title, *left, *right, note, pal)),
        Slide::Table {
            kicker,
            title,
            headers,
            rows,
            note,
        } => base.child(table(i, *kicker, title, headers, rows, note, pal)),
        Slide::Bars {
            kicker,
            title,
            unit,
            items,
            note,
        } => base.child(bars(i, *kicker, title, unit, items, note, pal)),
        Slide::Line {
            kicker,
            title,
            unit,
            labels,
            series,
            scatter,
            label_endpoints,
            note,
        } => base.child(line(
            i,
            *kicker,
            title,
            unit,
            labels,
            series,
            *scatter,
            *label_endpoints,
            note,
            pal,
        )),
        Slide::Image {
            kicker,
            title,
            asset,
            alt,
            fit,
            side,
            note,
        } => base.child(image(
            deck, i, *kicker, title, asset, alt, *fit, *side, note, pal,
        )),
        Slide::Quote {
            kicker,
            lines,
            author,
            role,
            note,
        } => base.child(quote(*kicker, lines, author, role, note, pal)),
        Slide::Agenda {
            kicker,
            title,
            items,
            active,
            note,
        } => base.child(agenda(i, *kicker, title, items, *active, note, pal)),
        Slide::Timeline {
            kicker,
            title,
            items,
            note,
        } => base.child(timeline(i, *kicker, title, items, note, pal)),
        Slide::KpiGrid {
            kicker,
            title,
            items,
            note,
        } => base.child(kpi_grid(i, *kicker, title, items, note, pal)),
        Slide::Diagram {
            kicker,
            title,
            direction,
            nodes,
            edges,
            note,
        } => base.child(diagram(
            i, *kicker, title, *direction, nodes, edges, note, pal,
        )),
        Slide::Math {
            kicker,
            title,
            tex,
            note,
        } => base.child(math_slide(i, *kicker, title, tex, note, pal)),
        Slide::Media {
            kicker,
            title,
            kind,
            src,
            poster,
            alt,
            waveform,
            captions,
            note,
        } => base.child(media_slide(
            deck, i, *kicker, title, *kind, src, poster, alt, *waveform, captions, note, pal, live,
        )),
        Slide::Donut {
            kicker,
            title,
            items,
            center_value,
            center_label,
            note,
        } => base.child(chart_frame(
            i,
            *kicker,
            title,
            note,
            pal,
            crate::charts::donut(i, items, center_value, center_label, pal),
        )),
        Slide::Stacked {
            kicker,
            title,
            unit: _,
            labels,
            series,
            note,
        } => base.child(chart_frame(
            i,
            *kicker,
            title,
            note,
            pal,
            crate::charts::stacked(i, labels, series, pal),
        )),
        Slide::Area {
            kicker,
            title,
            unit: _,
            labels,
            series,
            note,
        } => base.child(chart_frame(
            i,
            *kicker,
            title,
            note,
            pal,
            crate::charts::area(i, labels, series, pal),
        )),
        Slide::Heatmap {
            kicker,
            title,
            rows,
            cols,
            values,
            unit,
            show_values,
            note,
        } => base.child(chart_frame(
            i,
            *kicker,
            title,
            note,
            pal,
            crate::charts::heatmap(i, rows, cols, values, unit, *show_values, pal),
        )),
        Slide::Waterfall {
            kicker,
            title,
            unit,
            steps,
            note,
        } => base.child(chart_frame(
            i,
            *kicker,
            title,
            note,
            pal,
            crate::charts::waterfall(i, steps, unit, pal),
        )),
        Slide::Mermaid {
            kicker,
            title,
            source,
            note,
        } => base.child(mermaid_slide(i, kicker, title, source, note, pal)),
        Slide::Section {
            kicker,
            number,
            title,
            note,
        } => base.child(section(*kicker, number, title, note, pal)),
        Slide::Stat {
            value,
            label,
            note,
            trend,
        } => base.child(stat(i, value, label, note, trend, pal)),
        Slide::Flow {
            kicker,
            title,
            steps,
            note,
        } => base.child(flow(i, *kicker, title, steps, note, pal)),
        Slide::Split {
            kicker,
            title,
            left_pct,
            left,
            right,
            note,
        } => base.child(split_slide(
            deck, i, kicker, title, *left_pct, left, right, note, pal, syn,
        )),
        Slide::Bento {
            kicker,
            title,
            cols,
            rows,
            cells,
            note,
        } => base.child(bento_slide(
            deck, i, kicker, title, *cols, *rows, cells, note, pal, syn,
        )),
        Slide::Cards {
            kicker,
            title,
            items,
            note,
        } => base.child(cards_slide(i, kicker, title, items, note, pal)),
        Slide::Matrix2x2 {
            kicker,
            title,
            x_axis,
            y_axis,
            quadrants,
            items,
            note,
        } => base.child(matrix_slide(
            i, kicker, title, x_axis, y_axis, quadrants, items, note, pal,
        )),
        Slide::End { title, lead, url } => base.child(end(title, lead, *url, pal)),
    }
}

fn content(i: usize) -> El {
    col()
        .key(format!("s{i}-content"))
        .absolute(theme::MARGIN_X, theme::MARGIN_TOP)
        .size(theme::CONTENT_W, theme::CONTENT_H)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The second pass of a commit reads `window / k`; it must ask for the same zoom, bit for bit.
    fn assert_fixed(ww: f32, wh: f32) {
        let first = fit_zoom((ww, wh), 1.0);
        let second = fit_zoom((ww / first, wh / first), first);
        assert_eq!(
            first.to_bits(),
            second.to_bits(),
            "{ww}x{wh}: zoom {first} became {second} on the second pass"
        );
    }

    #[test]
    fn the_fit_zoom_is_a_fixed_point() {
        for (ww, wh) in [
            (3322.0, 929.0), // the size where naive recovery lands one ulp off
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (1920.0, 1200.0),
            (2560.0, 1080.0),
            (800.0, 600.0),
            (3840.0, 2160.0),
            (640.0, 360.0),
        ] {
            assert_fixed(ww, wh);
        }
    }

    #[test]
    fn fifty_thousand_window_sizes_never_oscillate() {
        let mut seed = 0x2545_F491u32;
        for _ in 0..50_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let ww = 640.0 + (seed >> 16) as f32 / 65_535.0 * 3_200.0;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let wh = 360.0 + (seed >> 16) as f32 / 65_535.0 * 2_000.0;
            assert_fixed(ww, wh);
        }
    }
}

#[cfg(test)]
mod chart_tests {
    use super::*;

    #[test]
    fn nice_steps_are_round_numbers() {
        assert_eq!(nice_step(26.0), 30.0);
        assert_eq!(nice_step(12.5), 15.0);
        assert_eq!(nice_step(0.26), 0.3);
        assert_eq!(nice_step(0.0), 1.0);
    }

    #[test]
    fn tick_labels_follow_the_step() {
        assert_eq!(tick_label(50.0, 50.0), "50");
        assert_eq!(tick_label(0.5, 0.5), "0.5");
        assert_eq!(tick_label(0.25, 0.25), "0.25");
        assert_eq!(tick_label(2.5, 2.5), "2.5");
    }
}
