//! Build, theme matrix, batch, bundle, compare and release commands.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::cli::{BuildArgs, BundleArgs, CompareArgs, ReleaseArgs, backend, fail};
use crate::contract;
use crate::deck::{Deck, RUNE_REV, SCHEMA_VERSION};
use serde_json::{Value, json};
use walkdir::WalkDir;
pub(crate) fn build(args: BuildArgs) -> i32 {
    if let Some(dir) = args.batch.as_deref() {
        return build_batch(&args, dir);
    }
    if let Some(themes) = args.themes.as_deref() {
        return build_themes(&args, themes);
    }
    let Some(path) = args.deck.as_deref() else {
        eprintln!("deck build: missing <deck.json>");
        return 2;
    };
    if path == "-" {
        eprintln!("deck build: needs a file path, not stdin (the app reopens it per slide)");
        return 2;
    }
    let json_out = args.json;
    let timings = args.timings;
    let goldens = args.goldens.clone();
    let update_goldens = args.update_goldens;
    let html = args.html;
    let single_file = args.single_file;
    let narrate = args.narrate;
    let tts_cmd = args.tts_cmd.clone();
    if narrate && tts_cmd.is_none() {
        return fail(
            json_out,
            "--narrate needs --tts-cmd \"command with {text} and {out}\"",
        );
    }
    if single_file && !html {
        return fail(json_out, "--single-file needs --html");
    }
    let reveals = args.reveals;
    let checksums = args.checksums;
    let timeline = args.timeline;
    let pdf = args.pdf;
    let pdf_mode = args.pdf_mode.clone().unwrap_or_else(|| "raster".into());
    if !matches!(pdf_mode.as_str(), "raster" | "vector") {
        return fail(
            json_out,
            &format!("--pdf-mode must be `raster` or `vector`, got `{pdf_mode}`"),
        );
    }
    let grid = args.grid;
    let dry_run = args.dry_run;
    let out_dir = args.out.clone().unwrap_or_else(|| "out".into());
    let scale = args.scale.clone().unwrap_or_else(|| "1.5".into());
    let size = args.size.clone().unwrap_or_else(|| "1280x720".into());
    let parsed_size = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)));
    let _ = match parsed_size {
        Some((w, h)) if (320..=7680).contains(&w) && (240..=4320).contains(&h) => (w, h),
        _ => {
            return fail(
                json_out,
                &format!("--size must be WxH in 320..=7680 by 240..=4320, got `{size}`"),
            );
        }
    };

    let only: Option<usize> = match args.slide {
        Some(number) if number >= 1 => Some(number - 1),
        Some(number) => {
            return fail(
                json_out,
                &format!("--slide must be a 1-based slide number, got `{number}`"),
            );
        }
        None => None,
    };
    let reveal = args.reveal;

    let theme_override = args.theme.clone();
    let include_tags = crate::deck::parse_tag_list(args.include_tags.as_deref());
    let exclude_tags = crate::deck::parse_tag_list(args.exclude_tags.as_deref());
    let deck: &'static Deck = match Deck::load_with_options(
        Path::new(path),
        theme_override.as_deref(),
        &include_tags,
        &exclude_tags,
    ) {
        Ok(deck) => Box::leak(Box::new(deck)),
        Err(e) => return fail(json_out, &e.to_string()),
    };
    if let Some(index) = only {
        if index >= deck.slides.len() {
            return fail(
                json_out,
                &format!(
                    "--slide {} is past the last slide ({})",
                    index + 1,
                    deck.slides.len()
                ),
            );
        }
    }
    let violations = contract::violations(deck);
    if !violations.is_empty() {
        if json_out {
            println!(
                "{}",
                json!({
                    "ok": false,
                    "slides": deck.slides.len(),
                    "violations": violations
                })
            );
        } else {
            eprintln!("deck build: {} violation(s)", violations.len());
            for violation in &violations {
                eprintln!("  - slide {:02}: {}", violation.slide, violation.message);
            }
        }
        return 1;
    }

    if dry_run {
        if json_out {
            let plan: Vec<Value> = deck
                .slides
                .iter()
                .enumerate()
                .map(|(index, slide)| {
                    json!({
                        "index": index + 1,
                        "id": deck.id(index),
                        "type": slide.kind(),
                        "states": slide.max_step() + 1,
                    })
                })
                .collect();
            println!(
                "{}",
                json!({
                            "ok": true,
                            "dry_run": true,
                            "title": deck.title,
                            "theme": deck.theme_label,
                "theme_blake3": deck.theme_blake3,
                            "size": size,
                            "scale": scale,
                            "slides": plan,
                        })
            );
        } else {
            println!(
                "would build {} slide(s) at {size} x{scale} (no files written)",
                deck.slides.len()
            );
            for (index, slide) in deck.slides.iter().enumerate() {
                println!(
                    "  {:02}  {:<10} {} state(s)  {}",
                    index + 1,
                    slide.kind(),
                    slide.max_step() + 1,
                    deck.id(index)
                );
            }
        }
        return 0;
    }
    if narrate && only.is_some() {
        return fail(json_out, "--narrate needs the whole deck, not --slide");
    }
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        return fail(json_out, &format!("{out_dir}: {e}"));
    }
    let source = match std::fs::canonicalize(path) {
        Ok(path) => path,
        Err(e) => return fail(json_out, &format!("{path}: {e}")),
    };
    let source_bytes = match std::fs::read(&source) {
        Ok(bytes) => bytes,
        Err(e) => return fail(json_out, &format!("{}: {e}", source.display())),
    };
    let app = match std::env::current_exe() {
        Ok(app) => app,
        Err(e) => return fail(json_out, &e.to_string()),
    };

    let indices: Vec<usize> = match only {
        Some(index) => vec![index],
        None => (0..deck.slides.len()).collect(),
    };
    // Fonts and layout code live in the renderer binary, so its hash is part of the cache key.
    let renderer = std::fs::read(&app)
        .map(|bytes| blake3::hash(&bytes).to_hex().to_string())
        .unwrap_or_default();

    // Incremental builds: a full build may reuse any slide whose JSON and rendered pixels are
    // unchanged. Only the mode and the deck's appearance invalidate the whole cache.
    let source_text = String::from_utf8_lossy(&source_bytes).into_owned();
    let filtered_text =
        match crate::deck::filter_source_text(&source_text, &include_tags, &exclude_tags) {
            Ok(value) => value,
            Err(e) => return fail(json_out, &e),
        };
    let raw: Value = match &filtered_text {
        Some(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        None => serde_json::from_slice(&source_bytes).unwrap_or(Value::Null),
    };
    let base = source.parent().unwrap_or_else(|| Path::new("."));
    let slide_hashes: Vec<String> = raw["slides"]
        .as_array()
        .map(|slides| {
            slides
                .iter()
                .map(|slide| {
                    let mut hash = hash_slide(slide);
                    // An edited asset must invalidate its slide even when the JSON is unchanged.
                    if let Some(asset) = slide.get("asset").and_then(Value::as_str) {
                        if let Ok(bytes) = std::fs::read(base.join(asset)) {
                            hash.push_str(&blake3::hash(&bytes).to_hex().to_string());
                        }
                    }
                    if let Some(src) = slide
                        .get("data")
                        .and_then(|data| data.get("src"))
                        .and_then(Value::as_str)
                    {
                        if let Ok(bytes) = std::fs::read(base.join(src)) {
                            hash.push_str(&blake3::hash(&bytes).to_hex().to_string());
                        }
                    }
                    hash
                })
                .collect()
        })
        .unwrap_or_default();
    let reuse = only.is_none() && !reveals;
    let previous: Option<Value> = if reuse {
        std::fs::read_to_string(Path::new(&out_dir).join("manifest.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(|manifest| {
                manifest["ok"] == json!(true)
                    && manifest["scale"] == json!(scale)
                    && manifest["size"] == json!(size)
                    && manifest["theme"] == json!(deck.theme_label)
                    && manifest["theme_blake3"] == json!(deck.theme_blake3)
                    && manifest["tool"] == json!(env!("CARGO_PKG_VERSION"))
                    && manifest["rune"] == json!(RUNE_REV)
                    && manifest["schema"] == json!(SCHEMA_VERSION)
                    && manifest["renderer"] == json!(renderer)
            })
    } else {
        None
    };
    let mut cached = 0usize;

    let mut slides = Vec::new();
    for &i in &indices {
        let name = format!("{:02}.png", i + 1);
        let png = Path::new(&out_dir).join(&name);
        let slide_hash = slide_hashes.get(i).cloned().unwrap_or_default();
        if let Some(manifest) = &previous {
            let reusable = manifest["slides"].as_array().and_then(|entries| {
                entries.iter().find(|entry| {
                    entry["index"].as_u64() == Some((i + 1) as u64)
                        && entry["slide_blake3"].as_str() == Some(slide_hash.as_str())
                })
            });
            if let Some(entry) = reusable {
                if png.exists() {
                    let bytes = match std::fs::read(&png) {
                        Ok(bytes) => bytes,
                        Err(e) => return fail(json_out, &format!("slide {}: {e}", i + 1)),
                    };
                    let (width, height) = match png_size(&bytes) {
                        Ok(size) => size,
                        Err(e) => return fail(json_out, &format!("slide {}: {e}", i + 1)),
                    };
                    let mut entry = entry.clone();
                    entry["png"] = json!(png.to_string_lossy());
                    entry["bytes"] = json!(bytes.len());
                    entry["blake3"] = json!(blake3::hash(&bytes).to_hex().to_string());
                    entry["width"] = json!(width);
                    entry["height"] = json!(height);
                    slides.push(entry);
                    cached += 1;
                    continue;
                }
            }
        }
        let started = Instant::now();
        if let Err(e) = render(
            &app,
            &source,
            i,
            reveal,
            &png,
            &scale,
            &size,
            &include_tags,
            &exclude_tags,
            theme_override.as_deref(),
        ) {
            return fail(json_out, &format!("slide {}: {e}", i + 1));
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let bytes = match std::fs::read(&png) {
            Ok(bytes) => bytes,
            Err(e) => return fail(json_out, &format!("slide {}: {e}", i + 1)),
        };
        let (width, height) = match png_size(&bytes) {
            Ok(size) => size,
            Err(e) => return fail(json_out, &format!("slide {}: {e}", i + 1)),
        };
        let mut entry = json!({
            "index": i + 1,
            "id": deck.id(i),
            "sources": deck.citations(i),
            "title": deck.slides[i].label(),
            "type": deck.slides[i].kind(),
            "states": deck.slides[i].max_step() + 1,
            "notes": deck.note(i),
            "png": png.to_string_lossy(),
            "width": width,
            "height": height,
            "bytes": bytes.len(),
            "blake3": blake3::hash(&bytes).to_hex().to_string(),
            "slide_blake3": slide_hash,
        });
        if reveals {
            let mut frames = Vec::new();
            for step in 0..=deck.slides[i].max_step() {
                let frame = Path::new(&out_dir).join(format!("{:02}-step-{step}.png", i + 1));
                if let Err(e) = render(
                    &app,
                    &source,
                    i,
                    Some(step),
                    &frame,
                    &scale,
                    &size,
                    &include_tags,
                    &exclude_tags,
                    theme_override.as_deref(),
                ) {
                    return fail(json_out, &format!("slide {} step {step}: {e}", i + 1));
                }
                frames.push(frame.to_string_lossy().to_string());
            }
            entry["reveal_pngs"] = json!(frames);
        }
        if timings {
            entry["ms"] = json!(ms);
        }
        slides.push(entry);
    }

    let mut goldens_report = None;
    if let Some(dir) = &goldens {
        let dir = Path::new(dir);
        if update_goldens {
            if let Err(e) = std::fs::create_dir_all(dir) {
                return fail(json_out, &format!("{}: {e}", dir.display()));
            }
            for entry in &slides {
                let id = entry["id"].as_str().unwrap_or("slide");
                let from = PathBuf::from(entry["png"].as_str().unwrap_or(""));
                if let Err(e) = std::fs::copy(&from, dir.join(format!("{id}.png"))) {
                    return fail(json_out, &format!("{}: {e}", from.display()));
                }
            }
            goldens_report = Some(json!({
                "dir": dir.to_string_lossy(),
                "updated": slides.len(),
                "mismatched": [],
                "missing": [],
            }));
        } else {
            let mut matched = 0;
            let mut mismatched = Vec::new();
            let mut missing = Vec::new();
            for entry in &slides {
                let id = entry["id"].as_str().unwrap_or("slide");
                let golden = dir.join(format!("{id}.png"));
                match std::fs::read(&golden) {
                    Ok(bytes) => {
                        let same = blake3::hash(&bytes).to_hex().to_string()
                            == entry["blake3"].as_str().unwrap_or("");
                        if same {
                            matched += 1;
                        } else {
                            mismatched.push(id.to_string());
                        }
                    }
                    Err(_) => missing.push(id.to_string()),
                }
            }
            let clean = mismatched.is_empty() && missing.is_empty();
            if !clean && !json_out {
                eprintln!(
                    "deck build: goldens differ ({} mismatched, {} missing); \
                     review the images, then rerun with --update-goldens",
                    mismatched.len(),
                    missing.len()
                );
            }
            goldens_report = Some(json!({
                "dir": dir.to_string_lossy(),
                "matched": matched,
                "mismatched": mismatched,
                "missing": missing,
            }));
        }
    }

    let asset_base = source.parent().unwrap_or_else(|| Path::new("."));
    let mut assets = Vec::new();
    for (index, slide) in deck.slides.iter().enumerate() {
        if let crate::deck::Slide::Image { asset, .. } = slide {
            let path = asset_base.join(asset);
            let bytes = std::fs::read(&path).unwrap_or_default();
            let (width, height) = crate::asset::dimensions(&path).unwrap_or((0, 0));
            assets.push(json!({
                "index": index + 1,
                "path": asset,
                "blake3": blake3::hash(&bytes).to_hex().to_string(),
                "bytes": bytes.len(),
                "width": width,
                "height": height,
            }));
        }
    }
    let mut data_files = Vec::new();
    if let Some(slides) = raw["slides"].as_array() {
        for (index, slide) in slides.iter().enumerate() {
            if let Some(src) = slide
                .get("data")
                .and_then(|data| data.get("src"))
                .and_then(Value::as_str)
            {
                let path = asset_base.join(src);
                match std::fs::read(&path) {
                    Ok(bytes) => data_files.push(json!({
                        "index": index + 1,
                        "path": src,
                        "blake3": blake3::hash(&bytes).to_hex().to_string(),
                        "bytes": bytes.len(),
                    })),
                    Err(e) => return fail(json_out, &format!("{}: {e}", path.display())),
                }
            }
        }
    }
    let deck_blake3 = {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&source_bytes);
        if !include_tags.is_empty() {
            hasher.update(format!("include:{}", include_tags.join(",")).as_bytes());
        }
        if !exclude_tags.is_empty() {
            hasher.update(format!("exclude:{}", exclude_tags.join(",")).as_bytes());
        }
        hasher.finalize().to_hex().to_string()
    };
    let mut manifest = json!({
        "ok": true,
        "tool": env!("CARGO_PKG_VERSION"),
        "rune": RUNE_REV,
        "schema": SCHEMA_VERSION,
        "backend": backend(),
        "renderer": renderer,
        "deck_blake3": deck_blake3,
        "title": deck.title,
        "theme": deck.theme_label,
        "theme_blake3": deck.theme_blake3,
        "source": source.to_string_lossy(),
        "size": size,
        "scale": scale,
        "assets": assets,
        "data_files": data_files,
        "slides": slides,
    });
    if narrate {
        match write_narration(
            Path::new(&out_dir),
            deck,
            &slides,
            tts_cmd.as_deref().unwrap_or(""),
        ) {
            Ok(meta) => {
                manifest["timeline"] = meta["timeline"].clone();
                manifest["narration"] = meta;
            }
            Err(e) => return fail(json_out, &e),
        }
    }
    if html {
        let narr = if narrate {
            manifest.get("narration").cloned()
        } else {
            None
        };
        if let Err(e) = write_html(
            Path::new(&out_dir),
            deck,
            &slides,
            single_file,
            narr.as_ref(),
        ) {
            return fail(json_out, &format!("{out_dir}/index.html: {e}"));
        }
    }
    if let Some(report) = goldens_report {
        let clean = report["mismatched"]
            .as_array()
            .is_some_and(|a| a.is_empty())
            && report["missing"].as_array().map_or(true, |a| a.is_empty());
        if !clean {
            manifest["ok"] = json!(false);
        }
        manifest["goldens"] = report;
    }
    if timeline && !narrate {
        let entries = timeline_entries(deck, &slides);
        let timeline_value = json!({
            "title": deck.title,
            "theme": deck.theme_label,
            "theme_blake3": deck.theme_blake3,
            "slides": entries,
        });
        let path = Path::new(&out_dir).join("timeline.json");
        let text =
            serde_json::to_string_pretty(&timeline_value).expect("timeline serializes") + "\n";
        if let Err(e) = std::fs::write(&path, text) {
            return fail(json_out, &format!("{}: {e}", path.display()));
        }
        manifest["timeline"] = json!(path.to_string_lossy());
    }

    if grid {
        let pngs: Vec<PathBuf> = slides
            .iter()
            .filter_map(|entry| entry["png"].as_str().map(PathBuf::from))
            .collect();
        match crate::grid::write_grid(Path::new(&out_dir), &pngs) {
            Ok(path) => manifest["grid"] = json!(path.to_string_lossy()),
            Err(e) => return fail(json_out, &e.to_string()),
        }
    }

    if pdf {
        let pngs: Vec<PathBuf> = slides
            .iter()
            .filter_map(|entry| entry["png"].as_str().map(PathBuf::from))
            .collect();
        let written = if pdf_mode == "vector" {
            crate::pdf_vector::write_pdf(Path::new(&out_dir), &pngs, deck, deck.title)
        } else {
            crate::pdf::write_pdf(Path::new(&out_dir), &pngs, deck.title)
        };
        match written {
            Ok(path) => {
                manifest["pdf"] = json!(path.to_string_lossy());
                manifest["pdf_mode"] = json!(pdf_mode);
            }
            Err(e) => return fail(json_out, &e),
        }
    }

    let manifest_path = Path::new(&out_dir).join("manifest.json");
    let text = serde_json::to_string_pretty(&manifest).expect("manifest serializes") + "\n";
    if let Err(e) = std::fs::write(&manifest_path, text) {
        return fail(json_out, &format!("{}: {e}", manifest_path.display()));
    }

    if checksums {
        let path = Path::new(&out_dir).join("BLAKE3SUMS");
        let mut lines = String::new();
        for entry in &slides {
            let png = Path::new(entry["png"].as_str().unwrap_or(""));
            let name = png.file_name().and_then(|n| n.to_str()).unwrap_or("");
            lines.push_str(&format!(
                "{}  {}\n",
                entry["blake3"].as_str().unwrap_or(""),
                name
            ));
        }
        if let Some(pdf) = manifest["pdf"].as_str() {
            if let Ok(bytes) = std::fs::read(pdf) {
                lines.push_str(&format!(
                    "{}  deck.pdf\n",
                    blake3::hash(&bytes).to_hex().to_string()
                ));
            }
        }
        if let Err(e) = std::fs::write(&path, lines) {
            return fail(json_out, &format!("{}: {e}", path.display()));
        }
        manifest["checksums"] = json!(path.to_string_lossy());
        let text = serde_json::to_string_pretty(&manifest).expect("manifest serializes") + "\n";
        if let Err(e) = std::fs::write(&manifest_path, text) {
            return fail(json_out, &format!("{}: {e}", manifest_path.display()));
        }
    }
    if json_out {
        println!("{manifest}");
    } else if manifest["ok"] == json!(true) {
        if cached > 0 {
            println!(
                "built {} slide(s) into {} ({cached} cached; manifest: {})",
                indices.len(),
                out_dir,
                manifest_path.display()
            );
        } else {
            println!(
                "built {} slide(s) into {} (manifest: {})",
                indices.len(),
                out_dir,
                manifest_path.display()
            );
        }
    }
    if manifest["ok"] == json!(false) { 1 } else { 0 }
}

