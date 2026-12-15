//! `deck` is the agent-facing interface: its exit codes and JSON are part of the contract.

use std::process::Command;

use serde_json::{Value, json};

fn deck_path() -> String {
    format!("{}/examples/agent-deck.json", env!("CARGO_MANIFEST_DIR"))
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rune-deck-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn check_and_list_are_machine_readable() {
    let exe = env!("CARGO_BIN_EXE_deck");
    let out = Command::new(exe)
        .args(["check", &deck_path(), "--json"])
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("check JSON");
    assert_eq!(v["ok"], true);
    assert_eq!(v["slides"], 10);

    let out = Command::new(exe)
        .args(["list", &deck_path(), "--json"])
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).expect("list JSON");
    assert_eq!(v["slides"].as_array().unwrap().len(), 10);
    assert_eq!(v["slides"][0]["type"], "cover");
    assert_eq!(v["slides"][0]["id"], "s01");
}

#[test]
fn text_and_fmt_are_machine_friendly() {
    let exe = env!("CARGO_BIN_EXE_deck");
    let out = Command::new(exe)
        .args(["text", &deck_path(), "--json"])
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).expect("text JSON");
    assert!(
        v["slides"][0]["text"]
            .as_str()
            .unwrap()
            .contains("agent wrote")
    );

    let dir = temp_dir("fmt");
    let path = dir.join("deck.json");
    std::fs::write(&path, r#"{"slides":[],"title":"x"}"#).unwrap();
    let check = Command::new(exe)
        .args(["fmt", path.to_str().unwrap(), "--check"])
        .output()
        .expect("spawn deck");
    assert_eq!(check.status.code(), Some(1));
    let write = Command::new(exe)
        .args(["fmt", path.to_str().unwrap()])
        .output()
        .expect("spawn deck");
    assert!(write.status.success());
    let check = Command::new(exe)
        .args(["fmt", path.to_str().unwrap(), "--check"])
        .output()
        .expect("spawn deck");
    assert!(check.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_malformed_deck_exits_two_with_json() {
    let dir = temp_dir("malformed");
    let path = dir.join("broken.json");
    std::fs::write(&path, "{\n  \"slides\": [\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check", path.to_str().unwrap(), "--json"])
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&out.stdout).expect("error JSON");
    assert_eq!(v["ok"], false);
    assert!(
        v["error"].as_str().unwrap().contains("line"),
        "{}",
        v["error"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_content_violation_exits_one_with_the_slide() {
    let dir = temp_dir("overflow");
    let path = dir.join("long.json");
    let long =
        "This title is deliberately far too long to fit the artboard at the deck's type scale";
    let json = format!(
        r#"{{"slides":[{{"type":"cover","kicker":"K","title":["{long}"],"lead":"L","meta":"M"}}]}}"#
    );
    std::fs::write(&path, json).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check", path.to_str().unwrap(), "--json"])
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).expect("violation JSON");
    assert_eq!(v["ok"], false);
    let violations = v["violations"].as_array().unwrap();
    assert!(!violations.is_empty());
    assert_eq!(violations[0]["slide"], 1);
    assert!(
        violations[0]["message"]
            .as_str()
            .unwrap()
            .contains("exceeds")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_adds_the_schema_version() {
    let dir = temp_dir("migrate");
    let path = dir.join("deck.json");
    std::fs::write(
        &path,
        r#"{"slides":[{"type":"stat","value":"1","label":"l","note":"n"}]}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["migrate", path.to_str().unwrap()])
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schema_version\": \"1.0\""), "{text}");
    let check = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["fmt", path.to_str().unwrap(), "--check"])
        .output()
        .expect("spawn deck");
    assert!(check.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn diff_reports_exactly_what_changed() {
    let dir = temp_dir("diff");
    let write = |name: &str, slides: &str| {
        let path = dir.join(name);
        std::fs::write(&path, format!(r#"{{"ok":true,"slides":[{slides}]}}"#)).unwrap();
        path
    };
    let a = write(
        "a.json",
        r#"{"id":"one","type":"cover","blake3":"aaa"},{"id":"two","type":"code","blake3":"bbb"}"#,
    );
    let b = write(
        "b.json",
        r#"{"id":"one","type":"cover","blake3":"aaa"},{"id":"two","type":"code","blake3":"ccc"}"#,
    );
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["diff", a.to_str().unwrap(), b.to_str().unwrap(), "--json"])
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["modified"], serde_json::json!(["two"]));
    assert_eq!(v["added"], serde_json::json!([]));

    let same = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["diff", a.to_str().unwrap(), a.to_str().unwrap(), "--json"])
        .output()
        .expect("spawn deck");
    assert!(same.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn warnings_are_advisory_unless_strict() {
    let dir = temp_dir("warnings");
    let path = dir.join("four-lines.json");
    // Four statement lines fit the frame but are one thought too many: a warning, not a violation.
    std::fs::write(
        &path,
        r#"{"slides":[{"type":"statement","lines":["one","two","three","four"],"note":"n"}]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let soft = Command::new(exe)
        .args(["check", path.to_str().unwrap(), "--json"])
        .output()
        .expect("spawn deck");
    assert!(
        soft.status.success(),
        "warnings must not fail a normal check"
    );
    let v: Value = serde_json::from_slice(&soft.stdout).unwrap();
    assert!(!v["warnings"].as_array().unwrap().is_empty());

    let strict = Command::new(exe)
        .args(["check", path.to_str().unwrap(), "--json", "--strict"])
        .output()
        .expect("spawn deck");
    assert_eq!(strict.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&strict.stdout).unwrap();
    assert_eq!(v["ok"], false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stdin_is_a_deck_source_for_check_and_text() {
    use std::io::Write;
    use std::process::Stdio;

    let deck = r#"{"slides":[{"id":"one","type":"stat","value":"1","label":"l","note":"n"}]}"#;
    let exe = env!("CARGO_BIN_EXE_deck");
    let mut child = Command::new(exe)
        .args(["check", "-", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn deck");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(deck.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["slides"], 1);
    assert_eq!(v["violations"], serde_json::json!([]));

    let mut child = Command::new(exe)
        .args(["text", "-", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn deck");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(deck.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["slides"][0]["id"], "one");
}

#[test]
fn watch_refuses_a_missing_file() {
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["watch", "definitely-not-a-deck.json"])
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no such file"), "{stderr}");
}

#[test]
fn bundle_packs_a_portable_zip() {
    let dir = temp_dir("bundle");
    std::fs::create_dir_all(&dir).unwrap();
    let deck = dir.join("one.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Bundle Test","theme":"dark","slides":[{"type":"cover","kicker":"TEST","title":["One slide"],"lead":"A bundle","meta":"rune-decks"}]}"#,
    )
    .unwrap();
    let zip = dir.join("bundle.zip");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("bundle")
        .arg(&deck)
        .arg("--out")
        .arg(&zip)
        .arg("--json")
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    let names: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "01.png",
            "BLAKE3SUMS",
            "contact-sheet.png",
            "deck.json",
            "deck.pdf",
            "manifest.json",
            "timeline.json"
        ]
    );
    let bytes = std::fs::read(&zip).unwrap();
    assert!(bytes.starts_with(b"PK"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn release_packs_binaries_with_a_checksum_manifest() {
    let dir = temp_dir("release");
    let bin = dir.join("bin");
    let root = dir.join("root");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(root.join("examples")).unwrap();
    let deck_name = if cfg!(windows) { "deck.exe" } else { "deck" };
    std::fs::write(bin.join(deck_name), format!("binary {deck_name}")).unwrap();
    std::fs::write(root.join("deck.schema.json"), "{}").unwrap();
    std::fs::write(root.join("README.md"), "# Readme\n").unwrap();
    std::fs::write(root.join("SKILL.md"), "# Skill\n").unwrap();
    std::fs::write(root.join("examples/one.json"), "{}").unwrap();
    std::fs::create_dir_all(root.join("examples/assets")).unwrap();
    std::fs::write(root.join("examples/assets/tiny.png"), b"png").unwrap();
    std::fs::write(root.join("examples/assets/tone.wav"), b"wav").unwrap();
    std::fs::create_dir_all(root.join("examples/data")).unwrap();
    std::fs::write(root.join("examples/data/rows.csv"), "a,b\n").unwrap();
    std::fs::create_dir_all(root.join("examples/shared")).unwrap();
    std::fs::write(root.join("examples/shared/fragment.json"), "{}").unwrap();
    std::fs::create_dir_all(root.join("templates")).unwrap();
    std::fs::write(root.join("templates/exec.json"), "{}").unwrap();
    std::fs::create_dir_all(root.join("benchmarks")).unwrap();
    std::fs::write(root.join("benchmarks/golden.md"), "# Golden\n").unwrap();

    let out_dir = dir.join("out");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("release")
        .arg("--bin-dir")
        .arg(&bin)
        .arg("--root")
        .arg(&root)
        .arg("--out")
        .arg(&out_dir)
        .arg("--json")
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    let mut names: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    names.sort();
    let deck = if cfg!(windows) { "deck.exe" } else { "deck" };
    let mut expected = vec![
        "README.md",
        "SHA256SUMS",
        "SKILL.md",
        "benchmarks/golden.md",
        "deck.schema.json",
        "examples/assets/tiny.png",
        "examples/assets/tone.wav",
        "examples/data/rows.csv",
        "examples/one.json",
        "examples/shared/fragment.json",
        "templates/exec.json",
    ];
    expected.push(deck);
    expected.sort();
    assert_eq!(names, expected);

    let sums = std::fs::read_to_string(out_dir.join("SHA256SUMS")).unwrap();
    for (name, bytes) in [
        (deck, format!("binary {deck}")),
        ("examples/one.json", "{}".to_string()),
    ] {
        let hash = rune_deck::sha256::hex(bytes.as_bytes());
        assert!(
            sums.lines().any(|line| line == format!("{hash}  {name}")),
            "{name} missing from SHA256SUMS: {sums}"
        );
    }
    let zip = std::fs::read(v["zip"].as_str().unwrap()).unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
    let zip_hash = rune_deck::sha256::hex(&zip);
    assert_eq!(v["sha256"], zip_hash);
    let zip_name = std::path::Path::new(v["zip"].as_str().unwrap())
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        sums.lines()
            .any(|line| line == format!("{zip_hash}  {zip_name}")),
        "archive hash missing from outer SHA256SUMS: {sums}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn compare_reports_pixel_tolerance() {
    let dir = temp_dir("compare");
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, pixels: &[u8]| {
        let path = dir.join(name);
        let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        let mut encoder = png::Encoder::new(file, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        path
    };
    let base = [
        10u8, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
    ];
    let mut slightly = base;
    slightly[0] = 12;
    let mut badly = base;
    badly[0] = 60;
    let a = write("a.png", &base);
    let b = write("b.png", &slightly);
    let c = write("c.png", &badly);

    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("compare")
        .arg(&a)
        .arg(&b)
        .args(["--max-delta", "2", "--json"])
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["max_delta"], 2);
    assert_eq!(v["differing"], 1);

    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("compare")
        .arg(&a)
        .arg(&c)
        .args(["--max-delta", "2", "--json"])
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["over_limit"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bundle_carries_image_assets() {
    let dir = temp_dir("bundle-asset");
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let asset = dir.join("assets/tiny.png");
    let file = std::io::BufWriter::new(std::fs::File::create(&asset).unwrap());
    let mut encoder = png::Encoder::new(file, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ])
        .unwrap();
    writer.finish().unwrap();
    let deck = dir.join("one.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Image Bundle","slides":[{"type":"image","kicker":"K","title":"T","asset":"assets/tiny.png","alt":"A tiny image","note":""}]}"#,
    )
    .unwrap();
    let zip = dir.join("bundle.zip");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("bundle")
        .arg(&deck)
        .arg("--out")
        .arg(&zip)
        .arg("--json")
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    let names: Vec<&str> = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert!(names.contains(&"assets/tiny.png"), "{names:?}");
    assert!(names.contains(&"deck.json"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn patch_replaces_one_slide_atomically() {
    let dir = temp_dir("patch");
    std::fs::create_dir_all(&dir).unwrap();
    let source = format!("{}/examples/agent-deck.json", env!("CARGO_MANIFEST_DIR"));
    let deck = dir.join("deck.json");
    std::fs::copy(&source, &deck).unwrap();
    let original: Value =
        serde_json::from_slice(&std::fs::read(&deck).unwrap()).expect("deck JSON");
    let mut replacement = original["slides"][1].clone();
    replacement["title"] = json!("Patched by an agent");
    let set = dir.join("slide.json");
    std::fs::write(&set, serde_json::to_vec_pretty(&replacement).unwrap()).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("patch")
        .arg(&deck)
        .args(["--slide", "2", "--set"])
        .arg(&set)
        .arg("--json")
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["written"], true);
    assert_eq!(report["slide"], 2);

    let patched: Value =
        serde_json::from_slice(&std::fs::read(&deck).unwrap()).expect("patched JSON");
    assert_eq!(patched["slides"][1]["title"], "Patched by an agent");
    assert_eq!(patched["slides"][0], original["slides"][0]);
    assert_eq!(patched["slides"].as_array().unwrap().len(), 10);

    let fmt = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["fmt", deck.to_str().unwrap(), "--check"])
        .output()
        .unwrap();
    assert_eq!(fmt.status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn patch_refuses_a_broken_slide_without_writing() {
    let dir = temp_dir("patch-bad");
    std::fs::create_dir_all(&dir).unwrap();
    let source = format!("{}/examples/agent-deck.json", env!("CARGO_MANIFEST_DIR"));
    let deck = dir.join("deck.json");
    std::fs::copy(&source, &deck).unwrap();
    let before = std::fs::read(&deck).unwrap();
    let set = dir.join("slide.json");
    std::fs::write(&set, r#"{"type":"cover","kicker":"K","title":["Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua, which is far too wide for the cover title column."],"lead":"L","meta":"M"}"#).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("patch")
        .arg(&deck)
        .args(["--slide", "1", "--set"])
        .arg(&set)
        .arg("--json")
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read(&deck).unwrap(), before);

    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("patch")
        .arg(&deck)
        .args(["--slide", "1", "--set"])
        .arg(&set)
        .arg("--dry-run")
        .arg("--json")
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read(&deck).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_dry_run_reports_the_plan_without_writing() {
    let dir = temp_dir("dry-run");
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["build", &deck_path(), "--dry-run", "--json"])
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["slides"].as_array().unwrap().len(), 10);

    let target = dir.join("out");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["build", &deck_path(), "--dry-run", "--out"])
        .arg(&target)
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    assert!(
        !target.exists(),
        "dry run must not create the output directory"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_size_and_asset_manifest_are_recorded() {
    let dir = temp_dir("build-size");
    std::fs::create_dir_all(&dir).unwrap();
    let deck = dir.join("one.json");
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let asset = dir.join("assets/tiny.png");
    let file = std::io::BufWriter::new(std::fs::File::create(&asset).unwrap());
    let mut encoder = png::Encoder::new(file, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ])
        .unwrap();
    writer.finish().unwrap();
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Sized","slides":[{"type":"image","kicker":"K","title":"T","asset":"assets/tiny.png","alt":"Tiny","note":""}]}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .arg("build")
        .arg(&deck)
        .arg("--out")
        .arg(dir.join("out"))
        .args(["--size", "960x540", "--slide", "1", "--json"])
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["size"], "960x540");
    assert_eq!(v["slides"][0]["width"], 1440);
    assert_eq!(v["slides"][0]["height"], 810);
    assert_eq!(v["assets"][0]["path"], "assets/tiny.png");
    assert_eq!(v["assets"][0]["width"], 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn batch_builds_two_decks_in_parallel() {
    let dir = temp_dir("batch-jobs");
    let decks = dir.join("decks");
    std::fs::create_dir_all(&decks).unwrap();
    for name in ["a", "b"] {
        std::fs::write(
            decks.join(format!("{name}.json")),
            format!(
                r#"{{"version":1,"title":"Deck {name}","slides":[{{"type":"cover","kicker":"K","title":["Deck {name}"],"lead":"L","meta":"M"}}]}}"#
            ),
        )
        .unwrap();
    }
    let out_dir = dir.join("out");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["build", "--batch"])
        .arg(&decks)
        .arg("--out")
        .arg(&out_dir)
        .args(["--jobs", "2", "--json"])
        .output()
        .expect("spawn deck");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["jobs"], 2);
    assert_eq!(v["decks"].as_array().unwrap().len(), 2);
    assert_eq!(v["decks"][0]["ok"], true);
    assert_eq!(v["decks"][1]["ok"], true);
    assert!(out_dir.join("a/01.png").exists());
    assert!(out_dir.join("b/01.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_exports_footnotes_and_superscripts() {
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args([
            "text",
            &format!("{}/examples/paper-deck.json", env!("CARGO_MANIFEST_DIR")),
            "--json",
        ])
        .output()
        .expect("spawn deck");
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let latency = v["slides"]
        .as_array()
        .unwrap()
        .iter()
        .find(|slide| slide["id"] == "latency")
        .expect("latency slide");
    assert_eq!(latency["footnotes"].as_array().unwrap().len(), 1);
    assert!(latency["text"].as_str().unwrap().contains('¹'));
}

#[test]
fn data_binding_resolves_csv_rows_at_load() {
    let dir = temp_dir("data-bind");
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(
        dir.join("data/bench.csv"),
        "quant,vram,tok\nQ4,4.1,84\nQ8,6.2,61\nQ6,5.4,71\n",
    )
    .unwrap();
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Data","slides":[{"id":"t","type":"table","kicker":"K","title":"Top two","note":"","data":{"src":"data/bench.csv","filter":{"field":"vram","op":"lte","value":6.0},"sort":{"by":"tok","order":"desc"},"limit":2,"columns":[{"field":"quant","label":"Quant"},{"field":"tok","label":"Speed","format":"{:.0f} tok/s"}]}}]}"#,
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_deck"))
            .args(args)
            .arg(&deck)
            .output()
            .expect("spawn deck")
    };
    let out = run(&["check", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);

    let out = run(&["text", "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let text = v["slides"][0]["text"].as_str().unwrap();
    assert!(text.contains("Q4 | 84 tok/s"), "{text}");
    assert!(text.contains("Q6 | 71 tok/s"), "{text}");
    assert!(!text.contains("Q8"), "{text}");

    // Editing the CSV changes the resolved slide; formatting stays canonical.
    std::fs::write(
        dir.join("data/bench.csv"),
        "quant,vram,tok\nQ4,4.1,84\nQ8,6.2,61\nQ6,5.4,95\n",
    )
    .unwrap();
    let out = run(&["text", "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        v["slides"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Q6 | 95 tok/s")
    );
    let fmt = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["fmt"])
        .arg(&deck)
        .output()
        .unwrap();
    assert!(
        fmt.status.success(),
        "{}",
        String::from_utf8_lossy(&fmt.stderr)
    );
    let fmt = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["fmt", "--check"])
        .arg(&deck)
        .output()
        .unwrap();
    assert_eq!(
        fmt.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&fmt.stderr)
    );

    // An unknown column is a load error with the slide's pointer.
    let bad = dir.join("bad.json");
    std::fs::write(
        &bad,
        r#"{"version":1,"title":"Data","slides":[{"type":"table","kicker":"K","title":"T","note":"","data":{"src":"data/bench.csv","columns":[{"field":"missing"}]}}]}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check"])
        .arg(&bad)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown field `missing`"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_compiles_markdown_with_mermaid_and_math() {
    let dir = temp_dir("import");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("deck.json");
    let source = format!("{}/examples/sample.md", env!("CARGO_MANIFEST_DIR"));
    let run = |extra_out: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_deck"))
            .args(["import", &source, "--out"])
            .arg(extra_out)
            .args(["--check", "--json"])
            .output()
            .expect("spawn deck")
    };
    let first = run(&out);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let v: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["slides"], 7);
    let second = run(&dir.join("again.json"));
    assert!(second.status.success());
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(dir.join("again.json")).unwrap(),
        "import is deterministic"
    );
    let text = String::from_utf8(std::fs::read_to_string(&out).unwrap().into_bytes()).unwrap();
    assert!(text.contains("\"type\": \"math\""));
    assert!(text.contains("\"type\": \"mermaid\""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_feature_example_decks_pass_check() {
    let root = env!("CARGO_MANIFEST_DIR");
    for (name, slides) in [
        ("charts-deck.json", 6),
        ("brand-deck.json", 5),
        ("diagrams-deck.json", 10),
        ("diff-deck.json", 3),
        ("demo-deck.json", 18),
    ] {
        let path = format!("{root}/examples/{name}");
        let out = Command::new(env!("CARGO_BIN_EXE_deck"))
            .args(["check", &path, "--json"])
            .output()
            .expect("spawn deck");
        assert!(
            out.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: Value = serde_json::from_slice(&out.stdout).expect("check JSON");
        assert_eq!(v["ok"], true, "{name}");
        assert_eq!(v["slides"], slides, "{name}");
    }
    let budgets = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["budgets", "--json"])
        .output()
        .expect("spawn deck");
    assert!(budgets.status.success());
    let v: Value = serde_json::from_slice(&budgets.stdout).unwrap();
    let layouts: Vec<&str> = v["layouts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    for layout in [
        "donut",
        "stacked",
        "area",
        "heatmap",
        "waterfall",
        "mermaid",
    ] {
        assert!(layouts.contains(&layout), "missing layout {layout}");
    }
    let langs: Vec<&str> = v["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    for lang in [
        "c", "cpp", "go", "java", "ruby", "yaml", "markdown", "html", "css",
    ] {
        assert!(langs.contains(&lang), "missing language {lang}");
    }
}

#[test]
fn brand_kit_contrast_failure_is_a_load_error() {
    let dir = temp_dir("brand-contrast");
    std::fs::write(
        dir.join("bad-brand.json"),
        r##"{
  "schema_version": "1.0",
  "name": "bad",
  "extends": "paper",
  "tokens": { "accent": "#F5E1C8" }
}"##,
    )
    .unwrap();
    std::fs::write(
        dir.join("deck.json"),
        r#"{
  "version": 1,
  "title": "Bad Brand",
  "theme": "bad-brand.json",
  "slides": [
    { "type": "cover", "kicker": "K", "title": ["T"], "lead": "L", "meta": "M" }
  ]
}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check", dir.join("deck.json").to_str().unwrap()])
        .output()
        .expect("spawn deck");
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("contrast"), "{err}");
    assert!(err.contains("4.5"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_maps_all_supported_mermaid_types() {
    let dir = temp_dir("import-extra");
    let out = dir.join("deck.json");
    let source = format!("{}/examples/diagrams.md", env!("CARGO_MANIFEST_DIR"));
    let run = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["import", &source, "--out"])
        .arg(&out)
        .args(["--check", "--json"])
        .output()
        .expect("spawn deck");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let types: Vec<&str> = v["slides"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        vec![
            "cover",
            "mermaid",
            "mermaid",
            "statement",
            "mermaid",
            "mermaid",
            "statement",
            "mermaid",
            "mermaid"
        ]
    );
    assert!(
        v["slides"][1]["source"]
            .as_str()
            .unwrap()
            .starts_with("sequenceDiagram")
    );
    assert!(
        v["slides"][2]["source"]
            .as_str()
            .unwrap()
            .starts_with("stateDiagram")
    );
    assert!(
        v["slides"][5]["source"]
            .as_str()
            .unwrap()
            .starts_with("erDiagram")
    );
    assert!(
        v["slides"][7]["source"]
            .as_str()
            .unwrap()
            .starts_with("pie")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rhythm_check_reports_consecutive_and_closing() {
    let dir = temp_dir("rhythm");
    let bad = dir.join("bad.json");
    std::fs::write(
        &bad,
        r#"{"version":1,"title":"Rhythm","slides":[
            {"type":"cover","kicker":"K","title":["T"],"lead":"L","meta":"M"},
            {"type":"bullets","kicker":"K","title":"One","items":[{"term":"a","desc":"b"}]},
            {"type":"bullets","kicker":"K","title":"Two","items":[{"term":"a","desc":"b"}]},
            {"type":"bullets","kicker":"K","title":"Three","items":[{"term":"a","desc":"b"}]}
        ]}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check"])
        .arg(&bad)
        .args(["--rhythm", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    let rhythm = v["rhythm"].as_array().unwrap();
    assert!(
        rhythm.iter().any(
            |f| f["rule_id"] == "rhythm/consecutive_layout" && f["json_pointer"] == "/slides/3"
        ),
        "{rhythm:?}"
    );
    assert!(
        rhythm
            .iter()
            .any(|f| f["rule_id"] == "rhythm/missing_closing"),
        "{rhythm:?}"
    );

    let good = dir.join("good.json");
    std::fs::write(
        &good,
        r#"{"version":1,"title":"Rhythm","slides":[
            {"type":"cover","kicker":"K","title":["T"],"lead":"L","meta":"M"},
            {"type":"bullets","kicker":"K","title":"One","items":[{"term":"a","desc":"b"}]},
            {"type":"quote","kicker":"Q","quote":["Q"],"author":"A","note":""},
            {"type":"end","title":["End"],"lead":"L","url":"u"}
        ]}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check", "--rhythm", "--json"])
        .arg(&good)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vector_pdf_contains_real_text_and_is_deterministic() {
    let dir = temp_dir("vector-pdf");
    let source = dir.join("deck.json");
    std::fs::write(
        &source,
        r#"{"version":1,"title":"Vector PDF","theme":"paper","slides":[
            {"type":"cover","kicker":"VECTOR","title":["Real text,","real paths."],"lead":"Selectable copy in a true vector PDF.","meta":"deck.pdf"}
        ]}"#,
    )
    .unwrap();
    let out_a = dir.join("a");
    let out_b = dir.join("b");
    for out in [&out_a, &out_b] {
        let run = Command::new(env!("CARGO_BIN_EXE_deck"))
            .args(["build"])
            .arg(&source)
            .args(["--out"])
            .arg(out)
            .args(["--pdf", "--pdf-mode", "vector", "--json"])
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let manifest: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(manifest["pdf_mode"], "vector");
    }
    let a = std::fs::read(out_a.join("deck.pdf")).unwrap();
    let b = std::fs::read(out_b.join("deck.pdf")).unwrap();
    assert!(a.starts_with(b"%PDF-"));
    assert_eq!(a, b, "vector PDF bytes are deterministic");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn themes_matrix_builds_one_folder_per_theme() {
    let dir = temp_dir("matrix");
    let source = dir.join("deck.json");
    std::fs::write(
        &source,
        r#"{"version":1,"title":"Matrix","slides":[
            {"type":"cover","kicker":"K","title":["T"],"lead":"L","meta":"M"}
        ]}"#,
    )
    .unwrap();
    let out_dir = dir.join("out");
    let run = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["build"])
        .arg(&source)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--themes", "paper,dark", "--json"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let top: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert!(top["themes"]["paper"].is_object());
    assert!(top["themes"]["dark"].is_object());
    assert!(out_dir.join("paper/manifest.json").exists());
    assert!(out_dir.join("dark/manifest.json").exists());
    let index: Value =
        serde_json::from_str(&std::fs::read_to_string(out_dir.join("manifest.json")).unwrap())
            .unwrap();
    assert_eq!(index["themes"]["paper"]["ok"], true);
    assert_eq!(top["themes"]["paper"]["theme"], "paper");
    assert_eq!(top["themes"]["dark"]["theme"], "dark");
    assert!(
        !top["themes"]["paper"]["manifest"]
            .as_str()
            .unwrap()
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_icon_is_a_content_violation_with_suggestion() {
    let dir = temp_dir("icon");
    let path = dir.join("deck.json");
    std::fs::write(
        &path,
        r#"{"version":1,"title":"Icons","slides":[
            {"type":"kpi_grid","kicker":"K","title":"T","items":[
                {"value":"1","label":"one","delta":"d","icon":"shild-check"},
                {"value":"2","label":"two","delta":"d","icon":"cpu"}
            ],"note":""}
        ]}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["check"])
        .arg(&path)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let violations = v["violations"].as_array().unwrap();
    let first = &violations[0];
    assert_eq!(first["pointer"], "/slides/0/items/0/icon");
    let message = first["message"].as_str().unwrap();
    assert!(message.contains("did you mean `shield-check`"), "{message}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn single_binary_builds_and_runs_app_without_siblings_or_path() {
    let dir = temp_dir("single-binary");
    let isolated = dir.join("isolated");
    std::fs::create_dir_all(&isolated).unwrap();
    let exe_name = if cfg!(windows) { "deck.exe" } else { "deck" };
    let copied = isolated.join(exe_name);
    std::fs::copy(env!("CARGO_BIN_EXE_deck"), &copied).unwrap();
    let empty = dir.join("empty-path");
    std::fs::create_dir_all(&empty).unwrap();
    let deck = dir.join("mini.json");
    std::fs::write(
        &deck,
        r#"{"schema_version":"1.0","title":"Single","slides":[
            {"type":"cover","kicker":"K","title":["One"],"lead":"L","meta":"M"},
            {"type":"end","title":["End"],"lead":"L","url":"u"}
        ]}"#,
    )
    .unwrap();
    let out_dir = dir.join("out");
    let out = Command::new(&copied)
        .env("PATH", &empty)
        .args([
            "build",
            deck.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("spawn isolated deck");
    assert!(
        out.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("manifest JSON");
    assert_eq!(v["ok"], true);
    assert!(out_dir.join("01.png").is_file());
    assert!(out_dir.join("02.png").is_file());

    let scenes = Command::new(&copied)
        .args(["app", "--list-scenes"])
        .env("PATH", &empty)
        .output()
        .expect("spawn app mode");
    assert!(
        scenes.status.success(),
        "{}",
        String::from_utf8_lossy(&scenes.stderr)
    );
    let listed = String::from_utf8_lossy(&scenes.stdout);
    assert!(listed.contains("01-cover"), "{listed}");

    let gate_name = if cfg!(windows) {
        "deck-check.exe"
    } else {
        "deck-check"
    };
    let gate = isolated.join(gate_name);
    std::fs::copy(env!("CARGO_BIN_EXE_deck"), &gate).unwrap();
    let checked = Command::new(&gate)
        .env("DECK_FILE", &deck)
        .output()
        .expect("spawn legacy gate alias");
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let report = String::from_utf8_lossy(&checked.stdout);
    assert!(
        report.contains("deck-check: 2 slides, 0 violations: ok"),
        "{report}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn schema_and_budgets_support_scoped_agent_lookups() {
    let exe = env!("CARGO_BIN_EXE_deck");
    let full = Command::new(exe).arg("schema").output().unwrap();
    assert!(full.status.success());

    let list = Command::new(exe)
        .args(["schema", "--list"])
        .output()
        .unwrap();
    assert!(list.status.success());
    assert!(
        list.stdout.len() * 10 < full.stdout.len(),
        "schema --list should be much smaller than the full schema"
    );
    let index: Value = serde_json::from_slice(&list.stdout).expect("schema index JSON");
    assert_eq!(index["schema_version"], "1.0");
    assert_eq!(
        index["layouts"]["cover"],
        json!(["type", "kicker", "title", "lead", "meta"])
    );
    assert_eq!(index["panes"]["callout"], json!(["type", "title", "body"]));

    let layout = Command::new(exe)
        .args(["schema", "--layout", "code"])
        .output()
        .unwrap();
    assert!(layout.status.success());
    assert!(layout.stdout.len() < full.stdout.len() / 4);
    let schema: Value = serde_json::from_slice(&layout.stdout).unwrap();
    assert_eq!(schema["properties"]["type"]["const"], "code");
    assert!(schema["properties"]["code"].is_object());
    assert!(schema["$defs"].is_object());

    let pane = Command::new(exe)
        .args(["schema", "--pane", "callout"])
        .output()
        .unwrap();
    assert!(pane.status.success());
    let schema: Value = serde_json::from_slice(&pane.stdout).unwrap();
    assert_eq!(schema["properties"]["type"]["const"], "callout");

    let unknown = Command::new(exe)
        .args(["schema", "--layout", "nope"])
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown layout `nope`"));

    let budgets = Command::new(exe)
        .args(["budgets", "--layout", "code", "--json"])
        .output()
        .unwrap();
    assert!(budgets.status.success());
    let budgets: Value = serde_json::from_slice(&budgets.stdout).unwrap();
    assert_eq!(budgets["layouts"], json!(["code"]));

    let bad_budget = Command::new(exe)
        .args(["budgets", "--layout", "nope", "--json"])
        .output()
        .unwrap();
    assert_eq!(bad_budget.status.code(), Some(2));
    let err: Value = serde_json::from_slice(&bad_budget.stdout).unwrap();
    assert_eq!(err["ok"], false);
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("unknown layout `nope`")
    );
}

#[test]
fn v10_cli_contract_fixtures_are_frozen() {
    let exe = env!("CARGO_BIN_EXE_deck");
    let root = env!("CARGO_MANIFEST_DIR");
    let fixture = |name: &str| format!("{root}/tests/fixtures/v1.0/{name}");

    let version = Command::new(exe).arg("--version").output().unwrap();
    assert!(version.status.success());
    let version = String::from_utf8(version.stdout).unwrap();
    let fixture_version = std::fs::read_to_string(fixture("version.txt")).unwrap();
    assert_eq!(version.trim(), fixture_version.trim());
    assert_eq!(version.trim(), "deck 1.0.0");

    let schema = Command::new(exe).arg("schema").output().unwrap();
    assert!(schema.status.success());
    let schema: Value = serde_json::from_slice(&schema.stdout).unwrap();
    let schema_fixture: Value =
        serde_json::from_slice(&std::fs::read(fixture("deck.schema.json")).unwrap()).unwrap();
    assert_eq!(
        schema, schema_fixture,
        "deck schema drifted from tests/fixtures/v1.0/deck.schema.json"
    );

    let budgets = Command::new(exe)
        .args(["budgets", "--json"])
        .output()
        .unwrap();
    assert!(budgets.status.success());
    let budgets: Value = serde_json::from_slice(&budgets.stdout).unwrap();
    let budgets_fixture: Value =
        serde_json::from_slice(&std::fs::read(fixture("budgets.json")).unwrap()).unwrap();
    assert_eq!(
        budgets, budgets_fixture,
        "deck budgets JSON drifted from tests/fixtures/v1.0/budgets.json"
    );
    assert_eq!(budgets["schema_version"], "1.0");

    // Exit-code contract: 0 clean, 1 content violations, 2 malformed/missing.
    let clean = Command::new(exe)
        .args(["check", &deck_path(), "--json"])
        .output()
        .unwrap();
    assert_eq!(clean.status.code(), Some(0));
    let dir = temp_dir("v10-exit");
    let missing = dir.join("missing.json");
    let malformed = Command::new(exe)
        .args(["check", missing.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert_eq!(malformed.status.code(), Some(2));
    let long = dir.join("long.json");
    std::fs::write(
        &long,
        r#"{"schema_version":"1.0","slides":[{"type":"cover","kicker":"K","title":["This title is deliberately far too long to fit the artboard at the deck's type scale"],"lead":"L","meta":"M"}]}"#,
    )
    .unwrap();
    let unlimited = Command::new(exe)
        .args(["check", long.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert_eq!(unlimited.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}
