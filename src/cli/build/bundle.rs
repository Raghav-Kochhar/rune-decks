use super::*;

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