pub(crate) fn timeline_entries(deck: &Deck, slides: &[Value]) -> Vec<Value> {
    slides
        .iter()
        .map(|entry| {
            let index = entry["index"].as_u64().unwrap_or(1) as usize;
            let slide = &deck.slides[index - 1];
            json!({
                "index": index,
                "id": deck.id(index - 1),
                "type": slide.kind(),
                "states": slide.max_step() + 1,
                "text": slide.plain_text(),
                "notes": deck.note(index - 1),
                "sources": deck.citations(index - 1),
                "png": entry["png"],
            })
        })
        .collect()
}

pub(crate) fn run_tts(template: &str, text: &str, out: &Path, index: usize) -> Result<(), String> {
    if !template.contains("{out}") {
        return Err("--tts-cmd must include `{out}` for the output WAV path".into());
    }
    let tokens = if cfg!(windows) {
        winsplit::split(template)
    } else {
        shlex::split(template).ok_or_else(|| "--tts-cmd has an unclosed quote".to_string())?
    };
    let Some((program, rest)) = tokens.split_first() else {
        return Err("--tts-cmd must not be empty".into());
    };
    let out_text = out.to_string_lossy();
    let args: Vec<String> = rest
        .iter()
        .map(|token| {
            token
                .replace("{text}", text)
                .replace("{out}", &out_text)
                .replace("{index}", &index.to_string())
        })
        .collect();
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    match std::fs::remove_file(out) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", out.display())),
    }
    let status = Command::new(program)
        .args(&args)
        .env("DECK_NARRATION_TEXT", text)
        .env("DECK_NARRATION_INDEX", index.to_string())
        .env("DECK_NARRATION_OUT", out)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("TTS command `{program}` failed to start: {e}"))?;
    if !status.success() {
        return Err(format!(
            "TTS command exited with {status} for slide {:02}",
            index
        ));
    }
    if !out.exists() {
        return Err(format!("TTS command did not write {}", out.display()));
    }
    Ok(())
}

