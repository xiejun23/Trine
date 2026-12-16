use crate::{store::Usage, PlanetId, TrineConfig, TrineStore};
use chrono::{Duration, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MIN_SAMPLES: usize = 3;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Model {
    pub provider: String,
    pub model: String,
}

/// Ordered by PlanetId::ALL. Only observed triples can be replayed.
pub type Combination = [Model; 3];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Verified,
    ApprovedDraft,
    Rejected,
}

#[derive(Serialize, Deserialize)]
pub struct Outcome {
    pub high_risk: bool,
    pub models: Combination,
    pub verdict: Verdict,
    pub repaired: bool,
    pub tokens: Option<u64>,
    pub elapsed_ms: u64,
}

#[derive(Default, Serialize)]
pub struct Performance {
    pub samples: usize,
    pub verified: usize,
    pub approved_drafts: usize,
    pub repairs: usize,
    pub avg_tokens: Option<u64>,
    pub avg_ms: u64,
}

impl Performance {
    fn add(&mut self, outcome: &Outcome) {
        match outcome.verdict {
            Verdict::Verified => self.verified += 1,
            Verdict::ApprovedDraft => self.approved_drafts += 1,
            Verdict::Rejected => (),
        }
        self.repairs += usize::from(outcome.repaired);
        self.avg_ms += outcome.elapsed_ms;
        let total = if self.samples == 0 {
            Some(0)
        } else {
            self.avg_tokens
        };
        self.avg_tokens = total.zip(outcome.tokens).map(|(a, b)| a.saturating_add(b));
        self.samples += 1;
    }

    fn finish(&mut self) {
        self.avg_ms /= self.samples as u64;
        self.avg_tokens = self.avg_tokens.map(|n| n / self.samples as u64);
    }
}

#[derive(Serialize)]
pub struct Candidate {
    pub models: Combination,
    pub stats: Performance,
    pub score: f64,
    pub excluded: Option<&'static str>,
}

fn eligibility(
    config: &TrineConfig,
    usage: &Usage,
    models: &Combination,
    stats: &Performance,
) -> Option<&'static str> {
    if stats.samples < MIN_SAMPLES {
        return Some("insufficient_samples");
    }
    if (stats.verified + stats.approved_drafts) * 2 <= stats.samples {
        return Some("low_pass_rate");
    }
    for (role, model) in PlanetId::ALL.into_iter().zip(models) {
        let Some(profile) = config
            .provider_chain(role)
            .into_iter()
            .find(|p| p.id == model.provider && p.model == model.model)
        else {
            return Some("outside_chain");
        };
        let quota = usage.quota(role, profile);
        if quota.remaining_pct == Some(0.0) {
            return Some("exhausted");
        }
        if quota
            .remaining_pct
            .is_some_and(|pct| pct < config.bindings[&role].breaker_threshold_pct)
        {
            return Some("low_quota");
        }
    }
    None
}

#[derive(Serialize)]
pub struct Selection {
    pub project: String,
    pub high_risk: bool,
    pub candidates: Vec<Candidate>,
    pub recommended: Option<Combination>,
    pub reason: &'static str,
    pub min_samples: usize,
}

impl Selection {
    fn rank(
        project: &str,
        high_risk: bool,
        config: &TrineConfig,
        usage: &Usage,
        outcomes: Vec<Outcome>,
    ) -> Self {
        let mut groups = BTreeMap::<Combination, Performance>::new();
        for outcome in outcomes {
            groups
                .entry(outcome.models.clone())
                .or_default()
                .add(&outcome);
        }
        let mut candidates: Vec<_> = groups
            .into_iter()
            .map(|(models, mut stats)| {
                stats.finish();
                let excluded = eligibility(config, usage, &models, &stats);
                Candidate {
                    models,
                    stats,
                    score: 0.0,
                    excluded,
                }
            })
            .collect();
        // Compare token costs only when all eligible triples reported complete usage.
        let comparable = candidates
            .iter()
            .filter(|c| c.excluded.is_none())
            .all(|c| c.stats.avg_tokens.is_some());
        for candidate in &mut candidates {
            let s = &candidate.stats;
            let n = s.samples as f64;
            let quality = (1.0 + s.verified as f64 + 0.65 * s.approved_drafts as f64) / (n + 2.0);
            let token_cost = if comparable {
                let tokens = s.avg_tokens.unwrap_or_default() as f64;
                0.05 * tokens / (tokens + 4000.0)
            } else {
                0.0
            };
            let ms = s.avg_ms as f64;
            candidate.score =
                quality - 0.12 * s.repairs as f64 / n - token_cost - 0.02 * ms / (ms + 30000.0);
        }
        candidates.sort_by(|a, b| {
            a.excluded
                .is_some()
                .cmp(&b.excluded.is_some())
                .then_with(|| b.score.total_cmp(&a.score))
        });
        let comparable_groups = candidates
            .iter()
            .filter(|c| c.stats.samples >= MIN_SAMPLES)
            .count();
        let best = candidates
            .first()
            .filter(|c| c.excluded.is_none() && comparable_groups >= 2);
        let recommended = best.map(|c| c.models.clone());
        let reason = if !config.auto_select {
            "manual"
        } else if comparable_groups < 2 {
            "insufficient_samples"
        } else if best.is_none() {
            "no_eligible_combination"
        } else {
            "history"
        };
        Self {
            project: project.to_owned(),
            high_risk,
            candidates,
            recommended,
            reason,
            min_samples: MIN_SAMPLES,
        }
    }

