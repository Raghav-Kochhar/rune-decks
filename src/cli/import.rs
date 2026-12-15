//! Markdown import and deck initialization.

use std::path::Path;

use crate::cli::{ImportArgs, InitArgs};
use crate::contract;
use crate::deck::Deck;
use serde_json::json;
pub(crate) const TEMPLATE_EXEC: &str = r#"{
  "schema_version": "1.0",
  "title": "Executive brief",
  "slides": [
    {"id": "cover", "type": "cover", "kicker": "EXEC BRIEF", "title": ["One decision,", "one page."],
     "lead": "What we recommend and what it costs.", "meta": "2026"},
    {"id": "thesis", "type": "statement", "lines": ["The cost of waiting is", "higher than shipping."],
     "note": "Say this sentence exactly as written."},
    {"id": "numbers", "type": "stat", "value": "3x", "label": "faster to the first review", "note": "Source: internal benchmark, n=12."},
    {"id": "asks", "type": "bullets", "kicker": "ASKS", "title": "What we need", "reveal": [2],
     "items": [
       {"term": "Approve the scope", "desc": "One engineer, two weeks, no new vendors."},
       {"term": "Name an owner", "desc": "One decision-maker for the review."},
       {"term": "Set the date", "desc": "A demo in front of the whole team."}
     ]},
    {"id": "end", "type": "end", "title": ["Decide today.", "Ship this month."], "lead": "Questions welcome.", "url": "brief.json"}
  ]
}
"#;

pub(crate) const TEMPLATE_POSTMORTEM: &str = r#"{
  "schema_version": "1.0",
  "title": "Incident postmortem",
  "slides": [
    {"id": "cover", "type": "cover", "kicker": "POSTMORTEM", "title": ["What broke,", "and what it cost."],
     "lead": "A blameless review of the incident.", "meta": "2026-12-14"},
    {"id": "timeline", "type": "bullets", "kicker": "TIMELINE", "title": "How it unfolded", "reveal": [2, 3],
     "items": [
       {"term": "02:14", "desc": "First alert: elevated error rate."},
       {"term": "02:21", "desc": "On-call acknowledges; rollback starts."},
       {"term": "02:40", "desc": "Rollback complete; errors return to baseline."},
       {"term": "02:55", "desc": "Incident closed."}
     ]},
    {"id": "impact", "type": "table", "kicker": "IMPACT", "title": "What it cost",
     "headers": ["Metric", "Value"], "rows": [["Affected requests", "0.4%"], ["Duration", "26 min"], ["Support tickets", "11"]],
     "note": "No data loss. No customer-visible persistence issues."},
    {"id": "causes", "type": "compare", "kicker": "CAUSES", "title": "Trigger versus cause",
     "left": {"title": "Trigger", "tone": "bad", "rows": ["Config push at 02:10", "Missing canary stage"]},
     "right": {"title": "Root cause", "tone": "good", "rows": ["No config schema validation", "Alerts routed to one person"]},
     "note": "Fix the cause, not the trigger."},
    {"id": "actions", "type": "bullets", "kicker": "ACTIONS", "title": "What changes", "reveal": [2],
     "items": [
       {"term": "Validate config in CI", "desc": "Owner: platform. Due: Friday."},
       {"term": "Rotate the on-call", "desc": "Owner: eng manager. Due: next sprint."},
       {"term": "Add a canary stage", "desc": "Owner: release. Due: two weeks."}
     ]},
    {"id": "end", "type": "end", "title": ["Blameless.", "Specific.", "Done."], "lead": "Every action has an owner and a date.", "url": "postmortem.json"}
  ]
}
"#;

