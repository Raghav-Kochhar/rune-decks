//! Text-first slides: cover, statement, bullets, code, compare, quote, agenda and closing.

use rune::{Color, Curve, Easing, El, TextStyle, col, el, row, text};

use super::*;
use crate::code::{Kind, Lang, tokenize};
use crate::deck::{CompareSide, Deck, H, Tone, W};
use crate::model::style::RevealStyle;
use crate::theme::{self, Pal, Syn};
/// Inline **bold**, `code` and _italic_ stay one text element, so wrapping still works.
pub(super) fn rich_text(content: &str, style: TextStyle, color: Color, pal: &Pal) -> El {
    let rich = crate::rich::Rich::parse(content);
    let spans = rich.spans_pal(pal);
    let icons = rich.icon_ranges();
    let math = rich.math_ranges();
    if !icons.is_empty() {
        crate::icons::register();
    }
    let isolations = rich.isolations();
    crate::pdf_vector::note_rich(&rich.plain, rich.paints(pal), isolations.clone());
    let mut node = if spans.is_empty() {
        text(rich.plain)
    } else {
        rune::rich(rich.plain, spans)
    };
    node = node.font(style).color(color);
    let mut families: Vec<(std::ops::Range<usize>, rune::SpanFamily)> = Vec::new();
    for (start, end) in icons {
        families.push((start..end, rune::SpanFamily::named("lucide")));
    }
    for (start, end) in math {
        families.push((start..end, rune::SpanFamily::named("STIX Two Math")));
    }
    if !families.is_empty() {
        node = node.span_families(families);
    }
    for (start, end, dir) in isolations {
        node = node.isolate(start..end, dir);
    }
    node
}

/// A whisper-quiet elevation for cards; invisible on dark, soft on paper and light.
pub(super) fn shadowed(node: El) -> El {
    node.shadow(2.0, 12.0, rune::hex("#000000").expect("black").alpha(0.05))
}

fn reveal_row(node: El, visible: bool, style: RevealStyle) -> El {
    let node = node.opacity(if visible { 1.0 } else { 0.0 });
    match style {
        RevealStyle::Instant => node,
        RevealStyle::FadeUp => node
            .offset(0.0, if visible { 0.0 } else { 10.0 })
            .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT))
            .offset_motion(Curve::tween(0.18, Easing::EASE_OUT)),
    }
}

pub(super) fn kicker(pal: &Pal, s: &str) -> El {
    row()
        .items_center()
        .gap(10.0)
        .child(el().size(6.0, 6.0).radius(3.0).fill(pal.accent))
        .child(text(s).font(theme::KICKER).color(pal.accent))
}

pub(super) fn display_lines(lines: &[&str], pal: &Pal) -> El {
    let mut c = col().gap(0.0);
    for line in lines {
        c = c.child(rich_text(
            line,
            pal.display_font(theme::DISPLAY),
            pal.text,
            pal,
        ));
    }
    c
}

pub(super) fn cover(kicker_s: &str, title: &[&str], lead: &str, meta: &str, pal: &Pal) -> El {
    // A ruler motif, three hairlines stepping down from the top right.
    let ruler = col()
        .absolute(W - theme::MARGIN_X - 220.0, 120.0)
        .gap(10.0)
        .items_end();
    let ruler = ruler
        .child(el().w(220.0).h(1.0).fill(pal.line))
        .child(el().w(150.0).h(1.0).fill(pal.line))
        .child(el().w(90.0).h(1.0).fill(pal.accent));

    el().size(W, H)
        .child(ruler)
        .child(
            col()
                .absolute(theme::MARGIN_X, 150.0)
                .size(760.0, 380.0)
                .child(kicker(pal, kicker_s))
                .child(el().h(26.0))
                .child(display_lines(title, pal))
                .child(el().h(30.0))
                .child(rich_text(lead, theme::LEAD, pal.muted, pal).wrap()),
        )
        .child(
            text(meta)
                .font(theme::SMALL)
                .color(pal.dim)
                .absolute(theme::MARGIN_X, H - 150.0),
        )
}

