//! Inline `$...$` math: converts the `latex-rust` AST into compact Unicode math copy that
//! Rune lays out with the embedded STIX Two Math face and the vector PDF exporter mirrors.
//!
//! This is deliberately a text layout, not a box layout: fractions use `/`, roots use `√`,
//! scripts use Unicode super/subscripts when available (falling back to `^(...)` / `_(...)`),
//! and mathematical alphabets (`\mathbb`, `\mathcal`, `\mathfrak`, ...) map to Unicode symbols.

use latex_rust::{
    AccentKind, AtomKind, Delimiter, EnvRow, IntegralKind, MathNode, MatrixStyle, PhantomKind,
    SpaceKind, TextItem, TextRun, TextStyle, glyph_char, lookup, styled_char,
};

/// Convert TeX math source into readable Unicode inline copy.
pub fn inline_text(tex: &str) -> Result<String, String> {
    let ast = latex_rust::parse(tex).map_err(|e| format!("invalid math: {e}"))?;
    let mut out = String::new();
    render_node(&ast, &mut out);
    let cleaned = normalize(&out);
    if cleaned.is_empty() {
        return Err("inline math produced empty copy".into());
    }
    Ok(cleaned)
}

fn normalize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut space = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            space = !out.is_empty();
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn push_space(out: &mut String) {
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
}

fn spaced(out: &mut String, text: &str) {
    push_space(out);
    out.push_str(text);
    out.push(' ');
}

fn render_node(node: &MathNode, out: &mut String) {
    match node {
        MathNode::Atom(ch, kind) => {
            let mapped = match ch {
                '-' => '−',
                _ => *ch,
            };
            let text = mapped.to_string();
            match kind {
                AtomKind::Bin => {
                    if is_unary_context(out) {
                        out.push_str(&text);
                    } else {
                        spaced(out, &text);
                    }
                }
                AtomKind::Rel => spaced(out, &text),
                AtomKind::Punct => out.push_str(&text),
                _ => out.push_str(&text),
            }
        }
        MathNode::Fraction(_, numerator, denominator) => {
            let mut top = String::new();
            render_node(numerator, &mut top);
            let mut bottom = String::new();
            render_node(denominator, &mut bottom);
            out.push_str(&wrap_group(top.trim()));
            out.push('/');
            out.push_str(&wrap_group(bottom.trim()));
        }
        MathNode::Radical(index, body) => {
            let mut inner = String::new();
            render_node(body, &mut inner);
            let inner = inner.trim();
            let radicand = if inner.chars().count() == 1 {
                inner.to_string()
            } else {
                format!("({inner})")
            };
            if let Some(index) = index {
                let mut degree = String::new();
                render_node(index, &mut degree);
                let degree = degree.trim();
                match degree {
                    "3" => out.push('∛'),
                    "4" => out.push('∜'),
                    other => {
                        if let Some(script) = scripts(other, true) {
                            out.push_str(&script);
                            out.push('√');
                        } else {
                            out.push_str(&format!("({other})√"));
                        }
                    }
                }
            } else {
                out.push('√');
            }
            out.push_str(&radicand);
        }
        MathNode::Superscript(base, sup) => {
            render_node(base, out);
            append_script(out, sup, true);
        }
        MathNode::Subscript(base, sub) => {
            render_node(base, out);
            append_script(out, sub, false);
        }
        MathNode::SubSup(base, sub, sup) => {
            render_node(base, out);
            append_script(out, sub, false);
            append_script(out, sup, true);
        }
        MathNode::Delimited(left, body, right) => {
            out.push_str(&delimiter_glyph(left));
            render_node(body, out);
            out.push_str(&delimiter_glyph(right));
        }
        MathNode::SizedDelim(delimiter, _, _) => out.push_str(&delimiter_glyph(delimiter)),
        MathNode::Row(items) | MathNode::Substack(items) => {
            let separator = if matches!(node, MathNode::Substack(_)) {
                "; "
            } else {
                ""
            };
            for (index, item) in items.iter().enumerate() {
                if index > 0 && !separator.is_empty() {
                    out.push_str(separator);
                }
                render_node(item, out);
            }
        }
        MathNode::Matrix(style, _, rows) => render_matrix(*style, rows, out),
        MathNode::Ref(key) => out.push_str(key),
        MathNode::Tag { star, body } => {
            if !star {
                out.push('(');
            }
            render_node(body, out);
            if !star {
                out.push(')');
            }
        }
        MathNode::Label(_) | MathNode::NoNumber | MathNode::Hline | MathNode::Strut(_, _) => {}
        MathNode::Intertext(body) => {
            push_space(out);
            render_node(body, out);
        }
        MathNode::Sum(lower, upper) => {
            out.push('∑');
            append_limits(out, lower, upper);
            push_space(out);
        }
        MathNode::Product(lower, upper) => {
            out.push('∏');
            append_limits(out, lower, upper);
            push_space(out);
        }
        MathNode::Integral(kind, lower, upper) => {
            out.push_str(match kind {
                IntegralKind::Int => "∫",
                IntegralKind::Iint => "∬",
                IntegralKind::Iiint => "∭",
                IntegralKind::Oint => "∮",
                IntegralKind::Oiint => "∯",
            });
            append_limits(out, lower, upper);
            push_space(out);
        }
        MathNode::Limit(lower) => {
            out.push_str("lim");
            if let Some(lower) = lower {
                append_script(out, lower, false);
            }
        }
        MathNode::OverUnder(base, over, under) => {
            render_node(base, out);
            if let Some(under) = under {
                append_script(out, under, false);
            }
            if let Some(over) = over {
                append_script(out, over, true);
            }
        }
        MathNode::Accent(body, kind) => {
            let mut inner = String::new();
            render_node(body, &mut inner);
            let mark = accent_mark(*kind);
            match mark {
                Some(mark) => {
                    for ch in inner.chars() {
                        out.push(ch);
                        if !ch.is_whitespace() {
                            out.push(mark);
                        }
                    }
                }
                None => out.push_str(&inner),
            }
        }
        MathNode::CancelTo(from, to) => {
            render_node(from, out);
            out.push('→');
            render_node(to, out);
        }
        MathNode::Text(run, style) => render_text_run(run, *style, out),
        MathNode::Space(space) => out.push_str(space_text(space)),
        MathNode::Operator(name, _) => {
            out.push_str(name);
            push_space(out);
        }
        MathNode::Symbol(name) => {
            let glyph = symbol_glyph(name);
            if is_relation_symbol(name) {
                spaced(out, &glyph);
            } else if is_binary_symbol(name) {
                spaced(out, &glyph);
            } else {
                out.push_str(&glyph);
            }
        }
        MathNode::Color(_, body)
        | MathNode::TextColor(_, body)
        | MathNode::ColorBox(_, body)
        | MathNode::FColorBox(_, _, body) => render_node(body, out),
        MathNode::Phantom(kind, body) => {
            if matches!(kind, PhantomKind::Vertical) {
                render_node(body, out);
            }
        }
        _ => {}
    }
}

