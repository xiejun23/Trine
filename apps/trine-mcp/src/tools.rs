use crate::coding::Run;
use anyhow::{Context, Result};
use chrono::Utc;
use serde_json::{json, Value};
use std::path::Path;
use trine_core::workflow;
use trine_core::{
    DispatchEvent, DispatchKind, GateRecord, PlanetId, Satellite, SatelliteStatus, Track,
    TrineConfig, TrineStore,
};
use trine_providers::{live_snapshot, CompletionRequest, ProviderRouter};
use uuid::Uuid;

fn required<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .with_context(|| format!("Missing {key}"))
}

pub(super) async fn call_tool(
    name: &str,
    args: Value,
    store: &TrineStore,
    router: &ProviderRouter,
) -> Result<Value> {
    if matches!(name, "trine_dispatch" | "trine_consult") {
        anyhow::ensure!(
            std::env::var_os("TRINE_CLI_CHILD").is_none(),
            "Nested Trine model calls are disabled"
        );
    }
    let mut config = store.load_config()?;
    if matches!(name, "trine_status" | "trine_dispatch" | "trine_consult") {
        if let Err(err) = trine_providers::subscriptions::refresh(store, &config, false).await {
            tracing::warn!(error=%err,"Quota refresh failed");
        }
    }
    let now = Utc::now();

    match name {
        "trine_status" => {
            let mut snap = store.snapshot_for(&config)?;
            let route = workflow::route(&args, store, &mut config, &mut snap)?;
            Ok(json!({
                "routing": route.decision,
                "workflow": if route.coding {"coding"} else {"direct"},
                "stages": route.stages,
                "max_repairs": route.max_repairs,
                "max_tokens": route.max_tokens,
                "local_check": route.has_stage("verify"),
                "quotas": snap.quotas,
                "subscriptions": store.subscriptions()?,
                "selection": route.selection,
                "cost": snap.cost,
                "bindings": config.bindings,
            }))
        }
        "trine_list_satellites" => {
            let sats = live_snapshot(store, &config)?.satellites;
            Ok(json!({
                "count": sats.len(),
                "satellites": sats,
            }))
        }
        "trine_dispatch" => dispatch(&args, &mut config, store, router).await,
        "trine_consult" => {
            let project_name = required(&args, "project_name")?.to_owned();
            let gate = required(&args, "gate")?.to_owned();
            anyhow::ensure!(
                config.advisor_gates.allowed_gates.contains(&gate),
                "Unknown advisor gate"
            );
            let brief = required(&args, "brief")?.to_owned();
            let override_gate = args
                .get("override_gate")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            if brief.len() > config.advisor_gates.max_brief_bytes {
                anyhow::bail!(
                    "Advisor brief is {} bytes (limit {} bytes). Compress context first.",
                    brief.len(),
                    config.advisor_gates.max_brief_bytes
                );
            }

            let must_consult = config
                .advisor_gates
                .must_consult_projects
                .contains(&project_name);
            let max_tokens = match &config.workflow {
                Some(policy) => {
                    policy.validate()?;
                    policy.max_output_tokens.min(1200)
                }
                None => 1200,
            };
            let event_id = format!("gate-{}", Uuid::new_v4());
            let record = GateRecord {
                event_id: event_id.clone(),
                gate: gate.clone(),
                project_name,
                reason: brief.chars().take(120).collect(),
                override_used: override_gate || must_consult,
                at: now,
            };
            if let Some(budget) = store.reserve_gate(&config, &record)? {
                return Ok(
                    json!({"allowed":false,"code":"advisor_gate_exhausted","budget":budget}),
                );
            }
            let req = CompletionRequest {
                planet: PlanetId::Advisor,
                system_prompt: format!(
                    "You are Trine Advisor reviewing gate `{gate}`. Give a decisive, concise recommendation."
                ),
                user_prompt: brief,
                max_tokens,
            };
            let resp = match router.complete_tracked(&config, &req, store, None).await {
                Ok(response) => response,
                Err(error) => {
                    store.release_gate(&event_id)?;
                    return Err(error);
                }
            };
            Ok(json!({
                "allowed": true,
                "gate_event_id": event_id,
                "response": resp
            }))
        }
        other => anyhow::bail!("Unknown MCP tool: {other}"),
    }
}