pub(super) fn statement(lines: &[&str], note: &str, pal: &Pal) -> El {
    let mut body = col().w(1000.0).items_center().gap(0.0);
    for line in lines {
        body = body.child(rich_text(line, theme::STATEMENT, pal.text, pal));
    }
    el().size(W, H).center().child(
        body.child(el().h(34.0))
            .child(el().w(56.0).h(3.0).fill(pal.accent))
            .child(el().h(30.0))
            .child(
                rich_text(note, theme::LEAD, pal.muted, pal)
                    .wrap()
                    .max_w(880.0),
            ),
    )
}

pub(super) fn bullets(
    deck: &Deck,
    i: usize,
    step: usize,
    kicker_s: &str,
    title: &str,
    items: &[(&str, &str)],
    pal: &Pal,
) -> El {
    let visible = deck.slides[i].visible(step);
    let mut list = col().w_full();
    for (n, (term, desc)) in items.iter().enumerate() {
        let mut item = col().w_full();
        if n > 0 {
            item = item.child(el().w_full().h(1.0).fill(pal.line));
        }
        item = item.child(
            row()
                .w_full()
                .h(theme::BULLET_ROW_H)
                .items_center()
                .gap(26.0)
                .child(
                    text(format!("{:02}", n + 1))
                        .font(theme::NUM)
                        .color(pal.accent)
                        .w(46.0),
                )
                .child(
                    col()
                        .gap(3.0)
                        .justify_center()
                        .child(rich_text(term, theme::ITEM, pal.text, pal))
                        .child(rich_text(desc, theme::BODY, pal.muted, pal).wrap()),
                ),
        );
        // Unrevealed rows keep their height and only lose their pixels, so revealing the next
        // step never shifts the rows above it.
        let row_style = deck.style(i).reveal_style.unwrap_or_default();
        list = list.child(reveal_row(
            item.key(format!("s{i}-item-{n}")),
            n < visible,
            row_style,
        ));
    }
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(26.0))
        .child(list)
}

