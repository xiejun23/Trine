import { brandIcon } from './brands.js';

const paths = {
  flow:'M5 8a3 3 0 1 0 0-6 3 3 0 0 0 0 6zm14 14a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8 5h7.5a3.5 3.5 0 1 1 0 7h-7a3.5 3.5 0 1 0 0 7H16',
  upload:'M12 16V3m-5 5 5-5 5 5M4 15v5h16v-5',
  download:'M12 3v13m-5-5 5 5 5-5M4 15v5h16v-5',
  forward:'M4 12h16m-6-6 6 6-6 6',
  down:'m6 9 6 6 6-6', up:'m6 15 6-6 6 6', check:'m4 12 5 5L20 6',
  collapse:'m5 6 6 6-6 6m8-12 6 6-6 6',
  copy:'M8 8h12v13H8zM4 16V4h11',
  pulse: 'M2 12h5l3-9 4 18 3-9h5',
  plug: 'm15 3-4 4m10 2-4 4M9 5l10 10m-2-2-4 4a4.25 4.25 0 0 1-6-6l4-4M7 17l-5 5',
  swap: 'M3 7h17l-4-4m5 14H4l4 4',
  expand: 'M3 9V4h5m8 0h5v5M3 15v5h5m8 0h5v-5',
  shrink: 'M8 4v5H3m13-5v5h5M8 20v-5H3m13 5v-5h5',
  layers: 'm12 3 10 5-10 5L2 8zM2 12l10 5 10-5M2 16l10 5 10-5',
  sliders: 'M4 7h8m4 0h4M4 17h4m4 0h8M16 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M12 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
  ledger: 'M5 19V5a2 2 0 0 1 2-2h12v14H7a2 2 0 0 0 0 4h12m-1-4v4M9 7h6m-6 4h4',
  mouse: 'M5 10a7 7 0 0 1 14 0v4a7 7 0 0 1-14 0zM12 7v3',
  minus: 'M5 12h14', plus: 'M5 12h14M12 5v14', reset: 'M3 5v6h6m-6 0a9 9 0 1 1 2 7',
  pause: 'M8 5v14M16 5v14', play: 'M6 4v16l13-8z', close: 'M6 6l12 12m0-12L6 18',
  dismiss: 'M3 6h18M6 6l1 15h10l1-15M9 6V3h6v3m-5 4v7m4-7v7',
  hub: 'M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9',
  executor: 'm7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16',
  advisor: 'M10 3c0 6-2 9-8 9 6 0 8 3 8 9 0-6 2-9 8-9-6 0-8-3-8-9ZM19 2v5m-2.5-2.5h5',
  folder: 'M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
  terminal: 'm4 6 6 6-6 6m9 0h7', clock: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v5l3 2',
};

export const icon = name => `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="${paths[name]}"></path></svg>`;
export const planetIcon = role => `<span class="object-icon ${esc(role)}" aria-hidden="true"></span>`;
export const $ = id => document.getElementById(id);
export const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;'}[c]));
export const roles = {hub: 'Hub', executor: 'Executor', advisor: 'Advisor'};
const descriptions = {hub: '调度与验收', executor: '执行与交付', advisor: '评审与决策'};
const statuses = {running:'运行中', waiting_decision:'待决策', done_unverified:'待校验', verified:'已验收', paused:'已暂停', failed:'失败'};
const modes = {NOMINAL:'三轨正常', THIN_HUB:'中枢省流', EXEC_FALLBACK:'执行降级', ADVISOR_BREAKER:'顾问熔断', CONSERVE:'全面节能'};
const kinds = {open_ai_compat:'兼容接口', anthropic_api:'Anthropic', gemini_api:'Gemini', cli_subprocess:'CLI'};
const percent = q => q?.remaining_pct == null ? '—' : `${Number(q.remaining_pct.toFixed(1))}%`;
const money = value => `$${value.toFixed(value > 0 && value < 0.01 ? 6 : 2)}`;
const quotaLabel = quota => ({
  subscription_window:quota?.window_label, api_budget_ledger:'本地日预算', demo:'演示余量',
}[quota?.source] || '额度未知');

function elapsed(seconds) {
  const minutes = Math.floor(seconds / 60);
  const pad = n => String(n).padStart(2, '0');
  return `${minutes >= 60 ? `${Math.floor(minutes / 60)}:` : ''}${pad(minutes % 60)}:${pad(seconds % 60)}`;
}

