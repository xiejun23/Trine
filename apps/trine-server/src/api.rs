use super::AppState;
use axum::{
    extract::{ConnectInfo, Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{net::SocketAddr, sync::Arc};
use trine_core::demo::build_demo_snapshot;
use trine_core::{evaluate_routing, PlanetId, ProviderKind, ProviderProfile, SatelliteStatus};
use trine_providers::live_snapshot;

mod workflow;

type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/workflow", post(workflow::save))
        .route("/api/workflow/preview", post(workflow::preview))
        .route("/api/mode", post(set_mode))
        .route("/api/bindings", post(update_binding))
        .route("/api/providers", post(upsert_provider))
        .route("/api/models", post(list_models))
        .route("/api/subscriptions/refresh", post(refresh_subscriptions))
        .route("/api/subscriptions/bind", post(bind_subscription))
        .route("/api/auto-select", post(auto_select))
        .route("/api/satellites/{id}/action", post(satellite_action))
}

fn forbidden() -> (StatusCode, Json<Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"error":"read_only_lan"})),
    )
}

fn invalid(message: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::BAD_REQUEST, Json(json!({"error":message})))
}

fn storage_error(err: anyhow::Error) -> (StatusCode, Json<Value>) {
    tracing::error!(error = %err, "Storage operation failed");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error":"storage_error"})),
    )
}

impl AppState {
    pub async fn refresh_subscriptions(&self, force: bool) -> anyhow::Result<()> {
        let cfg = self.store.load_config()?;
        trine_providers::subscriptions::refresh(&self.store, &cfg, force).await
    }

    fn can_write(&self, addr: SocketAddr) -> bool {
        !self.read_only_lan || addr.ip().is_loopback()
    }
}