pub(crate) fn write_narration(
    out_dir: &Path,
    deck: &Deck,
    slides: &[Value],
    tts_cmd: &str,
) -> Result<Value, String> {
    let mut entries = timeline_entries(deck, slides);
    let mut cues: Vec<(u64, u64, String)> = Vec::new();
    let mut narration_slides = Vec::new();
    let mut slides_txt = String::new();
    let mut audio_txt = String::new();
    let mut cursor = 0u64;
    for entry in &mut entries {
        let index = entry["index"].as_u64().unwrap_or(1) as usize;
        let note = deck.note(index - 1).trim();
        if note.is_empty() {
            return Err(format!(
                "slide {:02} has no speaker notes for --narrate",
                index
            ));
        }
        let wav_rel = format!("narration/{index:02}.wav");
        let wav_path = out_dir.join(&wav_rel);
        run_tts(tts_cmd, note, &wav_path, index)?;
        let duration_ms = crate::captions::audio_duration_ms(&wav_path)?;
        let start_ms = cursor;
        let end_ms = cursor + duration_ms;
        cursor = end_ms;
        entry["audio"] = json!(wav_rel);
        entry["duration_ms"] = json!(duration_ms);
        entry["start_ms"] = json!(start_ms);
        entry["end_ms"] = json!(end_ms);
        narration_slides.push(json!({
            "index": index,
            "id": deck.id(index - 1),
            "audio": wav_rel,
            "duration_ms": duration_ms,
            "start_ms": start_ms,
            "end_ms": end_ms,
        }));
        cues.push((start_ms, end_ms, note.to_string()));
        let png = Path::new(entry["png"].as_str().unwrap_or(""))
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        slides_txt.push_str(&format!(
            "file '{png}'\nduration {:.3}\n",
            std::time::Duration::from_millis(duration_ms).as_secs_f64()
        ));
        audio_txt.push_str(&format!("file '{wav_rel}'\n"));
    }
    if let Some(last) = entries.last() {
        let png = Path::new(last["png"].as_str().unwrap_or(""))
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        slides_txt.push_str(&format!("file '{png}'\n"));
    }
    let timeline_value = json!({
        "title": deck.title,
        "theme": deck.theme_label,
        "theme_blake3": deck.theme_blake3,
        "narration": true,
        "duration_ms": cursor,
        "slides": entries,
    });
    let timeline_path = out_dir.join("timeline.json");
    let timeline_text =
        serde_json::to_string_pretty(&timeline_value).expect("timeline serializes") + "\n";
    std::fs::write(&timeline_path, timeline_text)
        .map_err(|e| format!("{}: {e}", timeline_path.display()))?;
    let vtt = crate::captions::render_vtt(&cues);
    let vtt_path = out_dir.join("narration.vtt");
    std::fs::write(&vtt_path, &vtt).map_err(|e| format!("{}: {e}", vtt_path.display()))?;
    // Keep only the current slide WAVs in the narration folder's manifest; stale files from a
    // shorter prior build are harmless and not referenced.
    for (name, text) in [
        ("slides.txt", slides_txt.as_str()),
        ("audio.txt", audio_txt.as_str()),
    ] {
        let path = out_dir.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let script = "#!/usr/bin/env sh\nset -eu\ncd \"$(dirname \"$0\")\"\nffmpeg -y -f concat -safe 0 -i slides.txt -f concat -safe 0 -i audio.txt -c:v libx264 -pix_fmt yuv420p -r 60 -c:a aac -shortest narration.mp4\n";
    let script_path = out_dir.join("mux.sh");
    std::fs::write(&script_path, script).map_err(|e| format!("{}: {e}", script_path.display()))?;
    Ok(json!({
        "audio_dir": "narration",
        "captions": vtt_path.to_string_lossy(),
        "mux_script": script_path.to_string_lossy(),
        "slides_txt": out_dir.join("slides.txt").to_string_lossy(),
        "audio_txt": out_dir.join("audio.txt").to_string_lossy(),
        "duration_ms": cursor,
        "timeline": timeline_path.to_string_lossy(),
        "slides": narration_slides,
    }))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render(
    app: &Path,
    source: &Path,
    index: usize,
    step: Option<usize>,
    png: &Path,
    scale: &str,
    size: &str,
    include_tags: &[String],
    exclude_tags: &[String],
    theme_override: Option<&str>,
) -> Result<(), String> {
    let mut command = Command::new(app);
    command
        .arg("app")
        .env("DECK_FILE", source)
        .env("DECK_SLIDE", (index + 1).to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !include_tags.is_empty() {
        command.env("DECK_INCLUDE_TAGS", include_tags.join(","));
    }
    if !exclude_tags.is_empty() {
        command.env("DECK_EXCLUDE_TAGS", exclude_tags.join(","));
    }
    if let Some(theme) = theme_override {
        command.env("DECK_THEME", theme);
    }
    if let Some(step) = step {
        command.env("DECK_STEP", step.to_string());
    }
    let status = command
        .args([
            "--snap",
            png.to_str().expect("png path is UTF-8"),
            "--size",
            size,
            "--scale",
            scale,
            "--settle",
        ])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("deck app exited with {status}"))
    }
}

pub(crate) fn theme_slug(spec: &str) -> String {
    let stem = Path::new(spec)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("brand");
    let slug = slug::slugify(stem);
    if slug.is_empty() {
        "theme".to_string()
    } else {
        slug
    }
}

pub(crate) fn build_themes(args: &BuildArgs, spec: &str) -> i32 {
    let json_out = args.json;
    let Some(path) = args.deck.as_deref() else {
        eprintln!("deck build: missing <deck.json>");
        return 2;
    };
    if path == "-" {
        return fail(json_out, "deck build --themes needs a file path, not stdin");
    }
    let themes: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if themes.is_empty() {
        return fail(
            json_out,
            "--themes needs a comma-separated list of theme names or brand kit files",
        );
    }
    let out_dir = PathBuf::from(args.out.as_deref().unwrap_or("out"));
    let mut slugs = std::collections::HashSet::new();
    for theme in &themes {
        let slug = theme_slug(theme);
        if !slugs.insert(slug.clone()) {
            return fail(
                json_out,
                &format!("--themes produces duplicate output folder `{slug}`"),
            );
        }
    }
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        return fail(json_out, &format!("{}: {e}", out_dir.display()));
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    // Forward every build option except the matrix outputs and quoting JSON.
    let forwarded = forwarded_build_args(args);
    let mut entries = serde_json::Map::new();
    let mut all_ok = true;
    for theme in &themes {
        let slug = theme_slug(theme);
        let sub = out_dir.join(&slug);
        let mut command = Command::new(&exe);
        command.arg("build").args(&forwarded);
        command
            .arg("--theme")
            .arg(theme)
            .arg("--out")
            .arg(&sub)
            .arg("--json");
        let output = match command.output() {
            Ok(output) => output,
            Err(e) => return fail(json_out, &format!("theme `{theme}`: {e}")),
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            if json_out {
                fail(
                    json_out,
                    &format!("theme `{theme}` failed: {}{stderr}", stdout.trim()),
                );
            } else {
                eprint!("{stderr}");
            }
            return output.status.code().unwrap_or(2);
        }
        let manifest: Value = match serde_json::from_slice(&output.stdout) {
            Ok(value) => value,
            Err(e) => return fail(json_out, &format!("theme `{theme}` manifest: {e}")),
        };
        if manifest["ok"] != json!(true) {
            all_ok = false;
        }
        let slides: Vec<Value> = manifest["slides"]
            .as_array()
            .map(|slides| {
                slides
                    .iter()
                    .map(|slide| {
                        json!({
                            "index": slide["index"],
                            "id": slide["id"],
                            "blake3": slide["blake3"],
                            "slide_blake3": slide["slide_blake3"],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.insert(
            slug,
            json!({
                "spec": theme,
                "theme": manifest["theme"],
                "theme_blake3": manifest["theme_blake3"],
                "manifest": sub.join("manifest.json").to_string_lossy(),
                "ok": manifest["ok"],
                "slides": slides,
            }),
        );
    }
    let index = json!({
        "ok": all_ok,
        "tool": env!("CARGO_PKG_VERSION"),
        "rune": RUNE_REV,
        "schema": SCHEMA_VERSION,
        "themes": Value::Object(entries),
    });
    let manifest_path = out_dir.join("manifest.json");
    let text = serde_json::to_string_pretty(&index).expect("matrix manifest serializes")
        + "
";
    if let Err(e) = std::fs::write(&manifest_path, text) {
        return fail(json_out, &format!("{}: {e}", manifest_path.display()));
    }
    if json_out {
        println!("{index}");
    } else {
        println!(
            "built {} theme(s) into {} (index: {})",
            themes.len(),
            out_dir.display(),
            manifest_path.display()
        );
    }
    if all_ok { 0 } else { 1 }
}

fn forwarded_build_args(args: &BuildArgs) -> Vec<String> {
    fn push(out: &mut Vec<String>, flag: &str, value: Option<String>) {
        if let Some(value) = value {
            out.push(flag.to_string());
            out.push(value);
        }
    }
    let mut out = Vec::new();
    if let Some(deck) = &args.deck {
        out.push(deck.clone());
    }
    push(&mut out, "--slide", args.slide.map(|v| v.to_string()));
    push(&mut out, "--reveal", args.reveal.map(|v| v.to_string()));
    for (flag, present) in [
        ("--reveals", args.reveals),
        ("--html", args.html),
        ("--single-file", args.single_file),
        ("--timings", args.timings),
        ("--update-goldens", args.update_goldens),
        ("--checksums", args.checksums),
        ("--timeline", args.timeline),
        ("--pdf", args.pdf),
        ("--grid", args.grid),
        ("--dry-run", args.dry_run),
        ("--narrate", args.narrate),
    ] {
        if present {
            out.push(flag.to_string());
        }
    }
    push(&mut out, "--goldens", args.goldens.clone());
    push(&mut out, "--pdf-mode", args.pdf_mode.clone());
    push(&mut out, "--scale", args.scale.clone());
    push(&mut out, "--size", args.size.clone());
    push(&mut out, "--tts-cmd", args.tts_cmd.clone());
    push(&mut out, "--include-tags", args.include_tags.clone());
    push(&mut out, "--exclude-tags", args.exclude_tags.clone());
    push(&mut out, "--jobs", args.jobs.map(|v| v.to_string()));
    out
}

pub(crate) fn build_batch(args: &BuildArgs, dir: &str) -> i32 {
    let out_root = args.out.clone().unwrap_or_else(|| "out".into());
    let json_out = args.json;
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return fail(json_out, &e.to_string()),
    };
    let mut files: Vec<PathBuf> = match WalkDir::new(dir)
        .min_depth(1)
        .max_depth(1)
        .sort_by_file_name()
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(entries) => entries
            .into_iter()
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| entry.into_path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "json")
                    && path.file_name().is_none_or(|name| name != "manifest.json")
            })
            .collect(),
        Err(e) => return fail(json_out, &format!("{dir}: {e}")),
    };
    files.sort();
    if files.is_empty() {
        return fail(json_out, &format!("{dir}: no .json decks"));
    }
    let jobs = args.jobs.unwrap_or(1).clamp(1, 16);
    let process = |path: &Path| -> Value {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("deck");
        let out = Path::new(&out_root).join(stem);
        let mut command = Command::new(&exe);
        command.args(["build"]).arg(path).args(["--out"]).arg(&out);
        if let Some(scale) = args.scale.as_deref() {
            command.args(["--scale", scale]);
        }
        if let Some(size) = args.size.as_deref() {
            command.args(["--size", size]);
        }
        for (flag, present) in [
            ("--html", args.html),
            ("--reveals", args.reveals),
            ("--timings", args.timings),
        ] {
            if present {
                command.arg(flag);
            }
        }
        command.arg("--json");
        let output = command.output();
        let child_ok = match &output {
            Ok(output) => output.status.success(),
            Err(_) => false,
        };
        let manifest: Value = output
            .ok()
            .and_then(|output| serde_json::from_slice(&output.stdout).ok())
            .unwrap_or_else(|| json!({ "ok": false, "error": "no manifest" }));
        json!({
            "source": path.to_string_lossy(),
            "out": out.to_string_lossy(),
            "ok": child_ok,
            "manifest": manifest,
        })
    };
    let decks: Vec<Value> = if jobs <= 1 || files.len() <= 1 {
        files.iter().map(|path| process(path)).collect()
    } else {
        let chunk_size = files.len().div_ceil(jobs);
        let mut results = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (chunk, paths) in files.chunks(chunk_size).enumerate() {
                let process = &process;
                let base = chunk * chunk_size;
                handles.push(scope.spawn(move || {
                    paths
                        .iter()
                        .enumerate()
                        .map(|(k, path)| (base + k, process(path)))
                        .collect::<Vec<_>>()
                }));
            }
            handles
                .into_iter()
                .flat_map(|handle| handle.join().expect("batch worker"))
                .collect::<Vec<_>>()
        });
        results.sort_by_key(|(index, _)| *index);
        results.into_iter().map(|(_, deck)| deck).collect()
    };
    let ok = decks
        .iter()
        .all(|deck| deck["ok"].as_bool().unwrap_or(false));
    let report = json!({ "ok": ok, "jobs": jobs, "decks": decks });
    if json_out {
        println!("{report}");
    } else {
        println!(
            "built {} deck(s) into {out_root}",
            report["decks"].as_array().map_or(0, |a| a.len())
        );
    }
    if ok { 0 } else { 1 }
}

