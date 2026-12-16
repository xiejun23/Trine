use super::*;
use crate::subscriptions::{claude_source, discovery_enabled, ClaudeSource};
use serde_json::{json, Value};

pub(crate) fn api_key(config: &TrineConfig, profile: &ProviderProfile) -> Option<String> {
    if let Some(id) = profile.parent_id() {
        return configured_key(parent_profile(config, profile, id)?);
    }
    if let Some(source) = &profile.connection_id {
        if !discovery_enabled() || profile.kind != ProviderKind::OpenAiCompat {
            return None;
        }
        let ClaudeSource::Plan(account) = claude_source()? else {
            return None;
        };
        let base = account.minimax_base()?;
        return (source == &format!("claude:{}", account.host)
            && profile.base_url.as_deref() == Some(&base))
        .then_some(account.token);
    }
    configured_key(profile)
}

fn configured_key(profile: &ProviderProfile) -> Option<String> {
    profile
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            std::env::var(profile.api_key_env.as_ref()?)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        })
}

fn parent_profile<'a>(
    config: &'a TrineConfig,
    profile: &ProviderProfile,
    id: &str,
) -> Option<&'a ProviderProfile> {
    config.provider_by_id(id).filter(|p| {
        p.enabled
            && p.connection_id.is_none()
            && p.base_url == profile.base_url
            && p.kind == profile.kind
    })
}

pub(crate) fn api_base(profile: &ProviderProfile) -> &str {
    profile
        .base_url
        .as_deref()
        .unwrap_or(match profile.kind {
            ProviderKind::OpenAiCompat => "https://api.openai.com/v1",
            ProviderKind::AnthropicApi => "https://api.anthropic.com/v1",
            ProviderKind::GeminiApi => "https://generativelanguage.googleapis.com/v1beta",
            ProviderKind::CliSubprocess => unreachable!(),
        })
        .trim_end_matches('/')
}

fn text_parts(parts: &Value) -> String {
    parts
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["thought"] != true)
        .filter_map(|part| part["text"].as_str())
        .collect::<String>()
}

fn decode(kind: &ProviderKind, data: &Value) -> (String, u64, u64) {
    let usage = &data["usage"];
    let count = |value: &Value| value.as_u64().unwrap_or_default();
    match kind {
        ProviderKind::OpenAiCompat => {
            let content = &data["choices"][0]["message"]["content"];
            (
                content
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| text_parts(content)),
                count(&usage["prompt_tokens"]),
                count(&usage["completion_tokens"]),
            )
        }
        ProviderKind::AnthropicApi => (
            text_parts(&data["content"]),
            count(&usage["input_tokens"]),
            count(&usage["output_tokens"]),
        ),
        ProviderKind::GeminiApi => {
            let meta = &data["usageMetadata"];
            (
                text_parts(&data["candidates"][0]["content"]["parts"]),
                count(&meta["promptTokenCount"]),
                count(&meta["candidatesTokenCount"])
                    .saturating_add(count(&meta["thoughtsTokenCount"])),
            )
        }
        ProviderKind::CliSubprocess => unreachable!(),
    }
}

pub(super) async fn complete(
    client: &Client,
    config: &TrineConfig,
    profile: &ProviderProfile,
    req: &CompletionRequest,
) -> Result<(String, u64, u64)> {
    let base = api_base(profile);
    let key = api_key(config, profile);
    if let Some(id) = profile.parent_id() {
        parent_profile(config, profile, id).context("Connection changed")?;
    } else if profile.connection_id.is_some() {
        anyhow::ensure!(key.is_some(), "Local connection unavailable");
    }
    let request = match profile.kind {
        ProviderKind::OpenAiCompat => {
            let mut payload = json!({
                "model": profile.model,
                "messages": [
                    {"role": "system", "content": req.system_prompt},
                    {"role": "user", "content": req.user_prompt}
                ]
            });
            let limit = if base == "https://api.openai.com/v1" {
                "max_completion_tokens"
            } else {
                "max_tokens"
            };
            payload[limit] = req.max_tokens.into();
            let builder = client
                .post(format!("{base}/chat/completions"))
                .json(&payload);
            if let Some(key) = key {
                builder.bearer_auth(key)
            } else {
                builder
            }
        }
        ProviderKind::AnthropicApi => client
            .post(format!("{base}/messages"))
            .header("x-api-key", key.context("Missing Anthropic API key")?)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": profile.model, "max_tokens": req.max_tokens, "system": req.system_prompt,
                "messages": [{"role": "user", "content": req.user_prompt}]
            })),
        ProviderKind::GeminiApi => {
            let model = profile.model.trim_start_matches("models/");
            client
                .post(format!("{base}/models/{model}:generateContent"))
                .header("x-goog-api-key", key.context("Missing Gemini API key")?)
                .json(&json!({
                    "systemInstruction": {"parts": [{"text": req.system_prompt}]},
                    "contents": [{"role": "user", "parts": [{"text": req.user_prompt}]}],
                    "generationConfig": {"maxOutputTokens": req.max_tokens}
                }))
        }
        ProviderKind::CliSubprocess => unreachable!(),
    };
    let response = request.send().await.map_err(|err| err.without_url())?;
    anyhow::ensure!(response.status().is_success(), "HTTP {}", response.status());
    let data: Value = response.json().await.context("Invalid JSON response")?;
    Ok(decode(&profile.kind, &data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_public_text_and_usage_across_blocks() {
        let anthropic = json!({"content":[{"type":"thinking","thinking":"hidden"},{"text":"a"},{"text":"b"}],"usage":{"input_tokens":9,"output_tokens":5}});
        assert_eq!(
            decode(&ProviderKind::AnthropicApi, &anthropic),
            ("ab".into(), 9, 5)
        );
        let gemini = json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"internal"},{"text":"a"},{"text":"b"}]}}],"usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":2,"thoughtsTokenCount":3}});
        assert_eq!(
            decode(&ProviderKind::GeminiApi, &gemini),
            ("ab".into(), 9, 5)
        );
        let compat = json!({"choices":[{"message":{"content":[{"text":"a"},{"text":"b"}]}}]});
        assert_eq!(
            decode(&ProviderKind::OpenAiCompat, &compat),
            ("ab".into(), 0, 0)
        );
    }
}
