import { $, esc, icon, planetIcon, roles } from './views.js';
import { createCatalog } from './catalog.js';

const presets = {
  efficient: {small_direct:true, reuse_contract:true, plan_review:'off', final_review:'on_risk', max_repairs:1, max_output_tokens:1024},
  balanced: {small_direct:true, reuse_contract:true, plan_review:'high_risk', final_review:'always', max_repairs:1, max_output_tokens:2048},
  thorough: {small_direct:false, reuse_contract:true, plan_review:'always', final_review:'always', max_repairs:2, max_output_tokens:4096},
};
const purpose = {hub:'需求梳理', executor:'代码实现', advisor:'评审攻坚'};
const steps = {
  direct_hub:['hub','直接处理'], direct_executor:['executor','直接执行'],
  plan:['hub','梳理需求'], reuse_contract:['hub','复用需求'], plan_review:['advisor','方案预审'],
  implement:['executor','编写代码'], verify:['executor','本地检查'], review:['advisor','代码评审'],
};

function equalSettings(left, right) {
  return left.auto_select === right.auto_select && Object.keys(right.policy).every(key => left.policy[key] === right.policy[key]) &&
    Object.keys(roles).every(id => left.roles[id].primary === right.roles[id].primary &&
      JSON.stringify(left.roles[id].fallbacks) === JSON.stringify(right.roles[id].fallbacks));
}

// Reconstruct a portable workflow from an allowlist. A file cannot supply model credentials or commands.
function importSettings(file) {
  const {policy, auto_select} = file;
  if (file.version !== 1 || typeof auto_select !== 'boolean' ||
    !['enabled','small_direct','reuse_contract'].every(k => typeof policy?.[k] === 'boolean') ||
    !['off','high_risk','always'].includes(policy.plan_review) || !['always','on_risk'].includes(policy.final_review) ||
    ![0,1,2].includes(policy.max_repairs) || !Number.isInteger(policy.max_output_tokens) ||
    policy.max_output_tokens < 256 || policy.max_output_tokens > 8192) throw new Error('invalid policy');
  const clean = {auto_select, policy:{enabled:policy.enabled}, roles:{}};
  for (const key of Object.keys(presets.balanced)) clean.policy[key] = policy[key];
  for (const role of Object.keys(roles)) {
    const {primary, fallbacks} = file.roles[role];
    if (!Array.isArray(fallbacks) || ![primary,...fallbacks].every(id => typeof id === 'string' && id.trim()) ||
      new Set([primary,...fallbacks]).size !== fallbacks.length + 1) throw new Error('invalid model list');
    clean.roles[role] = {primary, fallbacks};
  }
  return clean;
}

