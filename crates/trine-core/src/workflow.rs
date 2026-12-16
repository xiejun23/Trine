use crate::{
    evaluate_routing, history::Selection, PlanetId, ProviderKind, RoutingDecision, Track,
    TrineConfig, TrineSnapshot, TrineStore,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    num::NonZeroU32,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PlanReview {
    Off,
    HighRisk,
    Always,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FinalReview {
    Always,
    OnRisk,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WorkflowPolicy {
    pub enabled: bool,
    pub small_direct: bool,
    pub reuse_contract: bool,
    pub plan_review: PlanReview,
    pub final_review: FinalReview,
    pub max_repairs: u8,
    pub max_output_tokens: u32,
}

impl Default for WorkflowPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            small_direct: true,
            reuse_contract: false,
            plan_review: PlanReview::Off,
            final_review: FinalReview::Always,
            max_repairs: 1,
            max_output_tokens: 2048,
        }
    }
}

impl WorkflowPolicy {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.max_repairs <= 2, "max_repairs must be 0..=2");
        ensure!(
            (256..=8192).contains(&self.max_output_tokens),
            "max_output_tokens must be 256..=8192"
        );
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Coding,
    Direct,
}

#[derive(Deserialize)]
struct Hints {
    file_count: Option<usize>,
    estimated_lines: Option<usize>,
    #[serde(default)]
    high_risk: bool,
    workflow: Option<Mode>,
    max_tokens: Option<NonZeroU32>,
    acceptance_contract: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    pub workspace_path: PathBuf,
    pub command: Vec<String>,
}

// Only the operator's local file can supply a verification command.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Settings {
    enabled: bool,
    verify: Option<Verification>,
}

fn load_settings(
    dir: &Path,
    config: &TrineConfig,
) -> Result<(WorkflowPolicy, Option<Verification>)> {
    let settings: Settings = match fs::read(dir.join("coding.json")) {
        Ok(data) => serde_json::from_slice(&data).context("Invalid coding.json")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(e) => return Err(e.into()),
    };
    let mut policy = config.workflow.clone().unwrap_or_else(|| WorkflowPolicy {
        enabled: settings.enabled,
        ..WorkflowPolicy::default()
    });
    policy.validate()?;
    policy.max_repairs = policy.max_repairs.min(config.max_rework_cycles);
    Ok((policy, settings.verify))
}

pub fn load_policy(dir: &Path, config: &TrineConfig) -> Result<WorkflowPolicy> {
    Ok(load_settings(dir, config)?.0)
}

pub struct Route {
    pub selection: Option<Selection>,
    pub decision: RoutingDecision,
    pub coding: bool,
    pub verify: Option<Verification>,
    pub max_tokens: u32,
    pub max_repairs: u8,
    pub stages: Vec<String>,
    pub acceptance_contract: Option<String>,
}

impl Route {
    pub fn has_stage(&self, stage: &str) -> bool {
        self.stages.iter().any(|s| s == stage)
    }
}

pub fn route(
    args: &serde_json::Value,
    store: &TrineStore,
    config: &mut TrineConfig,
    snapshot: &mut TrineSnapshot,
) -> Result<Route> {
    let hints = Hints::deserialize(args).context("Invalid dispatch hints")?;
    if let Some(contract) = &hints.acceptance_contract {
        ensure!(
            contract.len() <= 2048,
            "acceptance_contract exceeds 2048 UTF-8 bytes"
        );
    }
    let acceptance_contract = hints.acceptance_contract.filter(|s| !s.trim().is_empty());
    let (policy, verify) = load_settings(store.data_dir(), config)?;
    let max_tokens = match hints.max_tokens {
        Some(limit) if config.workflow.is_none() => limit.get(),
        Some(limit) => limit.get().min(policy.max_output_tokens),
        None => policy.max_output_tokens,
    };
    let evaluate = |config: &TrineConfig, snapshot: &TrineSnapshot| {
        evaluate_routing(
            &snapshot.quotas,
            &snapshot.gates,
            config,
            snapshot.server_time,
            hints.file_count.unwrap_or(2),
            hints.estimated_lines.unwrap_or(60),
        )
    };
    let mut decision = evaluate(config, snapshot);
    let project = args["project_name"].as_str();
    let must_review = project.is_some_and(|name| {
        config
            .advisor_gates
            .must_consult_projects
            .iter()
            .any(|p| p == name)
    });
    let coding = match hints.workflow {
        Some(Mode::Coding) => true,
        Some(Mode::Direct) => false,
        None => {
            policy.enabled
                && (hints.high_risk
                    || (config.workflow.is_some() && must_review)
                    || !policy.small_direct
                    || decision.recommended_track != Track::Track0Direct)
        }
    };
    let mut selection = None;
    let mut stages = Vec::new();
    if coding {
        if let Some(check) = &verify {
            ensure!(
                check.workspace_path.is_absolute()
                    && check.command.first().is_some_and(|s| !s.trim().is_empty()),
                "verify requires an absolute workspace_path and a command array"
            );
        }
        if let Some(project) = project {
            let choice = store.selection(config, project, hints.high_risk)?;
            choice.apply(config);
            if choice.reason == "history" {
                *snapshot = store.snapshot_for(config)?;
                decision = evaluate(config, snapshot);
            }
            selection = Some(choice);
        }
        if decision.recommended_track == Track::Track0Direct {
            decision.recommended_track = Track::Track2Executor;
        }
        if policy.reuse_contract && acceptance_contract.is_some() {
            stages.push("reuse_contract".into());
        } else {
            stages.push("plan".into());
        }
        if policy.plan_review == PlanReview::Always
            || (policy.plan_review == PlanReview::HighRisk && hints.high_risk)
        {
            stages.push("plan_review".into());
        }
        stages.push("implement".into());
        if verify.is_some()
            && store
                .usage()?
                .chain(config, PlanetId::Executor)
                .into_iter()
                .find(|(_, quota)| quota.remaining_pct != Some(0.0))
                .is_some_and(|(provider, _)| provider.kind == ProviderKind::CliSubprocess)
        {
            stages.push("verify".into());
        }
        if policy.final_review == FinalReview::Always || hints.high_risk || must_review {
            stages.push("review".into());
        }
        decision.rationale = format!("Coding workflow: {}", stages.join(" → "));
    } else if decision.recommended_track == Track::Track0Direct {
        stages.push("direct_hub".into());
    } else {
        stages.push("direct_executor".into());
    }
    Ok(Route {
        selection,
        decision,
        coding,
        verify,
        max_tokens,
        max_repairs: policy.max_repairs,
        stages,
        acceptance_contract,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn policy_limits_are_inclusive_and_commands_are_local_only() {
        for (repairs, tokens, valid) in [
            (0, 256, true),
            (2, 8192, true),
            (3, 256, false),
            (1, 255, false),
            (1, 8193, false),
        ] {
            let policy = WorkflowPolicy {
                max_repairs: repairs,
                max_output_tokens: tokens,
                ..Default::default()
            };
            assert_eq!(policy.validate().is_ok(), valid);
        }
        let mut value = serde_json::to_value(WorkflowPolicy::default()).unwrap();
        value["plan_review"] = json!("high_risk");
        value["final_review"] = json!("on_risk");
        let policy: WorkflowPolicy = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(policy).unwrap(), value);
        value["verify"] = json!({"command":["true"]});
        assert!(serde_json::from_value::<WorkflowPolicy>(value).is_err());
    }
}
