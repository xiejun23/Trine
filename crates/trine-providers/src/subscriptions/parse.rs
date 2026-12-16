use chrono::{DateTime, Utc};
use serde_json::Value;
use trine_core::subscriptions::Window;

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim_end_matches('%').parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn time(value: &Value) -> Option<DateTime<Utc>> {
    if let Some(n) = value.as_i64().filter(|v| *v > 0) {
        return if n > 10_000_000_000 {
            DateTime::from_timestamp_millis(n)
        } else {
            DateTime::from_timestamp(n, 0)
        };
    }
    value.as_str()?.parse().ok()
}

fn used(label: &str, percent: f64, reset: &Value) -> Window {
    Window {
        label: label.to_owned(),
        remaining_pct: Some((100.0 - percent).clamp(0.0, 100.0) as f32),
        resets_at: time(reset),
        excluded_models: vec![],
    }
}

pub(super) fn minimax(data: &Value) -> Vec<Window> {
    if data["base_resp"]["status_code"] != 0 {
        return vec![];
    }
    let Some(pool) = data["model_remains"]
        .as_array()
        .and_then(|models| models.iter().find(|m| m["model_name"] == "general"))
    else {
        return vec![];
    };
    [
        ("interval", "5 小时", "end_time"),
        ("weekly", "每周", "weekly_end_time"),
    ]
    .into_iter()
    .filter_map(|(key, label, reset)| {
        let status = pool[format!("current_{key}_status")].as_i64()?;
        let pct = match status {
            1 => number(&pool[format!("current_{key}_used_percent")])?,
            2 => 100.0,
            3 => {
                return Some(Window {
                    label: label.into(),
                    remaining_pct: None,
                    resets_at: None,
                    excluded_models: vec![],
                })
            }
            _ => return None,
        };
        let mut window = used(label, pct, &pool[reset]);
        if key == "interval" {
            // These models only debit the weekly window of the shared plan.
            window.excluded_models = vec!["MiniMax-M4".into(), "DeepSeek-V4.1-Flash".into()];
        }
        Some(window)
    })
    .collect()
}