export function mountWorkflow({request, refresh, switchTab, setModels, editProvider}) {
  const form = $('workflow-form');
  const fields = form.elements;
  const presetButtons = [...form.querySelectorAll('[data-preset]')];
  const message = $('flow-message');
  const roleList = $('flow-roles');
  const preview = $('flow-preview');
  let base, draft, latest;
  let active = false;
  let expanded;
  let timer;
  let generation = 0;
  let saving = false;
  let lastRefresh;
  let repairLimit = 2;

  const catalog = createCatalog(request, updatePickers);
  const {provider, modelName:name, choices} = catalog;
  const incomplete = () => Object.keys(roles).some(role => choices.has(role));
  const dirty = () => incomplete() || !equalSettings(base, draft);
  const conflict = () => !equalSettings(base, latest);
  const unavailable = () => incomplete() || Object.values(draft.roles).some(chain => [chain.primary,...chain.fallbacks].some(id => !provider(id)));

  function updateModels() {
    if (!draft) return;
    const current = active ? draft : latest;
    const names = {};
    for (const role of Object.keys(roles)) {
      const id = current.roles[role].primary;
      const pending = active && choices.has(role);
      names[role] = {label:pending ? '待选模型' : name(id), pending:pending || id !== latest.roles[role].primary};
    }
    setModels(names);
  }

  function roleMarkup(role) {
    const {fallbacks} = draft.roles[role];
    const open = role === expanded;
    const details = fallbacks.map(id => {
      const source = catalog.parent(id);
      return [source?.label,name(id),source?.issue].filter(Boolean).join(' · ');
    });
    const backup = open ? `<div class="backup-list" id="chain-${role}">
      ${fallbacks.map((id,i) => `<div><span class="${provider(id)?'':'failed'}">${i + 1}. ${esc(details[i])}</span>
        <div class="actions">${['up','down','close'].map((action,n) => `<button type="button" data-index="${i}" data-action="${action}"
          aria-label="${['上移','下移','移除'][n]} ${esc(name(id))}" ${(!n && !i) || (n===1 && i===fallbacks.length-1)?'disabled':''}>${icon(action)}</button>`).join('')}</div></div>`).join('')}
      ${catalog.picker(role,draft.roles[role],true)}
    </div>` : '';
    const chain = details.join(' → ');
    return `<div class="flow-role ${role}" data-role="${role}">
      ${planetIcon(role)}
      <div class="flow-name"><strong>${roles[role]}</strong><span>${purpose[role]}</span></div>
      <button type="button" data-action="toggle" aria-expanded="${open}" aria-label="编辑 ${roles[role]} 备选顺序" title="${esc(chain)}">
        <span>${fallbacks.length ? `备选 ${fallbacks.length}` : '添加备选'}</span>${icon(open?'up':'down')}
      </button>
      ${catalog.picker(role,draft.roles[role])}${backup}</div>`;
  }

  function updatePickers(id) {
    for (const picker of roleList.querySelectorAll('[data-picker]')) {
      if (picker.dataset.connection !== id) continue;
      const role = picker.closest('[data-role]').dataset.role;
      const focus = picker.contains(document.activeElement) && document.activeElement.id;
      picker.outerHTML = catalog.picker(role, draft.roles[role], picker.dataset.picker !== role);
      if (focus) $(focus)?.focus({preventScroll:true});
    }
    changed();
  }

  function loadSelected() {
    if (!active) return;
    for (const picker of roleList.querySelectorAll('[data-picker]')) catalog.load(picker.dataset.connection);
  }

  function renderRoles() {
    roleList.innerHTML = Object.keys(roles).map(roleMarkup).join('');
  }

  function syncRuleSegments() {
    for (const group of form.querySelectorAll('.rule-seg')) {
      const key = group.dataset.rule;
      const current = String(draft.policy[key]);
      for (const btn of group.querySelectorAll('button')) {
        btn.setAttribute('aria-pressed', btn.dataset.val === current);
        if (key === 'max_repairs') btn.disabled = Number(btn.dataset.val) > repairLimit;
      }
    }
  }

  function populate() {
    draft.policy.max_repairs = Math.min(draft.policy.max_repairs, repairLimit);
    for (const [key, value] of Object.entries({...draft.policy, auto_select:draft.auto_select})) {
      if (typeof value === 'boolean') fields[key].checked = value;
      else fields[key].value = value;
    }
    syncRuleSegments();
    renderRoles();
    changed();
  }

  function showMessage(text, error = false) {
    message.textContent = text;
    message.classList.toggle('failed',error);
  }

  function showActions() {
    const invalid = unavailable() || !form.checkValidity();
    form.classList.toggle('has-draft',dirty() || conflict());
    $('flow-save').disabled = saving || !dirty() || invalid || conflict();
    $('flow-reset').disabled = saving || (!dirty() && !conflict());
    $('flow-export').disabled = invalid;
    $('flow-save').querySelector('span').textContent = saving ? '应用中…' : dirty() ? '应用工作流' : '已应用';
    if (conflict()) showMessage('配置已变更。导出草稿或还原后继续。',true);
    else if (incomplete()) showMessage('请为已切换的连接选择模型。');
    else if (unavailable()) showMessage('请替换缺少的模型，或移除失效的备选。',true);
    else if (invalid) showMessage('输出上限须为 256 至 8192 之间的整数。',true);
    else showMessage(dirty() ? '本机草稿，应用后生效' : '已与本机配置同步');
  }

  function changed() {
    const policy = draft.policy;
    for (const button of presetButtons) {
      const matches = Object.entries(presets[button.dataset.preset]).every(([key,value])=>policy[key]===value);
      button.setAttribute('aria-pressed',matches);
    }
    $('policy-summary').textContent = !policy.enabled ? '手动指定 coding 才协作' : policy.small_direct ? '小改动直达，其余按流程执行' : '每次派单都走协作流程';
    const custom = presetButtons.every(button => button.getAttribute('aria-pressed') !== 'true');
    const review = policy.final_review === 'always' ? '每次评审' : '按需评审';
    $('rule-summary').textContent = `${custom ? '自定义 / ' : ''}${review} / 返工 ${policy.max_repairs} 次`;
    updateModels();
    showActions();
    schedulePreview();
  }

  function renderPreview(plan) {
    const warnings = new Set();
    const list = plan.stages.map(stage => {
      const [role,title] = steps[stage];
      const id = plan.providers[role]?.id;
      let label = id ? name(id) : '额度耗尽';
      if (stage === 'reuse_contract') label = '入口 Agent';
      else if (stage === 'verify') label = '本机命令';
      else if (!id) warnings.add(`${roles[role]} 暂无可用额度`);
      else if (catalog.parent(id)?.issue === '缺少密钥') warnings.add('缺少密钥的模型在派单时可能转入备选');
      else if (id !== draft.roles[role].primary) warnings.add(`${roles[role]} 将优先使用 ${name(id)}`);
      return `<li class="${role}"><span>${stage === 'verify' ? icon('terminal') : planetIcon(role)}${title}</span><small title="${esc(label)}">${esc(label)}</small></li>`;
    });
    const reviews = plan.stages.filter(s => ['review','plan_review'].includes(s)).length;
    if (reviews > plan.gate.remaining) warnings.add(`评审需要 ${reviews} 次，当前门禁余 ${plan.gate.remaining} 次`);
    const notes = [];
    if (plan.selection === 'history') notes.push('已采用历史优选');
    if (plan.stages.includes('implement') && !plan.stages.includes('verify')) notes.push('本次需由入口验收');
    notes.push('预演不调用模型');
    preview.innerHTML = `<ol>${list.join('')}</ol><p>${notes.join('，')}</p>${[...warnings].map(w=>`<p class="quota-error">${esc(w)}</p>`).join('')}`;
  }

  function schedulePreview() {
    const version = ++generation;
    clearTimeout(timer);
    preview.removeAttribute('aria-busy');
    if (!active || !draft) return;
    if (unavailable() || !form.checkValidity()) {
      preview.textContent = '请先完善工作流配置。';
      return;
    }
    preview.setAttribute('aria-busy','true');
    timer = setTimeout(async () => {
      try {
        const plan = await request('/api/workflow/preview', {draft, scenario:$('flow-scenario').value, project:$('flow-project').value || null});
        if (version === generation) renderPreview(plan);
      } catch (error) {
        if (version === generation) preview.textContent = error.message;
      } finally {
        if (version === generation) preview.removeAttribute('aria-busy');
      }
    },120);
  }

  roleList.onchange = event => {
    const role = event.target.closest('[data-role]').dataset.role;
    const chain = draft.roles[role];
    const next = event.target.value;
    if (!next) return;
    const key = event.target.closest('[data-picker]').dataset.picker;
    if (event.target.hasAttribute('data-parent')) {
      choices.set(key,next);
      renderRoles();
      $(`connection-${key}`).focus({preventScroll:true});
      changed();
      catalog.load(next);
      return;
    }
    choices.delete(key);
    if (key !== role) chain.fallbacks.push(next);
    else if (chain.primary !== next) {
      chain.fallbacks = chain.fallbacks.filter(id=>id !== next);
      if (provider(chain.primary) && catalog.parent(chain.primary)?.issue !== '缺少密钥') chain.fallbacks.unshift(chain.primary);
      chain.primary = next;
    }
    renderRoles();
    $(key === role ? `pick-${key}` : `connection-${key}`).focus({preventScroll:true});
    changed();
  };
  roleList.onclick = event => {
    const button = event.target.closest('[data-action]');
    if (!button) return;
    const role = button.closest('[data-role]').dataset.role;
    const {action, index} = button.dataset;
    if (action === 'edit') {
      editProvider(button.dataset.profile);
      return;
    }
    if (action === 'reload') {
      catalog.load(button.closest('[data-picker]').dataset.connection,true);
      return;
    }
    const list = draft.roles[role].fallbacks;
    const i = Number(index);
    if (action === 'toggle') expanded = expanded === role ? null : role;
    else if (action === 'close') list.splice(i,1);
    else {
      const [model] = list.splice(i,1);
      const destination = action === 'up' ? i - 1 : i + 1;
      list.splice(destination,0,model);
    }
    renderRoles();
    roleList.querySelector(`[data-role="${role}"] [data-action="toggle"]`).focus({preventScroll:true});
    if (action !== 'toggle') changed();
  };
  for (const button of presetButtons) button.onclick = () => {
    if (!draft.policy.enabled && $('flow-scenario').value === 'coding') $('flow-scenario').value = 'normal';
    draft.policy = {enabled:true,...presets[button.dataset.preset]};
    populate();
  };
  for (const group of form.querySelectorAll('.rule-seg')) {
    group.onclick = event => {
      const btn = event.target.closest('button[data-val]');
      if (!btn || btn.disabled || !draft) return;
      const key = group.dataset.rule;
      const val = key === 'max_repairs' ? Number(btn.dataset.val) : btn.dataset.val;
      draft.policy[key] = val;
      fields[key].value = String(val);
      syncRuleSegments();
      changed();
    };
  }
  form.oninput = event => {
    const field = event.target;
    if (!field.name) return;
    if (field.name === 'auto_select') draft.auto_select = field.checked;
    else if (field.type === 'checkbox') draft.policy[field.name] = field.checked;
    else if (['max_output_tokens','max_repairs'].includes(field.name)) draft.policy[field.name] = Number(field.value);
    else draft.policy[field.name] = field.value;
    if (field.name === 'enabled') $('flow-scenario').value = field.checked ? 'normal' : 'coding';
    changed();
  };
  $('flow-scenario').onchange = $('flow-project').onchange = schedulePreview;
  $('flow-reset').onclick = () => {
    base = latest;
    draft = structuredClone(base);
    expanded = null;
    choices.clear();
    populate();
    loadSelected();
  };
  $('flow-import').onclick = () => $('flow-file').click();
  $('flow-file').onchange = async event => {
    const file = event.target.files[0];
    event.target.value = '';
    if (!file) return;
    try {
      if (file.size > 65536) throw new Error('size');
      draft = importSettings(JSON.parse(await file.text()));
      choices.clear();
      expanded = Object.keys(roles).find(r=>draft.roles[r].fallbacks.some(id=>!provider(id)));
      populate();
      loadSelected();
      if (!unavailable() && !conflict()) showMessage(dirty() ? '已导入草稿，确认后应用' : '与本机配置一致');
    } catch { showMessage('导入失败，请选择 64 KB 以内的 Trine 工作流 JSON。',true); }
  };
  $('flow-export').onclick = () => {
    const link = document.createElement('a');
    link.download = 'trine-workflow.json';
    link.href = URL.createObjectURL(new Blob([JSON.stringify({version:1,...draft},null,2)], {type:'application/json'}));
    link.click();
    setTimeout(()=>URL.revokeObjectURL(link.href),1000);
  };
  form.onsubmit = async event => {
    event.preventDefault();
    if ($('flow-save').disabled) return;
    saving = true;
    showActions();
    form.inert = true;
    try {
      await request('/api/workflow',{base,draft});
      base = structuredClone(draft);
      latest = base;
      await refresh();
      showMessage('已保存，下一次派单生效');
    } catch (error) { showMessage(error.message,true); }
    finally {
      saving = false;
      form.inert = false;
      $('flow-save').disabled = !dirty() || conflict() || unavailable() || !form.checkValidity();
      $('flow-save').querySelector('span').textContent = dirty() ? '应用工作流' : '已应用';
      $('flow-reset').disabled = !dirty() && !conflict();
    }
  };

  return {
    show(visible) {
      active = visible;
      updateModels();
      loadSelected();
      schedulePreview();
    },
    update(state) {
      $('tab-workflow').hidden = !state.local;
      if (!state.local) {
        if (active) switchTab('satellites');
        return;
      }
      const current = state.editor?.draft;
      form.hidden = !current;
      $('flow-loading').hidden = Boolean(current);
      if (!current) {
        $('flow-loading').textContent = '工作流读取失败，请检查本机 coding.json。';
        return;
      }
      if (!draft && !current.policy.enabled) $('flow-scenario').value = 'coding';
      latest = current;
      repairLimit = Math.min(2, state.config.max_rework_cycles);
      const project = $('flow-project');
      const names = [...new Set(state.history.map(item=>item.project))];
      $('project-field').hidden = !names.length;
      if (JSON.stringify(names) !== project.dataset.names) {
        const previous = project.value;
        project.replaceChildren(new Option('通用预演',''),...names.map(n=>new Option(n,n)));
        if (names.includes(previous)) project.value = previous;
        project.dataset.names = JSON.stringify(names);
      }
      const modelsChanged = catalog.update(state);
      if (!draft || (!dirty() && conflict())) {
        base = latest;
        draft = structuredClone(base);
        choices.clear();
        populate();
        loadSelected();
      } else if (modelsChanged) {
        renderRoles();
        changed();
        loadSelected();
      } else if (conflict()) showActions();
      const key = JSON.stringify([state.subscriptions.checked_at,state.history,state.snapshot.gates.length,state.snapshot.cost.actual_usd_today]);
      if (key !== lastRefresh) schedulePreview();
      lastRefresh = key;
    },
  };
}
