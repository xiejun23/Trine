import {initWebGL, drawFallbackPlanet, createSky} from './planets.js';
import {orbitActivity} from './views.js';

(() => {
  const MAX_SATELLITES = 8;
  const DEFAULT_ANCHORS = {
    advisor: [0.0, 1.24, -0.05],     // Center-top focal body (Sun visual)
    hub: [-1.60, -0.78, 0.36],       // Bottom-left body (Moon visual)
    executor: [1.54, -0.75, -0.44],  // Bottom-right body (Earth visual)
  };

  const BODIES = {
    advisor: {
      id: 'advisor',
      label: 'Advisor',
      craftType: 'ufo',
      color: '#FFB564',
      accent: '#FFE58F',
      trail: '#FFB347',
      radius: 0.52,
    },
    executor: {
      id: 'executor',
      label: 'Executor',
      craftType: 'spaceship',
      color: '#53DFBB',
      accent: '#38BDF8',
      trail: '#34D399',
      radius: 0.45,
    },
    hub: {
      id: 'hub',
      label: 'Hub',
      craftType: 'satellite',
      color: '#83B7FF',
      accent: '#E2E8F0',
      trail: '#93C5FD',
      radius: 0.40,
    },
  };

  const bezier3 = (a, c, b) => t => {
    const u = 1 - t;
    return [
      u * u * a[0] + 2 * u * t * c[0] + t * t * b[0],
      u * u * a[1] + 2 * u * t * c[1] + t * t * b[1],
      u * u * a[2] + 2 * u * t * c[2] + t * t * b[2],
    ];
  };

  const ringPoint = (center, r, tilt, turn, u) => {
    const a = u * Math.PI * 2;
    const x = r * Math.cos(a);
    const z = r * Math.sin(a);
    const y = z * Math.sin(tilt);
    const zz = z * Math.cos(tilt);
    return [
      center[0] + x * Math.cos(turn) - y * Math.sin(turn),
      center[1] + x * Math.sin(turn) + y * Math.cos(turn),
      center[2] + zz,
    ];
  };

  window.TrineOrbit = {
    mount(glCanvas, fxCanvas, overlay, callbacks = {}) {
      let webgl = initWebGL(glCanvas);
      glCanvas.addEventListener('webglcontextlost', event => {
        event.preventDefault();
        webgl = null;
        invalidate();
      });
      glCanvas.addEventListener('webglcontextrestored', () => {
        webgl = initWebGL(glCanvas);
        invalidate();
      });
      const ctx = fxCanvas.getContext('2d');
      const drawSky = createSky(glCanvas);
      const satellites = new Map();

      const anchors = {
        advisor: [...DEFAULT_ANCHORS.advisor],
        hub: [...DEFAULT_ANCHORS.hub],
        executor: [...DEFAULT_ANCHORS.executor],
      };

      let snapshot = null;
      let modelNames = {};
      let selectedSatId = null;
      let yaw = -0.05;
      let pitch = 0.14;
      let zoom = 1.0;
      let panX = 0;
      let panY = 0;
      let velYaw = 0;
      const motion = matchMedia('(prefers-reduced-motion: reduce)');
      let paused = motion.matches;
      let scheduled = 0;
      let clock = 0;
      let lastTs = performance.now();
      function invalidate() {
        if (scheduled || document.hidden) return;
        scheduled = requestAnimationFrame(frame);
      }
      function setPause(value) {
        paused = value;
        lastTs = performance.now();
        callbacks.onPause(value);
        invalidate();
      }
      motion.addEventListener('change', () => setPause(motion.matches));
      document.addEventListener('visibilitychange', () => {
        cancelAnimationFrame(scheduled);
        scheduled = 0;
        lastTs = performance.now();
        invalidate();
      });
      new ResizeObserver(invalidate).observe(fxCanvas.parentElement);

      let drag = null;
      let hoverKind = null;
      let lastProjectedSats = [];
      let lastProjectedPlanets = [];
      let hoverSat = null;

      function clampCamera(w, h) {
        pitch = Math.max(-0.62, Math.min(0.82, pitch));
        zoom = Math.max(0.68, Math.min(1.75, zoom));
        const maxPanX = Math.max(40, w * 0.18);
        const maxPanY = Math.max(40, h * 0.18);
        panX = Math.max(-maxPanX, Math.min(maxPanX, panX));
        panY = Math.max(-maxPanY, Math.min(maxPanY, panY));
      }

      function clampAnchor(a) {
        a[0] = Math.max(-2.45, Math.min(2.45, a[0]));
        a[1] = Math.max(-1.60, Math.min(1.60, a[1]));
        a[2] = Math.max(-1.65, Math.min(1.65, a[2]));
      }

      function resize() {
        const rect = glCanvas.parentElement.getBoundingClientRect();
        const dpr = Math.min(window.devicePixelRatio || 1, 2);
        const w = Math.max(1, Math.floor(rect.width));
        const h = Math.max(1, Math.floor(rect.height));
        const pw = Math.floor(w * dpr);
        const ph = Math.floor(h * dpr);
        if (glCanvas.width !== pw || glCanvas.height !== ph) {
          glCanvas.width = pw;
          glCanvas.height = ph;
          fxCanvas.width = pw;
          fxCanvas.height = ph;
          if (webgl) webgl.gl.viewport(0, 0, pw, ph);
        }
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        return { w, h, dpr };
      }

      function isOccludedBy(x, y, z, p) {
        const dx = x - p.x;
        const dy = y - p.y;
        const d2 = dx * dx + dy * dy;
        if (d2 >= p.r2) return false;
        return z > p.z - Math.sqrt(p.r2 - d2) / p.scale;
      }

      function drawCraft(s) {
        const isSel = s.id === selectedSatId;
        const scale = isSel ? 1.02 : 0.86;

        // Long tapered glowing ribbon trail
        if (s.trailPts && s.trailPts.length > 1) {
          for (let i = 1; i < s.trailPts.length; i++) {
            const frac = i / s.trailPts.length;
            ctx.strokeStyle = s.trail;
            ctx.globalAlpha = frac * frac * (isSel ? 0.90 : 0.62);
            ctx.lineWidth = 0.8 + frac * 2.6;
            ctx.beginPath();
            ctx.moveTo(s.trailPts[i - 1].x, s.trailPts[i - 1].y);
            ctx.lineTo(s.trailPts[i].x, s.trailPts[i].y);
            ctx.stroke();
          }
          ctx.globalAlpha = 1;
        }

        // Vivid bloom aura
        const aura = ctx.createRadialGradient(s.x, s.y, 0, s.x, s.y, 20 * scale);
        aura.addColorStop(0, '#FFFFFF');
        aura.addColorStop(0.28, s.accent + 'CC');
        aura.addColorStop(0.6, s.color + '44');
        aura.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.fillStyle = aura;
        ctx.beginPath();
        ctx.arc(s.x, s.y, 20 * scale, 0, Math.PI * 2);
        ctx.fill();

        ctx.save();
        ctx.translate(s.x, s.y);
        ctx.scale(scale, scale);

        if (s.craftType === 'ufo') {
          ctx.rotate(Math.sin(clock * 4.2 + s.idx) * 0.14);
          // Metallic UFO saucer
          ctx.fillStyle = '#FDBA74';
          ctx.strokeStyle = '#FFF7ED';
          ctx.lineWidth = 1.1;
          ctx.beginPath();
          ctx.ellipse(0, 1.5, 11.5, 3.8, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.stroke();

          ctx.fillStyle = '#FEF08A';
          ctx.beginPath();
          ctx.ellipse(0, -1.4, 5.5, 3.8, 0, Math.PI, Math.PI * 2);
          ctx.fill();

          for (let k = -1; k <= 1; k++) {
            ctx.fillStyle = Math.sin(clock * 7 + k * 2.1) > 0 ? '#FFFFFF' : '#F97316';
            ctx.beginPath();
            ctx.arc(k * 5.6, 1.5, 1.3, 0, Math.PI * 2);
            ctx.fill();
          }
        } else if (s.craftType === 'spaceship') {
          ctx.rotate(s.angle);
          const flameLen = 9 + Math.sin(clock * 22 + s.idx) * 3.5;
          const flame = ctx.createLinearGradient(-5, 0, -5 - flameLen, 0);
          flame.addColorStop(0, '#FFFFFF');
          flame.addColorStop(0.35, '#38BDF8');
          flame.addColorStop(0.7, '#34D399');
          flame.addColorStop(1, 'rgba(52, 211, 153, 0)');
          ctx.fillStyle = flame;
          ctx.beginPath();
          ctx.moveTo(-4.5, -2.5);
          ctx.lineTo(-5 - flameLen, 0);
          ctx.lineTo(-4.5, 2.5);
          ctx.closePath();
          ctx.fill();

          ctx.fillStyle = '#F8FAFC';
          ctx.strokeStyle = '#38BDF8';
          ctx.lineWidth = 1.0;
          ctx.beginPath();
          ctx.moveTo(10.5, 0);
          ctx.lineTo(-3.5, -6.2);
          ctx.lineTo(-5.8, -2.2);
          ctx.lineTo(-5.8, 2.2);
          ctx.lineTo(-3.5, 6.2);
          ctx.closePath();
          ctx.fill();
          ctx.stroke();

          ctx.fillStyle = '#0EA5E9';
          ctx.beginPath();
          ctx.ellipse(2.8, 0, 3.0, 1.4, 0, 0, Math.PI * 2);
          ctx.fill();
        } else {
          ctx.rotate(s.angle * 0.3 + 0.35);
          ctx.fillStyle = '#3B82F6';
          ctx.strokeStyle = '#DBEAFE';
          ctx.lineWidth = 0.9;
          ctx.fillRect(-12, -3.0, 7.6, 6.0);
          ctx.strokeRect(-12, -3.0, 7.6, 6.0);
          ctx.fillRect(4.4, -3.0, 7.6, 6.0);
          ctx.strokeRect(4.4, -3.0, 7.6, 6.0);

          ctx.fillStyle = '#F8FAFC';
          ctx.strokeStyle = '#94A3B8';
          ctx.fillRect(-3.8, -3.8, 7.6, 7.6);
          ctx.strokeRect(-3.8, -3.8, 7.6, 7.6);

          ctx.fillStyle = Math.sin(clock * 6 + s.idx) > -0.2 ? '#60A5FA' : '#1E3A8A';
          ctx.beginPath();
          ctx.arc(0, 0, 1.6, 0, Math.PI * 2);
          ctx.fill();
        }

        if (isSel) {
          ctx.strokeStyle = '#FFFFFF';
          ctx.lineWidth = 1.3;
          ctx.setLineDash([3, 3]);
          ctx.beginPath();
          ctx.arc(0, 0, 15.5, 0, Math.PI * 2);
          ctx.stroke();
          ctx.setLineDash([]);
        }
        ctx.restore();
      }

      const tags = new Map();
      function renderOverlay(w, h, panoramic, shallow) {
        const used = new Set();
        const occupied = [];
        const narrow = w <= 620 || shallow;
        function place(item, planet, x, y, width) {
          const key = `${planet ? 'role' : 'task'}:${item.id}`;
          used.add(key);
          let tag = tags.get(key);
          if (!tag) {
            tag = document.createElement('button');
            tag.type = 'button';
            tag.onclick = () => planet ? callbacks.onSelectPlanet(item.id) : callbacks.onSelectSatellite(item.id);
            tags.set(key, tag);
            overlay.append(tag);
          }
          if (planet) {
            tag.className = `planet-tag ${item.id}`;
            const percent = item.remaining == null ? '—' : `${Number(item.remaining.toFixed(1))}%`;
            const value = item.pending ? '草稿' : percent;
            const model = modelNames[item.id]?.label || '';
            const overflow = Math.max(0, (satellites.get(item.id)?.total || 0) - MAX_SATELLITES);
            const key = `${value}:${model}:${overflow}`;
            if (tag.dataset.value !== key) {
              tag.dataset.value = key;
              tag.innerHTML = `${callbacks.icon(item.id)}${item.label}<b>${value}</b>`;
              tag.title = model ? `${item.label} / ${model}` : item.label;
              if (overflow) {
                tag.dataset.overflow = `+${overflow}`;
                tag.title += `，另有 ${overflow} 个项目可在任务页查看`;
              } else {
                delete tag.dataset.overflow;
              }
              if (model) {
                const name = document.createElement('small');
                name.textContent = model;
                tag.append(name);
              }
            }
          } else {
            tag.className = `sat-tag ${item.planet} ${item.id === selectedSatId ? 'selected' : ''}`;
            const count = item.tasks.length;
            const text = count > 1 ? `${count} 项 / ${item.project_name}` : item.project_name;
            if (tag.textContent !== text) tag.textContent = text;
            tag.title = `${item.label}，${count} 项任务`;
          }
          const left = Math.max(5, Math.min(w - width - 5, x - width / 2));
          const height = planet && !narrow ? 58 : 34;
          const bottomSpace = narrow ? 60 : panoramic ? 8 : 80;
          const top = Math.max(4, Math.min(h - height - bottomSpace, y));
          tag.style.transform = `translate(${Math.round(left + width / 2)}px, ${Math.round(top)}px) translateX(-50%)`;
          occupied.push({left, top, right:left + width, bottom:top + height});
        }
        for (const p of lastProjectedPlanets) {
          place(p, true, p.x, p.y + p.r + (narrow || panoramic ? 14 : 22), narrow ? 112 : 176);
        }
        for (const sat of lastProjectedSats) {
          if (sat.occluded || (sat.id !== selectedSatId && sat.id !== hoverSat)) continue;
          const x = sat.x < w / 2 ? sat.x - 65 : sat.x + 65;
          const left = Math.max(5, Math.min(w - 95, x - 45));
          const top = sat.y - 47;
          if (occupied.some(rect => rect.left < left + 90 && rect.right > left && rect.top < top + 32 && rect.bottom > top)) continue;
          if (lastProjectedPlanets.some(p => Math.hypot(p.x-left-45,p.y-top-16) < p.r+35)) continue;
          place(sat, false, x, top, 90);
        }
        for (const [key, tag] of tags) {
          if (used.has(key)) continue;
          tag.remove();
          tags.delete(key);
        }
      }

      function frame(ts) {
        scheduled = 0;
        if (document.hidden) return;
        if (!paused && !drag && ts - lastTs < 30) return invalidate();
        const dt = Math.max(0, Math.min(0.1, (ts - lastTs) / 1000));
        lastTs = ts;
        if (!paused) {
          clock += dt;
          if (!drag && Math.abs(velYaw) > 0.0001) {
            yaw += velYaw;
            velYaw *= 0.92;
          }
        }

        const { w, h, dpr } = resize();
        clampCamera(w, h);

        const sinYaw = Math.sin(yaw);
        const cosYaw = Math.cos(yaw);
        const sinPitch = Math.sin(pitch);
        const cosPitch = Math.cos(pitch);
        const shallow = w <= 900 && h < 330;
        const panoramic = shallow || (w > 760 && w / h > 1.85);
        let unit = Math.min(w / 5.35, Math.max(32, (h - 112) / 3.95));
        if (shallow) unit = Math.min(w / 6.5, (h - 104) / 2.3);
        else if (panoramic) unit = Math.min(w / 8.2, h / 3.1);
        const baseScale = unit * zoom * 9;
        const originY = h * (panoramic ? 0.42 : 0.49);
        // Shift the rest positions only. Drag offsets and individual orbits keep their scale.
        function position(id) {
          if (!panoramic) return anchors[id];
          const [x,y,z] = anchors[id];
          const [baseX,baseY] = DEFAULT_ANCHORS[id];
          const spread = Math.min(2.8, w * (shallow ? 0.209 : 0.142) / unit);
          return [x + baseX * (spread - 1), y - baseY * (shallow ? 0.8 : 0.6), z];
        }

        const project = v => {
          const cx = v[0] * cosYaw + v[2] * sinYaw;
          const z1 = -v[0] * sinYaw + v[2] * cosYaw;
          const cy = v[1] * cosPitch - z1 * sinPitch;
          const cz = v[1] * sinPitch + z1 * cosPitch;
          const scale = baseScale / Math.max(1.5, 9.0 + cz);
          return { x: w * 0.5 + panX + cx * scale, y: originY + panY - cy * scale, z: cz, scale };
        };

        const quotas = snapshot?.quotas || {};
        const dispatches = snapshot?.dispatches || [];

        const pointsMap = {};
        const points = Object.values(BODIES).map(m => {
          const anchor = position(m.id);
          const p = project(anchor);
          const r = Math.max(18, m.radius * p.scale);
          const q = quotas[m.id];
          const obj = {
            ...m,
            at: anchor,
            ...p,
            r,
            r2: r * r,
            pending: modelNames[m.id]?.pending,
            remaining: modelNames[m.id]?.pending ? null : q?.remaining_pct,
          };
          pointsMap[m.id] = obj;
          return obj;
        }).sort((a, b) => b.z - a.z);

        lastProjectedPlanets = points;


        if (webgl) {
          const { gl } = webgl;
          gl.uniform2f(webgl.uRes, w * dpr, h * dpr);
          gl.uniform1f(webgl.uTime, clock);

          const s = pointsMap.advisor;
          const e = pointsMap.executor;
          const m = pointsMap.hub;
          gl.uniform4f(webgl.uSun, s.x * dpr, s.y * dpr, s.r * dpr, s.z);
          gl.uniform4f(webgl.uEarth, e.x * dpr, e.y * dpr, e.r * dpr, e.z);
          gl.uniform4f(webgl.uMoon, m.x * dpr, m.y * dpr, m.r * dpr, m.z);
          gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        }

        ctx.clearRect(0, 0, w, h);
        if (!webgl) points.forEach(p => drawFallbackPlanet(ctx, p));

        // Clip all transfer paths at the visible limbs of the planets.
        ctx.save();
        for (const p of points) {
          ctx.beginPath();
          ctx.rect(0, 0, w, h);
          ctx.arc(p.x, p.y, p.r + 1, 0, Math.PI * 2);
          ctx.clip('evenodd');
        }
        drawSky(ctx, w, h, clock, yaw, pitch, zoom);

        // Dynamic Bezier energy transfer arcs
        const A = pointsMap.hub.at;
        const B = pointsMap.executor.at;
        const C = pointsMap.advisor.at;
        const dispatchCurve = bezier3(A, [(A[0] + B[0]) * 0.5, (A[1] + B[1]) * 0.5 + 0.44, (A[2] + B[2]) * 0.5], B);
        const receiptCurve = bezier3(B, [(A[0] + B[0]) * 0.5, (A[1] + B[1]) * 0.5 - 0.36, (A[2] + B[2]) * 0.5], A);
        const consultCurve = bezier3(A, [(A[0] + C[0]) * 0.5 - 0.36, (A[1] + C[1]) * 0.52, (A[2] + C[2]) * 0.5], C);
        const sunExecCurve = bezier3(C, [(C[0] + B[0]) * 0.5 + 0.36, (C[1] + B[1]) * 0.52, (C[2] + B[2]) * 0.5], B);

        const drawArc = (fn, color, alpha, dashed) => {
          ctx.save();
          ctx.strokeStyle = color;
          ctx.globalAlpha = alpha;
          ctx.lineWidth = 1.25;
          if (dashed) ctx.setLineDash([5, 6]);
          ctx.beginPath();
          for (let i = 0; i <= 48; i++) {
            const pt = project(fn(i / 48));
            if (i === 0) ctx.moveTo(pt.x, pt.y);
            else ctx.lineTo(pt.x, pt.y);
          }
          ctx.stroke();
          ctx.restore();
        };

        const hasDispatch = dispatches.some(d => d.active && d.kind === 'dispatch');
        const hasReceipt = dispatches.some(d => d.active && d.kind === 'receipt');
        const hasConsult = dispatches.some(d => d.active && d.kind === 'consult');

        drawArc(dispatchCurve, '#60A5FA', hasDispatch ? 0.55 : 0.16, false);
        drawArc(receiptCurve, '#34D399', hasReceipt ? 0.55 : 0.14, true);
        drawArc(consultCurve, '#FBBF24', hasConsult ? 0.60 : 0.18, true);
        drawArc(sunExecCurve, '#FB923C', 0.15, true);

        const drawPulses = (fn, color, speed) => {
          for (let k = 0; k < 3; k++) {
            const t = (clock * speed + k / 3) % 1;
            const pt = project(fn(t));
            if (!points.some(sp => isOccludedBy(pt.x, pt.y, pt.z, sp))) {
              const g = ctx.createRadialGradient(pt.x, pt.y, 0, pt.x, pt.y, 11);
              g.addColorStop(0, '#FFFFFF');
              g.addColorStop(0.35, color);
              g.addColorStop(1, 'rgba(0,0,0,0)');
              ctx.fillStyle = g;
              ctx.beginPath();
              ctx.arc(pt.x, pt.y, 11, 0, Math.PI * 2);
              ctx.fill();
            }
          }
        };
        if (hasDispatch) drawPulses(dispatchCurve, '#93C5FD', 0.36);
        if (hasReceipt) drawPulses(receiptCurve, '#6EE7B7', 0.30);
        if (hasConsult) drawPulses(consultCurve, '#FDE047', 0.26);

        ctx.restore();

        // Quota progress rings + orbital craft tracks
        for (const p of points) {
          const ringR = p.r + (w < 620 ? 6 : 11);
          ctx.strokeStyle = 'rgba(203, 213, 225, 0.16)';
          ctx.lineWidth = 1.2;
          ctx.beginPath();
          ctx.arc(p.x, p.y, ringR, 0, Math.PI * 2);
          ctx.stroke();

          if (p.remaining != null) {
            const frac = Math.max(0, Math.min(1, p.remaining / 100));
            ctx.strokeStyle = p.remaining <= 15 ? '#F05252' : p.color;
            ctx.lineWidth = 2;
            ctx.lineCap = 'round';
            ctx.beginPath();
            ctx.arc(p.x, p.y, ringR, -Math.PI / 2, -Math.PI / 2 + frac * Math.PI * 2);
            ctx.stroke();
            ctx.lineCap = 'butt';
          }
        }

        // Orbiting UFO / Spaceship / Satellite craft
        const projSats = [];
        for (const m of Object.values(BODIES)) {
          const center = pointsMap[m.id].at;
          const planetSats = satellites.get(m.id)?.visible || [];

          // Draw subtle tilted orbital track
          ctx.save();
          ctx.strokeStyle = m.color;
          ctx.globalAlpha = planetSats.length > 0 ? 0.34 : 0.14;
          ctx.lineWidth = 1.0;
          ctx.beginPath();
          for (let i = 0; i <= 56; i++) {
            const pt = project(ringPoint(center, m.radius + 0.40, 0.38, 0.22, i / 56));
            if (i === 0 || points.some(p => isOccludedBy(pt.x, pt.y, pt.z, p))) ctx.moveTo(pt.x, pt.y);
            else ctx.lineTo(pt.x, pt.y);
          }
          ctx.stroke();
          ctx.restore();

          planetSats.forEach((sat, idx) => {
            const orbitR = m.radius + 0.40 + (idx % 2) * 0.12;
            const tilt = 0.38 + (idx % 3) * 0.16;
            const turn = 0.22 + idx * 0.42;
            const speed = sat.running ? 0.037 : 0;
            const phase = ((idx / Math.max(1, planetSats.length)) + clock * speed + 0.47) % 1;
            const pt = project(ringPoint(center, orbitR, tilt, turn, phase));
            const ahead = project(ringPoint(center, orbitR, tilt, turn, (phase + 0.015) % 1));
            const angle = Math.atan2(ahead.y - pt.y, ahead.x - pt.x);

            const trailPts = [];
            for (let k = 10; k >= 0; k--) {
              const tp = ((phase - k * 0.011) % 1 + 1) % 1;
              trailPts.push(project(ringPoint(center, orbitR, tilt, turn, tp)));
            }

            const occ = points.some(sp => isOccludedBy(pt.x, pt.y, pt.z, sp));
            const ps = {
              ...sat,
              idx,
              craftType: m.craftType,
              x: pt.x,
              y: pt.y,
              z: pt.z,
              angle,
              trailPts,
              color: m.color,
              accent: m.accent,
              trail: m.trail,
              occluded: occ,
            };
            projSats.push(ps);
            if (!occ) drawCraft(ps);
          });
        }
        lastProjectedSats = projSats;

        renderOverlay(w, h, panoramic, shallow);
        if (!paused) invalidate();
      }

      // Pointer interactions on fxCanvas (top layer)
      fxCanvas.addEventListener('pointerdown', e => {
        const rect = fxCanvas.getBoundingClientRect();
        const lx = e.clientX - rect.left;
        const ly = e.clientY - rect.top;

        for (const s of lastProjectedSats) {
          if (!s.occluded && Math.hypot(lx - s.x, ly - s.y) <= 18) {
            callbacks.onSelectSatellite && callbacks.onSelectSatellite(s.id);
            return;
          }
        }

        for (let i = lastProjectedPlanets.length - 1; i >= 0; i--) {
          const p = lastProjectedPlanets[i];
          if (Math.hypot(lx - p.x, ly - p.y) <= p.r + 10) {
            drag = { kind: 'body', id: p.id, x: e.clientX, y: e.clientY, scale: p.scale, moved: false };
            fxCanvas.classList.add('dragging');
            fxCanvas.setPointerCapture(e.pointerId);
            return;
          }
        }

        drag = { kind: 'camera', x: e.clientX, y: e.clientY };
        fxCanvas.classList.add('dragging');
        fxCanvas.setPointerCapture(e.pointerId);
      });

      fxCanvas.addEventListener('pointermove', e => {
        if (drag) {
          invalidate();
          const dx = e.clientX - drag.x;
          const dy = e.clientY - drag.y;
          if (drag.kind === 'body') {
            if (Math.hypot(dx, dy) > 1.5) drag.moved = true;
            const sinYaw = Math.sin(yaw);
            const cosYaw = Math.cos(yaw);
            const sinPitch = Math.sin(pitch);
            const cosPitch = Math.cos(pitch);
            const wx = dx / drag.scale;
            const wy = -dy / drag.scale;
            const a = anchors[drag.id];
            a[0] += wx * cosYaw + wy * sinPitch * sinYaw;
            a[1] += wy * cosPitch;
            a[2] += wx * sinYaw - wy * sinPitch * cosYaw;
            clampAnchor(a);
          } else {
            yaw += dx * 0.0075;
            pitch += dy * 0.006;
            velYaw = dx * 0.0016;
          }
          drag.x = e.clientX;
          drag.y = e.clientY;
          return;
        }

        const rect = fxCanvas.getBoundingClientRect();
        const lx = e.clientX - rect.left;
        const ly = e.clientY - rect.top;
        const hitSat = lastProjectedSats.find(s => !s.occluded && Math.hypot(lx - s.x, ly - s.y) <= 18);
        if (hoverSat !== hitSat?.id) {
          hoverSat = hitSat?.id;
          invalidate();
        }
        const hitBody = lastProjectedPlanets.some(p => Math.hypot(lx - p.x, ly - p.y) <= p.r + 10);
        const nextHover = hitSat ? 'pointer' : hitBody ? 'grab-body' : null;
        if (nextHover !== hoverKind) {
          hoverKind = nextHover;
          fxCanvas.classList.toggle('pointer', Boolean(hitSat));
          fxCanvas.classList.toggle('grab-body', !hitSat && hitBody);
        }
      });

      fxCanvas.addEventListener('pointerup', e => {
        if (drag && drag.kind === 'body' && !drag.moved) {
          callbacks.onSelectPlanet && callbacks.onSelectPlanet(drag.id);
        }
        drag = null;
        fxCanvas.classList.remove('dragging');
        if (fxCanvas.hasPointerCapture(e.pointerId)) {
          fxCanvas.releasePointerCapture(e.pointerId);
        }
      });

      fxCanvas.addEventListener('dblclick', () => resetAll());

      fxCanvas.addEventListener('pointercancel', () => {
        drag = null;
        fxCanvas.classList.remove('dragging');
      });
      function zoomBy(delta) {
        zoom = Math.max(0.68, Math.min(1.75, zoom + delta));
        callbacks.onZoom(zoom);
        invalidate();
      }
      fxCanvas.addEventListener('wheel', e => {
        e.preventDefault();
        zoomBy(-e.deltaY * 0.0008);
      }, { passive: false });
      fxCanvas.addEventListener('keydown', event => {
        switch (event.key) {
          case 'ArrowUp': pitch -= 0.1; break;
          case 'ArrowDown': pitch += 0.1; break;
          case 'ArrowLeft': yaw -= 0.1; break;
          case 'ArrowRight': yaw += 0.1; break;
          case '+': case '=': zoomBy(0.1); break;
          case '-': zoomBy(-0.1); break;
          case ' ': setPause(!paused); break;
          case 'Home': resetAll(); break;
          default: return;
        }
        event.preventDefault();
        invalidate();
      });

      function resetAll() {
        yaw = -0.05;
        pitch = 0.14;
        zoomBy(1 - zoom);
        panX = 0;
        panY = 0;
        velYaw = 0;
        anchors.advisor = [...DEFAULT_ANCHORS.advisor];
        anchors.hub = [...DEFAULT_ANCHORS.hub];
        anchors.executor = [...DEFAULT_ANCHORS.executor];
      }

      setPause(paused);
      return {
        setModels(names) {
          modelNames = names;
          invalidate();
        },
        update(nextSnapshot, nextSelectedSatId) {
          snapshot = nextSnapshot;
          const {groups} = orbitActivity(nextSnapshot);
          const selected = groups.find(group => group.tasks.some(task => task.id === nextSelectedSatId));
          selectedSatId = selected?.id;
          for (const id of Object.keys(BODIES)) {
            const all = groups.filter(group => group.planet === id);
            const visible = all.slice(0, MAX_SATELLITES);
            if (selected?.planet === id && !visible.includes(selected)) visible[MAX_SATELLITES - 1] = selected;
            satellites.set(id, {visible, total: all.length});
          }
          invalidate();
        },
        reset: resetAll,
        zoomBy,
        togglePause: () => setPause(!paused),
      };
    },
  };
})();
