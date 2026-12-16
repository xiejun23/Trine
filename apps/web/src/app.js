import './orbit.js';
import { brandIcon } from './brands.js';
import { $, icon, renderHeader, renderTasks, renderProviders, renderLedger } from './views.js';
import { mountWorkflow } from './workflow.js';
import { mountDock } from './dock.js';

let state;
let selected;
let refreshing;
const tabs = [...document.querySelectorAll('.tab')];
const form = $('provider-form');
const modal = $('provider-modal');
const formError = form.querySelector('.form-error');
let editing;
const errorMessages = {
  unknown_connection: '连接已移除，请重新选择',
  connection_unavailable: '连接不可用，请检查本机配置',
  connection_in_use: '已有模型引用该连接，请使用新标识接入其他接口。',
  catalog_expired: '模型目录已变更或过期，请刷新对应连接。',
  catalog_network: '接口无法访问，请检查地址或服务',
  catalog_auth: '目录授权失败，请检查密钥或套餐',
  catalog_unsupported: '接口未开放目录，可手动配置',
  catalog_rate_limit: '查询频率受限，请稍后重试',
  catalog_timeout: '读取超时，请重试',
  catalog_format: '目录格式不受支持',
  catalog_limit: '目录过大，读取已停止',
  cli_unavailable: '本机命令读取失败，请检查登录状态',

  read_only_lan: '当前连接为只读模式，请在服务端本机操作。',
  invalid_provider: '请检查模型配置、单价和预算。',
  invalid_url: '请填写有效的 HTTP 或 HTTPS 接口根地址。',
  storage_error: '读取或保存失败，请检查本机配置和数据目录。',
  missing_task: '任务已结束或移除，请刷新后重试。',
  invalid_command: '请填写命令和参数数组。',
  invalid_pool: '额度池已变更，请刷新后重新选择。',
  invalid_key: '更换接口或协议后，请重新提供对应的密钥。',
  invalid_policy: '请核对工作流规则和本机 coding.json 设置。',
  workflow_conflict: '本机配置已变更。可先导出草稿，点击还原后重新编辑。',
};

document.querySelectorAll('[data-icon]').forEach(el => el.outerHTML = icon(el.dataset.icon));

async function request(url, body) {
  const options = body ? {method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)} : {};
  const response = await fetch(url, {...options, signal:AbortSignal.timeout(10000)});
  if (!response.ok) {
    const data = await response.json().catch(() => ({}));
    throw new Error(errorMessages[data.error] || `请求失败（${response.status}）`);
  }
  return response.json();
}

function showError(error) {
  $('error').hidden = false;
  $('error').textContent = error.message || '无法连接本机服务';
}

function refresh() {
  if (refreshing) return refreshing;
  refreshing = request('/api/state').then(next => {
    state = next;
    const tasks = state.snapshot.satellites;
    if (!tasks.some(s => s.id === selected)) selected = tasks[0]?.id;
    renderHeader(state);
    renderTasks(state, selected);
    renderProviders(state);
    renderLedger(state);
    workflow.update(state);
    renderConnection();
    orbit.update(state.snapshot, selected);
    $('error').hidden = true;
  }).catch(showError).finally(() => { refreshing = null; });
  return refreshing;
}

async function save(button, url, body) {
  button.disabled = true;
  button.setAttribute('aria-busy', 'true');
  try {
    await request(url, body);
    await refreshing;
    await refresh();
    return true;
  } catch (error) {
    if (modal.open) formError.textContent = error.message;
    else showError(error);
    return false;
  } finally {
    button.disabled = false;
    button.removeAttribute('aria-busy');
  }
}

const workspace = $('workspace');
const pane = $('inspector-pane');
mountDock(workspace, pane);

function focusMap(full) {
  workspace.classList.toggle('orbit-only', full);
  pane.inert = full;
  $('dock-reopen').hidden = !full;
  const btn = $('btn-focus-orbit');
  btn.title = full ? '退出全屏' : '全屏星图';
  btn.setAttribute('aria-label', btn.title);
  btn.setAttribute('aria-pressed', full);
  btn.innerHTML = icon(full ? 'shrink' : 'expand');
}

