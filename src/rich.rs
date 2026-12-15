//! Inline markup parsed with pulldown-cmark: `**bold**`, `*italic*`/`_italic_`, `` `code` ``,
//! `[label](url)`, inline `$math$`, `[badge:LABEL|tone]` and `[icon:name|tone]`.
//!
//! The parser returns the plain text plus byte ranges, so width checks and `deck text` see the
//! copy without markers while Rune styles the ranges inside one wrapped text element. Unmatched
//! markers stay literal; `\` escapes the next character. CommonMark keeps intraword underscores
//! literal, so `snake_case` remains an identifier.

use crate::deck::DeltaTone;
use crate::theme::Pal;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use rune::{Color, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Link,
    Badge(DeltaTone),
    Icon(DeltaTone),
    Math,
}

#[derive(Debug, PartialEq)]
pub struct Rich {
    pub plain: String,
    /// Byte ranges into `plain`, in source order.
    pub marks: Vec<(usize, usize, Mark)>,
}

/// One contiguous inline run: plain copy, or copy carrying a single [`Mark`].
///
/// Renderers, the PDF exporter and validation all read this IR so inline markup has one
/// interpretation everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RichRun<'a> {
    pub start: usize,
    pub end: usize,
    pub mark: Option<Mark>,
    pub text: &'a str,
}

/// Palette-resolved inline paint for the vector PDF exporter.
#[derive(Clone, Debug, PartialEq)]
pub struct RichPaint {
    pub start: usize,
    pub end: usize,
    pub color: Option<Color>,
    pub background: Option<Color>,
    pub weight: Option<f32>,
    pub italic: bool,
    pub mono: bool,
    pub underline: bool,
    pub icon: bool,
    pub math: bool,
}

