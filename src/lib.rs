//! A native technical deck built on Rune: slides as typed data, rendered by one view function,
//! addressable headlessly and audited by its own layout budgets.

#![forbid(unsafe_code)]

pub mod asset;
pub mod captions;
pub mod charts;
pub mod cli;
pub mod code;
pub mod contract;
pub mod deck;
pub mod diff;
pub mod grid;
pub mod icons;
pub mod import;
pub mod math;
pub mod math_inline;
pub mod model;
pub mod pdf;
pub mod pdf_vector;
pub mod pngdiff;
pub mod render;
pub mod rhythm;
pub mod rich;
pub mod sha256;
pub mod theme;
pub mod theme_file;
pub mod view;
pub mod zip;

pub use deck::{H, W};
pub use view::{view, view_audit};

pub const TITLE: &str = "Rune Deck";

/// Every face the app ships: Inter weights, IBM Plex Mono, Lucide icons and STIX Two Math.
pub const EMBEDDED_FONTS: &[&[u8]] = &[
    include_bytes!("../../rune-src/crates/rune/assets/Inter-Regular.ttf"),
    include_bytes!("../../rune-src/crates/rune/assets/Inter-Medium.ttf"),
    include_bytes!("../../rune-src/crates/rune/assets/Inter-SemiBold.ttf"),
    include_bytes!("../../rune-src/crates/rune/assets/IBMPlexMono-Regular.ttf"),
    lucide_icons::LUCIDE_FONT_BYTES,
    latex_rust::STIX_TWO_MATH_OTF,
    include_bytes!("../assets/DejaVuSans.ttf"),
];

/// Sans and mono families a runtime should use for this deck, honoring brand-kit body/mono
/// faces and falling back to the bundled Inter and IBM Plex Mono.
pub fn deck_font_families(deck: &Deck) -> (&'static str, &'static str) {
    match deck.brand {
        Some(brand) => (
            brand.fonts.body.map(|face| face.family).unwrap_or("Inter"),
            brand
                .fonts
                .mono
                .map(|face| face.family)
                .unwrap_or("IBM Plex Mono"),
        ),
        None => ("Inter", "IBM Plex Mono"),
    }
}

/// Register the shipped faces with Rune's text stack and disable host system fonts, so layout,
/// headless inspections and vector PDFs match across operating systems and machines.
pub fn use_embedded_fonts() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for bytes in EMBEDDED_FONTS {
            let _ = rune::text::add_static_font(bytes);
        }
        rune::text::set_system_fonts(false);
    });
}

/// Register a deck's brand-kit faces with Rune's text stack for headless audits and exports.
pub fn register_deck_fonts(deck: &Deck) {
    if let Some(brand) = deck.brand {
        for face in brand.fonts.iter() {
            let _ = rune::text::add_static_font(face.bytes);
        }
    }
}

use std::cell::Cell;

use crate::deck::Deck;

#[derive(Clone, Debug)]
pub struct State {
    /// The deck this run presents: the built-in one, or a `deck.json` loaded at startup.
    pub deck: &'static Deck,
    pub idx: usize,
    /// The slide we just left, used by fade transitions to keep the outgoing frame opaque
    /// underneath the incoming one instead of exposing the stage mid-crossfade.
    pub previous: Option<usize>,
    /// Reveal step within the current slide. `0` is the slide's first state; a slide with no
    /// reveal steps only ever has step 0.
    pub step: usize,
    /// The fit zoom the view applied on its last run. `Cx::window_size` is reported in the space
    /// of the zoom already applied, so multiplying it back by this recovers device points and
    /// keeps the computation a fixed point instead of an oscillation.
    pub zoom: Cell<f32>,
    /// The slide highlighted in the overview, when it is open.
    pub overview: Option<usize>,
    /// Presentation blackout: the window is pure black until the presenter toggles it back.
    pub blackout: bool,
    /// Digits typed after `G`, before Enter commits a jump.
    pub goto: Option<String>,
}

/// Cards per row in the overview grid.
pub const OVERVIEW_COLS: isize = 3;

impl Default for State {
    fn default() -> Self {
        Self::with_deck(crate::deck::builtin(), 0)
    }
}

impl State {
    pub fn with_deck(deck: &'static Deck, idx: usize) -> Self {
        // Direct runtime construction (tests, audits, PDF export) bypasses AppSpec::fonts, so
        // register the shipped faces here too; the initializer runs once per process.
        use_embedded_fonts();
        Self {
            deck,
            idx: idx.min(deck.slides.len().saturating_sub(1)),
            previous: None,
            step: 0,
            zoom: Cell::new(1.0),
            overview: None,
            blackout: false,
            goto: None,
        }
    }

    /// The built-in deck at a slide, for tests and the fixed scenes.
    pub fn at(idx: usize) -> Self {
        Self::with_deck(crate::deck::builtin(), idx)
    }

    /// The deck this process should present. `DECK_FILE` (or `./deck.json`) is parsed before the
    /// window opens; `DECK_SLIDE=N` starts on slide N, fully revealed, for per-slide exports.
    pub fn startup() -> Result<Self, String> {
        use_embedded_fonts();
        let deck = crate::deck::startup()?;
        let mut state = Self::with_deck(deck, 0);
        if let Some(raw) = std::env::var_os("DECK_SLIDE") {
            let text = raw
                .to_str()
                .ok_or_else(|| "DECK_SLIDE must be UTF-8".to_string())?;
            let number: usize = text
                .parse()
                .map_err(|_| format!("DECK_SLIDE must be a 1-based slide number, got `{text}`"))?;
            if number == 0 {
                return Err("DECK_SLIDE is 1-based; slide 1 is the first".into());
            }
            state.goto(number - 1);
            state.step = state.deck.slides[state.idx].max_step();
        }
        if let Some(raw) = std::env::var_os("DECK_STEP") {
            let text = raw
                .to_str()
                .ok_or_else(|| "DECK_STEP must be UTF-8".to_string())?;
            let step: usize = text
                .parse()
                .map_err(|_| format!("DECK_STEP must be a 0-based reveal step, got `{text}`"))?;
            state.step = step.min(state.deck.slides[state.idx].max_step());
        }
        Ok(state)
    }