// Polling should leave focused controls and selected log text in place.
const rendered = new Map();
function update(id, markup) {
  if (rendered.get(id) === markup) return;
  rendered.set(id, markup);
  const container = $(id);
  const buttons = [...container.querySelectorAll('button,select')];
  const focused = buttons.indexOf(document.activeElement);
  container.innerHTML = markup;
  if (focused >= 0) container.querySelectorAll('button,select')[focused]?.focus({preventScroll:true});
}

// A demo snapshot contains only fixtures, including a simulated Codex watcher.
export function orbitActivity(snapshot) {
  const groups = new Map();
  const projects = new Set();
  const observed = [];
  const history = [];
  let running = 0;
  for (const task of snapshot.satellites) {
    if (!snapshot.is_demo && ['codex-watcher', 'claude-watcher'].includes(task.source)) {
      observed.push(task);
      continue;
    }
    const project = task.workspace_path?.trim() || task.project_name?.trim();
    if ((!snapshot.is_demo && task.source !== 'mcp-dispatch') || !project ||
        !Object.hasOwn(roles, task.planet) || !['running', 'waiting_decision', 'paused'].includes(task.status)) {
      history.push(task);
      continue;
    }
    projects.add(project);
    const key = `${task.planet}:${project}`;
    if (!groups.has(key)) {
      groups.set(key, {
        id: task.id, planet: task.planet, project_name: task.project_name || project,
        label: `${roles[task.planet]} / ${project}`, tasks: [], running: false,
      });
    }
    const group = groups.get(key);
    group.tasks.push(task);
    if (task.status === 'running') {
      group.running = true;
      running++;
    }
  }
  return {groups: [...groups.values()], projects: projects.size, running, observed, history};
}

export function renderHeader({snapshot, routing, read_only, local}) {
  const demo = snapshot.is_demo;
  $('mode-pill').textContent = (demo ? '演示' : '实时') + (read_only ? '·只读' : '');
  $('mode-pill').className = demo ? 'mode-dot demo' : 'mode-dot live';
  $('routing-pill').textContent = modes[routing.global_mode] || routing.global_mode;
  $('mobile-routing').textContent = $('routing-pill').textContent;
  for (const tag of [$('routing-pill').parentElement, $('mobile-routing')]) {
    tag.classList.toggle('warning', routing.global_mode !== 'NOMINAL');
  }
  $('btn-toggle-mode').disabled = read_only;
  $('btn-toggle-mode').querySelector('span').textContent = demo ? '切回实时' : '演示';
  $('btn-add-provider').disabled = read_only;
  document.querySelector('[data-kind="cli_subprocess"]').disabled = !local;
  const {groups} = orbitActivity(snapshot);
  update('planet-mini-rings', Object.entries(roles).map(([id, name]) => {
    const quota = snapshot.quotas[id];
    const pct = percent(quota);
    const satellites = groups.filter(group => group.planet === id);
    const active = satellites.reduce((count, group) => count + group.tasks.length, 0);
    const title = `${name} ${quotaLabel(quota)} ${pct}，${demo ? '演示 ' : ''}${satellites.length} 个项目，${active} 项在轨任务`;
    return `<button data-focus-planet="${id}" class="${id}" title="${esc(title)}">
      <span class="mini-ring" style="--value:${quota?.remaining_pct ?? 0}%"></span>${name}<b>${pct}</b></button>`;
  }).join(''));
}

