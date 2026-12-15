//! The layout contract shared by `deck check`, the presenter and the legacy `deck-check` argv0 gate.
//!
//! Four gates, in order: JSON structure (checked while loading), static content budgets, rendered
//! containment of every element on an unclipped view, and Rune's own overflow walk.

use crate::deck::{Deck, Slide};
use crate::{H, State, W, theme, view_audit};
use rune::{Env, Runtime};

/// A machine-readable violation.
#[derive(Debug, serde::Serialize)]
pub struct Violation {
    /// 1-based slide number (0 for a deck-level finding).
    pub slide: usize,
    /// Stable rule identifier (`content/*`, `data/*`).
    pub rule_id: &'static str,
    /// RFC 6901 pointer to the field the fix belongs on, when it can be inferred.
    pub pointer: String,
    /// A short action an agent can take.
    pub hint: String,
    pub message: String,
    /// Source file when this slide was spliced with `include`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_file: Option<&'static str>,
    /// Pointer to the slide inside `source_file` (`/0`, `/slides/2`, or empty for one object).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_pointer: Option<&'static str>,
}

/// The same violations as [`check`], split into slide and message for JSON consumers.
pub fn violations(deck: &'static Deck) -> Vec<Violation> {
    crate::use_embedded_fonts();
    let mut out: Vec<Violation> = content_check(deck).into_iter().map(split).collect();
    for v in &mut out {
        if let Some(rest) = v.message.strip_prefix("items[") {
            if let Some((idx, _)) = rest.split_once("].icon") {
                v.pointer = format!("/slides/{}/items/{idx}/icon", v.slide.saturating_sub(1));
                v.hint = "use a valid Lucide icon name".to_string();
                v.rule_id = "content/unknown_icon";
            }
        }
    }
    for finding in deck.data_findings {
        out.push(Violation {
            slide: finding.slide,
            rule_id: finding.rule_id,
            pointer: finding.pointer.clone(),
            hint: match finding.rule_id {
                "data/stale" => "refresh the bound data file or widen fresh_within_secs",
                _ => "update the data or adjust the assertion",
            }
            .to_string(),
            message: finding.message.clone(),
            source_file: None,
            source_pointer: None,
        });
    }
    for finding in deck.markup_findings {
        out.push(Violation {
            slide: finding.slide,
            rule_id: finding.rule_id,
            pointer: finding.pointer.clone(),
            hint: match finding.rule_id {
                "content/unknown_icon" => "use a valid Lucide icon name",
                "content/invalid_math" => "fix the TeX math or escape the dollar sign",
                _ => "fix the inline markup",
            }
            .to_string(),
            message: finding.message.clone(),
            source_file: None,
            source_pointer: None,
        });
    }
    out.extend(brand_glyph_violations(deck));
    for violation in &mut out {
        if violation.slide == 0 {
            continue;
        }
        let origin = deck.origin(violation.slide - 1);
        violation.source_file = origin.file;
        violation.source_pointer = origin.pointer;
    }
    out
}

