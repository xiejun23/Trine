mod parse;
pub use parse::claude_windows;

use crate::provider::http::api_key;
use anyhow::{ensure, Context, Result};
use chrono::Utc;
use reqwest::{Client, Url};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, env, fs::File, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    task::JoinSet,
    time::timeout,
};
use trine_core::{
    subscriptions::{Pool, Subscriptions, Window},
    ProviderKind, ProviderProfile, TrineConfig, TrineStore,
};

const REFRESH_SECONDS: i64 = 180;
const TIMEOUT: Duration = Duration::from_secs(7);

#[derive(Clone, Copy)]
enum Plan {
    MiniMax,
    Glm,
    Kimi,
}

pub(crate) struct Account {
    plan: Plan,
    pub(crate) host: String,
    pub(crate) token: String,
}

impl Account {
    fn new(base: &str, token: String) -> Option<Self> {
        let url = Url::parse(base).ok()?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || token.trim().is_empty()
        {
            return None;
        }
        let host = url.host_str()?;
        let plan = match host {
            "api.minimaxi.com" | "api.minimax.cn" | "api.minimax.io" => Plan::MiniMax,
            "api.z.ai" | "open.bigmodel.cn" => Plan::Glm,
            "api.kimi.com" | "api.kimi.ai" if url.path().starts_with("/coding") => Plan::Kimi,
            _ => return None,
        };
        Some(Self {
            plan,
            host: host.to_owned(),
            token,
        })
    }

    fn id(&self) -> String {
        let digest = Sha256::digest(self.token.as_bytes());
        format!("{}.{}", self.host, &format!("{digest:x}")[..16])
    }

    fn label(&self) -> &'static str {
        match self.plan {
            Plan::MiniMax => "MiniMax · 通用",
            Plan::Glm => "GLM Coding Plan",
            Plan::Kimi => "Kimi Code",
        }
    }

    pub(crate) fn minimax_base(&self) -> Option<String> {
        matches!(self.plan, Plan::MiniMax).then(|| format!("https://{}/v1", self.host))
    }

    async fn query(self, client: Client) -> Result<Vec<Window>> {
        let path = match self.plan {
            Plan::MiniMax => "/backend/account/token_plan/remains_percent",
            Plan::Glm => "/api/monitor/usage/quota/limit",
            Plan::Kimi => "/coding/v1/usages",
        };
        let req = client.get(format!("https://{}{path}", self.host));
        let req = match self.plan {
            Plan::Glm => req.header("Authorization", self.token),
            _ => req.bearer_auth(self.token),
        };
        let data = req
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await?;
        Ok(match self.plan {
            Plan::MiniMax => parse::minimax(&data),
            Plan::Glm => parse::glm(&data),
            Plan::Kimi => parse::kimi(&data),
        })
    }
}

pub(crate) enum ClaudeSource {
    Native,
    Plan(Account),
}

pub(crate) fn claude_source() -> Option<ClaudeSource> {
    let dir = env::var_os("CLAUDE_CONFIG_DIR")
        .map(Into::into)
        .or_else(|| dirs::home_dir().map(|p| p.join(".claude")))?;
    let settings: Value = std::fs::read(dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let local = |key: &str| settings["env"][key].as_str().map(str::to_owned);
    let from_env = env::var("ANTHROPIC_BASE_URL").ok();
    let Some(base) = from_env
        .as_ref()
        .cloned()
        .or_else(|| local("ANTHROPIC_BASE_URL"))
    else {
        return Some(ClaudeSource::Native);
    };
    if base.trim_end_matches('/') == "https://api.anthropic.com" {
        return Some(ClaudeSource::Native);
    }
    // A base URL override must never pick up a credential configured for another host.
    let token = if from_env.is_some() {
        env::var("ANTHROPIC_AUTH_TOKEN")
            .or_else(|_| env::var("ANTHROPIC_API_KEY"))
            .ok()?
    } else {
        local("ANTHROPIC_AUTH_TOKEN").or_else(|| local("ANTHROPIC_API_KEY"))?
    };
    Some(ClaudeSource::Plan(Account::new(&base, token)?))
}

fn claude_pool(accounts: &mut BTreeMap<String, Account>) -> Option<String> {
    let ClaudeSource::Plan(account) = claude_source()? else {
        return Some("import.claude".into());
    };
    let id = account.id();
    accounts.insert(id.clone(), account);
    Some(id)
}

fn executable(profile: &ProviderProfile) -> Option<&str> {
    let program = profile.cli_command.as_ref()?.first()?;
    Path::new(program).file_stem()?.to_str()
}

pub(crate) fn discovery_enabled() -> bool {
    env::var("TRINE_QUOTA_DISCOVERY")
        .map_or_else(|_| env::var_os("TRINE_HOME").is_none(), |v| v == "1")
}

pub(crate) fn detected_cli(name: &str) -> bool {
    env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|dir| dir.join(name).is_file())
}

