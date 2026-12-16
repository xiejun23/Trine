use chrono::Utc;
use serde_json::{json, Value};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    process::Command,
    time::timeout,
};
use trine_core::{GateRecord, PlanetId, ProviderKind, TrineConfig, TrineStore};
use uuid::Uuid;

struct TestHome(PathBuf);

impl TestHome {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("trine-{}", Uuid::new_v4())))
    }

    async fn call(&self, tool: &str, arguments: Value) -> Value {
        let mut process = Command::new(env!("CARGO_BIN_EXE_trine-mcp"))
            .env("TRINE_HOME", &self.0)
            .env("NO_PROXY", "127.0.0.1,localhost")
            .env("no_proxy", "127.0.0.1,localhost")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":arguments}});
        let mut stdin = process.stdin.take().unwrap();
        stdin
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        drop(stdin);
        let output = timeout(Duration::from_secs(8), process.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        assert!(output.status.success());
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        if let Some(error) = response.get("error") {
            return json!({"error":error});
        }
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

async fn mock_completion(text: &'static str, expected_limit: u32) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buffer = Vec::new();
        let request = loop {
            assert!(stream.read_buf(&mut buffer).await.unwrap() > 0);
            if let Some(offset) = buffer.windows(4).position(|part| part == b"\r\n\r\n") {
                if let Ok(payload) = serde_json::from_slice::<Value>(&buffer[offset + 4..]) {
                    break payload;
                }
            }
        };
        assert!(buffer.starts_with(b"POST /v1/chat/completions "));
        assert_eq!(request["max_tokens"], expected_limit);
        let body = json!({"choices":[{"message":{"content":text}}],"usage":{"prompt_tokens":40,"completion_tokens":10}}).to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    format!("http://{address}/v1")
}

#[tokio::test]
async fn dispatch_falls_back_on_empty_text_and_accounts_for_both_calls() {
    let home = TestHome::new();
    let mut config = TrineConfig::default();
    let binding = config.bindings.get_mut(&PlanetId::Executor).unwrap();
    binding.fallback_provider_ids = vec!["ollama-local".into()];
    for provider in &mut config.providers {
        provider.api_key_env = None;
        if provider.kind == ProviderKind::OpenAiCompat {
            provider.base_url = Some(
                mock_completion(
                    if provider.id == "deepseek-v3" {
                        " "
                    } else {
                        "answer"
                    },
                    2048,
                )
                .await,
            );
            provider.input_usd_per_m = 1.0;
            provider.output_usd_per_m = 2.0;
            provider.daily_budget_usd = Some(0.00006);
        }
    }
    config.save(&home.0).unwrap();
    let request = json!({"project_name":"one","goal":"test"});
    let response = home.call("trine_dispatch", request.clone()).await;
    assert_eq!(response["response"]["content"], "answer", "{response}");
    assert_eq!(response["response"]["provider_id"], "ollama-local");
    assert_eq!(response["response"]["total_attempt_tokens"], 100);
    assert_eq!(response["response"]["skipped"].as_array().unwrap().len(), 1);
    let status = home.call("trine_status", json!({})).await;
    assert_eq!(status["cost"]["tokens_executor_today"], 100);
    assert_eq!(status["quotas"]["executor"]["remaining_pct"], 0.0);
    let next = home.call("trine_dispatch", request).await;
    assert_eq!(
        next["error"]["message"]
            .as_str()
            .unwrap()
            .matches("budget exhausted")
            .count(),
        2
    );
    let store = TrineStore::open(&home.0).unwrap();
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.dispatches.len(), 4);
    assert!(snapshot.dispatches.iter().all(|event| !event.active));
    assert_eq!(snapshot.satellites.len(), 2);
}

#[cfg(unix)]
#[tokio::test]
async fn small_task_uses_hub_and_cli_receives_role_and_goal() {
    let home = TestHome::new();
    let mut config = TrineConfig::default();
    let cli = config
        .providers
        .iter_mut()
        .find(|p| p.kind == ProviderKind::CliSubprocess)
        .unwrap();
    cli.cli_command = Some(vec!["printf".into(), "%s".into()]);
    let binding = config.bindings.get_mut(&PlanetId::Hub).unwrap();
    binding.primary_provider_id.clone_from(&cli.id);
    binding.fallback_provider_ids.clear();
    config.save(&home.0).unwrap();
    let response = home
        .call(
            "trine_dispatch",
            json!({"project_name":"one","goal":"explain", "file_count":1,"estimated_lines":30}),
        )
        .await;
    let output = response["response"]["content"].as_str().unwrap();
    assert!(output.contains("Trine Hub") && output.ends_with("explain"));
}

#[tokio::test]
async fn advisor_rejects_invalid_gates_and_releases_failed_reservations() {
    let home = TestHome::new();
    let mut config = TrineConfig::default();
    config.providers.clear();
    config.save(&home.0).unwrap();
    for (gate, expected) in [
        ("other", "Unknown advisor gate"),
        ("major_plan_fork", "No enabled provider"),
    ] {
        let response = home
            .call(
                "trine_consult",
                json!({"project_name":"one","gate":gate,"brief":"test"}),
            )
            .await;
        assert!(response["error"]["message"]
            .as_str()
            .unwrap()
            .contains(expected));
    }
    let store = TrineStore::open(&home.0).unwrap();
    assert!(store.list_gates(10).unwrap().is_empty());
}

#[test]
fn verification_detects_same_length_rewrite_in_the_same_second() {
    let home = TestHome::new();
    std::fs::create_dir(&home.0).unwrap();
    let path = home.0.join("sample.txt");
    let save = |text, millis| {
        std::fs::write(&path, text).unwrap();
        let timestamp = std::time::UNIX_EPOCH + Duration::from_millis(millis);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(timestamp)
            .unwrap();
        trine_providers::compute_workspace_hash(&home.0).unwrap()
    };
    assert_ne!(save("abc", 1700000000100), save("xyz", 1700000000900));
}

#[test]
fn only_one_client_gets_the_last_gate() {
    let home = TestHome::new();
    let mut config = TrineConfig::default();
    config.advisor_gates.normal_limit = 1;
    let clients = [
        TrineStore::open(&home.0).unwrap(),
        TrineStore::open(&home.0).unwrap(),
    ];
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let handles = clients.each_ref().map(|client| {
            scope.spawn(|| {
                let record = GateRecord {
                    event_id: Uuid::new_v4().to_string(),
                    gate: "visual_or_tone".into(),
                    project_name: "one".into(),
                    reason: "test".into(),
                    override_used: false,
                    at: Utc::now(),
                };
                start.wait();
                client.reserve_gate(&config, &record).unwrap().is_none()
            })
        });
        let admitted = handles.map(|handle| handle.join().unwrap());
        assert_ne!(admitted[0], admitted[1]);
    });
}