pub(crate) fn bundle(args: BundleArgs) -> i32 {
    let path = args.deck.as_str();
    if path == "-" {
        eprintln!("deck bundle: needs a file path, not stdin");
        return 2;
    }
    let json_out = args.json;
    let zip_path = PathBuf::from(args.out.as_deref().unwrap_or("dist/bundle.zip"));
    let stage = match args.stage.as_deref() {
        Some(stage) => PathBuf::from(stage),
        None => {
            let stem = zip_path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "bundle".into());
            zip_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!("{stem}-stage"))
        }
    };
    // A fresh stage keeps stale PNGs or a previous timeline out of the archive.
    match std::fs::remove_dir_all(&stage) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            eprintln!("deck bundle: {}: {e}", stage.display());
            return 2;
        }
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("deck bundle: {e}");
            return 2;
        }
    };
    let mut command = Command::new(exe);
    command
        .arg("build")
        .arg(path)
        .arg("--out")
        .arg(&stage)
        .args(["--pdf", "--timeline", "--checksums", "--grid"]);
    let output = match command.output() {
        Ok(output) => output,
        Err(e) => {
            eprintln!("deck bundle: build: {e}");
            return 2;
        }
    };
    if !json_out {
        print!("{}", String::from_utf8_lossy(&output.stdout));
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
    }
    if !output.status.success() {
        if json_out {
            eprint!("{}", String::from_utf8_lossy(&output.stderr));
        }
        return output.status.code().unwrap_or(2);
    }

    let source_bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("deck bundle: {path}: {e}");
            return 2;
        }
    };
    let mut entries: Vec<(String, Vec<u8>)> = vec![("deck.json".to_string(), source_bytes.clone())];
    // Image assets keep the exact relative path the in-archive deck.json names, so unzipping
    // yields a deck that runs as-is.
    let base = Path::new(path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if let Ok(raw) = serde_json::from_slice::<Value>(&source_bytes) {
        if let Some(theme) = raw["theme"].as_str() {
            if crate::theme_file::parse_brand_path_safe(theme) {
                if let Ok(bytes) = std::fs::read(base.join(theme)) {
                    if let Ok(kit) = serde_json::from_slice::<Value>(&bytes) {
                        for field in ["display", "body", "mono"] {
                            if let Some(src) =
                                kit["fonts"][field].as_str().filter(|s| !s.is_empty())
                            {
                                if !src.contains("..") && !Path::new(src).is_absolute() {
                                    if let Ok(font) = std::fs::read(base.join(src)) {
                                        entries.push((src.to_string(), font));
                                    }
                                }
                            }
                        }
                        if let Some(src) = kit["logo"]["src"].as_str().filter(|s| !s.is_empty()) {
                            if !src.contains("..") && !Path::new(src).is_absolute() {
                                if let Ok(logo) = std::fs::read(base.join(src)) {
                                    entries.push((src.to_string(), logo));
                                }
                            }
                        }
                    }
                    entries.push((theme.to_string(), bytes));
                }
            }
        }
        if let Some(slides) = raw["slides"].as_array() {
            let mut seen_includes = std::collections::BTreeSet::new();
            for slide in slides {
                if let Some(src) = slide.get("include").and_then(Value::as_str) {
                    collect_include_entries(base, src, &mut entries, &mut seen_includes);
                    continue;
                }
                visit_bundle_value(slide, base, &mut entries, &mut seen_includes);
            }
        }
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(&stage)
        .min_depth(1)
        .max_depth(1)
        .sort_by_file_name()
    {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                eprintln!("deck bundle: {}: {e}", stage.display());
                return 2;
            }
        };
        if entry.file_type().is_file() {
            files.push(entry.into_path());
        }
    }
    files.sort();
    for file in files {
        let name = match file.file_name().and_then(|name| name.to_str()) {
            Some(name) => name.to_string(),
            None => {
                eprintln!("deck bundle: {}: non-UTF-8 file name", file.display());
                return 2;
            }
        };
        let mut bytes = match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("deck bundle: {}: {e}", file.display());
                return 2;
            }
        };
        // Rewrite build-time paths so the archive is self-describing once unzipped.
        if name == "manifest.json" || name == "timeline.json" {
            if let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) {
                bundle_paths(&mut value, name == "manifest.json");
                if let Ok(text) = serde_json::to_string_pretty(&value) {
                    bytes = (text
                        + "
")
                    .into_bytes();
                }
            }
        }
        entries.push((name, bytes));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.dedup_by(|a, b| a.0 == b.0);

    if let Some(parent) = zip_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            eprintln!("deck bundle: {}: {e}", parent.display());
            return 2;
        }
    }
    match crate::zip::write_zip(&zip_path, &entries) {
        Ok(_) => {}
        Err(e) => {
            eprintln!("deck bundle: {e}");
            return 2;
        }
    }
    let bytes = std::fs::metadata(&zip_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    if json_out {
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        println!(
            "{}",
            json!({
                "ok": true,
                "zip": zip_path.to_string_lossy(),
                "stage": stage.to_string_lossy(),
                "entries": names,
                "bytes": bytes,
            })
        );
    } else {
        println!(
            "bundled {} file(s) from {} into {} ({} bytes)",
            entries.len(),
            stage.display(),
            zip_path.display(),
            bytes
        );
    }
    0
}

