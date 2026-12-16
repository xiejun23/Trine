//! Discover connections locally. Only IDs from a returned catalog can become new profiles.
use crate::{
    provider::http::{api_base, api_key},
    subscriptions::{claude_source, codex, detected_cli, discovery_enabled, ClaudeSource},
};
use anyhow::{bail, ensure, Context, Result};
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    process::Stdio,
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::{process::Command, time::timeout};
use trine_core::{ProviderKind, ProviderProfile, TrineConfig};

#[derive(Serialize)]
pub struct Connection {
    pub id: String,
    label: String,
    source: String,
    origin: &'static str,
    issue: Option<&'static str>,
    #[serde(skip)]
    template: ProviderProfile,
}

fn local_profile(kind: ProviderKind, command: &[&str]) -> ProviderProfile {
    ProviderProfile {
        id: String::new(),
        connection_id: None,
        label: String::new(),
        kind,
        model: String::new(),
        base_url: None,
        api_key_env: None,
        api_key: None,
        cli_command: (!command.is_empty()).then(|| command.iter().map(|s| s.to_string()).collect()),
        quota_pool: None,
        daily_budget_usd: None,
        input_usd_per_m: 0.,
        output_usd_per_m: 0.,
        enabled: true,
    }
}

pub fn connections(config: &TrineConfig) -> Vec<Connection> {
    let mut result = Vec::new();
    let discover = discovery_enabled();
    let defaults = TrineConfig::default();
    let mut codex_found = false;
    for profile in config
        .providers
        .iter()
        .filter(|p| p.enabled && p.connection_id.is_none())
    {
        let preset = defaults.provider_by_id(&profile.id).is_some_and(|p| {
            p.model == profile.model
                && p.kind == profile.kind
                && p.base_url == profile.base_url
                && p.cli_command == profile.cli_command
                && p.label == profile.label
        });
        let mut c = Connection {
            id: format!("profile:{}", profile.id),
            label: profile.label.clone(),
            origin: if preset { "预设" } else { "本机配置" },
            source: String::new(),
            issue: None,
            template: profile.clone(),
        };
        if profile.kind == ProviderKind::CliSubprocess {
            if profile
                .cli_command
                .as_deref()
                .is_some_and(|args| args == ["codex", "exec"])
            {
                codex_found = true;
                c.source = "Codex · model/list".into();
                if discover && detected_cli("codex") {
                    c.origin = "本机发现";
                    c.template
                        .cli_command
                        .as_mut()
                        .unwrap()
                        .extend(["--model".into(), "{model}".into()]);
                } else {
                    c.issue = Some(if discover {
                        "未找到 Codex CLI"
                    } else {
                        "本机发现已关闭"
                    });
                }
            } else {
                c.source = "自定义命令".into();
                c.issue = Some("仅手动配置");
            }
        } else {
            let base = api_base(profile);
            c.source = reqwest::Url::parse(base)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_else(|| "HTTP".into());
            if (profile.api_key_env.is_some() || profile.kind != ProviderKind::OpenAiCompat)
                && api_key(config, profile).is_none()
            {
                c.issue = Some("缺少密钥");
            }
            if preset {
                c.label = match profile.id.as_str() {
                    "deepseek-v3" => "DeepSeek",
                    "claude-opus" => "Anthropic",
                    "gemini-api" => "Gemini",
                    "ollama-local" => "Ollama",
                    _ => &profile.label,
                }
                .to_owned();
            }
        }
        result.push(c);
    }
    if discover {
        for (bin, label, source, args) in [
            (
                "agy",
                "Antigravity",
                "agy models",
                ["agy", "--model", "{model}", "--print"],
            ),
            (
                "codex",
                "Codex CLI",
                "Codex · model/list",
                ["codex", "exec", "--model", "{model}"],
            ),
        ] {
            if (bin != "codex" || !codex_found) && detected_cli(bin) {
                result.push(Connection {
                    id: format!("local:{bin}"),
                    label: label.into(),
                    origin: "本机发现",
                    source: source.into(),
                    issue: None,
                    template: local_profile(ProviderKind::CliSubprocess, &args),
                });
            }
        }
        if let Some(ClaudeSource::Plan(account)) = claude_source() {
            if let Some(base) = account.minimax_base() {
                let mut template = local_profile(ProviderKind::OpenAiCompat, &[]);
                template.base_url = Some(base);
                template.connection_id = Some(format!("claude:{}", account.host));
                result.push(Connection {
                    id: format!("claude:{}", account.host),
                    label: "MiniMax".into(),
                    origin: "本机发现",
                    source: format!("Claude Code · {}", account.host),
                    issue: None,
                    template,
                });
            }
        }
    }
    result.sort_by_key(|c| (c.issue.is_some(), c.origin != "本机发现"));
    result
}

#[derive(Serialize, Clone)]
pub struct Model {
    id: String,
    model: String,
    label: String,
}

struct Entry {
    fetched: Instant,
    fingerprint: [u8; 32],
    models: Vec<Model>,
}

