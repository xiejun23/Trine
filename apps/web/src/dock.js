import { $ } from './views.js';

export function mountDock(workspace, pane) {
  const toggle = $('dock-toggle');
  const grip = $('dock-resizer');
  const compact = matchMedia('(max-width: 900px)');
  const layoutKey = () => compact.matches ? 'trine.dock.compact' : 'trine.dock.desktop';
  const sizeKey = () => `${layoutKey()}.${workspace.dataset.dock}.size`;
  let bottom, preferred, size, min, max, drag;

  function read(key) {
    try { return localStorage.getItem(key); } catch { return null; }
  }

  function save(key, value) {
    try {
      if (value === null) localStorage.removeItem(key);
      else localStorage.setItem(key, value);
    } catch { /* Storage may be disabled. */ }
  }

  function setSize(value) {
    size = Math.round(Math.min(max, Math.max(min, value)));
    workspace.style.setProperty(bottom ? '--bottom-size' : '--side-size', `${size}px`);
    grip.setAttribute('aria-valuenow', size);
    grip.setAttribute('aria-valuetext', `${size} 像素`);
  }

  function fit() {
    workspace.style.removeProperty('--side-size');
    workspace.style.removeProperty('--bottom-size');
    if (!bottom && compact.matches) return;
    const extent = bottom ? workspace.clientHeight : workspace.clientWidth;
    max = bottom ? Math.max(120, extent - 232) : Math.min(760, extent - 400);
    min = Math.min(max, bottom ? 174 : 402);
    grip.setAttribute('aria-valuemin', min);
    grip.setAttribute('aria-valuemax', max);
    // The panel and sky share the same boundary, including the outer gutter.
    setSize(preferred ?? extent - (bottom ? pane.offsetTop : pane.offsetLeft));
  }

  function setDock(position) {
    if (drag) stopDrag(false);
    bottom = position === 'bottom';
    workspace.dataset.dock = position;
    toggle.title = bottom ? '切换到右侧分栏' : '切换到底部分栏';
    toggle.setAttribute('aria-label', toggle.title);
    grip.setAttribute('aria-orientation', bottom ? 'horizontal' : 'vertical');
    const label = bottom ? '调整面板高度' : '调整面板宽度';
    grip.setAttribute('aria-label', label);
    grip.title = `拖动${label}，双击恢复默认`;
    const saved = Number(read(sizeKey()));
    preferred = Number.isFinite(saved) && saved > 0 ? saved : null;
    fit();
  }

  function restore() {
    const saved = read(layoutKey());
    const fallback = compact.matches ? 'bottom' : 'side';
    setDock(['side','bottom'].includes(saved) ? saved : fallback);
  }

  toggle.onclick = () => {
    setDock(bottom ? 'side' : 'bottom');
    pane.scrollTop = 0;
    save(layoutKey(), workspace.dataset.dock);
  };

  function commitSize() {
    preferred = size;
    save(sizeKey(), size);
  }

  function stopDrag(commit) {
    const {pointerId, startSize} = drag;
    drag = null;
    if (grip.hasPointerCapture(pointerId)) grip.releasePointerCapture(pointerId);
    if (!commit) setSize(startSize);
    else if (size !== startSize) commitSize();
  }

  grip.onpointerdown = event => {
    if (drag || event.button !== 0 || !event.isPrimary) return;
    grip.setPointerCapture(event.pointerId);
    drag = {pointerId:event.pointerId, start:bottom ? event.clientY : event.clientX, startSize:size};
  };
  grip.onpointermove = event => {
    if (event.pointerId !== drag?.pointerId) return;
    const point = bottom ? event.clientY : event.clientX;
    setSize(drag.startSize + drag.start - point);
  };
  grip.onpointerup = grip.onlostpointercapture = grip.onpointercancel = event => {
    if (drag?.pointerId === event.pointerId) stopDrag(event.type === 'pointerup');
  };
  grip.ondblclick = () => {
    preferred = null;
    save(sizeKey(), null);
    fit();
  };
  grip.onkeydown = event => {
    if (drag) {
      if (event.key === 'Escape') stopDrag(false);
      return;
    }
    const increase = bottom ? 'ArrowUp' : 'ArrowLeft';
    const decrease = bottom ? 'ArrowDown' : 'ArrowRight';
    const target = {[increase]:size + 24, [decrease]:size - 24, Home:min, End:max}[event.key];
    if (typeof target !== 'number') return;
    event.preventDefault();
    setSize(target);
    commitSize();
  };

  restore();
  compact.addEventListener('change', restore);
  new ResizeObserver(fit).observe(workspace);
}