fn collect_include_entries(
    base: &Path,
    src: &str,
    entries: &mut Vec<(String, Vec<u8>)>,
    seen: &mut std::collections::BTreeSet<String>,
) {
    if src.is_empty()
        || src.contains('\\')
        || src.contains("..")
        || Path::new(src).is_absolute()
        || !src.ends_with(".json")
        || !seen.insert(src.to_string())
    {
        return;
    }
    let Ok(bytes) = std::fs::read(base.join(src)) else {
        return;
    };
    entries.push((src.to_string(), bytes.clone()));
    if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
        visit_bundle_value(&value, base, entries, seen);
    }
}

fn visit_bundle_value(
    value: &Value,
    base: &Path,
    entries: &mut Vec<(String, Vec<u8>)>,
    seen: &mut std::collections::BTreeSet<String>,
) {
    if let Some(slides) = value.get("slides").and_then(Value::as_array) {
        for slide in slides {
            if let Some(src) = slide.get("include").and_then(Value::as_str) {
                collect_include_entries(base, src, entries, seen);
            } else {
                visit_bundle_value(slide, base, entries, seen);
            }
        }
    }
    if let Some(items) = value.as_array() {
        for item in items {
            visit_bundle_value(item, base, entries, seen);
        }
    }
    if let Some(src) = value.get("include").and_then(Value::as_str) {
        collect_include_entries(base, src, entries, seen);
    }
    if let Some(asset) = value.get("asset").and_then(Value::as_str) {
        if crate::asset::validate_path(asset).is_ok() {
            if let Ok(bytes) = std::fs::read(base.join(asset)) {
                entries.push((asset.to_string(), bytes));
            }
        }
    }
    if let Some(src) = value
        .get("data")
        .and_then(|data| data.get("src"))
        .and_then(Value::as_str)
    {
        if !src.contains("..") && !Path::new(src).is_absolute() {
            if let Ok(bytes) = std::fs::read(base.join(src)) {
                entries.push((src.to_string(), bytes));
            }
        }
    }
}

