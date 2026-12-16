const VS_SRC = `
  attribute vec2 a_pos;
  varying vec2 v_uv;
  void main() {
    v_uv = a_pos * 0.5 + 0.5;
    gl_Position = vec4(a_pos, 0.0, 1.0);
  }
`;

const FS_SRC = `
  precision highp float;
  varying vec2 v_uv;

  uniform vec2 u_res;
  uniform float u_time;


  // Each body: xy = screen px, z = screen radius px, w = depth z
  uniform vec4 u_sun;
  uniform vec4 u_earth;
  uniform vec4 u_moon;

  // Fast 3D hash & smooth value noise
  float hash3(vec3 p) {
    p = fract(p * vec3(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.x + p.y) * p.z);
  }

  float noise3(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float n000 = hash3(i + vec3(0.0, 0.0, 0.0));
    float n100 = hash3(i + vec3(1.0, 0.0, 0.0));
    float n010 = hash3(i + vec3(0.0, 1.0, 0.0));
    float n110 = hash3(i + vec3(1.0, 1.0, 0.0));
    float n001 = hash3(i + vec3(0.0, 0.0, 1.0));
    float n101 = hash3(i + vec3(1.0, 0.0, 1.0));
    float n011 = hash3(i + vec3(0.0, 1.0, 1.0));
    float n111 = hash3(i + vec3(1.0, 1.0, 1.0));
    float nx00 = mix(n000, n100, f.x);
    float nx10 = mix(n010, n110, f.x);
    float nx01 = mix(n001, n101, f.x);
    float nx11 = mix(n011, n111, f.x);
    float nxy0 = mix(nx00, nx10, f.y);
    float nxy1 = mix(nx01, nx11, f.y);
    return mix(nxy0, nxy1, f.z);
  }

  float fbm(vec3 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 5; i++) {
      v += a * noise3(p);
      p = p * 2.04 + vec3(17.1, 31.7, 11.3);
      a *= 0.5;
    }
    return v;
  }

  mat3 rotY(float a) {
    float s = sin(a), c = cos(a);
    return mat3(c, 0.0, s, 0.0, 1.0, 0.0, -s, 0.0, c);
  }

  vec4 renderSun(vec2 px, vec4 body) {
    vec2 d = (px - body.xy) / body.z;
    float r2 = dot(d, d);
    float r = sqrt(r2);
    if (r > 2.35) return vec4(0.0);

    // Animated volumetric solar corona & fiery flares
    float ang = atan(d.y, d.x);
    float flare = fbm(vec3(cos(ang) * 2.4, sin(ang) * 2.4, u_time * 0.32));
    float coronaFalloff = exp(-(r - 0.92) * (3.8 - flare * 1.15)) * (1.0 - smoothstep(1.35, 2.35, r));
    vec3 coronaCol = mix(vec3(1.0, 0.36, 0.06), vec3(1.0, 0.82, 0.34), clamp(1.35 - r * 0.55, 0.0, 1.0));
    float coronaAlpha = clamp(coronaFalloff * (0.62 + 0.38 * flare), 0.0, 1.0);

    if (r2 >= 1.0) {
      return vec4(coronaCol * coronaAlpha * 0.78, coronaAlpha * 0.85);
    }

    // True 3D sphere normal + boiling plasma granulation
    float nz = sqrt(max(0.0, 1.0 - r2));
    vec3 n = normalize(vec3(d.x, -d.y, nz));
    vec3 sn = rotY(u_time * 0.048) * n;

    float q = fbm(sn * 3.8 + vec3(u_time * 0.18, -u_time * 0.12, u_time * 0.15));
    float turb = fbm(sn * 11.0 + vec3(q * 2.7) - vec3(0.0, u_time * 0.22, 0.0));
    turb += (noise3(sn * 83.0)-0.5) * 0.17;
    float sunspot = smoothstep(0.18, 0.32, turb);

    vec3 col = mix(vec3(0.52, 0.09, 0.02), vec3(0.98, 0.38, 0.05), sunspot);
    col = mix(col, vec3(1.0, 0.85, 0.41), smoothstep(0.42, 0.72, turb));
    col = mix(col, vec3(1.0, 0.98, 0.86), smoothstep(0.70, 0.92, turb));

    // Astrophysics limb darkening + incandescent rim flare
    float limb = pow(nz, 0.42);
    col *= (0.64 + 0.52 * limb);
    float rim = pow(1.0 - nz, 3.2);
    col += vec3(1.0, 0.68, 0.22) * rim * 0.85;

    return vec4(col, 1.0);
  }

  vec4 renderEarth(vec2 px, vec4 body, vec2 sunPx) {
    vec2 d = (px - body.xy) / body.z;
    float r2 = dot(d, d);
    float r = sqrt(r2);
    if (r > 1.48) return vec4(0.0);

    // Light direction from the Sun's live screen position!
    vec2 toSun = sunPx - body.xy;
    vec3 lightDir = normalize(vec3(toSun.x, -toSun.y, max(45.0, length(toSun) * 0.42)));

    // Outer Rayleigh blue atmosphere glow
    if (r2 >= 1.0) {
      float atmo = exp(-(r - 1.0) * 8.2);
      vec3 nEdge = normalize(vec3(d.x, -d.y, 0.05));
      float sunSide = clamp(dot(nEdge, lightDir) * 0.65 + 0.55, 0.18, 1.0);
      vec3 glowCol = mix(vec3(0.14, 0.56, 1.0), vec3(0.32, 0.88, 0.96), 0.45);
      return vec4(glowCol * atmo * sunSide * 1.15, atmo * 0.85);
    }

    float nz = sqrt(max(0.0, 1.0 - r2));
    vec3 n = normalize(vec3(d.x, -d.y, nz));
    vec3 rn = rotY(u_time * 0.045) * n;

    // Fractal continents & bathymetry
    float h = fbm(rn * 2.9 + vec3(1.4, -0.6, 2.2));
    float detail = fbm(rn * 8.5);
    float elev = h + (detail - 0.5) * 0.18;
    float polar = smoothstep(0.76, 0.92, abs(n.y) + (detail - 0.5) * 0.14);

    vec3 deepOcean = vec3(0.03, 0.12, 0.30);
    vec3 shallowOcean = vec3(0.06, 0.38, 0.62);
    vec3 landGreen = vec3(0.11, 0.46, 0.30);
    vec3 landHigh = vec3(0.52, 0.46, 0.32);
    vec3 ice = vec3(0.90, 0.95, 0.99);

    float isLand = smoothstep(0.505, 0.525, elev);
    vec3 oceanCol = mix(deepOcean, shallowOcean, smoothstep(0.35, 0.51, elev));
    vec3 landCol = mix(landGreen, landHigh, smoothstep(0.56, 0.72, elev));
    vec3 surf = mix(oceanCol, landCol, isLand);
    surf = mix(surf, ice, polar);

    // Independently drifting 3D cloud deck
    vec3 cn = rotY(u_time * 0.175 + 0.8) * n;
    float cloud = smoothstep(0.50, 0.74, fbm(cn * 6.1 + vec3(0.0, u_time * 0.01, 0.0)));

    // Diffuse sun lighting + specular ocean glint
    float ndl = dot(n, lightDir);
    float day = smoothstep(-0.14, 0.22, ndl);
    float diff = max(0.0, ndl);
    vec3 viewDir = vec3(0.0, 0.0, 1.0);
    vec3 halfVec = normalize(lightDir + viewDir);
    float spec = pow(max(0.0, dot(n, halfVec)), 36.0) * (1.0 - isLand) * (1.0 - cloud) * day;

    vec3 dayCol = surf * (0.14 + 0.95 * diff) + vec3(0.68, 0.88, 1.0) * spec * 0.55;
    dayCol = mix(dayCol, vec3(0.95, 0.97, 1.0) * (0.20 + 0.90 * diff), cloud * 0.82);

    // Warm city lights on the night-side landmasses!
    float cityNoise = hash3(floor(rn * 48.0));
    float cities = step(0.86, cityNoise) * isLand * (1.0 - cloud) * (1.0 - polar);
    vec3 nightCol = surf * 0.055 + vec3(1.0, 0.76, 0.36) * cities * 0.75;

    vec3 col = mix(nightCol, dayCol, day);

    // Atmospheric Fresnel rim scattering
    float fresnel = pow(1.0 - nz, 3.0);
    col += vec3(0.24, 0.72, 1.0) * fresnel * (0.25 + 0.75 * day);

    return vec4(col, 1.0);
  }

  vec4 renderMoon(vec2 px, vec4 body, vec2 sunPx) {
    vec2 d = (px - body.xy) / body.z;
    float r2 = dot(d, d);
    float r = sqrt(r2);
    if (r > 1.32) return vec4(0.0);

    vec2 toSun = sunPx - body.xy;
    vec3 lightDir = normalize(vec3(toSun.x, -toSun.y, max(45.0, length(toSun) * 0.42)));

    if (r2 >= 1.0) {
      float aura = exp(-(r - 1.0) * 9.5);
      return vec4(vec3(0.24, 0.52, 0.98) * aura * 0.75, aura * 0.45);
    }

    float nz = sqrt(max(0.0, 1.0 - r2));
    vec3 n = normalize(vec3(d.x, -d.y, nz));
    vec3 rn = rotY(u_time * 0.045) * n;

    // Lunar maria (dark basalt plains) + highland regolith
    float maria = smoothstep(0.42, 0.62, fbm(rn * 2.3 + vec3(3.1, 1.2, -2.4)));
    float fine = fbm(rn * 28.0);

    // Procedural impact craters with bump-mapped normal perturbation
    float c1 = noise3(rn * 7.5);
    float c2 = noise3(rn * 15.0 + vec3(5.2));
    float craterBowl = smoothstep(0.68, 0.86, c1) * 0.45 + smoothstep(0.72, 0.88, c2) * 0.25;
    float eps = 0.03;
    float gx = noise3((rn + vec3(eps, 0.0, 0.0)) * 9.0) - noise3((rn - vec3(eps, 0.0, 0.0)) * 9.0);
    float gy = noise3((rn + vec3(0.0, eps, 0.0)) * 9.0) - noise3((rn - vec3(0.0, eps, 0.0)) * 9.0);
    vec3 bumpedN = normalize(n + vec3(gx, gy, 0.0) * 1.15);

    vec3 albedo = mix(vec3(0.18, 0.33, 0.60), vec3(0.70, 0.83, 0.99), maria);
    albedo *= (0.62 + 0.79 * fine) * (1.0 - craterBowl * 0.35);

    float ndl = max(0.0, dot(bumpedN, lightDir));
    float lit = 0.18 + 1.06 * pow(ndl, 0.88);
    vec3 col = albedo * lit;

    float rim = pow(1.0 - nz, 3.2);
    col += vec3(0.62, 0.76, 0.96) * rim * (0.20 + 0.45 * ndl);

    return vec4(col, 1.0);
  }

  void main() {
    // Flip Y so (0,0) is top-left matching Canvas 2D coordinates!
    vec2 px = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y);
    // Skip sorting and material work for empty sky.
    if (distance(px, u_sun.xy) > 2.35 * u_sun.z &&
        distance(px, u_earth.xy) > 1.48 * u_earth.z &&
        distance(px, u_moon.xy) > 1.32 * u_moon.z) {
      gl_FragColor = vec4(0.0);
      return;
    }
    vec3 col = vec3(0.0);
    float opacity = 0.0;

    // Depth-sort the 3 celestial bodies back-to-front by their z coordinate (w component)
    vec4 bodies[3];
    int ids[3];
    bodies[0] = u_sun;   ids[0] = 0;
    bodies[1] = u_earth; ids[1] = 1;
    bodies[2] = u_moon;  ids[2] = 2;

    // Simple 3-element bubble sort (largest z = farthest drawn first)
    for (int i = 0; i < 2; i++) {
      for (int j = 0; j < 2; j++) {
        if (bodies[j].w < bodies[j + 1].w) {
          vec4 tb = bodies[j]; bodies[j] = bodies[j + 1]; bodies[j + 1] = tb;
          int ti = ids[j]; ids[j] = ids[j + 1]; ids[j + 1] = ti;
        }
      }
    }

    for (int i = 0; i < 3; i++) {
      vec4 layer = vec4(0.0);
      if (ids[i] == 0) layer = renderSun(px, bodies[i]);
      else if (ids[i] == 1) layer = renderEarth(px, bodies[i], u_sun.xy);
      else layer = renderMoon(px, bodies[i], u_sun.xy);

      if (layer.a > 0.001) {
        opacity = max(opacity, layer.a);
        if (layer.a >= 0.999) {
          col = layer.rgb;
        } else {
          // Additive glow for corona & atmosphere
          col = col * (1.0 - layer.a * 0.25) + layer.rgb;
        }
      }
    }

    gl_FragColor = vec4(col, opacity);
  }
`;