export function renderTasks({snapshot, read_only}, selected) {
  const {groups, projects, running, observed, history} = orbitActivity(snapshot);
  const demo = snapshot.is_demo ? '演示 ' : '';
  update('orbit-summary', `${icon('folder')}${demo}${projects} 个项目<span class="sep"></span>${icon('layers')}${groups.length} 颗卫星`);
  $('sat-count-meta').textContent = `${demo}${running} 项运行中`;
  $('satellite-list').setAttribute('aria-busy','false');
  const unknown = '本机探测 / 角色未知';
  function row(task, watcher = false) {
    const role = watcher ? unknown : roles[task.planet] || '角色未知';
    const detail = watcher ? unknown : `${task.project_name} / ${task.model}`;
    const status = watcher ? '近期活动' : statuses[task.status] || task.status;
    return `<button class="sat-row ${watcher ? 'observed' : esc(task.planet)}" data-sat-id="${esc(task.id)}" aria-pressed="${selected === task.id}">
      <span class="role-icon" title="${esc(role)}">${watcher ? icon('terminal') : planetIcon(task.planet)}</span>
      <span class="task-name"><strong title="${esc(task.label)}">${esc(task.label)}</strong><span title="${esc(watcher ? unknown : `${task.project_name} / ${role} / ${task.model}`)}">${esc(detail)}</span></span>
      <span class="task-info"><span class="status ${watcher ? '' : esc(task.status)}">${!watcher && task.status === 'running' ? icon('pulse') : ''}${esc(status)}</span><time>${elapsed(task.elapsed_secs)}${watcher ? ' 前' : ''}</time></span>
    </button>`;
  }
  const activeRows = groups.map(group => {
    if (group.tasks.length === 1) return row(group.tasks[0]);
    return `<div class="sat-group" role="group" aria-label="${esc(group.label)}">
      <p title="${esc(group.label)}">${esc(group.project_name)} / ${roles[group.planet]}　${group.tasks.length} 项任务</p>
      ${group.tasks.map(task => row(task)).join('')}</div>`;
  }).join('');
  update('satellite-list', [
    activeRows,
    observed.length ? `<p class="sat-section">本机探测</p>${observed.map(task => row(task, true)).join('')}` : '',
    history.length ? `<p class="sat-section">历史记录</p>${history.map(task => row(task)).join('')}` : '',
  ].join('') || '<p class="empty">暂时没有任务。通过 CLI / IDE 派单后，任务会出现在这里。</p>');
  const sat = snapshot.satellites.find(s => s.id === selected);
  if (!sat) return update('satellite-inspector', '');
  const watcher = observed.includes(sat);
  const runningTask = sat.status === 'running';
  const canPause = snapshot.is_demo && (runningTask || sat.status === 'paused');
  const canDismiss = snapshot.is_demo || (sat.source === 'mcp-dispatch' && !runningTask);
  const fields = [
    [watcher ? '目录线索' : '工程目录', sat.workspace_path || '未知'],
    ['所属角色', watcher ? unknown : `${demo}${roles[sat.planet]}（${descriptions[sat.planet]}）`],
    ['使用模型', sat.model],
    ['涉及文件', sat.modified_files.join('、') || '暂无'],
    ['校验指纹', sat.verified_hash || (watcher ? '无' : '等待验收')],
  ];
  update('satellite-inspector', `
    <div class="section-head"><h2>任务详情</h2>
      <div class="actions">
        ${!read_only && canPause ? `<button data-sat-action="${runningTask ? 'pause':'resume'}">${icon(runningTask ? 'pause':'play')}${runningTask ? '暂停':'恢复'}</button>` : ''}
        ${!read_only && canDismiss ? `<button data-sat-action="dismiss" aria-label="清除" title="清除任务">${icon('dismiss')}</button>` : ''}
      </div>
    </div>
    <p class="task-summary">${esc(sat.label)}</p>
    <dl>${fields.map(([key, value]) => `<dt>${key}</dt><dd>${esc(value)}</dd>`).join('')}</dl>
    <h3>${icon('terminal')}运行日志</h3>
    <div class="log-box" tabindex="0">${sat.log_tail.map(line => `<div>${esc(line)}</div>`).join('') || '暂无日志输出'}</div>`);
}

const localTime = (iso, date = false) => new Date(iso).toLocaleString('zh-CN', {
  ...(date ? {month:'numeric',day:'numeric'} : {}), hour:'2-digit',minute:'2-digit',hour12:false,
});

function renderPool(pool, now) {
  const fresh = pool.synced_at && now - Date.parse(pool.synced_at) < 600000;
  const status = pool.synced_at ? `${fresh ? '同步于' : '已过期'} ${localTime(pool.synced_at, !fresh)}` : '未同步';
  const windows = pool.windows.map(w => {
    const valid = fresh && (!w.resets_at || Date.parse(w.resets_at) > now);
    const remaining = w.remaining_pct;
    const value = valid ? (remaining == null ? '无限制' : percent(w)) : '待同步';
    const reset = valid && w.resets_at ? `${localTime(w.resets_at, true)} 重置` : '';
    return `<div class="quota-window">
      <span>${esc(w.label)}</span>
      <b class="${valid && remaining != null && remaining <= 15 ? 'failed' : ''}">${value}</b>
      <span class="meta">${reset}</span>
    </div>`;
  }).join('');
  return `<div class="quota-pool">
    <div class="shares"><strong>${esc(pool.label)}</strong><span class="meta">${status}</span></div>
    ${windows}${pool.error ? `<p class="quota-error">${esc(pool.error)}</p>` : ''}
  </div>`;
}