pub(crate) fn bundle_paths(value: &mut Value, manifest: bool) {
    fn basename(value: &mut Value) {
        if let Some(text) = value.as_str() {
            if let Some(name) = Path::new(text).file_name().and_then(|name| name.to_str()) {
                *value = json!(name.to_string());
            }
        }
    }
    if let Some(slides) = value.get_mut("slides").and_then(Value::as_array_mut) {
        for slide in slides {
            if let Some(png) = slide.get_mut("png") {
                basename(png);
            }
        }
    }
    for key in ["pdf", "grid", "timeline"] {
        if let Some(slot) = value.get_mut(key) {
            basename(slot);
        }
    }
    if manifest {
        value["source"] = json!("deck.json");
    }
}

pub(crate) fn compare(args: CompareArgs) -> i32 {
    let files = vec![args.a, args.b];
    let json_out = args.json;
    let limit: u8 = args.max_delta.unwrap_or(2);
    let mut decoded = Vec::new();
    for file in &files {
        match crate::asset::decode(Path::new(file)) {
            Ok((width, height, rgba)) => decoded.push((width, height, rgba)),
            Err(e) => {
                eprintln!("deck compare: {e}");
                return 2;
            }
        }
    }
    let (aw, ah, a) = &decoded[0];
    let (bw, bh, b) = &decoded[1];
    if (aw, ah) != (bw, bh) {
        eprintln!("deck compare: {aw}x{ah} vs {bw}x{bh}");
        return 2;
    }
    let stats = match crate::pngdiff::compare_rgba(a, b, *aw, *ah, limit) {
        Ok(stats) => stats,
        Err(e) => {
            eprintln!("deck compare: {e}");
            return 2;
        }
    };
    let max_delta = stats.max_delta;
    let differing = stats.differing;
    let over = stats.over_limit;
    let ok = over == 0;
    if json_out {
        println!(
            "{}",
            json!({
                "ok": ok,
                "a": files[0],
                "b": files[1],
                "width": aw,
                "height": ah,
                "max_delta": max_delta,
                "differing": differing,
                "over_limit": over,
                "limit": limit,
            })
        );
    } else if ok {
        println!(
            "ok: {aw}x{ah}, max channel delta {max_delta}, {differing} pixel(s) differ (limit {limit})"
        );
    } else {
        eprintln!(
            "deck compare: {over} pixel(s) exceed delta {limit} (max {max_delta}) in {aw}x{ah}"
        );
    }
    if ok { 0 } else { 1 }
}