pub(super) fn glm(data: &Value) -> Vec<Window> {
    data["data"]["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["type"] == "TOKENS_LIMIT")
        .filter_map(|entry| {
            Some(used(
                "Token",
                number(&entry["percentage"])?,
                &entry["nextResetTime"],
            ))
        })
        .collect()
}

pub(super) fn kimi(data: &Value) -> Vec<Window> {
    [
        ("limit_5h", "5 小时"),
        ("limit_7d", "每周"),
        ("limit_month_total", "月总量"),
        ("limit_month_code", "月编码"),
    ]
    .into_iter()
    .filter_map(|(key, label)| {
        let w = &data["usages"][key];
        Some(used(
            label,
            number(&w["used_ratio"])? * 100.0,
            &w["reset_time"],
        ))
    })
    .collect()
}

pub(super) fn agy(data: &Value, prefix: &str) -> Vec<Window> {
    data["command"]["data"]["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["buckets"].as_array().into_iter().flatten())
        .filter_map(|entry| {
            let window = entry["id"].as_str()?.strip_prefix(prefix)?;
            let fraction = number(&entry["remaining_fraction"])?;
            if fraction > 1.0 {
                return None;
            }
            Some(Window {
                label: match window {
                    "5h" => "5 小时",
                    "weekly" => "每周",
                    other => other,
                }
                .to_owned(),
                remaining_pct: Some((fraction * 100.0) as f32),
                resets_at: time(&entry["reset_time"]),
                excluded_models: vec![],
            })
        })
        .collect()
}

pub(super) fn codex(data: &Value) -> Vec<Window> {
    let limits = data["rateLimitsByLimitId"]
        .get("codex")
        .unwrap_or(&data["rateLimits"]);
    let mut windows: Vec<_> = [("primary", "主窗口"), ("secondary", "次窗口")]
        .into_iter()
        .filter_map(|(key, default)| {
            let entry = &limits[key];
            let label = match entry["windowDurationMins"].as_u64() {
                Some(300) => "5 小时".into(),
                Some(10080) => "每周".into(),
                Some(mins) => format!("{mins} 分钟"),
                None => default.to_owned(),
            };
            Some(used(
                &label,
                number(&entry["usedPercent"])?,
                &entry["resetsAt"],
            ))
        })
        .collect();
    if data["ordinaryUsageAllowed"] == false {
        windows.push(used("常规用量受限", 100.0, &Value::Null));
    }
    windows
}

pub fn claude_windows(data: &Value) -> Vec<Window> {
    [
        ("five_hour", "5 小时"),
        ("seven_day", "每周"),
        ("spend_limit", "消费上限"),
    ]
    .into_iter()
    .filter_map(|(key, label)| {
        let entry = &data["rate_limits"][key];
        Some(used(
            label,
            number(&entry["used_percentage"])?,
            &entry["resets_at"],
        ))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use trine_core::subscriptions::Pool;

    #[test]
    fn minimax_honors_unlimited_exhausted_and_weekly_only_models() {
        let data = json!({"base_resp":{"status_code":0},"model_remains":[
            {"model_name":"video","current_interval_status":1,"current_interval_used_percent":"75%"},
            {"model_name":"general","current_interval_status":2,"current_interval_used_percent":"99%",
             "current_weekly_status":3,"current_weekly_used_percent":"0%"}
        ]});
        let now = Utc::now();
        let mut pool = Pool {
            windows: minimax(&data),
            synced_at: Some(now),
            ..Pool::default()
        };
        assert_eq!(pool.windows.len(), 2);
        assert_eq!(pool.windows[1].remaining_pct, None);
        assert_eq!(
            pool.limiting_window(now, "MiniMax-M3")
                .unwrap()
                .remaining_pct,
            Some(0.0)
        );
        assert!(pool.limiting_window(now, "minimax-m4").is_none());
        pool.windows[1].remaining_pct = Some(52.0);
        assert_eq!(
            pool.limiting_window(now, "MiniMax-M4")
                .unwrap()
                .remaining_pct,
            Some(52.0)
        );
        assert!(minimax(&json!({"base_resp":{"status_code":1016}})).is_empty());
    }

    #[test]
    fn distinct_groups_and_window_units() {
        let agy_data = json!({"command":{"data":{"groups":[{"buckets":[
            {"id":"3p-weekly","remaining_fraction":1},
            {"id":"gemini-5h","remaining_fraction":0.23,"reset_time":"2026-12-20T10:11:52Z"},
            {"id":"gemini-weekly","remaining_fraction":-1}
        ]}]}}});
        let gemini = agy(&agy_data, "gemini-");
        assert_eq!(gemini.len(), 1);
        assert_eq!(gemini[0].remaining_pct, Some(23.0));
        assert!(gemini[0].resets_at.is_some());
        assert_eq!(agy(&agy_data, "3p-")[0].remaining_pct, Some(100.0));
        let glm_data = json!({"data":{"limits":[
            {"type":"TIME_LIMIT","percentage":100},
            {"type":"TOKENS_LIMIT","percentage":34,"nextResetTime":1797350400000_i64}
        ]}});
        let limits = glm(&glm_data);
        assert_eq!(limits.len(), 1);
        assert_eq!(limits[0].remaining_pct, Some(66.0));
        assert_eq!(limits[0].resets_at.unwrap().timestamp(), 1797350400);
        let kimi_data =
            json!({"usages":{"limit_5h":{"used_ratio":"0.4"},"limit_7d":{"used_ratio":1.0}}});
        let limits = kimi(&kimi_data);
        assert_eq!(limits[0].remaining_pct, Some(60.0));
        assert_eq!(limits[1].remaining_pct, Some(0.0));
    }

    #[test]
    fn missing_credentials_and_context_percent_are_not_quota() {
        let data = json!({"context_window":{"used_percentage":20}});
        assert!(claude_windows(&data).is_empty());
        assert!(codex(&Value::Null).is_empty());
        let claude = claude_windows(
            &json!({"rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":1797350400}}}),
        );
        assert_eq!(claude[0].remaining_pct, Some(76.5));
        assert_eq!(claude[0].resets_at.unwrap().timestamp(), 1797350400);
        let windows = codex(
            &json!({"ordinaryUsageAllowed":false,"rateLimitsByLimitId":{"codex":{
            "primary":{"usedPercent":33,"windowDurationMins":300},
            "secondary":{"usedPercent":10,"windowDurationMins":10080}}}}),
        );
        assert_eq!(windows[0].remaining_pct, Some(67.0));
        assert_eq!(windows[1].remaining_pct, Some(90.0));
        assert_eq!(windows[2].remaining_pct, Some(0.0));
    }
}