function renderHistory(history) {
  const reason = {
    manual:'按手动顺序派单', insufficient_samples:'等待更多样本',
    no_eligible_combination:'暂无可用组合', history:'按历史优选',
  };
  const excluded = {
    insufficient_samples:'样本不足', low_pass_rate:'通过率低', outside_chain:'模型已变更或移出',
    exhausted:'额度用尽', low_quota:'余量低',
  };
  return history.map(group => {
    const candidates = group.candidates.slice(0,3).map(({models, stats, excluded:skip}, index) => {
      const recommended = index === 0 && group.recommended;
      const chain = models.map((m,i) =>
        `<span class="${Object.keys(roles)[i]}" title="${esc(m.provider)}">${esc(m.model)}</span>`).join(' → ');
      const tokens = stats.avg_tokens == null ? '用量不全' : `平均 ${stats.avg_tokens.toLocaleString()} token`;
      const duration = stats.avg_ms < 1000 ? `${stats.avg_ms} 毫秒` : `${(stats.avg_ms/1000).toFixed(1)} 秒`;
      const rejected = stats.samples - stats.verified - stats.approved_drafts;
      return `<div class="combination">
        <div>${recommended ? '<strong>推荐　</strong>' : ''}${chain}</div>
        <p>${stats.samples} 次 · 验收 ${stats.verified} · 草稿通过 ${stats.approved_drafts} · 未通过 ${rejected} · 返工 ${stats.repairs}</p>
        <p>${tokens} · 平均 ${duration}${skip ? ` · ${excluded[skip]}` : ''}</p>
      </div>`;
    }).join('');
    return `<div class="feed">
      <div class="shares"><strong>${esc(group.project)}${group.high_risk ? ' · 高风险' : ''}</strong><span class="meta">${reason[group.reason]}</span></div>
      ${candidates}
    </div>`;
  }).join('');
}

function poolSelector(p, subscriptions) {
  if (!subscriptions) return '';
  const pools = Object.entries(subscriptions.pools);
  if (!pools.length && !p.quota_pool) return '';
  const auto = subscriptions.pools[subscriptions.bindings[p.id]];
  const missing = p.quota_pool && !subscriptions.pools[p.quota_pool];
  return `<label class="quota-select">订阅额度池
    <select data-quota-provider="${esc(p.id)}" aria-label="${esc(p.label)} 订阅额度池">
      <option value="">自动识别${auto ? ` · ${esc(auto.label)}` : ''}</option>
      ${missing ? `<option value="${esc(p.quota_pool)}" selected>原额度池未同步</option>` : ''}
      ${pools.map(([key,pool]) => `<option value="${esc(key)}" ${key === p.quota_pool ? 'selected' : ''}>${esc(pool.label)}</option>`).join('')}
    </select>
  </label>`;
}

export function renderProviders({config, snapshot, read_only, local, subscriptions, history, editor}) {
  const {providers, bindings} = config;
  const label = id => providers.find(p => p.id === id)?.label || id;
  update('role-slots', Object.entries(roles).map(([id,name]) => {
    const binding = bindings[id];
    const quota = snapshot.quotas[id];
    const fallbacks = binding?.fallback_provider_ids.map(label).join(' → ');
    return `<section class="role-slot ${id}" id="role-${id}" tabindex="-1">
      <div><strong>${planetIcon(id)}${name}</strong><span>${esc(label(quota?.provider_id || binding?.primary_provider_id) || '未绑定')}</span><b>${percent(quota)}</b></div>
      <div class="bar"><span style="width:${quota?.remaining_pct ?? 0}%"></span></div>
      <div class="meta">${esc(quotaLabel(quota))}${quota?.provider_id && quota.provider_id !== binding.primary_provider_id ? ` · 主模型 ${esc(label(binding.primary_provider_id))}` : ''}</div>
      <span class="muted">备选顺序　${esc(fallbacks || '无')}</span></section>`;
  }).join(''));
  $('local-routing').hidden = !local;
  if (local) {
    $('btn-auto').setAttribute('aria-checked', config.auto_select);
    const pools = Object.values(subscriptions.pools);
    update('subscription-pools', pools.map(p => renderPool(p, Date.parse(snapshot.server_time))).join('') ||
      '<p>等待同步。可接入套餐接口或通过本地命令导入额度。</p>');
    update('combination-history', `<p>${history.length ? 'Hub → Executor → Advisor，按近 90 天的表现排名。' : '暂无协作记录。派单时使用 workflow = coding 开始积累。'}同项目、同风险的两套组合各有 3 次结果后可自动优选。</p>${renderHistory(history)}`);
  }
  $('pool-count-meta').textContent = `${providers.filter(p => p.enabled && p.model).length} 个模型档案`;
  const source = p => editor?.connections.find(c => c.id === (p.connection_id || `profile:${p.id}`));
  $('binding-note').textContent = read_only ? '当前为只读模式' : '选择角色切换主模型，原主模型进入备选列表。额度池仅用于判断余量，同一套餐的模型可共用。';
  update('provider-pool', providers.map(p => `
    <div class="pool-row">
      <div><strong>${brandIcon(source(p))}${esc(p.label)}</strong><div class="actions"><span class="muted">${kinds[p.kind]}</span>
      ${local && !p.connection_id ? `<button data-edit-provider="${esc(p.id)}" aria-label="编辑 ${esc(p.label)}">编辑</button>` : ''}</div></div>
      <div class="muted">${esc(p.model || '仅连接 · 在工作流中选择模型')}${p.daily_budget_usd != null ? ` / ${money(p.daily_budget_usd)} 每日` : ''}</div>
      ${local ? `<div class="meta">${esc(p.connection_id ? '目录选取' : source(p)?.origin || '本机配置')} · ${esc(source(p)?.source || '连接不可用')}</div>` : ''}
      ${editor?.missing_keys.includes(p.id) ? `<p class="quota-error">控制台进程未检测到 ${esc(p.api_key_env)}</p>` : ''}
      ${poolSelector(p, subscriptions)}
      <div class="actions">${Object.entries(roles).map(([id,name]) => `
        <button data-assign-planet="${id}" data-provider-id="${esc(p.id)}" class="${id}" aria-pressed="${bindings[id]?.primary_provider_id === p.id}" ${read_only || !p.enabled || !p.model ? 'disabled' : ''}>${name}</button>`).join('')}</div>
    </div>`).join('') || '<p class="empty">请先接入模型。</p>');
}

