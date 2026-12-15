//! Deterministic Markdown to deck compiler. No heuristics that vary between runs: `---` splits
//! slides, pulldown-cmark parses each slide body, headings become titles, fenced code/tables/
//! lists/quotes/mermaid/math become typed layouts, and `<!-- notes: ... -->` becomes speaker notes.

use std::ops::Range;
use std::sync::LazyLock;

use gray_matter::Matter;
use gray_matter::engine::YAML;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use pulldown_cmark_to_cmark::cmark;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Default, Deserialize)]
struct ImportMeta {
    title: Option<String>,
    theme: Option<String>,
    kicker: Option<String>,
    max_slides: Option<usize>,
    meta: Option<String>,
}

/// Compile Markdown text into canonical deck JSON.
pub fn compile_markdown(
    source: &str,
    title_override: Option<&str>,
    theme_override: Option<&str>,
) -> Result<String, String> {
    let text = source.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.lines().collect();
    let mut index = 0usize;
    let mut meta = ImportMeta::default();
    if lines.first().map(|line| line.trim()) == Some("---") {
        let Some(closing_offset) = lines[1..].iter().position(|line| line.trim() == "---") else {
            return Err("frontmatter starts with `---` but has no closing `---`".into());
        };
        let closing = closing_offset + 1;
        let yaml = lines[1..closing].join("\n");
        let document = format!("---\n{yaml}\n---\n");
        let parsed = Matter::<YAML>::new()
            .parse::<ImportMeta>(&document)
            .map_err(|e| format!("frontmatter: {e}"))?;
        if let Some(data) = parsed.data {
            meta = data;
        }
        index = closing + 1;
    }
    let meta_title = meta.title.unwrap_or_default();
    let meta_theme = meta.theme.unwrap_or_else(|| "dark".to_string());
    let meta_kicker = meta.kicker;
    let meta_max = meta.max_slides;
    let meta_meta = meta.meta;

    // Slide split uses pulldown-cmark so `---` rules inside fenced code never split a slide.
    let body = lines[index..].join("\n");
    let mut chunks: Vec<String> = Vec::new();
    let mut chunk_start = 0usize;
    for (event, range) in Parser::new(&body).into_offset_iter() {
        if matches!(event, Event::Rule)
            && body
                .get(range.clone())
                .is_some_and(|rule| rule.trim() == "---")
        {
            let chunk = &body[chunk_start..range.start];
            if !chunk.trim().is_empty() {
                chunks.push(chunk.trim_matches('\n').to_string());
            }
            chunk_start = range.end;
        }
    }
    let tail = &body[chunk_start..];
    if !tail.trim().is_empty() {
        chunks.push(tail.trim_matches('\n').to_string());
    }
    if chunks.is_empty() {
        return Err("the Markdown file has no slides".into());
    }
    let theme = theme_override.map(str::to_string).unwrap_or(meta_theme);
    if !matches!(theme.as_str(), "dark" | "paper" | "light" | "high-contrast") {
        return Err(format!(
            "unknown theme `{theme}`; use dark, paper, light or high-contrast"
        ));
    }
    let mut slides: Vec<Value> = Vec::new();
    let mut used_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let total = chunks.len();
    for (n, chunk) in chunks.iter().enumerate() {
        let slide_index = n + 1;
        let cover = n == 0 && total > 1;
        let slide = compile_slide(
            chunk,
            slide_index,
            cover,
            meta_kicker.as_deref(),
            meta_meta.as_deref(),
            &mut used_ids,
        )?;
        slides.push(slide);
    }
    let mut root = serde_json::Map::new();
    root.insert("version".into(), json!(1));
    root.insert(
        "title".into(),
        json!(title_override.map(str::to_string).unwrap_or_else(|| {
            if meta_title.is_empty() {
                "Imported Deck".to_string()
            } else {
                meta_title
            }
        })),
    );
    root.insert("theme".into(), json!(theme));
    if let Some(max) = meta_max {
        root.insert("max_slides".into(), json!(max));
    }
    root.insert("slides".into(), Value::Array(slides));
    let text =
        serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())? + "\n";
    // Mermaid fences stay raw at import time: `Deck::parse` validates them with the real
    // renderer, so importing notes with diagrams that need later edits still succeeds.
    let canonical = crate::deck::Deck::canonical(&text)?;
    Ok(canonical)
}

