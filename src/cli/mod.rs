//! `deck`: the agent-facing CLI, parsed with clap and answered in text or JSON.
//! Exit codes are stable: 0 clean, 1 content violations, 2 malformed input.

use std::path::Path;

use crate::deck::Deck;
use clap::{Args, Parser, Subcommand};

pub(crate) mod build;
pub(crate) mod check;
pub(crate) mod import;
pub(crate) mod mcp;
pub(crate) mod watch;

pub(crate) fn load_filtered(
    path: &str,
    include_tags: Option<&str>,
    exclude_tags: Option<&str>,
) -> Result<Deck, String> {
    let include = crate::deck::parse_tag_list(include_tags);
    let exclude = crate::deck::parse_tag_list(exclude_tags);
    if path == "-" {
        use std::io::Read;
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| format!("stdin: {e}"))?;
        Deck::from_text_in_with_options(&text, Path::new("."), None, &include, &exclude)
            .map_err(|e| format!("stdin: {e}"))
    } else {
        Deck::load_with_options(Path::new(path), None, &include, &exclude)
    }
}

pub(crate) fn fail(json_out: bool, message: &str) -> i32 {
    if json_out {
        println!("{}", serde_json::json!({ "ok": false, "error": message }));
    } else {
        eprintln!("deck: {message}");
    }
    2
}

pub(crate) fn backend() -> String {
    if let Ok(value) = std::env::var("RUNE_GPU_BACKEND") {
        if !value.is_empty() {
            return value;
        }
    }
    let base = if cfg!(windows) {
        "windows-d3d12"
    } else if cfg!(target_os = "macos") {
        "macos-metal"
    } else {
        "linux-vulkan"
    };
    match std::env::var("WGPU_ADAPTER_NAME") {
        Ok(adapter) if !adapter.is_empty() => format!("{base} ({adapter})"),
        _ => base.into(),
    }
}

#[derive(Parser)]
#[command(
    name = "deck",
    version,
    about = "agent-first decks",
    arg_required_else_help = true,
    after_help = "Native presenter / Rune tooling: `deck app [FLAGS]` (alias: `deck present`)\n  e.g. DECK_FILE=deck.json deck app --snap out/01.png --settle\n  The same executable also honors argv0 aliases `rune-deck` (presenter) and `deck-check` (CI gate)."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Structure, budgets, layout, warnings and rhythm
    Check(CheckArgs),
    /// Ids, titles, types and reveal states
    List(ListArgs),
    /// Copy and notes, no layout
    Text(ListArgs),
    /// Element tree, rectangles and roles
    Inspect(InspectArgs),
    /// PNGs, PDF, HTML, timeline and narration
    Build(BuildArgs),
    /// Structural and visual differences between decks or manifests
    Diff(DiffArgs),
    /// Canonical field order
    Fmt(FmtArgs),
    /// Replace a slide or apply an RFC 6902 patch atomically
    Patch(PatchArgs),
    /// Rewrite a deck at the current schema version
    Migrate(PathArgs),
    /// The deck JSON Schema (full, `--list`, `--layout NAME`, `--pane NAME`)
    Schema(SchemaArgs),
    /// The layout contract, machine-readable
    Budgets(BudgetsArgs),
    /// Write a starter deck
    Init(InitArgs),
    /// Markdown to typed deck.json
    Import(ImportArgs),
    /// Stdio MCP server for agents
    Mcp,
    /// Restart the app when the deck file changes
    Watch(PathArgs),
    /// Build and pack a portable ZIP
    Bundle(BundleArgs),
    /// Pixel tolerance between two PNGs
    Compare(CompareArgs),
    /// Binaries, schema, examples, checksums and ZIP
    Release(ReleaseArgs),
}

#[derive(Args)]
pub(crate) struct CheckArgs {
    #[arg(value_name = "DECK", allow_hyphen_values = true)]
    pub(crate) deck: String,
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(long)]
    pub(crate) strict: bool,
    #[arg(long)]
    pub(crate) rhythm: bool,
    #[arg(long)]
    pub(crate) include_tags: Option<String>,
    #[arg(long)]
    pub(crate) exclude_tags: Option<String>,
}

#[derive(Args)]
pub(crate) struct ListArgs {
    #[arg(value_name = "DECK", allow_hyphen_values = true)]
    pub(crate) deck: String,
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(long)]
    pub(crate) include_tags: Option<String>,
    #[arg(long)]
    pub(crate) exclude_tags: Option<String>,
}

#[derive(Args)]
pub(crate) struct InspectArgs {
    #[arg(value_name = "DECK", allow_hyphen_values = true)]
    pub(crate) deck: String,
    #[arg(long)]
    pub(crate) slide: Option<usize>,
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(long)]
    pub(crate) include_tags: Option<String>,
    #[arg(long)]
    pub(crate) exclude_tags: Option<String>,
}

