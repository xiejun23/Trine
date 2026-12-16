mod usage;
pub use usage::Usage;

use crate::config::TrineConfig;
use crate::model::{
    CostSummary, DispatchEvent, GateRecord, PlanetId, PlanetQuota, Satellite, TaskItem,
    TrineSnapshot,
};
use crate::routing::{evaluate_gate_budget, GateBudget};
use chrono::Utc;
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct TrineStore {
    data_dir: PathBuf,
    pub(crate) conn: Mutex<Connection>,
}

impl TrineStore {
    pub fn open(data_dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("trine.db");
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS daily_usage (
                day TEXT NOT NULL,
                provider TEXT NOT NULL,
                planet TEXT NOT NULL,
                input INTEGER NOT NULL,
                output INTEGER NOT NULL,
                usd REAL NOT NULL,
                PRIMARY KEY (day, provider, planet)
            );
            CREATE TABLE IF NOT EXISTS kv_state (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS gates (
                event_id TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS gates_at ON gates(at);
            CREATE TABLE IF NOT EXISTS dispatches (
                event_id TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS satellites (
                id TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS coding_outcomes (
                satellite_id TEXT PRIMARY KEY,
                project TEXT NOT NULL,
                high_risk INTEGER NOT NULL,
                payload TEXT NOT NULL,
                at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS coding_project ON coding_outcomes(project,high_risk,at DESC);
            ",
        )?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            conn: Mutex::new(conn),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn load_config(&self) -> anyhow::Result<TrineConfig> {
        TrineConfig::load_or_default(&self.data_dir)
    }

    pub fn save_config(&self, cfg: &TrineConfig) -> anyhow::Result<()> {
        cfg.save(&self.data_dir)
    }

    pub fn update_config(
        &self,
        update: impl FnOnce(&mut TrineConfig) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut config = self.load_config()?;
        update(&mut config)?;
        self.save_config(&config)?;
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_satellite(&self, sat: &Satellite) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        Self::write_satellite(&conn, sat)
    }

    fn write_satellite(conn: &Connection, sat: &Satellite) -> anyhow::Result<()> {
        let payload = serde_json::to_string(sat)?;
        conn.execute(
            "INSERT INTO satellites (id, payload, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
            params![sat.id, payload, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn remove_satellite(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute("DELETE FROM satellites WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_satellites(&self) -> anyhow::Result<Vec<Satellite>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT payload FROM satellites ORDER BY updated_at DESC LIMIT 64")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows.flatten() {
            if let Ok(sat) = serde_json::from_str::<Satellite>(&r) {
                out.push(sat);
            }
        }
        Ok(out)
    }

    pub fn append_dispatch(&self, ev: &DispatchEvent) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        Self::write_dispatch(&conn, ev)
    }

    pub fn save_dispatch(
        &self,
        sat: &Satellite,
        event: &DispatchEvent,
        receipt: Option<&DispatchEvent>,
    ) -> anyhow::Result<()> {
        self.save_outcome(sat, event, receipt, None)
    }

    pub fn save_outcome(
        &self,
        sat: &Satellite,
        event: &DispatchEvent,
        receipt: Option<&DispatchEvent>,
        outcome: Option<&crate::history::Outcome>,
    ) -> anyhow::Result<()> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction()?;
        Self::write_satellite(&tx, sat)?;
        Self::write_dispatch(&tx, event)?;
        if let Some(receipt) = receipt {
            Self::write_dispatch(&tx, receipt)?;
            if let Some(outcome) = outcome {
                tx.execute(
                    "INSERT OR IGNORE INTO coding_outcomes(satellite_id, project, high_risk, payload, at)
                     VALUES (?1,?2,?3,?4,?5)",
                    params![sat.id,sat.project_name,outcome.high_risk,serde_json::to_string(outcome)?,receipt.at.timestamp()],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn write_dispatch(conn: &Connection, ev: &DispatchEvent) -> anyhow::Result<()> {
        let payload = serde_json::to_string(ev)?;
        conn.execute(
            "INSERT OR REPLACE INTO dispatches (event_id, payload, at) VALUES (?1, ?2, ?3)",
            params![ev.event_id, payload, ev.at.to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn list_dispatches(&self, limit: usize) -> anyhow::Result<Vec<DispatchEvent>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn.prepare("SELECT payload FROM dispatches ORDER BY at DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows.flatten() {
            if let Ok(ev) = serde_json::from_str::<DispatchEvent>(&r) {
                out.push(ev);
            }
        }
        Ok(out)
    }

    pub fn append_gate(&self, rec: &GateRecord) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        Self::write_gate(&conn, rec)
    }

    fn write_gate(conn: &Connection, rec: &GateRecord) -> anyhow::Result<()> {
        let payload = serde_json::to_string(rec)?;
        conn.execute(
            "INSERT OR REPLACE INTO gates (event_id, payload, at) VALUES (?1, ?2, ?3)",
            params![rec.event_id, payload, rec.at.to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn list_gates(&self, limit: usize) -> anyhow::Result<Vec<GateRecord>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn.prepare("SELECT payload FROM gates ORDER BY at DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows.flatten() {
            if let Ok(g) = serde_json::from_str::<GateRecord>(&r) {
                out.push(g);
            }
        }
        Ok(out)
    }

    fn recent_gates(
        conn: &Connection,
        config: &TrineConfig,
        now: chrono::DateTime<Utc>,
    ) -> anyhow::Result<Vec<GateRecord>> {
        let start = now - chrono::Duration::seconds(config.advisor_gates.window_seconds);
        let mut stmt = conn.prepare("SELECT payload FROM gates WHERE at >= ?1 ORDER BY at DESC")?;
        let rows = stmt.query_map([start.to_rfc3339()], |row| row.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    // Multiple IDEs can run independent MCP processes against the same file.
    pub fn reserve_gate(
        &self,
        config: &TrineConfig,
        record: &GateRecord,
    ) -> anyhow::Result<Option<GateBudget>> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let now = Utc::now();
        let (_, quotas) = usage::ledger(&tx, config, now)?;
        let gates = Self::recent_gates(&tx, config, now)?;
        let budget = evaluate_gate_budget(&quotas, &gates, config, now);
        if budget.remaining == 0 && !record.override_used {
            return Ok(Some(budget));
        }
        Self::write_gate(&tx, record)?;
        tx.commit()?;
        Ok(None)
    }

    pub fn release_gate(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute("DELETE FROM gates WHERE event_id = ?1", [id])?;
        Ok(())
    }

    pub fn snapshot(&self) -> anyhow::Result<TrineSnapshot> {
        self.snapshot_for(&self.load_config()?)
    }

    pub fn snapshot_for(&self, config: &TrineConfig) -> anyhow::Result<TrineSnapshot> {
        let now = Utc::now();
        let (cost, quotas, gates) = {
            let conn = self.conn.lock().expect("store mutex poisoned");
            let (cost, quotas) = usage::ledger(&conn, config, now)?;
            (cost, quotas, Self::recent_gates(&conn, config, now)?)
        };
        Ok(TrineSnapshot {
            is_demo: false,
            server_time: now,
            quotas,
            satellites: self.list_satellites()?,
            tasks: Vec::<TaskItem>::new(),
            dispatches: self.list_dispatches(20)?,
            gates,
            cost,
        })
    }
}
