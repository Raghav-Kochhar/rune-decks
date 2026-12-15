//! Bento grid: typed panes placed on an integer grid inside the same content-safe frame.

use rune::{El, el};

use super::*;
use crate::deck::{BentoCell, Deck};
use crate::theme::{Pal, Syn};

#[allow(clippy::too_many_arguments)]
pub(super) fn bento_slide(
    deck: &Deck,
    i: usize,
    kicker_s: &str,
    title: &str,
    cols: usize,
    rows: usize,
    cells: &[BentoCell],
    note: &str,
    pal: &Pal,
    syn: &Syn,
) -> El {
    let body_h = crate::deck::split_pane_height(title);
    let mut grid = el().key(format!("s{i}-bento")).w_full().h(body_h);
    for (k, cell) in cells.iter().enumerate() {
        let (x, y, w, h) = crate::deck::bento_cell_rect(
            cols,
            rows,
            title,
            cell.col,
            cell.row,
            cell.col_span,
            cell.row_span,
        );
        grid = grid.child(el().absolute(x, y).w(w).h(h).child(
            PaneContext::new(deck, i, &format!("bento-{k}"), w, h, pal, syn).render(&cell.pane),
        ));
    }
    pane_slide_stack(i, kicker_s, title, grid, note, pal)
}
