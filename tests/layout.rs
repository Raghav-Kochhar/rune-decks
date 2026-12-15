//! Integration tests: the same contract `deck check` enforces, run by `cargo test`.

use std::path::Path;

use rune::{Env, Runtime};
use rune_deck::{H, State, W, deck, theme, view, view_audit};

fn slides() -> &'static [deck::Slide] {
    deck::builtin().slides
}

/// A settled runtime for the interactive view of slide `i`.
///
/// Assertions read the second frame: the first is the initial layout pass, and every capture in
/// this repository settles for the same reason before it reads pixels.
fn settled(i: usize) -> Runtime<State> {
    let mut rt = Runtime::new(State::at(i), view, (W, H), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

/// A settled runtime for the unclipped audit view of slide `i`: one slide, no chrome, no clip.
fn audited(i: usize) -> Runtime<State> {
    let mut rt = Runtime::new(State::at(i), view_audit, (W, H), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

#[test]
fn content_budgets_hold_on_every_slide() {
    let failures = deck::audit();
    assert!(
        failures.is_empty(),
        "content does not fit its frame:\n{}",
        failures.join("\n")
    );
}

#[test]
fn every_slide_lays_out_inside_the_artboard() {
    for i in 0..slides().len() {
        let rt = settled(i);
        let key = format!("slide-{i}");
        let (r, alpha) = rt
            .presented(&key)
            .unwrap_or_else(|| panic!("slide {i} did not present `{key}`"));
        // `presented` is a drawn rect: [x, y, w, h].
        assert!(
            r[0].abs() < 0.5 && r[1].abs() < 0.5,
            "slide {i} origin: {r:?}"
        );
        assert!(
            (r[2] - W).abs() < 0.5 && (r[3] - H).abs() < 0.5,
            "slide {i} size: {r:?}"
        );
        assert!(
            (alpha - 1.0).abs() < 0.01,
            "the current slide must be opaque"
        );
    }
}

#[test]
fn content_stops_above_the_footer() {
    for i in 0..slides().len() {
        let rt = settled(i);
        if let Some((r, _)) = rt.presented(&format!("s{i}-content")) {
            assert!(
                r[1] + r[3] <= theme::CONTENT_BOTTOM + 0.5,
                "slide {i}: content bottom {:.1} crosses the footer",
                r[1] + r[3]
            );
        }
    }
}

#[test]
fn code_panels_match_their_line_budget() {
    for i in 0..slides().len() {
        let deck::Slide::Code { lines, .. } = &slides()[i] else {
            continue;
        };
        let rt = settled(i);
        let (r, _) = rt
            .presented(&format!("s{i}-panel"))
            .unwrap_or_else(|| panic!("slide {i}: code panel not presented"));
        let expected = theme::code_panel_height(lines.lines().count());
        assert!(
            (r[3] - expected).abs() < 1.0,
            "slide {i}: panel is {:.1} pt tall, {expected:.1} budgeted",
            r[3]
        );
    }
}

#[test]
fn neighbours_park_off_stage() {
    let rt = settled(1);
    // Only the current slide and its neighbours are mounted.
    assert!(rt.presented("slide-0").is_some());
    assert!(rt.presented("slide-1").is_some());
    assert!(rt.presented("slide-2").is_some());
    assert!(rt.presented("slide-3").is_none());
    let (prev, _) = rt.presented("slide-0").unwrap();
    assert!(
        (prev[2] - W).abs() < 0.5,
        "the previous slide keeps its width: {prev:?}"
    );
    assert!(
        prev[0] + prev[2] <= 0.5,
        "the previous slide sits entirely left of the stage: {prev:?}"
    );
}

#[test]
fn nothing_leaves_the_artboard() {
    for i in 0..slides().len() {
        let rt = audited(i);
        for e in rt.elements() {
            if e.exiting || e.target[2] <= 0.0 || e.target[3] <= 0.0 {
                continue;
            }
            let [x, y, w, h] = e.target;
            assert!(
                x >= -0.5 && y >= -0.5 && x + w <= W + 0.5 && y + h <= H + 0.5,
                "slide {i}: `{}` at [{x:.1}, {y:.1}, {w:.1}, {h:.1}] leaves the artboard",
                e.key.clone().unwrap_or(e.path)
            );
        }
    }
}

#[test]
fn the_engine_reports_no_horizontal_overflow() {
    for i in 0..slides().len() {
        let rt = audited(i);
        let key = format!("slide-{i}");
        let warnings: Vec<_> = rt
            .overflow_warnings()
            .into_iter()
            .filter(|w| w.path.contains(&key))
            .collect();
        assert!(
            warnings.is_empty(),
            "slide {i} overflows horizontally:\n{}",
            warnings
                .iter()
                .map(|w| format!("{} ({:.1} pt)", w.message, w.overflow_pt))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

#[test]
fn every_slide_names_itself_for_assistive_technology() {
    for i in 0..slides().len() {
        let rt = settled(i);
        let json = rt.accessibility_json().to_string();
        let group = format!("Slide {} of {}", i + 1, slides().len());
        assert!(
            json.contains(&group),
            "slide {i}: group name `{group}` missing from the a11y tree"
        );
        let label = slides()[i].label();
        assert!(
            json.contains(label.as_str()),
            "slide {i}: full title `{label}` missing from the a11y tree"
        );
    }
}

#[test]
fn scales_to_fit_every_viewport() {
    for (vw, vh) in [
        (1280.0, 720.0),
        (1920.0, 1080.0),
        (1920.0, 1200.0),
        (2560.0, 1080.0),
        (800.0, 600.0),
    ] {
        let mut rt = Runtime::new(State::at(0), view, (vw, vh), Env::new(true, 1.0));
        rt.frame(0.0);
        let k = rt.state.zoom.get();
        assert_eq!(
            k.to_bits(),
            rt.zoom().to_bits(),
            "{vw}x{vh}: the requested zoom and the applied zoom diverged"
        );
        let expected = (vw / W).min(vh / H);
        assert!(
            (k - expected).abs() < 1e-3,
            "{vw}x{vh}: zoom {k}, expected {expected}"
        );
        // `presented` is in view points, which are device points divided by the zoom.
        let (r, _) = rt
            .presented("slide-0")
            .unwrap_or_else(|| panic!("{vw}x{vh}: slide-0 not presented"));
        assert!(
            (r[2] - W).abs() < 0.5 && (r[3] - H).abs() < 0.5,
            "{vw}x{vh}: artboard size {r:?}"
        );
        let view_w = vw / k;
        let view_h = vh / k;
        assert!(
            (r[0] - (view_w - W) / 2.0).abs() < 0.5,
            "{vw}x{vh}: x {r:?} in {view_w:.1} points"
        );
        assert!(
            (r[1] - (view_h - H) / 2.0).abs() < 0.5,
            "{vw}x{vh}: y {r:?} in {view_h:.1} points"
        );
    }
}

#[test]
fn resizing_returns_to_the_same_frame() {
    let mut rt = Runtime::new(State::at(0), view, (W, H), Env::new(true, 1.0));
    rt.frame(0.0);
    let before = rt.presented("slide-0").unwrap().0;

    rt.set_viewport((1920.0, 1200.0), 1.0);
    rt.frame(1.0 / 60.0);
    assert!(
        (rt.state.zoom.get() - 1.5).abs() < 1e-3,
        "tall viewport zoom"
    );

    rt.set_viewport((W, H), 1.0);
    rt.frame(2.0 / 60.0);
    assert!((rt.state.zoom.get() - 1.0).abs() < 1e-3, "restored zoom");
    let after = rt.presented("slide-0").unwrap().0;
    for i in 0..4 {
        assert!(
            (before[i] - after[i]).abs() < 0.5,
            "round trip changed the frame: {before:?} -> {after:?}"
        );
    }
}

/// Render one scene through the real binary and decode it back to RGBA8.
fn export(scene: &str, name: &str, size: &str, scale: &str) -> (u32, u32, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!("rune-deck-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["app", "--scene", scene, "--snap"])
        .arg(&path)
        .args(["--size", size, "--scale", scale, "--settle"])
        .output()
        .expect("spawn deck app");
    assert!(
        out.status.success(),
        "export {name} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let decoded = decode(&path);
    let _ = std::fs::remove_dir_all(&dir);
    decoded
}

fn decode(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "exports are RGBA8");
    buf.truncate(info.width as usize * info.height as usize * 4);
    (info.width, info.height, buf)
}

#[test]
fn the_fit_zoom_is_identical_to_the_dpi_export() {
    // 1280x720 at 1.5 DPI and 1920x1080 at zoom 1.5 must produce the same device pixels: that is
    // the proof that fitting re-rasterizes text instead of upscaling a bitmap.
    let dpi = export("04-hello", "dpi", "1280x720", "1.5");
    let zoom = export("04-hello", "zoom", "1920x1080", "1");
    assert_eq!((dpi.0, dpi.1), (1920, 1080));
    assert_eq!((zoom.0, zoom.1), (1920, 1080));
    assert_eq!(
        dpi.2, zoom.2,
        "the fit zoom and the DPI scale produced different pixels"
    );
}

#[test]
fn letterbox_preserves_content_and_bars() {
    let hd = export("01-cover", "hd", "1920x1080", "1");
    let tall = export("01-cover", "tall", "1920x1200", "1");
    assert_eq!((tall.0, tall.1), (1920, 1200));

    let w = tall.0 as usize;
    let px = &tall.2;
    let bg = [10u8, 11, 15, 255];
    for y in 0..60 {
        for x in 0..w {
            let i = (y * w + x) * 4;
            assert_eq!(&px[i..i + 4], &bg, "letterbox pixel at {x},{y}");
        }
    }
    // The 1080 rows between the bars are the same pixels as the 1080p render.
    let hw = hd.0 as usize;
    assert_eq!(hw, 1920);
    for y in 0..1080usize {
        let a = &px[((y + 60) * w) * 4..((y + 61) * w) * 4];
        let b = &hd.2[(y * hw) * 4..((y + 1) * hw) * 4];
        assert_eq!(a, b, "content row {y} changed under the letterbox");
    }
}

#[test]
fn content_box_is_identical_at_every_viewport() {
    let box_at = |rt: &Runtime<State>, i: usize| -> Option<[f32; 4]> {
        let (stage, _) = rt.presented(&format!("slide-{i}"))?;
        // Cover, statement and closing slides have no `content` column.
        let (content, _) = rt.presented(&format!("s{i}-content"))?;
        Some([
            content[0] - stage[0],
            content[1] - stage[1],
            content[2],
            content[3],
        ])
    };

    for i in 0..slides().len() {
        let base = settled(i);
        let mut tall = Runtime::new(State::at(i), view, (1920.0, 1200.0), Env::new(true, 1.0));
        tall.frame(0.0);
        let (Some(a), Some(b)) = (box_at(&base, i), box_at(&tall, i)) else {
            continue;
        };
        for k in 0..4 {
            assert!(
                (a[k] - b[k]).abs() < 0.5,
                "slide {i}: content box moved under zoom: {a:?} -> {b:?}"
            );
        }
    }
}

fn opacity_of(rt: &Runtime<State>, key: &str) -> f32 {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("`{key}` is not mounted"))
        .opacity
}

#[test]
fn the_cursor_visits_every_step_in_order() {
    let mut s = State::default();
    let mut forward = vec![(s.idx, s.step)];
    for _ in 0..200 {
        let before = (s.idx, s.step);
        s.next();
        if (s.idx, s.step) == before {
            break;
        }
        forward.push((s.idx, s.step));
    }

    // Every step of every stepped slide is visited, exactly once.
    for (i, slide) in slides().iter().enumerate() {
        for step in 0..=slide.max_step() {
            assert!(
                forward.contains(&(i, step)),
                "cursor never visited slide {i} step {step}"
            );
        }
    }
    let mut unique = forward.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), forward.len(), "cursor repeated a state");

    // Rewinding retraces the same sequence, ending where it started.
    let end = *forward.last().unwrap();
    let mut back = State::default();
    back.idx = end.0;
    back.step = end.1;
    let mut reverse = vec![(back.idx, back.step)];
    for _ in 0..200 {
        let before = (back.idx, back.step);
        back.prev();
        if (back.idx, back.step) == before {
            break;
        }
        reverse.push((back.idx, back.step));
    }
    let expected: Vec<_> = forward.iter().rev().copied().collect();
    assert_eq!(
        reverse, expected,
        "rewinding did not retrace the forward path"
    );
}

#[test]
fn code_steps_reveal_monotonically_without_reflow() {
    let i = 3; // 04-hello: 13 lines, steps [3, 9]
    let deck::Slide::Code { lines, .. } = &slides()[i] else {
        panic!("slide {i} is not a code slide")
    };
    let total = lines.lines().count();
    let mut panel: Option<[f32; 4]> = None;
    let mut first_line: Option<[f32; 4]> = None;

    for step in 0..=slides()[i].max_step() {
        let mut rt = Runtime::new(
            State {
                idx: i,
                step,
                ..State::default()
            },
            view,
            (W, H),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);

        let visible = slides()[i].visible(step);
        for n in 0..total {
            let o = opacity_of(&rt, &format!("s{i}-line-{n}"));
            if n < visible {
                assert!(
                    (o - 1.0).abs() < 0.01,
                    "slide {i} step {step}: line {n} should be visible, opacity {o}"
                );
            } else {
                assert!(
                    o.abs() < 0.01,
                    "slide {i} step {step}: line {n} should be hidden, opacity {o}"
                );
            }
        }

        let p = rt.presented(&format!("s{i}-panel")).unwrap().0;
        let l = rt.presented(&format!("s{i}-line-0")).unwrap().0;
        if let Some(prev) = panel {
            for k in 0..4 {
                assert!(
                    (p[k] - prev[k]).abs() < 0.01,
                    "slide {i} step {step}: the panel moved {prev:?} -> {p:?}"
                );
            }
        }
        if let Some(prev) = first_line {
            for k in 0..4 {
                assert!(
                    (l[k] - prev[k]).abs() < 0.01,
                    "slide {i} step {step}: line 0 moved {prev:?} -> {l:?}"
                );
            }
        }
        panel = Some(p);
        first_line = Some(l);
    }
}

#[test]
fn bullet_steps_reveal_monotonically() {
    let i = 2; // 03-stack: 4 items, steps [2, 3]
    let deck::Slide::Bullets { items, .. } = &slides()[i] else {
        panic!("slide {i} is not a bullet slide")
    };
    for step in 0..=slides()[i].max_step() {
        let mut rt = Runtime::new(
            State {
                idx: i,
                step,
                ..State::default()
            },
            view,
            (W, H),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);
        let visible = slides()[i].visible(step);
        for n in 0..items.len() {
            let o = opacity_of(&rt, &format!("s{i}-item-{n}"));
            if n < visible {
                assert!((o - 1.0).abs() < 0.01, "step {step}: item {n} hidden");
            } else {
                assert!(o.abs() < 0.01, "step {step}: item {n} visible");
            }
        }
    }
}

#[test]
fn a_step_survives_a_resize_and_keeps_the_zoom() {
    let i = 3;
    let mut rt = Runtime::new(
        State {
            idx: i,
            step: 1,
            ..State::default()
        },
        view,
        (1920.0, 1200.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    let zoom = rt.zoom();
    let before = opacity_of(&rt, &format!("s{i}-line-9"));

    rt.set_viewport((1920.0, 1080.0), 1.0);
    rt.frame(1.0 / 60.0);

    assert_eq!(rt.state.step, 1, "the step changed across a resize");
    assert_eq!(
        rt.zoom().to_bits(),
        zoom.to_bits(),
        "the fit zoom changed across a resize"
    );
    assert!(
        (opacity_of(&rt, &format!("s{i}-line-9")) - before).abs() < 0.01,
        "reveal state changed across a resize"
    );
}

#[test]
fn the_overview_mounts_every_card_inside_the_artboard() {
    let mut rt = Runtime::new(
        State {
            overview: Some(3),
            ..State::default()
        },
        view,
        (W, H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);

    for i in 0..slides().len() {
        let (r, _) = rt
            .presented(&format!("ov-card-{i}"))
            .unwrap_or_else(|| panic!("overview card {i} missing"));
        assert!(
            r[0] >= -0.5 && r[1] >= -0.5 && r[0] + r[2] <= W + 0.5 && r[1] + r[3] <= H + 0.5,
            "card {i} leaves the artboard: {r:?}"
        );
    }

    let c0 = rt.presented("ov-card-0").unwrap().0;
    let c1 = rt.presented("ov-card-1").unwrap().0;
    let c3 = rt.presented("ov-card-3").unwrap().0;
    assert!(c1[0] > c0[0], "cards run left to right");
    assert!(c3[1] > c0[1], "the fourth card starts a second row");
    assert!((c3[0] - c0[0]).abs() < 0.5, "rows share a left edge");
}

#[test]
fn overview_paginates_decks_larger_than_eighteen_slides() {
    let slides: Vec<String> = (0..24)
        .map(|i| format!(r#"{{"type":"statement","lines":["Slide {i}"],"note":"One line"}}"#))
        .collect();
    let text = format!(
        r#"{{"version":1,"title":"Large","slides":[{}]}}"#,
        slides.join(",")
    );
    let deck: &'static rune_deck::deck::Deck =
        Box::leak(Box::new(rune_deck::deck::Deck::parse(&text).unwrap()));
    let mut rt = Runtime::new(
        State {
            overview: Some(20),
            ..State::with_deck(deck, 20)
        },
        view,
        (W, H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    assert!(rt.presented("ov-card-0").is_none(), "first page is hidden");
    for i in 18..24 {
        let (r, _) = rt
            .presented(&format!("ov-card-{i}"))
            .unwrap_or_else(|| panic!("overview card {i} missing on page two"));
        assert!(
            r[0] >= -0.5 && r[1] >= -0.5 && r[0] + r[2] <= W + 0.5 && r[1] + r[3] <= H + 0.5,
            "card {i} leaves the artboard: {r:?}"
        );
    }
    assert!(rt.presented("ov-card-23").is_some());
}

#[test]
fn a_closed_overview_has_no_cards() {
    let mut rt = Runtime::new(State::at(0), view, (W, H), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.presented("ov-card-0").is_none());
}

#[test]
fn an_exiting_slide_keeps_its_revealed_state() {
    // idx 4: slide 3 is the outgoing neighbour and must stay fully revealed while it leaves.
    let mut rt = Runtime::new(
        State {
            idx: 4,
            ..State::default()
        },
        view,
        (W, H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    assert!(
        (opacity_of(&rt, "s3-line-12") - 1.0).abs() < 0.01,
        "the outgoing slide faded its revealed rows: {}",
        opacity_of(&rt, "s3-line-12")
    );
}

#[test]
fn an_incoming_slide_starts_at_its_first_step() {
    // idx 2: slide 3 is the incoming neighbour; its fourth line is past threshold [3].
    let mut rt = Runtime::new(
        State {
            idx: 2,
            ..State::default()
        },
        view,
        (W, H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    assert!(
        opacity_of(&rt, "s3-line-3").abs() < 0.01,
        "the incoming slide showed rows before its step: {}",
        opacity_of(&rt, "s3-line-3")
    );
}

#[test]
fn blackout_covers_the_window_without_mounting_a_slide() {
    let mut state = State::at(0);
    state.blackout = true;
    let mut rt = Runtime::new(state, view, (W, H), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let (rect, _) = rt
        .presented("blackout")
        .expect("the blackout layer is mounted");
    assert_eq!(&rect[2..], &[W, H]);
    assert!(rt.presented("slide-0").is_none());
}

#[test]
fn an_image_slide_mounts_its_asset() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/paper-deck.json");
    let deck: &'static deck::Deck = Box::leak(Box::new(deck::Deck::load(&path).unwrap()));
    let index = deck
        .slides
        .iter()
        .position(|slide| slide.kind() == "image")
        .expect("the sample deck has an image slide");
    let mut rt = Runtime::new(
        State::with_deck(deck, index),
        view,
        (W, H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    assert!(
        rt.presented(&format!("s{index}-image")).is_some(),
        "the image element is mounted"
    );
}

#[test]
fn footnotes_render_a_superscript_and_a_footer_entry() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/paper-deck.json");
    let deck: &'static deck::Deck = Box::leak(Box::new(deck::Deck::load(&path).unwrap()));
    let index = deck
        .slides
        .iter()
        .enumerate()
        .find(|(i, _)| !deck.footnotes(*i).is_empty())
        .map(|(i, _)| i)
        .expect("the sample deck has a footnote");
    let mut rt = Runtime::new(
        State::with_deck(deck, index),
        view,
        (W, H),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let texts: Vec<String> = rt
        .elements()
        .iter()
        .filter_map(|element| element.text.clone())
        .collect();
    assert!(
        texts.iter().any(|text| text.contains('¹')),
        "the body shows a superscript marker: {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("1. Rune 9c93bd2")),
        "the footer shows the footnote: {texts:?}"
    );
}
