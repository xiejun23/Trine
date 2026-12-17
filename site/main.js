(() => {
  'use strict';

  const $ = id => document.getElementById(id);
  let lang = 'zh';
  let releaseData = null;
  let detectedPlatform = 'macos-arm64';
  let downloadSource = 'github';

  const I18N = {
    zh: {
      nav_routing: '协同机制', nav_showcase: '实机界面', nav_proof: '工程指标', nav_download: '下载安装', nav_cta: '获取版本',
      hero_title: '不改你熟悉的终端，<br />让多模型三体协同。',
      hero_lead: '挂载到 Codex、Antigravity、Claude Code 或 Cursor 背后。便宜快的模型扛编码测试，顶级模型守关键评审，常驻后台仅 18 MB。',
      hero_copy: '复制一句话让 Agent 自动安装',
      routing_eyebrow: '三轨智能调度', routing_title: '小改动零打扰，大需求自动接力。',
      routing_sub: '点击下方场景，直观查看 Trine 如何在不切换终端的前提下分配算力与保护高阶额度。',
      sc_small: '日常小改', sc_refactor: '多文件重构', sc_critical: '高风险变更',
      node_entry: '你原来的终端', node_hub_desc: '小改直达 · 需求澄清', node_exec_desc: '主力编码 · 自动降级链', node_adv_desc: '5h 门禁 · 方案与代码评审',
      ro_route: '调度路径', ro_gate: '高阶门禁', ro_save: '相对全高阶节省',
      show_eyebrow: '实机控制台', show_title: '副屏上的深空天文仪。',
      show_sub: '零构建原生嵌入 Rust 二进制，支持局域网与 iPad 只读监工，一眼定位每个运行中的本地项目。',
      shot_tasks: '协同星图与任务监工', shot_workflow: '策略工作流与无成本预演',
      proof_eyebrow: '工程底座', proof_title: '用系统级工具的标准做 AI 路由。',
      m1_t: '双进程常驻内存', m1_d: '纯 Rust 编译为两个静态二进制（trine + trine-mcp），彻底摆脱 Python 与 Node 运行时。',
      m2_t: '事务级门禁保护', m2_d: 'SQLite 写事务串行预占 Advisor 评审名额，上游失败自动退还，绝不白烧高阶额度。',
      m3_t: '长任务弹性执行', m3_d: '支持 DeepSeek / OpenAI / Anthropic / Gemini / Ollama 与本地 Codex CLI 自由混搭与自动降级。',
      m4_u: '上传', m4_t: '纯本机隐私边界', m4_d: '所有配置与账本留在你的硬盘，本机会话探测只读目录与时间戳，绝不读取或上传私有对话。',
      dl_eyebrow: '30 秒开始使用', dl_title: '选择你的系统，解压即跑。',
      dl_sub: '每个压缩包均已内置 trine、trine-mcp 与客户端技能文件，无需安装 Rust。',
      dl_source: '下载线路：', src_mirror: '阿里云加速镜像', btn_copy: '复制指令',
      agent_t: '或者，复制一句话让你的 Agent 自动完成安装与 MCP 接入',
      agent_d: '适用于 Antigravity、Codex CLI、Claude Code',
      agent_prompt: '请从 https://github.com/xiejun23/Trine 拉取 Trine 到本机，运行 cargo build --workspace --release --locked 编译，执行 ./target/release/trine probe 检查本机环境，将 target/release/trine-mcp 注册到我的 MCP 配置并安装 skills/trine/SKILL.md，最后启动 Demo 预览并给我访问链接。',
      foot_arch: '架构文档',
    },
    en: {
      nav_routing: 'Routing', nav_showcase: 'Cockpit', nav_proof: 'Engineering', nav_download: 'Download', nav_cta: 'Get Trine',
      hero_title: 'Keep your favorite terminal.<br />Let three models work as one.',
      hero_lead: 'Plugs behind Codex, Antigravity, Claude Code, or Cursor via stdio MCP. Fast models carry coding loops, top models guard reviews, all in 18 MB RAM.',
      hero_copy: 'Copy one-line Agent install prompt',
      routing_eyebrow: '3-TRACK ORCHESTRATION', routing_title: 'Zero friction on small fixes. Full relay on big builds.',
      routing_sub: 'Pick a scenario below to see how Trine routes work and protects scarce top-tier quotas without leaving your terminal.',
      sc_small: 'Small Fix', sc_refactor: 'Multi-File Refactor', sc_critical: 'High-Risk Change',
      node_entry: 'Your Existing CLI / IDE', node_hub_desc: 'Direct small edits · Scope', node_exec_desc: 'Heavy coding · Failover chain', node_adv_desc: '5h gate · Plan & code review',
      ro_route: 'Dispatch Path', ro_gate: 'Advisor Gate', ro_save: 'Est. Savings vs All-Top',
      show_eyebrow: 'LIVE COCKPIT', show_title: 'A deep-space observatory on your second screen.',
      show_sub: 'Zero-build WebGL cockpit embedded in one Rust binary. Supervise live local projects from any browser or iPad.',
      shot_tasks: 'Orbital Map & Live Tasks', shot_workflow: 'Workflow Presets & Dry-Run',
      proof_eyebrow: 'SYSTEMS ENGINEERING', proof_title: 'Built like infrastructure, not a prototype.',
      m1_t: 'Background RAM', m1_d: 'Two static Rust binaries (trine + trine-mcp). Zero Python or Node runtime required.',
      m2_t: 'Transactional Gate', m2_d: 'SQLite write transactions reserve Advisor slots serially and auto-refund on upstream failure.',
      m3_t: 'Resilient Execution', m3_d: 'Mix DeepSeek, OpenAI, Anthropic, Gemini, Ollama, and local Codex CLI with automatic failover.',
      m4_u: 'Cloud', m4_t: 'Local-Only Privacy', m4_d: 'All configs and ledgers stay on your disk. Local watchers read folder names and mtimes only.',
      dl_eyebrow: 'START IN 30 SECONDS', dl_title: 'Pick your OS. Extract and run.',
      dl_sub: 'Each archive bundles trine, trine-mcp, and SKILL.md. No Rust toolchain required.',
      dl_source: 'Download source:', src_mirror: 'Aliyun CN Mirror', btn_copy: 'Copy Prompt',
      agent_t: 'Or paste one sentence to let your Agent install & wire MCP',
      agent_d: 'Works with Antigravity, Codex CLI, and Claude Code',
      agent_prompt: 'Clone https://github.com/xiejun23/Trine, build with cargo build --workspace --release --locked, run ./target/release/trine probe, register target/release/trine-mcp in my MCP config with skills/trine/SKILL.md, and launch Demo Mode with the local URL.',
      foot_arch: 'Architecture',
    },
  };

  const SCENARIOS = {
    small: {
      lanes: ['hub'],
      zh: { path: 'Hub 直接处理（Track 0 · 零接力）', gate: '不消耗 · 保持 3/3 余量', save: '~92%' },
      en: { path: 'Direct on Hub (Track 0 · No relay)', gate: 'Untouched · 3/3 remaining', save: '~92%' },
    },
    refactor: {
      lanes: ['hub', 'exec', 'adv'],
      zh: { path: 'Hub 澄清 → Executor 编码 → Advisor 终审', gate: '消耗 1 次 · 5h 窗口自动保护', save: '~78%' },
      en: { path: 'Hub scope → Executor code → Advisor review', gate: '1 slot · 5h rolling guard', save: '~78%' },
    },
    critical: {
      lanes: ['hub', 'exec', 'adv'],
      zh: { path: 'Hub 契约 → Advisor 方案预审 → Executor → 二次终审', gate: '关键项目放行 · 全程可审计', save: '~64%' },
      en: { path: 'Hub contract → Advisor plan gate → Executor → Final review', gate: 'Critical gate · Full audit trail', save: '~64%' },
    },
  };

  // Accurate OS + Apple Silicon vs Intel detection
  async function detectDevice() {
    const ua = navigator.userAgent || '';
    const plat = (navigator.platform || '').toLowerCase();

    if (/win/i.test(plat) || /windows/i.test(ua)) return 'windows-x64';
    if (/linux/i.test(plat) && !/android/i.test(ua)) return 'linux-x64';

    if (/mac/i.test(plat) || /macintosh/i.test(ua)) {
      try {
        if (navigator.userAgentData?.getHighEntropyValues) {
          const info = await navigator.userAgentData.getHighEntropyValues(['architecture']);
          if (info.architecture === 'arm') return 'macos-arm64';
          if (info.architecture === 'x86') return 'macos-x64';
        }
      } catch {}
      // WebGL renderer heuristic for Apple Silicon GPUs
      try {
        const c = document.createElement('canvas');
        const gl = c.getContext('webgl');
        const dbg = gl && gl.getExtension('WEBGL_debug_renderer_info');
        const ren = dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : '';
        if (/apple\s*m\d|apple gpu/i.test(ren)) return 'macos-arm64';
        if (/intel/i.test(ren)) return 'macos-x64';
      } catch {}
      return 'macos-arm64';
    }
    return 'macos-arm64';
  }

  function applyScenario(key) {
    const sc = SCENARIOS[key] || SCENARIOS.small;
    document.querySelectorAll('.sim-tab').forEach(btn => {
      const act = btn.dataset.scenario === key;
      btn.classList.toggle('active', act);
      btn.setAttribute('aria-selected', act);
    });
    for (const lane of ['hub', 'exec', 'adv']) {
      const on = sc.lanes.includes(lane);
      $(`path-${lane}`)?.classList.toggle('active', on);
      $(`pulse-${lane}`)?.classList.toggle('active', on);
      $(`node-${lane}`)?.classList.toggle('active', on);
    }
    const text = sc[lang];
    $('ro-path').textContent = text.path;
    $('ro-gate').textContent = text.gate;
    $('ro-save').textContent = text.save;
  }

  function renderDownloads() {
    if (!releaseData) return;
    const ver = releaseData.version || 'v0.1.0';
    $('hero-version').textContent = lang === 'zh'
      ? `${ver} 正式发布 · 纯 Rust 零依赖`
      : `${ver} Released · Zero-dependency Rust`;
    $('dl-version-chip').textContent = ver;
    $('nav-download-cta').textContent = lang === 'zh' ? `获取 ${ver}` : `Get ${ver}`;

    const assets = releaseData.assets || {};
    const rec = assets[detectedPlatform] || assets['macos-arm64'];
    const urlOf = item => (downloadSource === 'mirror' && releaseData.mirror_available)
      ? item.mirror_url
      : item.github_url;

    if (rec) {
      const label = lang === 'zh' ? rec.label : rec.label_en;
      $('hero-primary-dl').href = urlOf(rec);
      $('hero-dl-label').textContent = lang === 'zh'
        ? `下载 ${label} 版 · ${ver}`
        : `Download for ${label} · ${ver}`;
      $('hero-os-note').innerHTML = lang === 'zh'
        ? `已为你识别设备：<strong>${label}</strong> (${rec.size}) · <a href="#download">切换其他系统或国内镜像</a>`
        : `Detected: <strong>${label}</strong> (${rec.size}) · <a href="#download">All 4 platforms & mirror</a>`;
    }

    const order = [detectedPlatform, ...Object.keys(assets).filter(k => k !== detectedPlatform)];
    $('platform-grid').innerHTML = order.map(key => {
      const item = assets[key];
      if (!item) return '';
      const isRec = key === detectedPlatform;
      const label = lang === 'zh' ? item.label : item.label_en;
      return `
        <a class="platform-card ${isRec ? 'recommended' : ''}" href="${urlOf(item)}">
          <div>
            ${isRec ? `<span class="rec-badge">${lang === 'zh' ? '为你的设备推荐' : 'Recommended for you'}</span>` : ''}
            <h3>${label}</h3>
            <p class="platform-arch mono">${item.arch}</p>
          </div>
          <div class="platform-foot mono">
            <span>${item.size}</span>
            <span>${lang === 'zh' ? '立即下载 ↓' : 'Download ↓'}</span>
          </div>
        </a>
      `;
    }).join('');
  }

  function applyLang() {
    document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
    $('lang-toggle').textContent = lang === 'zh' ? 'EN' : '中文';
    const dict = I18N[lang];
    document.querySelectorAll('[data-i18n]').forEach(el => {
      const val = dict[el.dataset.i18n];
      if (val) el.innerHTML = val;
    });
    const activeSc = document.querySelector('.sim-tab.active')?.dataset.scenario || 'small';
    applyScenario(activeSc);
    renderDownloads();
  }

  async function copyAgentPrompt(btn, labelEl) {
    const text = $('agent-prompt-code').textContent.trim();
    const orig = labelEl.textContent;
    try {
      await navigator.clipboard.writeText(text);
      labelEl.textContent = lang === 'zh' ? '已复制，直接发给你的 Agent' : 'Copied! Paste to your Agent';
    } catch {
      labelEl.textContent = lang === 'zh' ? '请手动复制下方指令' : 'Copy prompt below';
    }
    setTimeout(() => { labelEl.textContent = orig; }, 2200);
  }

  // Event bindings
  document.querySelectorAll('.sim-tab').forEach(btn => {
    btn.onclick = () => applyScenario(btn.dataset.scenario);
  });

  document.querySelectorAll('.show-tab').forEach(btn => {
    btn.onclick = () => {
      const id = btn.dataset.shot;
      document.querySelectorAll('.show-tab').forEach(b => {
        const act = b === btn;
        b.classList.toggle('active', act);
        b.setAttribute('aria-selected', act);
      });
      document.querySelectorAll('.shot').forEach(img => {
        img.classList.toggle('active', img.id === `shot-${id}`);
      });
    };
  });

  $('mirror-seg').onclick = e => {
    const btn = e.target.closest('button[data-source]');
    if (!btn) return;
    downloadSource = btn.dataset.source;
    $('mirror-seg').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b === btn));
    renderDownloads();
  };

  $('lang-toggle').onclick = () => {
    lang = lang === 'zh' ? 'en' : 'zh';
    applyLang();
  };

  $('hero-copy-prompt').onclick = () => copyAgentPrompt($('hero-copy-prompt'), $('hero-copy-label'));
  $('btn-copy-agent').onclick = () => copyAgentPrompt($('btn-copy-agent'), $('btn-copy-agent'));

  // Scroll reveal & number count-up
  const io = new IntersectionObserver(entries => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      entry.target.classList.add('in');
      entry.target.querySelectorAll('[data-count]').forEach(el => {
        if (el.dataset.counted) return;
        el.dataset.counted = '1';
        const target = Number(el.dataset.count);
        if (!target) return;
        const t0 = performance.now();
        const dur = 750;
        const tick = now => {
          const p = Math.min(1, (now - t0) / dur);
          const eased = 1 - Math.pow(1 - p, 3);
          el.textContent = String(Math.round(target * eased));
          if (p < 1) requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      });
      io.unobserve(entry.target);
    }
  }, { threshold: 0.16 });
  document.querySelectorAll('[data-reveal]').forEach(el => io.observe(el));

  // Bootstrap
  (async () => {
    detectedPlatform = await detectDevice();
    try {
      const res = await fetch('./release.json', { cache: 'no-cache' });
      releaseData = await res.json();
      if (releaseData.mirror_available) {
        downloadSource = 'mirror';
        $('btn-src-mirror').setAttribute('aria-pressed', 'true');
        $('btn-src-github').setAttribute('aria-pressed', 'false');
      }
    } catch {}
    applyScenario('refactor');
    renderDownloads();
  })();
})();
