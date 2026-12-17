/* Trine Hero Live WebGL Celestial Stage
 * Renders 3 procedural 3D bodies (Sun, Earth, Moon) + crisp starfield with smooth mouse parallax.
 */
(() => {
  'use strict';

  const canvas = document.getElementById('hero-gl');
  if (!canvas) return;
  const gl = canvas.getContext('webgl', { alpha: true, antialias: true });
  if (!gl) return;

  const VS = `
    attribute vec2 a_pos;
    void main() { gl_Position = vec4(a_pos, 0.0, 1.0); }
  `;

  const FS = `
    precision highp float;
    uniform vec2 u_res;
    uniform float u_time;
    uniform vec2 u_mouse;

    float hash3(vec3 p) {
      p = fract(p * vec3(0.1031, 0.1030, 0.0973));
      p += dot(p, p.yxz + 33.33);
      return fract((p.x + p.y) * p.z);
    }
    float noise3(vec3 p) {
      vec3 i = floor(p), f = fract(p);
      f = f * f * (3.0 - 2.0 * f);
      float n000 = hash3(i);
      float n100 = hash3(i + vec3(1,0,0));
      float n010 = hash3(i + vec3(0,1,0));
      float n110 = hash3(i + vec3(1,1,0));
      float n001 = hash3(i + vec3(0,0,1));
      float n101 = hash3(i + vec3(1,0,1));
      float n011 = hash3(i + vec3(0,1,1));
      float n111 = hash3(i + vec3(1,1,1));
      return mix(
        mix(mix(n000, n100, f.x), mix(n010, n110, f.x), f.y),
        mix(mix(n001, n101, f.x), mix(n011, n111, f.x), f.y),
        f.z
      );
    }
    float fbm(vec3 p) {
      float v = 0.0, a = 0.5;
      for (int i = 0; i < 4; i++) {
        v += a * noise3(p);
        p = p * 2.03 + vec3(13.1, 27.7, 9.3);
        a *= 0.5;
      }
      return v;
    }
    mat3 rotY(float a) {
      float s = sin(a), c = cos(a);
      return mat3(c, 0.0, s, 0.0, 1.0, 0.0, -s, 0.0, c);
    }

    vec4 drawSun(vec2 px, vec2 center, float radius) {
      vec2 d = (px - center) / radius;
      float r2 = dot(d, d), r = sqrt(r2);
      if (r > 2.35) return vec4(0.0);
      float ang = atan(d.y, d.x);
      float flare = fbm(vec3(cos(ang) * 2.2, sin(ang) * 2.2, u_time * 0.25));
      float corona = exp(-(r - 0.92) * (3.1 - flare * 0.9)) * smoothstep(2.35, 1.32, r);
      vec3 cCol = mix(vec3(1.0, 0.38, 0.08), vec3(1.0, 0.84, 0.36), clamp(1.3 - r * 0.5, 0.0, 1.0));
      if (r2 >= 1.0) return vec4(cCol * corona * 0.95, corona * 0.8);

      float nz = sqrt(max(0.0, 1.0 - r2));
      vec3 n = normalize(vec3(d.x, -d.y, nz));
      vec3 sn = rotY(u_time * 0.06) * n;
      float turb = fbm(sn * 5.6 + vec3(u_time * 0.14, -u_time * 0.10, 0.0));
      vec3 col = mix(vec3(0.75, 0.20, 0.03), vec3(1.0, 0.78, 0.24), smoothstep(0.28, 0.72, turb));
      col = mix(col, vec3(1.0, 0.98, 0.88), smoothstep(0.68, 0.92, turb));
      col *= 0.62 + 0.48 * pow(nz, 0.45);
      col += vec3(1.0, 0.70, 0.24) * pow(1.0 - nz, 3.0) * 0.7;
      return vec4(col, 1.0);
    }

    vec4 drawEarth(vec2 px, vec2 center, float radius, vec2 sunPx) {
      vec2 d = (px - center) / radius;
      float r2 = dot(d, d), r = sqrt(r2);
      if (r > 1.46) return vec4(0.0);
      vec2 toSun = sunPx - center;
      vec3 lDir = normalize(vec3(toSun.x, -toSun.y, max(120.0, length(toSun) * 0.45)));
      if (r2 >= 1.0) {
        float atmo = exp(-(r - 1.0) * 8.0);
        return vec4(vec3(0.22, 0.68, 1.0) * atmo * 0.9, atmo * 0.75);
      }
      float nz = sqrt(max(0.0, 1.0 - r2));
      vec3 n = normalize(vec3(d.x, -d.y, nz));
      vec3 rn = rotY(u_time * 0.075) * n;
      float elev = fbm(rn * 2.8 + vec3(1.4, -0.5, 2.0));
      float isLand = smoothstep(0.50, 0.53, elev);
      vec3 ocean = mix(vec3(0.03, 0.13, 0.32), vec3(0.08, 0.42, 0.68), smoothstep(0.32, 0.50, elev));
      vec3 land = mix(vec3(0.10, 0.48, 0.32), vec3(0.46, 0.44, 0.30), smoothstep(0.56, 0.74, elev));
      vec3 surf = mix(ocean, land, isLand);
      float cloud = smoothstep(0.52, 0.74, fbm(rotY(u_time * 0.12) * n * 4.2));
      float ndl = dot(n, lDir);
      float day = smoothstep(-0.15, 0.22, ndl);
      vec3 dayCol = mix(surf * (0.15 + 0.92 * max(0.0, ndl)), vec3(0.95, 0.98, 1.0) * (0.2 + 0.85 * max(0.0, ndl)), cloud * 0.75);
      vec3 nightCol = surf * 0.06 + vec3(1.0, 0.78, 0.38) * step(0.87, hash3(floor(rn * 44.0))) * isLand * 0.65;
      vec3 col = mix(nightCol, dayCol, day) + vec3(0.24, 0.74, 1.0) * pow(1.0 - nz, 3.0) * (0.25 + 0.7 * day);
      return vec4(col, 1.0);
    }

    vec4 drawMoon(vec2 px, vec2 center, float radius, vec2 sunPx) {
      vec2 d = (px - center) / radius;
      float r2 = dot(d, d), r = sqrt(r2);
      if (r > 1.30) return vec4(0.0);
      vec2 toSun = sunPx - center;
      vec3 lDir = normalize(vec3(toSun.x, -toSun.y, max(120.0, length(toSun) * 0.45)));
      if (r2 >= 1.0) {
        float aura = exp(-(r - 1.0) * 9.5);
        return vec4(vec3(0.70, 0.82, 0.98) * aura * 0.4, aura * 0.4);
      }
      float nz = sqrt(max(0.0, 1.0 - r2));
      vec3 n = normalize(vec3(d.x, -d.y, nz));
      vec3 rn = rotY(u_time * 0.03) * n;
      float maria = smoothstep(0.42, 0.64, fbm(rn * 2.5 + vec3(2.8, 1.0, -2.0)));
      vec3 albedo = mix(vec3(0.36, 0.40, 0.48), vec3(0.84, 0.87, 0.92), maria);
      float ndl = max(0.0, dot(n, lDir));
      vec3 col = albedo * (0.12 + 0.96 * ndl) + vec3(0.62, 0.76, 0.96) * pow(1.0 - nz, 3.0) * 0.35;
      return vec4(col, 1.0);
    }

    void main() {
      vec2 px = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y);
      vec3 col = vec3(0.0);
      float alpha = 0.0;

      // Subtle pinprick starfield
      vec2 sp = (px - u_res * 0.5) / min(u_res.x, u_res.y) + u_mouse * 0.03;
      vec2 gv = fract(sp * 64.0) - 0.5;
      vec2 id = floor(sp * 64.0);
      float rnd = hash3(vec3(id, 9.1));
      if (rnd > 0.955) {
        float d = length(gv);
        float tw = 0.7 + 0.3 * sin(u_time * 2.2 + rnd * 50.0);
        float st = exp(-d * d / 0.0055) * tw * 0.7;
        col += vec3(0.90, 0.95, 1.0) * st;
        alpha = max(alpha, st);
      }

      // Position the 3 celestial bodies asymmetrically on the right side of the Hero!
      float unit = min(u_res.x, u_res.y);
      vec2 par = u_mouse * unit * 0.035;
      vec2 sunPos   = vec2(u_res.x * 0.80, u_res.y * 0.28) + par * 0.7 + vec2(cos(u_time * 0.22) * 8.0, sin(u_time * 0.18) * 6.0);
      vec2 earthPos = vec2(u_res.x * 0.87, u_res.y * 0.68) + par * 1.2 + vec2(sin(u_time * 0.25) * 10.0, cos(u_time * 0.20) * 7.0);
      vec2 moonPos  = vec2(u_res.x * 0.70, u_res.y * 0.64) + par * 0.9 + vec2(cos(u_time * 0.30) * 7.0, sin(u_time * 0.26) * 7.0);

      vec4 l1 = drawSun(px, sunPos, unit * 0.125);
      vec4 l2 = drawMoon(px, moonPos, unit * 0.068, sunPos);
      vec4 l3 = drawEarth(px, earthPos, unit * 0.092, sunPos);

      for (int i = 0; i < 3; i++) {
        vec4 layer = i == 0 ? l1 : (i == 1 ? l2 : l3);
        if (layer.a > 0.001) {
          if (layer.a >= 0.999) {
            col = layer.rgb;
            alpha = 1.0;
          } else {
            col += layer.rgb;
            alpha = clamp(alpha + layer.a, 0.0, 1.0);
          }
        }
      }
      gl_FragColor = vec4(col, alpha);
    }
  `;

  function compile(type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null;
  }

  const vs = compile(gl.VERTEX_SHADER, VS);
  const fs = compile(gl.FRAGMENT_SHADER, FS);
  if (!vs || !fs) return;
  const prog = gl.createProgram();
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return;

  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1,-1, 1,-1, -1,1, 1,1]), gl.STATIC_DRAW);
  const loc = gl.getAttribLocation(prog, 'a_pos');
  gl.useProgram(prog);
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

  const uRes = gl.getUniformLocation(prog, 'u_res');
  const uTime = gl.getUniformLocation(prog, 'u_time');
  const uMouse = gl.getUniformLocation(prog, 'u_mouse');

  let mx = 0, my = 0, tx = 0, ty = 0;
  window.addEventListener('pointermove', e => {
    tx = (e.clientX / window.innerWidth - 0.5) * 2;
    ty = (e.clientY / window.innerHeight - 0.5) * 2;
  }, { passive: true });

  const start = performance.now();
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  function render(now) {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.floor(canvas.clientWidth * dpr);
    const h = Math.floor(canvas.clientHeight * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      gl.viewport(0, 0, w, h);
    }
    mx += (tx - mx) * 0.06;
    my += (ty - my) * 0.06;
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(uRes, w, h);
    gl.uniform1f(uTime, reduced ? 4.2 : (now - start) * 0.001);
    gl.uniform2f(uMouse, mx, my);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    if (!reduced) requestAnimationFrame(render);
  }
  requestAnimationFrame(render);
})();