async fn refresh_subscriptions(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(_): Json<serde_json::Map<String, Value>>,
) -> ApiResult {
    if !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    state
        .refresh_subscriptions(true)
        .await
        .map_err(storage_error)?;
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
struct SelectionReq {
    enabled: bool,
}

#[derive(Deserialize)]
struct PoolBinding {
    provider_id: String,
    quota_pool: Option<String>,
}

async fn bind_subscription(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<PoolBinding>,
) -> ApiResult {
    if !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    let book = state.store.subscriptions().map_err(storage_error)?;
    if req
        .quota_pool
        .as_ref()
        .is_some_and(|id| !book.pools.contains_key(id))
    {
        return Err(invalid("invalid_pool"));
    }
    state
        .store
        .update_config(|cfg| {
            let profile = cfg
                .providers
                .iter_mut()
                .find(|p| p.id == req.provider_id)
                .ok_or_else(|| anyhow::anyhow!("invalid_provider"))?;
            profile.quota_pool = req.quota_pool;
            Ok(())
        })
        .map_err(config_error)?;
    Ok(Json(json!({"ok":true})))
}

async fn auto_select(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<SelectionReq>,
) -> ApiResult {
    if !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    state
        .store
        .update_config(|cfg| {
            cfg.auto_select = req.enabled;
            Ok(())
        })
        .map_err(storage_error)?;
    Ok(Json(json!({"ok":true})))
}

async fn get_state(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> ApiResult {
    let mut config = state.store.load_config().map_err(storage_error)?;
    let demo = state.demo.read().expect("demo lock").clone();
    let now = Utc::now();
    let snapshot = if let Some(mut snapshot) = demo {
        snapshot.server_time = now;
        for sat in &mut snapshot.satellites {
            if sat.status == SatelliteStatus::Running {
                sat.elapsed_secs = (now - sat.started_at).num_seconds().max(0) as u64;
            }
        }
        snapshot
    } else {
        live_snapshot(&state.store, &config).map_err(storage_error)?
    };
    let routing = evaluate_routing(&snapshot.quotas, &snapshot.gates, &config, now, 2, 60);
    let local = addr.ip().is_loopback();
    let editor = local.then(|| workflow::editor(&state, &config));
    let subscriptions = local
        .then(|| state.store.subscriptions())
        .transpose()
        .map_err(storage_error)?;
    let history = local
        .then(|| state.store.recent_selections(&config))
        .transpose()
        .map_err(storage_error)?;
    for p in &mut config.providers {
        if p.api_key.as_deref().is_some_and(|key| !key.is_empty()) {
            p.api_key = Some("••••••••".into());
        }
        if !addr.ip().is_loopback() {
            p.cli_command = None;
            p.quota_pool = None;
        }
    }
    Ok(Json(
        json!({"snapshot":snapshot,"config":config,"routing":routing,"read_only":!state.can_write(addr),
            "local":local,"subscriptions":subscriptions,"history":history,"editor":editor}),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogRequest {
    connection_id: String,
}

async fn list_models(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<CatalogRequest>,
) -> ApiResult {
    if !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    let config = state.store.load_config().map_err(storage_error)?;
    let models = state
        .catalog
        .query(&config, &req.connection_id)
        .await
        .map_err(|err| invalid(&err.to_string()))?;
    Ok(Json(
        json!({"connection_id":req.connection_id, "models":models, "queried_at":Utc::now()}),
    ))
}

#[derive(Deserialize)]
struct ModeReq {
    demo: bool,
}

async fn set_mode(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<ModeReq>,
) -> ApiResult {
    if !state.can_write(addr) {
        return Err(forbidden());
    }
    let mut demo = state.demo.write().expect("demo lock");
    if req.demo != demo.is_some() {
        *demo = req.demo.then(build_demo_snapshot);
    }
    Ok(Json(json!({"ok":true,"demo":req.demo})))
}

#[derive(Deserialize)]
struct BindingReq {
    planet: PlanetId,
    primary_provider_id: String,
    fallback_provider_ids: Option<Vec<String>>,
    warn_threshold_pct: Option<f32>,
    breaker_threshold_pct: Option<f32>,
}

async fn update_binding(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<BindingReq>,
) -> ApiResult {
    if !state.can_write(addr) {
        return Err(forbidden());
    }
    state
        .store
        .update_config(|cfg| {
            anyhow::ensure!(
                cfg.provider_by_id(&req.primary_provider_id)
                    .is_some_and(ProviderProfile::selectable),
                "invalid_provider"
            );
            if let Some(fallbacks) = &req.fallback_provider_ids {
                anyhow::ensure!(
                    fallbacks.iter().all(|id| cfg
                        .provider_by_id(id)
                        .is_some_and(ProviderProfile::selectable)),
                    "invalid_provider"
                );
            }
            let binding = cfg
                .bindings
                .get_mut(&req.planet)
                .ok_or_else(|| anyhow::anyhow!("missing_binding"))?;
            let prev_primary = binding.primary_provider_id.clone();
            binding.primary_provider_id = req.primary_provider_id;
            if let Some(fb) = req.fallback_provider_ids {
                binding.fallback_provider_ids = fb;
            } else if prev_primary != binding.primary_provider_id {
                binding
                    .fallback_provider_ids
                    .retain(|id| id != &binding.primary_provider_id);
                if !prev_primary.is_empty()
                    && !binding.fallback_provider_ids.contains(&prev_primary)
                {
                    binding.fallback_provider_ids.insert(0, prev_primary);
                }
            }
            binding
                .fallback_provider_ids
                .retain(|id| id != &binding.primary_provider_id);
            if let Some(w) = req.warn_threshold_pct {
                binding.warn_threshold_pct = w.clamp(5.0, 90.0);
            }
            if let Some(b) = req.breaker_threshold_pct {
                binding.breaker_threshold_pct = b.clamp(0.0, 80.0);
            }
            Ok(())
        })
        .map_err(config_error)?;
    Ok(Json(json!({"ok":true})))
}

fn config_error(err: anyhow::Error) -> (StatusCode, Json<Value>) {
    match err.to_string().as_str() {
        "invalid_provider" | "missing_binding" | "invalid_key" | "connection_in_use" => {
            invalid(&err.to_string())
        }
        _ => storage_error(err),
    }
}

async fn upsert_provider(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(mut provider): Json<ProviderProfile>,
) -> ApiResult {
    if !state.can_write(addr) {
        return Err(forbidden());
    }
    if provider.quota_pool.is_some() && !addr.ip().is_loopback() {
        return Err(forbidden());
    }
    if provider.connection_id.is_some() || provider.id.starts_with("catalog-") {
        return Err(invalid("invalid_provider"));
    }
    if [&provider.id, &provider.label]
        .iter()
        .any(|s| s.trim().is_empty())
        || provider.input_usd_per_m < 0.0
        || provider.output_usd_per_m < 0.0
        || provider.daily_budget_usd.is_some_and(|limit| limit <= 0.0)
    {
        return Err(invalid("invalid_provider"));
    }
    if provider.kind == ProviderKind::CliSubprocess {
        if !addr.ip().is_loopback() {
            return Err(forbidden());
        }
        if provider.model.trim().is_empty()
            || !provider
                .cli_command
                .as_ref()
                .and_then(|cmd| cmd.first())
                .is_some_and(|s| !s.trim().is_empty())
        {
            return Err(invalid("invalid_command"));
        }
    } else if let Some(url) = &provider.base_url {
        let uri = url
            .parse::<axum::http::Uri>()
            .map_err(|_| invalid("invalid_url"))?;
        if !matches!(uri.scheme_str(), Some("https" | "http"))
            || uri.host().is_none()
            || uri.query().is_some()
            || uri.authority().is_some_and(|a| a.as_str().contains('@'))
        {
            return Err(invalid("invalid_url"));
        }
    }
    state
        .store
        .update_config(|cfg| {
            if provider.model.trim().is_empty() {
                anyhow::ensure!(
                    !cfg.bindings
                        .values()
                        .any(|b| b.primary_provider_id == provider.id
                            || b.fallback_provider_ids.contains(&provider.id)),
                    "invalid_provider"
                );
            }
            let has_children = cfg
                .providers
                .iter()
                .any(|p| p.parent_id() == Some(&provider.id));
            let existing = cfg.providers.iter_mut().find(|p| p.id == provider.id);
            if provider.api_key.as_deref() == Some("••••••••") {
                let previous = existing
                    .as_ref()
                    .filter(|p| p.base_url == provider.base_url && p.kind == provider.kind)
                    .ok_or_else(|| anyhow::anyhow!("invalid_key"))?;
                provider.api_key.clone_from(&previous.api_key);
            }
            if let Some(profile) = existing {
                anyhow::ensure!(profile.connection_id.is_none(), "invalid_provider");
                if has_children {
                    anyhow::ensure!(
                        profile.kind == provider.kind
                            && profile.base_url == provider.base_url
                            && profile.cli_command == provider.cli_command,
                        "connection_in_use"
                    );
                }
                *profile = provider;
                if has_children {
                    let parent = profile.clone();
                    for child in cfg
                        .providers
                        .iter_mut()
                        .filter(|p| p.parent_id() == Some(&parent.id))
                    {
                        child.enabled = parent.enabled;
                        child.daily_budget_usd = parent.daily_budget_usd;
                        child.input_usd_per_m = parent.input_usd_per_m;
                        child.output_usd_per_m = parent.output_usd_per_m;
                    }
                }
            } else {
                cfg.providers.push(provider);
            }
            Ok(())
        })
        .map_err(config_error)?;
    tokio::spawn(async move {
        if let Err(err) = state.refresh_subscriptions(true).await {
            tracing::warn!(error=%err, "Quota discovery failed after provider update");
        }
    });
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
struct SatelliteActionReq {
    action: String,
}

async fn satellite_action(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    Json(req): Json<SatelliteActionReq>,
) -> ApiResult {
    if !state.can_write(addr) {
        return Err(forbidden());
    }
    let mut demo = state.demo.write().expect("demo lock");
    if let Some(snapshot) = demo.as_mut() {
        let tasks = &mut snapshot.satellites;
        let index = tasks
            .iter()
            .position(|sat| sat.id == id)
            .ok_or_else(|| invalid("missing_task"))?;
        let sat = &mut tasks[index];
        match req.action.as_str() {
            "dismiss" => {
                tasks.remove(index);
            }
            "pause" if sat.status == SatelliteStatus::Running => {
                sat.elapsed_secs = (Utc::now() - sat.started_at).num_seconds().max(0) as u64;
                sat.status = SatelliteStatus::Paused;
            }
            "resume" if sat.status == SatelliteStatus::Paused => {
                sat.started_at = Utc::now() - chrono::Duration::seconds(sat.elapsed_secs as i64);
                sat.status = SatelliteStatus::Running;
            }
            _ => return Err(invalid("invalid_action")),
        }
    } else {
        let mut sat = state
            .store
            .list_satellites()
            .map_err(storage_error)?
            .into_iter()
            .find(|sat| sat.id == id)
            .ok_or_else(|| invalid("missing_task"))?;
        match req.action.as_str() {
            "dismiss" => state.store.remove_satellite(&id).map_err(storage_error)?,
            "pause" | "resume" => {
                sat.status = if req.action == "pause" {
                    SatelliteStatus::Paused
                } else {
                    SatelliteStatus::Running
                };
                state.store.upsert_satellite(&sat).map_err(storage_error)?;
            }
            _ => return Err(invalid("invalid_action")),
        }
    }
    Ok(Json(json!({"ok":true,"id":id})))
}
