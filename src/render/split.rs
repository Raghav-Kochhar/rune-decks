//! Split / bento slide layout and compact pane renderers.

use rune::{El, Shape, SurfaceFit, col, el, row, text};

use super::*;
use crate::code::tokenize;
use crate::deck::{Deck, Pane};
use crate::theme::{self, Pal, Syn};
pub(super) fn split_slide(
    deck: &Deck,
    i: usize,
    kicker_s: &str,
    title: &str,
    left_pct: u8,
    left: &Pane,
    right: &Pane,
    note: &str,
    pal: &Pal,
    syn: &Syn,
) -> El {
    let pane_h = crate::deck::split_pane_height(title);
    let gap = 20.0f32;
    let usable = theme::CONTENT_W - gap;
    let left_w = usable * left_pct as f32 / 100.0;
    let right_w = usable - left_w;
    let body = row()
        .key(format!("s{i}-split"))
        .w_full()
        .gap(gap)
        .items_start()
        .child(PaneContext::new(deck, i, "left", left_w, pane_h, pal, syn).render(left))
        .child(PaneContext::new(deck, i, "right", right_w, pane_h, pal, syn).render(right));
    pane_slide_stack(i, kicker_s, title, body, note, pal)
}

/// Shared kicker/title/body/note stack for split and bento slides.
pub(super) fn pane_slide_stack(
    i: usize,
    kicker_s: &str,
    title: &str,
    body: El,
    note: &str,
    pal: &Pal,
) -> El {
    let mut stack = content(i);
    if !kicker_s.is_empty() {
        stack = stack.child(kicker(pal, kicker_s)).child(el().h(16.0));
    }
    stack = stack
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(12.0))
        .child(body);
    if !note.is_empty() {
        stack = stack
            .child(el().h(12.0))
            .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap());
    }
    stack
}

/// Shared context for split and bento panes: the slide/pane key stem, available box, inner
/// content box, palette and syntax colours. Key formatting lives here so native element keys
/// and vector-PDF capture keys stay identical across every pane layout.
pub(super) struct PaneContext<'a> {
    deck: &'a Deck,
    slide: usize,
    stem: String,
    width: f32,
    height: f32,
    inner_w: f32,
    inner_h: f32,
    pal: &'a Pal,
    syn: &'a Syn,
}

impl<'a> PaneContext<'a> {
    pub(super) fn new(
        deck: &'a Deck,
        slide: usize,
        stem: &str,
        width: f32,
        height: f32,
        pal: &'a Pal,
        syn: &'a Syn,
    ) -> Self {
        Self {
            deck,
            slide,
            stem: stem.to_string(),
            width,
            height,
            inner_w: width - 36.0,
            inner_h: height - 36.0,
            pal,
            syn,
        }
    }

    fn key(&self) -> String {
        format!("s{}-pane-{}", self.slide, self.stem)
    }

    fn key_suffix(&self, suffix: &str) -> String {
        format!("{}-{suffix}", self.key())
    }