export function initWebGL(canvas) {
  const gl = canvas.getContext('webgl', { antialias: false, alpha: true, preserveDrawingBuffer: false });
  if (!gl) return null;

  const compile = (type, src) => {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      console.error('Shader error:', gl.getShaderInfoLog(sh));
      return null;
    }
    return sh;
  };

  const vs = compile(gl.VERTEX_SHADER, VS_SRC);
  const fs = compile(gl.FRAGMENT_SHADER, FS_SRC);
  if (!vs || !fs) return null;

  const prog = gl.createProgram();
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return null;

  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);

  const loc = gl.getAttribLocation(prog, 'a_pos');
  gl.useProgram(prog);
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

  return {
    gl,
    prog,
    uRes: gl.getUniformLocation(prog, 'u_res'),
    uTime: gl.getUniformLocation(prog, 'u_time'),
    uSun: gl.getUniformLocation(prog, 'u_sun'),
    uEarth: gl.getUniformLocation(prog, 'u_earth'),
    uMoon: gl.getUniformLocation(prog, 'u_moon'),
  };
}

// Some IDE webviews disable WebGL. Bake the same three materials once at
// double display resolution so camera motion only needs three canvas blits.
const fallbackTextures = new Map();
function bakeSphere(id) {
  const canvas = document.createElement('canvas');
  const radius = 224;
  canvas.width = canvas.height = radius * 2;
  const ctx = canvas.getContext('2d');
  const pixels = ctx.createImageData(canvas.width,canvas.height);
  const sun = id === 'advisor';
  const water = id === 'executor';
  const field = new Float32Array(256 * 256);
  let seed = sun ? 5 : water ? 7 : 11;
  for (let i = 0; i < field.length; i++) {
    seed = (Math.imul(seed,1664525) + 1013904223) >>> 0;
    field[i] = seed / 4294967296;
  }
  const mix = (a,b,t) => a + (b-a) * t;
  const smooth = t => t * t * (3 - 2 * t);
  function noise(x,y) {
    const ix = Math.floor(x), iy = Math.floor(y);
    const tx = smooth(x-ix), ty = smooth(y-iy);
    const i = ((iy & 255) << 8) + (ix & 255);
    return mix(mix(field[i],field[(i+1)&65535],tx),mix(field[(i+256)&65535],field[(i+257)&65535],tx),ty);
  }
  function clouds(x,y) {
    let value = 0;
    for (let amplitude = .5; amplitude >= .015625; amplitude *= .5) {
      value += amplitude * noise(x,y);
      const next = 1.64 * x + 1.22 * y + 17;
      y = 1.64 * y - 1.22 * x + 32;
      x = next;
    }
    return value;
  }
  for (let y = 0; y < canvas.height; y++) {
    for (let x = 0; x < canvas.width; x++) {
      const dx = (x+.5)/radius-1, dy = (y+.5)/radius-1;
      const z2 = 1 - dx*dx - dy*dy;
      if (z2 <= 0) continue;
      const z = Math.sqrt(z2);
      const u = 4 * Math.atan2(dx,z), v = 4 * Math.asin(dy);
      const swirl = clouds(u,v);
      const detail = clouds(u*3+swirl*6,v*3+swirl*5);
      const rim = Math.pow(1-z,3);
      const i = (y*canvas.width+x)*4;
      const data = pixels.data;
      if (sun) {
        const heat = (detail-.5)*1.7 + (swirl-.4)*.9 + .4*z + .14*noise(u*37,v*37);
        data[i] = 225+heat*108+rim*80;
        data[i+1] = 62+heat*177+rim*108;
        data[i+2] = 4+heat*58+Math.max(0,heat-.73)*360+rim*40;
      } else {
        const light = Math.max(0, (.56*dx*(water?-1:1) - .66*dy + .5*z));
        const lit = .09 + .94*Math.pow(light,.78);
        const storm = Math.max(0,(detail-.53)*4.8);
        const rock = (swirl*.7+detail*.7-.3);
        const atmosphere = rim*(.4+light);
        data[i] = 4+lit*(water? 4+storm*188 : rock*216)+atmosphere*70;
        data[i+1] = 14+lit*(water? 64+rock*186+storm*122 : 34+rock*227)+atmosphere*154;
        data[i+2] = 32+lit*(water? 79+rock*119+storm*130 : 98+rock*192)+atmosphere*198;
      }
      data[i+3] = 255 * Math.min(1,z2 * radius/2);
    }
  }
  ctx.putImageData(pixels,0,0);
  return canvas;
}