/// A Latin brand face missing typographic punctuation used on a slide would silently borrow the
/// glyph from an embedded fallback (Inter/DejaVu), hiding an incomplete brand kit. Check the
/// deck-used punctuation against every declared Latin face so `deck check` fails with exit 1.
fn brand_glyph_violations(deck: &'static Deck) -> Vec<Violation> {
    let Some(brand) = deck.brand else {
        return Vec::new();
    };
    let faces = [
        ("display", brand.fonts.display),
        ("body", brand.fonts.body),
        ("mono", brand.fonts.mono),
    ];
    let mut out = Vec::new();
    for (i, slide) in deck.slides.iter().enumerate() {
        let mut copy = slide.plain_text();
        if i == 0 {
            copy.push_str(&brand.footer_label);
        }
        let used: Vec<char> = copy
            .chars()
            .filter(|ch| crate::theme_file::DECK_PUNCTUATION.contains(ch))
            .collect();
        if used.is_empty() {
            continue;
        }
        for (role, face) in faces {
            let Some(face) = face else {
                continue;
            };
            let Ok(parsed) = ttf_parser::Face::parse(face.bytes, 0) else {
                continue;
            };
            if parsed.glyph_index('A').is_none() || parsed.glyph_index('z').is_none() {
                continue;
            }
            let mut missing: Vec<char> = used
                .iter()
                .copied()
                .filter(|ch| parsed.glyph_index(*ch).is_none())
                .collect();
            missing.sort_unstable();
            missing.dedup();
            if missing.is_empty() {
                continue;
            }
            let sample: String = missing.iter().take(8).collect();
            out.push(Violation {
                slide: i + 1,
                rule_id: "content/missing_glyph",
                pointer: format!("/slides/{}", i),
                hint: "add the missing glyphs to the brand font or remove the characters".into(),
                message: format!(
                    "brand {role} font `{}` is missing glyphs `{sample}`; refusing fallback to embedded fonts",
                    face.family
                ),
                source_file: None,
                source_pointer: None,
            });
        }
    }
    out
}

fn split(text: String) -> Violation {
    if let Some(rest) = text.strip_prefix("slide ") {
        if let Some((number, message)) = rest.split_once(':') {
            if let Ok(slide) = number.trim().parse() {
                let message = message.trim().to_string();
                let (mut pointer, hint) = locate(slide, &message);
                if message.starts_with("items[") {
                    if let Some(field) = message.split(": ").next() {
                        pointer = format!("/slides/{}/{field}", slide - 1);
                    }
                }
                return Violation {
                    slide,
                    rule_id: "content/violation",
                    pointer,
                    hint: hint.to_string(),
                    message,
                    source_file: None,
                    source_pointer: None,
                };
            }
        }
    }
    let (pointer, hint) = locate(0, &text);
    Violation {
        slide: 0,
        rule_id: "content/violation",
        pointer,
        hint: hint.to_string(),
        message: text,
        source_file: None,
        source_pointer: None,
    }
}

/// Where in the JSON an agent should fix a finding, and what to do. The audit messages are
/// prose, so this is deliberately pattern-based; an unknown message still gets the slide pointer.
fn locate(slide: usize, message: &str) -> (String, &'static str) {
    let at = |field: &str| {
        if slide == 0 {
            format!("/{field}")
        } else if field.is_empty() {
            format!("/slides/{}", slide - 1)
        } else {
            format!("/slides/{}/{field}", slide - 1)
        }
    };
    let m = message.to_lowercase();
    let (field, hint) = if m.contains("max_slides") {
        ("max_slides", "raise max_slides or remove slides")
    } else if m.contains("sources[") {
        ("sources", "shorten the citation or narrow its slide list")
    } else if m.contains("font fallback") {
        (
            "",
            "use Latin copy, or accept that glyphs come from a system face",
        )
    } else if m.contains("cover byline") || m.contains("cover meta") {
        ("meta", "shorten the byline")
    } else if m.contains("cover kicker") {
        ("kicker", "shorten the kicker")
    } else if m.contains("display line") || m.contains("cover stack") {
        ("title", "shorten a display line or reduce the stack")
    } else if m.contains("statement line") {
        ("lines", "split the statement across slides")
    } else if m.contains("description of") || m.starts_with("item `") {
        ("items", "shorten the item or split the list")
    } else if m.contains("bar label") || m.contains("bar `") || m.contains("bar chart") {
        (
            "items",
            "shorten labels, use fewer bars, or shorten the note",
        )
    } else if m.contains("line chart") || m.contains("series `") || m.contains("x label") {
        (
            "series",
            "shorten labels, use fewer series, or trim the note",
        )
    } else if m.contains("table header") {
        ("headers", "shorten a column header")
    } else if m.contains("table cell") {
        ("rows", "shorten a cell or split the table")
    } else if m.contains("table notes") || m.contains("table block") {
        ("note", "shorten the table note or split the table")
    } else if m.contains("code line") || m.contains("code lines") || m.contains("code panel") {
        ("code", "shorten code lines or split the block")
    } else if m.contains("reveal step") {
        (
            "reveal",
            "make thresholds strictly increasing and below the row count",
        )
    } else if m.contains("image") || m.contains("alt ") || m.contains(" asset") {
        ("asset", "check the PNG path, size and alt text")
    } else if m.contains("section") {
        ("title", "shorten the section title or note")
    } else if m.contains("stat `") {
        ("value", "shorten the stat value")
    } else if m.contains("stat label") {
        ("label", "shorten the stat label")
    } else if m.contains("flow") {
        ("steps", "use at most four short flow nodes")
    } else if m.contains("bullet list") || m.contains("bullet rows") {
        ("items", "reduce the number of rows")
    } else if m.contains("comparison") {
        ("rows", "reduce rows or shorten the note")
    } else if m.contains("title is") || m.contains("title `") {
        ("title", "shorten the title")
    } else if m.contains("note") {
        ("note", "shorten the note")
    } else if m.contains("artboard")
        || m.contains("content starts")
        || m.contains("never presented")
    {
        ("", "fix the layout budget for this slide")
    } else {
        ("", "review the slide's copy and layout")
    };
    (at(field), hint)
}