#[derive(Default)]
pub struct Catalog(Mutex<HashMap<String, Entry>>);

impl Connection {
    fn fingerprint(&self, config: &TrineConfig) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(serde_json::to_vec(&self.template).expect("serialize provider"));
        if let Some(key) = api_key(config, &self.template) {
            hash.update(key.as_bytes());
        }
        hash.finalize().into()
    }

    fn choice(&self, model: String, label: String) -> Model {
        let id =
            if self.template.kind != ProviderKind::CliSubprocess && self.template.model == model {
                self.template.id.clone()
            } else {
                let hash = Sha256::digest(format!("{}\0{model}", self.id));
                format!("catalog-{}", &format!("{hash:x}")[..24])
            };
        Model { id, model, label }
    }

    fn profile(&self, model: &Model) -> ProviderProfile {
        let mut p = self.template.clone();
        p.connection_id = Some(self.id.clone());
        p.id.clone_from(&model.id);
        p.model.clone_from(&model.model);
        p.label = format!("{} · {}", self.label, p.model);
        p.api_key = None;
        p.api_key_env = None;
        p
    }

    async fn fetch(&self, config: &TrineConfig) -> Result<Vec<Model>> {
        let rows = if self.id == "local:agy" {
            let out = Command::new("agy")
                .arg("models")
                .kill_on_drop(true)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .await
                .context("cli_unavailable")?;
            ensure!(out.status.success(), "cli_unavailable");
            let text = std::str::from_utf8(&out.stdout).context("catalog_format")?;
            let rows: Vec<_> = text
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .map(|(id, label)| (id.trim().into(), label.trim().into()))
                .collect();
            ensure!(!rows.is_empty() || text.trim().is_empty(), "catalog_format");
            rows
        } else if self.template.kind == ProviderKind::CliSubprocess {
            codex_models().await?
        } else {
            http_models(config, &self.template).await?
        };
        let mut seen = HashSet::new();
        Ok(rows
            .into_iter()
            .filter(|(id, _)| valid_id(id) && seen.insert(id.clone()))
            .map(|(id, label)| self.choice(id, label))
            .collect())
    }
}

impl Catalog {
    pub async fn query(&self, config: &TrineConfig, id: &str) -> Result<Vec<Model>> {
        let c = connections(config)
            .into_iter()
            .find(|c| c.id == id)
            .context("unknown_connection")?;
        ensure!(c.issue.is_none(), "connection_unavailable");
        let fingerprint = c.fingerprint(config);
        let models = timeout(Duration::from_secs(8), c.fetch(config))
            .await
            .context("catalog_timeout")??;
        self.0.lock().expect("catalog lock").insert(
            c.id,
            Entry {
                fetched: Instant::now(),
                fingerprint,
                models: models.clone(),
            },
        );
        Ok(models)
    }