async fn agy() -> Result<Value> {
    let out = Command::new("agy")
        .args(["usage", "--json"])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await?;
    ensure!(out.status.success(), "usage unavailable");
    Ok(serde_json::from_slice(&out.stdout)?)
}

pub(crate) async fn codex(method: &str, params: Value) -> Result<Value> {
    let mut child = Command::new("codex")
        .args(["app-server", "--listen", "stdio://"])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().context("stdin")?;
    let mut lines = BufReader::new(child.stdout.take().context("stdout")?).lines();
    let init = r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"trine","title":"Trine","version":"0.1.0"}}}"#;
    let ready = r#"{"method":"initialized"}"#;
    let query = serde_json::json!({"id":2, "method":method, "params":params});
    input
        .write_all(format!("{init}\n{ready}\n{query}\n").as_bytes())
        .await?;
    while let Some(line) = lines.next_line().await? {
        let mut response: Value = serde_json::from_str(&line)?;
        if response["id"] == 2 {
            drop(input);
            let _ = child.kill().await;
            ensure!(response["result"].is_object(), "Codex RPC failed");
            return Ok(response["result"].take());
        }
    }
    anyhow::bail!("Codex RPC unavailable")
}

fn record(
    book: &mut Subscriptions,
    previous: &Subscriptions,
    id: &str,
    label: &str,
    windows: Vec<Window>,
) {
    let pool = if windows.is_empty() {
        let mut last = previous.pools.get(id).cloned().unwrap_or_default();
        last.label = label.to_owned();
        last.error = Some("额度读取失败，请检查登录状态与套餐权限".into());
        last
    } else {
        Pool {
            label: label.to_owned(),
            windows,
            synced_at: Some(Utc::now()),
            error: None,
        }
    };
    book.pools.insert(id.to_owned(), pool);
}

fn cli_binding(profile: &ProviderProfile, claude: Option<&str>) -> Option<String> {
    let model = profile.model.to_ascii_lowercase();
    let key = match executable(profile)? {
        "codex" => "codex",
        "claude" => claude?,
        "agy" if model.contains("gemini") => "agy.gemini",
        "agy" if model.contains("claude") || model.contains("gpt") => "agy.3p",
        _ => return None,
    };
    Some(key.into())
}

/// Draft models have no persisted subscription binding until the next sync.
pub fn preview_pool(config: &TrineConfig, profile: &ProviderProfile) -> Option<String> {
    if profile.kind == ProviderKind::CliSubprocess {
        return cli_binding(profile, None);
    }
    Account::new(profile.base_url.as_deref()?, api_key(config, profile)?)
        .map(|account| account.id())
}

