import { brandIcon } from './brands.js';
import { $, esc, icon, roles } from './views.js';

// A single connection can serve several role pickers. Responses belong to the
// connection, never to whichever role happens to be selected when they arrive.
export function createCatalog(request, onUpdate) {
  const cache = new Map();
  const choices = new Map();
  let connections = [];
  let saved = [];
  let signature;

  function update(state) {
    const next = state.editor.connections;
    const models = state.config.providers.filter(p => p.enabled && p.model).map(p => ({
      id:p.id, model:p.model, label:p.label, connection_id:p.connection_id || `profile:${p.id}`,
      derived:Boolean(p.connection_id),
    }));
    const key = JSON.stringify([models,next]);
    if (key === signature) return false;
    const changed = next.filter(c => JSON.stringify(c) !== JSON.stringify(connection(c.id)));
    for (const id of cache.keys()) {
      if (!next.some(c => c.id === id) || changed.some(c => c.id === id)) cache.delete(id);
    }
    signature = key;
    saved = models;
    connections = next;
    const found = next.filter(c => c.origin === '本机发现').map(c => c.label);
    $('catalog-sources').textContent = found.length ? `本机发现　${found.join(' · ')}` : '从本机配置中选择连接';
    return true;
  }

  const connection = id => connections.find(c => c.id === id);
  const provider = id => {
    const profile = saved.find(p => p.id === id);
    if (profile) return profile;
    for (const page of cache.values()) {
      const match = page.models?.find(m => m.id === id);
      if (match) return match;
    }
  };
  const parent = id => connection(provider(id)?.connection_id);
  const modelName = id => {
    const p = provider(id);
    if (!p) return `待替换 ${id}`;
    if (p.model === 'codex' && parent(id)?.source === 'Codex · model/list') return 'Codex 默认模型';
    return p.model;
  };

  async function load(id, force = false) {
    const c = connection(id);
    const previous = cache.get(id);
    if (!c || c.issue || previous?.loading) return;
    if (!force && !previous?.error && previous?.models && Date.now() - previous.time < 180000) return;
    const page = {loading:true, models:previous?.models, time:previous?.time};
    cache.set(id,page);
    onUpdate(id);
    try {
      const data = await request('/api/models', {connection_id:id});
      if (data.connection_id !== id) throw new Error('连接已变更，请重新读取');
      page.models = data.models.map(m => ({...m, connection_id:id, derived:true}));
      page.time = Date.parse(data.queried_at);
    } catch (error) {
      page.error = error.name === 'TimeoutError' ? '读取超时，请重试' : error.message;

    } finally {
      page.loading = false;
      if (cache.get(id) === page) onUpdate(id);
    }
  }

  function picker(role, chain, backup = false) {
    const key = backup ? `backup-${role}` : role;
    const selected = choices.has(key) || backup ? null : provider(chain.primary);
    const id = choices.get(key) || selected?.connection_id;
    const c = connection(id);
    const page = cache.get(id);
    const title = `${roles[role]} ${backup ? '备选' : '主模型'}`;
    const options = [];
    if (!c) options.push(`<option value="" selected disabled>${backup ? '添加备选连接' : '选择连接'}</option>`);
    for (const origin of ['本机发现','本机配置','预设']) {
      const group = connections.filter(item => item.origin === origin);
      if (!group.length) continue;
      const items = group.map(item => {
        const duplicate = connections.some(other => item.id !== other.id && item.label === other.label);
        const label = duplicate ? `${item.label} / ${item.id}` : item.label;
        const issue = item.issue && item.id !== id ? ` · ${item.issue}` : '';
        return `<option value="${esc(item.id)}" ${item.id === id ? 'selected' : ''}>${esc(label + issue)}</option>`;
      });
      options.push(`<optgroup label="${origin}">${items.join('')}</optgroup>`);
    }
    const exclude = backup ? [chain.primary,...chain.fallbacks] : [];
    const listed = page?.error ? [] : page?.models || [];
    const available = listed.filter(m => !exclude.includes(m.id));
    const local = saved.filter(p => p.connection_id === id && !exclude.includes(p.id) && !listed.some(m => m.id === p.id));
    if (selected && !listed.some(m => m.id === selected.id) && !local.some(m => m.id === selected.id)) local.push(selected);
    const modelOptions = [];
    if (!selected) {
      let hint = '选择模型';
      if (!id) hint = !backup && !choices.has(key) ? modelName(chain.primary) : '先选择连接';
      else if (page?.loading) hint = '读取中…';
      else if (!available.length && !local.length) hint = c?.issue || page?.error ? '目录不可用' : '暂无可选模型';
      modelOptions.push(`<option value="" disabled selected>${esc(hint)}</option>`);
    }
    function group(label, entries, remote) {
      if (!entries.length) return;
      const items = entries.map(m => {
        const description = remote && m.label !== m.model && m.label !== `models/${m.model}` && selected?.id !== m.id ? `  ·  ${m.label}` : '';
        const text = remote ? m.model : modelName(m.id);
        return `<option value="${esc(m.id)}" ${selected?.id === m.id ? 'selected' : ''}>${esc(text + description)}</option>`;
      });
      modelOptions.push(`<optgroup label="${label}">${items.join('')}</optgroup>`);
    }
    group('连接返回的模型',available,true);
    group('已选或本机档案 · 未核验',local,false);
    const info = [];
    if (c) {
      if (c.issue) info.push(c.origin, c.issue);
      else if (page?.loading) info.push(c.source, '正在读取');
      else if (page?.error) info.push(c.source, page.error, selected ? '当前选择未核验' : '');
      else if (page?.models) {
        info.push(c.source, listed.length ? `${listed.length} 项` : '目录为空');
        if (selected && local.length && local.some(m => m.id === selected.id)) info.push('当前为本机档案');
      } else info.push(c.origin, c.source);
    } else if (id || selected) info.push('原连接不可用，请重新选择');
    if (selected && !selected.derived && c?.origin === '预设' && !page?.models && !c.issue) info.push('型号未核验');
    const edit = c?.issue === '缺少密钥' && id.startsWith('profile:') ? `<button type="button" data-action="edit" data-profile="${esc(id.slice(8))}">配置密钥</button>` : '';
    const refresh = c && !c.issue ? `<button type="button" data-action="reload" title="重新读取模型目录" aria-label="刷新 ${title} 目录" ${page?.loading ? 'disabled' : ''}>${icon('reset')}</button>` : '';
    const when = page?.time ? ` · ${new Date(page.time).toLocaleTimeString()}` : '';
    return `<div class="model-picker" data-picker="${key}" data-connection="${esc(id)}">
      <div class="connection-field">${brandIcon(c)}<select id="connection-${key}" data-parent aria-label="${title}厂商连接" title="${esc(c ? `${c.source} / ${c.id}` : '')}">${options.join('')}</select></div>
      <select id="pick-${key}" data-model aria-label="${title}" title="${esc(selected?.model)}" ${!available.length && !local.length || page?.loading ? 'disabled' : ''}>${modelOptions.join('')}</select>
      ${c || info.length ? `<div class="model-source"><span role="status" class="${page?.error || c?.issue === '缺少密钥' ? 'quota-error' : ''}" title="${esc((c?.source || '') + when)}">${esc(info.filter(Boolean).join(' · '))}</span>${edit}${refresh}</div>` : ''}
    </div>`;
  }

  return {update, provider, parent, modelName, picker, load, choices};
}
