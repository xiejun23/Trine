use super::*;
use crate::{model::QuotaSource, subscriptions::Subscriptions, ProviderProfile};
use chrono::{DateTime, Days};

impl TrineStore {
    pub fn record_usage(
        &self,
        provider_id: &str,
        planet: PlanetId,
        input: u64,
        output: u64,
        estimated_usd: f64,
    ) -> anyhow::Result<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO daily_usage (day, provider, planet, input, output, usd)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(day, provider, planet) DO UPDATE SET
                input = input + excluded.input, output = output + excluded.output, usd = usd + excluded.usd",
            params![Utc::now().date_naive().to_string(), provider_id, planet.as_str(), input, output, estimated_usd],
        )?;
        Ok(())
    }

    pub fn spent_today(&self, provider_id: &str) -> anyhow::Result<f64> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        Ok(conn.query_row(
            "SELECT coalesce(sum(usd), 0.0) FROM daily_usage WHERE day = ?1 AND provider = ?2",
            params![Utc::now().date_naive().to_string(), provider_id],
            |row| row.get(0),
        )?)
    }
}

#[derive(Default)]
pub struct Usage {
    cost: CostSummary,
    spent: HashMap<String, f64>,
    subscriptions: Subscriptions,
    now: DateTime<Utc>,
}

impl TrineStore {
    pub fn usage(&self) -> anyhow::Result<Usage> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        Usage::read(&conn, Utc::now())
    }
}

impl Usage {
    fn read(conn: &Connection, now: DateTime<Utc>) -> anyhow::Result<Self> {
        let mut cost = CostSummary::default();
        let mut spent = HashMap::<String, f64>::new();
        let mut statement = conn.prepare(
            "SELECT provider, planet, input, output, usd FROM daily_usage WHERE day = ?1",
        )?;
        let mut rows = statement.query(params![now.date_naive().to_string()])?;
        while let Some(row) = rows.next()? {
            let provider: String = row.get(0)?;
            let role: String = row.get(1)?;
            let input: u64 = row.get(2)?;
            let output: u64 = row.get(3)?;
            let usd: f64 = row.get(4)?;
            *spent.entry(provider).or_default() += usd;
            cost.actual_usd_today += usd;
            match role.as_str() {
                "hub" => cost.tokens_hub_today += input + output,
                "executor" => cost.tokens_executor_today += input + output,
                "advisor" => cost.tokens_advisor_today += input + output,
                _ => anyhow::bail!("Invalid ledger role"),
            }
        }

        Ok(Self {
            cost,
            spent,
            subscriptions: Subscriptions::read(conn)?,
            now,
        })
    }

    pub fn quota(&self, planet: PlanetId, primary: &ProviderProfile) -> PlanetQuota {
        let mut quota = PlanetQuota::unknown(planet);
        quota.provider_id = Some(primary.id.clone());
        let now = self.now;
        quota.spent_usd_today = *self
            .spent
            .get(primary.parent_id().unwrap_or(&primary.id))
            .unwrap_or(&0.0);
        if let Some(limit) = primary.daily_budget_usd {
            quota.daily_budget_usd = Some(limit);
            quota.remaining_pct = Some(if limit > 0.0 {
                (100.0 * (1.0 - quota.spent_usd_today / limit)).clamp(0.0, 100.0) as f32
            } else {
                0.0
            });
            quota.source = QuotaSource::ApiBudgetLedger;
            quota.window_label = "Trine daily budget (UTC)".into();
            quota.synced_at = Some(now);
            quota.resets_at = Some(
                (now.date_naive() + Days::new(1))
                    .and_time(chrono::NaiveTime::MIN)
                    .and_utc(),
            );
        }
        if let Some(pool) = self.subscriptions.pool(primary) {
            if let Some(window) = pool.limiting_window(now, &primary.model) {
                if quota.remaining_pct.is_none() || window.remaining_pct <= quota.remaining_pct {
                    quota.remaining_pct = window.remaining_pct;
                    quota.source = QuotaSource::SubscriptionWindow;
                    quota.window_label = format!("{} · {}", pool.label, window.label);
                    quota.synced_at = pool.synced_at;
                    quota.resets_at = window.resets_at;
                }
            }
        }
        quota
    }

    pub fn chain<'a>(
        &self,
        config: &'a TrineConfig,
        planet: PlanetId,
    ) -> Vec<(&'a ProviderProfile, PlanetQuota)> {
        let mut chain: Vec<_> = config
            .provider_chain(planet)
            .into_iter()
            .map(|p| (p, self.quota(planet, p)))
            .collect();
        if matches!(planet, PlanetId::Executor | PlanetId::Advisor) && chain.len() > 1 {
            let threshold = config.bindings[&planet].breaker_threshold_pct;
            chain.sort_by_key(|(_, q)| match q.remaining_pct {
                Some(0.0) => 2,
                Some(pct) if pct < threshold => 1,
                _ => 0,
            });
        }
        chain
    }
}

pub(super) fn ledger(
    conn: &Connection,
    config: &TrineConfig,
    now: DateTime<Utc>,
) -> anyhow::Result<(CostSummary, HashMap<PlanetId, PlanetQuota>)> {
    let usage = Usage::read(conn, now)?;
    let mut quotas = HashMap::new();
    for planet in PlanetId::ALL {
        let quota = if planet == PlanetId::Advisor {
            // Evaluate the gate against the candidate that will actually review.
            usage
                .chain(config, planet)
                .into_iter()
                .next()
                .map(|(_, q)| q)
        } else {
            config
                .provider_chain(planet)
                .first()
                .map(|p| usage.quota(planet, p))
        };
        quotas.insert(
            planet,
            quota.unwrap_or_else(|| PlanetQuota::unknown(planet)),
        );
    }
    Ok((usage.cost, quotas))
}
