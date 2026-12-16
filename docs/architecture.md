# Trine 项目结构与路由规则

`apps` 放运行入口，`crates` 放可复用的 Rust 库。Cargo workspace 在根目录统一维护依赖版本与 `Cargo.lock`。

```text
apps/
  trine-server/          trine 二进制
    src/main.rs          加载配置、监听地址、装配路由
    src/api.rs           HTTP 状态、绑定、模型配置和任务操作
    src/api/workflow.rs  本机工作流编辑、配置冲突检查和派单预演
    src/assets.rs        内嵌网页资源与 URL 映射
    src/cli.rs           probe、status、claude-usage 和 quota-import
  trine-mcp/             trine-mcp 二进制
    src/lib.rs           stdio JSON-RPC、工具声明与消息封装
    src/tools.rs         派单、评审、状态和会话查询
    src/coding.rs        澄清、执行、检查、评审和定向返工
    tests/stdio.rs       从进程入口验证路由、回执、用量和并发门禁
  web/
    index.html           控制台与接入表单
    assets/              本地星云背景和应用图标
    src/app.js           API 调用、轮询和交互状态
    src/views.js         任务、角色绑定和账本视图
    src/catalog.js       厂商连接与模型联动、目录来源和刷新
    src/workflow.js      草稿、预设、角色链、预演与可移植 JSON
    src/workflow.css     工作流及星球标签的响应式布局
    src/orbit/           摄像机、轨道、交互和 WebGL 着色器
    src/styles.css       主题与响应式布局
crates/
  trine-core/src/
    config.rs, model.rs  模型配置、角色绑定和快照契约
    routing.rs           三轨判断与滚动门禁额度
    workflow.rs          共享策略、派单阶段选择与本机验收设置
    subscriptions.rs     订阅数据、共享额度池与有效窗口
    history.rs           组合成绩、选用条件和历史排序
    store.rs, store/     SQLite 事务、任务、回执与每日用量
    demo.rs, orbit.rs    演示快照与 Rust 轨道计算
  trine-providers/src/
    catalog.rs           本机连接发现、模型目录与候选校验
    provider.rs          模型链调度、CLI 调用与用量登记
    provider/http.rs     HTTP 协议、鉴权、正文与用量解析
    subscriptions.rs     发现本机订阅、并发只读查询与刷新锁
    subscriptions/parse.rs  各家窗口单位、重置时间与适用模型
    watcher.rs           本机会话元数据和实时快照合并
    executor.rs          显式命令执行、校验与工作区指纹
```

`trine-server` 和 `trine-mcp` 分别依赖 `trine-providers` 与 `trine-core`。二者通过同一数据目录交换状态，可以单独启动。浏览器只调用服务端的 `/api/` 接口。HTTP 的模型调用、CLI 子进程与评审由 MCP 工具触发。

## 连接与模型目录

本机 `/api/state` 的 `editor.connections` 返回连接标识、来源和配置状态。用户选择连接时，浏览器向 `POST /api/models` 发送 `{"connection_id":"profile:codex-cli"}`。服务端按标识查找本机连接，使用对应的只读 CLI 或 HTTP 目录接口。浏览器在三分钟内复用同一连接的查询结果，支持手动刷新。四秒一次的状态轮询独立于目录读取。

连接和模型 ID 共同决定候选标识。服务端在内存中保存目录与连接指纹，新候选在三十分钟内可用于预演与工作流保存。预演只生成临时档案，正式应用时将选择和角色链一起写入配置。已保存的型号可离线回显。派单时按 `connection_id` 解析父连接，复用其授权和日预算。MiniMax 授权在本机读取，须与已识别的 HTTPS 主机和固定接口一致。CLI 目录与 Claude Code 本机连接沿用 `TRINE_QUOTA_DISCOVERY` 的开关。