impl Rich {
    pub fn parse(text: &str) -> Rich {
        let (masked, mut math_tokens, sentinel) = mask_math(text);
        let mut plain = String::with_capacity(text.len());
        let mut marks = Vec::new();
        // Each inline style tag pushes its range only when it is the outermost active style.
        // Nested markup then flattens to the outer mark instead of emitting overlapping spans.
        let mut styles: Vec<Option<(Mark, usize)>> = Vec::new();
        let mut options = Options::empty();
        // Old footnotes emit a reference for `[^N]` even without a definition, matching the
        // inline footnote contract. Numeric labels become superscript digits below.
        options.insert(Options::ENABLE_OLD_FOOTNOTES);

        let mut pending = String::new();
        for (event, _range) in Parser::new_ext(&masked, options).into_offset_iter() {
            if let Event::Text(text) = event {
                pending.push_str(&text);
                continue;
            }
            if !pending.is_empty() {
                let buffered = std::mem::take(&mut pending);
                push_text_with_badges(
                    &buffered,
                    &mut plain,
                    &mut marks,
                    &mut math_tokens,
                    sentinel,
                );
            }
            match event {
                Event::Start(Tag::Strong) => {
                    let start = plain.len();
                    styles.push(styles.is_empty().then_some((Mark::Bold, start)));
                }
                Event::Start(Tag::Emphasis) => {
                    let start = plain.len();
                    styles.push(styles.is_empty().then_some((Mark::Italic, start)));
                }
                Event::Start(Tag::Link { .. }) => {
                    let start = plain.len();
                    styles.push(styles.is_empty().then_some((Mark::Link, start)));
                }
                Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Link) => {
                    if let Some(Some((mark, start))) = styles.pop() {
                        push_mark(&mut marks, start, plain.len(), mark);
                    }
                }
                Event::Code(code) => {
                    let start = plain.len();
                    plain.push_str(&code);
                    let end = plain.len();
                    if styles.is_empty() {
                        push_mark(&mut marks, start, end, Mark::Code);
                    }
                }
                Event::FootnoteReference(label) => {
                    if is_positive_number(&label) {
                        let number = label.parse::<usize>().expect("checked digits");
                        plain.push_str(&superscript(number));
                    } else {
                        plain.push_str("[^");
                        plain.push_str(&label);
                        plain.push(']');
                    }
                }
                Event::SoftBreak | Event::HardBreak => plain.push('\n'),
                Event::Html(html) | Event::InlineHtml(html) => plain.push_str(&html),
                _ => {}
            }
        }
        if !pending.is_empty() {
            push_text_with_badges(&pending, &mut plain, &mut marks, &mut math_tokens, sentinel);
        }
        Rich { plain, marks }
    }

    /// Split the parsed copy into plain and marked runs, in source order.
    pub fn runs(&self) -> Vec<RichRun<'_>> {
        let mut out = Vec::with_capacity(self.marks.len() * 2 + 1);
        let mut pos = 0;
        for &(start, end, mark) in &self.marks {
            let (start, end) = (start.min(self.plain.len()), end.min(self.plain.len()));
            if start > pos {
                out.push(RichRun {
                    start: pos,
                    end: start,
                    mark: None,
                    text: &self.plain[pos..start],
                });
            }
            if end > start {
                out.push(RichRun {
                    start,
                    end,
                    mark: Some(mark),
                    text: &self.plain[start..end],
                });
            }
            pos = pos.max(end);
        }
        if pos < self.plain.len() {
            out.push(RichRun {
                start: pos,
                end: self.plain.len(),
                mark: None,
                text: &self.plain[pos..],
            });
        }
        out
    }

    pub fn spans(&self, strong: Color, code: Color, code_bg: Color) -> Vec<Span> {
        self.runs()
            .into_iter()
            .filter_map(|run| {
                let mark = run.mark?;
                let span = Span::new(run.start, run.end);
                Some(match mark {
                    // Weight alone can hide against muted body copy, so strong runs also take
                    // the primary ink colour.
                    Mark::Bold => span.weight(700.0).color(strong),
                    Mark::Italic => span.italic(),
                    Mark::Code => span.mono().color(code).bg(code_bg, 2.0),
                    Mark::Link => span.color(code).underline(code),
                    Mark::Badge(_) => span.weight(600.0).color(code).bg(code_bg, 3.0),
                    Mark::Icon(_) => span.color(code),
                    Mark::Math => span,
                })
            })
            .collect()
    }

    /// Palette-aware spans used by every slide renderer.
    pub fn spans_pal(&self, pal: &Pal) -> Vec<Span> {
        self.runs()
            .into_iter()
            .filter_map(|run| {
                let mark = run.mark?;
                let span = Span::new(run.start, run.end);
                Some(match mark {
                    Mark::Bold => span.weight(700.0).color(pal.text),
                    Mark::Italic => span.italic(),
                    Mark::Code => span.mono().color(pal.accent).bg(pal.panel, 2.0),
                    Mark::Link => span.color(pal.accent).underline(pal.accent),
                    Mark::Badge(tone) => {
                        let color = badge_color(tone, pal);
                        span.weight(600.0).color(color).bg(color.alpha(0.16), 3.0)
                    }
                    Mark::Icon(tone) => span.color(badge_color(tone, pal)),
                    Mark::Math => span,
                })
            })
            .collect()
    }

    /// Palette-resolved inline paint runs consumed by the vector PDF exporter.
    pub fn paints(&self, pal: &Pal) -> Vec<RichPaint> {
        self.runs()
            .into_iter()
            .filter_map(|run| {
                let mark = run.mark?;
                let mut paint = RichPaint {
                    start: run.start,
                    end: run.end,
                    color: None,
                    background: None,
                    weight: None,
                    italic: false,
                    mono: false,
                    underline: false,
                    icon: false,
                    math: false,
                };
                match mark {
                    Mark::Bold => {
                        paint.weight = Some(700.0);
                        paint.color = Some(pal.text);
                    }
                    Mark::Italic => paint.italic = true,
                    Mark::Code => {
                        paint.mono = true;
                        paint.color = Some(pal.accent);
                        paint.background = Some(pal.panel);
                    }
                    Mark::Link => {
                        paint.color = Some(pal.accent);
                        paint.underline = true;
                    }
                    Mark::Badge(tone) => {
                        let color = badge_color(tone, pal);
                        paint.weight = Some(600.0);
                        paint.color = Some(color);
                        paint.background = Some(color.alpha(0.16));
                    }
                    Mark::Icon(tone) => {
                        paint.icon = true;
                        paint.color = Some(badge_color(tone, pal));
                    }
                    Mark::Math => paint.math = true,
                }
                Some(paint)
            })
            .collect()
    }

    /// Bidi-isolation ranges (UAX #9 LRI/RLI/FSI .. PDI) in `plain`: inline math/code/icons
    /// stay left-to-right and badges/links keep their own direction, while plain copy groups
    /// each directional phrase (including multi-word Latin runs and Arabic/Hebrew phrases)
    /// into one isolate so word order and leading punctuation such as `-v` survive mixed text.
    pub fn isolations(&self) -> Vec<(usize, usize, rune::Direction)> {
        use rune::Direction;
        if !self.plain.chars().any(is_rtl_letter) {
            return Vec::new();
        }
        let mut atomics: Vec<(usize, usize, Direction)> = Vec::new();
        for run in self.runs() {
            match run.mark {
                Some(Mark::Math | Mark::Code | Mark::Icon(_)) => {
                    atomics.push((run.start, run.end, Direction::Ltr));
                }
                Some(Mark::Badge(_) | Mark::Link) => {
                    atomics.push((run.start, run.end, Direction::Auto));
                }
                _ => {}
            }
        }
        atomics.sort_by_key(|(start, _, _)| *start);
        let mut out = Vec::new();
        let chars: Vec<(usize, char)> = self.plain.char_indices().collect();
        let mut ci = 0usize;
        let mut last_end = 0usize;
        while ci < chars.len() {
            let (offset, ch) = chars[ci];
            if let Some(&(start, end, dir)) = atomics.iter().find(|(start, _, _)| *start == offset)
            {
                out.push((start, end, dir));
                last_end = end;
                while ci < chars.len() && chars[ci].0 < end {
                    ci += 1;
                }
                continue;
            }
            if atomics
                .iter()
                .any(|(start, end, _)| *start <= offset && offset < *end)
            {
                ci += 1;
                continue;
            }
            let dir = if is_rtl_letter(ch) {
                Direction::Rtl
            } else if is_ltr_core(ch) {
                Direction::Ltr
            } else {
                ci += 1;
                continue;
            };
            let mut start = offset;
            if dir == Direction::Ltr {
                let mut back = ci;
                while back > 0 {
                    let (po, pc) = chars[back - 1];
                    if po < last_end
                        || atomics.iter().any(|(a, b, _)| *a <= po && po < *b)
                        || !is_ltr_connector(pc)
                    {
                        break;
                    }
                    start = po;
                    back -= 1;
                }
            }
            let mut j = ci + 1;
            let mut last_strong_end = offset + ch.len_utf8();
            while j < chars.len() {
                let (o, c) = chars[j];
                if atomics.iter().any(|(a, b, _)| *a <= o && o < *b) {
                    break;
                }
                let along = if is_rtl_letter(c) {
                    Some(Direction::Rtl)
                } else if is_ltr_core(c) {
                    Some(Direction::Ltr)
                } else {
                    None
                };
                match along {
                    Some(d) if d == dir => {
                        last_strong_end = o + c.len_utf8();
                        j += 1;
                    }
                    Some(_) => break,
                    None => j += 1,
                }
            }
            if start < last_strong_end {
                out.push((start, last_strong_end, dir));
                last_end = last_strong_end;
            }
            ci = j;
        }
        out
    }

    /// Byte ranges that carry a Lucide private-use glyph; renderers attach the lucide family.
    pub fn icon_ranges(&self) -> Vec<(usize, usize)> {
        self.runs()
            .into_iter()
            .filter_map(|run| {
                matches!(run.mark, Some(Mark::Icon(_))).then_some((run.start, run.end))
            })
            .collect()
    }

    /// Byte ranges converted from inline `$...$` math; renderers attach the STIX Two Math family.
    pub fn math_ranges(&self) -> Vec<(usize, usize)> {
        self.runs()
            .into_iter()
            .filter_map(|run| matches!(run.mark, Some(Mark::Math)).then_some((run.start, run.end)))
            .collect()
    }
}