$('dock-collapse').onclick = () => {
  focusMap(true);
  $('dock-reopen').focus({preventScroll:true});
};
$('dock-reopen').onclick = () => {
  focusMap(false);
  $('dock-collapse').focus({preventScroll:true});
};

function switchTab(name) {
  if (!tabs.some(t => t.dataset.tab === name && !t.hidden)) name = 'satellites';
  focusMap(false);
  for (const tab of tabs) {
    const active = tab.dataset.tab === name;
    tab.classList.toggle('active', active);
    tab.tabIndex = active ? 0 : -1;
    tab.setAttribute('aria-selected', active);
    $(`panel-${tab.dataset.tab}`).hidden = !active;
  }
  pane.scrollTop = 0;
  if (location.hash !== `#${name}`) history.replaceState(null, '', `#${name}`);
  workflow.show(name === 'workflow');
}

function showRole(role) {
  if (state?.editor?.draft) {
    switchTab('workflow');
    $(`connection-${role}`)?.focus();
    return;
  }
  switchTab('providers');
  $(`role-${role}`)?.focus();
}

function selectTask(id) {
  if (!state) return;
  selected = id;
  switchTab('satellites');
  renderTasks(state, id);
  orbit.update(state.snapshot, id);
  document.querySelector('.sat-row[aria-pressed=true]')?.scrollIntoView({block:'nearest'});
}

const orbit = window.TrineOrbit.mount($('orbit-gl'), $('orbit-fx'), $('orbit-overlay'), {
  icon,
  onSelectPlanet: showRole,
  onSelectSatellite: selectTask,
  onZoom: zoom => { $('zoom-level').textContent = `${Math.round(zoom * 100)}%`; },
  onPause: paused => {
    $('btn-orbit-pause').innerHTML = paused ? `${icon('play')}继续` : `${icon('pause')}暂停`;
  },
});

const workflow = mountWorkflow({request, refresh:async () => {
  await refreshing;
  await refresh();
}, switchTab, setModels:orbit.setModels, editProvider});

