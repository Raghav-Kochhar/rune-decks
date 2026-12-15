//! Build, theme matrix, batch, bundle, compare and release commands.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::cli::{BuildArgs, BundleArgs, CompareArgs, ReleaseArgs, backend, fail};
use crate::contract;
use crate::deck::{Deck, RUNE_REV, SCHEMA_VERSION};
use serde_json::{Value, json};
use walkdir::WalkDir;
mod bundle;
mod compare;
mod html;
mod narration;
mod release;

pub(crate) use bundle::bundle;
pub(crate) use compare::compare;
use html::write_html;
use narration::{timeline_entries, write_narration};
pub(crate) use release::release;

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