#[cfg(unix)]
mod coding {
    use super::*;
    use trine_core::workflow::{FinalReview, PlanReview, WorkflowPolicy};

    fn setup(hub: &str, executor: &str, advisor: &str) -> TestHome {
        let home = TestHome::new();
        let mut config = TrineConfig::default();
        for (role, script) in [
            (PlanetId::Hub, hub),
            (PlanetId::Executor, executor),
            (PlanetId::Advisor, advisor),
        ] {
            let binding = config.bindings.get_mut(&role).unwrap();
            binding.fallback_provider_ids.clear();
            let provider = config
                .providers
                .iter_mut()
                .find(|p| p.id == binding.primary_provider_id)
                .unwrap();
            provider.kind = ProviderKind::CliSubprocess;
            provider.model = format!("{}-model", role.as_str());
            provider.cli_command = Some(vec![
                "sh".into(),
                "-c".into(),
                script.into(),
                "{model}".into(),
            ]);
        }
        config.save(&home.0).unwrap();
        home
    }

    fn stages(result: &Value) -> Vec<&str> {
        result["workflow"]["steps"]
            .as_array()
            .unwrap_or_else(|| panic!("{result}"))
            .iter()
            .map(|step| step["stage"].as_str().unwrap())
            .collect()
    }

    fn configure(home: &TestHome, policy: WorkflowPolicy) -> TrineConfig {
        let mut config = TrineConfig::load_or_default(&home.0).unwrap();
        config.workflow = Some(policy);
        config.save(&home.0).unwrap();
        config
    }