    pub(super) fn render(&self, pane: &Pane) -> El {
        let bare = matches!(pane, Pane::Callout { .. })
            || matches!(pane, Pane::KpiGrid { items } if items.len() == 1);
        let card = shadowed(col())
            .key(self.key())
            .w(self.width)
            .h(self.height)
            .padding(18.0)
            .radius(12.0)
            .fill(self.pal.panel)
            .border(1.0, self.pal.line)
            .justify_center()
            .clip_soft(12.0);
        let body = match pane {
            Pane::Code {
                lang,
                label,
                lines,
                filename,
                diff,
                highlight,
            } => {
                let src: Vec<&str> = lines.lines().collect();
                let style = theme::MONO_DENSE;
                let mut header = row()
                    .w_full()
                    .h(24.0)
                    .items_center()
                    .gap(8.0)
                    .child(el().size(6.0, 6.0).radius(3.0).fill(self.pal.accent))
                    .child(
                        text(if filename.is_empty() {
                            label.to_string()
                        } else {
                            filename.to_string()
                        })
                        .font(theme::MONO_SMALL)
                        .color(self.pal.muted),
                    );
                if !filename.is_empty() {
                    header = header.child(el().grow(1.0)).child(
                        text(label.to_string())
                            .font(theme::MONO_SMALL)
                            .color(self.pal.dim),
                    );
                }
                let mut body = col()
                    .w_full()
                    .gap(0.0)
                    .child(header)
                    .child(el().w_full().h(1.0).fill(self.pal.line));
                for (n, line) in src.iter().enumerate() {
                    let emphasized = highlight.contains(&(n + 1));
                    let mut lr = row()
                        .w_full()
                        .h(style.line_height)
                        .items_center()
                        .gap(0.0)
                        .child(
                            text(format!("{:>2}", n + 1))
                                .font(theme::MONO_SMALL)
                                .color(if emphasized {
                                    self.pal.accent
                                } else {
                                    self.pal.dim
                                })
                                .w(22.0),
                        );
                    if *diff {
                        let first = line.chars().next();
                        let (marker, rest) = match first {
                            Some(c @ ('+' | '-')) => (Some(c), &line[c.len_utf8()..]),
                            Some(' ') => (None, &line[1..]),
                            _ => (None, *line),
                        };
                        let color = match marker {
                            Some('+') => self.pal.good,
                            Some('-') => self.pal.bad,
                            _ => self.pal.muted,
                        };
                        if let Some(c) = marker {
                            lr = lr
                                .fill(if c == '+' {
                                    self.pal.good.alpha(0.10)
                                } else {
                                    self.pal.bad.alpha(0.10)
                                })
                                .child(text(c.to_string()).font(style).color(color).w(12.0));
                        }
                        for tok in tokenize(rest, *lang) {
                            lr = lr.child(
                                text(tok.text)
                                    .font(style)
                                    .color(token_color(tok.kind, self.syn)),
                            );
                        }
                    } else {
                        if emphasized {
                            lr = lr.fill(self.pal.accent.alpha(0.08));
                        }
                        for tok in tokenize(line, *lang) {
                            lr = lr.child(
                                text(tok.text)
                                    .font(style)
                                    .color(token_color(tok.kind, self.syn)),
                            );
                        }
                    }
                    body = body.child(lr.key(self.key_suffix(&format!("line-{n}"))));
                }
                body
            }
            Pane::Bullets { items } => {
                let mut list = col().w_full().gap(10.0);
                for (n, (term, desc)) in items.iter().enumerate() {
                    if n > 0 {
                        list = list.child(el().w_full().h(1.0).fill(self.pal.line));
                    }
                    list = list.child(
                        col()
                            .w_full()
                            .gap(3.0)
                            .child(text(*term).font(theme::ITEM).color(self.pal.text).wrap())
                            .child(rich_text(desc, theme::SMALL, self.pal.muted, self.pal).wrap()),
                    );
                }
                list
            }
            Pane::Bars { unit, items } => {
                let max = items.iter().map(|(_, v)| *v).fold(0.0f32, f32::max);
                let label_w = 104.0f32;
                let value_w = 48.0f32;
                let track_w = (self.inner_w - label_w - value_w - 16.0).max(20.0);
                let mut rows = col().w_full().gap(10.0);
                for (label, value) in items.iter() {
                    let fraction = if max > 0.0 {
                        (*value / max).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    rows = rows.child(
                        row()
                            .w_full()
                            .h(24.0)
                            .items_center()
                            .gap(0.0)
                            .child(
                                text(*label)
                                    .font(theme::SMALL)
                                    .color(self.pal.text)
                                    .w(label_w),
                            )
                            .child(
                                col()
                                    .w(track_w)
                                    .h(14.0)
                                    .radius(7.0)
                                    .fill(self.pal.bg)
                                    .justify_center()
                                    .child(
                                        el().h(14.0)
                                            .w((track_w * fraction).max(2.0))
                                            .radius(7.0)
                                            .fill(self.pal.accent),
                                    ),
                            )
                            .child(el().w(16.0))
                            .child(
                                text(format!("{value:.0}{unit}"))
                                    .font(theme::SMALL)
                                    .color(self.pal.muted)
                                    .w(value_w),
                            ),
                    );
                }
                rows
            }
            Pane::Line {
                unit,
                labels,
                series,
                scatter,
            } => self.line_pane(unit, labels, series, *scatter),
            Pane::Table { headers, rows } => {
                let cols = headers.len() as f32;
                let col_w = self.inner_w / cols.max(1.0);
                let mut body = col().w_full().gap(0.0);
                let mut header_row = row().w_full().h(30.0).items_center();
                for header in headers.iter() {
                    header_row = header_row.child(
                        text(header.to_uppercase())
                            .font(theme::KICKER)
                            .color(self.pal.accent)
                            .w(col_w)
                            .truncate(),
                    );
                }
                body = body
                    .child(header_row)
                    .child(el().w_full().h(1.0).fill(self.pal.line));
                for row_data in rows.iter() {
                    let mut row_el = row().w_full().h(30.0).items_center();
                    for cell in row_data.iter() {
                        row_el = row_el.child(
                            text(*cell)
                                .font(theme::SMALL)
                                .color(self.pal.text)
                                .w(col_w)
                                .truncate(),
                        );
                    }
                    body = body
                        .child(row_el)
                        .child(el().w_full().h(1.0).fill(self.pal.line.alpha(0.6)));
                }
                body
            }
            Pane::Mermaid { source } => {
                let mut style = mermaid_style(self.pal);
                style.max_width = self.inner_w.max(160.0);
                match rune_mermaid::try_render_drawing(
                    source,
                    &style,
                    rune_mermaid::Hover::Off,
                    self.pal.text,
                ) {
                    Ok(drawing) => {
                        let [w, h] = drawing.size;
                        let scale = (self.inner_w / w.max(1.0))
                            .min(self.inner_h / h.max(1.0))
                            .min(1.0);
                        let vw = (w * scale).max(1.0);
                        let vh = (h * scale).max(1.0);
                        col()
                            .w_full()
                            .h_full()
                            .justify_center()
                            .items_center()
                            .child(
                                el().key(self.key_suffix("mermaid"))
                                    .size(vw, vh)
                                    .clip_soft(0.0)
                                    .child(
                                        drawing.el.absolute(0.0, 0.0).origin(0.0, 0.0).scale(scale),
                                    ),
                            )
                    }
                    Err(err) => col()
                        .w_full()
                        .h_full()
                        .justify_center()
                        .items_center()
                        .child(
                            text(format!("Mermaid error: {err}"))
                                .font(theme::MONO_SMALL)
                                .color(self.pal.bad)
                                .wrap(),
                        ),
                }
            }
            Pane::Image { asset, alt, fit } => {
                let loaded = cached_pixels(self.deck, asset);
                let dims = loaded.as_ref().map(|(_, w, h)| (*w, *h));
                let (iw, ih) = fitted_size(dims, *fit, self.inner_w, self.inner_h);
                match loaded {
                    Some((pixels, _, _)) => {
                        let key = self.key_suffix("image");
                        crate::pdf_vector::note_image(&key, &pixels);
                        col()
                            .w_full()
                            .h_full()
                            .justify_center()
                            .items_center()
                            .child(
                                el().key(key)
                                    .size(iw, ih)
                                    .radius(8.0)
                                    .clip_soft(8.0)
                                    .pixels_fit(&pixels, SurfaceFit::Fit)
                                    .role("img")
                                    .label(*alt),
                            )
                    }
                    None => col()
                        .w_full()
                        .h_full()
                        .justify_center()
                        .items_center()
                        .child(
                            text("image unavailable")
                                .font(theme::SMALL)
                                .color(self.pal.bad),
                        ),
                }
            }
            Pane::KpiGrid { items } => {
                let n = items.len() as f32;
                let gap = 12.0;
                let card_h = (self.inner_h - gap * (n - 1.0).max(0.0)) / n.max(1.0);
                let single = items.len() == 1;
                let single_hero = single && items[0].trend.is_empty() && self.inner_h >= 150.0;
                let value_style = if single_hero {
                    theme::KPI_VALUE
                } else {
                    theme::H2
                };
                let label_style = if single_hero {
                    theme::BODY
                } else {
                    theme::SMALL
                };
                let mut grid = col().w_full().gap(gap);
                for (k, item) in items.iter().enumerate() {
                    let accent = tone_color(item.tone, self.pal);
                    let mut headline = row().items_center().gap(8.0);
                    if !item.icon.is_empty() {
                        headline = headline.child(crate::icons::icon(&item.icon, 20.0, accent));
                    }
                    headline = headline.child(
                        text(item.value)
                            .font(value_style)
                            .color(self.pal.text)
                            .font_features([(*b"tnum", 1u16)]),
                    );
                    if !item.delta.is_empty() {
                        headline =
                            headline.child(text(item.delta).font(theme::SMALL).color(accent));
                    }
                    let base = if single { shadowed(col()) } else { col() };
                    let mut card = base
                        .w_full()
                        .h(card_h)
                        .padding(14.0)
                        .radius(10.0)
                        .fill(if single { self.pal.panel } else { self.pal.bg })
                        .border(1.0, self.pal.line)
                        .justify_center()
                        .gap(4.0)
                        .child(headline)
                        .child(
                            text(item.label)
                                .font(label_style)
                                .color(self.pal.muted)
                                .wrap(),
                        );
                    if !item.trend.is_empty() && card_h > 110.0 {
                        let shape =
                            mini_spark(&item.trend, self.inner_w - 28.0, 24.0, accent, self.pal.bg);
                        let key = self.key_suffix(&format!("kpi-spark-{k}"));
                        crate::pdf_vector::note_shape(&key, &shape);
                        card =
                            card.child(el().w(self.inner_w - 28.0).h(24.0).shape(shape).key(key));
                    }
                    grid = grid.child(card);
                }
                grid
            }
            Pane::Stat {
                value,
                label,
                trend,
            } => {
                let (value_style, label_style, trend_h) = if self.inner_h >= 240.0 {
                    (theme::DISPLAY, theme::BODY, 44.0)
                } else if self.inner_h >= 150.0 {
                    (theme::KPI_VALUE, theme::SMALL, 30.0)
                } else {
                    (theme::H2, theme::SMALL, 16.0)
                };
                let mut body = col().w_full().h_full().justify_center().gap(6.0);
                body = body
                    .child(text(*value).font(value_style).color(self.pal.text))
                    .child(text(*label).font(label_style).color(self.pal.muted).wrap());
                if !trend.is_empty() {
                    let shape = mini_spark(
                        trend,
                        self.inner_w,
                        trend_h,
                        self.pal.accent,
                        self.pal.panel,
                    );
                    let key = self.key_suffix("stat-spark");
                    crate::pdf_vector::note_shape(&key, &shape);
                    body = body.child(el().w(self.inner_w).h(trend_h).shape(shape).key(key));
                }
                body
            }
            Pane::Callout {
                tone,
                icon,
                title,
                body,
            } => {
                let accent = tone_color(*tone, self.pal);
                let mut header = row().w_full().items_center().gap(8.0);
                if !icon.is_empty() {
                    header = header.child(crate::icons::icon(icon, 22.0, accent));
                }
                header = header.child(text(*title).font(theme::ITEM).color(self.pal.text).wrap());
                col()
                    .w_full()
                    .h_full()
                    .padding(18.0)
                    .radius(12.0)
                    .fill(accent.alpha(0.09))
                    .border(1.0, accent.alpha(0.28))
                    .justify_center()
                    .gap(6.0)
                    .child(header)
                    .child(rich_text(body, theme::SMALL, self.pal.muted, self.pal).wrap())
            }
        };
        if bare {
            let mut surface = el()
                .key(self.key())
                .w(self.width)
                .h(self.height)
                .clip_soft(12.0);
            if !matches!(pane, Pane::Callout { .. }) {
                surface = surface.padding(18.0);
            }
            surface.child(body)
        } else {
            card.child(body)
        }
    }

    fn line_pane(
        &self,
        unit: &str,
        labels: &[&str],
        series: &[(&str, &[f32])],
        scatter: bool,
    ) -> El {
        let mut legend = row().w_full().items_center().gap(14.0);
        for (s, (label, _)) in series.iter().enumerate() {
            legend = legend.child(
                row()
                    .items_center()
                    .gap(6.0)
                    .child(
                        el().size(8.0, 8.0)
                            .radius(4.0)
                            .fill(series_color(s, self.pal)),
                    )
                    .child(text(*label).font(theme::SMALL).color(self.pal.muted)),
            );
        }
        if !unit.is_empty() {
            legend = legend.child(el().grow(1.0)).child(
                text(unit.to_string())
                    .font(theme::SMALL)
                    .color(self.pal.dim),
            );
        }
        let plot_h = (self.inner_h - 18.0 - 18.0 - 12.0).max(80.0);
        let pad_l = 34.0f32;
        let pad_r = 10.0f32;
        let pad_t = 8.0f32;
        let pad_b = 6.0f32;
        let plot_w = (self.inner_w - pad_l - pad_r).max(40.0);
        let usable_h = (plot_h - pad_t - pad_b).max(20.0);
        let max = series
            .iter()
            .flat_map(|(_, values)| values.iter().copied())
            .fold(0.0f32, f32::max);
        let step = super::data::nice_step(max / 2.0);
        let top = if max > 0.0 { step * 2.0 } else { 1.0 };
        let scale_y = if top > 0.0 { 1.0 / top } else { 0.0 };
        let mut shape = Shape::new().view_box(self.inner_w, plot_h);
        for tick in 0..=2 {
            let y = pad_t + usable_h * tick as f32 / 2.0;
            shape = shape.rect([pad_l, y, plot_w, 1.0], self.pal.line.alpha(0.5));
        }
        let mut coords: Vec<Vec<[f32; 2]>> = Vec::new();
        for (_, values) in series.iter() {
            let n = values.len();
            let points: Vec<[f32; 2]> = values
                .iter()
                .enumerate()
                .map(|(k, value)| {
                    let x = if n <= 1 {
                        pad_l + plot_w / 2.0
                    } else {
                        pad_l + plot_w * k as f32 / (n - 1) as f32
                    };
                    let y = pad_t + usable_h - (value * scale_y).clamp(0.0, 1.0) * usable_h;
                    [x, y]
                })
                .collect();
            coords.push(points);
        }
        for (s, points) in coords.iter().enumerate() {
            let color = series_color(s, self.pal);
            if !scatter && points.len() >= 2 {
                if series.len() == 1 {
                    let mut area = points.clone();
                    area.push([pad_l + plot_w, pad_t + usable_h]);
                    area.push([pad_l, pad_t + usable_h]);
                    shape = shape.fill(area, color.alpha(0.08));
                }
                shape = shape.stroke(points.clone(), 2.5, color);
            }
            for point in points {
                shape = shape.fill(
                    dot(*point, 4.5),
                    if scatter { color } else { self.pal.panel },
                );
                if !scatter {
                    shape = shape.fill(dot(*point, 2.8), color);
                }
            }
        }
        let key = self.key_suffix("line");
        crate::pdf_vector::note_shape(&key, &shape);
        let chart_h = plot_h;
        let mut chart_el = el()
            .w_full()
            .h(chart_h)
            .child(el().w_full().h(chart_h).shape(shape).key(key));
        for tick in 0..=2 {
            let y = pad_t + usable_h * tick as f32 / 2.0;
            let value = top * (1.0 - tick as f32 / 2.0);
            chart_el = chart_el.child(
                row()
                    .absolute(0.0, (y - 9.0).max(0.0))
                    .w(pad_l - 6.0)
                    .justify_end()
                    .child(
                        text(super::data::tick_label(value, step))
                            .font(theme::SMALL)
                            .color(self.pal.dim),
                    ),
            );
        }
        let mut body = col().w_full().gap(6.0).child(legend);
        body = body.child(chart_el);
        let mut xlabels = row().w_full().pl(pad_l).pr(pad_r).justify_between();
        for label in labels {
            xlabels = xlabels.child(text(*label).font(theme::SMALL).color(self.pal.dim));
        }
        body.child(xlabels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeKind;

    #[test]
    fn pane_context_formats_split_and_bento_keys_and_inner_box() {
        let pal = theme::dark();
        let syn = theme::syntax_for(ThemeKind::Dark);
        let deck = crate::deck::builtin();
        let left = PaneContext::new(deck, 2, "left", 300.0, 200.0, &pal, &syn);
        assert_eq!(left.key(), "s2-pane-left");
        assert_eq!(left.key_suffix("mermaid"), "s2-pane-left-mermaid");
        assert_eq!(left.key_suffix("line-3"), "s2-pane-left-line-3");
        assert_eq!((left.inner_w, left.inner_h), (264.0, 164.0));
        let bento = PaneContext::new(deck, 0, "bento-4", 400.0, 240.0, &pal, &syn);
        assert_eq!(bento.key(), "s0-pane-bento-4");
        assert_eq!(bento.key_suffix("image"), "s0-pane-bento-4-image");
        assert_eq!((bento.inner_w, bento.inner_h), (364.0, 204.0));
    }
}
