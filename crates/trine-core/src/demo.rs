use crate::model::{
    CostSummary, DispatchEvent, DispatchKind, GateRecord, PlanetId, PlanetQuota, QuotaSource,
    Satellite, SatelliteStatus, TaskItem, TaskStatus, Track, TrineSnapshot,
};
use chrono::{Duration, Utc};
use std::collections::HashMap;

/// Produces realistic live-animated Demo telemetry with multi-project orbiting satellites.
pub fn build_demo_snapshot() -> TrineSnapshot {
    let now = Utc::now();

    let mut quotas = HashMap::new();
    quotas.insert(
        PlanetId::Hub,
        PlanetQuota {
            provider_id: None,
            planet: PlanetId::Hub,
            remaining_pct: Some(74.0),
            burn_rate_pct_per_h: Some(6.2),
            spent_usd_today: 1.30,
            daily_budget_usd: Some(5.0),
            window_label: "Daily USD Budget".to_string(),
            resets_at: Some(now + Duration::hours(8)),
            source: QuotaSource::Demo,
            synced_at: Some(now),
        },
    );
    quotas.insert(
        PlanetId::Executor,
        PlanetQuota {
            provider_id: None,
            planet: PlanetId::Executor,
            remaining_pct: Some(58.0),
            burn_rate_pct_per_h: Some(11.4),
            spent_usd_today: 1.26,
            daily_budget_usd: Some(3.0),
            window_label: "DeepSeek + Codex Pool".to_string(),
            resets_at: Some(now + Duration::hours(3)),
            source: QuotaSource::Demo,
            synced_at: Some(now),
        },
    );
    quotas.insert(
        PlanetId::Advisor,
        PlanetQuota {
            provider_id: None,
            planet: PlanetId::Advisor,
            remaining_pct: Some(46.0),
            burn_rate_pct_per_h: Some(3.1),
            spent_usd_today: 2.15,
            daily_budget_usd: Some(10.0),
            window_label: "5h Gate Pool (2/3 left)".to_string(),
            resets_at: Some(now + Duration::hours(4)),
            source: QuotaSource::Demo,
            synced_at: Some(now),
        },
    );

    let satellites = vec![
        Satellite {
            id: "sat-trine-hub".to_string(),
            planet: PlanetId::Hub,
            project_name: "Trine".to_string(),
            workspace_path: Some("/home/xebron/develop/Trine".to_string()),
            label: "拆分星图渲染与 MCP 协议".to_string(),
            provider_id: "gemini-api".to_string(),
            model: "gemini-2.5-pro".to_string(),
            status: SatelliteStatus::Running,
            source: "mcp".to_string(),
            task_id: Some("tsk-101".to_string()),
            started_at: now - Duration::seconds(185),
            elapsed_secs: 185,
            log_tail: vec![
                "[hub] Evaluated Track 2 dispatch for Trine".to_string(),
                "[hub] Verified single-axis brief (1.4 KB <= 3 KB)".to_string(),
                "[hub] Awaiting SHA-256 receipt from Executor".to_string(),
            ],
            modified_files: vec!["crates/trine-core/src/orbit.rs".to_string()],
            verified_hash: None,
        },
        Satellite {
            id: "sat-trine-exec".to_string(),
            planet: PlanetId::Executor,
            project_name: "Trine".to_string(),
            workspace_path: Some("/home/xebron/develop/Trine".to_string()),
            label: "优化轨道遮挡与绘制顺序".to_string(),
            provider_id: "deepseek-v3".to_string(),
            model: "deepseek-chat".to_string(),
            status: SatelliteStatus::Running,
            source: "executor".to_string(),
            task_id: Some("tsk-101".to_string()),
            started_at: now - Duration::seconds(94),
            elapsed_secs: 94,
            log_tail: vec![
                "[exec] provider=deepseek-v3 (primary)".to_string(),
                "[exec] editing apps/web/src/orbit/orbit.js".to_string(),
                "[exec] running cargo test -p trine-core ... ok".to_string(),
            ],
            modified_files: vec![
                "crates/trine-core/src/orbit.rs".to_string(),
                "apps/web/src/orbit/orbit.js".to_string(),
            ],
            verified_hash: Some("e3b0c44298fc1c14".to_string()),
        },
        Satellite {
            id: "sat-gateway-exec".to_string(),
            planet: PlanetId::Executor,
            project_name: "api-gateway".to_string(),
            workspace_path: Some("/home/xebron/develop/api-gateway".to_string()),
            label: "修复限流器并发计数".to_string(),
            provider_id: "codex-cli".to_string(),
            model: "codex".to_string(),
            status: SatelliteStatus::Running,
            source: "codex-watcher".to_string(),
            task_id: Some("tsk-102".to_string()),
            started_at: now - Duration::seconds(240),
            elapsed_secs: 240,
            log_tail: vec![
                "[watcher] detected active session in ~/.codex/sessions".to_string(),
                "[watcher] workspace resolved -> api-gateway".to_string(),
            ],
            modified_files: vec!["src/middleware/ratelimit.rs".to_string()],
            verified_hash: None,
        },
        Satellite {
            id: "sat-design-adv".to_string(),
            planet: PlanetId::Advisor,
            project_name: "Trine".to_string(),
            workspace_path: Some("/home/xebron/develop/Trine".to_string()),
            label: "评审深色主题对比度".to_string(),
            provider_id: "claude-opus".to_string(),
            model: "claude-opus-4-6".to_string(),
            status: SatelliteStatus::WaitingDecision,
            source: "gate".to_string(),
            task_id: Some("tsk-103".to_string()),
            started_at: now - Duration::seconds(42),
            elapsed_secs: 42,
            log_tail: vec![
                "[gate] reserved visual_or_tone (brief 2.1 KB)".to_string(),
                "[advisor] Option A: Instrument charcoal #0B0D11 (recommended)".to_string(),
            ],
            modified_files: vec![],
            verified_hash: None,
        },
    ];

    let tasks = vec![
        TaskItem {
            task_id: "tsk-101".to_string(),
            title: "实现星图画布与标签定位".to_string(),
            project_name: "Trine".to_string(),
            workspace_path: Some("/home/xebron/develop/Trine".to_string()),
            owner: PlanetId::Executor,
            track: Track::Track2Executor,
            status: TaskStatus::InProgress,
            progress: 68,
            rework_count: 0,
            receipt_hash: None,
            updated_at: now,
        },
        TaskItem {
            task_id: "tsk-102".to_string(),
            title: "修复限流器并发计数 condition".to_string(),
            project_name: "api-gateway".to_string(),
            workspace_path: Some("/home/xebron/develop/api-gateway".to_string()),
            owner: PlanetId::Executor,
            track: Track::Track2Executor,
            status: TaskStatus::InProgress,
            progress: 45,
            rework_count: 1,
            receipt_hash: None,
            updated_at: now - Duration::seconds(30),
        },
        TaskItem {
            task_id: "tsk-103".to_string(),
            title: "Approve instrument-grade color hierarchy".to_string(),
            project_name: "Trine".to_string(),
            workspace_path: Some("/home/xebron/develop/Trine".to_string()),
            owner: PlanetId::Advisor,
            track: Track::Track0Direct,
            status: TaskStatus::DoneUnverified,
            progress: 90,
            rework_count: 0,
            receipt_hash: Some("a81f29d04c11".to_string()),
            updated_at: now - Duration::seconds(15),
        },
    ];

    let dispatches = vec![
        DispatchEvent {
            event_id: "ev-1".to_string(),
            source: PlanetId::Hub,
            target: PlanetId::Executor,
            kind: DispatchKind::Dispatch,
            project_name: "Trine".to_string(),
            summary: "优化轨道遮挡与卫星点击判定".to_string(),
            active: true,
            receipt_hash: None,
            at: now - Duration::seconds(90),
        },
        DispatchEvent {
            event_id: "ev-2".to_string(),
            source: PlanetId::Hub,
            target: PlanetId::Advisor,
            kind: DispatchKind::Consult,
            project_name: "Trine".to_string(),
            summary: "visual_or_tone review (2.1 KB brief)".to_string(),
            active: true,
            receipt_hash: None,
            at: now - Duration::seconds(42),
        },
        DispatchEvent {
            event_id: "ev-3".to_string(),
            source: PlanetId::Executor,
            target: PlanetId::Hub,
            kind: DispatchKind::Receipt,
            project_name: "api-gateway".to_string(),
            summary: "Unit tests green (14/14), awaiting SHA-256 verify".to_string(),
            active: false,
            receipt_hash: Some("9f4b12e80c31".to_string()),
            at: now - Duration::seconds(210),
        },
    ];

    let gates = vec![GateRecord {
        event_id: "gate-1".to_string(),
        gate: "visual_or_tone".to_string(),
        project_name: "Trine".to_string(),
        reason: "确认星图配色和文字对比度".to_string(),
        override_used: false,
        at: now - Duration::minutes(12),
    }];

    let cost = CostSummary {
        actual_usd_today: 4.71,
        baseline_opus_usd_today: 26.40,
        saved_usd_today: 21.69,
        tokens_hub_today: 184_200,
        tokens_executor_today: 912_500,
        tokens_advisor_today: 28_400,
    };

    TrineSnapshot {
        is_demo: true,
        server_time: now,
        quotas,
        satellites,
        tasks,
        dispatches,
        gates,
        cost,
    }
}