星图通过 `orbitActivity` 将活跃派单按角色和工作区路径分组，缺少路径时使用项目名。同一项目的任务明细在列表中保留。探测到的近期会话缺少可靠的角色信息，实时模式只在任务列表中展示。演示模式的星图与额度样例独立于本机连接选择。

## 单角色派单

1. 客户端调用 `trine_dispatch`，`tools.rs` 从同一份配置和账本读取预算。默认走 Executor。显式提供 `file_count` 和 `estimated_lines` 且分别至多为 1 和 30 时，Hub 在预算充足的情况下直接回答。
2. `save_dispatch` 将运行中任务和派单事件一起写入 SQLite。路由器按当前角色绑定的顺序尝试已启用、去重的模型。Executor 主模型低于恢复阈值时先用备选，主模型仍有余额时保留在队尾。已耗尽每日预算的模型直接跳过。
3. HTTP 适配器按协议解析正文与 token 数量。空正文触发备选，响应已上报的用量仍会入账。CLI 将角色指令和目标合并为最后一个参数，按 `cli_command` 中的命令和固定参数启动，可在 `workspace_path` 下执行。模型选择参数由对应 CLI 的命令数组指定。
4. 客户端从 `response.provider_id` 和 `response.model` 获取命中结果，从 `response.skipped` 获取跳过、延后与失败原因。完成时，任务、关闭后的派单事件和回执在同一事务落库。模型输出成功对应 `done_unverified`，工作区修改与测试结果由调用方验收。

## 三角色协作与本地验收

`trine_dispatch` 的 `coding` 流程复用同一组角色绑定、备选链和账本。任务在三个角色之间流转时复用一个卫星 ID。Hub 生成验收要点或提出澄清问题，开启契约复用后可直接采用入口传入的 `acceptance_contract`。Executor 接收目标与要点，Advisor 接收受 `max_brief_bytes` 限制的需求、结果和测试证据摘要。`excerpted` 标明评审时是否节选内容。方案预审、代码评审和疑难仲裁共用 Advisor 滚动额度。返工次数受 `workflow.max_repairs` 与 `max_rework_cycles` 的较小值限制，旧版配置仍至多返工一次。评审缺席、额度耗尽或仍有争议时，调用方需检查 `waiting_decision` 与反馈。

`POST /api/workflow/preview`、`trine_status` 和 `trine_dispatch` 共用 `trine_core::workflow::route`。预演使用临时配置和当前本机账本，生成预期阶段。运行时模型调用失败、临时额度变化、检查失败和评审反馈都可能改变实际步骤。`POST /api/workflow` 在同一写事务中比对原策略与三条角色链，再保存策略、绑定和历史优选开关，配置冲突返回 409。工作流导入仅支持声明式字段。

方案预审要求首行 `PASS` 才进入实现。CLI 预审使用临时工作目录，检查目录写入以及提交的工作区指纹，文件访问权限由 CLI 自身控制。CLI 子进程设置 `TRINE_CLI_CHILD`，继承此标记的 MCP 进程拒绝嵌套调用模型。省量模式按条件跳过最终审查时，任务返回 `done_unverified`。仅完整参与的三角色组合进入历史评分，复用入口契约和跳过终审的样本会被排除。

使用能修改工作区的 CLI 时，可在本机数据目录的 `coding.json` 中指定验证命令。该命令只从本机配置读取，按参数数组执行。启用后派单需传入与配置一致的工作区绝对路径。验证失败时，相关日志片段会传给评审和修复模型。

```json
{
  "enabled": true,
  "verify": {
    "workspace_path": "/work/orders",
    "command": ["cargo", "test", "--locked"]
  }
}
```

`verified` 要求 CLI 工作区指纹发生变化、本地命令成功、Advisor 放行且复核时指纹一致。指纹依据相对路径、大小和修改时间生成，只用于轻量变更检测。HTTP 返回的是候选补丁，由入口 Agent 应用和测试，评审通过仍标记为 `done_unverified`。单次调用的 `max_tokens` 对 HTTP 输出生效，CLI 的生成限制由命令本身控制。

