use chrono::Utc;
use serde_json::{json, Value};
use trine_core::subscriptions::{Pool, Window};
use trine_core::{evaluate_routing, TrineConfig, TrineStore};
use trine_providers::subscriptions;
use trine_providers::{live_snapshot, scan_local_satellites};

fn cmd_exists(bin: &str) -> bool {
    std::process::Command::new("which")
        .arg(bin)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn run_probe() -> anyhow::Result<()> {
    let data_dir = TrineConfig::default_data_dir();
    let store = TrineStore::open(&data_dir)?;
    let cfg = store.load_config()?;
    let sats = scan_local_satellites(&cfg);

    let probe = json!({
        "data_dir": data_dir.to_string_lossy(),
        "cli_tools": {
            "codex": cmd_exists("codex"),
            "agy": cmd_exists("agy"),
            "claude": cmd_exists("claude"),
        },
        "env_api_keys": {
            "OPENAI_API_KEY": std::env::var("OPENAI_API_KEY").is_ok(),
            "ANTHROPIC_API_KEY": std::env::var("ANTHROPIC_API_KEY").is_ok(),
            "GEMINI_API_KEY": std::env::var("GEMINI_API_KEY").is_ok(),
            "DEEPSEEK_API_KEY": std::env::var("DEEPSEEK_API_KEY").is_ok(),
        },
        "configured_providers": cfg.providers.len(),
        "detected_local_satellites": sats.len(),
    });
    println!("{}", serde_json::to_string_pretty(&probe)?);
    Ok(())
}

pub fn import_usage(source: Option<&String>, claude: bool) -> anyhow::Result<()> {
    let data: Value = serde_json::from_reader(std::io::stdin().lock())?;
    let (id, label, windows) = if claude {
        let windows = subscriptions::claude_windows(&data);
        if windows.is_empty() {
            return Ok(());
        }
        ("claude", "Claude Code", windows)
    } else {
        let id = source.ok_or_else(|| anyhow::anyhow!("Usage: trine quota-import <pool>"))?;
        anyhow::ensure!(id != "claude", "Reserved pool name");
        let windows: Vec<Window> = serde_json::from_value(data["windows"].clone())?;
        (id.as_str(), data["label"].as_str().unwrap_or(id), windows)
    };
    let store = TrineStore::open(&TrineConfig::default_data_dir())?;
    store.import_pool(
        id,
        Pool {
            label: label.into(),
            windows,
            synced_at: Some(Utc::now()),
            error: None,
        },
    )
}

pub async fn run_status() -> anyhow::Result<()> {
    let data_dir = TrineConfig::default_data_dir();
    let store = TrineStore::open(&data_dir)?;
    let cfg = store.load_config()?;
    subscriptions::refresh(&store, &cfg, false).await?;
    let snap = live_snapshot(&store, &cfg)?;
    let routing = evaluate_routing(&snap.quotas, &snap.gates, &cfg, Utc::now(), 2, 60);
    let out = json!({
        "routing": routing,
        "cost": snap.cost,
        "quotas": snap.quotas,
        "subscriptions":store.subscriptions()?,
        "history":store.recent_selections(&cfg)?,
        "bindings": cfg.bindings,
        "active_satellites": snap.satellites,
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
