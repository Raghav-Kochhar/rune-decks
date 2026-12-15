//! Media and rich visual slides: image, video/audio, Mermaid, math and asset caches.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use rune::{El, Pixels, Player, PlayerState, Shape, SurfaceFit, col, el, row, text};

use super::*;
use crate::deck::{Deck, MediaKind};
use crate::theme::{self, Pal};
/// Decode each asset once per process; failed loads are cached too, so a missing file does not
/// retry on every frame. Returns the pixels plus their natural size.
pub(super) fn cached_pixels(deck: &Deck, asset: &str) -> Option<(Pixels, u32, u32)> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<(Pixels, u32, u32)>>>> = OnceLock::new();
    let path = deck
        .dir
        .map(|dir| dir.join(asset))
        .unwrap_or_else(|| PathBuf::from(asset));
    let key = path.to_string_lossy().into_owned();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    cache
        .entry(key)
        .or_insert_with(|| {
            crate::asset::decode(&path)
                .ok()
                .map(|(width, height, rgba)| {
                    (Pixels::from_rgba(width, height, rgba), width, height)
                })
        })
        .clone()
}

/// The largest rect of the requested fit inside `slot` that keeps the image's aspect ratio.
/// Contain shrinks the card to the image; cover keeps the slot and crops.
pub(super) fn fitted_size(
    dims: Option<(u32, u32)>,
    fit: crate::deck::ImageFit,
    slot_w: f32,
    slot_h: f32,
) -> (f32, f32) {
    match (dims, fit) {
        (Some((iw, ih)), crate::deck::ImageFit::Contain) if iw > 0 && ih > 0 => {
            let scale = (slot_w / iw as f32).min(slot_h / ih as f32);
            ((iw as f32 * scale).max(1.0), (ih as f32 * scale).max(1.0))
        }
        _ => (slot_w, slot_h),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn image(
    deck: &Deck,
    i: usize,
    kicker_s: &str,
    title: &str,
    asset: &str,
    alt: &str,
    fit: crate::deck::ImageFit,
    side: bool,
    note: &str,
    pal: &Pal,
) -> El {
    let loaded = cached_pixels(deck, asset);
    let dims = loaded.as_ref().map(|(_, w, h)| (*w, *h));
    if side {
        let (pw, ph) = fitted_size(dims, fit, theme::IMAGE_SIDE_PANEL_W, theme::IMAGE_PANEL_H);
        let panel = image_panel(&loaded, i, alt, fit, pw, ph, pal);
        return content(i).child(
            row()
                .w_full()
                .grow(1.0)
                .gap(theme::IMAGE_SIDE_GAP)
                .items_center()
                .child(
                    col()
                        .w(theme::IMAGE_SIDE_TEXT_W)
                        .child(kicker(pal, kicker_s))
                        .child(el().h(16.0))
                        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
                        .child(el().h(14.0))
                        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap()),
                )
                .child(panel),
        );
    }
    let (pw, ph) = fitted_size(dims, fit, theme::CONTENT_W, theme::IMAGE_PANEL_H);
    let panel = image_panel(&loaded, i, alt, fit, pw, ph, pal);
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(12.0))
        .child(row().w_full().justify_center().child(panel))
        .child(el().h(12.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn image_panel(
    loaded: &Option<(Pixels, u32, u32)>,
    i: usize,
    alt: &str,
    fit: crate::deck::ImageFit,
    width: f32,
    height: f32,
    pal: &Pal,
) -> El {
    let mut panel = shadowed(el())
        .w(width)
        .h(height)
        .radius(12.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(12.0);
    match loaded {
        Some((pixels, _, _)) => {
            let surface = match fit {
                crate::deck::ImageFit::Contain => SurfaceFit::Fit,
                crate::deck::ImageFit::Cover => SurfaceFit::Fill,
            };
            let image_key = format!("s{i}-image");
            crate::pdf_vector::note_image(&image_key, pixels);
            panel = panel.child(
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .pixels_fit(pixels, surface)
                    .key(image_key)
                    .role("img")
                    .label(alt),
            );
        }
        None => {
            panel = panel
                .center()
                .child(text("image unavailable").font(theme::SMALL).color(pal.bad));
        }
    }
    panel
}

pub(super) fn media_registry() -> &'static Mutex<HashMap<String, Player>> {
    static MEDIA: OnceLock<Mutex<HashMap<String, Player>>> = OnceLock::new();
    MEDIA.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Pause every clip that might be playing; called when leaving a media slide.
pub(super) fn media_pause_all() {
    if rune::is_headless() {
        return;
    }
    let mut registry = media_registry().lock().unwrap_or_else(|e| e.into_inner());
    for player in registry.values() {
        if player.is_playing() {
            player.pause();
        }
    }
    // Drop the players too, so decoders and surfaces are freed after leaving the slide.
    registry.clear();
}

/// One Player per distinct file per process. Only the active slide may create or play a clip;
/// headless captures never open a media decoder and rely on the poster image instead.
pub(super) fn media_player(deck: &Deck, src: &str, kind: MediaKind) -> Result<Player, String> {
    if rune::is_headless() {
        return Err("playback is disabled in headless exports".into());
    }
    // Rune's Windows path check rejects verbatim `\\?\` paths, so pass the plain joined path.
    let path = deck
        .dir
        .map(|dir| dir.join(src))
        .unwrap_or_else(|| PathBuf::from(src));
    let key = path.to_string_lossy().into_owned();
    let mut registry = media_registry().lock().unwrap_or_else(|e| e.into_inner());
    registry.retain(|other, player| {
        if other == &key {
            true
        } else {
            if player.is_playing() {
                player.pause();
            }
            false
        }
    });
    let player = registry
        .entry(key)
        .or_insert_with(|| match kind {
            MediaKind::Audio => Player::audio(rune::MediaSource::from(path.clone())),
            MediaKind::Video => {
                let player = Player::file(path.clone());
                player.set_muted(false);
                player
            }
        })
        .clone();
    match player.state() {
        PlayerState::Failed(reason) => return Err(reason),
        PlayerState::Ended => return Ok(player),
        _ => {}
    }
    if !player.is_playing() {
        player.play();
    }
    Ok(player)
}

#[derive(Clone)]
struct WaveInfo {
    peaks: Vec<f32>,
    duration_ms: u64,
}

fn cached_wave(deck: &Deck, src: &str) -> Option<WaveInfo> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<WaveInfo>>>> = OnceLock::new();
    let path = deck
        .dir
        .map(|dir| dir.join(src))
        .unwrap_or_else(|| PathBuf::from(src));
    let key = path.to_string_lossy().into_owned();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    cache
        .entry(key)
        .or_insert_with(|| {
            let clip = rune::AudioClip::from_file(&path).ok()?;
            let channels = clip.channels().max(1) as usize;
            let frames = clip.total_frames() as usize;
            let samples = clip.samples();
            const BINS: usize = 96;
            let mut peaks = vec![0.0f32; BINS];
            if frames > 0 {
                for (bin, peak) in peaks.iter_mut().enumerate() {
                    let start = bin * frames / BINS;
                    let end = ((bin + 1) * frames / BINS).max(start + 1).min(frames);
                    let mut value = 0.0f32;
                    for frame in start..end {
                        for channel in 0..channels {
                            if let Some(sample) = samples.get(frame * channels + channel) {
                                value = value.max(sample.abs());
                            }
                        }
                    }
                    *peak = value;
                }
                let max = peaks.iter().copied().fold(0.0f32, f32::max).max(1e-6);
                for peak in &mut peaks {
                    *peak = (*peak / max).clamp(0.0, 1.0);
                }
            }
            Some(WaveInfo {
                peaks,
                duration_ms: clip.duration().as_millis() as u64,
            })
        })
        .clone()
}

pub(super) fn cached_captions(deck: &Deck, captions: &str) -> Vec<crate::captions::Cue> {
    if captions.is_empty() {
        return Vec::new();
    }
    let dir = deck.dir.unwrap_or_else(|| std::path::Path::new("."));
    crate::captions::load(dir, captions).unwrap_or_default()
}

pub(super) fn track_name(src: &str) -> String {
    std::path::Path::new(src)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(src)
        .to_string()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn audio_panel(
    i: usize,
    src: &str,
    waveform: bool,
    captions: &str,
    pw: f32,
    ph: f32,
    deck: &Deck,
    pal: &Pal,
    player: Option<&Player>,
    media_error: Option<&String>,
) -> El {
    let mut panel = shadowed(el())
        .w(pw)
        .h(ph)
        .radius(12.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(12.0)
        .key(format!("s{i}-audio-card"));
    let wave = if waveform {
        cached_wave(deck, src)
    } else {
        None
    };
    let inner_w = pw - 64.0;
    let mut top = 64.0f32;
    if waveform {
        let wave_h = 150.0f32;
        let peaks = wave.as_ref().map(|w| w.peaks.clone()).unwrap_or_default();
        let mut shape = Shape::new().view_box(inner_w, wave_h);
        shape = shape.rect([0.0, wave_h / 2.0 - 0.5, inner_w, 1.0], pal.line.alpha(0.6));
        if !peaks.is_empty() {
            let slot = inner_w / peaks.len() as f32;
            let bar_w = (slot - 2.5).max(1.5);
            for (k, peak) in peaks.iter().enumerate() {
                let bar_h = (4.0 + peak * (wave_h - 8.0)).min(wave_h);
                let x = k as f32 * slot + (slot - bar_w) / 2.0;
                shape = shape.rect(
                    [x, (wave_h - bar_h) / 2.0, bar_w, bar_h],
                    pal.accent.alpha(0.86),
                );
            }
        }
        let wave_key = format!("s{i}-waveform");
        crate::pdf_vector::note_shape(&wave_key, &shape);
        panel = panel.child(
            el().absolute(32.0, top)
                .w(inner_w)
                .h(wave_h)
                .shape(shape)
                .key(wave_key),
        );
        top += wave_h + 12.0;
        let duration = wave
            .as_ref()
            .map(|w| crate::captions::format_time_ms(w.duration_ms))
            .unwrap_or_else(|| "0:00".to_string());
        let track = format!("{}   ·   {}", track_name(src), duration);
        panel = panel.child(
            row()
                .absolute(32.0, top)
                .w(inner_w)
                .h(24.0)
                .items_center()
                .child(text(track).font(theme::NUM).color(pal.muted)),
        );
        top += 34.0;
    }
    let cues = cached_captions(deck, captions);
    if !cues.is_empty() {
        let shown = cues.len().min(4);
        let mut list = col().absolute(32.0, top).w(inner_w).gap(4.0);
        for (k, cue) in cues.iter().take(shown).enumerate() {
            list = list.child(
                row()
                    .w_full()
                    .h(24.0)
                    .items_center()
                    .gap(10.0)
                    .child(
                        text(crate::captions::format_time_ms(cue.start_ms))
                            .font(theme::MONO_SMALL)
                            .color(pal.dim)
                            .w(34.0),
                    )
                    .child(row().grow(1.0).child(
                        text(cue.text.as_str()).font(theme::SMALL).color(if k == 0 {
                            pal.text
                        } else {
                            pal.muted
                        }),
                    ))
                    .key(format!("s{i}-cue-{k}")),
            );
        }
        if cues.len() > shown {
            list = list.child(
                text(format!("+{} more cues", cues.len() - shown))
                    .font(theme::SMALL)
                    .color(pal.dim),
            );
        }
        panel = panel.child(list);
    } else if !waveform {
        panel = panel.child(
            col()
                .absolute(0.0, 0.0)
                .w(pw)
                .h(ph)
                .center()
                .child(text("AUDIO").font(theme::KICKER).color(pal.muted)),
        );
    }
    let mut badge_row = row()
        .absolute(12.0, 12.0)
        .h(24.0)
        .px(8.0)
        .radius(12.0)
        .fill(pal.bg)
        .items_center()
        .child(text("AUDIO").font(theme::KICKER).color(pal.accent));
    if let Some(err) = media_error {
        badge_row = badge_row.child(text("  UNAVAILABLE").font(theme::KICKER).color(pal.bad));
        panel = panel.child(
            col().absolute(0.0, 0.0).w(pw).h(ph).justify_end().child(
                row()
                    .w_full()
                    .h(34.0)
                    .px(14.0)
                    .items_center()
                    .fill(pal.panel)
                    .border_sides([1.0, 0.0, 0.0, 0.0], pal.bad)
                    .child(
                        text(format!("media failed: {err}"))
                            .font(theme::SMALL)
                            .color(pal.bad)
                            .wrap(),
                    ),
            ),
        );
    } else if rune::is_headless() {
        if let Some(duration) = wave
            .as_ref()
            .map(|w| crate::captions::format_time_ms(w.duration_ms))
        {
            badge_row = badge_row.child(
                text(format!("  {duration}"))
                    .font(theme::KICKER)
                    .color(pal.muted),
            );
        }
    } else if player.is_some() {
        let playing = player.is_some_and(|clip| clip.is_playing());
        badge_row = badge_row.child(
            text(if playing { "  PLAYING" } else { "  PAUSED" })
                .font(theme::KICKER)
                .color(pal.muted),
        );
    }
    panel.child(badge_row)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn media_slide(
    deck: &Deck,
    i: usize,
    kicker_s: &str,
    title: &str,
    kind: MediaKind,
    src: &str,
    poster: &str,
    alt: &str,
    waveform: bool,
    captions: &str,
    note: &str,
    pal: &Pal,
    live: bool,
) -> El {
    let loaded_poster = if poster.is_empty() {
        None
    } else {
        cached_pixels(deck, poster)
    };
    let dims = loaded_poster.as_ref().map(|(_, w, h)| (*w, *h));
    let (pw, ph) = if loaded_poster.is_some() {
        fitted_size(
            dims,
            crate::deck::ImageFit::Contain,
            theme::CONTENT_W,
            theme::IMAGE_PANEL_H,
        )
    } else {
        (theme::CONTENT_W, theme::IMAGE_PANEL_H)
    };
    let headless = rune::is_headless();
    let mut media_error: Option<String> = None;
    let player = if live && !headless {
        match media_player(deck, src, kind) {
            Ok(clip) => Some(clip),
            Err(err) => {
                media_error = Some(err);
                None
            }
        }
    } else {
        None
    };
    let panel = if kind == MediaKind::Audio
        && (waveform || !captions.is_empty())
        && (loaded_poster.is_none() || waveform)
    {
        audio_panel(
            i,
            src,
            waveform,
            captions,
            pw,
            ph,
            deck,
            pal,
            player.as_ref(),
            media_error.as_ref(),
        )
    } else {
        let mut panel = shadowed(el())
            .w(pw)
            .h(ph)
            .radius(12.0)
            .fill(pal.panel)
            .border(1.0, pal.line)
            .clip_soft(12.0);
        match &loaded_poster {
            Some((pixels, _, _)) => {
                let poster_key = format!("s{i}-poster");
                crate::pdf_vector::note_image(&poster_key, pixels);
                panel = panel.child(
                    el().absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .pixels_fit(pixels, SurfaceFit::Fit)
                        .key(poster_key)
                        .role("img")
                        .label(alt),
                );
            }
            None => {
                panel = panel.center().child(
                    text(match kind {
                        MediaKind::Audio => "AUDIO",
                        MediaKind::Video => "VIDEO",
                    })
                    .font(theme::KICKER)
                    .color(pal.muted),
                );
            }
        }
        if kind == MediaKind::Video {
            if let Some(clip) = &player {
                panel = panel.child(
                    el().key(format!("s{i}-video"))
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .video(clip, SurfaceFit::Fit),
                );
            }
        }
        let badge = match kind {
            MediaKind::Audio => "AUDIO",
            MediaKind::Video => "VIDEO",
        };
        let mut badge_row = row()
            .absolute(12.0, 12.0)
            .h(24.0)
            .px(8.0)
            .radius(12.0)
            .fill(pal.bg)
            .items_center()
            .child(text(badge).font(theme::KICKER).color(pal.accent));
        if let Some(err) = &media_error {
            badge_row = badge_row.child(text("  UNAVAILABLE").font(theme::KICKER).color(pal.bad));
            panel = panel.child(
                col().absolute(0.0, 0.0).w(pw).h(ph).justify_end().child(
                    row()
                        .w_full()
                        .h(34.0)
                        .px(14.0)
                        .items_center()
                        .fill(pal.panel)
                        .border_sides([1.0, 0.0, 0.0, 0.0], pal.bad)
                        .child(
                            text(format!("media failed: {err}"))
                                .font(theme::SMALL)
                                .color(pal.bad)
                                .wrap(),
                        ),
                ),
            );
        } else if headless {
            if loaded_poster.is_some() {
                badge_row = badge_row.child(text("  POSTER").font(theme::KICKER).color(pal.muted));
            }
        } else if kind == MediaKind::Audio && player.is_some() {
            let playing = player.as_ref().is_some_and(|clip| clip.is_playing());
            badge_row = badge_row.child(
                text(if playing { "  PLAYING" } else { "  PAUSED" })
                    .font(theme::KICKER)
                    .color(pal.muted),
            );
        }
        panel.child(badge_row)
    };
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(12.0))
        .child(row().w_full().justify_center().child(panel))
        .child(el().h(12.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn mermaid_style(pal: &Pal) -> rune_mermaid::DiagramStyle {
    let dark = 0.2126 * pal.bg.r + 0.7152 * pal.bg.g + 0.0722 * pal.bg.b < 0.4;
    let mut style = rune_mermaid::DiagramStyle::neutral(dark);
    style.text = pal.text;
    style.muted = pal.muted;
    style.surface = pal.panel;
    style.surface_border = pal.line;
    style.node_fill = pal.panel;
    style.node_border = pal.line;
    style.line = pal.muted;
    style.cluster_fill = pal.line.alpha(0.18);
    style.note_fill = pal.bg;
    style.note_border = pal.accent;
    style.font = rune::TextStyle::new(15.0, 500.0).lh(21.0);
    style.max_width = theme::CONTENT_W;
    style.min_scale(0.0).max_items(400)
}

pub(super) fn mermaid_slide(
    i: usize,
    kicker_s: &str,
    title: &str,
    source: &str,
    note: &str,
    pal: &Pal,
) -> El {
    let style = mermaid_style(pal);
    // Estimate wrapped title lines so the card always leaves room for the caption.
    let title_lines = ((title.chars().count() as f32 * 0.56 * theme::H1.size) / theme::CONTENT_W)
        .ceil()
        .max(1.0);
    let avail_h = (398.0 - (title_lines - 1.0) * theme::H1.line_height).max(180.0);
    let card = match rune_mermaid::try_render_drawing(
        source,
        &style,
        rune_mermaid::Hover::Off,
        pal.text,
    ) {
        Ok(drawing) => {
            let [w, h] = drawing.size;
            let avail_w = theme::CONTENT_W - 2.0 * 16.0;
            let scale = (avail_w / w.max(1.0)).min(avail_h / h.max(1.0)).min(1.0);
            let vw = (w * scale).max(1.0);
            let vh = (h * scale).max(1.0);
            row().w_full().justify_center().items_center().child(
                shadowed(col())
                    .padding(16.0)
                    .radius(6.0)
                    .fill(pal.panel)
                    .border(1.0, pal.line)
                    .clip_rounded(6.0)
                    .child(
                        el().size(vw, vh)
                            .clip_soft(0.0)
                            .child(drawing.el.absolute(0.0, 0.0).origin(0.0, 0.0).scale(scale)),
                    ),
            )
        }
        Err(err) => row().w_full().justify_center().items_center().child(
            text(format!("Mermaid error: {err}"))
                .font(theme::MONO_SMALL)
                .color(pal.bad)
                .wrap(),
        ),
    };
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(12.0))
        .child(
            row()
                .key(format!("s{i}-mermaid-slot"))
                .w_full()
                .grow(1.0)
                .justify_center()
                .items_center()
                .child(card),
        )
        .child(el().h(8.0))
        .child(
            rich_text(note, theme::SMALL, pal.muted, pal)
                .key(format!("s{i}-mermaid-caption"))
                .wrap(),
        )
}

#[allow(clippy::too_many_arguments)]

pub(super) fn math_slide(
    i: usize,
    kicker_s: &str,
    title: &str,
    tex: &str,
    note: &str,
    pal: &Pal,
) -> El {
    let math_key = format!("s{i}-math-shape");
    let rendered = crate::math::render_with_key(tex, true, pal, &math_key)
        .unwrap_or_else(|e| text(e).font(theme::MONO_SMALL).color(pal.bad).wrap());
    let panel = shadowed(el())
        .key(format!("s{i}-math"))
        .w_full()
        .h(theme::MATH_H)
        .radius(14.0)
        .fill(pal.panel)
        .border(1.0, pal.line)
        .clip_soft(14.0)
        .center()
        .padding(24.0)
        .child(rendered);
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(16.0))
        .child(panel)
        .child(el().h(16.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}
