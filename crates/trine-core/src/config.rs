use crate::model::{PlanetId, ProviderKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A freely configurable LLM算力 provider (API Key, CLI subscription, or local model).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderProfile {
    pub id: String,
    /// Catalog choices reference their parent connection without copying its credentials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    pub label: String,
    pub kind: ProviderKind,
    pub model: String,
    /// Base URL for HTTP API providers (e.g. https://api.deepseek.com/v1, http://127.0.0.1:11434/v1)
    pub base_url: Option<String>,
    /// Environment variable name holding the API key (preferred over plaintext)
    pub api_key_env: Option<String>,
    /// Optional inline API key stored locally in user's private config
    pub api_key: Option<String>,
    /// CLI executable + args template for CliSubprocess providers
    pub cli_command: Option<Vec<String>>,
    /// Optional explicit shared subscription pool. Auto-detect when omitted.
    #[serde(default)]
    pub quota_pool: Option<String>,
    /// Daily USD budget cap for API key providers (None for subscription or local models)
    pub daily_budget_usd: Option<f64>,
    /// Approximate cost per 1M input/output tokens for savings calculation
    pub input_usd_per_m: f64,
    pub output_usd_per_m: f64,
    pub enabled: bool,
}

impl ProviderProfile {
    pub fn parent_id(&self) -> Option<&str> {
        self.connection_id.as_deref()?.strip_prefix("profile:")
    }

    pub fn selectable(&self) -> bool {
        self.enabled && !self.model.trim().is_empty()
    }
}

/// Binds a planet role to a primary provider plus an ordered failover chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanetBinding {
    pub planet: PlanetId,
    pub custom_name: String,
    pub primary_provider_id: String,
    pub fallback_provider_ids: Vec<String>,
    pub warn_threshold_pct: f32,
    pub breaker_threshold_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdvisorGateConfig {
    pub window_seconds: i64,
    pub normal_limit: usize,
    pub unknown_quota_limit: usize,
    pub breaker_limit: usize,
    pub max_brief_bytes: usize,
    pub allowed_gates: Vec<String>,
    pub must_consult_projects: Vec<String>,
}

impl Default for AdvisorGateConfig {
    fn default() -> Self {
        Self {
            window_seconds: 18_000, // 5h rolling window
            normal_limit: 3,
            unknown_quota_limit: 2,
            breaker_limit: 0,
            max_brief_bytes: 3072, // <= 3KB brief rule
            allowed_gates: vec![
                "visual_or_tone".to_string(),
                "major_plan_fork".to_string(),
                "rework_arbitration".to_string(),
            ],
            must_consult_projects: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatcherConfig {
    pub watch_codex_sessions: bool,
    pub watch_antigravity: bool,
    pub watch_claude_code: bool,
    pub active_fresh_seconds: u64,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        Self {
            watch_codex_sessions: true,
            watch_antigravity: false,
            watch_claude_code: true,
            active_fresh_seconds: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrineConfig {
    pub providers: Vec<ProviderProfile>,
    pub bindings: HashMap<PlanetId, PlanetBinding>,
    pub advisor_gates: AdvisorGateConfig,
    pub watchers: WatcherConfig,
    pub max_rework_cycles: u8,
    #[serde(default)]
    pub workflow: Option<crate::workflow::WorkflowPolicy>,
    #[serde(default = "default_auto_select")]
    pub auto_select: bool,
}

fn default_auto_select() -> bool {
    true
}

impl Default for TrineConfig {
    fn default() -> Self {
        let providers = vec![
            ProviderProfile {
                id: "gemini-api".to_string(),
                connection_id: None,
                label: "Gemini API".to_string(),
                kind: ProviderKind::GeminiApi,
                model: "gemini-2.5-pro".to_string(),
                base_url: Some("https://generativelanguage.googleapis.com/v1beta".to_string()),
                api_key_env: Some("GEMINI_API_KEY".to_string()),
                api_key: None,
                cli_command: None,
                quota_pool: None,
                daily_budget_usd: Some(5.0),
                input_usd_per_m: 1.25,
                output_usd_per_m: 10.0,
                enabled: true,
            },
            ProviderProfile {
                id: "deepseek-v3".to_string(),
                connection_id: None,
                label: "DeepSeek V3 API".to_string(),
                kind: ProviderKind::OpenAiCompat,
                model: "deepseek-chat".to_string(),
                base_url: Some("https://api.deepseek.com/v1".to_string()),
                api_key_env: Some("DEEPSEEK_API_KEY".to_string()),
                api_key: None,
                cli_command: None,
                quota_pool: None,
                daily_budget_usd: Some(3.0),
                input_usd_per_m: 0.27,
                output_usd_per_m: 1.10,
                enabled: true,
            },
            ProviderProfile {
                id: "codex-cli".to_string(),
                connection_id: None,
                label: "Codex CLI".to_string(),
                kind: ProviderKind::CliSubprocess,
                model: "codex".to_string(),
                base_url: None,
                api_key_env: None,
                api_key: None,
                cli_command: Some(vec!["codex".to_string(), "exec".to_string()]),
                quota_pool: None,
                daily_budget_usd: None,
                input_usd_per_m: 0.0,
                output_usd_per_m: 0.0,
                enabled: true,
            },
            ProviderProfile {
                id: "claude-opus".to_string(),
                connection_id: None,
                label: "Claude Opus API".to_string(),
                kind: ProviderKind::AnthropicApi,
                model: "claude-opus-4-6".to_string(),
                base_url: Some("https://api.anthropic.com/v1".to_string()),
                api_key_env: Some("ANTHROPIC_API_KEY".to_string()),
                api_key: None,
                cli_command: None,
                quota_pool: None,
                daily_budget_usd: Some(10.0),
                input_usd_per_m: 15.0,
                output_usd_per_m: 75.0,
                enabled: true,
            },
            ProviderProfile {
                id: "ollama-local".to_string(),
                connection_id: None,
                label: "Local Ollama".to_string(),
                kind: ProviderKind::OpenAiCompat,
                model: "qwen2.5-coder:32b".to_string(),
                base_url: Some("http://127.0.0.1:11434/v1".to_string()),
                api_key_env: None,
                api_key: None,
                cli_command: None,
                quota_pool: None,
                daily_budget_usd: None,
                input_usd_per_m: 0.0,
                output_usd_per_m: 0.0,
                enabled: true,
            },
        ];

        let mut bindings = HashMap::new();
        bindings.insert(
            PlanetId::Hub,
            PlanetBinding {
                planet: PlanetId::Hub,
                custom_name: "Hub".to_string(),
                primary_provider_id: "gemini-api".to_string(),
                fallback_provider_ids: vec!["deepseek-v3".to_string()],
                warn_threshold_pct: 30.0,
                breaker_threshold_pct: 15.0,
            },
        );
        bindings.insert(
            PlanetId::Executor,
            PlanetBinding {
                planet: PlanetId::Executor,
                custom_name: "Executor".to_string(),
                primary_provider_id: "deepseek-v3".to_string(),
                fallback_provider_ids: vec!["codex-cli".to_string(), "ollama-local".to_string()],
                warn_threshold_pct: 30.0,
                breaker_threshold_pct: 20.0,
            },
        );
        bindings.insert(
            PlanetId::Advisor,
            PlanetBinding {
                planet: PlanetId::Advisor,
                custom_name: "Advisor".to_string(),
                primary_provider_id: "claude-opus".to_string(),
                fallback_provider_ids: vec!["gemini-api".to_string()],
                warn_threshold_pct: 35.0,
                breaker_threshold_pct: 30.0,
            },
        );

        Self {
            providers,
            bindings,
            advisor_gates: AdvisorGateConfig::default(),
            watchers: WatcherConfig::default(),
            max_rework_cycles: 3,
            workflow: None,
            auto_select: default_auto_select(),
        }
    }
}

impl TrineConfig {
    pub fn default_data_dir() -> PathBuf {
        if let Ok(custom) = std::env::var("TRINE_HOME") {
            return PathBuf::from(custom);
        }
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("trine")
    }

    pub fn load_or_default(data_dir: &Path) -> anyhow::Result<Self> {
        let path = data_dir.join("config.json");
        if !path.exists() {
            let cfg = Self::default();
            cfg.save(data_dir)?;
            return Ok(cfg);
        }
        let raw = std::fs::read_to_string(&path)?;
        let cfg = serde_json::from_str(&raw)?;
        Ok(cfg)
    }

    pub fn save(&self, data_dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let path = data_dir.join("config.json");
        let tmp = data_dir.join("config.json.tmp");
        let payload = serde_json::to_string_pretty(self)?;
        std::fs::write(&tmp, payload)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn provider_by_id(&self, id: &str) -> Option<&ProviderProfile> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn provider_chain(&self, planet: PlanetId) -> Vec<&ProviderProfile> {
        let Some(binding) = self.bindings.get(&planet) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(p) = self.provider_by_id(&binding.primary_provider_id) {
            if p.selectable() {
                out.push(p);
            }
        }
        for fid in &binding.fallback_provider_ids {
            if let Some(p) = self.provider_by_id(fid) {
                if p.selectable() && !out.iter().any(|x| x.id == p.id) {
                    out.push(p);
                }
            }
        }
        out
    }
}