fn is_unary_context(out: &str) -> bool {
    match out.chars().last() {
        None => true,
        Some(ch) => ch.is_whitespace() || "([{,;:=+−×·/".contains(ch),
    }
}

fn append_script(out: &mut String, node: &MathNode, superscript: bool) {
    let mut script = String::new();
    render_node(node, &mut script);
    let script = script.trim();
    if script.is_empty() {
        return;
    }
    if let Some(mapped) = scripts(script, superscript) {
        out.push_str(&mapped);
    } else {
        let marker = if superscript { '^' } else { '_' };
        out.push(marker);
        if script.chars().count() == 1 {
            out.push_str(script);
        } else {
            out.push('(');
            out.push_str(script);
            out.push(')');
        }
    }
}

fn append_limits(out: &mut String, lower: &Option<Box<MathNode>>, upper: &Option<Box<MathNode>>) {
    if let Some(lower) = lower {
        append_script(out, lower, false);
    }
    if let Some(upper) = upper {
        append_script(out, upper, true);
    }
}

fn wrap_group(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let simple = text.chars().all(|ch| {
        ch.is_alphanumeric()
            || matches!(
                ch,
                '.' | '_' | '^' | '′' | '″' | '√' | '∛' | '∜' | '(' | ')'
            )
            || is_script_char(ch)
    });
    if simple {
        text.to_string()
    } else {
        format!("({text})")
    }
}

fn scripts(text: &str, superscript: bool) -> Option<String> {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() {
            continue;
        }
        out.push(script_char(ch, superscript)?);
    }
    if out.is_empty() { None } else { Some(out) }
}

