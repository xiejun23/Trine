<p align="center">
  <img src="apps/web/assets/trine.svg" alt="Trine Logo" width="84" height="84">
</p>

<h1 align="center">Trine</h1>

<p align="center">
  <strong>Rust 本地多模型协同路由、MCP 网关与 3D 星图监工台</strong><br>
  不改变你原有的 CLI / IDE 入口，让便宜快的模型干脏活，最强模型守关键关口。
</p>

<p align="center">
  <a href="#30-秒体验">快速开始</a> ·
  <a href="#一句话让你的-agent-自动安装">一句话安装</a> ·
  <a href="#第-2-步接入你常用的-cli--ide">接入客户端</a> ·
  <a href="docs/architecture.md">架构与路由规则</a>
</p>

---

## 实机预览

### 协同星图与实时任务监工（WebGL 3D 三体 + 定制飞行器 + 单体拖拽）
![Trine 协同星图与任务监工台](docs/screenshots/cockpit-tasks.png)

### 策略工作流与无成本派单预演（省量 / 均衡 / 质量预设 + JSON 导入导出）
![Trine 工作流编排与派单预演](docs/screenshots/cockpit-workflow.png)

---

## 为什么用 Trine？

- **不抢你的原有入口**：继续在熟悉的 **Codex CLI / Antigravity / Claude Code / Cursor** 里写代码，Trine 作为标准 stdio MCP 网关在幕后协同。
- **三角色算力分工**：把任务拆给 **Hub**（澄清与验收）、**Executor**（多文件编码与测试）、**Advisor**（高风险方案预审与代码评审），自由绑定任意 API Key、本地 Ollama 或本机 CLI，并支持自动故障降级与 5h 门禁防误烧。
- **纯 Rust 单二进制**：内嵌零构建 WebGL 前端，无 Python / Node 运行时依赖，启动即用；支持 `--lan --read-only-lan` 投屏到 iPad 或副屏只读监工。

---

## 一句话让你的 Agent 自动安装

如果你正在用 **Antigravity、Codex CLI 或 Claude Code**，直接复制下面这句话发给它，即可自动完成拉取、编译、环境探测和 MCP 接入：

```text
请从 https://github.com/xiejun23/Trine 拉取 Trine 到本机，运行 cargo build --workspace --release --locked 编译，执行 ./target/release/trine probe 检查本机环境，将 target/release/trine-mcp 注册到我的 MCP 配置并安装 skills/trine/SKILL.md，最后启动 Demo 预览并给我访问链接。
```

---

## 30 秒体验（三步上手）

### 第 1 步：启动星图控制台

