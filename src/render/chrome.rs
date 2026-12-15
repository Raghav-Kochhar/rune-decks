//! Overview grid, slide chrome, progress bar and wireframe thumbnails.

use rune::{El, col, el, row, text};

use crate::State;
use crate::deck::{Deck, H, Slide, W};
use crate::theme::{self, Pal};
/// The slide picker: every slide as a card, the highlighted one ringed in the accent.
pub(super) fn overview(s: &State, pal: &Pal) -> El {
    let selected = s.overview.unwrap_or(s.idx);
    let total = s.deck.slides.len();
    let page_start = (selected / crate::OVERVIEW_PAGE_SIZE) * crate::OVERVIEW_PAGE_SIZE;
    let page_end = (page_start + crate::OVERVIEW_PAGE_SIZE).min(total);
    let mut grid = col().gap(14.0).items_center();
    let mut first = page_start;
    while first < page_end {
        let mut row = row().gap(14.0);
        for i in first..(first + 3).min(page_end) {
            row = row.child(overview_card(s.deck, i, i == selected, pal));
        }
        grid = grid.child(row);
        first += 3;
    }
    let hint = if total > crate::OVERVIEW_PAGE_SIZE {
        let page = page_start / crate::OVERVIEW_PAGE_SIZE + 1;
        let pages = total.div_ceil(crate::OVERVIEW_PAGE_SIZE);
        format!(
            "Slides {}-{} of {total}   Page {page} / {pages}   Arrows select   Enter opens   Esc closes",
            page_start + 1,
            page_end
        )
    } else {
        "Arrows select   Enter opens   Esc closes".to_string()
    };
    el().absolute(0.0, 0.0)
        .size(W, H)
        .child(el().absolute(0.0, 0.0).size(W, H).fill(pal.bg))
        .child(
            col()
                .absolute(0.0, 0.0)
                .size(W, H)
                .center()
                .gap(20.0)
                .child(text(s.deck.title).font(theme::KICKER).color(pal.accent))
                .child(grid),
        )
        .child(
            row()
                .absolute(theme::MARGIN_X, 24.0)
                .child(text(hint).font(theme::SMALL).color(pal.dim)),
        )
}

pub(super) fn overview_card(deck: &Deck, i: usize, selected: bool, pal: &Pal) -> El {
    let accent = if selected { pal.accent } else { pal.line };
    let thumb = el()
        .key(format!("ov-thumb-{i}"))
        .size(78.0, 48.0)
        .radius(6.0)
        .fill(pal.bg)
        .border(1.0, pal.line)
        .padding(7.0)
        .child(mini_wireframe(&deck.slides[i], pal, accent));
    row()
        .key(format!("ov-card-{i}"))
        .w(336.0)
        .h(92.0)
        .items_center()
        .gap(12.0)
        .padding(12.0)
        .fill(pal.panel)
        .radius(12.0)
        .border(
            if selected { 2.0 } else { 1.0 },
            if selected { pal.accent } else { pal.line },
        )
        .child(thumb)
        .child(
            col()
                .w(210.0)
                .gap(4.0)
                .child(
                    text(format!("{:02}", i + 1))
                        .font(theme::NUM)
                        .color(if selected { pal.accent } else { pal.dim }),
                )
                .child(
                    text(deck.slides[i].label())
                        .w(206.0)
                        .font(theme::SMALL)
                        .color(if selected { pal.text } else { pal.muted })
                        .wrap()
                        .max_lines(2),
                ),
        )
}