    pub fn apply(&self, config: &mut TrineConfig) {
        if self.reason != "history" {
            return;
        }
        if let Some(models) = &self.recommended {
            for (planet, model) in PlanetId::ALL.into_iter().zip(models) {
                let Some(binding) = config.bindings.get_mut(&planet) else {
                    continue;
                };
                if model.provider == binding.primary_provider_id {
                    continue;
                }
                binding
                    .fallback_provider_ids
                    .retain(|id| id != &model.provider);
                let previous =
                    std::mem::replace(&mut binding.primary_provider_id, model.provider.clone());
                binding.fallback_provider_ids.insert(0, previous);
            }
        }
    }
}

impl TrineStore {
    pub fn selection(
        &self,
        config: &TrineConfig,
        project: &str,
        high_risk: bool,
    ) -> anyhow::Result<Selection> {
        let usage = self.usage()?;
        self.select_with_usage(config, &usage, project, high_risk)
    }

    fn select_with_usage(
        &self,
        config: &TrineConfig,
        usage: &Usage,
        project: &str,
        high_risk: bool,
    ) -> anyhow::Result<Selection> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT payload FROM coding_outcomes
            WHERE project=?1 AND high_risk=?2 AND at>=?3 ORDER BY at DESC, rowid DESC LIMIT 100",
        )?;
        let since = (Utc::now() - Duration::days(90)).timestamp();
        let rows = stmt.query_map(params![project, high_risk, since], |row| {
            row.get::<_, String>(0)
        })?;
        let outcomes = rows
            .map(|r| Ok(serde_json::from_str(&r?)?))
            .collect::<anyhow::Result<_>>()?;
        Ok(Selection::rank(project, high_risk, config, usage, outcomes))
    }

    pub fn recent_selections(&self, config: &TrineConfig) -> anyhow::Result<Vec<Selection>> {
        let scopes = {
            let conn = self.conn.lock().expect("store mutex poisoned");
            let mut stmt = conn.prepare(
                "SELECT project,high_risk FROM coding_outcomes WHERE at>=?1
                GROUP BY project,high_risk ORDER BY MAX(at) DESC LIMIT 12",
            )?;
            let rows = stmt.query_map([(Utc::now() - Duration::days(90)).timestamp()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let usage = self.usage()?;
        scopes
            .into_iter()
            .map(|(name, risk)| self.select_with_usage(config, &usage, &name, risk))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_verification_then_lower_reported_token_cost() {
        let config = TrineConfig::default();
        let observations = |index: usize, tokens: u64, verified: bool| {
            let models = PlanetId::ALL.map(|role| {
                let provider =
                    config.provider_chain(role)[if role == PlanetId::Executor { index } else { 0 }];
                Model {
                    provider: provider.id.clone(),
                    model: provider.model.clone(),
                }
            });
            (0..3).map(move |_| Outcome {
                high_risk: false,
                models: models.clone(),
                repaired: false,
                tokens: Some(tokens),
                elapsed_ms: 500,
                verdict: if verified {
                    Verdict::Verified
                } else {
                    Verdict::ApprovedDraft
                },
            })
        };
        let data = observations(0, 20000, true)
            .chain(observations(1, 1500, true))
            .chain(observations(2, 20, false))
            .collect();
        let selection = Selection::rank("app", false, &config, &Usage::default(), data);
        assert_eq!(selection.recommended.unwrap()[1].provider, "codex-cli");
        assert_eq!(selection.candidates[1].models[1].provider, "deepseek-v3");
    }
}