    #[tokio::test]
    async fn policy_overrides_legacy_switch_and_honors_explicit_modes_and_byte_limit() {
        let home = setup("printf 'READY\\nplan'", "printf draft", "printf PASS");
        std::fs::write(home.0.join("coding.json"), r#"{"enabled":true}"#).unwrap();
        let mut cfg = TrineConfig::load_or_default(&home.0).unwrap();
        let mut old = serde_json::to_value(&cfg).unwrap();
        old.as_object_mut().unwrap().remove("workflow");
        cfg = serde_json::from_value(old).unwrap();
        assert!(cfg.workflow.is_none());
        assert!(
            trine_core::workflow::load_policy(&home.0, &cfg)
                .unwrap()
                .enabled
        );
        cfg.max_rework_cycles = 0;
        cfg.workflow = Some(WorkflowPolicy {
            max_repairs: 2,
            max_output_tokens: 300,
            ..Default::default()
        });
        cfg.save(&home.0).unwrap();
        let direct = home.call("trine_status", json!({"high_risk":true})).await;
        assert_eq!(direct["stages"], json!(["direct_executor"]));
        let preview = home.call("trine_status", json!({"workflow":"coding","file_count":1,"estimated_lines":1,"max_tokens":5000,"acceptance_contract":"测".repeat(682)+"xy"})).await;
        assert_eq!(preview["stages"], json!(["plan", "implement", "review"]));
        assert_eq!(preview["max_tokens"], 300);
        assert_eq!(preview["max_repairs"], 0);
        for tool in ["trine_dispatch", "trine_status"] {
            let invalid = home.call(tool, json!({"project_name":"one","goal":"try","acceptance_contract":"测".repeat(683)})).await;
            assert!(invalid["error"]["message"]
                .as_str()
                .unwrap()
                .contains("2048"));
        }
        assert!(TrineStore::open(&home.0)
            .unwrap()
            .list_satellites()
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn reuses_contract_and_previews_high_risk_review_without_fabricating_history() {
        let home = setup(
            "exit 1",
            r#"case "$1" in *'已确认'*) printf draft;; *) exit 1;; esac"#,
            "printf PASS",
        );
        let cfg = configure(
            &home,
            WorkflowPolicy {
                enabled: true,
                small_direct: false,
                reuse_contract: true,
                plan_review: PlanReview::HighRisk,
                final_review: FinalReview::OnRisk,
                ..Default::default()
            },
        );
        let mut goal = json!({"project_name":"one","goal":"change","acceptance_contract":"已确认","file_count":1,"estimated_lines":1});
        let low = home.call("trine_status", goal.clone()).await;
        assert_eq!(low["stages"], json!(["reuse_contract", "implement"]));
        goal["high_risk"] = true.into();
        let preview = home.call("trine_status", goal.clone()).await;
        assert_eq!(
            preview["stages"],
            json!(["reuse_contract", "plan_review", "implement", "review"])
        );
        let result = home.call("trine_dispatch", goal.clone()).await;
        assert_eq!(preview["stages"], json!(stages(&result)));
        assert!(result["workflow"]["steps"][0].get("role").is_none());
        assert_eq!(result["status"], "done_unverified");
        let store = TrineStore::open(&home.0).unwrap();
        assert!(store.recent_selections(&cfg).unwrap().is_empty());
        assert_eq!(store.list_gates(10).unwrap().len(), 2);
        goal["workflow"] = "direct".into();
        let direct = home.call("trine_status", goal).await;
        assert_eq!(direct["stages"], json!(["direct_hub"]));
    }

    #[tokio::test]
    async fn plan_review_requires_pass_and_propagates_gate_or_provider_errors() {
        for (advisor, expected, gates) in [
            ("printf 'ASK\\nwhich version?'", "which version?", 1),
            ("printf 'REVISE\\nadd tests'", "add tests", 1),
            ("printf MAYBE", "MAYBE", 1),
            ("touch mutation; printf PASS", "read-only", 0),
            ("exit 1", "All providers failed", 0),
            ("printf PASS", "gate exhausted", 0),
        ] {
            let home = setup(
                r#"case "$1" in *'agreed'*) printf 'READY\nplan';; *) exit 1;; esac"#,
                "exit 1",
                advisor,
            );
            let mut cfg = configure(
                &home,
                WorkflowPolicy {
                    enabled: true,
                    plan_review: PlanReview::Always,
                    ..Default::default()
                },
            );
            if expected == "gate exhausted" {
                cfg.advisor_gates.normal_limit = 0;
                cfg.advisor_gates.unknown_quota_limit = 0;
                cfg.save(&home.0).unwrap();
            }
            let result = home
                .call(
                    "trine_dispatch",
                    json!({"project_name":"order","goal":"change","acceptance_contract":"agreed"}),
                )
                .await;
            assert_eq!(result["status"], "waiting_decision", "{result}");
            assert!(
                result["workflow"]["feedback"]
                    .as_str()
                    .unwrap()
                    .contains(expected),
                "{result}"
            );
            assert!(!stages(&result).contains(&"implement"));
            let store = TrineStore::open(&home.0).unwrap();
            assert_eq!(store.list_gates(10).unwrap().len(), gates);
            assert!(store.recent_selections(&cfg).unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn skipped_final_review_cannot_verify_or_train_even_with_plan_approval_and_passing_tests()
    {
        let home = setup(
            "printf 'READY\\ntests'",
            "printf ok > output; printf draft",
            "printf PASS",
        );
        let mut cfg = configure(
            &home,
            WorkflowPolicy {
                enabled: true,
                plan_review: PlanReview::Always,
                final_review: FinalReview::OnRisk,
                ..Default::default()
            },
        );
        let workspace = home.0.join("project");
        std::fs::create_dir(&workspace).unwrap();
        let settings = json!({"enabled":false,"verify":{"workspace_path":workspace,"command":["grep","-q","ok","output"]}});
        std::fs::write(home.0.join("coding.json"), settings.to_string()).unwrap();
        let mut goal = json!({"project_name":"one","goal":"change","workspace_path":workspace,"verify":{"command":["false"]}});
        let preview = home.call("trine_status", goal.clone()).await;
        assert_eq!(
            preview["stages"],
            json!(["plan", "plan_review", "implement", "verify"])
        );
        let result = home.call("trine_dispatch", goal.clone()).await;
        assert_eq!(preview["stages"], json!(stages(&result)));
        assert_eq!(result["status"], "done_unverified");
        let store = TrineStore::open(&home.0).unwrap();
        assert!(store.list_satellites().unwrap()[0].verified_hash.is_none());
        assert!(store.recent_selections(&cfg).unwrap().is_empty());
        cfg.advisor_gates.must_consult_projects.push("one".into());
        cfg.save(&home.0).unwrap();
        goal["file_count"] = 1.into();
        goal["estimated_lines"] = 1.into();
        let forced = home.call("trine_dispatch", goal).await;
        assert_eq!(
            stages(&forced),
            ["plan", "plan_review", "implement", "verify", "review"]
        );
        assert_eq!(store.recent_selections(&cfg).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn on_risk_reviews_blocker_then_failed_check_then_second_repair() {
        let home = setup(
            "printf 'READY\\ncontract'",
            r#"case "$1" in
            *'second fix'*) printf corrected > result; printf fixed;;
            *'first fix'*) printf wrong > result; printf patch;;
            *) printf 'BLOCKED\nproblem';; esac"#,
            r#"case "$1" in
            *'BLOCKED'*) printf 'REVISE\nfirst fix';;
            *'Check failed'*) printf 'REVISE\nsecond fix';;
            *'fixed'*) printf PASS;; *) exit 1;; esac"#,
        );
        let mut cfg = configure(
            &home,
            WorkflowPolicy {
                enabled: true,
                final_review: FinalReview::OnRisk,
                max_repairs: 2,
                ..Default::default()
            },
        );
        cfg.advisor_gates.unknown_quota_limit = 3;
        cfg.save(&home.0).unwrap();
        let workspace = home.0.join("project");
        std::fs::create_dir(&workspace).unwrap();
        let settings = json!({"verify":{"workspace_path":workspace,"command":["grep","-q","corrected","result"]}});
        std::fs::write(home.0.join("coding.json"), settings.to_string()).unwrap();
        let goal = json!({"project_name":"one","goal":"change","workspace_path":workspace});
        let result = home.call("trine_dispatch", goal).await;
        assert_eq!(
            stages(&result),
            [
                "plan",
                "implement",
                "review",
                "repair",
                "verify",
                "review",
                "repair",
                "verify",
                "review"
            ]
        );
        assert_eq!(result["status"], "verified", "{result}");
        let store = TrineStore::open(&home.0).unwrap();
        let history = store.recent_selections(&cfg).unwrap();
        assert_eq!(history[0].candidates[0].stats.verified, 1);
        assert_eq!(history[0].candidates[0].stats.repairs, 1);
    }

    #[tokio::test]
    async fn cli_children_cannot_redispatch() {
        let script = format!(
            r#"printf '%s\n' '{{"id":1,"method":"tools/call","params":{{"name":"trine_dispatch","arguments":{{"project_name":"nested","goal":"nested","file_count":1,"estimated_lines":1}}}}}}' | "{}""#,
            env!("CARGO_BIN_EXE_trine-mcp")
        );
        let home = setup("printf unexpected", &script, "exit 1");
        let result = home
            .call(
                "trine_dispatch",
                json!({"project_name":"one","goal":"change"}),
            )
            .await;
        assert!(
            result["response"]["content"]
                .as_str()
                .unwrap()
                .contains("Nested Trine"),
            "{result}"
        );
        assert_eq!(
            TrineStore::open(&home.0)
                .unwrap()
                .list_satellites()
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn learns_actual_triples_and_defers_an_exhausted_shared_pool() {
        use trine_core::subscriptions::{Pool, Window};
        let home = setup(
            "printf 'READY\\ncontract'",
            "printf 'revision needed'",
            "case \"$1\" in *'revision needed'*) printf 'REVISE\\nfix';; *) printf PASS;; esac",
        );
        let store = TrineStore::open(&home.0).unwrap();
        let mut config = store.load_config().unwrap();
        config.advisor_gates.normal_limit = 50;
        let mut other = config.provider_by_id("deepseek-v3").unwrap().clone();
        other.id = "alternate".into();
        other.model = "fast".into();
        other.quota_pool = Some("import.shared".into());
        other.cli_command = Some(vec!["printf".into(), "valid patch".into()]);
        config.providers.push(other);
        config
            .bindings
            .get_mut(&PlanetId::Executor)
            .unwrap()
            .fallback_provider_ids = vec!["alternate".into()];
        config.save(&home.0).unwrap();
        let goal = json!({"workflow":"coding","project_name":"checkout","goal":"implement"});
        for _ in 0..3 {
            let result = home.call("trine_dispatch", goal.clone()).await;
            assert_eq!(result["status"], "waiting_decision", "{result}");
        }
        // Let a fallback actually complete each task. A primary-only log would misattribute it.
        let mark_spent = |cfg: &mut TrineConfig, limit| {
            cfg.providers
                .iter_mut()
                .find(|p| p.id == "deepseek-v3")
                .unwrap()
                .daily_budget_usd = Some(limit);
            cfg.save(&home.0).unwrap();
        };
        store
            .record_usage("deepseek-v3", PlanetId::Executor, 1, 1, 1.0)
            .unwrap();
        mark_spent(&mut config, 1.0);
        for _ in 0..3 {
            let result = home.call("trine_dispatch", goal.clone()).await;
            assert_eq!(
                result["workflow"]["selection"]["reason"],
                "insufficient_samples"
            );
            assert_eq!(result["response"]["provider_id"], "alternate");
        }
        mark_spent(&mut config, 10.0);
        let status = home.call("trine_status", goal.clone()).await;
        assert_eq!(status["selection"]["reason"], "history", "{status}");
        assert_eq!(
            status["selection"]["candidates"][0]["stats"]["approved_drafts"],
            3
        );
        assert_eq!(status["selection"]["candidates"][1]["stats"]["repairs"], 3);
        assert!(status["selection"]["candidates"][0]["stats"]["avg_tokens"].is_null());
        let chosen = home.call("trine_dispatch", goal.clone()).await;
        assert_eq!(chosen["workflow"]["selection"]["reason"], "history");
        assert_eq!(chosen["response"]["model"], "fast");
        assert_eq!(chosen["response"]["skipped"], json!([]));
        assert_eq!(
            store.load_config().unwrap().bindings[&PlanetId::Executor].primary_provider_id,
            "deepseek-v3"
        );
        assert!(store
            .selection(&config, "checkout", true)
            .unwrap()
            .candidates
            .is_empty());
        assert!(store
            .selection(&config, "different", false)
            .unwrap()
            .candidates
            .is_empty());
        config.auto_select = false;
        config.save(&home.0).unwrap();
        let manual = home.call("trine_dispatch", goal.clone()).await;
        assert_eq!(manual["response"]["provider_id"], "deepseek-v3");
        assert_eq!(manual["workflow"]["selection"]["reason"], "manual");
        config.auto_select = true;
        config.save(&home.0).unwrap();
        let mut shared = Pool {
            label: "Plan".into(),
            synced_at: Some(Utc::now()),
            error: None,
            windows: vec![
                Window {
                    label: "5h".into(),
                    remaining_pct: Some(80.0),
                    resets_at: None,
                    excluded_models: vec![],
                },
                Window {
                    label: "week".into(),
                    remaining_pct: Some(0.0),
                    resets_at: None,
                    excluded_models: vec![],
                },
            ],
        };
        store.import_pool("shared", shared.clone()).unwrap();
        let result = home.call("trine_dispatch", goal.clone()).await;
        assert_eq!(
            result["workflow"]["selection"]["reason"],
            "no_eligible_combination"
        );
        assert_eq!(
            result["response"]["skipped"][0],
            "alternate: subscription exhausted"
        );
        assert_eq!(result["response"]["provider_id"], "deepseek-v3");
        shared.windows[1].resets_at = Some(Utc::now() - chrono::Duration::seconds(2));
        store.import_pool("shared", shared.clone()).unwrap();
        assert_eq!(
            store.selection(&config, "checkout", false).unwrap().reason,
            "history"
        );
        shared.windows[1].resets_at = None;
        shared.synced_at = Some(Utc::now() - chrono::Duration::minutes(11));
        store.import_pool("shared", shared).unwrap();
        assert_eq!(
            store.selection(&config, "checkout", false).unwrap().reason,
            "history"
        );
        config.providers.last_mut().unwrap().model = "replacement".into();
        assert!(store
            .selection(&config, "checkout", false)
            .unwrap()
            .recommended
            .is_none());
    }

    #[tokio::test]
    async fn unclear_requirement_stops_before_execution() {
        let home = setup(
            "printf 'ASK\\n重复订单要返回原结果还是报错？'",
            "exit 1",
            "exit 1",
        );
        let reply = home
            .call(
                "trine_dispatch",
                json!({"project_name":"orders","goal":"修复重复订单","workflow":"coding"}),
            )
            .await;
        assert_eq!(stages(&reply), ["plan"]);
        assert_eq!(reply["status"], "waiting_decision");
        assert_eq!(
            reply["response"]["content"],
            "重复订单要返回原结果还是报错？"
        );
        let store = TrineStore::open(&home.0).unwrap();
        assert!(store.list_gates(1).unwrap().is_empty());
        assert_eq!(store.list_satellites().unwrap()[0].planet, PlanetId::Hub);
        assert!(store
            .recent_selections(&store.load_config().unwrap())
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn one_task_moves_across_roles_and_only_verifies_after_repair() {
        let home = setup(
            r#"test "$0" = hub-model && printf 'READY\nPreserve idempotency'"#,
            r#"case "$1" in
                *'fix duplicates'*) printf 'corrected' > result.txt; printf 'revised patch';;
                *'Preserve idempotency'*) printf 'initial' > result.txt; printf 'first patch';;
                *) exit 1;; esac"#,
            r#"case "$1" in
                *'Check failed'*) printf 'REVISE\nfix duplicates';;
                *'revised patch'*) printf 'PASS';;
                *) exit 1;; esac"#,
        );
        let workspace = home.0.join("project");
        std::fs::create_dir(&workspace).unwrap();
        let settings = json!({"enabled":true,"verify":{"workspace_path":workspace,"command":["grep","-q","corrected","result.txt"]}});
        std::fs::write(home.0.join("coding.json"), settings.to_string()).unwrap();
        let preview = home
            .call("trine_status", json!({"file_count":1,"estimated_lines":12}))
            .await;
        assert_eq!(preview["workflow"], "direct");
        let goal = json!({"project_name":"orders","goal":"handle duplicate requests","workspace_path":workspace,"file_count":1,"estimated_lines":12,"high_risk":true});
        let result = home.call("trine_dispatch", goal).await;
        assert_eq!(
            stages(&result),
            [
                "plan",
                "implement",
                "verify",
                "review",
                "repair",
                "verify",
                "review"
            ]
        );
        assert_eq!(result["status"], "verified");
        assert_eq!(result["response"]["content"], "revised patch");
        let store = TrineStore::open(&home.0).unwrap();
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.satellites.len(), 1);
        assert!(snapshot.satellites[0].verified_hash.is_some());
        let history = store
            .recent_selections(&store.load_config().unwrap())
            .unwrap();
        assert_eq!(history[0].candidates[0].stats.verified, 1);
        assert_eq!(history[0].candidates[0].stats.repairs, 1);
        assert!(snapshot.dispatches.iter().all(|e| !e.active));
        assert_eq!(snapshot.gates.len(), 2);
        assert!(snapshot
            .gates
            .iter()
            .any(|g| g.gate == "rework_arbitration"));
    }

    #[tokio::test]
    async fn advisor_resolves_a_blocker_and_stops_after_one_revision() {
        let home = setup(
            "printf 'READY\\ntests'",
            "printf 'BLOCKED\\nambiguous schema'",
            "printf 'REVISE\\ncheck schema version'",
        );
        let result = home
            .call(
                "trine_dispatch",
                json!({"workflow":"coding","goal":"repair","project_name":"schema"}),
            )
            .await;
        assert_eq!(
            stages(&result),
            ["plan", "implement", "review", "repair", "review"]
        );
        assert_eq!(result["status"], "waiting_decision");
        assert_eq!(
            result["workflow"]["feedback"],
            "REVISE\ncheck schema version"
        );
    }

    #[tokio::test]
    async fn missing_review_cannot_turn_a_draft_into_an_approval() {
        let home = setup("printf 'READY\\ncontract'", "printf 'draft'", "exit 1");
        let result = home
            .call(
                "trine_dispatch",
                json!({"workflow":"coding","goal":"test","project_name":"one"}),
            )
            .await;
        assert_eq!(result["status"], "waiting_decision");
        assert_eq!(result["response"]["content"], "draft");
        assert!(result["workflow"]["feedback"]
            .as_str()
            .unwrap()
            .contains("Review unavailable"));
        let store = TrineStore::open(&home.0).unwrap();
        assert!(store.list_gates(1).unwrap().is_empty());
        assert!(store
            .recent_selections(&store.load_config().unwrap())
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn approved_api_patch_is_still_unverified_and_billed_to_all_three_roles() {
    let home = TestHome::new();
    let mut config = TrineConfig {
        workflow: Some(trine_core::workflow::WorkflowPolicy {
            max_output_tokens: 280,
            ..Default::default()
        }),
        ..Default::default()
    };
    for (role, reply) in [
        (PlanetId::Hub, "READY\nrequire a regression test"),
        (PlanetId::Executor, "code draft"),
        (PlanetId::Advisor, "PASS"),
    ] {
        let binding = config.bindings.get_mut(&role).unwrap();
        binding.fallback_provider_ids.clear();
        let provider = config
            .providers
            .iter_mut()
            .find(|p| p.id == binding.primary_provider_id)
            .unwrap();
        provider.kind = ProviderKind::OpenAiCompat;
        provider.api_key_env = None;
        provider.base_url = Some(mock_completion(reply, 280).await);
    }
    config.save(&home.0).unwrap();
    let workspace = home.0.join("project");
    std::fs::create_dir(&workspace).unwrap();
    let settings = json!({"verify":{"workspace_path":workspace,"command":["must-never-run"]}});
    std::fs::write(home.0.join("coding.json"), settings.to_string()).unwrap();
    let goal = json!({"workflow":"coding","goal":"fix","project_name":"one","workspace_path":workspace,"max_tokens":4096});
    let preview = home.call("trine_status", goal.clone()).await;
    assert_eq!(preview["stages"], json!(["plan", "implement", "review"]));
    assert_eq!(preview["local_check"], false);
    let result = home.call("trine_dispatch", goal).await;
    assert_eq!(result["status"], "done_unverified", "{result}");
    assert_eq!(result["response"]["content"], "code draft");
    assert_eq!(result["workflow"]["feedback"], "PASS");
    let cost = TrineStore::open(&home.0).unwrap().snapshot().unwrap().cost;
    let store = TrineStore::open(&home.0).unwrap();
    let history = store.recent_selections(&config).unwrap();
    assert_eq!(history[0].candidates[0].stats.avg_tokens, Some(150));
    assert_eq!(
        (
            cost.tokens_hub_today,
            cost.tokens_executor_today,
            cost.tokens_advisor_today
        ),
        (50, 50, 50)
    );
}
