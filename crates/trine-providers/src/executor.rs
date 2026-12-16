use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionReceipt {
    pub command: Vec<String>,
    pub exit_code: i32,
    pub stdout_tail: Vec<String>,
    pub stderr_tail: Vec<String>,
    pub workspace_hash: String,
    pub verified: bool,
}

/// Runs a non-shell CLI executor command inside `workspace` and computes a deterministic SHA-256 snapshot.
pub async fn run_cli_executor(
    command: &[String],
    workspace: &Path,
    verify_cmd: Option<&[String]>,
) -> Result<ExecutionReceipt> {
    if command.is_empty() {
        return Err(anyhow!("Empty executor command"));
    }

    let out = Command::new(&command[0])
        .args(&command[1..])
        .current_dir(workspace)
        .kill_on_drop(true)
        .output()
        .await
        .with_context(|| format!("Failed to launch {}", command[0]))?;

    let exit_code = out.status.code().unwrap_or(-1);
    let stdout_tail = tail_lines(&String::from_utf8_lossy(&out.stdout), 24);
    let stderr_tail = tail_lines(&String::from_utf8_lossy(&out.stderr), 16);

    let verified = if exit_code == 0 {
        if let Some(vcmd) = verify_cmd.filter(|v| !v.is_empty()) {
            let vout = Command::new(&vcmd[0])
                .args(&vcmd[1..])
                .current_dir(workspace)
                .kill_on_drop(true)
                .output()
                .await?;
            vout.status.success()
        } else {
            false
        }
    } else {
        false
    };

    let workspace_hash = compute_workspace_hash(workspace)?;

    Ok(ExecutionReceipt {
        command: command.to_vec(),
        exit_code,
        stdout_tail,
        stderr_tail,
        workspace_hash,
        verified,
    })
}

/// Deterministic lightweight workspace fingerprint (relative paths + byte lengths + mtimes).
pub fn compute_workspace_hash(workspace: &Path) -> Result<String> {
    let mut entries: Vec<(String, u64, u128)> = Vec::new();
    collect_files(workspace, workspace, &mut entries, 0)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    for (rel, len, mtime) in entries {
        hasher.update(rel.as_bytes());
        hasher.update(len.to_le_bytes());
        hasher.update(mtime.to_le_bytes());
    }
    let digest = hasher.finalize();
    Ok(format!("{:x}", digest)[..16].to_string())
}

fn collect_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, u64, u128)>,
    depth: usize,
) -> Result<()> {
    if depth > 6 || out.len() > 2000 {
        return Ok(());
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(
            name_str.as_ref(),
            ".git" | "target" | "node_modules" | ".venv" | "dist" | "data"
        ) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                collect_files(root, &path, out, depth + 1)?;
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .to_string();
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                out.push((rel, meta.len(), mtime));
            }
        }
    }
    Ok(())
}

fn tail_lines(text: &str, max: usize) -> Vec<String> {
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let start = lines.len().saturating_sub(max);
    lines[start..].to_vec()
}