/// UAX #9 directional isolate controls (LRI, RLI, FSI, PDI) that Rune inserts into static text.
pub fn is_isolate_mark(ch: char) -> bool {
    matches!(ch, '\u{2066}'..='\u{2069}')
}

/// Plain copy without the invisible isolate controls Rune adds for bidi shaping.
pub fn strip_isolate_marks(text: &str) -> String {
    text.chars().filter(|ch| !is_isolate_mark(*ch)).collect()
}

fn is_rtl_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0590..=0x05FF
            | 0x0600..=0x06FF
            | 0x0750..=0x077F
            | 0x08A0..=0x08FF
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
    )
}

fn is_rtl_letter(ch: char) -> bool {
    is_rtl_char(ch) && ch.is_alphabetic()
}

fn is_ltr_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic()
        || ('\u{00C0}'..='\u{024F}').contains(&ch)
        || ('\u{0370}'..='\u{03FF}').contains(&ch)
        || ('\u{0400}'..='\u{04FF}').contains(&ch)
}

fn is_ltr_core(ch: char) -> bool {
    is_ltr_letter(ch) || ch.is_ascii_digit()
}

fn is_ltr_connector(ch: char) -> bool {
    matches!(ch, '_' | '-' | '.' | '/' | ':' | '@' | '+' | '\'' | '#')
}

