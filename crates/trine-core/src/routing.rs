use crate::config::TrineConfig;
use crate::model::{GateRecord, PlanetId, PlanetQuota, Track};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateBudget {
    pub limit: usize,
    pub used: usize,
    pub remaining: usize,
    pub window_hours: f32,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub recommended_track: Track,
    pub global_mode: String,
    pub hub_thin_mode: bool,
    pub executor_recovery_mode: bool,
    pub advisor_breaker_open: bool,
    pub gate_budget: GateBudget,
    pub rationale: String,
}

pub fn evaluate_gate_budget(
    quotas: &HashMap<PlanetId, PlanetQuota>,
    gates: &[GateRecord],
    config: &TrineConfig,
    now: DateTime<Utc>,
) -> GateBudget {
    let gate_cfg = &config.advisor_gates;
    let breaker_pct = config
        .bindings
        .get(&PlanetId::Advisor)
        .map(|b| b.breaker_threshold_pct)
        .unwrap_or(30.0);

    let advisor_pct = quotas.get(&PlanetId::Advisor).and_then(|q| q.remaining_pct);

    let (limit, mode) = match advisor_pct {
        None => (gate_cfg.unknown_quota_limit, "unknown_quota"),
        Some(pct) if pct < breaker_pct => (gate_cfg.breaker_limit, "circuit_breaker"),
        Some(_) => (gate_cfg.normal_limit, "normal"),
    };

    let used = gates
        .iter()
        .filter(|g| {
            let age = (now - g.at).num_seconds();
            age >= 0 && age < gate_cfg.window_seconds
        })
        .count();

    GateBudget {
        limit,
        used,
        remaining: limit.saturating_sub(used),
        window_hours: (gate_cfg.window_seconds as f32) / 3600.0,
        mode: mode.to_string(),
    }
}

pub fn evaluate_routing(
    quotas: &HashMap<PlanetId, PlanetQuota>,
    gates: &[GateRecord],
    config: &TrineConfig,
    now: DateTime<Utc>,
    file_count_hint: usize,
    estimated_lines_hint: usize,
) -> RoutingDecision {
    let gate_budget = evaluate_gate_budget(quotas, gates, config, now);

    let hub_pct = quotas.get(&PlanetId::Hub).and_then(|q| q.remaining_pct);
    let exec_pct = quotas
        .get(&PlanetId::Executor)
        .and_then(|q| q.remaining_pct);

    let hub_warn = config
        .bindings
        .get(&PlanetId::Hub)
        .map(|b| b.warn_threshold_pct)
        .unwrap_or(30.0);
    let exec_breaker = config
        .bindings
        .get(&PlanetId::Executor)
        .map(|b| b.breaker_threshold_pct)
        .unwrap_or(20.0);

    let hub_thin_mode = hub_pct.map(|p| p < hub_warn).unwrap_or(false);
    let executor_recovery_mode = exec_pct.map(|p| p < exec_breaker).unwrap_or(false);
    let advisor_breaker_open = gate_budget.mode == "circuit_breaker";

    let (recommended_track, rationale) = if !hub_thin_mode
        && file_count_hint <= 1
        && estimated_lines_hint <= 30
    {
        (
            Track::Track0Direct,
            "Small single-file change (<=30 lines): handle directly on Hub.".to_string(),
        )
    } else if executor_recovery_mode {
        (
            Track::Track1Compress,
            "Executor below recovery threshold: prefer the fallback chain and keep the primary in reserve."
                .to_string(),
        )
    } else {
        (
            Track::Track2Executor,
            "Multi-file or test-loop work: dispatch single-axis brief to Executor planet."
                .to_string(),
        )
    };

    let global_mode = if advisor_breaker_open && executor_recovery_mode {
        "CONSERVE"
    } else if advisor_breaker_open {
        "ADVISOR_BREAKER"
    } else if executor_recovery_mode {
        "EXEC_FALLBACK"
    } else if hub_thin_mode {
        "THIN_HUB"
    } else {
        "NOMINAL"
    }
    .to_string();

    RoutingDecision {
        recommended_track,
        global_mode,
        hub_thin_mode,
        executor_recovery_mode,
        advisor_breaker_open,
        gate_budget,
        rationale,
    }
}