pub(super) fn code(
    deck: &Deck,
    i: usize,
    step: usize,
    kicker_s: &str,
    title: &str,
    lang: Lang,
    label: &str,
    src: &str,
    note: &str,
    diff: bool,
    filename: &str,
    highlight: &[usize],
    pal: &Pal,
    syn: &Syn,
) -> El {
    let lines: Vec<&str> = src.lines().collect();
    let style = theme::code_style(lines.len());
    let line_h = style.line_height;
    let panel_h = theme::code_panel_height(lines.len());
    let unified = if diff {
        crate::diff::parse_unified(src)
    } else {
        None
    };

    let visible = deck.slides[i].visible(step);
    let mut body = col().w_full().padding(theme::CODE_PAD).gap(0.0);
    for (n, line) in lines.iter().enumerate() {
        let emphasized = highlight.contains(&(n + 1));
        if let Some(parsed) = &unified {
            let entry = &parsed[n];
            use crate::diff::DiffKind;
            let (marker, color, tint) = match entry.kind {
                DiffKind::Header => ("", pal.muted, Some(pal.line.alpha(0.25))),
                DiffKind::Hunk => ("", pal.accent, Some(pal.accent.alpha(0.08))),
                DiffKind::Add => ("+", pal.good, Some(pal.good.alpha(0.10))),
                DiffKind::Remove => ("-", pal.bad, Some(pal.bad.alpha(0.10))),
                DiffKind::Context => (" ", pal.muted, None),
            };
            let mut lr = row().w_full().h(line_h).items_center().gap(0.0);
            if let Some(tint) = tint {
                lr = lr.fill(tint);
            }
            if matches!(entry.kind, DiffKind::Add | DiffKind::Remove) {
                lr = lr.border_sides([0.0, 0.0, 0.0, 3.0], color);
            }
            if matches!(entry.kind, DiffKind::Header | DiffKind::Hunk) {
                lr = lr.child(el().w(92.0).child(text(marker).font(style).color(color)));
            } else {
                let old_color = if entry.old_no.is_some() && matches!(entry.kind, DiffKind::Remove)
                {
                    pal.bad
                } else {
                    pal.dim
                };
                let new_color = if entry.new_no.is_some() && matches!(entry.kind, DiffKind::Add) {
                    pal.good
                } else {
                    pal.dim
                };
                lr = lr.child(
                    text(entry.old_no.map(|v| format!("{v:>4}")).unwrap_or_default())
                        .font(theme::MONO_SMALL)
                        .color(old_color)
                        .w(38.0),
                );
                lr = lr.child(
                    text(entry.new_no.map(|v| format!("{v:>4}")).unwrap_or_default())
                        .font(theme::MONO_SMALL)
                        .color(new_color)
                        .w(38.0),
                );
                lr = lr.child(
                    row()
                        .w(16.0)
                        .justify_center()
                        .child(text(marker).font(style).color(color)),
                );
            }
            for tok in tokenize(&entry.text, lang) {
                lr = lr.child(text(tok.text).font(style).color(token_color(tok.kind, syn)));
            }
            let row_style = deck.style(i).reveal_style.unwrap_or_default();
            body = body.child(reveal_row(
                lr.key(format!("s{i}-line-{n}")),
                n < visible,
                row_style,
            ));
            continue;
        }
        let mut lr = row().w_full().h(line_h).items_center().gap(0.0).child(
            text(format!("{:>2}", n + 1))
                .font(theme::MONO_SMALL)
                .color(if emphasized { pal.accent } else { pal.dim })
                .w(theme::CODE_GUTTER_W),
        );
        if diff {
            let first = line.chars().next();
            let (marker, rest) = match first {
                Some(c @ ('+' | '-')) => (Some(c), &line[c.len_utf8()..]),
                Some(' ') => (None, &line[1..]),
                _ => (None, *line),
            };
            let (color, tint) = match marker {
                Some('+') => (pal.good, Some(pal.good.alpha(0.10))),
                Some('-') => (pal.bad, Some(pal.bad.alpha(0.10))),
                _ => (pal.muted, None),
            };
            if let Some(tint) = tint {
                lr = lr.fill(tint);
            }
            if let Some(c) = marker {
                lr = lr.border_sides(
                    [0.0, 0.0, 0.0, 3.0],
                    if c == '+' { pal.good } else { pal.bad },
                );
            }
            lr = lr.child(
                row().w(16.0).child(
                    text(match marker {
                        Some('+') => "+",
                        Some('-') => "-",
                        _ => " ",
                    })
                    .font(style)
                    .color(color),
                ),
            );
            for tok in tokenize(rest, lang) {
                lr = lr.child(text(tok.text).font(style).color(token_color(tok.kind, syn)));
            }
        } else {
            if emphasized {
                lr = lr.fill(pal.accent.alpha(0.08));
            }
            for tok in tokenize(line, lang) {
                lr = lr.child(text(tok.text).font(style).color(token_color(tok.kind, syn)));
            }
        }
        // Hidden lines keep their row height: revealing a step never reflows the panel.
        let row_style = deck.style(i).reveal_style.unwrap_or_default();
        body = body.child(reveal_row(
            lr.key(format!("s{i}-line-{n}")),
            n < visible,
            row_style,
        ));
    }

    let header = row()
        .w_full()
        .h(theme::CODE_HEADER_H)
        .items_center()
        .px(theme::CODE_PAD)
        .child(el().size(6.0, 6.0).radius(3.0).fill(pal.accent))
        .child(el().w(10.0).h(1.0))
        .child(if filename.is_empty() {
            text(String::new()).font(theme::MONO_SMALL)
        } else {
            text(filename).font(theme::MONO_SMALL).color(pal.muted)
        })
        .child(el().grow(1.0))
        .child(
            row()
                .h(22.0)
                .px(9.0)
                .radius(11.0)
                .fill(pal.line.alpha(0.5))
                .items_center()
                .child(
                    text(if unified.is_some() {
                        format!("{} · unified diff", lang_name(lang))
                    } else if diff {
                        format!("{} · diff", lang_name(lang))
                    } else {
                        label.to_string()
                    })
                    .font(theme::MONO_SMALL)
                    .color(pal.muted),
                ),
        );

    let panel = shadowed(col())
        .key(format!("s{i}-panel"))
        .dir(rune::Direction::Ltr)
        .w_full()
        .h(panel_h)
        .fill(pal.panel)
        .radius(14.0)
        .border(1.0, pal.line)
        .clip_soft(14.0)
        .child(header)
        .child(el().w_full().h(1.0).fill(pal.line))
        .child(body);

    let mut stack = content(i);
    if lines.len() <= 8 {
        stack = stack.justify_center();
    }
    stack
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(22.0))
        .child(panel)
        .child(el().h(18.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn lang_name(lang: Lang) -> &'static str {
    lang.name()
}

pub(super) fn token_color(kind: Kind, syn: &Syn) -> rune::Color {
    match kind {
        Kind::Plain => syn.plain,
        Kind::Kw => syn.kw,
        Kind::Str => syn.string,
        Kind::Num => syn.number,
        Kind::Com => syn.comment,
        Kind::Func => syn.func,
        Kind::Ty => syn.ty,
        Kind::Punct => syn.punct,
        Kind::Mac => syn.mac,
    }
}

pub(super) fn compare(
    i: usize,
    kicker_s: &str,
    title: &str,
    left: CompareSide,
    right: CompareSide,
    note: &str,
    pal: &Pal,
) -> El {
    content(i)
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(28.0))
        .child(
            row()
                .w_full()
                .items_start()
                .gap(24.0)
                .child(card(left, pal))
                .child(card(right, pal)),
        )
        .child(el().grow(1.0))
        .child(rich_text(note, theme::SMALL, pal.dim, pal).wrap())
}