pub(crate) const TEMPLATE: &str = r#"{
  "schema_version": "1.0",
  "title": "A new deck",
  "slides": [
    {
      "id": "intro",
      "type": "cover",
      "kicker": "AGENT DECK",
      "title": ["A deck an", "agent wrote."],
      "lead": "Edit this file, then run `deck check`.",
      "meta": "deck.json"
    },
    {
      "id": "format",
      "type": "code",
      "kicker": "THE FORMAT",
      "title": "Code is an array of lines",
      "lang": "python",
      "label": "python",
      "code": ["def main():", "    print('hello')"],
      "note": "One array entry per line."
    },
    {
      "id": "end",
      "type": "end",
      "title": ["Edit the file.", "Run deck build."],
      "lead": "The contract measures every slide.",
      "url": "deck.json"
    }
  ]
}
"#;

pub(crate) fn import_cmd(args: ImportArgs) -> i32 {
    let path = args.source.as_str();
    let json_out = args.json;
    let source = if path == "-" {
        use std::io::Read;
        let mut text = String::new();
        match std::io::stdin().read_to_string(&mut text) {
            Ok(_) => text,
            Err(e) => {
                eprintln!("deck import: stdin: {e}");
                return 2;
            }
        }
    } else {
        match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("deck import: {path}: {e}");
                return 2;
            }
        }
    };
    let canonical = match crate::import::compile_markdown(
        &source,
        args.title.as_deref(),
        args.theme.as_deref(),
    ) {
        Ok(text) => text,
        Err(e) => {
            if json_out {
                println!("{}", json!({"ok": false, "error": e}));
            } else {
                eprintln!("deck import: {path}: {e}");
            }
            return 2;
        }
    };
    let out = args.out;
    let deck: &'static Deck = match Deck::parse(&canonical) {
        Ok(deck) => Box::leak(Box::new(deck)),
        Err(e) => {
            eprintln!("deck import: {path}: {e}");
            return 2;
        }
    };
    if let Some(out_path) = &out {
        if let Err(e) = std::fs::write(out_path, &canonical) {
            eprintln!("deck import: {out_path}: {e}");
            return 2;
        }
    } else if !json_out {
        print!("{canonical}");
    }
    let mut violations = Vec::new();
    if args.check {
        violations = contract::violations(deck);
        if !violations.is_empty() && !json_out {
            eprintln!("deck import: {} violation(s)", violations.len());
            for violation in &violations {
                eprintln!("  - slide {:02}: {}", violation.slide, violation.message);
            }
        }
    }
    if json_out {
        println!(
            "{}",
            json!({
                    "ok": violations.is_empty(),
                    "out": out,
                    "slides": deck.slides.len(),
                    "title": deck.title,
                    "theme": deck.theme_label,
            "theme_blake3": deck.theme_blake3,
                    "ids": (0..deck.slides.len()).map(|i| deck.id(i)).collect::<Vec<_>>(),
                    "violations": violations,
                })
        );
    } else if let Some(out_path) = &out {
        println!(
            "imported {} slides into {out_path}{}",
            deck.slides.len(),
            if violations.is_empty() && args.check {
                " (checked)"
            } else {
                ""
            }
        );
    }
    if violations.is_empty() { 0 } else { 1 }
}

pub(crate) fn init(args: InitArgs) -> i32 {
    let path = args.out.or(args.path).unwrap_or_else(|| "deck.json".into());
    let template = args.template.unwrap_or_else(|| "technical".into());
    let body = match template.as_str() {
        "technical" => TEMPLATE,
        "exec" => TEMPLATE_EXEC,
        "postmortem" => TEMPLATE_POSTMORTEM,
        "architecture-rfc" => include_str!("../../templates/architecture-rfc.json"),
        "qbr" => include_str!("../../templates/qbr.json"),
        "product-launch" => include_str!("../../templates/product-launch.json"),
        other => {
            eprintln!(
                "deck init: unknown template `{other}`; try technical, exec, postmortem, architecture-rfc, qbr or product-launch"
            );
            return 2;
        }
    };
    if Path::new(&path).exists() && !args.force {
        eprintln!("deck init: {path} exists (use --force to replace it)");
        return 2;
    }
    if let Err(e) = std::fs::write(&path, body) {
        eprintln!("deck init: {path}: {e}");
        return 2;
    }
    println!("wrote {path} from the {template} template; next: deck check {path}");
    0
}
