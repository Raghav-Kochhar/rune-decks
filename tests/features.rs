//! End-to-end checks for the editorial, data, split, variant, narration and diff features.

use std::process::Command;

use serde_json::{Value, json};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rune-deck-features-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn base_fonts(pdf: &[u8]) -> Vec<String> {
    let mut fonts = std::collections::BTreeSet::new();
    let mut offset = 0;
    while let Some(rel) = pdf[offset..].windows(9).position(|w| w == b"/BaseFont") {
        let mut idx = offset + rel + 9;
        while idx < pdf.len() && pdf[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx < pdf.len() && pdf[idx] == b'/' {
            idx += 1;
        }
        let start = idx;
        while idx < pdf.len()
            && !pdf[idx].is_ascii_whitespace()
            && !matches!(pdf[idx], b'/' | b'>' | b'[' | b']' | b'(' | b')')
        {
            idx += 1;
        }
        if idx > start {
            fonts.insert(String::from_utf8_lossy(&pdf[start..idx]).into_owned());
        }
        offset = idx.max(offset + rel + 1);
    }
    fonts.into_iter().collect()
}

#[test]
fn data_assertions_and_freshness_fail_with_rule_ids() {
    let dir = temp_dir("assertions");
    let data_dir = dir.join("data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let csv = data_dir.join("bench.csv");
    std::fs::write(&csv, "quant,tok\nQ4,72\nQ3,68\n").unwrap();
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Assertions","slides":[
            {"type":"table","kicker":"K","title":"T","note":"",
             "data":{"src":"data/bench.csv","sort":{"by":"tok","order":"desc"},"fresh_within_secs":3600,"columns":[{"field":"quant"},{"field":"tok"}]},
             "assert":[{"expr":"rows.len >= 2","message":"need two rows"},{"expr":"rows[0].tok >= 70","message":"throughput dropped"}]}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let good = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stdout)
    );

    std::fs::write(&csv, "quant,tok\nQ4,62\nQ3,68\n").unwrap();
    let bad = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&bad.stdout).unwrap();
    let violation = &v["violations"][0];
    assert_eq!(violation["rule_id"], "data/assertion_failed");
    assert_eq!(violation["pointer"], "/slides/0/assert/1");
    assert_eq!(violation["message"], "throughput dropped");

    let stale_deck = dir.join("stale.json");
    std::fs::write(
        &stale_deck,
        r#"{"version":1,"title":"Stale","slides":[
            {"type":"table","kicker":"K","title":"T","note":"",
             "data":{"src":"data/bench.csv","fresh_within_secs":0,"columns":[{"field":"quant"},{"field":"tok"}]}}
        ]}"#,
    )
    .unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&csv).unwrap();
    file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(120))
        .unwrap();
    let stale = Command::new(exe)
        .args(["check"])
        .arg(&stale_deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(stale.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&stale.stdout).unwrap();
    assert_eq!(v["violations"][0]["rule_id"], "data/stale");
    assert_eq!(v["violations"][0]["pointer"], "/slides/0/data");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn split_layout_checks_and_builds() {
    let dir = temp_dir("split");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Split","slides":[
            {"type":"split","kicker":"ENG","title":"Two panes","ratio":"45:55",
             "left":{"type":"mermaid","source":"flowchart LR\n A --> B"},
             "right":{"type":"code","lang":"rust","filename":"a.rs","code":["fn main() {","    run();","}"]},
             "note":"Side by side."},
            {"type":"split","title":"Data","left":{"type":"bars","items":[{"label":"A","value":2},{"label":"B","value":5}]},"right":{"type":"table","headers":["K","V"],"rows":[["x","1"],["y","2"]]}},
            {"type":"end","title":["Done"],"lead":"l","url":"u"}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let out = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let budgets = Command::new(exe)
        .args(["budgets", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&budgets.stdout).unwrap();
    assert!(v["layouts"].as_array().unwrap().contains(&json!("split")));
    let out_dir = dir.join("build");
    let build = Command::new(exe)
        .args(["build"])
        .arg(&deck)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--slide", "1", "--json"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stdout)
    );
    let manifest: Value = serde_json::from_slice(&build.stdout).unwrap();
    assert_eq!(manifest["slides"][0]["type"], "split");
    assert!(out_dir.join("01.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tag_filters_and_variant_overrides_build_audience_decks() {
    let dir = temp_dir("variants");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Variants","slides":[
            {"type":"cover","kicker":"CORE","title":["Core"],"lead":"L","meta":"M","tags":["core"]},
            {"type":"statement","lines":["Exec summary"],"note":"base","tags":["core"],"variants":{"exec":{"lines":["One exec line"],"note":"short"}}},
            {"type":"bullets","kicker":"K","title":"Deep","items":[{"term":"A","desc":"B"}],"tags":["eng"]},
            {"type":"end","title":["End"],"lead":"L","url":"u","tags":["core"]}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let list = |tags: &str| -> Value {
        let out = Command::new(exe)
            .args(["list"])
            .arg(&deck)
            .args(["--include-tags", tags, "--json"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let exec = list("core,exec");
    assert_eq!(exec["slides"].as_array().unwrap().len(), 3);
    assert_eq!(exec["slides"][1]["title"], "One exec line");
    let eng = list("core,eng");
    assert_eq!(eng["slides"].as_array().unwrap().len(), 4);
    assert_eq!(eng["slides"][1]["title"], "Exec summary");
    let out_dir = dir.join("exec");
    let build = Command::new(exe)
        .args(["build"])
        .arg(&deck)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--include-tags", "core,exec", "--json"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stdout)
    );
    let manifest: Value = serde_json::from_slice(&build.stdout).unwrap();
    assert_eq!(manifest["slides"].as_array().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn visual_diff_gate_reports_changed_slides_and_writes_diff_png() {
    let dir = temp_dir("visdiff");
    let base = r#"{"version":1,"title":"V","theme":"paper","slides":[
        {"type":"cover","kicker":"K","title":["Cover"],"lead":"L","meta":"M"},
        {"type":"statement","lines":["One"],"note":"n"},
        {"type":"end","title":["End"],"lead":"L","url":"u"}
    ]}"#;
    let a = dir.join("a.json");
    let b = dir.join("b.json");
    let dark = dir.join("dark.json");
    std::fs::write(&a, base).unwrap();
    std::fs::write(&b, base.replace("\"One\"", "\"Two\"")).unwrap();
    std::fs::write(&dark, base.replace("\"paper\"", "\"dark\"")).unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let diffs = dir.join("diffs");
    let one = Command::new(exe)
        .args(["diff"])
        .arg(&a)
        .arg(&b)
        .args(["--max-changed-slides", "1", "--out-diffs"])
        .arg(&diffs)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        one.status.success(),
        "{}",
        String::from_utf8_lossy(&one.stdout)
    );
    let v: Value = serde_json::from_slice(&one.stdout).unwrap();
    assert_eq!(v["changed_slides"], json!(["s02"]));
    assert_eq!(v["unchanged"], 2);
    assert_eq!(v["modified"], json!(["s02"]));
    assert!(diffs.join("s02.png").exists());
    let theme = Command::new(exe)
        .args(["diff"])
        .arg(&a)
        .arg(&dark)
        .args(["--max-changed-slides", "1", "--json"])
        .output()
        .unwrap();
    assert_eq!(theme.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&theme.stdout).unwrap();
    assert_eq!(v["changed_slides"].as_array().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn narrate_emits_deterministic_timeline_vtt_and_mux_script() {
    let dir = temp_dir("narrate");
    let script = dir.join("mock_tts.py");
    std::fs::write(
        &script,
        "import sys, struct, wave\nwith wave.open(sys.argv[1], 'wb') as w:\n    w.setnchannels(1); w.setsampwidth(2); w.setframerate(44100)\n    w.writeframes(b''.join(struct.pack('<h', 0) for _ in range(22050)))\n",
    )
    .unwrap();
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Narrated","slides":[
            {"type":"cover","kicker":"K","title":["A"],"lead":"L","meta":"M","notes":"First slide."},
            {"type":"end","title":["End"],"lead":"L","url":"u","notes":"Second slide."}
        ]}"#,
    )
    .unwrap();
    let out_dir = dir.join("out");
    let tts = format!("python {} {{out}}", script.display());
    let exe = env!("CARGO_BIN_EXE_deck");
    let run = || {
        Command::new(exe)
            .args(["build"])
            .arg(&deck)
            .args(["--out"])
            .arg(&out_dir)
            .args(["--narrate", "--tts-cmd", &tts, "--json"])
            .output()
            .unwrap()
    };
    let first = run();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stdout)
    );
    let manifest: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(manifest["narration"]["duration_ms"], 1000);
    let timeline: Value =
        serde_json::from_str(&std::fs::read_to_string(out_dir.join("timeline.json")).unwrap())
            .unwrap();
    assert_eq!(timeline["slides"][0]["duration_ms"], 500);
    assert_eq!(timeline["slides"][1]["start_ms"], 500);
    assert_eq!(timeline["slides"][1]["end_ms"], 1000);
    let vtt = std::fs::read_to_string(out_dir.join("narration.vtt")).unwrap();
    assert!(vtt.starts_with("WEBVTT"));
    assert!(vtt.contains("First slide."));
    assert!(out_dir.join("mux.sh").exists());
    assert!(out_dir.join("narration/01.wav").exists());
    let first_manifest = std::fs::read(out_dir.join("manifest.json")).unwrap();
    let second = run();
    assert!(second.status.success());
    let second_manifest = std::fs::read(out_dir.join("manifest.json")).unwrap();
    assert_eq!(
        first_manifest, second_manifest,
        "narrated builds are deterministic"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn single_file_html_embeds_images_and_navigation() {
    let dir = temp_dir("singlehtml");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Single","slides":[
            {"type":"cover","kicker":"K","title":["A"],"lead":"L","meta":"M","notes":"Speaker note."},
            {"type":"end","title":["End"],"lead":"L","url":"u"}
        ]}"#,
    )
    .unwrap();
    let out_dir = dir.join("out");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["build"])
        .arg(&deck)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--html", "--single-file", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let html = std::fs::read_to_string(out_dir.join("index.html")).unwrap();
    assert!(html.contains("data:image/png;base64,"));
    assert!(!html.contains("src=\"01.png\""));
    assert!(html.contains("ArrowRight"));
    assert!(html.contains("toggleOverview"));
    assert!(html.contains("Speaker note."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn patch_accepts_rfc6902_operations() {
    let dir = temp_dir("patch-json");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"P","slides":[
            {"type":"cover","kicker":"K","title":["A"],"lead":"L","meta":"M"},
            {"type":"end","title":["End"],"lead":"L","url":"u"}
        ]}"#,
    )
    .unwrap();
    let patch = dir.join("change.json");
    std::fs::write(
        &patch,
        r#"[{"op":"replace","path":"/slides/0/title/0","value":"B"}]"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["patch"])
        .arg(&deck)
        .args(["--patch"])
        .arg(&patch)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let v: Value = serde_json::from_slice(&std::fs::read(&deck).unwrap()).unwrap();
    assert_eq!(v["slides"][0]["title"][0], "B");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generated_schema_documents_new_fields() {
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args(["schema"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let schema: Value = serde_json::from_slice(&out.stdout).unwrap();
    let text = schema.to_string();
    for needle in [
        "split",
        "bento",
        "cards",
        "matrix_2x2",
        "callout",
        "fresh_within_secs",
        "assert",
        "tags",
        "variants",
        "style",
        "background",
        "vars",
        "schema_version",
        "dir",
    ] {
        assert!(text.contains(needle), "schema missing {needle}");
    }
    assert!(
        text.contains("\"default\":\"1.0\""),
        "schema version not locked: {text}"
    );
    let on_disk =
        std::fs::read_to_string(format!("{}/deck.schema.json", env!("CARGO_MANIFEST_DIR")))
            .unwrap();
    let disk: Value = serde_json::from_str(&on_disk).unwrap();
    assert_eq!(schema, disk, "deck.schema.json must match generated schema");
}

#[test]
fn golden_benchmark_deck_passes_strict_rhythm_check() {
    let root = env!("CARGO_MANIFEST_DIR");
    let out = Command::new(env!("CARGO_BIN_EXE_deck"))
        .args([
            "check",
            &format!("{root}/benchmarks/golden-deck.json"),
            "--strict",
            "--rhythm",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["slides"], 10);
    assert_eq!(v["rhythm"], json!([]));
}

#[test]
fn variables_includes_style_cascade_and_bento_build() {
    let dir = temp_dir("customize");
    let shared = dir.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(
        shared.join("end.json"),
        r#"{"type":"end","id":"end","title":["{{release}}","shipped."],"lead":"{{org}}","url":"examples/split-deck.json"}"#,
    )
    .unwrap();
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r##"{
          "version":1,
          "title":"{{org}} release",
          "theme":"paper",
          "vars":{"org":"Acme","release":"v2"},
          "style":{"chrome":"minimal","background":{"kind":"dots","opacity":0.1}},
          "slides":[
            {"type":"cover","id":"cover","kicker":"{{org}}","title":["{{release}}","launch"],"lead":"Style test.","meta":"{{slide_count}} slides · {{theme}}"},
            {"type":"stat","id":"hero","style":{"theme":"dark","accent":"#F59E0B","chrome":"none","background":{"kind":"grid"}},"value":"2x","label":"faster","note":""},
            {"type":"bento","id":"overview","kicker":"K","title":"Bento","cols":12,"rows":6,"note":"Cells.",
             "cells":[
               {"col":1,"row":1,"col_span":6,"row_span":3,"pane":{"type":"line","unit":"ms","labels":["a","b"],"series":[{"label":"p50","values":[4,3]}]}},
               {"col":7,"row":1,"col_span":6,"row_span":3,"pane":{"type":"table","headers":["K","V"],"rows":[["a","1"],["b","2"]]}},
               {"col":1,"row":4,"col_span":6,"row_span":3,"pane":{"type":"bullets","items":[{"term":"T","desc":"D"}]}},
               {"col":7,"row":4,"col_span":6,"row_span":3,"pane":{"type":"bars","items":[{"label":"A","value":2},{"label":"B","value":5}]}}
             ]},
            {"include":"shared/end.json"}
          ]
        }"##,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let check = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let v: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(v["slides"], 4);
    assert_eq!(v["violations"], json!([]));

    let text = Command::new(exe)
        .args(["text"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    let outline: Value = serde_json::from_slice(&text.stdout).unwrap();
    assert_eq!(outline["title"], "Acme release");
    assert_eq!(
        outline["slides"][0]["text"],
        "v2 launch
Style test.
4 slides · paper"
    );
    assert_eq!(outline["slides"][3]["type"], "end");
    assert_eq!(
        outline["slides"][3]["text"],
        "v2 shipped.
Acme
examples/split-deck.json"
    );

    let inspect = Command::new(exe)
        .args(["inspect"])
        .arg(&deck)
        .args(["--slide", "2", "--json"])
        .output()
        .unwrap();
    let tree: Value = serde_json::from_slice(&inspect.stdout).unwrap();
    let elements = tree["slides"][0]["elements"].as_array().unwrap();
    let keys: Vec<&str> = elements.iter().filter_map(|e| e["key"].as_str()).collect();
    assert!(keys.contains(&"s1-bg"), "{keys:?}");
    let texts: Vec<&str> = elements.iter().filter_map(|e| e["text"].as_str()).collect();
    assert!(texts.iter().any(|t| *t == "2x"));
    assert!(
        !texts.iter().any(|t| t.contains("02 / 04")),
        "chrome:none must hide the footer counter: {texts:?}"
    );

    let out_dir = dir.join("build");
    let build = Command::new(exe)
        .args(["build"])
        .arg(&deck)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--slide", "3", "--json"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stdout)
    );
    let manifest: Value = serde_json::from_slice(&build.stdout).unwrap();
    assert_eq!(manifest["slides"][0]["type"], "bento");
    assert!(out_dir.join("03.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_variables_includes_styles_and_bento_fail_with_pointers() {
    let dir = temp_dir("customize-errors");
    let exe = env!("CARGO_BIN_EXE_deck");
    let run_check = |name: &str, body: &str| -> (i32, Value) {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let out = Command::new(exe)
            .args(["check"])
            .arg(&path)
            .args(["--json"])
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| json!({"stderr": String::from_utf8_lossy(&out.stderr)}));
        (out.status.code().unwrap_or(-1), value)
    };

    let (code, v) = run_check(
        "var.json",
        r#"{"version":1,"title":"Vars","slides":[{"type":"statement","lines":["{{missing}}"],"note":""}]}"#,
    );
    assert_eq!(code, 2);
    assert!(
        v["error"].as_str().unwrap_or("").contains("undefined"),
        "{v}"
    );

    let (code, v) = run_check(
        "escape.json",
        r#"{"version":1,"title":"Escape","slides":[{"include":"../../../escape.json"}]}"#,
    );
    assert_eq!(code, 2);
    assert!(v["error"].as_str().unwrap_or("").contains(".."), "{v}");

    let shared = dir.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(shared.join("a.json"), r#"[{"include":"shared/b.json"}]"#).unwrap();
    std::fs::write(shared.join("b.json"), r#"[{"include":"shared/a.json"}]"#).unwrap();
    let (code, v) = run_check(
        "cycle.json",
        r#"{"version":1,"title":"Cycle","slides":[{"include":"shared/a.json"}]}"#,
    );
    assert_eq!(code, 2);
    assert!(v["error"].as_str().unwrap_or("").contains("cycle"), "{v}");

    let (code, v) = run_check(
        "contrast.json",
        r##"{"version":1,"title":"Contrast","slides":[{"type":"statement","style":{"theme":"light","accent":"#EEEEEE"},"lines":["Low"],"note":""}]}"##,
    );
    assert_eq!(code, 2);
    assert!(
        v["error"].as_str().unwrap_or("").contains("contrast"),
        "{v}"
    );

    let (code, v) = run_check(
        "bento.json",
        r#"{"version":1,"title":"Bento","slides":[
            {"type":"bento","title":"Overlap","cells":[
                {"col":1,"row":1,"col_span":6,"row_span":3,"pane":{"type":"stat","value":"1","label":"a"}},
                {"col":4,"row":2,"col_span":6,"row_span":3,"pane":{"type":"stat","value":"2","label":"b"}}
            ]}
        ]}"#,
    );
    assert_eq!(code, 2);
    assert!(
        v["error"].as_str().unwrap_or("").contains("overlaps"),
        "{v}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cards_matrix_callout_and_inline_badges_build() {
    let dir = temp_dir("executive");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{
          "version":1,
          "title":"Executive layouts",
          "theme":"paper",
          "slides":[
            {"type":"cover","id":"cover","kicker":"EXEC","title":["Cards","and matrix"],"lead":"L","meta":"M"},
            {"type":"cards","id":"cards","kicker":"WHY","title":"What teams ship","note":"Pillar cards.",
             "items":[
               {"icon":"layout-grid","title":"Typed layouts","body":"One checked contract.","tone":"accent","badge":"Core"},
               {"icon":"palette","title":"Personal themes","body":"Per-slide style overrides.","tone":"good","badge":"Style","featured":true}
             ]},
            {"type":"matrix_2x2","id":"matrix","kicker":"NEXT","title":"Priorities",
             "x_axis":["Low effort","High effort"],"y_axis":["Low impact","High impact"],
             "quadrants":["Quick wins","Big bets","Fill-ins","Avoid"],
             "items":[{"label":"Inline badges","x":0.2,"y":0.8,"tone":"good"},{"label":"RTL packs","x":0.8,"y":0.4}]},
            {"type":"split","id":"callout","title":"Prose and a constraint","ratio":"55:45",
             "left":{"type":"bullets","items":[{"term":"Badge","desc":"[icon:zap] Inline [badge:BETA|accent] markup works in prose."}]},
             "right":{"type":"callout","tone":"good","icon":"shield-check","title":"Pinned Rune rev","body":"Deterministic output."}},
            {"type":"end","id":"end","title":["Done"],"lead":"L","url":"u"}
          ]
        }"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let check = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let v: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(v["slides"], 5);
    let text = Command::new(exe)
        .args(["text"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    let outline: Value = serde_json::from_slice(&text.stdout).unwrap();
    assert_eq!(outline["slides"][1]["type"], "cards");
    assert_eq!(outline["slides"][2]["type"], "matrix_2x2");
    let split_text = outline["slides"][3]["text"].as_str().unwrap();
    assert!(
        split_text.contains("BETA")
            && split_text.contains("Inline")
            && split_text.contains("markup"),
        "{split_text}"
    );
    let out_dir = dir.join("build");
    let build = Command::new(exe)
        .args(["build"])
        .arg(&deck)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stdout)
    );
    let manifest: Value = serde_json::from_slice(&build.stdout).unwrap();
    let types: Vec<&str> = manifest["slides"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["type"].as_str())
        .collect();
    assert!(types.contains(&"cards") && types.contains(&"matrix_2x2") && types.contains(&"split"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_cards_and_matrix_fail_with_pointers() {
    let dir = temp_dir("executive-errors");
    let exe = env!("CARGO_BIN_EXE_deck");
    let run = |name: &str, body: &str| -> (i32, Value) {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let out = Command::new(exe)
            .args(["check"])
            .arg(&path)
            .args(["--json"])
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            serde_json::from_slice(&out.stdout).unwrap_or(json!({})),
        )
    };
    let (code, v) = run(
        "cards.json",
        r#"{"version":1,"title":"Cards","slides":[{"type":"cards","title":"T","items":[{"title":"A","icon":"layaout-grid"},{"title":"B"}]}]}"#,
    );
    assert_eq!(code, 2);
    let err = v["error"].as_str().unwrap_or("");
    assert!(
        err.contains("layaout-grid") && err.contains("layout-grid"),
        "{v}"
    );
    let (code, v) = run(
        "icon.json",
        r#"{"version":1,"title":"Icon","slides":[{"type":"bullets","kicker":"K","title":"T","items":[{"term":"A","desc":"[icon:zapp] nope"}]}]}"#,
    );
    assert_eq!(code, 1);
    let first = &v["violations"][0];
    assert_eq!(first["rule_id"], "content/unknown_icon");
    assert_eq!(first["pointer"], "/slides/0/items/0/desc");
    let message = first["message"].as_str().unwrap_or("");
    assert!(
        message.contains("unknown icon") && message.contains("did you mean `zap`"),
        "{v}"
    );
    assert!(first["hint"].as_str().unwrap_or("").contains("Lucide"));
    let (code, v) = run(
        "matrix.json",
        r#"{"version":1,"title":"Matrix","slides":[{"type":"matrix_2x2","title":"T","x_axis":["L","H"],"y_axis":["L","H"],"quadrants":["A","B","C","D"],"items":[{"label":"X","x":1.2,"y":0.5}]}]}"#,
    );
    assert_eq!(code, 2);
    assert!(
        v["error"]
            .as_str()
            .unwrap_or("")
            .contains("between 0 and 1"),
        "{v}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn transitions_and_reveal_presets_are_deterministic_and_distinct() {
    let dir = temp_dir("motion");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{
          "version":1,
          "title":"Motion",
          "theme":"paper",
          "style":{"transition":"fade","reveal_style":"fade_up"},
          "slides":[
            {"type":"cover","id":"cover","kicker":"MOTION","title":["Fade","and reveal"],"lead":"L","meta":"M"},
            {"type":"bullets","id":"bullets","kicker":"STEPS","title":"Reveal rows","items":[
              {"term":"One","desc":"First."},
              {"term":"Two","desc":"Second."}
            ],"reveal":[1]},
            {"type":"end","id":"end","title":["Done"],"lead":"L","url":"u","style":{"transition":"none"}}
          ]
        }"#,
    )
    .unwrap();
    let deck_exe = env!("CARGO_BIN_EXE_deck");
    for style in ["slide", "fade", "push", "none", "instant", "fade_up"] {
        let key = if matches!(style, "slide" | "fade" | "push" | "none") {
            "transition"
        } else {
            "reveal_style"
        };
        let mut d: Value = serde_json::from_str(&std::fs::read_to_string(&deck).unwrap()).unwrap();
        d["style"][key] = json!(style);
        let candidate = dir.join(format!("{style}.json"));
        std::fs::write(&candidate, serde_json::to_string(&d).unwrap()).unwrap();
        let out = Command::new(deck_exe)
            .args(["check"])
            .arg(&candidate)
            .args(["--json"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{style}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    let script = dir.join("script.json");
    std::fs::write(&script, r#"[{"t":0.10,"type":"key","name":"Right"}]"#).unwrap();
    let app = env!("CARGO_BIN_EXE_deck");
    let run = |name: &str| -> Vec<Vec<u8>> {
        let out = dir.join(name);
        let _ = std::fs::remove_dir_all(&out);
        let child = Command::new(app)
            .args(["app", "--script"])
            .arg(&script)
            .args(["--out"])
            .arg(&out)
            .args([
                "--fps", "60", "--frames", "8", "--size", "640x360", "--scale", "0.25",
            ])
            .env("DECK_FILE", &deck)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        (0..8)
            .map(|i| std::fs::read(out.join(format!("frame_{i:04}.png"))).unwrap())
            .collect()
    };
    let a = run("frames-a");
    let b = run("frames-b");
    assert_eq!(a, b, "scripted playback must be byte-identical across runs");
    assert!(a[0] == a[5], "the cover must stay settled before the key");
    assert!(
        a[6] != a[0] || a[7] != a[0],
        "a fade transition must produce a distinct in-flight frame"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_font_packs_load_and_vector_pdf_parity_holds() {
    let dir = temp_dir("fonts");
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    std::fs::copy(
        format!("{root}/examples/assets/geist.ttf"),
        assets.join("geist.ttf"),
    )
    .unwrap();
    std::fs::copy(
        format!("{root}/examples/assets/geist-mono.ttf"),
        assets.join("geist-mono.ttf"),
    )
    .unwrap();
    let kit = dir.join("kit.json");
    std::fs::write(
        &kit,
        r#"{
          "schema_version":"1.0",
          "name":"geist-kit",
          "extends":"paper",
          "fonts":{"display":"assets/geist.ttf","body":"assets/geist.ttf","mono":"assets/geist-mono.ttf"}
        }"#,
    )
    .unwrap();
    let brand = rune_deck::theme_file::load_brand(&dir, "kit.json").unwrap();
    assert_eq!(brand.fonts.display.unwrap().family, "Geist");
    assert_eq!(brand.fonts.body.unwrap().family, "Geist");
    assert_eq!(brand.fonts.mono.unwrap().family, "Geist Mono");

    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Fonts","theme":"kit.json","slides":[
            {"type":"cover","kicker":"FONTS","title":["Custom","type"],"lead":"Brand fonts.","meta":"M"},
            {"type":"bullets","kicker":"K","title":"Body copy","items":[{"term":"T","desc":"Body text."}]},
            {"type":"end","title":["Done"],"lead":"L","url":"u"}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let check = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );

    // Broken or escaping font paths and corrupt fonts fail closed.
    std::fs::write(assets.join("bad.ttf"), b"not a font").unwrap();
    let mut bad: Value = serde_json::from_str(&std::fs::read_to_string(&kit).unwrap()).unwrap();
    bad["fonts"]["body"] = json!("assets/bad.ttf");
    std::fs::write(&kit, serde_json::to_string(&bad).unwrap()).unwrap();
    let err = rune_deck::theme_file::load_brand(&dir, "kit.json").unwrap_err();
    assert!(err.contains("not a valid TTF/OTF font"), "{err}");
    bad["fonts"]["body"] = json!("../outside.ttf");
    std::fs::write(&kit, serde_json::to_string(&bad).unwrap()).unwrap();
    let err = rune_deck::theme_file::load_brand(&dir, "kit.json").unwrap_err();
    assert!(err.contains("must not contain"), "{err}");

    // Vector PDF parity gate: both the 30-layout customize deck and the brand-font deck
    // compile through pdf_vector.rs to deterministic, selectable-text vector PDFs under 600 KB.
    for name in ["examples/customize-deck.json", "examples/brand-deck.json"] {
        let mut built: Vec<Vec<u8>> = Vec::new();
        for run in ["a", "b"] {
            let out = dir.join(format!("pdf-{}-{run}", name.replace(['/', '.'], "-")));
            let build = Command::new(exe)
                .args(["build"])
                .arg(format!("{root}/{name}"))
                .args(["--out"])
                .arg(&out)
                .args(["--pdf", "--pdf-mode", "vector", "--json"])
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            let manifest: Value = serde_json::from_slice(&build.stdout).unwrap();
            assert_eq!(manifest["pdf_mode"], "vector");
            built.push(std::fs::read(out.join("deck.pdf")).unwrap());
        }
        assert_eq!(
            built[0], built[1],
            "{name}: vector PDF must be byte-identical across runs"
        );
        let pdf = &built[0];
        assert!(pdf.starts_with(b"%PDF-"), "{name}: not a PDF");
        assert!(
            pdf.len() < 600 * 1024,
            "{name}: vector PDF is {} bytes, over the 600 KB budget",
            pdf.len()
        );
        let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
        assert!(
            has(b"/ToUnicode"),
            "{name}: PDF has no selectable-text maps"
        );
        let fonts = base_fonts(pdf);
        if name.ends_with("brand-deck.json") {
            assert!(
                has(b"Geist"),
                "{name}: brand display/body font not embedded"
            );
            assert!(has(b"GeistMono"), "{name}: brand mono font not embedded");
            let geist_subsets = fonts
                .iter()
                .filter(|font| font.contains("Geist-") && !font.contains("Mono"))
                .count();
            assert!(
                geist_subsets >= 2,
                "{name}: variable Geist weights must embed distinct instances, got {fonts:?}"
            );
        } else {
            assert!(
                !has(b"/Subtype/Image"),
                "{name}: layout-only deck unexpectedly rasterized content"
            );
            assert!(
                fonts
                    .iter()
                    .any(|font| font.to_ascii_lowercase().contains("lucide")),
                "{name}: inline [icon:...] Lucide face not embedded, got {fonts:?}"
            );
            assert!(
                fonts.iter().any(|font| font.contains("Inter-SemiBold")),
                "{name}: inline bold/badge weight not embedded, got {fonts:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn included_slide_violations_report_source_and_cramped_bento_rejected() {
    let dir = temp_dir("include-origin");
    let shared = dir.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    let long = "This included title is deliberately far too long to fit the artboard at the deck type scale";
    std::fs::write(
        shared.join("bad.json"),
        format!(r#"[{{"type":"cover","kicker":"K","title":["{long}"],"lead":"L","meta":"M"}}]"#),
    )
    .unwrap();
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Origin","slides":[
            {"type":"statement","lines":["Clean"],"note":""},
            {"include":"shared/bad.json"}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let out = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let violations = v["violations"].as_array().unwrap();
    let violation = violations
        .iter()
        .find(|item| item["slide"] == 2)
        .unwrap_or_else(|| panic!("no slide-2 violation: {v}"));
    assert_eq!(violation["pointer"], "/slides/1/title");
    assert_eq!(violation["source_file"], "shared/bad.json");
    assert_eq!(violation["source_pointer"], "/0");

    let slide =
        format!(r#"{{"type":"cover","kicker":"K","title":["{long}"],"lead":"L","meta":"M"}}"#);
    std::fs::write(shared.join("single.json"), &slide).unwrap();
    std::fs::write(
        shared.join("wrapped.json"),
        format!(r#"{{"slides":[{slide}]}}"#),
    )
    .unwrap();
    let shapes_deck = dir.join("shapes.json");
    std::fs::write(
        &shapes_deck,
        r#"{"version":1,"title":"Shapes","slides":[
            {"type":"statement","lines":["Clean"],"note":""},
            {"include":"shared/single.json"},
            {"include":"shared/wrapped.json"}
        ]}"#,
    )
    .unwrap();
    let out = Command::new(exe)
        .args(["check"])
        .arg(&shapes_deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let violations = v["violations"].as_array().unwrap();
    for (slide_no, file, pointer) in [
        (2, "shared/single.json", ""),
        (3, "shared/wrapped.json", "/slides/0"),
    ] {
        let item = violations
            .iter()
            .find(|item| item["slide"] == slide_no)
            .unwrap_or_else(|| panic!("no slide-{slide_no} violation: {v}"));
        assert_eq!(item["source_file"], file);
        assert_eq!(item["source_pointer"], pointer);
        assert_eq!(item["pointer"], format!("/slides/{}/title", slide_no - 1));
    }

    // Inline markup content violations keep the same source attribution and exact pointer.
    std::fs::write(
        shared.join("markup.json"),
        r#"[{"type":"bullets","kicker":"K","title":"T","items":[{"term":"A","desc":"[icon:zapp] and $\\frac{1}$"}]}]"#,
    )
    .unwrap();
    let markup_deck = dir.join("markup.json");
    std::fs::write(
        &markup_deck,
        r#"{"version":1,"title":"Markup Origin","slides":[{"include":"shared/markup.json"}]}"#,
    )
    .unwrap();
    let out = Command::new(exe)
        .args(["check"])
        .arg(&markup_deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let violations = v["violations"].as_array().unwrap();
    for (rule_id, needle) in [
        ("content/unknown_icon", "unknown icon"),
        ("content/invalid_math", "missing argument"),
    ] {
        let item = violations
            .iter()
            .find(|item| item["rule_id"] == rule_id)
            .unwrap_or_else(|| panic!("missing {rule_id}: {v}"));
        assert_eq!(item["slide"], 1);
        assert_eq!(item["pointer"], "/slides/0/items/0/desc");
        assert_eq!(item["source_file"], "shared/markup.json");
        assert_eq!(item["source_pointer"], "/0");
        assert!(
            item["message"].as_str().unwrap_or("").contains(needle),
            "{item}"
        );
    }

    // Bundle keeps include fragments so an unzipped archive checks cleanly.
    let clean = dir.join("clean-include.json");
    std::fs::write(
        &clean,
        r#"{"version":1,"title":"Bundle Include","slides":[
            {"type":"statement","lines":["Solo"],"note":""},
            {"include":"shared/clean-end.json"}
        ]}"#,
    )
    .unwrap();
    std::fs::write(
        shared.join("clean-end.json"),
        r#"{"type":"end","title":["Done"],"lead":"L","url":"u"}"#,
    )
    .unwrap();
    let bundle = dir.join("bundle.zip");
    let out = Command::new(exe)
        .arg("bundle")
        .arg(&clean)
        .args(["--out"])
        .arg(&bundle)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let entries: Vec<&str> = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_str().unwrap())
        .collect();
    assert!(
        entries.contains(&"shared/clean-end.json"),
        "bundle entries: {entries:?}"
    );
    let unpacked = dir.join("unpacked");
    std::fs::create_dir_all(&unpacked).unwrap();
    let bytes = std::fs::read(&bundle).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let name = file.name().unwrap().into_owned();
        let target = unpacked.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut data).unwrap();
        std::fs::write(target, data).unwrap();
    }
    let out = Command::new(exe)
        .args(["check"])
        .arg(unpacked.join("deck.json"))
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "unpacked bundle check failed: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let cramped = dir.join("cramped.json");
    std::fs::write(
        &cramped,
        r#"{"version":1,"title":"Cramped","slides":[{"type":"bento","title":"Grid","cells":[
            {"col":1,"row":1,"col_span":4,"row_span":2,"pane":{"type":"table","headers":["K","V"],"rows":[["a","1"]]}}
        ]}]}"#,
    )
    .unwrap();
    let out = Command::new(exe)
        .args(["check"])
        .arg(&cramped)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let err = v["error"].as_str().unwrap_or("");
    assert!(err.contains("table pane needs at least 5 columns"), "{v}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rich_inline_markup_vector_pdf_parity_is_deterministic() {
    let dir = temp_dir("rich-pdf");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Rich PDF","theme":"paper","slides":[
            {"type":"bullets","kicker":"RICH","title":"Inline [icon:zap|good] **richness**","items":[
                {"term":"Icon","desc":"[icon:zap|good] Inline [badge:SHIPPED|good] markup works in prose."},
                {"term":"Weight","desc":"This is **bold** and _italic_ and `code` and [a link](https://rune.dev)."}
            ]}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let mut built = Vec::new();
    for run in ["a", "b"] {
        let out = dir.join(run);
        let build = Command::new(exe)
            .args(["build"])
            .arg(&deck)
            .args(["--out"])
            .arg(&out)
            .args(["--pdf", "--pdf-mode", "vector", "--json"])
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        built.push(std::fs::read(out.join("deck.pdf")).unwrap());
    }
    assert_eq!(
        built[0], built[1],
        "rich vector PDF must be byte-identical across runs"
    );
    let pdf = &built[0];
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() < 600 * 1024, "pdf is {} bytes", pdf.len());
    let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"/ToUnicode"), "PDF has no selectable-text maps");
    assert!(!has(b"/Subtype/Image"), "rich layout-only deck rasterized");
    let fonts = base_fonts(pdf);
    for needle in ["lucide", "Inter-SemiBold", "IBMPlexMono", "Inter-Regular"] {
        assert!(
            fonts.iter().any(|font| font.contains(needle)),
            "missing {needle} face in rich PDF, got {fonts:?}"
        );
    }
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.join("a/manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["slides"][0]["title"], "Inline richness");
    let list = Command::new(exe)
        .args(["list"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(list.status.success());
    let listed: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(listed["slides"][0]["title"], "Inline richness");
    let text = Command::new(exe)
        .args(["text"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(text.status.success());
    let copy: Value = serde_json::from_slice(&text.stdout).unwrap();
    let slide_text = copy["slides"][0]["text"].as_str().unwrap();
    assert!(slide_text.starts_with("Inline richness"), "{slide_text}");
    assert!(
        !slide_text.contains("[icon:")
            && !slide_text.contains("[badge:")
            && !slide_text.contains("**")
            && !slide_text
                .chars()
                .any(|ch| ('\u{e000}'..='\u{f8ff}').contains(&ch)),
        "deck text leaked markup or icon glyphs: {slide_text:?}"
    );
    assert!(slide_text.contains("SHIPPED"), "{slide_text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rtl_direction_mirrors_layout_and_vector_pdf_uses_embedded_fallback() {
    let dir = temp_dir("rtl");
    let exe = env!("CARGO_BIN_EXE_deck");
    let rtl = dir.join("rtl.json");
    let ltr = dir.join("ltr.json");
    let slide_override = dir.join("override.json");
    let rtl_body = r#"{"schema_version":"1.0","title":"RTL","theme":"paper","style":{"dir":"rtl"},"slides":[
        {"type":"cover","id":"cover","kicker":"عرض عربي","title":["مرحبا","بالعالم"],"lead":"اتجاه من اليمين إلى اليسار مع English mixed 2026.","meta":"RTL"},
        {"type":"bullets","id":"bullets","kicker":"خطوات","title":"ثلاث خطوات للعرض","items":[
            {"term":"الخطوة الأولى","desc":"نص عربي مع English mixed و [badge:RTL|good] و $E = mc^2$ و `deck -v`."},
            {"term":"الخطوة الثانية","desc":"عناصر تبدأ من اليمين وتنتهي باليسار."}
        ]},
        {"type":"statement","id":"hebrew","style":{"dir":"auto"},"lines":["כותרת בעברית"],"note":"עברית with English."},
        {"type":"end","id":"end","title":["شكراً","لكم"],"lead":"اتجاه تلقائي.","url":"rtl.json"}
    ]}"#;
    std::fs::write(&rtl, rtl_body).unwrap();
    std::fs::write(&ltr, rtl_body.replace(r#""dir":"rtl""#, r#""dir":"ltr""#)).unwrap();
    let override_body = r#"{"schema_version":"1.0","title":"RTL","theme":"paper","slides":[
        {"type":"bullets","id":"bullets","style":{"dir":"rtl"},"kicker":"خطوات","title":"ثلاث خطوات للعرض","items":[
            {"term":"الخطوة الأولى","desc":"نص عربي مع English mixed."}
        ]}
    ]}"#;
    std::fs::write(&slide_override, override_body).unwrap();

    // Strict check accepts RTL copy with the embedded DejaVu Sans fallback and no warnings.
    let check = Command::new(exe)
        .args(["check"])
        .arg(&rtl)
        .args(["--strict", "--json"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let text = Command::new(exe)
        .args(["text"])
        .arg(&rtl)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(text.status.success());
    let copy: Value = serde_json::from_slice(&text.stdout).unwrap();
    let copy_text = copy["slides"][0]["text"].as_str().unwrap();
    assert!(copy_text.contains("مرحبا") && copy_text.contains("بالعالم"));
    assert!(
        copy["slides"][2]["text"]
            .as_str()
            .unwrap()
            .contains("כותרת בעברית")
    );

    let inspect = |path: &std::path::Path| -> Value {
        let out = Command::new(exe)
            .args(["inspect"])
            .arg(path)
            .args(["--json"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let find_x = |v: &Value, slide: usize, needle: &str| -> f32 {
        v["slides"][slide]["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["text"].as_str().is_some_and(|text| text.contains(needle)))
            .unwrap_or_else(|| panic!("missing `{needle}` on slide {slide}: {v}"))["rect"][0]
            .as_f64()
            .unwrap() as f32
    };
    let rtl_i = inspect(&rtl);
    let ltr_i = inspect(&ltr);
    let inspect_copy: String = rtl_i["slides"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|slide| slide["elements"].as_array().unwrap())
        .filter_map(|element| element["text"].as_str())
        .collect();
    assert!(
        !inspect_copy
            .chars()
            .any(|ch| matches!(ch, '\u{2066}'..='\u{2069}')),
        "deck inspect leaked bidi isolate controls: {inspect_copy:?}"
    );
    assert!(inspect_copy.contains("E = mc²") && inspect_copy.contains("deck -v"));
    for (slide, needle) in [(0, "مرحبا"), (1, "الخطوة الأولى"), (1, "01")] {
        let rx = find_x(&rtl_i, slide, needle);
        let lx = find_x(&ltr_i, slide, needle);
        assert!(
            rx > lx + 40.0,
            "RTL `{needle}` should mirror right (rtl x={rx}, ltr x={lx})"
        );
    }
    let override_i = inspect(&slide_override);
    assert!(
        find_x(&override_i, 0, "الخطوة الأولى") > 400.0,
        "per-slide dir override should mirror the bullet row: {override_i}"
    );

    // Vector PDF embeds DejaVu Sans for Arabic/Hebrew, keeps selectable Unicode maps and is
    // byte-identical across repeated exports.
    let mut built = Vec::new();
    for run in ["a", "b"] {
        let out = dir.join(run);
        let build = Command::new(exe)
            .args(["build"])
            .arg(&rtl)
            .args(["--out"])
            .arg(&out)
            .args(["--pdf", "--pdf-mode", "vector", "--json"])
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        built.push(std::fs::read(out.join("deck.pdf")).unwrap());
    }
    assert_eq!(built[0], built[1], "RTL vector PDF must be deterministic");
    let pdf = &built[0];
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() < 600 * 1024, "pdf is {} bytes", pdf.len());
    let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"/ToUnicode"), "RTL PDF has no selectable-text maps");
    assert!(!has(b"/Subtype/Image"), "RTL deck rasterized");
    let fonts = base_fonts(pdf);
    assert!(
        fonts.iter().any(|font| font.contains("DejaVuSans")),
        "RTL fallback face missing from PDF, got {fonts:?}"
    );
    assert!(
        fonts.iter().any(|font| font.contains("STIXTwoMath")),
        "RTL inline math face missing from PDF, got {fonts:?}"
    );
    // Decompress PDF streams and verify the ToUnicode maps carry Arabic and Hebrew code points.
    use std::io::Read;
    let mut cmaps = String::new();
    let mut offset = 0usize;
    while let Some(rel) = pdf[offset..].windows(6).position(|w| w == b"stream") {
        let start = offset + rel + 6;
        let start = if pdf.get(start) == Some(&b'\r') {
            start + 1
        } else {
            start
        };
        let start = if pdf.get(start) == Some(&b'\n') {
            start + 1
        } else {
            start
        };
        let Some(end_rel) = pdf[start..].windows(9).position(|w| w == b"endstream") else {
            break;
        };
        let mut decoder = flate2::read::ZlibDecoder::new(&pdf[start..start + end_rel]);
        let mut decoded = String::new();
        if decoder.read_to_string(&mut decoded).is_ok() && decoded.contains("beginbfchar") {
            cmaps.push_str(&decoded);
        }
        offset = start + end_rel + 9;
    }
    assert!(cmaps.contains("0639"), "Arabic ToUnicode entries missing");
    assert!(cmaps.contains("05DB"), "Hebrew ToUnicode entries missing");
    for mark in ["2066", "2067", "2068", "2069"] {
        assert!(
            !cmaps.contains(mark),
            "ToUnicode leaked bidi isolate control {mark}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn inline_math_renders_in_copy_and_vector_pdf_parity() {
    let dir = temp_dir("inline-math");
    let deck = dir.join("deck.json");
    std::fs::write(
        &deck,
        r#"{"version":1,"title":"Inline Math","theme":"paper","slides":[
            {"type":"bullets","kicker":"MATH","title":"Inline $E = mc^2$ **richness**","items":[
                {"term":"Energy","desc":"The identity $E = mc^2$ and Greek $\\alpha + \\beta$ stay inline."},
                {"term":"Formula","desc":"Attention uses $\\frac{QK^T}{\\sqrt{d_k}}$, $\\mathbb{R}^n$ and $x_i^2$."},
                {"term":"Literal","desc":"Cost \\$5 and keep `$x^2$` literal."}
            ]},
            {"type":"statement","lines":["Math $\\sum_{i=1}^n i$ stays in flow."],"note":"Inline math is copy and vector type."}
        ]}"#,
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let check = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let text = Command::new(exe)
        .args(["text"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert!(text.status.success());
    let copy: Value = serde_json::from_slice(&text.stdout).unwrap();
    let first = copy["slides"][0]["text"].as_str().unwrap();
    for needle in [
        "Inline E = mc² richness",
        "E = mc²",
        "α + β",
        "QKᵀ/√(dₖ)",
        "ℝⁿ",
        "xᵢ²",
        "Cost $5 and keep $x^2$ literal.",
    ] {
        assert!(
            first.contains(needle),
            "deck text missing {needle:?}: {first}"
        );
    }
    let second = copy["slides"][1]["text"].as_str().unwrap();
    assert!(
        second.starts_with("Math ∑ᵢ₌₁ⁿ i stays in flow."),
        "{second}"
    );
    assert!(
        !first.contains("\\frac") && !first.contains("\\alpha") && !second.contains("$\\sum"),
        "deck text leaked TeX source: {first:?} {second:?}"
    );

    let mut built = Vec::new();
    for run in ["a", "b"] {
        let out = dir.join(run);
        let build = Command::new(exe)
            .args(["build"])
            .arg(&deck)
            .args(["--out"])
            .arg(&out)
            .args(["--pdf", "--pdf-mode", "vector", "--checksums", "--json"])
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let sums = std::fs::read_to_string(out.join("BLAKE3SUMS")).unwrap();
        let pdf_hash = sums
            .lines()
            .find_map(|line| line.strip_suffix("  deck.pdf"))
            .unwrap_or_else(|| panic!("BLAKE3SUMS missing deck.pdf: {sums}"));
        assert_eq!(pdf_hash.len(), 64, "{sums}");
        built.push(std::fs::read(out.join("deck.pdf")).unwrap());
    }
    assert_eq!(
        built[0], built[1],
        "inline math vector PDF must be byte-identical across runs"
    );
    let pdf = &built[0];
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() < 600 * 1024, "pdf is {} bytes", pdf.len());
    let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"/ToUnicode"), "PDF has no selectable-text maps");
    assert!(!has(b"/Subtype/Image"), "inline math deck rasterized");
    let fonts = base_fonts(pdf);
    assert!(
        fonts.iter().any(|font| font.contains("STIXTwoMath")),
        "STIX Two Math face missing from inline math PDF, got {fonts:?}"
    );
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.join("a/manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["slides"][0]["title"], "Inline E = mc² richness");

    let bad = dir.join("bad.json");
    std::fs::write(
        &bad,
        r#"{"version":1,"title":"Bad Math","slides":[{"type":"bullets","kicker":"K","title":"T","items":[{"term":"A","desc":"Broken $\\frac{1}$ math."}]}]}"#,
    )
    .unwrap();
    let out = Command::new(exe)
        .args(["check"])
        .arg(&bad)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let violation = &v["violations"][0];
    assert_eq!(violation["slide"], 1);
    assert_eq!(violation["rule_id"], "content/invalid_math");
    assert_eq!(violation["pointer"], "/slides/0/items/0/desc");
    let message = violation["message"].as_str().unwrap_or("");
    assert!(
        message.contains("inline math") && message.contains("missing argument"),
        "{v}"
    );
    assert!(
        violation["hint"]
            .as_str()
            .unwrap_or("")
            .contains("TeX math")
    );
    // Build gates on contract violations and writes nothing.
    let out_dir = dir.join("bad-build");
    let build = Command::new(exe)
        .args(["build"])
        .arg(&bad)
        .args(["--out"])
        .arg(&out_dir)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(build.status.code(), Some(1));
    assert!(!out_dir.join("manifest.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn brand_font_missing_used_glyph_is_a_content_violation() {
    let dir = temp_dir("brand-glyph");
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    std::fs::copy(
        format!("{root}/tests/fixtures/v1.0/geist-no-arrow.ttf"),
        assets.join("geist-no-arrow.ttf"),
    )
    .unwrap();
    let kit = dir.join("kit.json");
    std::fs::write(
        &kit,
        r#"{
          "schema_version":"1.0",
          "name":"narrow-kit",
          "extends":"paper",
          "fonts":{"body":"assets/geist-no-arrow.ttf"}
        }"#,
    )
    .unwrap();
    let deck = dir.join("deck.json");
    let with_arrow = r#"{"schema_version":"1.0","title":"Glyphs","theme":"kit.json","slides":[
        {"type":"cover","kicker":"GLYPHS","title":["Arrow → check"],"lead":"Used glyph.","meta":"M"},
        {"type":"end","title":["Done"],"lead":"L","url":"u"}
    ]}"#;
    std::fs::write(&deck, with_arrow).unwrap();
    let exe = env!("CARGO_BIN_EXE_deck");
    let out = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--json"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(1),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    let violation = v["violations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["rule_id"] == "content/missing_glyph")
        .unwrap_or_else(|| panic!("missing content/missing_glyph violation: {v}"));
    assert_eq!(violation["pointer"], "/slides/0");
    let message = violation["message"].as_str().unwrap();
    assert!(
        message.contains("→") && message.contains("Geist") && message.contains("brand body"),
        "{message}"
    );

    let without_arrow = with_arrow.replace("Arrow → check", "Arrow check");
    std::fs::write(&deck, without_arrow).unwrap();
    let clean = Command::new(exe)
        .args(["check"])
        .arg(&deck)
        .args(["--strict", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        clean.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&clean.stdout),
        String::from_utf8_lossy(&clean.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
