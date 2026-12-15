//! The single `deck` executable: agent CLI, native presenter/renderer and CI contract gate.

#![forbid(unsafe_code)]

use std::path::Path;

use rune::{AppSpec, Key, KeyEvent, Tx};
use rune_deck::{H, State, TITLE, W, view};

macro_rules! scenes {
    ($(($f:ident, $name:literal, $i:literal)),* $(,)?) => {
        $(fn $f(s: &mut State) {
            let i = $i.min(s.deck.slides.len().saturating_sub(1));
            s.idx = i;
            s.step = s.deck.slides[i].max_step();
        })*
        static SCENES: &[(&str, fn(&mut State))] = &[$(($name, $f)),*];
    };
}

scenes! {
    (s01, "01-cover", 0),
    (s02, "02-statement", 1),
    (s03, "03-stack", 2),
    (s04, "04-hello", 3),
    (s05, "05-zero", 4),
    (s06, "06-trade", 5),
    (s07, "07-frame", 6),
    (s08, "08-instance", 7),
    (s09, "09-box", 8),
    (s10, "10-export", 9),
    (s11, "11-headless", 10),
    (s12, "12-scale", 11),
    (s13, "13-cost", 12),
    (s14, "14-end", 13),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nav {
    Next,
    Prev,
    First,
    Last,
}

/// The keys a presenter actually uses, independent of the runtime, so the mapping is testable.
fn nav_for(key: &Key) -> Option<Nav> {
    match key {
        Key::Right | Key::Down | Key::PageDown | Key::Enter => Some(Nav::Next),
        Key::Left | Key::Up | Key::PageUp | Key::Backspace => Some(Nav::Prev),
        Key::Home => Some(Nav::First),
        Key::End => Some(Nav::Last),
        // Space arrives as text, as it does in a browser.
        Key::Text(t) if t == " " => Some(Nav::Next),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OverKey {
    Close,
    Move(isize, isize),
    Commit,
}

/// What a key does while the overview is open. The overview owns the keyboard: anything else is
/// swallowed so a stray key cannot change the deck underneath it.
fn overview_action(key: &Key) -> Option<OverKey> {
    Some(match key {
        Key::Escape => OverKey::Close,
        Key::Left => OverKey::Move(-1, 0),
        Key::Right => OverKey::Move(1, 0),
        Key::Up => OverKey::Move(0, -1),
        Key::Down => OverKey::Move(0, 1),
        Key::Enter => OverKey::Commit,
        Key::Text(t) if t == " " => OverKey::Commit,
        Key::Text(t) if t.eq_ignore_ascii_case("o") => OverKey::Close,
        _ => return None,
    })
}

fn is_overview_key(key: &Key) -> bool {
    matches!(key, Key::Text(t) if t.eq_ignore_ascii_case("o"))
}

/// PowerPoint's blackout keys: `B` and `.`. `Escape` also brings the picture back.
fn is_blackout_key(key: &Key) -> bool {
    matches!(key, Key::Text(t) if t.eq_ignore_ascii_case("b") || t == ".")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GotoKey {
    Digit(char),
    Commit,
    Cancel,
    Back,
}

/// What a key does while `G` is waiting for a slide number.
fn goto_action(key: &Key) -> Option<GotoKey> {
    match key {
        Key::Text(t) if t.len() == 1 && t.chars().all(|c| c.is_ascii_digit()) => {
            Some(GotoKey::Digit(t.chars().next().expect("one char")))
        }
        Key::Enter => Some(GotoKey::Commit),
        Key::Escape => Some(GotoKey::Cancel),
        Key::Backspace => Some(GotoKey::Back),
        _ => None,
    }
}

fn is_goto_key(key: &Key) -> bool {
    matches!(key, Key::Text(t) if t.eq_ignore_ascii_case("g"))
}

/// `F` and `F11` toggle full screen through the runtime, which owns the window.
fn is_fullscreen_key(key: &Key) -> bool {
    match key {
        Key::Function(11) => true,
        Key::Text(t) => t.eq_ignore_ascii_case("f"),
        _ => false,
    }
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if is_fullscreen_key(&ev.key) {
        tx.toggle_full_screen();
        return true;
    }
    if s.goto.is_some() {
        match goto_action(&ev.key) {
            Some(GotoKey::Digit(digit)) => {
                if let Some(buffer) = &mut s.goto {
                    if buffer.len() < 2 {
                        buffer.push(digit);
                    }
                }
            }
            Some(GotoKey::Back) => {
                if let Some(buffer) = &mut s.goto {
                    buffer.pop();
                    if buffer.is_empty() {
                        s.goto = None;
                    }
                }
            }
            Some(GotoKey::Cancel) => s.goto = None,
            Some(GotoKey::Commit) => {
                let target = s
                    .goto
                    .as_deref()
                    .and_then(|text| text.parse::<usize>().ok());
                s.goto = None;
                if let Some(number) = target {
                    if number >= 1 {
                        s.goto(number.saturating_sub(1).min(s.deck.slides.len() - 1));
                    }
                }
            }
            None => {}
        }
        return true;
    }
    if is_goto_key(&ev.key) {
        s.goto = Some(String::new());
        return true;
    }
    if s.overview.is_some() {
        match overview_action(&ev.key) {
            Some(OverKey::Close) => s.close_overview(),
            Some(OverKey::Move(dx, dy)) => s.overview_move(dx, dy),
            Some(OverKey::Commit) => {
                s.commit_overview();
            }
            None => {}
        }
        return true;
    }
    if is_blackout_key(&ev.key) {
        s.blackout = !s.blackout;
        return true;
    }
    if s.blackout {
        // Any navigation key resumes the deck; other keys stay swallowed while dark.
        if matches!(ev.key, Key::Escape) {
            s.blackout = false;
            return true;
        }
        let Some(nav) = nav_for(&ev.key) else {
            return true;
        };
        s.blackout = false;
        match nav {
            Nav::Next => s.next(),
            Nav::Prev => s.prev(),
            Nav::First => s.goto(0),
            Nav::Last => s.last(),
        }
        return true;
    }
    if is_overview_key(&ev.key) {
        s.open_overview();
        return true;
    }
    let Some(nav) = nav_for(&ev.key) else {
        return false;
    };
    match nav {
        Nav::Next => s.next(),
        Nav::Prev => s.prev(),
        Nav::First => s.goto(0),
        Nav::Last => s.last(),
    }
    true
}

fn init() -> State {
    State::startup().expect("the deck was validated before run")
}

fn run_app() {
    rune_deck::use_embedded_fonts();
    // Parse the deck before the window opens, so a malformed file reports its line and column
    // instead of panicking inside a frame.
    let deck = match State::startup() {
        Ok(state) => state.deck,
        Err(e) => {
            eprintln!("deck: {e}");
            std::process::exit(2);
        }
    };
    // Scenes address the built-in fourteen by name; a loaded deck uses `DECK_SLIDE` instead, so a
    // stale scene name cannot quietly render the wrong slide.
    let scenes: &'static [(&'static str, fn(&mut State))] =
        if std::ptr::eq(deck, rune_deck::deck::builtin()) {
            SCENES
        } else {
            &[]
        };
    // Brand kits may bundle display/body/mono fonts; register them with Rune and bind the body
    // and mono slots. Headline styles receive the display family explicitly via Pal::display_font.
    let mut font_slices: Vec<&'static [u8]> = rune_deck::EMBEDDED_FONTS.to_vec();
    if let Some(brand) = deck.brand {
        for face in brand.fonts.iter() {
            if !font_slices
                .iter()
                .any(|bytes| std::ptr::eq(*bytes, face.bytes))
            {
                font_slices.push(face.bytes);
            }
        }
    }
    let (primary, mono) = rune_deck::deck_font_families(deck);
    let app_fonts: &'static [&'static [u8]] = Box::leak(font_slices.into_boxed_slice());
    rune::run(AppSpec::<State> {
        scenes,
        on_key: Some(on_key),
        // The artboard scales to fit, so the window may be smaller than 1280x720.
        min_size: Some((640.0, 360.0)),
        // The same faces on every machine: built-in weights plus any brand-kit fonts.
        fonts: app_fonts,
        families: (primary, mono),
        ..AppSpec::new(TITLE, (W, H), init, view)
    });
}

/// Legacy CI gate entry point when the binary is invoked (or linked) as `deck-check`.
fn run_check_gate() -> i32 {
    rune_deck::use_embedded_fonts();
    let deck = match rune_deck::deck::startup() {
        Ok(deck) => deck,
        Err(e) => {
            eprintln!("deck-check: {e}");
            return 2;
        }
    };
    if std::env::args().any(|arg| arg == "--list") {
        println!("{} ({} slides)", deck.title, deck.slides.len());
        for (i, slide) in deck.slides.iter().enumerate() {
            println!("{:02}  {}", i + 1, slide.label());
        }
        return 0;
    }
    let failures = rune_deck::contract::check(deck);
    if failures.is_empty() {
        println!("deck-check: {} slides, 0 violations: ok", deck.slides.len());
        0
    } else {
        eprintln!("deck-check: {} violation(s)", failures.len());
        for failure in &failures {
            eprintln!("  - {failure}");
        }
        1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Launch {
    Cli,
    App,
    CheckGate,
}

fn launch_mode(argv0: &str, first_arg: Option<&str>) -> Launch {
    let stem = Path::new(argv0)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    if stem == "deck-check" {
        Launch::CheckGate
    } else if stem == "rune-deck" || matches!(first_arg, Some("app" | "present")) {
        Launch::App
    } else {
        Launch::Cli
    }
}

fn main() {
    let mut args = std::env::args();
    let argv0 = args.next().unwrap_or_default();
    let first_arg = args.next();
    match launch_mode(&argv0, first_arg.as_deref()) {
        Launch::Cli => std::process::exit(rune_deck::cli::run()),
        Launch::App => run_app(),
        Launch::CheckGate => std::process::exit(run_check_gate()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_executable_dispatches_cli_app_and_check_gate_modes() {
        assert_eq!(launch_mode("deck", Some("check")), Launch::Cli);
        assert_eq!(launch_mode("deck.exe", Some("build")), Launch::Cli);
        assert_eq!(launch_mode("deck", Some("app")), Launch::App);
        assert_eq!(launch_mode("deck", Some("present")), Launch::App);
        assert_eq!(launch_mode("rune-deck", None), Launch::App);
        assert_eq!(launch_mode("rune-deck.exe", None), Launch::App);
        assert_eq!(launch_mode("deck-check", None), Launch::CheckGate);
        assert_eq!(launch_mode("deck-check.exe", None), Launch::CheckGate);
    }

    #[test]
    fn presenter_keys_map_to_navigation() {
        assert_eq!(nav_for(&Key::Right), Some(Nav::Next));
        assert_eq!(nav_for(&Key::PageDown), Some(Nav::Next));
        assert_eq!(nav_for(&Key::Text(" ".into())), Some(Nav::Next));
        assert_eq!(nav_for(&Key::Left), Some(Nav::Prev));
        assert_eq!(nav_for(&Key::Backspace), Some(Nav::Prev));
        assert_eq!(nav_for(&Key::Home), Some(Nav::First));
        assert_eq!(nav_for(&Key::End), Some(Nav::Last));
    }

    #[test]
    fn the_overview_owns_its_keys() {
        assert_eq!(overview_action(&Key::Escape), Some(OverKey::Close));
        assert_eq!(overview_action(&Key::Left), Some(OverKey::Move(-1, 0)));
        assert_eq!(overview_action(&Key::Right), Some(OverKey::Move(1, 0)));
        assert_eq!(overview_action(&Key::Up), Some(OverKey::Move(0, -1)));
        assert_eq!(overview_action(&Key::Down), Some(OverKey::Move(0, 1)));
        assert_eq!(overview_action(&Key::Enter), Some(OverKey::Commit));
        assert_eq!(
            overview_action(&Key::Text(" ".into())),
            Some(OverKey::Commit)
        );
        assert_eq!(
            overview_action(&Key::Text("O".into())),
            Some(OverKey::Close)
        );
        assert_eq!(overview_action(&Key::Text("x".into())), None);
        assert!(is_overview_key(&Key::Text("o".into())));
        assert!(!is_overview_key(&Key::Enter));
    }

    #[test]
    fn blackout_and_fullscreen_have_their_own_keys() {
        assert!(is_blackout_key(&Key::Text("b".into())));
        assert!(is_blackout_key(&Key::Text("B".into())));
        assert!(is_blackout_key(&Key::Text(".".into())));
        assert!(!is_blackout_key(&Key::Text("w".into())));
        assert!(is_fullscreen_key(&Key::Function(11)));
        assert!(is_fullscreen_key(&Key::Text("f".into())));
        assert!(is_fullscreen_key(&Key::Text("F".into())));
        assert!(!is_fullscreen_key(&Key::Function(5)));
        assert!(!is_fullscreen_key(&Key::Text("g".into())));
    }

    #[test]
    fn the_goto_state_machine_accepts_two_digits() {
        assert_eq!(
            goto_action(&Key::Text("7".into())),
            Some(GotoKey::Digit('7'))
        );
        assert_eq!(goto_action(&Key::Enter), Some(GotoKey::Commit));
        assert_eq!(goto_action(&Key::Escape), Some(GotoKey::Cancel));
        assert_eq!(goto_action(&Key::Backspace), Some(GotoKey::Back));
        assert_eq!(goto_action(&Key::Text("g".into())), None);
        assert!(is_goto_key(&Key::Text("G".into())));
        assert!(!is_goto_key(&Key::Text("7".into())));
    }

    #[test]
    fn other_keys_are_not_consumed() {
        assert_eq!(nav_for(&Key::Text("x".into())), None);
        assert_eq!(nav_for(&Key::Escape), None);
        assert_eq!(nav_for(&Key::Tab), None);
        assert_eq!(nav_for(&Key::Function(5)), None);
    }

    #[test]
    fn every_scene_builds_and_is_in_range() {
        for (name, scene) in SCENES {
            let mut s = State::default();
            scene(&mut s);
            assert!(
                s.idx < s.deck.slides.len(),
                "scene `{name}` points past the deck"
            );
            assert!(!name.is_empty());
            assert_eq!(
                s.step,
                s.deck.slides[s.idx].max_step(),
                "scene `{name}` must export the completed slide"
            );
        }
        assert_eq!(SCENES.len(), rune_deck::deck::builtin().slides.len());
    }
}