pub(super) fn card(side: CompareSide, pal: &Pal) -> El {
    let tone = if side.tone == Tone::Good {
        pal.good
    } else {
        pal.bad
    };
    let mut rows = col().gap(theme::COMPARE_ROWS_GAP);
    for r in side.rows {
        rows = rows.child(
            row()
                .gap(12.0)
                .items_start()
                .child(
                    row()
                        .pt(9.0)
                        .child(el().size(5.0, 5.0).radius(2.5).fill(tone)),
                )
                .child(rich_text(r, theme::BODY, pal.text, pal).wrap().grow(1.0)),
        );
    }
    shadowed(col())
        .grow(1.0)
        .h(theme::COMPARE_CARD_H)
        .justify_center()
        .fill(pal.panel)
        .border(1.0, pal.line)
        .radius(16.0)
        .padding(theme::CARD_PAD)
        .child(
            row()
                .gap(10.0)
                .items_center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(tone))
                .child(
                    text(side.title)
                        .font(pal.display_font(theme::H2))
                        .color(tone),
                ),
        )
        .child(el().h(22.0))
        .child(rows)
}

pub(super) fn quote(
    kicker_s: &str,
    lines: &[&str],
    author: &str,
    role: &str,
    note: &str,
    pal: &Pal,
) -> El {
    let short = lines.iter().map(|line| line.chars().count()).sum::<usize>() <= 70;
    let style = if short {
        theme::QUOTE_SHORT
    } else {
        theme::QUOTE
    };
    let mut quote_col = col()
        .pl(30.0)
        .border_sides([0.0, 0.0, 0.0, 3.0], pal.accent);
    for line in lines {
        quote_col = quote_col.child(text(*line).font(style).color(pal.text).wrap());
    }
    let mut attribution = row().items_center().gap(8.0).child(
        text(format!("— {author}"))
            .font(theme::ITEM)
            .color(pal.text),
    );
    if !role.is_empty() {
        attribution = attribution.child(
            text(format!("· {role}"))
                .font(theme::SMALL)
                .color(pal.muted),
        );
    }
    quote_col = quote_col.child(el().h(28.0)).child(attribution);
    let mut body = col()
        .w(if short { 1100.0 } else { 980.0 })
        .gap(0.0)
        .child(kicker(pal, kicker_s))
        .child(el().h(28.0))
        .child(quote_col);
    if !note.is_empty() {
        body = body.child(el().h(28.0)).child(
            rich_text(note, theme::SMALL, pal.muted, pal)
                .wrap()
                .max_w(900.0),
        );
    }
    el().size(W, H).center().child(body)
}

