use super::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use trine_core::{
    workflow::{load_policy, route, WorkflowPolicy},
    TrineConfig,
};

// Only these fields can travel between installations. Keys, commands and
// verification settings always come from the destination's own configuration.
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Chain {
    primary: String,
    fallbacks: Vec<String>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Draft {
    policy: WorkflowPolicy,
    roles: HashMap<PlanetId, Chain>,
    auto_select: bool,
}

impl Draft {
    fn current(state: &AppState, config: &TrineConfig) -> anyhow::Result<Self> {
        let policy = load_policy(state.store.data_dir(), config)?;
        let roles = config
            .bindings
            .iter()
            .map(|(&id, b)| {
                (
                    id,
                    Chain {
                        primary: b.primary_provider_id.clone(),
                        fallbacks: b.fallback_provider_ids.clone(),
                    },
                )
            })
            .collect();
        Ok(Self {
            policy,
            roles,
            auto_select: config.auto_select,
        })
    }

    fn apply(
        self,
        config: &mut TrineConfig,
        catalog: &trine_providers::catalog::Catalog,
    ) -> anyhow::Result<()> {
        self.policy
            .validate()
            .map_err(|_| anyhow::anyhow!("invalid_policy"))?;
        anyhow::ensure!(self.roles.len() == PlanetId::ALL.len(), "missing_binding");
        for (role, chain) in self.roles {
            let mut ids = HashSet::new();
            for id in std::iter::once(&chain.primary).chain(&chain.fallbacks) {
                if id.starts_with("catalog-") && config.provider_by_id(id).is_none() {
                    config.providers.push(catalog.resolve(config, id)?);
                }
                anyhow::ensure!(
                    ids.insert(id)
                        && config
                            .provider_by_id(id)
                            .is_some_and(ProviderProfile::selectable),
                    "invalid_provider"
                );
            }
            let binding = config
                .bindings
                .get_mut(&role)
                .ok_or_else(|| anyhow::anyhow!("missing_binding"))?;
            binding.primary_provider_id = chain.primary;
            binding.fallback_provider_ids = chain.fallbacks;
        }
        config.workflow = Some(self.policy);
        config.auto_select = self.auto_select;
        Ok(())
    }
}

pub(super) fn editor(state: &AppState, config: &TrineConfig) -> Value {
    let bin = if cfg!(windows) {
        "trine-mcp.exe"
    } else {
        "trine-mcp"
    };
    let mcp = std::env::current_exe()
        .ok()
        .map(|path| path.with_file_name(bin))
        .filter(|path| path.is_file());
    let current = Draft::current(state, config).ok();
    let missing_keys: Vec<_> = config
        .providers
        .iter()
        .filter(|profile| {
            profile.enabled
                && profile.kind != ProviderKind::CliSubprocess
                && profile
                    .api_key
                    .as_deref()
                    .is_none_or(|key| key.trim().is_empty())
                && profile.api_key_env.as_ref().is_some_and(|name| {
                    std::env::var(name)
                        .ok()
                        .is_none_or(|key| key.trim().is_empty())
                })
        })
        .map(|profile| &profile.id)
        .collect();
    json!({"connections":trine_providers::catalog::connections(config), "draft":current,"mcp":mcp,"missing_keys":missing_keys,"home":std::env::var("TRINE_HOME").ok()})
}

#[derive(Deserialize)]
pub(super) struct Save {
    base: Draft,
    draft: Draft,
}

fn workflow_error(error: anyhow::Error) -> (StatusCode, Json<Value>) {
    match error.to_string().as_str() {
        "workflow_conflict" => (
            StatusCode::CONFLICT,
            Json(json!({"error":"workflow_conflict"})),
        ),
        "invalid_policy" => invalid("invalid_policy"),
        "catalog_expired" => invalid("catalog_expired"),
        _ => config_error(error),
    }
}

pub(super) async fn save(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<Save>,
) -> ApiResult {
    if !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    state
        .store
        .update_config(|config| {
            anyhow::ensure!(
                Draft::current(&state, config)? == req.base,
                "workflow_conflict"
            );
            req.draft.apply(config, &state.catalog)
        })
        .map_err(workflow_error)?;
    tokio::spawn(async move {
        if let Err(err) = state.refresh_subscriptions(false).await {
            tracing::warn!(error=%err, "Quota refresh failed after workflow update");
        }
    });
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Normal,
    Small,
    Confirmed,
    HighRisk,
    Coding,
}

#[derive(Deserialize)]
pub(super) struct Preview {
    draft: Draft,
    scenario: Scenario,
    project: Option<String>,
}

pub(super) async fn preview(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<Preview>,
) -> ApiResult {
    if !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    let mut config = state.store.load_config().map_err(storage_error)?;
    let original_count = config.providers.len();
    req.draft
        .apply(&mut config, &state.catalog)
        .map_err(workflow_error)?;
    for index in original_count..config.providers.len() {
        let profile = &config.providers[index];
        if profile.quota_pool.is_none() {
            config.providers[index].quota_pool =
                trine_providers::subscriptions::preview_pool(&config, profile);
        }
    }
    let mut args = match req.scenario {
        Scenario::Normal => json!({}),
        Scenario::Small => json!({"file_count":1,"estimated_lines":12}),
        Scenario::Confirmed => {
            json!({"acceptance_contract":"Confirmed scope, constraints and acceptance tests."})
        }
        Scenario::HighRisk => json!({"high_risk":true}),
        Scenario::Coding => json!({"workflow":"coding"}),
    };
    if let Some(project) = req.project {
        args["project_name"] = project.into();
    }
    let mut snapshot = state.store.snapshot_for(&config).map_err(storage_error)?;
    let plan = route(&args, &state.store, &mut config, &mut snapshot)
        .map_err(|_| invalid("invalid_policy"))?;
    let usage = state.store.usage().map_err(storage_error)?;
    let mut providers = HashMap::new();
    for role in PlanetId::ALL {
        if let Some((profile, quota)) = usage
            .chain(&config, role)
            .into_iter()
            .find(|(_, q)| q.remaining_pct != Some(0.0))
        {
            providers.insert(role, json!({"id":profile.id, "quota":quota}));
        }
    }
    Ok(Json(json!({
        "stages":plan.stages, "providers":providers, "max_repairs":plan.max_repairs,
        "max_tokens":plan.max_tokens, "gate":plan.decision.gate_budget,
        "selection":plan.selection.as_ref().map(|s|s.reason)
    })))
}