#### 方式 A：下载预编译包（无需安装 Rust）
前往 [GitHub Releases](https://github.com/xiejun23/Trine/releases) 下载对应系统（Linux / macOS / Windows）的压缩包，解压后直接运行 `./trine --demo`（Windows 为 `trine.exe --demo`）。

#### 方式 B：源码一键启动（需要 Rust 1.80+）
```bash
git clone https://github.com/xiejun23/Trine.git
cd Trine

# 30 秒看演示星图（内存样例数据，不影响真实账本）
./scripts/start.sh --demo

# 正式实时模式（读取本机 SQLite 账本 + 探测近期会话）
./scripts/start.sh

# 局域网 / iPad 副屏只读监工（本机仍可操作）
./scripts/start.sh --lan --read-only-lan
```

启动后在浏览器打开 **http://127.0.0.1:8765/** ：
- **玩星图**：按住任意一颗星体可直接单体拖拽布阵，拖空白处旋转 3D 视角，滚轮缩放，双击重置；点击绕行的飞行器即可定位所属工程与实时日志。
- **配算力**：切到「算力分配」接入你的 API Key / 本地 CLI，在「工作流」里用 **派单预演**（不花钱）预览不同场景的模型分工。

---

### 第 2 步：接入你常用的 CLI / IDE

1. 终端确认二进制和本机工具状态：
   ```bash
   ./target/release/trine probe
   ./target/release/trine status
   ```
2. 点击控制台右上角的 **「接入客户端」**，按你的客户端一键复制配置：
   - **Codex CLI**（`~/.codex/config.toml`）：直接复制 TOML 片段；
   - **Antigravity / Claude Code / Cursor**（`mcpServers`）：直接复制 JSON 片段：
     ```json
     {
       "mcpServers": {
         "trine": { "command": "/绝对路径/target/release/trine-mcp" }
       }
     }
     ```
3. 可选：从「接入客户端」弹窗下载 [skills/trine/SKILL.md](skills/trine/SKILL.md) 放入客户端技能目录，让 Agent 更自然地按三体流程派单。

---

### 第 3 步：日常怎么用

接入后不需要切窗口，直接在你原来的终端 / IDE 对话里说：

- **先不花钱预演分工**：
  > 用 Trine 预演这个项目的开发流程，只查看模型分工和评审步骤。
- **把复杂改动交给三体协作**：
  > 用 Trine 协作修复订单重复提交问题，补齐并发测试。

底层暴露的 4 个标准 MCP 工具：

| 工具 | 用途 |
| --- | --- |
| `trine_status` | 查看路由建议、订阅窗口、日预算和评审余量；传 `project_name` 与 `workflow: "coding"` 可预览历史优选 |
| `trine_list_satellites` | 查看在轨任务与本机近期探测到的会话 |
| `trine_dispatch` | 派发任务（支持 `project_name`、`goal`、`workspace_path`、`workflow`、`acceptance_contract` 等） |
| `trine_consult` | 发起受 5h 门禁保护的 Advisor 高阶评审（`visual_or_tone` / `major_plan_fork` / `rework_arbitration`） |

---

## 进阶机制与详细说明

<details>
<summary><strong>策略预设、工作流导入导出与历史优选</strong></summary>

| 策略 | 小改动 | 方案预审 | 代码评审 | 最多返工 | 单次 HTTP 输出上限 |
| --- | --- | --- | --- | --- | --- |
| 省量优先 | 可直达 | 关闭 | 高风险、强制评审项目、阻塞、检查失败或返工时 | 1 次 | 1,024 Token |
| 均衡 | 可直达 | 高风险时 | 每次协作 | 1 次 | 2,048 Token |
| 质量优先 | 走协作 | 每次协作 | 每次协作 | 2 次 | 4,096 Token |

- **导入 / 导出**：导出的 JSON 仅含策略、角色主备标识与自动优选开关，不含任何密钥或本机路径，适合团队分享。
- **历史自动优选**：`coding` 派单按项目名与 `high_risk` 记录实际效果；同组至少两套搭配各有 3 次有效结果后，自动优先采用通过率高、返工少的组合。
- **需求契约复用**：客户端可附带 `acceptance_contract`（≤2048 UTF-8 字节），启用复用后可跳过一次 Hub 澄清调用。

</details>

<details>
<summary><strong>本机订阅余量与外部采集器对接</strong></summary>

| 来源 | 获取方式 |
| --- | --- |
| Antigravity | 调用 `agy usage --json`，按 Gemini、Claude / GPT 分池 |
| Codex | 通过本机 app-server 读取 `account/rateLimits/read` |
| MiniMax、智谱 GLM / Z.ai、Kimi Code | 从已启用的模型配置或 Claude Code 套餐配置匹配官方域名只读查询 |
| Claude Code 官方订阅 | 将 status line 收到的原始 JSON 管道送入 `trine claude-usage` |
| 其他本机数据源 | 通过 `trine quota-import <标识>` 导入标准 JSON 窗口数据 |

外部采集器标准输入格式示例：
```json
{"label":"团队套餐","windows":[{"label":"5 小时","remaining_pct":62.5},{"label":"每周","remaining_pct":41}]}
```

</details>

<details>
<summary><strong>本地开发与测试验证</strong></summary>

详细目录职责与事务路由规则见 [docs/architecture.md](docs/architecture.md)。网页资源随 Rust 编译嵌入，修改 `apps/web/` 后重新构建即可。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

发布新版本只需打 tag，GitHub Actions 会自动构建全平台二进制并上传至 Releases：
```bash
git tag v0.1.0 && git push origin v0.1.0
```

</details>

---

灵感源自 [TriBody-Agents](https://github.com/AFangTeam/TriBody-Agents) · MIT License
