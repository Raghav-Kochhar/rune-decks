//! Syntax highlighting for code slides, backed by the pinned Rune Highlights lexers.

use std::cell::RefCell;

use rune_highlights::{Highlighter, Lang as RuneLang, Token as RuneToken};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain,
    Kw,
    Str,
    Num,
    Com,
    Func,
    Ty,
    Punct,
    Mac,
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
}

/// A language understood by Rune Highlights, resolved to its canonical name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lang {
    tag: &'static str,
}

impl Lang {
    /// Accepts any Rune Highlights language name or alias (80 lexers), plain tags, or unknown tags (AUTO fallback).
    pub fn new(name: &'static str) -> Self {
        let trimmed = name.trim_ascii();
        let rune = RuneLang::from_name_or_auto(trimmed);
        let tag = if rune == RuneLang::PLAIN {
            "text"
        } else if rune != RuneLang::AUTO {
            rune.name()
        } else if trimmed.chars().any(char::is_uppercase) {
            Box::leak(trimmed.to_lowercase().into_boxed_str())
        } else {
            trimmed
        };
        Self { tag }
    }

    /// Canonical display name, e.g. "rust", "python", "go", "yaml". For plain/empty tags
    /// returns "text"; for unknown tags returns the lowercase input (or "auto").
    pub fn name(self) -> &'static str {
        self.tag
    }

    // Compatibility aliases for the built-in deck until it switches to `Lang::new`.
    #[allow(non_upper_case_globals)]
    pub const Rust: Lang = Lang { tag: "rust" };
    #[allow(non_upper_case_globals)]
    pub const Shell: Lang = Lang { tag: "bash" };
}

impl<'de> serde::Deserialize<'de> for Lang {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let name = <String as serde::Deserialize>::deserialize(deserializer)?;
        let leaked: &'static str = Box::leak(name.to_lowercase().into_boxed_str());
        Ok(Lang::new(leaked))
    }
}

impl serde::Serialize for Lang {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.name())
    }
}

std::thread_local! {
    static HIGHLIGHTER: RefCell<Highlighter> = RefCell::new(Highlighter::new());
}

/// Tokenizes one line into contiguous tokens whose concatenated `text` equals `line` byte-for-byte.
pub fn tokenize<'a>(line: &'a str, lang: Lang) -> Vec<Token<'a>> {
    if line.is_empty() {
        return Vec::new();
    }
    let rune = RuneLang::from_name_or_auto(lang.tag);
    if rune == RuneLang::PLAIN {
        return vec![Token {
            kind: Kind::Plain,
            text: line,
        }];
    }
    let runs = HIGHLIGHTER.with(|slot| slot.borrow_mut().highlight(rune, line));
    let mut tokens = Vec::with_capacity(runs.len() + 4);
    let mut pos = 0usize;
    for (range, rune_token) in runs {
        let start = range.start.min(line.len());
        let end = range.end.min(line.len());
        if start < pos
            || start >= end
            || !line.is_char_boundary(start)
            || !line.is_char_boundary(end)
        {
            continue;
        }
        if start > pos {
            push_token(&mut tokens, Kind::Plain, &line[pos..start]);
        }
        emit_run(&mut tokens, line, start, end, rune_token);
        pos = end;
    }
    if pos < line.len() {
        push_token(&mut tokens, Kind::Plain, &line[pos..]);
    }
    tokens
}

fn emit_run<'a>(
    tokens: &mut Vec<Token<'a>>,
    line: &'a str,
    start: usize,
    end: usize,
    rune_token: RuneToken,
) {
    let text = &line[start..end];
    let kind = kind_for(rune_token.name());
    if kind == Kind::Plain {
        push_token(tokens, Kind::Plain, text);
        return;
    }
    let trimmed_start = text.trim_start();
    let lead = text.len() - trimmed_start.len();
    let body_len = trimmed_start.trim_end().len();
    if body_len == 0 {
        push_token(tokens, Kind::Plain, text);
        return;
    }
    let body_start = start + lead;
    let body_end = body_start + body_len;
    let mut kind = kind;
    if kind == Kind::Func
        && rune_token.name() == "function"
        && line[body_end..].trim_start().starts_with('!')
    {
        kind = Kind::Mac;
    }
    if body_start > start {
        push_token(tokens, Kind::Plain, &line[start..body_start]);
    }
    push_token(tokens, kind, &line[body_start..body_end]);
    if body_end < end {
        push_token(tokens, Kind::Plain, &line[body_end..end]);
    }
}

