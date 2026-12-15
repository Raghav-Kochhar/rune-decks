use super::*;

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
    for extra in [
        "LICENSE",
        "assets/README.md",
        "assets/DejaVu-LICENSE.txt",
        "assets/Inter-LICENSE.txt",
        "assets/IBMPlexMono-LICENSE.txt",
    ] {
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
