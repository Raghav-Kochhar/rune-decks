//! Unified diff parsing for code slides, backed by the `unidiff` crate.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiffKind {
    Context,
    Add,
    Remove,
    Hunk,
    Header,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
}

/// Parses a unified diff with the `unidiff` crate. Returns `None` when the source has no
/// `--- `, `+++ ` or `@@ ` line. Header and hunk lines carry their text and no line numbers;
/// content lines carry the text with the marker stripped and the signed line numbers.
pub fn parse_unified(source: &str) -> Option<Vec<DiffLine>> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let looks_unified = normalized.lines().any(|line| {
        line.starts_with("--- ") || line.starts_with("+++ ") || line.starts_with("@@ ")
    });
    if !looks_unified {
        return None;
    }
    let has_file_headers = normalized
        .lines()
        .any(|line| line.starts_with("--- ") || line.starts_with("+++ "));
    let parse_text = if has_file_headers {
        normalized
    } else {
        format!("--- a\n+++ b\n{normalized}")
    };
    let patch: unidiff::PatchSet = parse_text.parse().ok()?;
    let mut out = Vec::new();
    for file in patch.files() {
        if has_file_headers {
            out.push(DiffLine {
                kind: DiffKind::Header,
                text: format!("--- {}", file.source_file),
                old_no: None,
                new_no: None,
            });
            out.push(DiffLine {
                kind: DiffKind::Header,
                text: format!("+++ {}", file.target_file),
                old_no: None,
                new_no: None,
            });
        }
        for hunk in file.hunks() {
            out.push(DiffLine {
                kind: DiffKind::Hunk,
                text: format_hunk(hunk),
                old_no: None,
                new_no: None,
            });
            for line in hunk.lines() {
                let kind = match line.line_type.as_str() {
                    "+" => DiffKind::Add,
                    "-" => DiffKind::Remove,
                    _ => DiffKind::Context,
                };
                let mut text = line.value.clone();
                if line.line_type == "\\" {
                    // `\ No newline at end of file` is a context marker, not stripped copy.
                    text.insert(0, '\\');
                }
                out.push(DiffLine {
                    kind,
                    text,
                    old_no: line.source_line_no.map(|n| n as u32),
                    new_no: line.target_line_no.map(|n| n as u32),
                });
            }
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn format_hunk(hunk: &unidiff::Hunk) -> String {
    let count = |n: usize| {
        if n == 1 {
            String::new()
        } else {
            format!(",{n}")
        }
    };
    let section = if hunk.section_header.is_empty() {
        String::new()
    } else {
        format!(" {}", hunk.section_header)
    };
    format!(
        "@@ -{}{} +{}{} @@{}",
        hunk.source_start,
        count(hunk.source_length),
        hunk.target_start,
        count(hunk.target_length),
        section
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_hunk_numbering_headers_and_counts() {
        let source = "\
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -10,3 +20,4 @@ fn main() {
 let x = 1;
-let y = 2;
+let y = 3;
+let z = 4;
 }";
        let lines = parse_unified(source).expect("unified diff");
        let kinds: Vec<DiffKind> = lines.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                DiffKind::Header,
                DiffKind::Header,
                DiffKind::Hunk,
                DiffKind::Context,
                DiffKind::Remove,
                DiffKind::Add,
                DiffKind::Add,
                DiffKind::Context,
            ]
        );

        assert_eq!(lines[0].text, "--- a/src/lib.rs");
        assert_eq!(lines[0].old_no, None);
        assert_eq!(lines[0].new_no, None);
        assert_eq!(lines[1].text, "+++ b/src/lib.rs");
        assert_eq!(lines[1].old_no, None);

        assert_eq!(lines[2].text, "@@ -10,3 +20,4 @@ fn main() {");
        assert_eq!(lines[2].old_no, None);
        assert_eq!(lines[2].new_no, None);

        assert_eq!(lines[3].text, "let x = 1;");
        assert_eq!((lines[3].old_no, lines[3].new_no), (Some(10), Some(20)));

        assert_eq!(lines[4].text, "let y = 2;");
        assert_eq!((lines[4].old_no, lines[4].new_no), (Some(11), None));

        assert_eq!(lines[5].text, "let y = 3;");
        assert_eq!((lines[5].old_no, lines[5].new_no), (None, Some(21)));

        assert_eq!(lines[6].text, "let z = 4;");
        assert_eq!((lines[6].old_no, lines[6].new_no), (None, Some(22)));

        assert_eq!(lines[7].text, "}");
        assert_eq!((lines[7].old_no, lines[7].new_no), (Some(12), Some(23)));

        let count = |kind: DiffKind| lines.iter().filter(|l| l.kind == kind).count();
        assert_eq!(count(DiffKind::Add), 2);
        assert_eq!(count(DiffKind::Remove), 1);
        assert_eq!(count(DiffKind::Context), 2);
        assert_eq!(count(DiffKind::Header), 2);
        assert_eq!(count(DiffKind::Hunk), 1);
    }

    #[test]
    fn multiple_hunks_reset_counters_and_short_headers_work() {
        let source = "\
--- old.txt
+++ new.txt
@@ -1,2 +1,2 @@
 keep
-old
+new
@@ -7 +9 @@
-last
+last changed
";
        let lines = parse_unified(source).unwrap();
        let hunk: Vec<&DiffLine> = lines.iter().filter(|l| l.kind == DiffKind::Hunk).collect();
        assert_eq!(hunk.len(), 2);
        assert_eq!(hunk[1].text, "@@ -7 +9 @@");

        let last_remove = lines
            .iter()
            .find(|l| l.kind == DiffKind::Remove && l.text == "last")
            .unwrap();
        assert_eq!(last_remove.old_no, Some(7));
        assert_eq!(last_remove.new_no, None);

        let last_add = lines
            .iter()
            .find(|l| l.kind == DiffKind::Add && l.text == "last changed")
            .unwrap();
        assert_eq!(last_add.old_no, None);
        assert_eq!(last_add.new_no, Some(9));

        let first_context = lines
            .iter()
            .find(|l| l.kind == DiffKind::Context && l.text == "keep")
            .unwrap();
        assert_eq!(
            (first_context.old_no, first_context.new_no),
            (Some(1), Some(1))
        );
    }

    #[test]
    fn parse_unified_returns_none_on_normal_code() {
        assert!(parse_unified("").is_none());
        assert!(parse_unified("fn main() {\n    println!(\"hi\");\n}\n").is_none());
        assert!(parse_unified("+added only\n-removed only\n").is_none());
        assert!(parse_unified("SELECT * FROM t\n-- a comment\n").is_none());
    }

    #[test]
    fn hunk_only_and_trailing_context_lines_are_supported() {
        let lines = parse_unified("@@ -3 +5 @@\n-a\n+b").unwrap();
        assert_eq!(lines[0].kind, DiffKind::Hunk);
        assert_eq!(
            (lines[1].kind, lines[1].old_no),
            (DiffKind::Remove, Some(3))
        );
        assert_eq!((lines[2].kind, lines[2].new_no), (DiffKind::Add, Some(5)));
        assert_eq!(lines[1].text, "a");
        assert_eq!(lines[2].text, "b");

        let lines =
            parse_unified("--- a\n+++ b\n@@ -1,2 +1,2 @@\n\n\\ No newline at end of file\n")
                .unwrap();
        assert_eq!(lines[3].kind, DiffKind::Context);
        assert_eq!(lines[3].text, "");
        assert_eq!((lines[3].old_no, lines[3].new_no), (Some(1), Some(1)));
        assert_eq!(lines[4].kind, DiffKind::Context);
        assert_eq!(lines[4].text, "\\ No newline at end of file");
    }

    #[test]
    fn crlf_tolerance() {
        let unified = "--- a/x.rs\r\n+++ b/x.rs\r\n@@ -1,2 +1,2 @@\r\n ctx\r\n-old\r\n+new\r\n";
        let lines = parse_unified(unified).unwrap();
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0].text, "--- a/x.rs");
        assert_eq!(lines[2].text, "@@ -1,2 +1,2 @@");
        assert_eq!(lines[3].text, "ctx");
        assert_eq!((lines[3].old_no, lines[3].new_no), (Some(1), Some(1)));
        assert_eq!(lines[4].text, "old");
        assert_eq!(lines[5].text, "new");
        assert!(lines.iter().all(|l| !l.text.ends_with('\r')));
    }
}
