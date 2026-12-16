mod api;
mod assets;
mod cli;

use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use trine_core::demo::build_demo_snapshot;
use trine_core::{TrineConfig, TrineSnapshot, TrineStore};

struct AppState {
    store: TrineStore,
    catalog: trine_providers::catalog::Catalog,
    demo: RwLock<Option<TrineSnapshot>>,
    read_only_lan: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let args: Vec<String> = std::env::args().collect();
    if let Some(sub) = args.get(1).map(|s| s.as_str()) {
        if sub == "probe" {
            return cli::run_probe();
        }
        if sub == "status" {
            return cli::run_status().await;
        }
        if matches!(sub, "claude-usage" | "quota-import") {
            return cli::import_usage(args.get(2), sub == "claude-usage");
        }
    }

    let demo_mode = args.iter().any(|a| a == "--demo");
    let lan = args.iter().any(|a| a == "--lan");
    let read_only_lan = args.iter().any(|a| a == "--read-only-lan");
    let port: u16 = args
        .windows(2)
        .find(|w| w[0] == "--port")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(8765);

    let data_dir = TrineConfig::default_data_dir();
    let store = TrineStore::open(&data_dir)?;
    let _ = store.load_config()?;

    let state = Arc::new(AppState {
        store,
        catalog: Default::default(),
        demo: RwLock::new(demo_mode.then(build_demo_snapshot)),
        read_only_lan,
    });

    let app = api::routes()
        .merge(assets::routes())
        .with_state(state.clone());

    let host = if lan { [0, 0, 0, 0] } else { [127, 0, 0, 1] };
    let addr = SocketAddr::from((host, port));
    println!(
        "Trine Cockpit ({}) listening on http://{}",
        if demo_mode { "DEMO" } else { "LIVE" },
        addr
    );

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tokio::spawn(async move {
        loop {
            if let Err(err) = state.refresh_subscriptions(false).await {
                tracing::warn!(error=%err,"Quota refresh failed");
            }
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    });
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