pub(crate) fn release(args: ReleaseArgs) -> i32 {
    let json_out = args.json;
    let out_dir = PathBuf::from(args.out.as_deref().unwrap_or("dist/release"));
    let bin_dir = match args.bin_dir.as_deref() {
        Some(dir) => PathBuf::from(dir),
        None => match std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
        {
            Some(dir) => dir,
            None => {
                eprintln!("deck release: cannot locate the running binary");
                return 2;
            }
        },
    };
    let root = PathBuf::from(args.root.as_deref().unwrap_or("."));

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let binary = exe_name("deck");
    let path = bin_dir.join(binary);
    match std::fs::read(&path) {
        Ok(bytes) => files.push((binary.to_string(), bytes)),
        Err(e) => {
            eprintln!("deck release: {}: {e}", path.display());
            return 2;
        }
    }
    for name in ["deck.schema.json", "README.md"] {
        let path = root.join(name);
        match std::fs::read(&path) {
            Ok(bytes) => files.push((name.to_string(), bytes)),
            Err(e) => {
                eprintln!("deck release: {}: {e}", path.display());
                return 2;
            }
        }
    }
    let skill = root.join("SKILL.md");
    if skill.is_file() {
        match std::fs::read(&skill) {
            Ok(bytes) => files.push(("SKILL.md".to_string(), bytes)),
            Err(e) => {
                eprintln!("deck release: {}: {e}", skill.display());
                return 2;
            }
        }
    }
    for extra in ["LICENSE", "assets/DejaVu-LICENSE.txt"] {
        let path = root.join(extra);
        if path.is_file() {
            match std::fs::read(&path) {
                Ok(bytes) => files.push((extra.to_string(), bytes)),
                Err(e) => {
                    eprintln!("deck release: {}: {e}", path.display());
                    return 2;
                }
            }
        }
    }
    for (dir, prefix, exts) in [
        (root.join("examples"), "examples/", vec!["json"]),
        (
            root.join("examples").join("assets"),
            "examples/assets/",
            Vec::new(),
        ),
        (
            root.join("examples").join("data"),
            "examples/data/",
            Vec::new(),
        ),
        (
            root.join("examples").join("shared"),
            "examples/shared/",
            vec!["json"],
        ),
        (root.join("templates"), "templates/", vec!["json"]),
        (
            root.join("benchmarks"),
            "benchmarks/",
            vec!["md", "json", "csv"],
        ),
    ] {
        if let Err(e) = push_release_dir(&mut files, &dir, prefix, &exts) {
            eprintln!("deck release: {e}");
            return 2;
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut sums = String::new();
    for (name, bytes) in &files {
        sums.push_str(&format!("{}  {name}\n", crate::sha256::hex(bytes)));
    }
    let sums_bytes = sums.into_bytes();

    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        eprintln!("deck release: {}: {e}", out_dir.display());
        return 2;
    }
    for (name, bytes) in &files {
        let path = out_dir.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!("deck release: {}: {e}", parent.display());
                return 2;
            }
        }
        if let Err(e) = std::fs::write(&path, bytes) {
            eprintln!("deck release: {}: {e}", path.display());
            return 2;
        }
    }
    let sums_path = out_dir.join("SHA256SUMS");
    if let Err(e) = std::fs::write(&sums_path, &sums_bytes) {
        eprintln!("deck release: {}: {e}", sums_path.display());
        return 2;
    }
    files.push(("SHA256SUMS".to_string(), sums_bytes));
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let zip_name = format!(
        "rune-decks-{}-{}.zip",
        env!("CARGO_PKG_VERSION"),
        target_triple()
    );
    let zip_path = out_dir.join(&zip_name);
    match crate::zip::write_zip(&zip_path, &files) {
        Ok(_) => {}
        Err(e) => {
            eprintln!("deck release: {e}");
            return 2;
        }
    }
    let bytes = std::fs::metadata(&zip_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let zip_hash = match std::fs::read(&zip_path) {
        Ok(zip_bytes) => crate::sha256::hex(&zip_bytes),
        Err(e) => {
            eprintln!("deck release: {}: {e}", zip_path.display());
            return 2;
        }
    };
    // The release-directory manifest also carries the archive checksum so installers can verify
    // the downloaded ZIP before unpacking it.
    if let Ok(mut outer) = std::fs::read_to_string(&sums_path) {
        outer.push_str(&format!("{zip_hash}  {zip_name}\n"));
        if let Err(e) = std::fs::write(&sums_path, outer) {
            eprintln!("deck release: {}: {e}", sums_path.display());
            return 2;
        }
    }
    if json_out {
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        println!(
            "{}",
            json!({
                "ok": true,
                "dir": out_dir.to_string_lossy(),
                "zip": zip_path.to_string_lossy(),
                "entries": names,
                "bytes": bytes,
                "sha256": zip_hash,
            })
        );
    } else {
        println!(
            "released {} file(s) into {} and {} ({} bytes)",
            files.len(),
            out_dir.display(),
            zip_path.display(),
            bytes
        );
        for (name, bytes) in &files {
            println!("  {:>10}  {name}", bytes.len());
        }
    }
    0
}

fn push_release_dir(
    files: &mut Vec<(String, Vec<u8>)>,
    dir: &Path,
    prefix: &str,
    exts: &[&str],
) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in WalkDir::new(dir)
        .min_depth(1)
        .max_depth(1)
        .sort_by_file_name()
    {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !exts.is_empty()
            && !path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| exts.contains(&ext))
        {
            continue;
        }
        let name = entry
            .file_name()
            .to_str()
            .ok_or_else(|| format!("{}: non-UTF-8 file name", path.display()))?;
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        files.push((format!("{prefix}{name}"), bytes));
    }
    Ok(())
}

pub(crate) fn target_triple() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "windows" => format!("{arch}-pc-windows-msvc"),
        "macos" => format!("{arch}-apple-darwin"),
        _ => format!("{arch}-unknown-linux-gnu"),
    }
}

pub(crate) fn exe_name(stem: &str) -> &'static str {
    match (stem, cfg!(windows)) {
        ("deck", true) => "deck.exe",
        ("deck", false) => "deck",
        _ => unreachable!("the single `deck` executable is the only binary"),
    }
}

pub(crate) fn escape(text: &str) -> String {
    html_escape::encode_double_quoted_attribute(text).into_owned()
}

