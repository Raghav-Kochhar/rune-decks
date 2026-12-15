//! Check, list, text, inspect, diff, format, patch and migrate commands.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use crate::cli::{
    BudgetsArgs, CheckArgs, DiffArgs, FmtArgs, InspectArgs, ListArgs, PatchArgs, PathArgs,
    SchemaArgs, fail, load_filtered,
};
use crate::contract;
use crate::deck::{Deck, RUNE_REV, SCHEMA_VERSION};
use crate::{H, W, theme};
use serde_json::{Value, json};
pub(crate) fn check(args: CheckArgs) -> i32 {
    let json_out = args.json;
    let deck: &'static Deck = match load_filtered(
        &args.deck,
        args.include_tags.as_deref(),
        args.exclude_tags.as_deref(),
    ) {
        Ok(deck) => Box::leak(Box::new(deck)),
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let violations = contract::violations(deck);
    let warnings = deck.warnings();
    let strict = args.strict;
    let rhythm_flags = args.rhythm;
    let rhythm: Vec<Value> = if rhythm_flags {
        crate::rhythm::analyze(deck)
            .iter()
            .map(crate::rhythm::Finding::to_json)
            .collect()
    } else {
        Vec::new()
    };
    let ok = violations.is_empty() && rhythm.is_empty() && (!strict || warnings.is_empty());
    if json_out {
        let mut out = json!({
            "ok": ok,
            "slides": deck.slides.len(),
            "violations": violations,
            "warnings": warnings
        });
        if rhythm_flags {
            out["rhythm"] = json!(rhythm);
        }
        println!("{out}");
    } else {
        if violations.is_empty() && rhythm.is_empty() {
            println!("ok: {} slides, 0 violations", deck.slides.len());
        } else {
            for violation in &violations {
                eprintln!("- slide {:02}: {}", violation.slide, violation.message);
            }
        }
        for warning in &warnings {
            eprintln!("warning: {warning}");
        }
        for finding in &rhythm {
            eprintln!(
                "rhythm: {} at {}: {}",
                finding["rule_id"].as_str().unwrap_or(""),
                finding["json_pointer"].as_str().unwrap_or(""),
                finding["message"].as_str().unwrap_or("")
            );
        }
    }
    if ok { 0 } else { 1 }
}