async fn dispatch(
    args: &Value,
    config: &mut TrineConfig,
    store: &TrineStore,
    router: &ProviderRouter,
) -> Result<Value> {
    let project_name = required(args, "project_name")?.to_owned();
    let goal = required(args, "goal")?;
    let workspace = args["workspace_path"].as_str().filter(|p| !p.is_empty());
    let now = Utc::now();
    let mut snapshot = store.snapshot_for(config)?;
    let route = workflow::route(args, store, config, &mut snapshot)?;
    let decision = &route.decision;
    let (planet, system_prompt) = match decision.recommended_track {
        Track::Track0Direct => (PlanetId::Hub, "You are Trine Hub. Resolve this small task directly. State any unverified assumptions."),
        Track::Track1Compress | Track::Track2Executor => (PlanetId::Executor, "You are Trine Executor. Execute the single-axis goal concisely and return verifiable output."),
    };
    let mut sat = Satellite {
        id: format!("sat-{}", Uuid::new_v4()),
        planet,
        project_name: project_name.clone(),
        workspace_path: workspace.map(str::to_owned),
        label: goal.chars().take(64).collect(),
        provider_id: config
            .bindings
            .get(&planet)
            .map(|binding| binding.primary_provider_id.clone())
            .unwrap_or_default(),
        model: "routing...".into(),
        status: SatelliteStatus::Running,
        source: "mcp-dispatch".into(),
        task_id: None,
        started_at: now,
        elapsed_secs: 0,
        log_tail: vec![format!("[route] {}", decision.rationale)],
        modified_files: Vec::new(),
        verified_hash: None,
    };
    let mut event = DispatchEvent {
        event_id: format!("ev-{}", Uuid::new_v4()),
        source: PlanetId::Hub,
        target: planet,
        kind: DispatchKind::Dispatch,
        project_name: project_name.clone(),
        summary: sat.label.clone(),
        active: true,
        receipt_hash: None,
        at: now,
    };
    store.save_dispatch(&sat, &event, None)?;
    let goal = match &route.acceptance_contract {
        Some(contract) => format!("{goal}\n\nAcceptance contract:\n{contract}"),
        None => goal.to_owned(),
    };
    let mut report = None;
    let mut outcome = None;
    let result = if route.coding {
        let started = std::time::Instant::now();
        let mut run = Run {
            store,
            router,
            workspace: workspace.map(Path::new),
            sat: &mut sat,
            event: &mut event,
            config,
            route: &route,
            steps: Vec::new(),
            feedback: String::new(),
            verdict: None,
        };
        let result = run.execute(&goal).await;
        outcome = run.outcome(
            args["high_risk"] == true,
            started.elapsed().as_millis() as u64,
        );
        let selection = route.selection.as_ref().map(|s|json!({
            "reason":s.reason, "recommended":s.recommended,
            "performance":s.recommended.as_ref().and_then(|_|s.candidates.first()).map(|c|&c.stats),
        }));
        report = Some(
            json!({"name":"coding", "steps":run.steps, "feedback":run.feedback, "selection":selection}),
        );
        result
    } else {
        let request = CompletionRequest {
            planet,
            system_prompt: system_prompt.into(),
            user_prompt: goal,
            max_tokens: route.max_tokens,
        };
        sat.status = SatelliteStatus::DoneUnverified;
        router
            .complete_tracked(config, &request, store, workspace.map(Path::new))
            .await
            .map(Some)
    };
    let end = Utc::now();
    event.active = false;
    event.target = planet;
    event.kind = DispatchKind::Dispatch;
    sat.elapsed_secs = (end - now).num_seconds().max(0) as u64;
    let summary = match &result {
        Ok(None) => "[workflow] Plan review unavailable".to_string(),
        Ok(Some(resp)) => {
            sat.provider_id.clone_from(&resp.provider_id);
            sat.model.clone_from(&resp.model);
            sat.log_tail
                .extend(resp.skipped.iter().map(|line| format!("[fallback] {line}")));
            if report.is_some() {
                format!(
                    "[workflow] {:?} provider={} model={}",
                    sat.status, resp.provider_id, resp.model
                )
            } else {
                format!(
                    "[done] provider={} tokens={}+{} est=${:.6}",
                    resp.provider_id, resp.input_tokens, resp.output_tokens, resp.estimated_usd
                )
            }
        }
        Err(error) => {
            sat.status = SatelliteStatus::Failed;
            sat.verified_hash = None;
            format!("[error] {error}")
        }
    };
    sat.log_tail.push(summary.clone());
    let receipt = DispatchEvent {
        event_id: format!("ev-{}", Uuid::new_v4()),
        source: sat.planet,
        target: PlanetId::Hub,
        kind: DispatchKind::Receipt,
        project_name,
        summary,
        active: false,
        receipt_hash: sat.verified_hash.clone(),
        at: end,
    };
    store.save_outcome(&sat, &event, Some(&receipt), outcome.as_ref())?;
    let mut payload =
        json!({"satellite_id":sat.id, "status":sat.status, "response":result?, "routing":decision});
    if let Some(workflow) = report {
        payload["workflow"] = workflow;
    }
    Ok(payload)
}
