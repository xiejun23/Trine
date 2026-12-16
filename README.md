# Trine

Trine 将本地模型路由接入现有 CLI 和 IDE。客户端通过 `trine-mcp` 分派任务或发起评审，`trine` 提供内嵌的星图控制台。项目受 [TriBody-Agents](https://github.com/AFangTeam/TriBody-Agents) 启发。

## 启动

在工作区根目录运行以下任一命令，浏览器访问 `http://127.0.0.1:8765/`。

```bash
# 演示星图，任务状态使用内存中的样例数据
cargo run -p trine-server -- --demo

# 实时模式，读取 SQLite 账本并探测近期会话
cargo run -p trine-server

# 局域网只读副屏，本机仍可操作
cargo run -p trine-server -- --lan --read-only-lan
```

两种模式共用模型配置。试用独立配置时，启动前指定单独的 `TRINE_HOME`。控制台中的「算力分配」可接入模型、切换主模型，原主模型自动加入备选链。

## 配置与预演

打开「工作流」，在 Hub、Executor、Advisor 三行中先选厂商连接，再选模型 ID。点星球可以定位到对应角色。「备选」沿用相同的选择方式，可跨厂商添加、移除和排序。连接旁的刷新图标会重新读取目录。切换主连接后需要选定具体型号，点击「还原」可撤销草稿。

- 「本机发现」来自 Codex 的 `model/list`、Antigravity 的 `agy models` 或 Claude Code 配置指向的受支持 MiniMax 接口。Codex 目录取决于当前 CLI 的服务商配置，可能包含网关路由项。目录列出型号后，实际调用权限仍由账号与套餐决定。
- 「预设」来自初次启动写入的默认配置。「本机档案」表示保存过的型号，目录未确认时会单独标注。缺密钥时可直接点「配置密钥」。
- 「接入模型」支持兼容接口、Anthropic、Gemini 和自定义命令。HTTP 连接可先留空模型 ID，保存连接后从工作流查询目录。未开放目录的服务可以手动填写型号。目录选出的不同模型沿用连接配置的单价估算费用，共享该连接的本地日预算。

实时星图按项目和当前角色聚合运行中、待决策及暂停任务。同一项目在两个角色上同时活动，会显示两颗卫星。每颗星球展示至多八颗卫星，超出的项目从「任务」查看。已结束的任务进入历史记录，文件活动探测到的会话单独列出。星图「暂停」可冻结背景和轨道动画。

| 策略 | 小改动 | 方案预审 | 代码评审 | 最多返工 | 单次 HTTP 输出上限 |
| --- | --- | --- | --- | --- | --- |
| 省量优先 | 可直达 | 关闭 | 高风险、强制评审项目、阻塞、检查失败或返工时 | 1 次 | 1,024 Token |
| 均衡 | 可直达 | 高风险时 | 每次协作 | 1 次 | 2,048 Token |
| 质量优先 | 走协作 | 每次协作 | 每次协作 | 2 次 | 4,096 Token |

选择预设会打开自动协作及需求复用。「执行规则」可以逐项修改。选择「派单预演」里的不同场景，对照模型与执行步骤。预演使用本机额度和历史数据，仅读取调度结果。点击「应用工作流」后，从下一次 MCP 派单起生效。控制台轮询期间会保留本地草稿。其他窗口保存了变更时，可以先导出草稿，再点「还原」加载最新配置。

「导出」生成的 JSON 只包含版本、策略、角色主备模型标识和自动优选开关。接收方点击「导入」后，将缺少的标识换成本机模型，确认预演并应用。账户、执行命令、目录和验证命令由各自的本机配置提供。

## 接入现有客户端

```bash
cargo build --workspace --release --locked
./target/release/trine probe
./target/release/trine status
```

在控制台「接入客户端」中复制 TOML 或 JSON 配置，将 `target/release/trine-mcp` 的绝对路径注册为客户端的 stdio MCP 命令。项目附带 [Trine Skill](skills/trine/SKILL.md)，可以从接入窗口下载。将其放到客户端技能目录下的 `trine/SKILL.md`，然后在新会话试用「用 Trine 预演这个项目的开发流程，只查看模型分工和评审步骤」。若两个可执行文件已加入 PATH，支持 `mcpServers` 的客户端可以使用以下配置。

```json
{
  "mcpServers": {
    "trine": { "command": "trine-mcp" }
  }
}
```

客户端和控制台需使用同一个数据目录。将模型密钥环境变量传给运行 `trine-mcp` 的进程。`trine probe` 报告当前进程可见的环境变量与命令。

| 工具 | 用途 |
| --- | --- |
| `trine_status` | 查看路由建议、订阅窗口、日预算和评审余量。传入 `project_name` 与 `workflow: "coding"` 预览历史优选 |
| `trine_list_satellites` | 查看已派任务与本机近期会话 |
| `trine_dispatch` | 传入 `project_name` 和 `goal` 派单，可附 `workspace_path`、`max_tokens`、`file_count` 和 `estimated_lines` |
| `trine_consult` | 传入 `project_name`、`gate` 和 `brief` 发起 Advisor 评审 |

## 三颗星如何协作

在「算力分配」中给 Hub 绑定擅长澄清需求的模型，给 Executor 绑定日常编码模型，给 Advisor 绑定评审模型。同一套餐的不同模型可以分别添加，使用不同标识和模型名，共用接口地址与密钥环境变量。支持显式选模型的 CLI 可以在命令数组中放置独立的 `"{model}"` 参数，Trine 会替换为该配置的模型名。

入口 Agent 通过 `trine_dispatch` 发起一次完整协作。以下是工具参数示例。

```json
{
  "project_name": "orders",
  "workspace_path": "/work/orders",
  "goal": "修复重复提交产生两笔订单的问题。相同请求应返回同一订单，补充并发测试。",
  "workflow": "coding"
}
```

Hub 遇到关键缺口会返回 `waiting_decision`，由入口 Agent 询问用户，补全目标后重新派单。需求明确后，Executor 编码，Advisor 评审或分析阻塞原因，必要时由 Executor 修复一次并交回评审。`response.content` 保留候选结果或澄清问题，`workflow.steps` 记录各阶段实际调用的模型和用量，`workflow.feedback` 提供最终评审反馈。

用户已确认约束与验收标准时，客户端可以附上 `acceptance_contract` 字符串，最多 2048 个 UTF-8 字节。启用复用后，协作任务跳过一次 Hub 调用。启用方案预审时，Advisor 放行后 Executor 才会开始执行。

`workflow: "coding"` 显式使用协作规则，`workflow: "direct"` 只派给一个角色。省略此字段时按自动协作开关、任务规模和 `high_risk` 选择流程。首次应用前沿用 `coding.json` 的 `enabled` 值，缺省为关闭。应用后以 `config.json` 的 `workflow` 为准，验证命令始终从本机 `coding.json` 读取。使用 `trine_status` 传入同样的项目名、规模与契约即可预览。

## 订阅余量与历史搭配

打开本机控制台的「算力分配」。星图和角色栏跟随演示或实时模式，「本机订阅余量」与「本机历史搭配」始终读取本机数据。实时模式标明三颗星当前采用的额度来源。算力池中的「订阅额度池」允许多个模型共用套餐，绑定只影响余量判断，模型调用仍使用该模型自己的命令或接口。

| 来源 | 获取方式 |
| --- | --- |
| Antigravity | 调用 `agy usage --json`，按 Gemini、Claude / GPT 分池 |
| Codex | 通过本机 app-server 读取 `account/rateLimits/read`。使用自建网关或缺少订阅登录时可能显示未同步 |
| MiniMax、智谱 GLM / Z.ai、Kimi Code | 从已启用的模型配置或 Claude Code 的套餐配置匹配官方域名，向同域用量接口发起只读查询 |
| Claude Code 官方订阅 | 将现有 status line 收到的原始 JSON 同时送入 `trine claude-usage`，只提取 `rate_limits`。使用第三方套餐时优先匹配实际供应商 |
| 其他本机数据源 | 将已有用量采集器的 JSON 输出通过管道送入 `trine quota-import <标识>`，在算力池选择相应额度池 |

默认数据目录启用本机 CLI 和 Claude Code 配置发现。`TRINE_QUOTA_DISCOVERY=0` 可关闭本机发现，显式指定 `TRINE_HOME` 时用 `TRINE_QUOTA_DISCOVERY=1` 开启。显式配置的套餐 HTTP 模型独立查询。控制台约每 3 分钟自动同步，独立运行 MCP 时按需同步。外部导入由数据源定期推送，例如每 3 分钟一次。超过 10 分钟或已经重置的旧窗口退出路由判断。

外部采集器向标准输入输出如下格式的 JSON。`remaining_pct` 填剩余百分比，`null` 表示厂商明确给出无限制。可选的 `resets_at` 使用 RFC 3339 时间。

```json
{"label":"团队套餐","windows":[{"label":"5 小时","remaining_pct":62.5},{"label":"每周","remaining_pct":41}]}
```

`coding` 派单会按项目名和 `high_risk` 记录实际参与的 Hub、Executor、Advisor。默认开启「自动优选」，同一组内至少两套搭配各有 3 次有效结果后，优先采用通过率高、返工少的组合，并比较可用的 Token 与耗时数据。初期按绑定顺序派单，手动换模型和故障降级产生的有效结果都会积累。只在派单时调整当前配置副本，关闭优选即可按手动顺序执行。`workflow.selection` 提供选择依据，`workflow.steps` 给出实际命中的模型。

## 开发

[项目结构与路由规则](docs/architecture.md) 说明各目录职责、模型适配入口、预算口径与回执状态。网页资源随 Rust 编译嵌入，修改网页后重新运行 `cargo run -p trine-server` 即可。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```