fn script_char(ch: char, superscript: bool) -> Option<char> {
    if superscript {
        Some(match ch {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' | '−' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            'x' => 'ˣ',
            'y' => 'ʸ',
            'a' => 'ᵃ',
            'b' => 'ᵇ',
            'c' => 'ᶜ',
            'd' => 'ᵈ',
            'e' => 'ᵉ',
            'f' => 'ᶠ',
            'g' => 'ᵍ',
            'h' => 'ʰ',
            'j' => 'ʲ',
            'k' => 'ᵏ',
            'l' => 'ˡ',
            'm' => 'ᵐ',
            'o' => 'ᵒ',
            'p' => 'ᵖ',
            'r' => 'ʳ',
            's' => 'ˢ',
            't' => 'ᵗ',
            'u' => 'ᵘ',
            'v' => 'ᵛ',
            'w' => 'ʷ',
            'z' => 'ᶻ',
            'A' => 'ᴬ',
            'B' => 'ᴮ',
            'D' => 'ᴰ',
            'E' => 'ᴱ',
            'G' => 'ᴳ',
            'H' => 'ᴴ',
            'I' => 'ᴵ',
            'J' => 'ᴶ',
            'K' => 'ᴷ',
            'L' => 'ᴸ',
            'M' => 'ᴹ',
            'N' => 'ᴺ',
            'O' => 'ᴼ',
            'P' => 'ᴾ',
            'R' => 'ᴿ',
            'T' => 'ᵀ',
            'U' => 'ᵁ',
            'V' => 'ⱽ',
            'W' => 'ᵂ',
            _ => return None,
        })
    } else {
        Some(match ch {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' | '−' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'h' => 'ₕ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'l' => 'ₗ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            _ => return None,
        })
    }
}

fn is_script_char(ch: char) -> bool {
    ('\u{2070}'..='\u{209F}').contains(&ch)
        || ('\u{1D2C}'..='\u{1D6A}').contains(&ch)
        || matches!(ch, 'ⱼ' | 'ⱽ' | '₌' | '⁼')
}

fn render_matrix(style: MatrixStyle, rows: &[EnvRow], out: &mut String) {
    let (open, close) = match style {
        MatrixStyle::Pmatrix => ("(", ")"),
        MatrixStyle::Bmatrix => ("[", "]"),
        MatrixStyle::Vmatrix => ("|", "|"),
        MatrixStyle::VVmatrix => ("‖", "‖"),
        MatrixStyle::BBmatrix => ("{", "}"),
        MatrixStyle::Cases => ("{", ""),
        _ => ("", ""),
    };
    out.push_str(open);
    let mut first_row = true;
    for row in rows {
        let cells = match row {
            EnvRow::Cells { cells, .. } => cells,
            EnvRow::Hline => continue,
            EnvRow::Intertext(body) => {
                if !first_row {
                    out.push_str("; ");
                }
                first_row = false;
                render_node(body, out);
                continue;
            }
        };
        if !first_row {
            out.push_str("; ");
        }
        first_row = false;
        for (index, cell) in cells.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            render_node(cell, out);
        }
    }
    out.push_str(close);
}

fn render_text_run(run: &TextRun, style: TextStyle, out: &mut String) {
    for item in run.items() {
        match item {
            TextItem::Str(text) => {
                for ch in text.chars() {
                    out.push(styled_char(ch, style));
                }
            }
            TextItem::Space | TextItem::ControlSpace | TextItem::NoBreakSpace => out.push(' '),
            TextItem::Symbol(name) => out.push_str(&symbol_glyph(name)),
            TextItem::Nested(style, nested) => render_text_run(nested, *style, out),
            TextItem::Math(node) => render_node(node, out),
        }
    }
}

fn space_text(kind: &SpaceKind) -> &'static str {
    match kind {
        SpaceKind::Thin | SpaceKind::Medium => "\u{2009}",
        SpaceKind::Thick => "\u{2005}",
        SpaceKind::NegThin => "",
        SpaceKind::Quad => " ",
        SpaceKind::Qquad => "  ",
        SpaceKind::ControlSpace => " ",
        SpaceKind::Hspace(dim) => {
            if f32::from_bits(dim.to_ieee32_bits()) > 0.0 {
                " "
            } else {
                ""
            }
        }
    }
}