## 数据与预算

- `TRINE_HOME` 指向包含 `config.json` 与 `trine.db` 的目录，默认位置可通过 `trine probe` 查看。原有数据目录可直接使用。启动时自动建表，旧回执缺少的用量无法追溯。
- 按 UTC 日期、供应商标识和角色累计 token 及预估费用。各角色共享同一供应商额度。余额按配置中的每日美元预算和输入、输出单价计算，代表 Trine 跟踪的本地预算。缺少预算时显示 `—`。订阅 CLI 和缺失用量的响应无法计费。
- 预算检查发生在调用前，费用在收到用量后登记。最后一次请求和并行中的请求可能超出剩余额度。演示模式的节省额来自样例数据。
- `trine_consult` 按 `allowed_gates` 与 `max_brief_bytes` 校验请求，默认窗口为 5 小时。SQLite 写事务串行检查和预占名额，调用失败释放。`override_gate` 和 `must_consult_projects` 可放行并记录标记。
- 本机会话探测仅读取名称与时间戳。Codex 的日期目录不能提供工程路径，显示为本机会话。星图的「暂停」控制画面，演示任务的「暂停」控制样例进度。实时任务通过原客户端管理。

## 共享订阅与历史选择

`trine`、`trine status` 和 `trine-mcp` 共用 `kv_state`。刷新时以文件锁合并并发请求，网络操作期间释放数据库锁，各来源独立限时 7 秒。原生采集与外部导入使用不同的键。查询失败保留上一次成功时间并标明异常，600 秒后缓存失效。每个窗口也按厂商的重置时间独立失效。只用适用于当前模型的有限窗口，取最低余量，再与本地日预算取较低值。余额为零时跳过模型，Executor 和 Advisor 优先尝试达到角色阈值的备选。Advisor 预占门禁时使用同一候选顺序。

MiniMax、GLM、Kimi 的 HTTP 查询限定在受支持的 HTTPS 主机，关闭重定向。同一主机与凭据的模型共用一次请求。CLI 仅查询用量，不发起生成任务。`POST /api/subscriptions/refresh`、`POST /api/subscriptions/bind` 和 `POST /api/auto-select` 仅允许本机访问。

`coding_outcomes` 与最终任务、回执在同一事务写入，以卫星 ID 去重。每个样本记录项目、风险、三个实际提供商标识及模型名、验收结果、是否返工、耗时和已知 Token。用户澄清、接口错误、门禁拒绝、返工过程中同一角色换模型、旧版无结构化结果的回执均排除。明确需要修改且用完返工机会的任务计为未通过。

同项目同风险取近 90 天最新 100 个结果。至少两套组合各满 3 次时启用比较。可选组合须仍在各角色启用的主备链中，模型名一致，超过半数结果通过验收或草稿评审，且有效余量达到角色阈值并大于零。缺少可用组合时沿用原有顺序。

分数以 `(1 + 验收次数 + 0.65 × 草稿通过次数) / (样本数 + 2)` 为基础，减去 `0.12 × 返工率`、`0.05 × T / (T + 4000)` 和 `0.02 × M / (M + 30000)`。`T` 是平均 Token，`M` 是平均毫秒数。任一可选组合的用量缺失时取消本次 Token 比较。返工和已有用量的空响应也计入消耗。分数是排序依据。`trine_status` 的 `selection.candidates` 提供各组合的原始统计和排除原因。

## 扩展边界

使用已有协议接入模型时，配置 `kind`、`model`、`base_url`、`api_key_env` 或 `cli_command`，再将标识加入角色的 `primary_provider_id` 或有序的 `fallback_provider_ids`。新增协议时在 `model.rs` 扩展类型，在 `provider/http.rs` 补充请求与响应映射及多段正文测试，并同步控制台接入表单。修改路由规则时从 `routing.rs` 和 `tests/stdio.rs` 核对建议与实际派单结果。
