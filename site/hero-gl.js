/* Trine Interactive Daylight Floating Orbs & Magnetic Particle Field
 * Inspired by Google Antigravity / Google Labs interactive hero physics on a luminous light canvas:
 * - 3 sculpted 3D-shaded floating celestial orbs (Sun Gold, Earth Emerald-Ocean, Moon Cobalt-Silver)
 *   that gently float in zero-gravity and smoothly follow the user's cursor with spring inertia & depth parallax.
 * - ~56 delicate Google 4-color constellation particles with subtle magnetic attraction & hairline threads near the cursor.
 */
(() => {
  'use strict';

  const canvas = document.getElementById('hero-gl');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  const GOOGLE_COLORS = ['#4285F4', '#EA4335', '#FBBC05', '#34A853'];

  // 3 signature floating orbs with different spring weights & depth parallax
  const ORBS = [
    {
      id: 'sun',
      homeFx: 0.78, homeFy: 0.28,
      r: 58,
      x: 0, y: 0, vx: 0, vy: 0,
      follow: 0.24, spring: 0.032, damp: 0.86,
      phase: 0.0, speed: 0.9,
      c0: '#FFF7D6', c1: '#FBBF24', c2: '#F97316', glow: 'rgba(249, 115, 22, 0.22)',
    },
    {
      id: 'earth',
      homeFx: 0.84, homeFy: 0.72,
      r: 46,
      x: 0, y: 0, vx: 0, vy: 0,
      follow: 0.36, spring: 0.026, damp: 0.85,
      phase: 2.1, speed: 1.1,
      c0: '#E0F2FE', c1: '#38BDF8', c2: '#10B981', glow: 'rgba(16, 185, 129, 0.22)',
    },
    {
      id: 'moon',
      homeFx: 0.16, homeFy: 0.74,
      r: 36,
      x: 0, y: 0, vx: 0, vy: 0,
      follow: 0.18, spring: 0.038, damp: 0.88,
      phase: 4.2, speed: 0.8,
      c0: '#F8FAFC', c1: '#93C5FD', c2: '#4285F4', glow: 'rgba(66, 133, 244, 0.20)',
    },
  ];

  // Delicate floating constellation dots in Google 4 colors
  const DOTS = Array.from({ length: 58 }, (_, i) => {
    const s1 = Math.sin(i * 127.1 + 31.7) * 43758.5453;
    const s2 = Math.sin(i * 269.5 + 183.3) * 43758.5453;
    const fx = s1 - Math.floor(s1);
    const fy = s2 - Math.floor(s2);
    return {
      fx, fy,
      x: 0, y: 0, vx: 0, vy: 0,
      r: 2.0 + (i % 4) * 0.85,
      color: GOOGLE_COLORS[i % 4],
      phase: i * 0.7,
      depth: 0.4 + (i % 3) * 0.35,
    };
  });

  let w = 0, h = 0, dpr = 1;
  let initialized = false;
  const pointer = { x: -9999, y: -9999, active: false };

  function resize() {
    const rect = canvas.parentElement.getBoundingClientRect();
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    w = Math.max(320, Math.floor(rect.width));
    h = Math.max(420, Math.floor(rect.height));
    if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (!initialized) {
      for (const o of ORBS) {
        o.x = o.homeFx * w;
        o.y = o.homeFy * h;
      }
      for (const d of DOTS) {
        d.x = d.fx * w;
        d.y = d.fy * h;
      }
      initialized = true;
    }
  }

  window.addEventListener('pointermove', e => {
    const rect = canvas.getBoundingClientRect();
    if (e.clientY >= rect.top && e.clientY <= rect.bottom) {
      pointer.x = e.clientX - rect.left;
      pointer.y = e.clientY - rect.top;
      pointer.active = true;
    } else {
      pointer.active = false;
    }
  }, { passive: true });

  window.addEventListener('pointerleave', () => { pointer.active = false; });

  function drawOrb(o, t) {
    // Soft ambient float shadow
    const bloom = ctx.createRadialGradient(o.x, o.y + o.r * 0.12, o.r * 0.2, o.x, o.y, o.r * 2.15);
    bloom.addColorStop(0, o.glow);
    bloom.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = bloom;
    ctx.beginPath();
    ctx.arc(o.x, o.y, o.r * 2.15, 0, Math.PI * 2);
    ctx.fill();

    // Sculpted 3D glass-sphere gradient
    const gx = o.x - o.r * 0.34;
    const gy = o.y - o.r * 0.34;
    const body = ctx.createRadialGradient(gx, gy, o.r * 0.08, o.x, o.y, o.r);
    body.addColorStop(0, o.c0);
    body.addColorStop(0.42, o.c1);
    body.addColorStop(1, o.c2);
    ctx.fillStyle = body;
    ctx.beginPath();
    ctx.arc(o.x, o.y, o.r, 0, Math.PI * 2);
    ctx.fill();

    // Crisp orbital ring tilted around the sphere
    ctx.save();
    ctx.translate(o.x, o.y);
    ctx.rotate(-0.35 + Math.sin(t * 0.4 + o.phase) * 0.08);
    ctx.strokeStyle = 'rgba(15, 23, 42, 0.10)';
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.ellipse(0, 0, o.r * 1.48, o.r * 0.42, 0, 0, Math.PI * 2);
    ctx.stroke();

    // Orbiting mini satellite dot on the ring
    const ang = t * (0.75 + o.speed * 0.25) + o.phase;
    const sx = Math.cos(ang) * o.r * 1.48;
    const sy = Math.sin(ang) * o.r * 0.42;
    ctx.fillStyle = o.c2;
    ctx.beginPath();
    ctx.arc(sx, sy, 4.2, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#FFFFFF';
    ctx.beginPath();
    ctx.arc(sx - 1, sy - 1, 1.4, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();

    // Specular glass highlight
    ctx.fillStyle = 'rgba(255, 255, 255, 0.55)';
    ctx.beginPath();
    ctx.ellipse(gx + o.r * 0.08, gy + o.r * 0.08, o.r * 0.22, o.r * 0.13, -0.6, 0, Math.PI * 2);
    ctx.fill();
  }

  const start = performance.now();

  function frame(now) {
    resize();
    const t = reduced ? 0 : (now - start) * 0.001;
    ctx.clearRect(0, 0, w, h);

    // 1. Update & draw Google-palette magnetic constellation dots
    for (const d of DOTS) {
      const homeX = d.fx * w + Math.cos(t * 0.55 + d.phase) * 14 * d.depth;
      const homeY = d.fy * h + Math.sin(t * 0.48 + d.phase) * 12 * d.depth;

      let targetX = homeX;
      let targetY = homeY;
      if (pointer.active && !reduced) {
        const dx = pointer.x - d.x;
        const dy = pointer.y - d.y;
        const dist = Math.hypot(dx, dy);
        if (dist < 220 && dist > 1) {
          const pull = (1 - dist / 220) * 44 * d.depth;
          targetX += (dx / dist) * pull;
          targetY += (dy / dist) * pull;
        }
      }

      d.vx = (d.vx + (targetX - d.x) * 0.045) * 0.84;
      d.vy = (d.vy + (targetY - d.y) * 0.045) * 0.84;
      d.x += d.vx;
      d.y += d.vy;

      // Delicate magnetic thread to cursor when close
      if (pointer.active) {
        const dist = Math.hypot(pointer.x - d.x, pointer.y - d.y);
        if (dist < 145) {
          ctx.strokeStyle = d.color;
          ctx.globalAlpha = (1 - dist / 145) * 0.22;
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(d.x, d.y);
          ctx.lineTo(pointer.x, pointer.y);
          ctx.stroke();
        }
      }

      ctx.globalAlpha = 0.52;
      ctx.fillStyle = d.color;
      ctx.beginPath();
      ctx.arc(d.x, d.y, d.r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;

    // 2. Subtle connecting curves between the 3 floating orbs
    ctx.strokeStyle = 'rgba(15, 23, 42, 0.06)';
    ctx.lineWidth = 1.2;
    ctx.setLineDash([4, 6]);
    ctx.beginPath();
    ctx.moveTo(ORBS[0].x, ORBS[0].y);
    ctx.lineTo(ORBS[1].x, ORBS[1].y);
    ctx.lineTo(ORBS[2].x, ORBS[2].y);
    ctx.closePath();
    ctx.stroke();
    ctx.setLineDash([]);

    // 3. Update & draw the 3 floating celestial orbs (smoothly follow cursor!)
    for (const o of ORBS) {
      const floatX = Math.cos(t * o.speed * 0.65 + o.phase) * 16;
      const floatY = Math.sin(t * o.speed * 0.55 + o.phase) * 14;
      let targetX = o.homeFx * w + floatX;
      let targetY = o.homeFy * h + floatY;

      if (pointer.active && !reduced) {
        targetX += (pointer.x - w * 0.5) * o.follow;
        targetY += (pointer.y - h * 0.5) * o.follow;
      }

      o.vx = (o.vx + (targetX - o.x) * o.spring) * o.damp;
      o.vy = (o.vy + (targetY - o.y) * o.spring) * o.damp;
      o.x += o.vx;
      o.y += o.vy;

      drawOrb(o, t);
    }

    if (!reduced) requestAnimationFrame(frame);
  }

  requestAnimationFrame(frame);
})();