pub(crate) fn list(args: ListArgs) -> i32 {
    let json_out = args.json;
    let deck = match load_filtered(
        &args.deck,
        args.include_tags.as_deref(),
        args.exclude_tags.as_deref(),
    ) {
        Ok(deck) => deck,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let slides: Vec<Value> = deck
        .slides
        .iter()
        .enumerate()
        .map(|(i, slide)| {
            json!({
                "index": i + 1,
                "id": deck.id(i),
                "title": slide.label(),
                "type": slide.kind(),
                "states": slide.max_step() + 1,
                "words": slide.words(),
                "seconds": slide.reading_seconds(),
            })
        })
        .collect();
    let (words, seconds) = deck.pacing();
    if json_out {
        println!(
            "{}",
            json!({
                "title": deck.title,
                "words": words,
                "seconds": seconds,
                "slides": slides,
            })
        );
    } else {
        println!("{} ({} slides)", deck.title, deck.slides.len());
        for (i, slide) in deck.slides.iter().enumerate() {
            println!(
                "{:02}  {:<10} {:<9} {:>2} states  {}",
                i + 1,
                deck.id(i),
                slide.kind(),
                slide.max_step() + 1,
                slide.label()
            );
        }
        println!(
            "estimated read: {} words, {}:{:02}",
            words,
            seconds / 60,
            seconds % 60
        );
    }
    0
}

pub(crate) fn text(args: ListArgs) -> i32 {
    let json_out = args.json;
    let deck = match load_filtered(
        &args.deck,
        args.include_tags.as_deref(),
        args.exclude_tags.as_deref(),
    ) {
        Ok(deck) => deck,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    if json_out {
        let slides: Vec<Value> = deck
            .slides
            .iter()
            .enumerate()
            .map(|(i, slide)| {
                json!({
                    "index": i + 1,
                    "id": deck.id(i),
                    "type": slide.kind(),
                    "text": slide.plain_text(),
                    "notes": deck.note(i),
                    "footnotes": deck.footnotes(i),
                })
            })
            .collect();
        println!("{}", json!({ "title": deck.title, "slides": slides }));
    } else {
        println!("{} ({} slides)", deck.title, deck.slides.len());
        for (i, slide) in deck.slides.iter().enumerate() {
            println!(
                "\n--- {:02} {} [{}] ---\n{}",
                i + 1,
                deck.id(i),
                slide.kind(),
                slide.plain_text()
            );
            let footnotes = deck.footnotes(i);
            if !footnotes.is_empty() {
                println!(
                    "Footnotes: {}",
                    footnotes
                        .iter()
                        .enumerate()
                        .map(|(n, footnote)| format!("{}. {footnote}", n + 1))
                        .collect::<Vec<_>>()
                        .join("  ")
                );
            }
        }
    }
    0
}

pub(crate) fn schema(args: SchemaArgs) -> i32 {
    let value = if args.list {
        crate::model::schema::schema_index()
    } else if let Some(name) = args.layout.as_deref() {
        match crate::model::schema::schema_for_layout(name) {
            Ok(value) => value,
            Err(e) => return fail(false, &e),
        }
    } else if let Some(name) = args.pane.as_deref() {
        match crate::model::schema::schema_for_pane(name) {
            Ok(value) => value,
            Err(e) => return fail(false, &e),
        }
    } else {
        crate::deck::schema()
    };
    let scoped = args.list || args.layout.is_some() || args.pane.is_some();
    let text = if scoped {
        serde_json::to_string(&value).expect("schema serializes")
    } else {
        serde_json::to_string_pretty(&value).expect("schema serializes")
    };
    println!("{text}");
    0
}

pub(crate) fn budgets(args: BudgetsArgs) -> i32 {
    const LAYOUTS: &[&str] = &[
        "cover",
        "statement",
        "bullets",
        "code",
        "compare",
        "table",
        "bars",
        "line",
        "image",
        "quote",
        "agenda",
        "timeline",
        "kpi_grid",
        "diagram",
        "math",
        "media",
        "donut",
        "stacked",
        "area",
        "heatmap",
        "waterfall",
        "mermaid",
        "section",
        "stat",
        "flow",
        "split",
        "bento",
        "cards",
        "matrix_2x2",
        "end",
    ];
    let layouts: Vec<&str> = if let Some(name) = args.layout.as_deref() {
        if !LAYOUTS.contains(&name) {
            return fail(
                args.json,
                &format!("unknown layout `{name}`; run `deck schema --list` for available names"),
            );
        }
        vec![name]
    } else {
        LAYOUTS.to_vec()
    };
    let value = json!({
        "artboard": { "width": W, "height": H },
        "content": {
            "width": theme::CONTENT_W,
            "height": theme::CONTENT_H,
            "margin_x": theme::MARGIN_X,
            "margin_top": theme::MARGIN_TOP,
            "footer_y": theme::FOOTER_Y,
        },
        "max_slides": null,
        "schema_version": SCHEMA_VERSION,
        "rune_rev": RUNE_REV,
        "layouts": layouts,

        "languages": ["rust", "shell", "python", "typescript", "json", "sql", "text", "c", "cpp", "go", "java", "ruby", "yaml", "markdown", "html", "css"],
        "themes": ["dark", "paper", "light", "high-contrast"],
        "type_em": 0.56,
    });
    if args.json {
        println!("{value}");
    } else {
        println!("{value:#}");
    }
    0
}

pub(crate) fn inspect(args: InspectArgs) -> i32 {
    let json_out = args.json;
    let only: Option<usize> = match args.slide {
        Some(number) if number >= 1 => Some(number - 1),
        Some(_) => return fail(json_out, "inspect: --slide must be 1-based"),
        None => None,
    };
    let deck: &'static Deck = match load_filtered(
        &args.deck,
        args.include_tags.as_deref(),
        args.exclude_tags.as_deref(),
    ) {
        Ok(deck) => Box::leak(Box::new(deck)),
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let indices: Vec<usize> = match only {
        Some(index) if index < deck.slides.len() => vec![index],
        Some(index) => {
            return fail(
                json_out,
                &format!("--slide {} is past the last slide", index + 1),
            );
        }
        None => (0..deck.slides.len()).collect(),
    };
    let mut out = Vec::new();
    crate::register_deck_fonts(deck);
    for &i in &indices {
        let mut rt = rune::Runtime::new(
            crate::State::with_deck(deck, i),
            crate::view_audit,
            (W, H),
            rune::Env::new(true, 1.0),
        );
        let (sans, mono) = crate::deck_font_families(deck);
        rt.set_font_families(sans, mono);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        let elements: Vec<Value> = rt
            .elements()
            .into_iter()
            .filter(|e| e.target[2] > 0.0 && e.target[3] > 0.0)
            .map(|e| {
                json!({
                    "key": e.key,
                    "role": e.role,
                    "text": e.text.map(|text| crate::rich::strip_isolate_marks(&text)),
                    "rect": e.target,
                    "opacity": e.opacity,
                })
            })
            .collect();
        out.push(json!({
            "index": i + 1,
            "id": deck.id(i),
            "title": deck.slides[i].label(),
            "type": deck.slides[i].kind(),
            "elements": elements,
        }));
    }
    if json_out {
        println!("{}", json!({ "title": deck.title, "slides": out }));
    } else {
        for slide in &out {
            println!(
                "{:02} {}: {} elements",
                slide["index"].as_u64().unwrap_or(0),
                slide["id"].as_str().unwrap_or(""),
                slide["elements"].as_array().map_or(0, |a| a.len())
            );
        }
    }
    0
}

pub(crate) fn migrate(args: PathArgs) -> i32 {
    let path = &args.deck;
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("deck migrate: {path}: {e}");
            return 2;
        }
    };
    match crate::deck::Deck::canonical(&text) {
        Ok(canonical) => match std::fs::write(path.as_str(), canonical) {
            Ok(()) => {
                println!("migrated {path} to schema {}", SCHEMA_VERSION);
                0
            }
            Err(e) => {
                eprintln!("deck migrate: {path}: {e}");
                2
            }
        },
        Err(e) => {
            eprintln!("deck migrate: {path}: {e}");
            2
        }
    }
}