export function drawFallbackPlanet(ctx, p) {
  if (!fallbackTextures.has(p.id)) fallbackTextures.set(p.id,bakeSphere(p.id));
  const extent = p.r * (p.id === 'advisor' ? 1.85 : 1.38);
  const halo = ctx.createRadialGradient(p.x,p.y,p.r*.95,p.x,p.y,extent);
  halo.addColorStop(0,p.color+'B0');
  halo.addColorStop(.3,p.color+'30');
  halo.addColorStop(1,p.color+'00');
  ctx.fillStyle = halo;
  ctx.fillRect(p.x-extent,p.y-extent,extent*2,extent*2);
  ctx.drawImage(fallbackTextures.get(p.id),p.x-p.r,p.y-p.r,p.r*2,p.r*2);
}

// Share one sky and one animation clock between both planet renderers.
export function createSky(glCanvas) {
  const nebula = document.createElement('div');
  nebula.className = 'orbit-nebula';
  glCanvas.closest('.workspace').prepend(nebula);
  const sprite = document.createElement('canvas');
  sprite.width = sprite.height = 32;
  const brush = sprite.getContext('2d');
  const glow = brush.createRadialGradient(16, 16, 0, 16, 16, 16);
  glow.addColorStop(0, '#fff');
  glow.addColorStop(.12, '#eafaff');
  glow.addColorStop(.25, '#a2d4ff66');
  glow.addColorStop(1, '#669aff00');
  brush.fillStyle = glow;
  brush.fillRect(0, 0, 32, 32);

  const layers = [1.6, 4.2, 9].map((speed, index) => ({
    speed,
    stars: Array.from({length: 180 >> index}, () => ({
      x: Math.random(), y: Math.random(), size: 5 + 3 * index + Math.random() * 4,
      phase: Math.random() * 2 * Math.PI, pulse: .7 + Math.random() * 1.6,
    })),
  }));
  return function drawSky(ctx, w, h, clock, yaw, pitch, zoom) {
    const dx = Math.sin(yaw);
    const dy = pitch - .14;
    const driftX = 13 * Math.sin(clock * .075) + 5 * dx;
    const driftY = 9 * Math.sin(clock * .052) + 5 * dy;
    nebula.style.transform = `translate3d(${driftX}px, ${driftY}px, 0)`;
    const density = Math.min(1, w * h / 800000);
    ctx.save();
    for (const {speed, stars} of layers) {
      const count = Math.ceil(stars.length * density);
      const spanX = w + 32;
      const spanY = h + 32;
      const shiftX = (clock + dx * 6) * speed;
      const shiftY = (clock * .24 + dy * 6) * speed;
      const scale = 1 + (zoom - 1) * speed * .035;
      for (let i = 0; i < count; i++) {
        const star = stars[i];
        const x = ((star.x - .5) * scale * spanX + 1.5 * spanX + shiftX) % spanX - 16;
        const y = ((star.y - .5) * scale * spanY + 1.5 * spanY + shiftY) % spanY - 16;
        ctx.globalAlpha = .58 + .34 * Math.sin(star.phase + clock * star.pulse);
        ctx.drawImage(sprite, x - star.size / 2, y - star.size / 2, star.size, star.size);
      }
    }
    const age = (clock + 14) % 16;
    if (age < 2.6) {
      const cycle = Math.floor((clock + 14) / 16);
      const x = w * (.72 - .17 * Math.sin(cycle * 3.8)) - age * Math.min(132, w * .19);
      const y = h * (.11 + .07 * Math.sin(cycle * 2.1)) + age * 39;
      const trail = ctx.createLinearGradient(x, y, x + 85, y - 25);
      trail.addColorStop(0, '#e5f7ff');
      trail.addColorStop(1, '#8cc5ff00');
      ctx.globalAlpha = .68 * Math.sin(Math.PI * age / 2.6);
      ctx.strokeStyle = trail;
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(x + 85, y - 25);
      ctx.stroke();
      ctx.drawImage(sprite, x - 8, y - 8, 16, 16);
    }
    ctx.restore();
  };
}
