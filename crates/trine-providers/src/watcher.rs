use chrono::Utc;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use trine_core::{PlanetId, Satellite, SatelliteStatus, TrineConfig, TrineSnapshot, TrineStore};

/// Merge observed sessions with tracked tasks in the same way for CLI, HTTP, and MCP.
pub fn live_snapshot(store: &TrineStore, config: &TrineConfig) -> anyhow::Result<TrineSnapshot> {
    let mut snapshot = store.snapshot_for(config)?;
    for sat in &mut snapshot.satellites {
        if sat.status == SatelliteStatus::Running && sat.source == "mcp-dispatch" {
            sat.elapsed_secs = (snapshot.server_time - sat.started_at).num_seconds().max(0) as u64;
        }
    }
    for watched in scan_local_satellites(config) {
        if !snapshot.satellites.iter().any(|s| s.id == watched.id) {
            snapshot.satellites.push(watched);
        }
    }
    Ok(snapshot)
}

/// Read only session file names and timestamps. A date folder cannot identify a workspace.
pub fn scan_local_satellites(config: &TrineConfig) -> Vec<Satellite> {
    let mut found = Vec::new();
    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fresh_window = config.watchers.active_fresh_seconds;

    let Some(home) = dirs::home_dir() else {
        return found;
    };

    if config.watchers.watch_codex_sessions {
        let codex_dir = home.join(".codex").join("sessions");
        scan_codex(&codex_dir, 0, now_epoch, fresh_window, &mut found);
        found.sort_by_key(|s| s.elapsed_secs);
        found.truncate(64);
    }

    if config.watchers.watch_claude_code {
        let claude_dir = home.join(".claude").join("projects");
        scan_claude_projects(&claude_dir, now_epoch, fresh_window, &mut found);
    }

    found
}

fn session_id(path: &Path) -> String {
    let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
    format!("{digest:x}")[..16].to_string()
}

fn scan_codex(dir: &Path, depth: u8, now_epoch: u64, fresh_window: u64, out: &mut Vec<Satellite>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth < 3 {
            scan_codex(&path, depth + 1, now_epoch, fresh_window, out);
            continue;
        }
        if !kind.is_file() || path.extension().is_none_or(|ext| ext != "jsonl") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now_epoch.saturating_sub(mtime) <= fresh_window {
            let id = session_id(&path);
            out.push(Satellite {
                id: format!("codex-watcher-{id}"),
                planet: PlanetId::Executor,
                project_name: "Codex".into(),
                workspace_path: None,
                label: format!("本机会话 {}", &id[..8]),
                provider_id: "codex-cli".into(),
                model: "codex".into(),
                status: SatelliteStatus::Running,
                source: "codex-watcher".into(),
                task_id: None,
                started_at: chrono::DateTime::from_timestamp(mtime as i64, 0)
                    .unwrap_or_else(Utc::now),
                elapsed_secs: now_epoch.saturating_sub(mtime),
                log_tail: vec![
                    "[codex-watcher] 检测到近期会话活动，计时为距上次更新的时长。".into(),
                ],
                modified_files: Vec::new(),
                verified_hash: None,
            });
        }
    }
}

/// Claude Code stores per-project folders under `~/.claude/projects/<encoded-workspace-path>/`.
/// The encoded path is a best-effort hint when project names contain hyphens.
fn scan_claude_projects(
    projects_dir: &Path,
    now_epoch: u64,
    fresh_window: u64,
    out: &mut Vec<Satellite>,
) {
    let Ok(rd) = std::fs::read_dir(projects_dir) else {
        return;
    };
    for entry in rd.flatten().take(64) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let newest_mtime = newest_file_mtime(&path);
        if newest_mtime == 0 || now_epoch.saturating_sub(newest_mtime) > fresh_window {
            continue;
        }
        let encoded = entry.file_name().to_string_lossy().to_string();
        let project_name = encoded
            .split('-')
            .rfind(|s| !s.is_empty())
            .unwrap_or(&encoded)
            .to_string();
        let decoded_path = PathBuf::from(encoded.replace('-', "/"));
        out.push(Satellite {
            id: format!("claude-proj-{}", session_id(&path)),
            planet: PlanetId::Advisor,
            project_name: project_name.clone(),
            workspace_path: Some(decoded_path.to_string_lossy().to_string()),
            label: format!("Claude Code in {project_name}"),
            provider_id: "claude-opus".to_string(),
            model: "claude".to_string(),
            status: SatelliteStatus::Running,
            source: "claude-watcher".to_string(),
            task_id: None,
            started_at: Utc::now(),
            elapsed_secs: now_epoch.saturating_sub(newest_mtime),
            log_tail: vec![format!(
                "[claude-watcher] active project directory: {project_name}"
            )],
            modified_files: Vec::new(),
            verified_hash: None,
        });
    }
}

fn newest_file_mtime(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter_map(|e| e.metadata().ok())
        .filter_map(|m| m.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_rollouts_under_date_folders_are_found_once() {
        let root = std::env::temp_dir().join(format!("trine-sessions-{}", std::process::id()));
        let day = root.join("2026/12/15");
        std::fs::create_dir_all(&day).unwrap();
        for name in ["rollout-one.jsonl", "rollout-two.jsonl", "ignored.txt"] {
            std::fs::File::create(day.join(name)).unwrap();
        }
        let mut sessions = Vec::new();
        scan_codex(&root, 0, Utc::now().timestamp() as u64, 60, &mut sessions);
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(sessions.len(), 2);
        assert_ne!(sessions[0].id, sessions[1].id);
    }
}