pub(crate) fn write_html(
    out: &Path,
    deck: &Deck,
    slides: &[Value],
    single_file: bool,
    narration: Option<&Value>,
) -> std::io::Result<()> {
    if single_file {
        return write_html_single(out, deck, slides, narration);
    }
    let title = escape(deck.title);
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>{title}</title><style>\
         body{{background:#0a0b0f;color:#eef0f6;font:16px/1.5 Inter,system-ui,sans-serif;margin:0 auto;max-width:1280px;padding:32px}}\
         h1{{font-size:20px;letter-spacing:.14em;text-transform:uppercase;color:#7c8cff}}\
         section{{margin:48px 0;border-top:1px solid #20242e;padding-top:24px}}\
         h2{{font-size:14px;font-weight:500;color:#9aa2b4}}\
         img{{width:100%;height:auto;border-radius:8px;border:1px solid #20242e}}\
         .notes{{color:#9aa2b4;font-size:14px;border-left:3px solid #7c8cff;padding-left:12px}}\
         </style></head><body><h1>{title}</h1>\n"
    );
    for entry in slides {
        let id = escape(entry["id"].as_str().unwrap_or("slide"));
        let index = entry["index"].as_u64().unwrap_or(0);
        let caption = escape(entry["title"].as_str().unwrap_or(""));
        let png = Path::new(entry["png"].as_str().unwrap_or(""))
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        html.push_str(&format!(
            "<section id=\"{id}\"><h2>{index:02} · {id} · {caption}</h2>\
             <img src=\"{png}\" alt=\"{caption}\">"
        ));
        let notes = entry["notes"].as_str().unwrap_or("");
        if !notes.is_empty() {
            html.push_str(&format!("<p class=\"notes\">{}</p>", escape(notes)));
        }
        html.push_str("</section>\n");
    }
    html.push_str("</body></html>\n");
    std::fs::write(out.join("index.html"), html)
}

pub(crate) fn write_html_single(
    out: &Path,
    deck: &Deck,
    slides: &[Value],
    narration: Option<&Value>,
) -> std::io::Result<()> {
    use base64::Engine as _;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let title = escape(deck.title);
    let narration_slides = narration
        .and_then(|value| value["slides"].as_array())
        .cloned()
        .unwrap_or_default();
    let css = r#"
:root{color-scheme:dark}*{box-sizing:border-box}html,body{margin:0;height:100%}
body{background:#08090c;color:#eef0f6;font:15px/1.5 Inter,system-ui,sans-serif;overflow:hidden}
#stage{display:grid;place-items:center;height:calc(100vh - 48px);padding:18px}
.slide{display:none;width:100%;height:100%;place-items:center;position:relative}
.slide.active{display:grid}
.slide img{max-width:100%;max-height:100%;width:auto;height:auto;border-radius:10px;border:1px solid #20242e;box-shadow:0 18px 60px rgba(0,0,0,.45)}
.slide .notes{position:absolute;left:4%;right:4%;bottom:18px;max-height:32%;overflow:auto;background:rgba(10,11,15,.92);border:1px solid #2a2f3c;border-left:3px solid #7c8cff;border-radius:8px;padding:12px 16px;font-size:14px;color:#c9cfdd;display:none}
.slide.show-notes .notes{display:block}
#hud{position:fixed;left:0;right:0;bottom:0;height:48px;display:flex;align-items:center;justify-content:space-between;padding:0 22px;color:#8d96aa;font-size:13px;background:#0b0d12;border-top:1px solid #1b1f29}
#hud strong{color:#eef0f6;font-variant-numeric:tabular-nums}
#overview{position:fixed;inset:0;background:rgba(5,6,9,.96);z-index:20;padding:32px 5vw;overflow:auto;display:none}
#overview.open{display:block}
#overview h1{font-size:15px;letter-spacing:.16em;text-transform:uppercase;color:#7c8cff;text-align:center;margin:0 0 22px}
#grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:16px;max-width:1400px;margin:0 auto}
#grid button{display:flex;align-items:center;gap:12px;background:#10131a;color:#dfe4f0;border:1px solid #232837;border-radius:12px;padding:10px;text-align:left;cursor:pointer;font:inherit}
#grid button.active{border-color:#7c8cff;box-shadow:0 0 0 1px #7c8cff}
#grid img{width:112px;height:63px;object-fit:cover;border-radius:6px;border:1px solid #232837;background:#000}
#grid span{display:block;font-size:12px;color:#8d96aa;margin-top:2px}
.narration{position:absolute;right:12px;top:12px;opacity:.85}
"#;
    let js = r#"
(function(){
  var slides = Array.prototype.slice.call(document.querySelectorAll('.slide'));
  var overview = document.getElementById('overview');
  var grid = document.getElementById('grid');
  var counter = document.getElementById('counter');
  var idx = 0;
  var overviewOpen = false;
  function show(n){
    idx = (n + slides.length) % slides.length;
    slides.forEach(function(s,k){
      s.classList.toggle('active', k === idx);
      var a = s.querySelector('audio');
      if (a) { if (k === idx) { a.play().catch(function(){}); } else { a.pause(); } }
    });
    counter.textContent = String(idx + 1).padStart(2,'0') + ' / ' + String(slides.length).padStart(2,'0');
    Array.prototype.forEach.call(grid.children, function(b,k){ b.classList.toggle('active', k === idx); });
  }
  function buildOverview(){
    slides.forEach(function(s,k){
      var b = document.createElement('button');
      b.type = 'button';
      b.innerHTML = '<img alt="" src="' + s.querySelector('img').src + '">';
      var wrap = document.createElement('div');
      var title = document.createElement('b');
      title.textContent = String(k+1).padStart(2,'0') + ' · ' + (s.getAttribute('data-title') || '');
      var id = document.createElement('span');
      id.textContent = s.getAttribute('data-id') || '';
      wrap.appendChild(title); wrap.appendChild(id); b.appendChild(wrap);
      b.addEventListener('click', function(){ show(k); toggleOverview(false); });
      grid.appendChild(b);
    });
  }
  function toggleOverview(open){
    overviewOpen = open;
    overview.classList.toggle('open', open);
  }
  buildOverview();
  show(0);
  document.addEventListener('keydown', function(e){
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown' || e.key === 'PageDown' || e.key === ' ' || e.key === 'Enter') { e.preventDefault(); show(idx + 1); }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp' || e.key === 'PageUp' || e.key === 'Backspace') { e.preventDefault(); show(idx - 1); }
    else if (e.key === 'Home') { e.preventDefault(); show(0); }
    else if (e.key === 'End') { e.preventDefault(); show(slides.length - 1); }
    else if (e.key === 'o' || e.key === 'O') { e.preventDefault(); toggleOverview(!overviewOpen); }
    else if (e.key === 'Escape') { toggleOverview(false); }
    else if (e.key === 'n' || e.key === 'N') { e.preventDefault(); slides[idx].classList.toggle('show-notes'); }
    else if (e.key === 'f' || e.key === 'F') { if (document.documentElement.requestFullscreen) { document.documentElement.requestFullscreen().catch(function(){}); } }
  });
})();
"#;
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title}</title><style>{css}</style></head><body>\
         <main id=\"stage\">\n"
    );
    for entry in slides {
        let id = escape(entry["id"].as_str().unwrap_or("slide"));
        let index = entry["index"].as_u64().unwrap_or(0);
        let caption = escape(entry["title"].as_str().unwrap_or(""));
        let notes = entry["notes"].as_str().unwrap_or("");
        let png_path = Path::new(entry["png"].as_str().unwrap_or(""));
        let png_bytes = std::fs::read(png_path)?;
        let png_uri = format!("data:image/png;base64,{}", encode(&png_bytes));
        html.push_str(&format!(
            "<section class=\"slide\" id=\"slide-{id}\" data-id=\"{id}\" data-title=\"{caption}\">\
             <img src=\"{png_uri}\" alt=\"{caption}\">"
        ));
        if let Some(meta) = narration_slides
            .iter()
            .find(|item| item["index"].as_u64() == Some(index))
        {
            if let Some(audio) = meta["audio"].as_str() {
                let audio_path = out.join(audio);
                if let Ok(bytes) = std::fs::read(&audio_path) {
                    html.push_str(&format!(
                        "<audio class=\"narration\" controls preload=\"none\" src=\"data:audio/wav;base64,{}\"></audio>",
                        encode(&bytes)
                    ));
                }
            }
        }
        if !notes.is_empty() {
            html.push_str(&format!("<aside class=\"notes\">{}</aside>", escape(notes)));
        }
        html.push_str("</section>\n");
    }
    html.push_str(&format!(
        "</main><div id=\"overview\"><h1>{title}</h1><div id=\"grid\"></div></div>\
         <div id=\"hud\"><span><strong id=\"counter\">01</strong> · Arrows navigate · O overview · N notes · F fullscreen</span>\
         <span>{title}</span></div><script>{js}</script></body></html>\n"
    ));
    std::fs::write(out.join("index.html"), html)
}

pub(crate) fn hash_slide(value: &Value) -> String {
    // serde_json::Map is a BTreeMap without the preserve_order feature, so object keys are
    // already canonical while array order stays authored order.
    blake3::hash(&serde_json::to_vec(value).expect("slide serializes"))
        .to_hex()
        .to_string()
}

pub(crate) fn png_size(bytes: &[u8]) -> Result<(u32, u32), String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = decoder
        .read_info()
        .map_err(|e| format!("the capture is not a valid PNG: {e}"))?;
    let info = reader.info();
    Ok((info.width, info.height))
}
