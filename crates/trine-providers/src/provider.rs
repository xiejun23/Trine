pub(crate) mod http;

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use trine_core::{PlanetId, ProviderKind, ProviderProfile, QuotaSource, TrineConfig, TrineStore};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub planet: PlanetId,
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionResponse {
    pub provider_id: String,
    pub model: String,
    pub content: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Total reported usage across attempts, including billed empty responses.
    #[serde(default)]
    pub total_attempt_tokens: Option<u64>,
    pub estimated_usd: f64,
    #[serde(default)]
    pub skipped: Vec<String>,
}

/// Executes LLM calls against any planet's configured primary + fallback provider chain.
pub struct ProviderRouter {
    client: Client,
}

impl ProviderRouter {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(90))
            .build()?;
        Ok(Self { client })
    }

    pub async fn complete(
        &self,
        config: &TrineConfig,
        req: &CompletionRequest,
    ) -> Result<CompletionResponse> {
        self.route(config, req, None, None).await
    }

    pub async fn complete_tracked(
        &self,
        config: &TrineConfig,
        req: &CompletionRequest,
        store: &TrineStore,
        workspace: Option<&Path>,
    ) -> Result<CompletionResponse> {
        self.route(config, req, Some(store), workspace).await
    }

    async fn route(
        &self,
        config: &TrineConfig,
        req: &CompletionRequest,
        store: Option<&TrineStore>,
        workspace: Option<&Path>,
    ) -> Result<CompletionResponse> {
        anyhow::ensure!(
            !req.user_prompt.trim().is_empty() && req.max_tokens > 0,
            "Invalid completion request"
        );
        let configured = config.provider_chain(req.planet);
        let primary = *configured
            .first()
            .context("No enabled provider bound to role")?;
        let mut skipped = Vec::new();
        let chain = if let Some(store) = store {
            let usage = store.usage()?;
            let candidates = usage.chain(config, req.planet);
            let mut available = Vec::new();
            for (profile, quota) in candidates {
                if quota.remaining_pct == Some(0.0) {
                    let reason = if quota.source == QuotaSource::SubscriptionWindow {
                        "subscription exhausted"
                    } else {
                        "daily budget exhausted"
                    };
                    skipped.push(format!("{}: {reason}", profile.id));
                } else {
                    available.push(profile);
                }
            }
            if available.first().is_some_and(|p| p.id != primary.id)
                && available.iter().any(|p| p.id == primary.id)
            {
                skipped.push(format!("{}: low budget, deferred", primary.id));
            }
            available
        } else {
            configured
        };
        let mut total_attempt_tokens = Some(0_u64);
        for profile in chain {
            let result = match profile.kind {
                ProviderKind::CliSubprocess => call_cli(profile, req, workspace).await,
                _ => http::complete(&self.client, config, profile, req).await,
            };
            let (content, input_tokens, output_tokens) = match result {
                Ok(output) => output,
                Err(err) => {
                    tracing::warn!(provider = %profile.id, planet = ?req.planet, error = %err, "Provider failed");
                    skipped.push(format!("{}: {err}", profile.id));
                    continue;
                }
            };
            let estimated_usd = (input_tokens as f64 * profile.input_usd_per_m
                + output_tokens as f64 * profile.output_usd_per_m)
                / 1_000_000.0;
            let count = input_tokens.saturating_add(output_tokens);
            total_attempt_tokens = total_attempt_tokens
                .filter(|_| count > 0)
                .map(|total| total.saturating_add(count));
            if let Some(store) = store {
                if input_tokens > 0 || output_tokens > 0 {
                    store.record_usage(
                        profile.parent_id().unwrap_or(&profile.id),
                        req.planet,
                        input_tokens,
                        output_tokens,
                        estimated_usd,
                    )?;
                }
            }
            if content.trim().is_empty() {
                skipped.push(format!("{}: empty text response", profile.id));
                continue;
            }
            return Ok(CompletionResponse {
                provider_id: profile.id.clone(),
                model: profile.model.clone(),
                content,
                input_tokens,
                output_tokens,
                total_attempt_tokens,
                estimated_usd,
                skipped,
            });
        }
        Err(anyhow!("All providers failed: {}", skipped.join("; ")))
    }
}

async fn call_cli(
    profile: &ProviderProfile,
    req: &CompletionRequest,
    workspace: Option<&Path>,
) -> Result<(String, u64, u64)> {
    let command = profile
        .cli_command
        .as_ref()
        .filter(|cmd| !cmd.is_empty())
        .context("Missing CLI command")?;
    let mut process = tokio::process::Command::new(&command[0]);
    if let Some(path) = workspace {
        process.current_dir(path);
    }
    process
        .env("TRINE_CLI_CHILD", "1")
        .kill_on_drop(true)
        .args(command[1..].iter().map(|arg| {
            if arg == "{model}" {
                &profile.model
            } else {
                arg
            }
        }))
        .arg(format!(
            "{} Do not call Trine tools or delegate this task.\n\n{}",
            req.system_prompt, req.user_prompt
        ));
    let timeout_secs = std::env::var("TRINE_CLI_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|s| s.clamp(15, 3600))
        .unwrap_or(300);
    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), process.output())
        .await
        .with_context(|| format!("CLI timed out after {timeout_secs}s"))?
        .context("Failed to start CLI")?;
    anyhow::ensure!(output.status.success(), "CLI exited with {}", output.status);
    Ok((
        String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        0,
        0,
    ))
}