pub(super) fn agenda(
    i: usize,
    kicker_s: &str,
    title: &str,
    items: &[(&str, &str)],
    active: usize,
    note: &str,
    pal: &Pal,
) -> El {
    let mut list = col().w_full();
    for (n, (item, detail)) in items.iter().enumerate() {
        let is_active = active == n + 1;
        let number_color = if active == 0 || is_active {
            pal.accent
        } else {
            pal.dim
        };
        let mut row_el = row()
            .w_full()
            .h(54.0)
            .gap(20.0)
            .items_center()
            .child(
                text(format!("{:02}", n + 1))
                    .font(theme::NUM)
                    .color(number_color)
                    .w(40.0),
            )
            .child(
                col()
                    .gap(1.0)
                    .child(text(*item).font(theme::ITEM).color(pal.text))
                    .child(if detail.is_empty() {
                        text(String::new()).font(theme::SMALL)
                    } else {
                        text(*detail).font(theme::SMALL).color(pal.muted)
                    }),
            );
        if is_active {
            row_el = row_el
                .fill(pal.accent.alpha(0.07))
                .pl(14.0)
                .border_sides([0.0, 0.0, 0.0, 3.0], pal.accent);
        } else if active != 0 {
            row_el = row_el.opacity(0.55);
        }
        if n > 0 {
            list = list.child(el().w_full().h(1.0).fill(pal.line));
        }
        list = list.child(row_el);
    }
    let mut stack = content(i);
    if items.len() <= 4 {
        stack = stack.justify_center();
    }
    stack
        .child(kicker(pal, kicker_s))
        .child(el().h(16.0))
        .child(rich_text(title, pal.display_font(theme::H1), pal.text, pal).wrap())
        .child(el().h(24.0))
        .child(list)
        .child(el().h(18.0))
        .child(rich_text(note, theme::SMALL, pal.muted, pal).wrap())
}

pub(super) fn section(kicker_s: &str, number: &str, title: &str, note: &str, pal: &Pal) -> El {
    el().size(W, H).child(
        col()
            .absolute(theme::MARGIN_X, 110.0)
            .size(theme::CONTENT_W, 480.0)
            .justify_center()
            .items_start()
            .gap(18.0)
            .child(kicker(pal, kicker_s))
            .child(
                text(number)
                    .font(pal.display_font(theme::SECTION_NUM))
                    .color(pal.accent),
            )
            .child(rich_text(title, pal.display_font(theme::STATEMENT), pal.text, pal).wrap())
            .child(el().w(72.0).h(3.0).fill(pal.accent))
            .child(
                rich_text(note, theme::LEAD, pal.muted, pal)
                    .wrap()
                    .max_w(820.0),
            ),
    )
}

pub(super) fn end(title: &[&str], lead: &str, url: &str, pal: &Pal) -> El {
    let mut body = col().items_center().gap(0.0);
    for line in title {
        body = body.child(
            text(*line)
                .font(pal.display_font(theme::STATEMENT))
                .color(pal.text),
        );
    }
    el().size(W, H).center().child(
        body.child(el().h(30.0))
            .child(el().w(56.0).h(3.0).fill(pal.accent))
            .child(el().h(28.0))
            .child(
                text(lead)
                    .font(theme::LEAD)
                    .color(pal.muted)
                    .wrap()
                    .max_w(800.0),
            )
            .child(el().h(38.0))
            .child(text(url).font(theme::MONO).color(pal.accent)),
    )
}