/// A compact wireframe hint of the slide's layout, drawn with plain boxes so the overview
/// stays cheap and legible at thumbnail scale.
pub(super) fn mini_wireframe(slide: &Slide, pal: &Pal, accent: rune::Color) -> El {
    let kind = slide.kind();
    let bar = |w: f32, h: f32, color: rune::Color| el().w(w).h(h).radius(1.0).fill(color);
    match kind {
        "bars" | "stacked" | "area" | "waterfall" | "heatmap" | "donut" | "line" => {
            let heights: &[f32] = match kind {
                "donut" => &[16.0, 22.0, 12.0],
                "area" | "line" => &[8.0, 16.0, 24.0],
                "heatmap" => &[10.0, 18.0, 14.0],
                _ => &[12.0, 26.0, 18.0],
            };
            let mut out = row().w_full().h_full().items_end().gap(4.0);
            for (n, height) in heights.iter().enumerate() {
                out = out.child(bar(
                    16.0,
                    *height,
                    if n == 1 {
                        accent
                    } else {
                        pal.muted.alpha(0.55)
                    },
                ));
            }
            out
        }
        "bullets" | "agenda" | "timeline" | "kpi_grid" => {
            let mut out = col().w_full().gap(5.0);
            for n in 0..3 {
                out = out.child(bar(
                    if n == 0 { 48.0 } else { 62.0 },
                    4.0,
                    if n == 0 {
                        accent
                    } else {
                        pal.muted.alpha(0.55)
                    },
                ));
            }
            out
        }
        "code" | "diff" | "table" => {
            let mut out = col().w_full().gap(4.0);
            for n in 0..4 {
                out = out.child(bar(
                    if n == 0 {
                        54.0
                    } else {
                        40.0 + (n as f32) * 6.0
                    },
                    2.0,
                    if n == 0 { accent } else { pal.muted.alpha(0.5) },
                ));
            }
            out
        }
        "diagram" | "mermaid" | "flow" => {
            let mut out = row().w_full().h_full().items_center().gap(3.0);
            for n in 0..3 {
                out = out.child(
                    el().w(18.0)
                        .h(18.0)
                        .radius(3.0)
                        .border(1.0, if n == 1 { accent } else { pal.muted }),
                );
            }
            out
        }
        "cover" | "statement" | "section" | "quote" | "end" => col()
            .w_full()
            .h_full()
            .justify_center()
            .gap(5.0)
            .child(bar(54.0, 6.0, pal.text.alpha(0.8)))
            .child(bar(38.0, 3.0, accent)),
        _ => col()
            .w_full()
            .gap(4.0)
            .child(bar(56.0, 5.0, accent))
            .child(bar(64.0, 3.0, pal.muted.alpha(0.6)))
            .child(bar(48.0, 3.0, pal.muted.alpha(0.6))),
    }
}

pub(super) fn chrome(s: &State, pal: &Pal) -> El {
    let mode = s.deck.style(s.idx).chrome.unwrap_or_default();
    if mode == crate::deck::ChromeMode::None {
        return el().absolute(0.0, 0.0).size(W, H).inert();
    }
    let n = s.deck.slides.len() as f32;
    let frac = (s.idx + 1) as f32 / n;
    let steps = s.deck.slides[s.idx].max_step();
    let counter = if steps == 0 {
        format!("{:02} / {:02}", s.idx + 1, s.deck.slides.len())
    } else {
        format!(
            "{:02} / {:02}   {}/{}",
            s.idx + 1,
            s.deck.slides.len(),
            s.step + 1,
            steps + 1
        )
    };
    let citations = s.deck.citations(s.idx);
    let footnotes = s.deck.footnotes(s.idx);
    let footer = if !footnotes.is_empty() {
        footnotes
            .iter()
            .enumerate()
            .map(|(n, footnote)| format!("{}. {footnote}", n + 1))
            .collect::<Vec<_>>()
            .join("   ")
    } else {
        citations
    };
    let brand = if footer.is_empty() {
        let label = match s.deck.brand {
            Some(kit) => kit.footer_label.to_uppercase(),
            None => "RUNE DECK".to_string(),
        };
        text(label).font(theme::KICKER).color(pal.dim)
    } else {
        // Footnotes and provenance replace the brand line at the same footer position.
        text(footer).font(theme::SMALL).color(pal.dim)
    };
    let mut out = el().absolute(0.0, 0.0).size(W, H).inert();
    if mode == crate::deck::ChromeMode::Full {
        out = out
            .child(
                el().absolute(theme::MARGIN_X, theme::FOOTER_Y)
                    .size(theme::CONTENT_W, 1.0)
                    .fill(pal.line),
            )
            .child(brand.absolute(theme::MARGIN_X, theme::FOOTER_Y + 12.0))
            .child(
                row()
                    .key("chrome-counter")
                    .absolute(W - theme::MARGIN_X - 220.0, theme::FOOTER_Y + 12.0)
                    .w(220.0)
                    .justify_end()
                    .dir(rune::Direction::Ltr)
                    .child(text(counter).font(theme::MONO_SMALL).color(pal.muted)),
            );
    }
    out = out
        .child(
            el().absolute(0.0, H - 2.0)
                .w(W)
                .h(2.0)
                .fill(pal.line.alpha(0.45)),
        )
        .child(
            el().absolute(0.0, H - 2.0)
                .w(W * frac)
                .h(2.0)
                .fill(pal.accent),
        );
    out
}
