use super::*;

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