pub(crate) fn diff(args: DiffArgs) -> i32 {
    let json_out = args.json;
    let max_changed = if args.fail_on_visual_change {
        Some(0)
    } else {
        args.max_changed_slides
    };
    let paths = vec![args.a, args.b];
    let read = |path: &str| -> Result<Value, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
    };
    let a = match read(&paths[0]) {
        Ok(value) => value,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let b = match read(&paths[1]) {
        Ok(value) => value,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let looks_like_manifest = |value: &Value| {
        value.get("ok").is_some()
            && value["slides"]
                .as_array()
                .and_then(|slides| slides.first())
                .is_some_and(|slide| slide.get("blake3").is_some())
    };
    if looks_like_manifest(&a) && looks_like_manifest(&b) {
        return diff_manifests(&a, &b, max_changed, json_out);
    }
    diff_decks(&paths, args.out_diffs.as_deref(), max_changed, json_out)
}

pub(crate) fn diff_manifests(
    a: &Value,
    b: &Value,
    max_changed: Option<usize>,
    json_out: bool,
) -> i32 {
    let slides = |value: &Value| -> Vec<(String, String, String)> {
        value["slides"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|s| {
                        (
                            s["id"].as_str().unwrap_or("").to_string(),
                            s["type"].as_str().unwrap_or("").to_string(),
                            s["blake3"].as_str().unwrap_or("").to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let before = slides(a);
    let after = slides(b);
    let ids_before: Vec<&str> = before.iter().map(|(id, _, _)| id.as_str()).collect();
    let ids_after: Vec<&str> = after.iter().map(|(id, _, _)| id.as_str()).collect();

    let added: Vec<&str> = ids_after
        .iter()
        .copied()
        .filter(|id| !ids_before.contains(id))
        .collect();
    let removed: Vec<&str> = ids_before
        .iter()
        .copied()
        .filter(|id| !ids_after.contains(id))
        .collect();
    let common_before: Vec<&str> = ids_before
        .iter()
        .copied()
        .filter(|id| ids_after.contains(id))
        .collect();
    let common_after: Vec<&str> = ids_after
        .iter()
        .copied()
        .filter(|id| ids_before.contains(id))
        .collect();
    let reordered = common_before != common_after;
    let mut modified = Vec::new();
    for (id, _, hash) in &after {
        if let Some((_, _, old_hash)) = before.iter().find(|(old, _, _)| old == id) {
            if old_hash != hash {
                modified.push(id.clone());
            }
        }
    }
    let identical = added.is_empty() && removed.is_empty() && !reordered && modified.is_empty();
    let mut changed_slides: Vec<String> = modified.clone();
    for id in &added {
        changed_slides.push((*id).to_string());
    }
    let ok = match max_changed {
        Some(limit) => changed_slides.len() <= limit,
        None => identical,
    };
    let report = json!({
        "ok": ok,
        "identical": identical,
        "mode": "manifest",
        "added": added,
        "removed": removed,
        "reordered": reordered,
        "modified": modified,
        "changed_slides": changed_slides,
        "unchanged": common_after.len().saturating_sub(changed_slides.len().min(common_after.len())),
        "max_changed_slides": max_changed,
    });
    if json_out {
        println!("{report}");
    } else if identical {
        println!("identical: {} slides", after.len());
    } else {
        println!(
            "added {:?}, removed {:?}, reordered {}, modified {:?}",
            report["added"], report["removed"], report["reordered"], report["modified"]
        );
    }
    if ok { 0 } else { 1 }
}

struct TempCleanup(PathBuf);
impl Drop for TempCleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn diff_decks(
    paths: &[String],
    out_diffs: Option<&str>,
    max_changed: Option<usize>,
    json_out: bool,
) -> i32 {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let stamp = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let base =
        std::env::temp_dir().join(format!("rune-deck-visdiff-{}-{stamp}", std::process::id()));
    let _cleanup = TempCleanup(base.clone());
    let mut manifests = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let out = base.join(format!("deck-{}", index + 1));
        if let Err(e) = std::fs::create_dir_all(&out) {
            return fail(json_out, &format!("{}: {e}", out.display()));
        }
        let output = match Command::new(&exe)
            .args(["build", path, "--out"])
            .arg(&out)
            .args(["--json"])
            .output()
        {
            Ok(output) => output,
            Err(e) => return fail(json_out, &format!("{path}: build failed to start: {e}")),
        };
        if !output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = if stdout.trim().is_empty() {
                stderr.trim().to_string()
            } else {
                stdout.trim().to_string()
            };
            return fail(
                json_out,
                &format!(
                    "{path}: build failed ({}): {detail}",
                    output.status.code().unwrap_or(2)
                ),
            );
        }
        match serde_json::from_slice::<Value>(&output.stdout) {
            Ok(manifest) => manifests.push(manifest),
            Err(e) => return fail(json_out, &format!("{path}: manifest JSON: {e}")),
        }
    }
    let before = manifests[0]["slides"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let after = manifests[1]["slides"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let field = |slide: &Value, key: &str| slide[key].as_str().unwrap_or("").to_string();
    let ids_before: Vec<String> = before.iter().map(|s| field(s, "id")).collect();
    let ids_after: Vec<String> = after.iter().map(|s| field(s, "id")).collect();
    let added: Vec<String> = ids_after
        .iter()
        .filter(|id| !ids_before.contains(id))
        .cloned()
        .collect();
    let removed: Vec<String> = ids_before
        .iter()
        .filter(|id| !ids_after.contains(id))
        .cloned()
        .collect();
    let common_before: Vec<&String> = ids_before
        .iter()
        .filter(|id| ids_after.contains(id))
        .collect();
    let common_after: Vec<&String> = ids_after
        .iter()
        .filter(|id| ids_before.contains(id))
        .collect();
    let reordered = common_before != common_after;
    let mut modified: Vec<String> = Vec::new();
    for entry in &after {
        let id = field(entry, "id");
        if let Some(old) = before.iter().find(|s| field(s, "id") == id) {
            let old_hash = old
                .get("slide_blake3")
                .and_then(Value::as_str)
                .unwrap_or_else(|| old["blake3"].as_str().unwrap_or(""));
            let new_hash = entry
                .get("slide_blake3")
                .and_then(Value::as_str)
                .unwrap_or_else(|| entry["blake3"].as_str().unwrap_or(""));
            if old_hash != new_hash {
                modified.push(id);
            }
        }
    }
    let mut visual = Vec::new();
    let mut changed_slides: Vec<String> = Vec::new();
    let mut unchanged_common = 0usize;
    for entry in &after {
        let id = field(entry, "id");
        let Some(old) = before.iter().find(|s| field(s, "id") == id) else {
            continue;
        };
        let old_png = PathBuf::from(field(old, "png"));
        let new_png = PathBuf::from(field(entry, "png"));
        let old_hash = old["blake3"].as_str().unwrap_or("");
        let new_hash = entry["blake3"].as_str().unwrap_or("");
        let mut changed = old_hash != new_hash;
        let mut stats = None;
        let mut diff_png = None;
        if changed {
            match crate::pngdiff::compare(&old_png, &new_png, 0) {
                Ok(value) => {
                    changed = value.differing > 0;
                    stats = Some(value);
                }
                Err(e) => return fail(json_out, &format!("slide `{id}`: {e}")),
            }
        }
        if changed {
            if let Some(dir) = out_diffs {
                let out = Path::new(dir).join(format!("{id}.png"));
                match crate::pngdiff::write_diff(&old_png, &new_png, &out) {
                    Ok(value) => {
                        if stats.is_none() {
                            stats = Some(value);
                        }
                        diff_png = Some(out.to_string_lossy().to_string());
                    }
                    Err(e) => return fail(json_out, &format!("diff png `{id}`: {e}")),
                }
            }
            changed_slides.push(id.clone());
        } else {
            unchanged_common += 1;
        }
        let mut item = json!({
            "id": id,
            "index": entry["index"],
            "type": entry["type"],
            "changed": changed,
            "changed_pixels": stats.as_ref().map_or(0, |s| s.differing),
            "ratio": stats.as_ref().map_or(0.0, |s| s.ratio()),
            "max_delta": stats.as_ref().map_or(0, |s| s.max_delta),
            "mean_delta": stats.as_ref().map_or(0.0, |s| s.mean_delta),
        });
        if let Some(png) = diff_png {
            item["diff_png"] = json!(png);
        }
        visual.push(item);
    }
    for id in &added {
        changed_slides.push(id.clone());
    }
    let identical = added.is_empty()
        && removed.is_empty()
        && !reordered
        && modified.is_empty()
        && changed_slides.is_empty();
    let ok = match max_changed {
        Some(limit) => changed_slides.len() <= limit,
        None => identical,
    };
    let report = json!({
        "ok": ok,
        "identical": identical,
        "mode": "decks",
        "added": added,
        "removed": removed,
        "reordered": reordered,
        "modified": modified,
        "changed_slides": changed_slides,
        "unchanged": unchanged_common,
        "max_changed_slides": max_changed,
        "visual": visual,
    });
    if json_out {
        println!("{report}");
    } else if identical {
        println!("identical: {} slides", after.len());
    } else {
        println!(
            "added {:?}, removed {:?}, reordered {}, modified {:?}, visual changes: {:?}",
            report["added"],
            report["removed"],
            report["reordered"],
            report["modified"],
            report["changed_slides"]
        );
    }
    if ok { 0 } else { 1 }
}

pub(crate) fn patch(args: PatchArgs) -> i32 {
    let path = args.deck.as_str();
    if path == "-" {
        eprintln!("deck patch: needs a file path, not stdin");
        return 2;
    }
    let json_out = args.json;
    let dry_run = args.dry_run;
    let source = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => return fail(json_out, &format!("{path}: {e}")),
    };
    let root: Value = match serde_json::from_str(&source) {
        Ok(value) => value,
        Err(e) => return fail(json_out, &format!("{path}: {e}")),
    };
    let read_patch_source = |source: &str| -> Result<String, String> {
        if source == "-" {
            use std::io::Read;
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|e| format!("stdin: {e}"))?;
            Ok(text)
        } else {
            std::fs::read_to_string(source).map_err(|e| format!("{source}: {e}"))
        }
    };
    let (patch, slide): (json_patch::Patch, Option<usize>) = if let Some(patch_file) = args.patch {
        let text = match read_patch_source(&patch_file) {
            Ok(text) => text,
            Err(e) => return fail(json_out, &e),
        };
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(e) => return fail(json_out, &format!("{patch_file}: {e}")),
        };
        let patch: json_patch::Patch = match serde_json::from_value(value) {
            Ok(patch) => patch,
            Err(e) => {
                return fail(
                    json_out,
                    &format!("{patch_file}: invalid RFC 6902 patch: {e}"),
                );
            }
        };
        (patch, None)
    } else {
        let slide: usize = match args.slide {
            Some(number) if number >= 1 => number,
            Some(number) => {
                return fail(
                    json_out,
                    &format!("--slide must be a 1-based slide number, got `{number}`"),
                );
            }
            None => return fail(json_out, "missing --slide N (or --patch FILE)"),
        };
        let Some(set) = args.set else {
            return fail(json_out, "missing --set <slide.json|->");
        };
        let patch_text = match read_patch_source(&set) {
            Ok(text) => text,
            Err(e) => return fail(json_out, &e),
        };
        let replacement: Value = match serde_json::from_str(&patch_text) {
            Ok(Value::Object(map)) => Value::Object(map),
            Ok(_) => return fail(json_out, "the patch must be a JSON object (one slide)"),
            Err(e) => return fail(json_out, &format!("{set}: {e}")),
        };
        let count = root["slides"].as_array().map_or(0, Vec::len);
        if slide > count {
            return fail(
                json_out,
                &format!("--slide {slide} is past the last slide ({count})"),
            );
        }
        (
            crate::model::patch::replace_slide_patch(slide, replacement),
            Some(slide),
        )
    };
    let candidate = match crate::model::patch::apply_patch(&source, &patch) {
        Ok(candidate) => candidate,
        Err(e) => return fail(json_out, &format!("{path}: {e}")),
    };
    let canonical = match Deck::canonical(&candidate) {
        Ok(text) => text,
        Err(e) => return fail(json_out, &format!("{path}: {e}")),
    };
    let base = Path::new(path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let deck: &'static Deck = match Deck::from_text_in(&canonical, base) {
        Ok(deck) => Box::leak(Box::new(deck)),
        Err(e) => return fail(json_out, &format!("{path}: {e}")),
    };
    let violations = contract::violations(deck);
    if !violations.is_empty() {
        if json_out {
            println!(
                "{}",
                json!({
                    "ok": false,
                    "path": path,
                    "slide": slide,
                    "violations": violations,
                })
            );
        } else {
            eprintln!(
                "deck patch: {} violation(s); nothing written",
                violations.len()
            );
            for violation in &violations {
                eprintln!("  - slide {:02}: {}", violation.slide, violation.message);
            }
        }
        return 1;
    }
    if !dry_run {
        let temp = PathBuf::from(format!("{path}.patch.tmp"));
        if let Err(e) = std::fs::write(&temp, &canonical) {
            return fail(json_out, &format!("{}: {e}", temp.display()));
        }
        if let Err(e) = std::fs::rename(&temp, path) {
            let _ = std::fs::remove_file(&temp);
            return fail(json_out, &format!("{path}: {e}"));
        }
    }
    if json_out {
        let mut out = json!({
            "ok": true,
            "path": path,
            "written": !dry_run,
            "bytes": canonical.len(),
        });
        if let Some(slide) = slide {
            out["slide"] = json!(slide);
            out["type"] = json!(deck.slides[slide - 1].kind());
            out["id"] = json!(deck.id(slide - 1));
        }
        println!("{out}");
    } else if dry_run {
        print!("{canonical}");
    } else if let Some(slide) = slide {
        println!(
            "patched slide {slide} of {path} ({} bytes)",
            canonical.len()
        );
    } else {
        println!("patched {path} ({} bytes)", canonical.len());
    }
    0
}

pub(crate) fn format_deck(args: FmtArgs) -> i32 {
    let path = args.deck.as_str();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("deck fmt: {path}: {e}");
            return 2;
        }
    };
    let canonical = match Deck::canonical(&text) {
        Ok(canonical) => canonical,
        Err(e) => {
            eprintln!("deck fmt: {path}: {e}");
            return 2;
        }
    };
    if args.check {
        if canonical == text {
            0
        } else {
            eprintln!("deck fmt: {path} is not canonical (run `deck fmt {path}`)");
            1
        }
    } else {
        match std::fs::write(path, canonical) {
            Ok(()) => {
                println!("formatted {path}");
                0
            }
            Err(e) => {
                eprintln!("deck fmt: {path}: {e}");
                2
            }
        }
    }
}