/// Rejects invalid inline `$...$` math at load time; code spans and `\$` stay literal.
pub fn validate_inline_math(text: &str) -> Result<(), String> {
    for (start, end) in find_math_spans(text) {
        let tex = &text[start + 1..end - 1];
        crate::math_inline::inline_text(tex).map_err(|e| format!("inline math `${tex}`: {e}"))?;
    }
    Ok(())
}

fn skip_code_span(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut run = 1;
    while start + run < bytes.len() && bytes[start + run] == b'`' {
        run += 1;
    }
    let mut j = start + run;
    while j < bytes.len() {
        if bytes[j] == b'`' {
            let mut other = 1;
            while j + other < bytes.len() && bytes[j + other] == b'`' {
                other += 1;
            }
            if other == run {
                return Some(j + other);
            }
            j += other;
        } else {
            j += 1;
        }
    }
    None
}

fn find_math_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(end) = skip_code_span(text, i) {
                i = end;
                continue;
            }
            let mut run = 1;
            while i + run < bytes.len() && bytes[i + run] == b'`' {
                run += 1;
            }
            i += run;
            continue;
        }
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'$' {
            i += 2;
            continue;
        }
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'$' {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            let mut close = None;
            while j < bytes.len() {
                if bytes[j] == b'\n' {
                    break;
                }
                if bytes[j] == b'`' {
                    if let Some(end) = skip_code_span(text, j) {
                        j = end;
                        continue;
                    }
                }
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    j += 1;
                    let len = text[j..].chars().next().map(char::len_utf8).unwrap_or(1);
                    j += len;
                    continue;
                }
                if bytes[j] == b'$' {
                    close = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(end) = close {
                let content = &text[i + 1..end];
                let leading = content.chars().next().is_none_or(char::is_whitespace);
                let trailing = content.chars().last().is_none_or(char::is_whitespace);
                // Pandoc's inline-math rule: no space inside the dollars, and no digit right
                // after the closing dollar, so price ranges like `$5+$10` stay literal.
                let digit_after = text[end + 1..]
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_digit());
                if !leading && !trailing && !digit_after {
                    spans.push((i, end + 1));
                    i = end + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    spans
}

fn mask_math(text: &str) -> (String, std::collections::VecDeque<String>, char) {
    let sentinel = ('\u{E000}'..='\u{F8FF}')
        .chain('\u{F0000}'..='\u{F0FFF}')
        .find(|ch| !text.contains(*ch))
        .unwrap_or('\u{FFFD}');
    let spans = find_math_spans(text);
    let mut masked = String::with_capacity(text.len());
    let mut tokens = std::collections::VecDeque::new();
    let mut last = 0;
    for (start, end) in spans {
        masked.push_str(&text[last..start]);
        let tex = &text[start + 1..end - 1];
        match crate::math_inline::inline_text(tex) {
            Ok(unicode) => {
                masked.push(sentinel);
                tokens.push_back(unicode);
            }
            Err(_) => masked.push_str(&text[start..end]),
        }
        last = end;
    }
    masked.push_str(&text[last..]);
    (masked, tokens, sentinel)
}

fn push_mark(marks: &mut Vec<(usize, usize, Mark)>, start: usize, end: usize, mark: Mark) {
    if end <= start {
        return;
    }
    if marks
        .iter()
        .any(|(other_start, other_end, _)| *other_start < end && start < *other_end)
    {
        return;
    }
    marks.push((start, end, mark));
}

/// Rejects unknown or unclosed `[icon:name]` tokens at load time.
pub fn validate_icon_tokens(text: &str) -> Result<(), String> {
    let mut offset = 0;
    while let Some(rel) = text[offset..].find("[icon:") {
        let start = offset + rel;
        let rest = &text[start + 6..];
        let Some(close) = rest.find(']') else {
            return Err("unclosed `[icon:...]` token".into());
        };
        let inner = &rest[..close];
        let name = inner
            .split_once('|')
            .map(|(name, _)| name)
            .unwrap_or(inner)
            .trim();
        if name.is_empty() {
            return Err("`[icon:...]` needs an icon name".into());
        }
        crate::icons::resolve(name)?;
        offset = start + 6 + close + 1;
    }
    Ok(())
}

fn badge_color(tone: DeltaTone, pal: &Pal) -> Color {
    match tone {
        DeltaTone::Good => pal.good,
        DeltaTone::Bad => pal.bad,
        DeltaTone::Accent | DeltaTone::Neutral => pal.accent,
    }
}

fn parse_badge_tone(text: &str) -> Option<DeltaTone> {
    match text.trim().to_ascii_lowercase().as_str() {
        "accent" | "" => Some(DeltaTone::Accent),
        "neutral" => Some(DeltaTone::Neutral),
        "good" => Some(DeltaTone::Good),
        "bad" => Some(DeltaTone::Bad),
        _ => None,
    }
}

/// Pulls `[badge:...]`, `[icon:...]` and masked inline math tokens out of a text event while
/// preserving UTF-8 offsets.
fn push_text_with_badges(
    text: &str,
    plain: &mut String,
    marks: &mut Vec<(usize, usize, Mark)>,
    math_tokens: &mut std::collections::VecDeque<String>,
    sentinel: char,
) {
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with("[icon:") {
            if let Some(close) = text[i + 6..].find(']') {
                let inner = &text[i + 6..i + 6 + close];
                let (name, tone) = match inner.split_once('|') {
                    Some((name, tone)) => (name.trim(), parse_badge_tone(tone)),
                    None => (inner.trim(), Some(DeltaTone::Accent)),
                };
                if let (Ok(icon), Some(tone)) = (crate::icons::resolve(name), tone) {
                    let start = plain.len();
                    plain.push(icon.unicode());
                    let end = plain.len();
                    push_mark(marks, start, end, Mark::Icon(tone));
                    i += 6 + close + 1;
                    continue;
                }
            }
        }
        if text[i..].starts_with("[badge:") {
            if let Some(close) = text[i + 7..].find(']') {
                let inner = &text[i + 7..i + 7 + close];
                let (label, tone) = match inner.split_once('|') {
                    Some((label, tone)) => (label.trim(), parse_badge_tone(tone)),
                    None => (inner.trim(), Some(DeltaTone::Accent)),
                };
                if let Some(tone) = tone {
                    if !label.is_empty() {
                        let start = plain.len();
                        plain.push('\u{2009}');
                        plain.push_str(label);
                        plain.push('\u{2009}');
                        let end = plain.len();
                        push_mark(marks, start, end, Mark::Badge(tone));
                        i += 7 + close + 1;
                        continue;
                    }
                }
            }
        }
        let ch = text[i..].chars().next().expect("in bounds");
        if ch == sentinel {
            if let Some(unicode) = math_tokens.pop_front() {
                let start = plain.len();
                plain.push_str(&unicode);
                let end = plain.len();
                push_mark(marks, start, end, Mark::Math);
                i += ch.len_utf8();
                continue;
            }
        }
        plain.push(ch);
        i += ch.len_utf8();
    }
}

fn is_positive_number(label: &str) -> bool {
    !label.is_empty()
        && label.bytes().all(|byte| byte.is_ascii_digit())
        && label.parse::<usize>().is_ok_and(|number| number > 0)
}

/// Unicode superscript digits, so a marker is one glyph and needs no baseline span support.
fn superscript(number: usize) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    number
        .to_string()
        .chars()
        .map(|digit| DIGITS[digit.to_digit(10).expect("digit") as usize])
        .collect()
}