fn slug(text: &str, fallback: &str) -> String {
    let mut id = slug::slugify(text);
    if id.len() > 24 {
        id.truncate(24);
        while id.ends_with('-') {
            id.pop();
        }
    }
    if id.is_empty() {
        fallback.to_string()
    } else {
        id
    }
}

fn assign_id(used: &mut std::collections::HashSet<String>, base: &str) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

fn uppercase_first(text: &str) -> String {
    let word = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|word| !word.is_empty())
        .unwrap_or("DECK");
    let upper = word.to_ascii_uppercase();
    upper.chars().take(14).collect()
}

fn wrap_words(text: &str, max_chars: usize, max_lines: usize) -> Result<Vec<String>, String> {
    for word in text.split_whitespace() {
        if word.chars().count() > max_chars {
            return Err(format!("word `{word}` is too long for a statement line"));
        }
    }
    let options = textwrap::Options::new(max_chars)
        .word_splitter(textwrap::WordSplitter::NoHyphenation)
        .break_words(false);
    let lines: Vec<String> = textwrap::wrap(text, options)
        .into_iter()
        .map(|line| line.into_owned())
        .collect();
    if lines.len() > max_lines {
        return Err(format!(
            "paragraph needs {} lines at {max_chars} characters; split it or use a bullet list",
            lines.len()
        ));
    }
    Ok(lines)
}

/// Canonical code language name from the original info token. Existing deck aliases keep
/// their historical canonical names; Rune Highlights' remaining names and aliases resolve to
/// its canonical language name, and unknown non-empty tokens pass through lowercased.
fn lang_name(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "rust" | "rs" => "rust".to_string(),
        "python" | "py" => "python".to_string(),
        "typescript" | "ts" | "javascript" | "js" => "typescript".to_string(),
        "json" => "json".to_string(),
        "sql" => "sql".to_string(),
        "shell" | "sh" | "bash" | "zsh" | "console" => "shell".to_string(),
        "c" => "c".to_string(),
        "cpp" | "c++" | "cxx" | "cc" => "cpp".to_string(),
        "go" | "golang" => "go".to_string(),
        "java" => "java".to_string(),
        "ruby" | "rb" => "ruby".to_string(),
        "yaml" | "yml" => "yaml".to_string(),
        "markdown" | "md" => "markdown".to_string(),
        "html" | "htm" => "html".to_string(),
        "css" => "css".to_string(),
        "" | "text" | "plain" | "txt" | "plaintext" => "text".to_string(),
        _ => match rune_highlights::Lang::from_name(&lower) {
            Some(lang) if lang != rune_highlights::Lang::PLAIN => lang.name().to_string(),
            _ => lower,
        },
    }
}

/// Remove HTML comments from a fragment, collecting `notes:`/`note:` comments in source order.
fn take_comments(text: &str, notes: &mut Vec<String>) -> String {
    static COMMENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<!--(.*?)-->").expect("valid HTML comment regex"));
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for captures in COMMENT.captures_iter(text) {
        let Some(full) = captures.get(0) else {
            continue;
        };
        out.push_str(&text[last..full.start()]);
        let body = captures
            .get(1)
            .map(|capture| capture.as_str().trim())
            .unwrap_or("");
        if let Some(note) = body
            .strip_prefix("notes:")
            .or_else(|| body.strip_prefix("note:"))
        {
            notes.push(note.trim().to_string());
        }
        last = full.end();
    }
    out.push_str(&text[last..]);
    out
}