#[derive(Args, Clone)]
pub(crate) struct BuildArgs {
    #[arg(value_name = "DECK", allow_hyphen_values = true)]
    pub(crate) deck: Option<String>,
    #[arg(long)]
    pub(crate) batch: Option<String>,
    #[arg(long)]
    pub(crate) out: Option<String>,
    #[arg(long)]
    pub(crate) slide: Option<usize>,
    #[arg(long)]
    pub(crate) reveal: Option<usize>,
    #[arg(long)]
    pub(crate) reveals: bool,
    #[arg(long)]
    pub(crate) html: bool,
    #[arg(long)]
    pub(crate) single_file: bool,
    #[arg(long)]
    pub(crate) timings: bool,
    #[arg(long)]
    pub(crate) goldens: Option<String>,
    #[arg(long)]
    pub(crate) update_goldens: bool,
    #[arg(long)]
    pub(crate) checksums: bool,
    #[arg(long)]
    pub(crate) timeline: bool,
    #[arg(long)]
    pub(crate) pdf: bool,
    #[arg(long)]
    pub(crate) pdf_mode: Option<String>,
    #[arg(long)]
    pub(crate) themes: Option<String>,
    #[arg(long)]
    pub(crate) theme: Option<String>,
    #[arg(long)]
    pub(crate) grid: bool,
    #[arg(long)]
    pub(crate) dry_run: bool,
    #[arg(long)]
    pub(crate) scale: Option<String>,
    #[arg(long)]
    pub(crate) size: Option<String>,
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(long)]
    pub(crate) narrate: bool,
    #[arg(long)]
    pub(crate) tts_cmd: Option<String>,
    #[arg(long)]
    pub(crate) include_tags: Option<String>,
    #[arg(long)]
    pub(crate) exclude_tags: Option<String>,
    #[arg(long)]
    pub(crate) jobs: Option<usize>,
}

#[derive(Args)]
pub(crate) struct DiffArgs {
    pub(crate) a: String,
    pub(crate) b: String,
    #[arg(long)]
    pub(crate) out_diffs: Option<String>,
    #[arg(long)]
    pub(crate) max_changed_slides: Option<usize>,
    #[arg(long)]
    pub(crate) fail_on_visual_change: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args)]
pub(crate) struct FmtArgs {
    #[arg(value_name = "DECK")]
    pub(crate) deck: String,
    #[arg(long)]
    pub(crate) check: bool,
}

#[derive(Args)]
pub(crate) struct PatchArgs {
    #[arg(value_name = "DECK")]
    pub(crate) deck: String,
    #[arg(long)]
    pub(crate) slide: Option<usize>,
    #[arg(long, allow_hyphen_values = true)]
    pub(crate) set: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    pub(crate) patch: Option<String>,
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(long)]
    pub(crate) dry_run: bool,
}

#[derive(Args)]
pub(crate) struct PathArgs {
    #[arg(value_name = "DECK")]
    pub(crate) deck: String,
}

#[derive(Args)]
pub(crate) struct SchemaArgs {
    /// Schema for one layout only
    #[arg(long, conflicts_with_all = ["pane", "list"])]
    pub(crate) layout: Option<String>,
    /// Schema for one pane only
    #[arg(long, conflicts_with_all = ["layout", "list"])]
    pub(crate) pane: Option<String>,
    /// Compact index of layout and pane names with required/optional fields
    #[arg(long, conflicts_with_all = ["layout", "pane"])]
    pub(crate) list: bool,
}

#[derive(Args)]
pub(crate) struct BudgetsArgs {
    #[arg(long)]
    pub(crate) json: bool,
    /// Limit the layouts list to one layout name
    #[arg(long)]
    pub(crate) layout: Option<String>,
}

#[derive(Args)]
pub(crate) struct InitArgs {
    pub(crate) path: Option<String>,
    #[arg(long)]
    pub(crate) out: Option<String>,
    #[arg(long)]
    pub(crate) template: Option<String>,
    #[arg(long)]
    pub(crate) force: bool,
}

#[derive(Args)]
pub(crate) struct ImportArgs {
    #[arg(value_name = "FILE", allow_hyphen_values = true)]
    pub(crate) source: String,
    #[arg(long)]
    pub(crate) out: Option<String>,
    #[arg(long)]
    pub(crate) title: Option<String>,
    #[arg(long)]
    pub(crate) theme: Option<String>,
    #[arg(long)]
    pub(crate) check: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args)]
pub(crate) struct BundleArgs {
    #[arg(value_name = "DECK")]
    pub(crate) deck: String,
    #[arg(long)]
    pub(crate) out: Option<String>,
    #[arg(long)]
    pub(crate) stage: Option<String>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args)]
pub(crate) struct CompareArgs {
    pub(crate) a: String,
    pub(crate) b: String,
    #[arg(long)]
    pub(crate) max_delta: Option<u8>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args)]
pub(crate) struct ReleaseArgs {
    #[arg(long)]
    pub(crate) out: Option<String>,
    #[arg(long)]
    pub(crate) bin_dir: Option<String>,
    #[arg(long)]
    pub(crate) root: Option<String>,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Parse with clap and dispatch typed command structs directly to handlers.
pub fn run() -> i32 {
    crate::use_embedded_fonts();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let code = if err.use_stderr() { 2 } else { 0 };
            let _ = err.print();
            return code;
        }
    };
    match cli.command {
        Commands::Check(a) => check::check(a),
        Commands::List(a) => check::list(a),
        Commands::Text(a) => check::text(a),
        Commands::Inspect(a) => check::inspect(a),
        Commands::Build(a) => build::build(a),
        Commands::Diff(a) => check::diff(a),
        Commands::Fmt(a) => check::format_deck(a),
        Commands::Patch(a) => check::patch(a),
        Commands::Migrate(a) => check::migrate(a),
        Commands::Schema(a) => check::schema(a),
        Commands::Budgets(a) => check::budgets(a),
        Commands::Init(a) => import::init(a),
        Commands::Import(a) => import::import_cmd(a),
        Commands::Mcp => mcp::mcp(),
        Commands::Watch(a) => watch::watch(a),
        Commands::Bundle(a) => build::bundle(a),
        Commands::Compare(a) => build::compare(a),
        Commands::Release(a) => build::release(a),
    }
}
