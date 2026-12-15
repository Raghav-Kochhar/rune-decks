//! Icon-headed pillar cards: 2-6 symmetric cards in one or two rows, inheriting the canvas style.

use rune::{El, col, el, row, text};

use super::*;
use crate::deck::{CARD_GAP, CardItem};

#[allow(clippy::too_many_arguments)]
pub(super) fn cards_slide(
    i: usize,
    kicker_s: &str,
    title: &str,
    items: &[CardItem],
    note: &str,
    pal: &Pal,
) -> El {
    let (cols, rows) = crate::deck::cards_grid(items.len());
    let (card_w, card_h) = crate::deck::card_size(cols, rows);
    let mut grid = col().w_full().gap(CARD_GAP);
    let mut index = 0usize;
    for _ in 0..rows {
        let mut row_el = row().w_full().gap(CARD_GAP);
        for _ in 0..cols {
            if index >= items.len() {
                break;
            }
            let item = &items[index];
            index += 1;
            let accent = tone_color(item.tone, pal);
            let mut card = shadowed(col())
                .w(card_w)
                .h(card_h)
                .padding(22.0)
                .radius(16.0)
                .fill(pal.panel)
                .border(
                    if item.featured { 2.0 } else { 1.0 },
                    if item.featured { accent } else { pal.line },
                );
            let mut body = col().w_full().gap(10.0);
            if !item.icon.is_empty() || !item.badge.is_empty() {
                let mut top = row().w_full().items_center().gap(10.0);
                if !item.icon.is_empty() {
                    let size = if rows == 1 { 28.0 } else { 24.0 };
                    top = top.child(crate::icons::icon(item.icon, size, accent));
                }
                if !item.badge.is_empty() {
                    top = top.child(el().grow(1.0)).child(
                        row()
                            .px(8.0)
                            .h(22.0)
                            .radius(11.0)
                            .fill(accent.alpha(0.14))
                            .items_center()
                            .child(
                                text(item.badge.to_uppercase())
                                    .font(theme::SMALL)
                                    .color(accent),
                            ),
                    );
                }
                body = body.child(top);
            }
            body = body.child(
                text(item.title)
                    .font(pal.display_font(theme::H2))
                    .color(pal.text)
                    .wrap(),
            );
            if !item.body.is_empty() {
                body = body.child(
                    rich_text(
                        item.body,
                        if rows == 1 { theme::BODY } else { theme::SMALL },
                        pal.muted,
                        pal,
                    )
                    .wrap(),
                );
            }
            card = card.child(body);
            row_el = row_el.child(card);
        }
        grid = grid.child(row_el);
    }
    let mut stack = content(i);
    if !kicker_s.is_empty() {
        stack = stack.child(kicker(pal, kicker_s)).child(el().h(16.0));
    }
    stack = stack
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(24.0))
        .child(grid);
    if !note.is_empty() {
        stack = stack
            .child(el().h(12.0))
            .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap());
    }
    stack
}