fn join_text_lines(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn info_tokens(info: &str) -> Vec<String> {
    shlex::split(info).unwrap_or_default()
}

fn code_block(info: &str, body: String) -> Block {
    let tokens = info_tokens(info);
    let first = tokens.first().cloned().unwrap_or_default();
    let mut filename = String::new();
    for token in tokens.iter().skip(1) {
        if let Some(value) = token
            .strip_prefix("filename=")
            .or_else(|| token.strip_prefix("title="))
        {
            filename = value.trim_matches(|ch| ch == '"' || ch == '\'').to_string();
        }
    }
    if first.eq_ignore_ascii_case("mermaid") {
        let source = body.strip_suffix('\n').unwrap_or(&body).to_string();
        Block::Mermaid(source)
    } else if matches!(first.as_str(), "math" | "latex" | "tex") {
        Block::Math(body)
    } else {
        let lang = if first.is_empty() {
            "text".to_string()
        } else {
            first
        };
        Block::Code {
            lang,
            filename,
            lines: body.lines().map(str::to_string).collect(),
        }
    }
}

fn skip_block(events: &[(Event<'_>, Range<usize>)], start: usize) -> usize {
    let mut depth = 0usize;
    let mut index = start;
    while index < events.len() {
        match &events[index].0 {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    index
}

fn collect_code_block(events: &[(Event<'_>, Range<usize>)], start: usize) -> (String, usize) {
    let mut body = String::new();
    let mut index = start + 1;
    let mut depth = 1usize;
    while index < events.len() {
        match &events[index].0 {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    index += 1;
                    break;
                }
            }
            Event::Text(text) => body.push_str(text),
            _ => {}
        }
        index += 1;
    }
    (body, index)
}

fn parse_list_item(
    events: &[(Event<'_>, Range<usize>)],
    index: &mut usize,
    notes: &mut Vec<String>,
) -> String {
    let mut collected: Vec<Event<'_>> = Vec::new();
    let mut j = *index + 1;
    let mut depth = 1usize;
    while j < events.len() && depth > 0 {
        match &events[j].0 {
            Event::Start(Tag::List(_)) if depth == 1 => {
                let mut nested = 1usize;
                j += 1;
                while j < events.len() && nested > 0 {
                    match &events[j].0 {
                        Event::Start(Tag::List(_)) => nested += 1,
                        Event::End(TagEnd::List(_)) => nested -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                continue;
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                let leftover = take_comments(html, notes);
                if !leftover.is_empty() {
                    collected.push(Event::Text(leftover.into()));
                }
            }
            Event::Start(_) => {
                depth += 1;
                collected.push(events[j].0.clone());
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    j += 1;
                    break;
                }
                collected.push(events[j].0.clone());
            }
            event => collected.push(event.clone()),
        }
        j += 1;
    }
    *index = j;
    let mut raw = String::new();
    let _ = cmark(collected.iter(), &mut raw, Options::empty());
    join_text_lines(&raw)
}

fn parse_list(
    events: &[(Event<'_>, Range<usize>)],
    index: &mut usize,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let mut items = Vec::new();
    let mut j = *index + 1;
    let mut depth = 1usize;
    while j < events.len() && depth > 0 {
        match &events[j].0 {
            Event::Start(Tag::List(_)) => {
                depth += 1;
                j += 1;
            }
            Event::End(TagEnd::List(_)) => {
                depth = depth.saturating_sub(1);
                j += 1;
            }
            Event::Start(Tag::Item) if depth == 1 => {
                let item = parse_list_item(events, &mut j, notes);
                items.push(item);
            }
            _ => j += 1,
        }
    }
    *index = j;
    items
}
/// Count Markdown table cells in a raw row with the `csv` crate after stripping the optional
/// outer pipe delimiters. Backslash-escaped pipes stay inside one cell.
fn table_cell_count(raw: &str) -> usize {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if line.is_empty() {
        return 0;
    }
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b'|')
        .has_headers(false)
        .flexible(true)
        .quoting(false)
        .escape(Some(b'\\'))
        .from_reader(line.as_bytes());
    let Some(Ok(record)) = reader.records().next() else {
        return 0;
    };
    let mut fields: Vec<&str> = record.iter().collect();
    if line.starts_with('|') && !fields.is_empty() {
        fields.remove(0);
    }
    if line.ends_with('|') && fields.last().is_some_and(|field| field.is_empty()) {
        fields.pop();
    }
    fields.len()
}

fn parse_table(
    events: &[(Event<'_>, Range<usize>)],
    index: &mut usize,
    source: &str,
    notes: &mut Vec<String>,
    slide_index: usize,
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let mut headers: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row_cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell = String::new();
    let mut row_source_count: Option<usize> = None;
    let mut j = *index + 1;
    let mut depth = 1usize;
    while j < events.len() && depth > 0 {
        match &events[j].0 {
            Event::Start(Tag::Table(_)) => {
                depth += 1;
                j += 1;
            }
            Event::End(TagEnd::Table) => {
                depth = depth.saturating_sub(1);
                j += 1;
            }
            Event::Start(Tag::TableHead) => {
                row_cells.clear();
                j += 1;
            }
            Event::End(TagEnd::TableHead) => {
                headers = std::mem::take(&mut row_cells);
                j += 1;
            }
            Event::Start(Tag::TableRow) => {
                row_cells.clear();
                row_source_count = Some(table_cell_count(&source[events[j].1.clone()]));
                j += 1;
            }
            Event::End(TagEnd::TableRow) => {
                let count = row_source_count.take().unwrap_or(row_cells.len());
                if count != headers.len() || row_cells.len() != headers.len() {
                    return Err(format!(
                        "slide {slide_index}: a table row has {count} cells for {} headers",
                        headers.len()
                    ));
                }
                rows.push(std::mem::take(&mut row_cells));
                j += 1;
            }
            Event::Start(Tag::TableCell) => {
                in_cell = true;
                cell.clear();
                j += 1;
            }
            Event::End(TagEnd::TableCell) => {
                in_cell = false;
                row_cells.push(cell.trim().to_string());
                j += 1;
            }
            Event::Text(text) if in_cell => {
                cell.push_str(text);
                j += 1;
            }
            Event::Code(code) if in_cell => {
                cell.push_str(code);
                j += 1;
            }
            Event::SoftBreak | Event::HardBreak if in_cell => {
                cell.push(' ');
                j += 1;
            }
            Event::Html(html) | Event::InlineHtml(html) if in_cell => {
                let leftover = take_comments(html, notes);
                cell.push_str(&leftover);
                j += 1;
            }
            _ => j += 1,
        }
    }
    *index = j;
    Ok((headers, rows))
}

fn compile_slide(
    raw: &str,
    index: usize,
    cover: bool,
    meta_kicker: Option<&str>,
    meta_meta: Option<&str>,
    used: &mut std::collections::HashSet<String>,
) -> Result<Value, String> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    let events: Vec<(Event<'_>, Range<usize>)> =
        Parser::new_ext(raw, options).into_offset_iter().collect();
    let mut heading: Option<String> = None;
    let mut paragraph_lines: Vec<String> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < events.len() {
        match &events[i].0 {
            Event::Start(Tag::Heading { .. }) => {
                let mut text = String::new();
                let mut j = i + 1;
                while j < events.len() {
                    match &events[j].0 {
                        Event::Text(part) | Event::Code(part) => text.push_str(part),
                        Event::SoftBreak | Event::HardBreak => text.push(' '),
                        Event::Html(html) | Event::InlineHtml(html) => {
                            let leftover = take_comments(html, &mut notes);
                            text.push_str(&leftover);
                        }
                        Event::End(TagEnd::Heading(_)) => {
                            j += 1;
                            break;
                        }
                        _ => {}
                    }
                    j += 1;
                }
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if heading.is_none() {
                    heading = Some(text);
                } else if !text.is_empty() {
                    paragraph_lines.push(text);
                }
                i = j;
            }
            Event::Start(Tag::Paragraph) => {
                let range = events[i].1.clone();
                let cleaned = take_comments(&raw[range], &mut notes);
                let text = join_text_lines(&cleaned);
                if !text.is_empty() {
                    paragraph_lines.push(text);
                }
                i = skip_block(&events, i);
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let (body, next) = collect_code_block(&events, i);
                i = next;
                blocks.push(code_block(&info, body));
            }
            Event::Start(Tag::Table(_)) => {
                let (headers, rows) = parse_table(&events, &mut i, raw, &mut notes, index)?;
                blocks.push(Block::Table { headers, rows });
            }
            Event::Start(Tag::List(_)) => {
                let items = parse_list(&events, &mut i, &mut notes);
                blocks.push(Block::Bullets(items));
            }
            Event::Start(Tag::BlockQuote(_)) => {
                let range = events[i].1.clone();
                let cleaned = take_comments(&raw[range], &mut notes);
                let lines: Vec<String> = cleaned
                    .lines()
                    .map(|line| {
                        let trimmed = line.trim();
                        if trimmed.starts_with('>') {
                            trimmed.trim_start_matches('>').trim().to_string()
                        } else {
                            trimmed.to_string()
                        }
                    })
                    .filter(|line| !line.is_empty())
                    .collect();
                blocks.push(Block::Quote(lines));
                i = skip_block(&events, i);
            }
            Event::Start(Tag::HtmlBlock) => {
                let mut html = String::new();
                let mut j = i + 1;
                while j < events.len() {
                    match &events[j].0 {
                        Event::Html(chunk) | Event::InlineHtml(chunk) => html.push_str(chunk),
                        Event::End(TagEnd::HtmlBlock) => {
                            j += 1;
                            break;
                        }
                        _ => {}
                    }
                    j += 1;
                }
                let leftover = take_comments(&html, &mut notes);
                let text = join_text_lines(&leftover);
                if !text.is_empty() {
                    paragraph_lines.push(text);
                }
                i = j;
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                let leftover = take_comments(html, &mut notes);
                let text = join_text_lines(&leftover);
                if !text.is_empty() {
                    paragraph_lines.push(text);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    let notes = if notes.is_empty() {
        None
    } else {
        Some(notes.join("\n"))
    };
    if blocks.is_empty() && paragraph_lines.is_empty() && heading.is_none() {
        return Err(format!("slide {index}: empty slide"));
    }
    // Cover: first slide with a heading and at least one paragraph and no body block.
    if cover && blocks.is_empty() && heading.is_some() && !paragraph_lines.is_empty() {
        let heading_text = heading.clone().unwrap_or_default();
        let title_lines =
            wrap_words(&heading_text, 16, 3).map_err(|e| format!("slide {index}: {e}"))?;
        let lead = paragraph_lines[0].clone();
        let kicker = meta_kicker
            .map(str::to_string)
            .unwrap_or_else(|| "DECK".to_string());
        let meta = meta_meta
            .map(str::to_string)
            .unwrap_or_else(|| "Markdown import  /  deck.json".to_string());
        let id = assign_id(used, "cover");
        let mut slide = json!({
            "id": id,
            "type": "cover",
            "kicker": kicker,
            "title": title_lines,
            "lead": lead,
            "meta": meta,
        });
        if let Some(n) = notes {
            slide["notes"] = json!(n);
        }
        return Ok(slide);
    }
    let title = heading.clone().unwrap_or_else(|| format!("Slide {index}"));
    let kicker = meta_kicker
        .map(str::to_string)
        .unwrap_or_else(|| uppercase_first(&title));
    let note_text = paragraph_lines.join(" ");
    if blocks.len() > 1 {
        return Err(format!(
            "slide {index}: use one body block (code, table, list, quote, mermaid or math) per slide"
        ));
    }
    let base_id = slug(&title, &format!("slide-{index}"));
    let id = assign_id(used, &base_id);
    let mut slide = match blocks.into_iter().next() {
        Some(Block::Mermaid(source)) => json!({
            "id": id,
            "type": "mermaid",
            "kicker": kicker,
            "title": title,
            "source": source,
            "note": note_text,
        }),
        Some(Block::Math(tex)) => json!({
            "id": id,
            "type": "math",
            "kicker": kicker,
            "title": title,
            "tex": tex.trim(),
            "note": note_text,
        }),
        Some(Block::Code {
            lang,
            filename,
            lines,
        }) => {
            let mut slide = json!({
                "id": id,
                "type": "code",
                "kicker": kicker,
                "title": title,
                "lang": lang_name(&lang),
                "label": lang,
                "code": lines,
                "note": note_text,
            });
            if !filename.is_empty() {
                slide["filename"] = json!(filename);
            }
            slide
        }
        Some(Block::Table { headers, rows }) => {
            if let Some(row) = rows.iter().find(|row| row.len() != headers.len()) {
                return Err(format!(
                    "slide {index}: a table row has {} cells for {} headers",
                    row.len(),
                    headers.len()
                ));
            }
            json!({
                "id": id,
                "type": "table",
                "kicker": kicker,
                "title": title,
                "headers": headers,
                "rows": rows,
                "note": note_text,
            })
        }
        Some(Block::Bullets(items)) => {
            let items: Vec<Value> = items
                .iter()
                .map(|item| {
                    if let Some((term, desc)) = item.split_once(": ") {
                        if term.chars().count() <= 40 {
                            return json!({"term": term.trim(), "desc": desc.trim()});
                        }
                    }
                    json!({"term": item.trim(), "desc": ""})
                })
                .collect();
            json!({
                "id": id,
                "type": "bullets",
                "kicker": kicker,
                "title": title,
                "items": items,
            })
        }
        Some(Block::Quote(quote_lines)) => {
            let mut lines = quote_lines;
            let mut author = String::new();
            let mut role = String::new();
            if let Some(last) = lines.last() {
                if let Some(rest) = last
                    .strip_prefix("— ")
                    .or_else(|| last.strip_prefix("-- "))
                    .or_else(|| last.strip_prefix("– "))
                {
                    author = rest.trim().to_string();
                    lines.pop();
                }
            }
            if author.is_empty() {
                author = "Unknown".into();
            }
            let split = author
                .split_once(", ")
                .map(|(name, r)| (name.trim().to_string(), r.trim().to_string()));
            if let Some((name, r)) = split {
                author = name;
                role = r;
            }
            let joined = lines.join(" ");
            let lines = wrap_words(&joined, 34, 4).map_err(|e| format!("slide {index}: {e}"))?;
            let mut slide = json!({
                "id": id,
                "type": "quote",
                "kicker": kicker,
                "quote": lines,
                "author": author,
                "note": note_text,
            });
            if !role.is_empty() {
                slide["role"] = json!(role);
            }
            slide
        }
        None => {
            // Paragraph-only slide: statement with wrapped lines.
            if paragraph_lines.is_empty() {
                return Err(format!("slide {index}: has a heading but no body content"));
            }
            let lines = wrap_words(&paragraph_lines[0], 30, 3)
                .map_err(|e| format!("slide {index}: {e}"))?;
            let note = paragraph_lines[1..].join(" ");
            json!({
                "id": id,
                "type": "statement",
                "lines": lines,
                "note": note,
            })
        }
    };
    if let Some(n) = notes {
        slide["notes"] = json!(n);
    }
    Ok(slide)
}

enum Block {
    Code {
        lang: String,
        filename: String,
        lines: Vec<String>,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Bullets(Vec<String>),
    Quote(Vec<String>),
    Mermaid(String),
    Math(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"---
title: RFC-042
theme: paper
---

# Zero-Copy IPC

Shared ring buffers for sub-millisecond dispatch.

---

## Throughput by quant

| Quant | VRAM | Speed |
| :--- | ---: | ---: |
| Q4_K_M | 4.1 GB | 84 tok/s |
| Q8_0 | 6.2 GB | 61 tok/s |

<!-- notes: Emphasize the VRAM ceiling. -->

---

## What changes

- **Batching**: one syscall per frame
- **Ownership**: no copies across the boundary

---

## Flow

```mermaid
flowchart LR
  A[Client] --> B(Router)
  B -->|batch| C[(KV cache)]
```
"#;

    #[test]
    fn compiles_markdown_into_typed_slides() {
        let text = compile_markdown(SAMPLE, None, None).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["title"], "RFC-042");
        assert_eq!(value["theme"], "paper");
        let slides = value["slides"].as_array().unwrap();
        assert_eq!(slides.len(), 4);
        assert_eq!(slides[0]["type"], "cover");
        assert_eq!(slides[0]["title"], json!(["Zero-Copy IPC"]));
        assert_eq!(slides[1]["type"], "table");
        assert_eq!(slides[1]["headers"], json!(["Quant", "VRAM", "Speed"]));
        assert_eq!(slides[1]["notes"], "Emphasize the VRAM ceiling.");
        assert_eq!(slides[2]["type"], "bullets");
        assert_eq!(slides[2]["items"][0]["term"], "**Batching**");
        assert_eq!(slides[3]["type"], "mermaid");
        assert_eq!(slides[3]["title"], "Flow");
        assert_eq!(
            slides[3]["source"],
            "flowchart LR\n  A[Client] --> B(Router)\n  B -->|batch| C[(KV cache)]"
        );
    }

    #[test]
    fn compiling_twice_is_byte_identical() {
        let a = compile_markdown(SAMPLE, None, None).unwrap();
        let b = compile_markdown(SAMPLE, None, None).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn math_fences_become_math_slides() {
        let source = "## Attention\n\n```math\n\\frac{QK^T}{\\sqrt{d_k}}\n```\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        assert_eq!(value["slides"][0]["type"], "math");
        assert!(
            value["slides"][0]["tex"]
                .as_str()
                .unwrap()
                .contains("\\frac")
        );
    }

    #[test]
    fn mermaid_fences_keep_their_raw_source() {
        let source =
            "## Schedule\n\n```mermaid\ngantt\n  title Plan\n  Task :2024-01-01, 2d\n```\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["type"], "mermaid");
        assert_eq!(slide["id"], "schedule");
        assert_eq!(slide["kicker"], "SCHEDULE");
        assert_eq!(slide["title"], "Schedule");
        assert_eq!(
            slide["source"],
            "gantt\n  title Plan\n  Task :2024-01-01, 2d"
        );
        assert_eq!(slide["note"], "");
    }

    #[test]
    fn four_backtick_fences_keep_inner_fences() {
        let source = "## Nested\n\n````markdown\n# Title\n```rust\nfn main() {}\n```\n````\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["type"], "code");
        assert_eq!(slide["lang"], "markdown");
        let code = slide["code"].as_array().unwrap();
        assert!(code.iter().any(|l| l == "```rust"), "{code:?}");
        assert_eq!(code.len(), 4);
        assert_eq!(code[2], "fn main() {}");
        let commented = "## Notes\n\n````md\n<!-- notes: hidden -->\n```\ninner\n```\n````\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(commented, None, None).unwrap()).unwrap();
        assert!(value["slides"][0].get("notes").is_none());
    }

    #[test]
    fn a_second_third_level_heading_becomes_body_text() {
        let source = "## Title\n\n### Context\n\n```json\n{}\n```\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["title"], "Title");
        assert_eq!(slide["note"], "Context");
    }

    #[test]
    fn new_languages_survive_import() {
        for (info, want) in [
            ("go", "go"),
            ("cpp", "cpp"),
            ("yaml", "yaml"),
            ("html", "html"),
            ("css", "css"),
            ("c", "c"),
            ("ruby", "ruby"),
            ("java", "java"),
            ("markdown", "markdown"),
        ] {
            let source = format!("## Code\n\n```{info}\nvalue\n```\n");
            let value: Value =
                serde_json::from_str(&compile_markdown(&source, None, None).unwrap()).unwrap();
            assert_eq!(value["slides"][0]["lang"], want, "{info}");
        }
    }

    #[test]
    fn identifiers_and_file_names_survive_code_fences() {
        let source = "## Code\n\n```rs filename=\"src/main.rs\"\nfn main() {}\n```\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["lang"], "rust");
        assert_eq!(slide["label"], "rs");
        assert_eq!(slide["filename"], "src/main.rs");
    }

    #[test]
    fn ids_are_slugged_and_deduplicated() {
        let source = "## Same Title\n\n- one: two\n\n---\n\n## Same Title\n\n- three: four\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        assert_eq!(value["slides"][0]["id"], "same-title");
        assert_eq!(value["slides"][1]["id"], "same-title-2");
    }

    #[test]
    fn tables_strip_inline_markup_and_reject_wrong_cell_counts() {
        let source = "## Table\n\n| Name | Value |\n| --- | --- |\n| **alpha** | `1` |\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["type"], "table");
        assert_eq!(slide["rows"], json!([["alpha", "1"]]));

        let bad = "## Table\n\n| A | B |\n| --- | --- |\n| onlyone |\n";
        let err = compile_markdown(bad, None, None).unwrap_err();
        assert!(
            err.contains("slide 1: a table row has 1 cells for 2 headers"),
            "{err}"
        );
    }

    #[test]
    fn quotes_take_author_and_role_from_the_last_line() {
        let source = "## Quote\n\n> Simple things should be simple.\n> — Alan Kay, Researcher\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["type"], "quote");
        assert_eq!(slide["quote"], json!(["Simple things should be simple."]));
        assert_eq!(slide["author"], "Alan Kay");
        assert_eq!(slide["role"], "Researcher");
    }

    #[test]
    fn only_note_comments_are_extracted_and_joined() {
        let source = "## Notes\n\n<!-- ignore me -->\nA point.\n\n<!-- notes: first -->\nBody <!-- notes: second --> end.\n";
        let value: Value =
            serde_json::from_str(&compile_markdown(source, None, None).unwrap()).unwrap();
        let slide = &value["slides"][0];
        assert_eq!(slide["notes"], "first\nsecond");
        assert_eq!(slide["note"], "Body  end.");
        assert_eq!(slide["lines"], json!(["A point."]));
    }
}