#[cfg(test)]
mod diagnostics_tests {
    use super::*;

    #[test]
    fn a_title_finding_points_at_the_title_field() {
        let v = split("slide 02: title `A long title` exceeds the content width".into());
        assert_eq!(v.slide, 2);
        assert_eq!(v.pointer, "/slides/1/title");
        assert!(v.hint.contains("shorten"), "{}", v.hint);
    }

    #[test]
    fn an_asset_finding_points_at_the_asset_field() {
        let v = split("slide 04: slides[3].asset: assets/x.png: not found".into());
        assert_eq!(v.pointer, "/slides/3/asset");
    }

    #[test]
    fn a_deck_cap_finding_points_at_the_root_field() {
        let v = split("max_slides is 9; the deck has 10 slides".into());
        assert_eq!(v.slide, 0);
        assert_eq!(v.pointer, "/max_slides");
    }
}

/// Every violation, formatted as `slide NN: message`. Empty means the deck passes.
pub fn check(deck: &'static Deck) -> Vec<String> {
    crate::use_embedded_fonts();
    let mut out = content_check(deck);
    for finding in deck.data_findings {
        out.push(format!(
            "slide {:02}: {}: {}",
            finding.slide, finding.rule_id, finding.message
        ));
    }
    for finding in deck.markup_findings {
        out.push(format!(
            "slide {:02}: {}: {}: {}",
            finding.slide, finding.pointer, finding.rule_id, finding.message
        ));
    }
    out
}

fn content_check(deck: &'static Deck) -> Vec<String> {
    let mut out = Vec::new();
    for (i, slide) in deck.slides.iter().enumerate() {
        if let Slide::KpiGrid { items, .. } = slide {
            for (k, item) in items.iter().enumerate() {
                if !item.icon.is_empty() {
                    if let Err(message) = crate::icons::validate(item.icon) {
                        out.push(format!("slide {:02}: items[{k}].icon: {message}", i + 1));
                    }
                }
            }
        }
    }
    out.extend(deck.audit());
    for i in 0..deck.slides.len() {
        // Every reveal state is a real frame a presenter will stand on.
        for step in 0..=deck.slides[i].max_step() {
            out.extend(rendered(deck, i, step));
        }
    }
    out
}

/// Intersection area of two `[x, y, w, h]` rects; zero when they only touch.
fn overlap_area(a: [f32; 4], b: [f32; 4]) -> f32 {
    crate::render::geometry::Rect::from_array(a)
        .overlap_area(crate::render::geometry::Rect::from_array(b))
}

fn step_note(step: usize) -> String {
    if step == 0 {
        String::new()
    } else {
        format!(" reveal {step}")
    }
}