export function renderLedger({snapshot, routing}) {
  const {cost, is_demo, gates, dispatches} = snapshot;
  const budget = routing.gate_budget;
  $('savings-hero').innerHTML = `
    <div class="kpi-card">
      <span>${is_demo ? '今日预估节省' : '今日实际消耗'}</span>
      <strong class="${is_demo ? 'kpi-good' : ''}">${money(is_demo ? cost.saved_usd_today : cost.actual_usd_today)}</strong>
      <small>${is_demo ? `基准 ${money(cost.baseline_opus_usd_today)}` : '按上报用量估算'}</small>
    </div>
    <div class="kpi-card">
      <span>${is_demo ? '今日实际消耗' : '今日总用量'}</span>
      <strong>${is_demo ? money(cost.actual_usd_today) : `${((cost.tokens_hub_today + cost.tokens_executor_today + cost.tokens_advisor_today) / 1000).toFixed(1)}K`}</strong>
      <small>${is_demo ? '三轨分流后' : 'UTC 当日累计'}</small>
    </div>
    <div class="kpi-card">
      <span>Advisor 门禁</span>
      <strong>${budget.remaining}/${budget.limit}</strong>
      <small>${budget.window_hours}h 窗口余量</small>
    </div>`;
  const total = cost.tokens_hub_today + cost.tokens_executor_today + cost.tokens_advisor_today;
  const shares = Object.keys(roles).map(id => ({id, pct: total ? cost[`tokens_${id}_today`] / total * 100 : 0}));
  $('token-split-card').innerHTML = `<div>今日用量　${total.toLocaleString()} token</div>
    <div class="bar">${shares.map(s => `<span class="${s.id}" style="width:${s.pct}%"></span>`).join('')}</div>
    <div class="shares">${shares.map(s => `<span class="${s.id}">${roles[s.id]} ${s.pct.toFixed(1)}%</span>`).join('')}</div>`;
  $('gate-heading').textContent = `Advisor ${budget.window_hours}h 门禁`;
  $('gate-budget-meta').textContent = `剩余 ${budget.remaining}/${budget.limit} 次`;
  $('gate-list').innerHTML = gates.map(g => `<div class="feed"><strong>${esc(g.project_name)} / ${esc(g.gate)}</strong>${g.override_used ? ' 强制放行' : ''}<p>${esc(g.reason)}</p></div>`).join('') || '<p class="empty">当前窗口暂无评审。</p>';
  $('dispatch-list').innerHTML = dispatches.map(d => `<div class="feed"><strong>${roles[d.source]} → ${roles[d.target]}</strong>　${esc(d.project_name)}<p>${esc(d.summary)}</p></div>`).join('') || '<p class="empty">暂无派单记录。</p>';
}