for (const tab of tabs) {
  tab.onclick = () => switchTab(tab.dataset.tab);
  tab.onkeydown = event => {
    if (!['ArrowRight','ArrowLeft'].includes(event.key)) return;
    const visible = tabs.filter(t => !t.hidden);
    const next = visible[(visible.indexOf(tab) + (event.key === 'ArrowRight' ? 1 : -1) + visible.length) % visible.length];
    next.click();
    next.focus();
  };
}
$('planet-mini-rings').onclick = event => {
  const btn = event.target.closest('button');
  if (btn) showRole(btn.dataset.focusPlanet);
};
$('satellite-list').onclick = event => {
  const row = event.target.closest('[data-sat-id]');
  if (row) selectTask(row.dataset.satId);
};
$('satellite-inspector').onclick = event => {
  const button = event.target.closest('[data-sat-action]');
  if (!button) return;
  const action = button.dataset.satAction;
  if (action === 'dismiss' && !confirm('从任务列表清除这条记录？')) return;
  save(button, `/api/satellites/${encodeURIComponent(selected)}/action`, {action});
};
$('provider-pool').onclick = event => {
  const edit = event.target.closest('[data-edit-provider]');
  if (edit) return editProvider(edit.dataset.editProvider);
  const button = event.target.closest('[data-assign-planet]');
  if (!button || button.getAttribute('aria-pressed') === 'true') return;
  save(button, '/api/bindings', {planet:button.dataset.assignPlanet, primary_provider_id:button.dataset.providerId});
};
$('provider-pool').onchange = async event => {
  const select = event.target.closest('[data-quota-provider]');
  if (!select) return;
  const provider_id = select.dataset.quotaProvider;
  const previous = state.config.providers.find(p => p.id === provider_id)?.quota_pool;
  const saved = await save(select, '/api/subscriptions/bind', {provider_id, quota_pool:select.value || null});
  if (!saved) select.value = previous || '';
};
$('btn-auto').onclick = event => save(event.currentTarget, '/api/auto-select', {enabled:!state.config.auto_select});
$('btn-sync').onclick = async event => {
  const btn = event.currentTarget;
  const label = btn.querySelector('span');
  label.textContent = '同步中…';
  await save(btn, '/api/subscriptions/refresh', {});
  label.textContent = '刷新额度';
};
$('btn-toggle-mode').onclick = event => save(event.currentTarget, '/api/mode', {demo:!state.snapshot.is_demo});
$('flow-add').onclick = () => switchTab('providers');
function renderConnection() {
  const command = state?.editor?.mcp || 'trine-mcp';
  const home = state?.editor?.home;
  const codex = $('client-kind').value === 'codex';
  const config = codex
    ? `[mcp_servers.trine]\ncommand = ${JSON.stringify(command)}\ntool_timeout_sec = 600${home ? `\nenv = { TRINE_HOME = ${JSON.stringify(home)} }` : ''}`
    : JSON.stringify({mcpServers:{trine:{command,env:home?{TRINE_HOME:home}:undefined}}},null,2);
  if ($('mcp-config').textContent === config) return;
  $('mcp-config').textContent = config;
  const cli = command.replace(/trine-mcp(\.exe)?$/, 'trine$1');
  const bin = /^[\w./-]+$/.test(cli) ? cli : `'${cli.replaceAll("'", "'\\''")}'`;
  $('cli-check').textContent = `${bin} probe\n${bin} status`;
  $('config-location').textContent = codex ? '添加到运行 Codex 的环境中的 ~/.codex/config.toml。' : '合并到客户端的 mcpServers 配置中。';
  $('skill-location').textContent = codex ? '将下载的文件放入项目的 .agents/skills/trine/ 目录，在新会话中试一句。' : '将下载的文件放入客户端技能目录下的 trine/ 中，在新会话中试一句。';
}
$('client-kind-seg').onclick = event => {
  const btn = event.target.closest('button[data-val]');
  if (!btn) return;
  $('client-kind').value = btn.dataset.val;
  for (const b of $('client-kind-seg').querySelectorAll('button')) {
    b.setAttribute('aria-pressed', b === btn);
  }
  renderConnection();
};
renderConnection();
async function copyCode(button, sourceId) {
  const original = button.innerHTML;
  try {
    await navigator.clipboard.writeText($(sourceId).textContent);
    button.textContent = '已复制';
  } catch {
    window.getSelection().selectAllChildren($(sourceId));
    button.textContent = '已选中，请手动复制';
  }
  setTimeout(() => { button.innerHTML = original; }, 2000);
}
$('copy-config').onclick = event => copyCode(event.currentTarget, 'mcp-config');
$('copy-cli').onclick = event => copyCode(event.currentTarget, 'cli-check');

$('ledger-filter').onclick = event => {
  const btn = event.target.closest('button[data-filter]');
  if (!btn) return;
  const f = btn.dataset.filter;
  for (const b of $('ledger-filter').querySelectorAll('button')) {
    b.setAttribute('aria-pressed', b === btn);
  }
  $('ledger-gates-wrap').hidden = f === 'dispatches';
  $('ledger-dispatches-wrap').hidden = f === 'gates';
};
$('btn-focus-orbit').onclick = () => focusMap(!workspace.classList.contains('orbit-only'));
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && !document.querySelector('dialog[open]')) focusMap(false);
});
const actions = {reset: orbit.reset, 'zoom-in': () => orbit.zoomBy(0.1), 'zoom-out': () => orbit.zoomBy(-0.1), pause: orbit.togglePause};
document.querySelectorAll('[data-orbit]').forEach(btn => { btn.onclick = actions[btn.dataset.orbit]; });

for (const [dialogId, trigger, close] of [['provider-modal','btn-add-provider','btn-cancel-provider'],['connect-modal','btn-open-connect','btn-close-connect']]) {
  const dialog = $(dialogId);
  $(trigger).onclick = () => dialog.showModal();
  $(close).onclick = $(`${close}-2`).onclick = () => dialog.close();
  dialog.onclick = event => {
    const box = dialog.getBoundingClientRect();
    if (event.target === dialog && (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom)) dialog.close();
  };
}