    fn len(&self) -> usize {
        self.deck.slides.len()
    }

    /// The next reveal step, or the next slide when this one is fully revealed.
    pub fn next(&mut self) {
        if self.step < self.deck.slides[self.idx].max_step() {
            self.step += 1;
        } else if self.idx + 1 < self.len() {
            self.previous = Some(self.idx);
            self.idx += 1;
            self.step = 0;
        }
    }

    /// The previous reveal step; from a slide's first state, the previous slide fully revealed.
    pub fn prev(&mut self) {
        if self.step > 0 {
            self.step -= 1;
        } else if self.idx > 0 {
            self.previous = Some(self.idx);
            self.idx -= 1;
            self.step = self.deck.slides[self.idx].max_step();
        }
    }

    /// Jump to a slide's first state.
    pub fn goto(&mut self, idx: usize) {
        let next = idx.min(self.len().saturating_sub(1));
        if next != self.idx {
            self.previous = Some(self.idx);
        }
        self.idx = next;
        self.step = 0;
    }

    /// Jump to the last slide, fully revealed.
    pub fn last(&mut self) {
        let next = self.len().saturating_sub(1);
        if next != self.idx {
            self.previous = Some(self.idx);
        }
        self.idx = next;
        self.step = self.deck.slides[self.idx].max_step();
    }

    /// Open the overview on the current slide.
    pub fn open_overview(&mut self) {
        self.overview = Some(self.idx);
    }

    pub fn close_overview(&mut self) {
        self.overview = None;
    }

    /// Move the overview selection, clamped to the deck.
    pub fn overview_move(&mut self, dx: isize, dy: isize) {
        if let Some(selected) = self.overview {
            let last = self.len().saturating_sub(1) as isize;
            let mut next = selected as isize;
            if dx != 0 {
                next = (next + dx).clamp(0, last);
            }
            if dy != 0 {
                next = (next + dy * OVERVIEW_COLS).clamp(0, last);
            }
            self.overview = Some(next as usize);
        }
    }

    /// Open the highlighted slide, fully revealed: an overview jump is non-linear, so a presenter
    /// answering a question lands on the finished slide rather than its first build step.
    pub fn commit_overview(&mut self) -> bool {
        let Some(index) = self.overview.take() else {
            return false;
        };
        let next = index.min(self.len().saturating_sub(1));
        if next != self.idx {
            self.previous = Some(self.idx);
        }
        self.idx = next;
        self.step = self.deck.slides[self.idx].max_step();
        true
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;

    fn slides() -> &'static [crate::deck::Slide] {
        crate::deck::builtin().slides
    }

    #[test]
    fn navigation_clamps_at_both_ends() {
        let mut s = State::default();
        s.prev();
        assert_eq!((s.idx, s.step), (0, 0));
        for _ in 0..128 {
            s.next();
        }
        assert_eq!(s.idx, slides().len() - 1);
        s.goto(3);
        assert_eq!((s.idx, s.step), (3, 0));
        s.goto(9_000);
        assert_eq!(s.idx, slides().len() - 1);
    }

    #[test]
    fn a_slide_reveals_every_step_before_the_deck_advances() {
        let mut s = State::at(2);
        let max = slides()[2].max_step();
        assert!(max > 0, "fixture expects a stepped slide at index 2");
        for step in 1..=max {
            s.next();
            assert_eq!((s.idx, s.step), (2, step));
        }
        s.next();
        assert_eq!(
            (s.idx, s.step),
            (3, 0),
            "advancing leaves a fully revealed slide"
        );
    }

    #[test]
    fn backing_into_a_slide_lands_on_its_last_step() {
        let mut s = State::at(3);
        s.prev();
        assert_eq!((s.idx, s.step), (2, slides()[2].max_step()));
        s.prev();
        assert_eq!((s.idx, s.step), (2, slides()[2].max_step() - 1));
    }

    #[test]
    fn overview_selection_clamps_and_commits_to_a_finished_slide() {
        let mut s = State::at(3);
        s.open_overview();
        assert_eq!(s.overview, Some(3));

        s.overview_move(-1, 0);
        assert_eq!(s.overview, Some(2));
        s.overview_move(0, 1);
        assert_eq!(s.overview, Some(5));
        s.overview_move(0, -1);
        assert_eq!(s.overview, Some(2));

        for _ in 0..20 {
            s.overview_move(1, 0);
        }
        assert_eq!(s.overview, Some(slides().len() - 1));
        s.overview_move(0, 1);
        assert_eq!(s.overview, Some(slides().len() - 1), "row moves clamp too");

        s.overview = Some(6);
        assert!(s.commit_overview());
        assert_eq!((s.idx, s.step), (6, slides()[6].max_step()));
        assert_eq!(s.overview, None);

        assert!(
            !s.commit_overview(),
            "committing a closed overview does nothing"
        );
    }

    #[test]
    fn end_lands_on_a_fully_revealed_last_slide() {
        let mut s = State::default();
        s.last();
        let last = slides().len() - 1;
        assert_eq!((s.idx, s.step), (last, slides()[last].max_step()));
    }
}