/// The copy with markup removed but inline icon glyphs kept: what width checks use so an icon
/// still occupies its em of advance.
pub fn plain(text: &str) -> String {
    Rich::parse(text).plain
}

/// Text-only copy with markup and inline icon glyphs removed: what `deck text`, manifest titles,
/// overview cards and PDF labels show to readers and agents.
pub fn copy(text: &str) -> String {
    let rich = Rich::parse(text);
    let mut out = String::with_capacity(rich.plain.len());
    for run in rich.runs() {
        if matches!(run.mark, Some(Mark::Icon(_))) {
            continue;
        }
        if out.is_empty() {
            out.push_str(run.text.trim_start());
        } else if out.ends_with(' ') && run.text.starts_with(' ') {
            out.push_str(run.text.trim_start());
        } else {
            out.push_str(run.text);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_and_code_become_ranges() {
        let rich = Rich::parse("A **fast** `path`.");
        assert_eq!(rich.plain, "A fast path.");
        assert_eq!(rich.marks, [(2, 6, Mark::Bold), (7, 11, Mark::Code)]);
    }

    #[test]
    fn italic_needs_word_boundaries() {
        let rich = Rich::parse("_really_ and snake_case and *also*");
        assert_eq!(rich.plain, "really and snake_case and also");
        assert_eq!(rich.marks, [(0, 6, Mark::Italic), (26, 30, Mark::Italic)]);
    }

    #[test]
    fn escapes_and_unmatched_markers_stay_literal() {
        let rich = Rich::parse(r"\*not bold\* and **open");
        assert_eq!(rich.plain, "*not bold* and **open");
        assert!(rich.marks.is_empty());
    }

    #[test]
    fn marks_map_to_weight_mono_italic_and_link_spans() {
        use rune::Color;
        let rich = Rich::parse("**a** `b` _c_ [d](https://example.com)");
        let spans = rich.spans(Color::WHITE, Color::WHITE, Color::BLACK);
        assert_eq!(spans.len(), 4);
        assert_eq!(spans[0].weight, Some(700.0));
        assert!(spans[1].mono);
        assert!(spans[1].bg.is_some());
        assert!(spans[2].italic);
        assert!(spans[3].underline.is_some());
    }

    #[test]
    fn footnote_markers_become_superscript_digits() {
        let rich = Rich::parse("A claim.[^1] Another.[^12]");
        assert_eq!(rich.plain, "A claim.¹ Another.¹²");
        assert!(rich.marks.is_empty());
        let literal = Rich::parse("Escaped \\[^1] and [^note] and [^0].");
        assert_eq!(literal.plain, "Escaped [^1] and [^note] and [^0].");
        assert!(literal.marks.is_empty());
    }

    #[test]
    fn links_keep_the_label_and_drop_the_target() {
        let rich = Rich::parse("See [the guide](https://rune.dev/docs) now.");
        assert_eq!(rich.plain, "See the guide now.");
        assert_eq!(rich.marks, [(4, 13, Mark::Link)]);
        let broken = Rich::parse("See [the guide] now.");
        assert_eq!(broken.plain, "See [the guide] now.");
        assert!(broken.marks.is_empty());
    }

    #[test]
    fn ranges_are_byte_offsets_after_multibyte_text() {
        let rich = Rich::parse("héllo **wörld**");
        assert_eq!(rich.plain, "héllo wörld");
        let (start, end, mark) = rich.marks[0];
        assert_eq!(mark, Mark::Bold);
        assert_eq!(&rich.plain[start..end], "wörld");
    }

    #[test]
    fn badges_render_as_tinted_spans_and_strip_markers_from_plain_text() {
        use crate::theme;
        use rune::Color;
        let rich = Rich::parse("Ship it [badge:BETA|accent] and [badge:OK|good] now");
        assert_eq!(
            rich.plain,
            "Ship it \u{2009}BETA\u{2009} and \u{2009}OK\u{2009} now"
        );
        assert_eq!(
            rich.marks,
            [
                (8, 18, Mark::Badge(DeltaTone::Accent)),
                (23, 31, Mark::Badge(DeltaTone::Good)),
            ]
        );
        let spans = rich.spans_pal(&theme::paper());
        assert!(spans[0].bg.is_some());
        assert_eq!(spans[0].weight, Some(600.0));
        let literal = Rich::parse("keep [badge:x|unknown] and [badge:] literal");
        assert_eq!(literal.plain, "keep [badge:x|unknown] and [badge:] literal");
        assert!(literal.marks.is_empty());
        let _ = Color::WHITE;
    }

    #[test]
    fn copy_strips_markup_and_icon_glyphs_while_plain_keeps_icon_advance() {
        let text = "[icon:zap|good] Ship [badge:GA|accent] **fast**";
        assert_eq!(copy(text), "Ship \u{2009}GA\u{2009} fast");
        assert!(
            plain(text)
                .chars()
                .next()
                .is_some_and(|ch| ('\u{e000}'..='\u{f8ff}').contains(&ch))
        );
        assert_eq!(
            Rich::parse(text)
                .runs()
                .iter()
                .map(|run| run.text)
                .collect::<String>(),
            plain(text)
        );
        assert_eq!(copy("plain **copy**"), "plain copy");
    }

    #[test]
    fn inline_math_becomes_math_runs_and_escaped_dollars_stay_literal() {
        let rich = Rich::parse(r"Energy $E = mc^2$ and $\alpha + \beta$ for \$5.");
        assert_eq!(rich.plain, "Energy E = mc² and α + β for $5.");
        let ranges = rich.math_ranges();
        assert_eq!(ranges.len(), 2);
        assert_eq!(&rich.plain[ranges[0].0..ranges[0].1], "E = mc²");
        assert_eq!(&rich.plain[ranges[1].0..ranges[1].1], "α + β");
        assert!(rich.runs().iter().any(|run| run.mark == Some(Mark::Math)));
        assert_eq!(copy("Energy $E = mc^2$."), "Energy E = mc².");
        let literal = Rich::parse("Costs $5 and $10, range $5+$10 or `$x^2$` math");
        assert_eq!(
            literal.plain,
            "Costs $5 and $10, range $5+$10 or $x^2$ math"
        );
        assert!(literal.math_ranges().is_empty());
        assert!(validate_inline_math("Both $x^2$ and $\\frac{a}{b}$ work").is_ok());
        assert!(validate_inline_math("Broken $\\frac{1}$ here").is_err());
    }

    #[test]
    fn mixed_direction_runs_and_inline_tokens_are_isolated() {
        let ltr = Rich::parse("plain Latin 2026");
        assert!(ltr.isolations().is_empty());
        let rich = Rich::parse(
            "مرحبا English https://example.com/a-b 2026 مع $E = mc^2$ و [badge:RTL|good] و `code`",
        );
        let dirs: Vec<(rune::Direction, &str)> = rich
            .isolations()
            .into_iter()
            .map(|(start, end, dir)| (dir, &rich.plain[start..end]))
            .collect();
        assert!(dirs.contains(&(rune::Direction::Ltr, "English https://example.com/a-b 2026")));
        assert!(dirs.contains(&(rune::Direction::Ltr, "E = mc²")));
        assert!(dirs.contains(&(rune::Direction::Ltr, "code")));
        assert!(
            dirs.iter()
                .any(|(d, text)| *d == rune::Direction::Auto && text.contains("RTL"))
        );
        let isolates = rich.isolations();
        for pair in isolates.windows(2) {
            assert!(pair[0].1 <= pair[1].0, "isolates overlap: {isolates:?}");
        }
        for (copy, expected_dir, expected) in [
            (
                "دعم العربية مع DejaVu Sans.",
                rune::Direction::Ltr,
                "DejaVu Sans",
            ),
            ("استخدم -v الآن", rune::Direction::Ltr, "-v"),
        ] {
            let parsed = Rich::parse(copy);
            let found = parsed
                .isolations()
                .into_iter()
                .any(|(s, e, d)| d == expected_dir && &parsed.plain[s..e] == expected);
            assert!(found, "missing isolate `{expected}` in {copy}");
        }
        let ltr_base = Rich::parse("English مرحبا بالعالم more");
        let found = ltr_base
            .isolations()
            .into_iter()
            .any(|(s, e, d)| d == rune::Direction::Rtl && &ltr_base.plain[s..e] == "مرحبا بالعالم");
        assert!(found, "Arabic phrase should be one RTL isolate");
    }

    #[test]
    fn nested_markup_flattens_to_non_overlapping_marks() {
        let rich = Rich::parse("**bold _and italic_** and [**linked**](https://rune.dev)");
        assert_eq!(rich.plain, "bold and italic and linked");
        assert_eq!(rich.marks, [(0, 15, Mark::Bold), (20, 26, Mark::Link)]);
        for pair in rich.marks.windows(2) {
            assert!(pair[0].1 <= pair[1].0, "marks overlap: {:?}", rich.marks);
        }
        let spans = rich.spans(Color::WHITE, Color::WHITE, Color::BLACK);
        assert_eq!(spans.len(), 2);
    }
}