const endpoints = {
  open_ai_compat:['https://api.openai.com/v1', 'OPENAI_API_KEY'],
  anthropic_api:['https://api.anthropic.com/v1', 'ANTHROPIC_API_KEY'],
  gemini_api:['https://generativelanguage.googleapis.com/v1beta', 'GEMINI_API_KEY'],
};
function setKind(kind) {
  const cli = kind === 'cli_subprocess';
  form.elements.kind.value = kind;
  form.elements.model.required = cli;
  form.elements.model.placeholder = cli ? '命令使用的模型名' : '留空，接入后按连接读取';
  formError.textContent = '';
  form.querySelectorAll('[data-kind]').forEach(btn => btn.setAttribute('aria-pressed', btn.dataset.kind === kind));
  form.querySelectorAll('[data-cli], [data-api]').forEach(label => {
    label.hidden = cli !== label.hasAttribute('data-cli');
    label.querySelector('input').disabled = label.hidden;
  });
  if (!cli) [form.elements.base_url.placeholder, form.elements.api_key_env.placeholder] = endpoints[kind];
}
for (const button of form.querySelectorAll('[data-kind]')) {
  const kind = button.dataset.kind;
  const logo = {anthropic_api:'anthropic', gemini_api:'gemini'}[kind];
  button.insertAdjacentHTML('afterbegin', logo ? brandIcon({id:logo}) : icon(kind === 'open_ai_compat' ? 'plug' : 'terminal'));
  button.onclick = () => setKind(kind);
}
function editProvider(id) {
  const profile = state.config.providers.find(p=>p.id===id);
  if (!profile || !state.local) return;
  editing = profile;
  setKind(profile.kind);
  $('provider-title').textContent = '编辑模型';
  form.querySelector('[type=submit]').textContent = '保存修改';
  form.elements.id.readOnly = true;
  for (const key of ['id','label','model','daily_budget_usd','input_usd_per_m','output_usd_per_m','api_key_env','base_url']) {
    form.elements[key].value = profile[key] ?? '';
  }
  form.elements.cli_command.value = profile.cli_command ? JSON.stringify(profile.cli_command) : '';
  if (profile.api_key) form.elements.api_key.placeholder = '留空保留原密钥';
  modal.showModal();
}
modal.onclose = () => {
  editing = null;
  $('provider-title').textContent = '接入模型';
  form.querySelector('[type=submit]').textContent = '保存并加入算力池';
  form.elements.id.readOnly = false;
  form.elements.api_key.placeholder = '可选，优先于环境变量';
  form.reset();
  setKind('open_ai_compat');
};
setKind('open_ai_compat');
form.onsubmit = async event => {
  event.preventDefault();
  const data = new FormData(form);
  const field = name => data.get(name)?.trim() || null;
  const id = field('id');
  const kind = field('kind');
  const budget = Number(field('daily_budget_usd')) || null;
  const input = Number(field('input_usd_per_m'));
  const output = Number(field('output_usd_per_m'));
  let command = null;
  if (!id || !field('label') || (kind === 'cli_subprocess' && !field('model'))) return formError.textContent = '请填写标识、显示名称和命令所用的模型名。';
  if (editing?.id !== id && state.config.providers.some(p => p.id === id)) return formError.textContent = '该标识已存在，请使用其他标识。';
  if (budget && !input && !output) return formError.textContent = '设置每日预算时请填写模型单价。';
  if (kind === 'cli_subprocess') {
    try { command = JSON.parse(field('cli_command')); } catch { command = null; }
    if (!Array.isArray(command) || !command.length || !command.every(arg => typeof arg === 'string' && arg.trim())) {
      return formError.textContent = '请填写命令和参数，例如 ["codex", "exec"]。';
    }
  }
  formError.textContent = '';
  const ok = await save(event.submitter, '/api/providers', {
    id, kind, label:field('label'), model:field('model') || '', base_url:field('base_url'),
    api_key_env:field('api_key_env') || (!field('base_url') && !command ? endpoints[kind][1] : null),
    api_key:command ? null : field('api_key') || editing?.api_key || null, cli_command:command, daily_budget_usd:budget,
    quota_pool:editing?.quota_pool || null,
    input_usd_per_m:input, output_usd_per_m:output, enabled:editing?.enabled ?? true,
  });
  if (ok) modal.close();
};

switchTab(location.hash.slice(1));
window.addEventListener('hashchange', () => switchTab(location.hash.slice(1)));
refresh();
setInterval(() => { if (!document.hidden) refresh(); }, 4000);
document.addEventListener('visibilitychange', () => { if (!document.hidden) refresh(); });