fn push_token<'a>(tokens: &mut Vec<Token<'a>>, kind: Kind, text: &'a str) {
    if !text.is_empty() {
        tokens.push(Token { kind, text });
    }
}

fn kind_for(capture: &str) -> Kind {
    match capture {
        "comment" | "comment.doc" => Kind::Com,
        "string"
        | "string.escape"
        | "string.regex"
        | "string.special"
        | "string.special.symbol"
        | "text.literal"
        | "link_uri" => Kind::Str,
        "number" | "constant" => Kind::Num,
        "boolean" | "constant.builtin" => Kind::Kw,
        "keyword"
        | "keyword.control"
        | "keyword.declaration"
        | "keyword.import"
        | "keyword.operator"
        | "keyword.jsdoc" => Kind::Kw,
        "title" | "tag" | "tag.doctype" | "tag.jsx" | "tag.component.jsx" => Kind::Kw,
        "preproc" | "attribute" | "attribute.jsx" => Kind::Mac,
        "function" | "function.definition" | "function.method" => Kind::Func,
        "type" | "type.builtin" | "type.class" | "type.jsdoc" | "namespace" | "enum"
        | "variant" | "constructor" | "property" | "property.json_key" => Kind::Ty,
        "selector" | "selector.class" | "selector.id" | "selector.pseudo" => Kind::Func,
        "operator"
        | "punctuation"
        | "punctuation.bracket"
        | "punctuation.bracket.html"
        | "punctuation.bracket.jsx"
        | "punctuation.delimiter"
        | "punctuation.delimiter.html"
        | "punctuation.delimiter.jsx"
        | "punctuation.list_marker"
        | "punctuation.markup"
        | "punctuation.special" => Kind::Punct,
        _ => Kind::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked<'a>(line: &'a str, lang: Lang) -> Vec<Token<'a>> {
        let tokens = tokenize(line, lang);
        let joined: String = tokens.iter().map(|t| t.text).collect();
        assert_eq!(joined, line, "coverage for `{line}` in {}", lang.name());
        let mut offset = 0;
        for token in &tokens {
            assert!(!token.text.is_empty(), "empty token in `{line}`");
            assert!(
                line[offset..].starts_with(token.text),
                "non-contiguous token `{}` in `{line}`",
                token.text
            );
            offset += token.text.len();
        }
        assert_eq!(offset, line.len());
        tokens
    }

    fn kinds(tokens: &[Token]) -> Vec<Kind> {
        tokens.iter().map(|t| t.kind).collect()
    }

    fn has(tokens: &[Token], kind: Kind, text: &str) -> bool {
        tokens
            .iter()
            .any(|token| token.kind == kind && token.text == text)
    }

    #[test]
    fn plain_text_is_one_plain_run() {
        for lang in ["text", "plain", "txt", "plaintext", ""] {
            let lang = Lang::new(lang);
            assert_eq!(lang.name(), "text");
            let tokens = checked("no colour here", lang);
            assert_eq!(tokens.len(), 1);
            assert_eq!(tokens[0].kind, Kind::Plain);
            assert_eq!(tokens[0].text, "no colour here");
        }
    }

    #[test]
    fn rust_keywords_strings_comments_macros_and_types() {
        let line = r#"let x = text("hi"); println!("{x}");"#;
        let tokens = checked(line, Lang::new("rust"));
        assert!(has(&tokens, Kind::Kw, "let"));
        assert!(has(&tokens, Kind::Func, "text"));
        assert!(has(&tokens, Kind::Str, "\"hi\""));
        assert!(has(&tokens, Kind::Mac, "println"));
        assert!(has(&tokens, Kind::Str, "\"{x}\""));

        let tokens = checked("const MAX: usize = 0xFF; // cap", Lang::new("rust"));
        assert!(has(&tokens, Kind::Kw, "const"));
        assert!(has(&tokens, Kind::Num, "MAX"));
        assert!(has(&tokens, Kind::Ty, "usize"));
        assert!(has(&tokens, Kind::Num, "0xFF"));
        assert!(has(&tokens, Kind::Com, "// cap"));

        let tokens = checked("#[derive(Debug)]", Lang::new("rust"));
        assert!(has(&tokens, Kind::Mac, "#"));
        assert!(has(&tokens, Kind::Mac, "derive"));
        assert!(has(&tokens, Kind::Ty, "Debug"));
    }

    #[test]
    fn python_keywords_strings_comments_and_decorators() {
        let tokens = checked(
            "def greet(name: str) -> None:  # say hi",
            Lang::new("python"),
        );
        assert!(has(&tokens, Kind::Kw, "def"));
        assert!(has(&tokens, Kind::Func, "greet"));
        assert!(has(&tokens, Kind::Ty, "str"));
        assert!(has(&tokens, Kind::Kw, "None"));
        assert!(has(&tokens, Kind::Com, "# say hi"));

        let tokens = checked("@decorator\nx = \"hi\"", Lang::new("py"));
        assert!(has(&tokens, Kind::Mac, "@decorator"));
        assert!(has(&tokens, Kind::Str, "\"hi\""));
    }

    #[test]
    fn typescript_keywords_types_strings_and_comments() {
        let tokens = checked("const x: number = 1; // note", Lang::new("typescript"));
        assert!(has(&tokens, Kind::Kw, "const"));
        assert!(has(&tokens, Kind::Ty, "number"));
        assert!(has(&tokens, Kind::Num, "1"));
        assert!(has(&tokens, Kind::Com, "// note"));

        let tokens = checked("export interface Foo { name: string }", Lang::new("ts"));
        assert!(has(&tokens, Kind::Kw, "export"));
        assert!(has(&tokens, Kind::Kw, "interface"));
        assert!(has(&tokens, Kind::Ty, "Foo"));
        assert!(has(&tokens, Kind::Ty, "string"));
    }

    #[test]
    fn json_keys_strings_numbers_booleans() {
        let tokens = checked(
            r#"{"key": "value", "n": 42, "ok": true}"#,
            Lang::new("json"),
        );
        assert!(has(&tokens, Kind::Ty, "\"key\""));
        assert!(has(&tokens, Kind::Str, "\"value\""));
        assert!(has(&tokens, Kind::Num, "42"));
        assert!(has(&tokens, Kind::Kw, "true"));
        assert!(has(&tokens, Kind::Punct, "{"));
    }

    #[test]
    fn sql_keywords_numbers_and_comments() {
        let tokens = checked(
            "SELECT id FROM users WHERE id = 1; -- note",
            Lang::new("sql"),
        );
        assert!(has(&tokens, Kind::Kw, "SELECT"));
        assert!(has(&tokens, Kind::Kw, "FROM"));
        assert!(has(&tokens, Kind::Kw, "WHERE"));
        assert!(has(&tokens, Kind::Num, "1"));
        assert!(has(&tokens, Kind::Com, "-- note"));
        assert!(has(&tokens, Kind::Punct, "="));
    }

    #[test]
    fn go_keywords_functions_strings_and_comments() {
        let tokens = checked(r#"func main() { fmt.Println("hi") } // c"#, Lang::new("go"));
        assert!(has(&tokens, Kind::Kw, "func"));
        assert!(has(&tokens, Kind::Func, "main"));
        assert!(has(&tokens, Kind::Func, "Println"));
        assert!(has(&tokens, Kind::Str, "\"hi\""));
        assert!(has(&tokens, Kind::Com, "// c"));
    }

    #[test]
    fn cpp_preprocessor_types_and_comments() {
        let tokens = checked("#include <vector>", Lang::new("cpp"));
        assert!(has(&tokens, Kind::Mac, "#include"));
        assert!(has(&tokens, Kind::Str, "<vector>"));

        let tokens = checked("std::vector<int> v = 1; // c", Lang::new("c++"));
        assert!(has(&tokens, Kind::Ty, "std"));
        assert!(has(&tokens, Kind::Ty, "vector"));
        assert!(has(&tokens, Kind::Ty, "int"));
        assert!(has(&tokens, Kind::Num, "1"));
        assert!(has(&tokens, Kind::Com, "// c"));

        let tokens = checked("int main() { return 0; }", Lang::new("cpp"));
        assert!(has(&tokens, Kind::Ty, "int"));
        assert!(has(&tokens, Kind::Func, "main"));
        assert!(has(&tokens, Kind::Kw, "return"));
        assert!(has(&tokens, Kind::Num, "0"));
    }

    #[test]
    fn yaml_keys_strings_numbers_and_booleans() {
        let tokens = checked("name: \"deck\" # title", Lang::new("yaml"));
        assert!(has(&tokens, Kind::Ty, "name"));
        assert!(has(&tokens, Kind::Str, "\"deck\""));
        assert!(has(&tokens, Kind::Com, "# title"));

        let tokens = checked("count: 42", Lang::new("yml"));
        assert!(has(&tokens, Kind::Ty, "count"));
        assert!(has(&tokens, Kind::Num, "42"));

        let tokens = checked("enabled: true", Lang::new("yaml"));
        assert!(has(&tokens, Kind::Kw, "true"));
    }

    #[test]
    fn html_tags_attributes_strings_and_comments() {
        let tokens = checked(r#"<div class="card" id=main>"#, Lang::new("html"));
        assert!(has(&tokens, Kind::Kw, "div"));
        assert!(has(&tokens, Kind::Mac, "class"));
        assert!(has(&tokens, Kind::Mac, "id"));
        assert!(has(&tokens, Kind::Str, "\"card\""));
        assert!(has(&tokens, Kind::Str, "main"));
        assert!(has(&tokens, Kind::Punct, "<"));
        assert!(has(&tokens, Kind::Punct, ">"));

        let tokens = checked("<!-- note -->", Lang::new("htm"));
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].kind, Kind::Com);
        assert_eq!(tokens[0].text, "<!-- note -->");
    }

    #[test]
    fn css_selectors_properties_colors_and_comments() {
        let tokens = checked("/* layout */ .card { color: #ff00aa; }", Lang::new("css"));
        assert!(has(&tokens, Kind::Com, "/* layout */"));
        assert!(has(&tokens, Kind::Func, ".card"));
        assert!(has(&tokens, Kind::Ty, "color"));
        assert!(has(&tokens, Kind::Str, "#ff00aa"));
        assert!(has(&tokens, Kind::Punct, "{"));

        let tokens = checked("margin: 12px 1.5rem auto;", Lang::new("css"));
        assert!(has(&tokens, Kind::Ty, "margin"));
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == Kind::Num && t.text.contains("12px"))
        );
        assert!(has(&tokens, Kind::Kw, "auto"));
    }

    #[test]
    fn markdown_headings_code_spans_and_links() {
        let tokens = checked("## Release notes", Lang::new("markdown"));
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].kind, Kind::Kw);

        let tokens = checked(
            "Run `cargo test` with **bold** and [docs](https://example.com).",
            Lang::new("md"),
        );
        assert!(has(&tokens, Kind::Str, "`cargo test`"));
        assert!(has(&tokens, Kind::Str, "https://example.com"));
        assert!(has(&tokens, Kind::Punct, "["));
        assert!(has(&tokens, Kind::Punct, "]("));
    }

    #[test]
    fn kotlin_and_ruby_use_dedicated_lexers() {
        let tokens = checked(
            r#"fun main() { val x: Int = 42; println("hi $x") } // c"#,
            Lang::new("kotlin"),
        );
        assert!(has(&tokens, Kind::Kw, "fun"));
        assert!(has(&tokens, Kind::Kw, "val"));
        assert!(has(&tokens, Kind::Func, "main"));
        assert!(has(&tokens, Kind::Func, "println"));
        assert!(has(&tokens, Kind::Ty, "Int"));
        assert!(has(&tokens, Kind::Num, "42"));
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == Kind::Str && t.text.contains("hi"))
        );
        assert!(has(&tokens, Kind::Com, "// c"));

        let tokens = checked(
            r#"def greet(name) puts("hi #{name}") end # greet"#,
            Lang::new("ruby"),
        );
        assert!(has(&tokens, Kind::Kw, "def"));
        assert!(has(&tokens, Kind::Kw, "end"));
        assert!(has(&tokens, Kind::Func, "greet"));
        assert!(has(&tokens, Kind::Func, "puts"));
        assert!(has(&tokens, Kind::Com, "# greet"));
    }

    #[test]
    fn all_lexers_preserve_line_bytes() {
        let line = r#"fn x() { let s = "héllo 🎉"; compute(s, 42); } // c"#;
        for rune in RuneLang::all() {
            let lang = Lang::new(rune.name());
            assert_eq!(lang.name(), rune.name());
            let tokens = checked(line, lang);
            assert!(!tokens.is_empty(), "no tokens for {}", rune.name());
        }
    }

    #[test]
    fn aliases_resolve_to_canonical_names() {
        let cases = [
            ("rust", "rust"),
            ("Rust", "rust"),
            ("rs", "rust"),
            ("ts", "typescript"),
            ("py", "python"),
            ("c++", "cpp"),
            ("cc", "cpp"),
            ("yml", "yaml"),
            ("md", "markdown"),
            ("htm", "html"),
            ("sh", "bash"),
            ("shell", "bash"),
            ("auto", "auto"),
            ("", "text"),
            ("plain", "text"),
            ("cobol", "cobol"),
            ("COBOL", "cobol"),
        ];
        for (input, want) in cases {
            assert_eq!(Lang::new(input).name(), want, "input `{input}`");
        }
        assert_eq!(Lang::new("ts"), Lang::new("TypeScript"));
        assert_eq!(Lang::new("py"), Lang::new("python"));
        assert_eq!(Lang::new("c++"), Lang::new("cpp"));
        assert_eq!(Lang::new("plain"), Lang::new("text"));
        assert_ne!(Lang::new("cobol"), Lang::new("auto"));
    }

    #[test]
    fn serde_round_trip() {
        let names = [
            "rust",
            "python",
            "typescript",
            "json",
            "sql",
            "go",
            "cpp",
            "yaml",
            "markdown",
            "html",
            "css",
            "kotlin",
            "ruby",
            "bash",
            "text",
            "auto",
            "cobol",
        ];
        for name in names {
            let lang = Lang::new(name);
            let json = serde_json::to_string(&lang).unwrap();
            assert_eq!(json, format!("\"{}\"", lang.name()));
            let parsed: Lang = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, lang, "round trip for `{name}`");
            assert_eq!(parsed.name(), lang.name());
        }
        assert_eq!(
            serde_json::from_str::<Lang>("\"ts\"").unwrap().name(),
            "typescript"
        );
        assert_eq!(
            serde_json::from_str::<Lang>("\"py\"").unwrap().name(),
            "python"
        );
        assert_eq!(
            serde_json::from_str::<Lang>("\"plain\"").unwrap().name(),
            "text"
        );
        assert_eq!(serde_json::from_str::<Lang>("\"\"").unwrap().name(), "text");
    }

    #[test]
    fn unknown_and_auto_fall_back_deterministically() {
        let auto = Lang::new("auto");
        let unknown = Lang::new("cobol");
        assert_eq!(auto.name(), "auto");
        assert_eq!(unknown.name(), "cobol");

        let line = r#"DISPLAY "HI". "#;
        let a = checked(line, auto);
        let b = checked(line, unknown);
        assert_eq!(kinds(&a), kinds(&b));
        assert_eq!(
            a.iter().map(|t| t.text).collect::<Vec<_>>(),
            b.iter().map(|t| t.text).collect::<Vec<_>>()
        );
        assert!(has(&b, Kind::Str, "\"HI\""));
    }

    #[test]
    fn unicode_and_empty_lines_stay_intact() {
        assert!(tokenize("", Lang::new("rust")).is_empty());
        assert!(tokenize("", Lang::new("text")).is_empty());

        let line = r#"const msg = "héllo 🎉"; // café"#;
        let tokens = checked(line, Lang::new("typescript"));
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == Kind::Str && t.text.contains("héllo"))
        );
        assert!(has(&tokens, Kind::Com, "// café"));

        let tokens = checked("## Café — notes", Lang::new("markdown"));
        assert!(has(&tokens, Kind::Kw, "## Café — notes"));
    }
}
