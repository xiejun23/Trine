use crate::{ProviderProfile, TrineStore};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_AGE_SECONDS: i64 = 600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Window {
    pub label: String,
    /// None is reserved for a window explicitly reported as unlimited.
    pub remaining_pct: Option<f32>,
    pub resets_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_models: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Pool {
    pub label: String,
    pub windows: Vec<Window>,
    pub synced_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

impl Pool {
    pub fn fresh(&self, now: DateTime<Utc>) -> bool {
        self.synced_at
            .is_some_and(|at| (0..MAX_AGE_SECONDS).contains(&(now - at).num_seconds()))
    }

    pub fn limiting_window(&self, now: DateTime<Utc>, model: &str) -> Option<&Window> {
        if !self.fresh(now) {
            return None;
        }
        self.windows
            .iter()
            .filter(|w| w.remaining_pct.is_some() && w.resets_at.is_none_or(|t| t > now))
            .filter(|w| {
                !w.excluded_models
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(model))
            })
            .min_by(|a, b| a.remaining_pct.partial_cmp(&b.remaining_pct).unwrap())
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Subscriptions {
    pub checked_at: Option<DateTime<Utc>>,
    pub pools: BTreeMap<String, Pool>,
    pub bindings: BTreeMap<String, String>,
}

impl Subscriptions {
    pub fn pool(&self, profile: &ProviderProfile) -> Option<&Pool> {
        let id = profile
            .quota_pool
            .as_ref()
            .or_else(|| self.bindings.get(&profile.id))
            .or_else(|| self.bindings.get(profile.parent_id()?))?;
        self.pools.get(id)
    }

    pub fn read(conn: &Connection) -> anyhow::Result<Self> {
        let mut book = conn
            .query_row(
                "SELECT value FROM kv_state WHERE key='subscriptions'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .map(|json| serde_json::from_str::<Self>(&json))
            .transpose()?
            .unwrap_or_default();
        let mut stmt = conn.prepare("SELECT key,value FROM kv_state WHERE key LIKE 'import.%'")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let pool: Pool = serde_json::from_str(&row.get::<_, String>(1)?)?;
            book.pools.insert(row.get(0)?, pool);
        }
        Ok(book)
    }
}

impl TrineStore {
    pub fn subscriptions(&self) -> anyhow::Result<Subscriptions> {
        Subscriptions::read(&self.conn.lock().expect("store mutex poisoned"))
    }

    pub fn save_subscriptions(&self, mut book: Subscriptions) -> anyhow::Result<()> {
        // Status line imports can race a network refresh from another process.
        book.pools.retain(|id, _| !id.starts_with("import."));
        self.write_quota_state("subscriptions", &book)
    }

    pub fn import_pool(&self, id: &str, pool: Pool) -> anyhow::Result<()> {
        anyhow::ensure!(
            !id.is_empty()
                && id.len() <= 64
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
            "Invalid quota pool id"
        );
        anyhow::ensure!(
            !pool.windows.is_empty()
                && pool.windows.iter().all(|w| {
                    !w.label.trim().is_empty()
                        && w.remaining_pct.is_none_or(|p| (0.0..=100.0).contains(&p))
                }),
            "Invalid quota windows"
        );
        self.write_quota_state(&format!("import.{id}"), &pool)
    }

    fn write_quota_state(&self, key: &str, value: &impl Serialize) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT OR REPLACE INTO kv_state(key,value) VALUES (?1,?2)",
            [key, &serde_json::to_string(value)?],
        )?;
        Ok(())
    }
}
