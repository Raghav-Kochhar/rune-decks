//! MCP stdio server.

use std::process::Command;

use serde_json::{Value, json};
pub(crate) fn mcp() -> i32 {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let method = request["method"].as_str().unwrap_or("");
        let response = match method {
            "initialize" => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "rune-deck", "version": env!("CARGO_PKG_VERSION") }
                }
            })),
            "notifications/initialized" | "notifications/cancelled" => None,
            "tools/list" => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": [
                    {
                        "name": "deck_check",
                        "description": "Validate a deck.json against structure, budgets, layout and content warnings.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "path": { "type": "string" } },
                            "required": ["path"]
                        }
                    },
                    {
                        "name": "deck_list",
                        "description": "List slides with stable ids, layout types and reveal state counts.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "path": { "type": "string" } },
                            "required": ["path"]
                        }
                    },
                    {
                        "name": "deck_text",
                        "description": "Return every slide's copy and speaker notes without layout.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "path": { "type": "string" } },
                            "required": ["path"]
                        }
                    },
                    {
                        "name": "deck_build",
                        "description": "Check, then render every slide to PNG and write manifest.json.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "out": { "type": "string" }
                            },
                            "required": ["path"]
                        }
                    },
                    {
                        "name": "deck_inspect",
                        "description": "Element tree with rectangles, roles and text for each slide.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "slide": { "type": "integer", "minimum": 1 }
                            },
                            "required": ["path"]
                        }
                    }
                ] }
            })),
            "tools/call" => Some(call_mcp_tool(&id, &request["params"])),
            other => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {other}") }
            })),
        };
        if let Some(response) = response {
            if writeln!(stdout, "{response}").is_err() {
                break;
            }
            let _ = stdout.flush();
        }
    }
    0
}

pub(crate) fn call_mcp_tool(id: &Value, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let arguments = &params["arguments"];
    let path = arguments["path"].as_str().unwrap_or("");
    let exe = std::env::current_exe();
    let mut command = match &exe {
        Ok(exe) => Command::new(exe),
        Err(e) => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32603, "message": e.to_string() }
            });
        }
    };
    let mut args: Vec<String> = Vec::new();
    match name {
        "deck_check" => args.extend(["check".into(), path.into(), "--json".into()]),
        "deck_list" => args.extend(["list".into(), path.into(), "--json".into()]),
        "deck_text" => args.extend(["text".into(), path.into(), "--json".into()]),
        "deck_build" => {
            args.extend(["build".into(), path.into(), "--json".into()]);
            if let Some(out) = arguments["out"].as_str() {
                args.extend(["--out".into(), out.into()]);
            }
        }
        "deck_inspect" => {
            args.extend(["inspect".into(), path.into(), "--json".into()]);
            if let Some(slide) = arguments["slide"].as_u64() {
                args.extend(["--slide".into(), slide.to_string()]);
            }
        }
        other => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": format!("unknown tool: {other}") }],
                    "isError": true
                }
            });
        }
    }
    match command.args(&args).output() {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            let detail = String::from_utf8_lossy(&output.stderr).to_string();
            let body = if text.trim().is_empty() { detail } else { text };
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": body }],
                    "isError": !output.status.success()
                }
            })
        }
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32603, "message": e.to_string() }
        }),
    }
}