    pub fn resolve(&self, config: &TrineConfig, id: &str) -> Result<ProviderProfile> {
        let entries = self.0.lock().expect("catalog lock");
        for (parent, entry) in entries.iter() {
            if let Some(model) = entry.models.iter().find(|m| m.id == id) {
                ensure!(
                    entry.fetched.elapsed() < Duration::from_secs(1800),
                    "catalog_expired"
                );
                let c = connections(config)
                    .into_iter()
                    .find(|c| &c.id == parent && c.issue.is_none())
                    .context("catalog_expired")?;
                ensure!(
                    entry.fingerprint == c.fingerprint(config),
                    "catalog_expired"
                );
                return Ok(c.profile(model));
            }
        }
        bail!("catalog_expired")
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !id.starts_with('-')
        && !id.contains(char::is_control)
        && !id.contains(['?', '#', '\\'])
        && !id.split('/').any(|s| matches!(s, ".." | "."))
}

async fn codex_models() -> Result<Vec<(String, String)>> {
    let mut params = json!({"limit":100, "includeHidden":false});
    let mut rows = vec![];
    for _ in 0..20 {
        let page = codex("model/list", params.clone())
            .await
            .context("cli_unavailable")?;
        for m in page["data"].as_array().context("catalog_format")? {
            if m["hidden"] != true {
                let id = m["model"]
                    .as_str()
                    .or_else(|| m["id"].as_str())
                    .context("catalog_format")?;
                rows.push((id.into(), m["displayName"].as_str().unwrap_or(id).into()));
            }
        }
        let Some(cursor) = page["nextCursor"].as_str().filter(|v| !v.is_empty()) else {
            return Ok(rows);
        };
        params["cursor"] = cursor.into();
    }
    bail!("catalog_format")
}

fn parse_http(data: &Value, kind: &ProviderKind) -> Result<Vec<(String, String)>> {
    let gemini = *kind == ProviderKind::GeminiApi;
    let list = if gemini {
        &data["models"]
    } else {
        &data["data"]
    };
    let mut rows = Vec::new();
    for item in list.as_array().context("catalog_format")? {
        if gemini
            && item["supportedGenerationMethods"]
                .as_array()
                .is_some_and(|methods| !methods.iter().any(|m| m == "generateContent"))
        {
            continue;
        }
        let id = if gemini {
            item["name"]
                .as_str()
                .context("catalog_format")?
                .trim_start_matches("models/")
        } else {
            item["id"].as_str().context("catalog_format")?
        };
        let label = item["display_name"]
            .as_str()
            .or_else(|| item["displayName"].as_str())
            .or_else(|| item["name"].as_str())
            .unwrap_or(id);
        rows.push((id.to_owned(), label.to_owned()));
    }
    Ok(rows)
}

async fn http_models(config: &TrineConfig, p: &ProviderProfile) -> Result<Vec<(String, String)>> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("catalog_network")?;
    let url = format!("{}/models", api_base(p));
    let key = api_key(config, p);
    let mut params = Vec::<(&str, String)>::new();
    let mut rows = Vec::new();
    let mut remaining = 4 * 1024 * 1024;
    for _ in 0..20 {
        let mut request = client.get(&url).query(&params);
        if let Some(token) = &key {
            request = match p.kind {
                ProviderKind::AnthropicApi => request
                    .header("x-api-key", token)
                    .header("anthropic-version", "2023-06-01"),
                ProviderKind::GeminiApi => request.header("x-goog-api-key", token),
                _ => request.bearer_auth(token),
            };
        }
        let mut response = request.send().await.context("catalog_network")?;
        match response.status().as_u16() {
            200 => (),
            401 | 403 => bail!("catalog_auth"),
            404 | 405 => bail!("catalog_unsupported"),
            429 => bail!("catalog_rate_limit"),
            _ => bail!("catalog_network"),
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.context("catalog_network")? {
            ensure!(chunk.len() <= remaining, "catalog_limit");
            remaining -= chunk.len();
            body.extend_from_slice(&chunk);
        }
        let page: Value = serde_json::from_slice(&body).context("catalog_format")?;
        rows.extend(parse_http(&page, &p.kind)?);
        let next = match p.kind {
            ProviderKind::GeminiApi => page["nextPageToken"].as_str().map(|s| ("pageToken", s)),
            ProviderKind::AnthropicApi if page["has_more"] == true => Some((
                "after_id",
                page["last_id"].as_str().context("catalog_format")?,
            )),
            _ => None,
        };
        let Some((key, value)) = next.filter(|(_, s)| !s.is_empty()) else {
            return Ok(rows);
        };
        params = vec![(key, value.into())];
    }
    bail!("catalog_limit")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn catalog_parsing_distinguishes_empty_invalid_and_generation_models() {
        let gemini = json!({"models":[
            {"name":"models/generate","displayName":"Generate","supportedGenerationMethods":["generateContent"]},
            {"name":"models/embed","supportedGenerationMethods":["embedContent"]}
        ]});
        assert_eq!(
            parse_http(&gemini, &ProviderKind::GeminiApi).unwrap(),
            [("generate".into(), "Generate".into())]
        );
        assert!(parse_http(&json!({"error":"auth"}), &ProviderKind::OpenAiCompat).is_err());
        assert!(parse_http(&json!({"data":[]}), &ProviderKind::AnthropicApi)
            .unwrap()
            .is_empty());
        assert!(valid_id("vendor/large:latest"));
        assert!(!valid_id("--other-option"));
        assert!(!valid_id("../escape"));
    }

    #[tokio::test]
    async fn choices_require_a_matching_connection_and_never_copy_its_secret() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = TrineConfig::default();
        let mut source = config.provider_by_id("ollama-local").unwrap().clone();
        source.id = "account".into();
        source.model.clear();
        source.api_key = Some("test-key".into());
        source.base_url = Some(format!("http://{}/v1", listener.local_addr().unwrap()));
        config.providers.push(source);
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            let headers = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(headers.starts_with("get /v1/models http/"));
            assert!(headers.contains("authorization: bearer test-key"));
            let data = r#"{"data":[{"id":"vendor/a"},{"id":"b"},{"id":"b"}]}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                        data.len(),
                        data
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        let catalog = Catalog::default();
        assert!(catalog.query(&config, "unknown").await.is_err());
        let models = catalog.query(&config, "profile:account").await.unwrap();
        server.await.unwrap();
        assert_eq!(models.len(), 2);
        let first = catalog.resolve(&config, &models[0].id).unwrap();
        let second = catalog.resolve(&config, &models[1].id).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(first.model, "vendor/a");
        assert_eq!(first.parent_id(), Some("account"));
        assert_eq!(api_key(&config, &first).as_deref(), Some("test-key"));
        let visible = json!([connections(&config), models, first, second]);
        assert!(!visible.to_string().contains("test-key"));
        assert!(catalog.resolve(&config, "catalog-forged").is_err());
        config.providers.last_mut().unwrap().base_url = Some("https://changed.invalid".into());
        assert!(catalog.resolve(&config, &first.id).is_err());
        assert!(api_key(&config, &first).is_none());
    }
}