fn rendered(deck: &'static Deck, i: usize, step: usize) -> Vec<String> {
    let mut out = Vec::new();
    crate::icons::register();
    crate::register_deck_fonts(deck);
    let mut state = State::with_deck(deck, i);
    state.step = step;
    let mut rt = Runtime::new(state, view_audit, (W, H), Env::new(true, 1.0));
    let (sans, mono) = crate::deck_font_families(deck);
    rt.set_font_families(sans, mono);
    // Read after the initial layout pass, as `--settle` does for captures.
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let key = format!("slide-{i}");
    match rt.presented(&key) {
        Some((r, _)) => {
            // `presented` is a drawn rect: [x, y, w, h].
            if r[0].abs() > 0.5 || r[1].abs() > 0.5 {
                out.push(format!(
                    "slide {:02}{}: artboard starts at ({}, {}), expected (0, 0)",
                    i + 1,
                    step_note(step),
                    r[0],
                    r[1]
                ));
            }
            if (r[2] - W).abs() > 0.5 || (r[3] - H).abs() > 0.5 {
                out.push(format!(
                    "slide {:02}{}: artboard is {:.0}x{:.0}, expected {W:.0}x{H:.0}",
                    i + 1,
                    step_note(step),
                    r[2],
                    r[3]
                ));
            }
        }
        None => out.push(format!(
            "slide {:02}{}: `{key}` was never presented",
            i + 1,
            step_note(step)
        )),
    }

    // Mermaid cards position their pieces with paint offsets; `ElementInfo.target` reports the
    // un-offset layout box for those, so the containment and overlap passes treat the card as one
    // opaque drawing and trust its own internal layout.
    let elements = rt.elements();
    let slot_key = format!("s{i}-mermaid-slot");
    let pane_mermaid_key = format!("s{i}-pane-");
    let mermaid_roots: Vec<usize> = elements
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.key.as_deref() == Some(slot_key.as_str())
                || e.key.as_deref().is_some_and(|key| {
                    key.starts_with(&pane_mermaid_key) && key.ends_with("-mermaid")
                })
        })
        .map(|(index, _)| index)
        .collect();
    let in_mermaid = |index: usize| -> bool {
        if mermaid_roots.is_empty() {
            return false;
        }
        let mut cursor = elements.get(index).and_then(|e| e.parent);
        let mut depth = 0usize;
        while let Some(parent) = cursor {
            if mermaid_roots.contains(&parent) {
                return true;
            }
            if parent == index || depth > elements.len() {
                break;
            }
            cursor = elements.get(parent).and_then(|e| e.parent);
            depth += 1;
        }
        false
    };

    for (index, e) in elements.iter().enumerate() {
        if in_mermaid(index) || e.exiting || e.target[2] <= 0.0 || e.target[3] <= 0.0 {
            continue;
        }
        let [x, y, w, h] = e.target;
        if x < -0.5 || y < -0.5 || x + w > W + 0.5 || y + h > H + 0.5 {
            let name = e.key.clone().unwrap_or_else(|| e.path.clone());
            out.push(format!(
                "slide {:02}{}: `{name}` at [{x:.0}, {y:.0}, {w:.0}, {h:.0}] leaves the artboard",
                i + 1,
                step_note(step)
            ));
        }
    }

    // Pairwise text boxes: two visible words may not share pixels. Tokens in one code line are
    // adjacent, not overlapping, so a 4 pt^2 and 20%-of-the-smaller box threshold leaves them
    // alone while catching a title drawn through a label.
    let mut texts: Vec<(String, [f32; 4])> = elements
        .iter()
        .enumerate()
        .filter(|(index, e)| {
            !in_mermaid(*index)
                && e.role == "text"
                && !e.exiting
                && !e.inert
                && e.opacity > 0.01
                && e.text.as_ref().is_some_and(|text| !text.trim().is_empty())
                && e.target[2] > 0.0
                && e.target[3] > 0.0
        })
        .map(|(_, e)| {
            let name = e.key.clone().unwrap_or_else(|| {
                e.text
                    .as_deref()
                    .unwrap_or("text")
                    .chars()
                    .take(24)
                    .collect()
            });
            (name, e.target)
        })
        .collect();
    texts.sort_by(|a, b| a.0.cmp(&b.0));
    for (a, (name_a, ra)) in texts.iter().enumerate() {
        for (name_b, rb) in texts.iter().skip(a + 1) {
            let overlap = overlap_area(*ra, *rb);
            if overlap == 0.0 {
                continue;
            }
            let smaller = (ra[2] * ra[3]).min(rb[2] * rb[3]);
            if overlap > 4.0 && overlap > smaller * 0.2 {
                out.push(format!(
                    "slide {:02}{}: `{}` overlaps `{name_b}` by {overlap:.0} pt^2",
                    i + 1,
                    step_note(step),
                    name_a
                ));
            }
        }
    }

    if let Some((r, _)) = rt.presented(&format!("s{i}-mermaid-caption")) {
        let bottom = r[1] + r[3];
        if bottom > theme::CONTENT_BOTTOM + 0.5 {
            out.push(format!(
                "slide {:02}{}: mermaid caption ends at {bottom:.1}, past the {:.1} footer limit",
                i + 1,
                step_note(step),
                theme::CONTENT_BOTTOM
            ));
        }
        if let Some((slot, _)) = rt.presented(&format!("s{i}-mermaid-slot")) {
            let slot_bottom = slot[1] + slot[3];
            if r[1] + 0.5 < slot_bottom {
                out.push(format!(
                    "slide {:02}{}: mermaid caption starts at {:.1}, overlapping the diagram slot ending at {:.1}",
                    i + 1,
                    step_note(step),
                    r[1],
                    slot_bottom
                ));
            }
        }
    }

    if let Some((r, _)) = rt.presented(&format!("s{i}-content")) {
        let (top, bottom, right) = (r[1], r[1] + r[3], r[0] + r[2]);
        if top < theme::MARGIN_TOP - 0.5 {
            out.push(format!(
                "slide {:02}{}: content starts above the top margin at {top:.1}",
                i + 1,
                step_note(step)
            ));
        }
        if bottom > theme::CONTENT_BOTTOM + 0.5 {
            out.push(format!(
                "slide {:02}{}: content ends at {bottom:.1}, past the {:.1} footer limit",
                i + 1,
                step_note(step),
                theme::CONTENT_BOTTOM
            ));
        }
        if right > W - theme::MARGIN_X + 0.5 {
            out.push(format!(
                "slide {:02}{}: content runs past the right margin at {right:.1}",
                i + 1,
                step_note(step)
            ));
        }
    }

    if let Some((r, _)) = rt.presented(&format!("s{i}-panel")) {
        let expected = theme::code_panel_height(match &deck.slides[i] {
            Slide::Code { lines, .. } => lines.lines().count(),
            _ => 0,
        });
        if (r[3] - expected).abs() > 1.0 {
            out.push(format!(
                "slide {:02}{}: code panel is {:.1} pt tall, the line count budgets {:.1}",
                i + 1,
                step_note(step),
                r[3],
                expected
            ));
        }
    }

    for w in rt.overflow_warnings() {
        if w.path.contains(&key) && !w.path.contains("mermaid-slot") {
            out.push(format!(
                "slide {:02}{}: {}",
                i + 1,
                step_note(step),
                w.message
            ));
        }
    }

    out
}

#[cfg(test)]
mod overlap_tests {
    use super::*;

    #[test]
    fn overlap_is_the_intersection_not_the_union() {
        assert_eq!(
            overlap_area([0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0]),
            25.0
        );
        assert_eq!(
            overlap_area([0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 10.0, 10.0]),
            0.0
        );
        assert_eq!(
            overlap_area([0.0, 0.0, 10.0, 10.0], [20.0, 20.0, 5.0, 5.0]),
            0.0
        );
    }
}