fn delimiter_glyph(delimiter: &Delimiter) -> String {
    match delimiter {
        Delimiter::Empty => String::new(),
        Delimiter::Char(ch) => ch.to_string(),
        Delimiter::Named(name) => match name.as_str() {
            "{" | "lbrace" => "{".into(),
            "}" | "rbrace" => "}".into(),
            "|" => "‖".into(),
            _ => symbol_glyph(name),
        },
    }
}

fn accent_mark(kind: AccentKind) -> Option<char> {
    Some(match kind {
        AccentKind::Hat | AccentKind::WideHat => '\u{0302}',
        AccentKind::Check => '\u{030C}',
        AccentKind::Breve => '\u{0306}',
        AccentKind::Acute => '\u{0301}',
        AccentKind::Grave => '\u{0300}',
        AccentKind::Tilde | AccentKind::WideTilde => '\u{0303}',
        AccentKind::Bar | AccentKind::Overline => '\u{0304}',
        AccentKind::Underline => '\u{0332}',
        AccentKind::Vec | AccentKind::Overrightarrow => '\u{20D7}',
        AccentKind::Overleftarrow | AccentKind::Underleftarrow => '\u{20D6}',
        AccentKind::Overleftrightarrow | AccentKind::Underleftrightarrow => '\u{20E1}',
        AccentKind::Underrightarrow => '\u{20D7}',
        AccentKind::Dot => '\u{0307}',
        AccentKind::Ddot => '\u{0308}',
        AccentKind::Dddot => '\u{20DB}',
        AccentKind::Ddddot => '\u{20DC}',
        AccentKind::Ring => '\u{030A}',
        AccentKind::Not => '\u{0338}',
        AccentKind::Cancel
        | AccentKind::BCancel
        | AccentKind::XCancel
        | AccentKind::Boxed
        | AccentKind::Overbrace
        | AccentKind::Underbrace => return None,
    })
}

fn symbol_glyph(name: &str) -> String {
    if let Some(ch) = glyph_char(&format!("\\{name}")) {
        return ch.to_string();
    }
    lookup(&format!("\\{name}"))
        .map(|entry| entry.glyph.to_string())
        .filter(|glyph| !glyph.is_empty() && !glyph.starts_with('\\'))
        .unwrap_or_else(|| name.to_string())
}

fn is_relation_symbol(name: &str) -> bool {
    matches!(
        name,
        "le" | "leq"
            | "ge"
            | "geq"
            | "ne"
            | "neq"
            | "approx"
            | "equiv"
            | "sim"
            | "simeq"
            | "propto"
            | "ll"
            | "gg"
            | "in"
            | "notin"
            | "ni"
            | "subset"
            | "subseteq"
            | "supset"
            | "supseteq"
            | "to"
            | "rightarrow"
            | "leftarrow"
            | "leftrightarrow"
            | "Rightarrow"
            | "Leftarrow"
            | "Leftrightarrow"
            | "mapsto"
            | "implies"
            | "iff"
            | "parallel"
            | "perp"
            | "mid"
            | "models"
            | "vdash"
            | "dashv"
            | "prec"
            | "succ"
    )
}

fn is_binary_symbol(name: &str) -> bool {
    matches!(
        name,
        "times"
            | "cdot"
            | "div"
            | "pm"
            | "mp"
            | "ast"
            | "star"
            | "circ"
            | "bullet"
            | "cap"
            | "cup"
            | "setminus"
            | "oplus"
            | "ominus"
            | "otimes"
            | "oslash"
            | "odot"
            | "wedge"
            | "vee"
            | "land"
            | "lor"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_greek_operators_scripts_and_fractions() {
        assert_eq!(inline_text(r"\alpha + \beta").unwrap(), "α + β");
        assert_eq!(inline_text("x^2 + y_i").unwrap(), "x² + yᵢ");
        assert_eq!(
            inline_text(r"\frac{QK^T}{\sqrt{d_k}}").unwrap(),
            "QKᵀ/√(dₖ)"
        );
        assert_eq!(inline_text(r"\mathbb{R}^n").unwrap(), "ℝⁿ");
        assert_eq!(inline_text(r"\sum_{i=1}^n i").unwrap(), "∑ᵢ₌₁ⁿ i");
        assert_eq!(inline_text(r"\vec{v} \cdot \hat{n}").unwrap(), "v⃗ ⋅ n̂");
        assert!(inline_text(r"\frac{1}").is_err());
        assert!(inline_text(r"\unknowncommand").is_err());
    }
}
