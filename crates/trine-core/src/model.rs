use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The three canonical orbital roles in Trine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetId {
    Hub,
    Executor,
    Advisor,
}

impl PlanetId {
    pub const ALL: [PlanetId; 3] = [PlanetId::Hub, PlanetId::Executor, PlanetId::Advisor];

    pub fn as_str(&self) -> &'static str {
        match self {
            PlanetId::Hub => "hub",
            PlanetId::Executor => "executor",
            PlanetId::Advisor => "advisor",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            PlanetId::Hub => "Hub",
            PlanetId::Executor => "Executor",
            PlanetId::Advisor => "Advisor",
        }
    }

    pub fn role_zh(&self) -> &'static str {
        match self {
            PlanetId::Hub => "中枢调度与验收",
            PlanetId::Executor => "主力执行与交付",
            PlanetId::Advisor => "关键关口顾问",
        }
    }

    pub fn role_en(&self) -> &'static str {
        match self {
            PlanetId::Hub => "Coordinate & Verify",
            PlanetId::Executor => "Execute & Deliver",
            PlanetId::Advisor => "Consult on Gates",
        }
    }

    /// Canonical normalized 3D orbital anchor matching TriBody's balanced triangle.
    pub fn default_anchor(&self) -> [f32; 3] {
        match self {
            PlanetId::Hub => [-0.55, -0.24, 0.28],
            PlanetId::Executor => [1.12, -0.36, -0.78],
            PlanetId::Advisor => [0.04, 1.14, -0.18],
        }
    }

    pub fn default_radius(&self) -> f32 {
        match self {
            PlanetId::Hub => 0.56,
            PlanetId::Executor => 0.34,
            PlanetId::Advisor => 0.37,
        }
    }

    /// Instrument-grade signal colors (primary hex, accent hex).
    pub fn default_colors(&self) -> (&'static str, &'static str) {
        match self {
            PlanetId::Hub => ("#3B82F6", "#60A5FA"),
            PlanetId::Executor => ("#10B981", "#34D399"),
            PlanetId::Advisor => ("#E08B52", "#FBBF24"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// OpenAI-compatible HTTP API (OpenAI, DeepSeek, OpenRouter, Ollama, vLLM, etc.)
    OpenAiCompat,
    /// Anthropic Messages API
    AnthropicApi,
    /// Google Gemini API
    GeminiApi,
    /// Local CLI subprocess (codex, claude, agy, aider, etc.)
    CliSubprocess,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    /// Subscription rolling window (e.g., agy / codex / claude-code)
    SubscriptionWindow,
    /// API Key daily/monthly USD budget ledger tracked by Trine
    ApiBudgetLedger,
    /// Local GPU / unlimited model (e.g., Ollama)
    LocalUnlimited,
    /// Demo telemetry
    Demo,
    /// Unknown / unconfigured
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanetQuota {
    pub planet: PlanetId,
    #[serde(default)]
    pub provider_id: Option<String>,
    /// Remaining percentage (0.0..=100.0) across rolling window or daily USD budget.
    pub remaining_pct: Option<f32>,
    pub burn_rate_pct_per_h: Option<f32>,
    pub spent_usd_today: f64,
    pub daily_budget_usd: Option<f64>,
    pub window_label: String,
    pub resets_at: Option<DateTime<Utc>>,
    pub source: QuotaSource,
    pub synced_at: Option<DateTime<Utc>>,
}

impl PlanetQuota {
    pub fn unknown(planet: PlanetId) -> Self {
        Self {
            planet,
            provider_id: None,
            remaining_pct: None,
            burn_rate_pct_per_h: None,
            spent_usd_today: 0.0,
            daily_budget_usd: None,
            window_label: "unconfigured".to_string(),
            resets_at: None,
            source: QuotaSource::Unknown,
            synced_at: None,
        }
    }

    pub fn pressure(&self) -> &'static str {
        match self.remaining_pct {
            None => "unknown",
            Some(p) if p <= 15.0 => "critical",
            Some(p) if p <= 30.0 => "warning",
            Some(_) => "normal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SatelliteStatus {
    Running,
    WaitingDecision,
    DoneUnverified,
    Verified,
    Paused,
    Failed,
}

/// An orbiting satellite representing one active session or dispatched task on a specific project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Satellite {
    pub id: String,
    pub planet: PlanetId,
    /// Human-readable project name (e.g. "Trine", "api-gateway") for instant visual locating.
    pub project_name: String,
    /// Absolute local workspace path when known.
    pub workspace_path: Option<String>,
    /// Short task/session label.
    pub label: String,
    /// Which configured provider profile is driving this satellite.
    pub provider_id: String,
    pub model: String,
    pub status: SatelliteStatus,
    pub source: String,
    pub task_id: Option<String>,
    pub started_at: DateTime<Utc>,
    pub elapsed_secs: u64,
    /// Rolling tail of stdout/status lines for the Satellite Inspector.
    pub log_tail: Vec<String>,
    pub modified_files: Vec<String>,
    pub verified_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    /// Track 0: Direct Q&A or tiny single-file edit
    Track0Direct,
    /// Track 1: Zero-LLM local compression before model read
    Track1Compress,
    /// Track 2: Heavy multi-file execution on Executor planet
    Track2Executor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    InProgress,
    DoneUnverified,
    Verified,
    Blocked,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskItem {
    pub task_id: String,
    pub title: String,
    pub project_name: String,
    pub workspace_path: Option<String>,
    pub owner: PlanetId,
    pub track: Track,
    pub status: TaskStatus,
    pub progress: u8,
    pub rework_count: u8,
    pub receipt_hash: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchKind {
    Dispatch,
    Receipt,
    Consult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchEvent {
    pub event_id: String,
    pub source: PlanetId,
    pub target: PlanetId,
    pub kind: DispatchKind,
    pub project_name: String,
    pub summary: String,
    pub active: bool,
    pub receipt_hash: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateRecord {
    pub event_id: String,
    pub gate: String,
    pub project_name: String,
    pub reason: String,
    pub override_used: bool,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostSummary {
    pub actual_usd_today: f64,
    pub baseline_opus_usd_today: f64,
    pub saved_usd_today: f64,
    pub tokens_hub_today: u64,
    pub tokens_executor_today: u64,
    pub tokens_advisor_today: u64,
}

impl Default for CostSummary {
    fn default() -> Self {
        Self {
            actual_usd_today: 0.0,
            baseline_opus_usd_today: 0.0,
            saved_usd_today: 0.0,
            tokens_hub_today: 0,
            tokens_executor_today: 0,
            tokens_advisor_today: 0,
        }
    }
}

/// Complete immutable telemetry snapshot consumed by both MCP tools and the GPUI cockpit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrineSnapshot {
    pub is_demo: bool,
    pub server_time: DateTime<Utc>,
    pub quotas: HashMap<PlanetId, PlanetQuota>,
    pub satellites: Vec<Satellite>,
    pub tasks: Vec<TaskItem>,
    pub dispatches: Vec<DispatchEvent>,
    pub gates: Vec<GateRecord>,
    pub cost: CostSummary,
}
