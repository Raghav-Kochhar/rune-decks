//! Watch loop that relaunches the app when the deck changes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use crate::cli::PathArgs;
use crate::contract;
use crate::deck::Deck;
pub(crate) fn watch(args: PathArgs) -> i32 {
    let path = PathBuf::from(args.deck);
    if !path.exists() {
        eprintln!("deck watch: {}: no such file", path.display());
        return 2;
    }
    // Refuse to watch a deck that does not parse; a broken save should not spawn a window.
    let deck = match Deck::load(&path) {
        Ok(deck) => deck,
        Err(e) => {
            eprintln!("deck watch: {e}");
            return 2;
        }
    };
    let violations = contract::violations(Box::leak(Box::new(deck)));
    if !violations.is_empty() {
        eprintln!(
            "deck watch: {} content violation(s); fix them first",
            violations.len()
        );
        for violation in &violations {
            eprintln!("  - slide {:02}: {}", violation.slide, violation.message);
        }
        return 1;
    }
    let source = match std::fs::canonicalize(&path) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("deck watch: {}: {e}", path.display());
            return 2;
        }
    };
    let app = match std::env::current_exe() {
        Ok(app) => app,
        Err(e) => {
            eprintln!("deck watch: {e}");
            return 2;
        }
    };
    let mut stamp = mtime(&path);
    let mut child = match spawn_app(&app, &source) {
        Ok(child) => child,
        Err(e) => {
            eprintln!("deck watch: {e}");
            return 2;
        }
    };
    println!(
        "deck watch: {} (pid {}); edit the file to restart",
        path.display(),
        child.id()
    );
    loop {
        std::thread::sleep(Duration::from_millis(250));
        match child.try_wait() {
            Ok(Some(status)) => {
                println!("deck watch: app exited ({}); stopping", status);
                return status.code().unwrap_or(0);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("deck watch: {e}");
                return 2;
            }
        }
        let now = mtime(&path);
        if now != stamp {
            stamp = now;
            match Deck::load(&path) {
                Ok(_) => {
                    let old = child.id();
                    let _ = child.kill();
                    let _ = child.wait();
                    match spawn_app(&app, &source) {
                        Ok(next) => {
                            println!("deck watch: changed; pid {old} -> {}", next.id());
                            child = next;
                        }
                        Err(e) => {
                            eprintln!("deck watch: {e}");
                            return 2;
                        }
                    }
                }
                Err(e) => {
                    eprintln!("deck watch: {e}; keeping the current window");
                }
            }
        }
    }
}

pub(crate) fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
}

pub(crate) fn spawn_app(app: &Path, source: &Path) -> Result<Child, String> {
    Command::new(app)
        .arg("app")
        .env("DECK_FILE", source)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", app.display()))
}
