mod coding;
mod tools;

use anyhow::Result;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tools::call_tool;
use trine_core::{TrineConfig, TrineStore};
use trine_providers::ProviderRouter;

pub async fn run_stdio_server() -> Result<()> {
    let data_dir = TrineConfig::default_data_dir();
    let store = TrineStore::open(&data_dir)?;
    let router = ProviderRouter::new()?;

    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        if let Some(req_id) = id {
            let response = match handle_request(method, params, &store, &router).await {
                Ok(result) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": result
                }),
                Err(err) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {
                        "code": -32000,
                        "message": err.to_string()
                    }
                }),
            };
            let mut out = serde_json::to_string(&response)?;
            out.push('\n');
            stdout.write_all(out.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

async fn handle_request(
    method: &str,
    params: Value,
    store: &TrineStore,
    router: &ProviderRouter,
) -> Result<Value> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "instructions": "Use trine_status for a dry run and trine_dispatch for an authorized change. For discussion only, clarify in the current chat. Pass confirmed acceptance criteria in acceptance_contract, omit workflow to follow the local policy. Pause on waiting_decision. Check files and tests for done_unverified. Never dispatch recursively from a Trine stage.",
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "trine-mcp",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "tools/list" => Ok(json!({
            "tools": [
                {
                    "name": "trine_status",
                    "description": "Preview a dispatch, available workflows, quotas and advisor budget without running any models.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "project_name": { "type": "string", "description":"Project whose past coding combinations to compare." },
                            "file_count": { "type": "integer", "minimum": 0 },
                            "estimated_lines": { "type": "integer", "minimum": 0 },
                            "acceptance_contract": { "type": "string", "maxLength": 2048, "description": "Agreed acceptance criteria, up to 2048 UTF-8 bytes." },
                            "high_risk": { "type": "boolean" },
                            "workflow": { "type": "string", "enum": ["coding", "direct"] },
                            "max_tokens": { "type": "integer", "minimum": 1 }
                        }
                    }
                },
                {
                    "name": "trine_list_satellites",
                    "description": "List all currently orbiting satellites and which local projects they are running on.",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "trine_dispatch",
                    "description": "Delegate one task. Supply size and risk for automatic routing. Surface waiting_decision feedback before proceeding. Check verification status.",
                    "inputSchema": {
                        "type": "object",
                        "required": ["project_name", "goal"],
                        "properties": {
                            "project_name": { "type": "string" },
                            "workspace_path": { "type": "string" },
                            "goal": { "type": "string" },
                            "workflow": { "type": "string", "enum": ["coding", "direct"], "description": "coding runs the configured workflow. direct runs one role. Omit for automatic routing." },
                            "acceptance_contract": { "type": "string", "maxLength": 2048, "description": "Agreed acceptance criteria, up to 2048 UTF-8 bytes." },
                            "high_risk": { "type": "boolean", "description": "Use the full path for high-impact changes even in a single file." },
                            "max_tokens": { "type": "integer", "minimum": 1, "description": "Per-call output ceiling for HTTP models." },
                            "file_count": { "type": "integer", "minimum": 0 },
                            "estimated_lines": { "type": "integer", "minimum": 0 }
                        }
                    }
                },
                {
                    "name": "trine_consult",
                    "description": "Consult the Advisor planet with a <=3KB text brief under the 5h rolling gate ledger.",
                    "inputSchema": {
                        "type": "object",
                        "required": ["project_name", "gate", "brief"],
                        "properties": {
                            "project_name": { "type": "string" },
                            "gate": { "type": "string", "enum": ["visual_or_tone", "major_plan_fork", "rework_arbitration"] },
                            "brief": { "type": "string" },
                            "override_gate": { "type": "boolean", "default": false }
                        }
                    }
                }
            ]
        })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let payload = call_tool(name, args, store, router).await?;
            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": serde_json::to_string(&payload)?
                }]
            }))
        }
        _ => Ok(json!({})),
    }
}