/// A short-lived file lock coalesces discovery across the server and independent IDEs.
pub async fn refresh(store: &TrineStore, config: &TrineConfig, force: bool) -> Result<()> {
    let lock = File::options()
        .create(true)
        .append(true)
        .open(store.data_dir().join("subscriptions.lock"))?;
    match lock.try_lock() {
        Ok(()) => (),
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(err) => return Err(err.into()),
    }
    let previous = store.subscriptions()?;
    let now = Utc::now();
    let recent = previous
        .checked_at
        .is_some_and(|at| (0..REFRESH_SECONDS).contains(&(now - at).num_seconds()));
    let discover = discovery_enabled();
    let mut accounts = BTreeMap::new();
    let mut book = Subscriptions::default();
    let claude = discover.then(|| claude_pool(&mut accounts)).flatten();
    for profile in config.providers.iter().filter(|p| p.enabled) {
        if profile.kind == ProviderKind::CliSubprocess {
            if discover {
                if let Some(id) = cli_binding(profile, claude.as_deref()) {
                    book.bindings.insert(profile.id.clone(), id);
                }
            }
        } else if let Some(account) = profile
            .base_url
            .as_deref()
            .and_then(|base| Account::new(base, api_key(config, profile)?))
        {
            let id = account.id();
            book.bindings.insert(profile.id.clone(), id.clone());
            accounts.insert(id, account);
        }
    }
    let crossed_reset = previous.pools.values().any(|p| {
        p.windows.iter().any(|w| {
            w.resets_at
                .is_some_and(|t| Some(t) > previous.checked_at && t <= now)
        })
    });
    if !force
        && recent
        && !crossed_reset
        && book.bindings == previous.bindings
        && accounts.keys().all(|key| previous.pools.contains_key(key))
    {
        return Ok(());
    }
    let mut jobs = JoinSet::new();
    if discover && detected_cli("agy") {
        jobs.spawn(async {
            let data = timeout(TIMEOUT, agy())
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            vec![
                (
                    "agy.gemini".into(),
                    "Antigravity · Gemini",
                    parse::agy(&data, "gemini-"),
                ),
                (
                    "agy.3p".into(),
                    "Antigravity · Claude / GPT",
                    parse::agy(&data, "3p-"),
                ),
            ]
        });
    }
    if discover && detected_cli("codex") {
        jobs.spawn(async {
            let data = timeout(
                TIMEOUT,
                codex(
                    "account/rateLimits/read",
                    serde_json::json!({"excludeResetCreditDetails":true}),
                ),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
            vec![("codex".into(), "Codex", parse::codex(&data))]
        });
    }
    if !accounts.is_empty() {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()?;
        for (id, account) in accounts {
            let client = client.clone();
            jobs.spawn(async move {
                let label = account.label();
                vec![(id, label, account.query(client).await.unwrap_or_default())]
            });
        }
    }
    while let Some(result) = jobs.join_next().await {
        for (id, label, windows) in result? {
            record(&mut book, &previous, &id, label, windows);
        }
    }
    book.checked_at = Some(Utc::now());
    let mut counts = BTreeMap::new();
    for pool in book.pools.values() {
        *counts.entry(pool.label.clone()).or_insert(0) += 1;
    }
    for (id, pool) in &mut book.pools {
        if counts[&pool.label] > 1 {
            if let Some(p) = config
                .providers
                .iter()
                .find(|p| book.bindings.get(&p.id) == Some(id))
            {
                pool.label = format!("{} · {}", pool.label, p.label);
            }
        }
    }
    store.save_subscriptions(book)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_are_scoped_to_https_hosts_and_credentials() {
        let account = |base: &str, token: &str| Account::new(base, token.into()).map(|a| a.id());
        let id = account("https://api.minimax.cn/anthropic", "a");
        assert!(id.is_some());
        assert_eq!(id, account("https://api.minimax.cn/v1", "a"));
        assert_ne!(id, account("https://api.minimax.cn/v1", "b"));
        for url in [
            "http://api.minimax.cn",
            "https://api.minimax.cn.other.com",
            "https://api.minimax.cn:8000",
            "https://api.kimi.com/v1",
            "https://api.anthropic.com/v1",
        ] {
            assert!(account(url, "a").is_none());
        }
    }

    #[test]
    fn failed_sync_does_not_extend_cached_quota() {
        let mut original = Subscriptions::default();
        let windows = parse::glm(&serde_json::json!({"data":{"limits":[
            {"type":"TOKENS_LIMIT","percentage":100}
        ]}}));
        record(
            &mut original,
            &Subscriptions::default(),
            "plan",
            "Plan",
            windows,
        );
        let mut retry = Subscriptions::default();
        record(&mut retry, &original, "plan", "Plan", vec![]);
        let cached = &retry.pools["plan"];
        assert!(cached.error.is_some());
        assert_eq!(cached.synced_at, original.pools["plan"].synced_at);
        assert_eq!(
            cached
                .limiting_window(Utc::now(), "model")
                .unwrap()
                .remaining_pct,
            Some(0.0)
        );
        assert!(!cached.fresh(Utc::now() + chrono::Duration::minutes(10)));
    }
}
