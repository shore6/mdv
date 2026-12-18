/* mdv — page script, shared by the viewer, the PDF exporter and exported HTML.
 *
 * Highlights code (highlight.js) and renders math (KaTeX) when those are on
 * the page, and in the viewer adds keyboard shortcuts, copy buttons, live
 * reload and link handling. Talks to the host through window.ipc when present.
 */
(() => {
  'use strict';

  const root = document.documentElement;
  const mode = root.dataset.mode || 'export';
  const interactive = mode === 'view';
  const ipc = window.ipc && typeof window.ipc.postMessage === 'function' ? window.ipc : null;
  const send = (...parts) => {
    if (!ipc) return;
    try { ipc.postMessage(parts.map(String).join('\t')); } catch (_) { /* host gone */ }
  };
  const content = () => document.getElementById('mdv-content');

  const ja = /^ja\b/i.test(navigator.language || '');
  const L = ja ? {
    theme: 'テーマ', light: 'ライト', dark: 'ダーク', blue: 'ブルー', auto: '自動 (システム)',
    wide: '全幅表示', narrow: '中央寄せ表示', copy: 'コピー', copied: 'コピーしました',
    help: 'キーボードショートカット',
    keys: [
      ['j / k', '下 / 上にスクロール'],
      ['d / u', '半ページ下 / 上'],
      ['Space / Shift+Space', '1 ページ下 / 上'],
      ['g / G', '先頭 / 末尾へ'],
      ['t / Shift+T', 'テーマ切替 (ライト → ダーク → ブルー → 自動)'],
      ['w', '全幅 / 中央寄せの切替'],
      ['r', '再読み込み'],
      ['Ctrl+F', 'ページ内検索'],
      ['Ctrl+ホイール, Ctrl+ + / - / 0', '拡大 / 縮小 / 100%'],
      ['Ctrl+P', '印刷 (PDF 保存も可)'],
      ['Alt+← / →', '戻る / 進む'],
      ['Ctrl+O', 'ファイルを開く'],
      ['F11', '全画面表示'],
      ['q, Ctrl+W', '閉じる'],
      ['?', 'このヘルプ'],
    ],
  } : {
    theme: 'Theme', light: 'Light', dark: 'Dark', blue: 'Blue', auto: 'Auto (system)',
    wide: 'Full width', narrow: 'Centered column', copy: 'Copy', copied: 'Copied',
    help: 'Keyboard shortcuts',
    keys: [
      ['j / k', 'Scroll down / up'],
      ['d / u', 'Half a page down / up'],
      ['Space / Shift+Space', 'A page down / up'],
      ['g / G', 'Go to top / bottom'],
      ['t / Shift+T', 'Cycle theme (light → dark → blue → auto)'],
      ['w', 'Toggle full width'],
      ['r', 'Reload'],
      ['Ctrl+F', 'Find in page'],
      ['Ctrl+wheel, Ctrl+ + / - / 0', 'Zoom in / out / reset'],
      ['Ctrl+P', 'Print (or save as PDF)'],
      ['Alt+← / →', 'Back / forward'],
      ['Ctrl+O', 'Open a file'],
      ['F11', 'Full screen'],
      ['q, Ctrl+W', 'Close'],
      ['?', 'This help'],
    ],
  };

  /* ------------------------------------------------------------ rendering */

  let highlighted = 0;
  let mathRendered = 0;

  function highlight(scope) {
    const hljs = window.hljs;
    if (!hljs) return;
    hljs.configure({ ignoreUnescapedHTML: true, throwUnescapedHTML: false });
    for (const el of scope.querySelectorAll('pre > code[class*="language-"]:not(.nohighlight)')) {
      if (el.dataset.highlighted) continue;
      const m = /(?:^|\s)language-(\S+)/.exec(el.className);
      if (!m || !hljs.getLanguage(m[1])) continue;
      try {
        hljs.highlightElement(el);
        highlighted++;
      } catch (_) { /* leave it plain */ }
    }
  }

  function renderMath(scope) {
    const katex = window.katex;
    if (!katex) return;
    for (const el of scope.querySelectorAll('[data-math-style]')) {
      const display = el.dataset.mathStyle === 'display';
      const tex = el.textContent.trim();
      let target = el;
      if (el.tagName === 'CODE') {
        // ```math blocks and $`…`$ spans arrive as <code>; render outside of it.
        target = document.createElement(display ? 'div' : 'span');
        const pre = el.parentElement && el.parentElement.tagName === 'PRE' ? el.parentElement : null;
        (pre || el).replaceWith(target);
      }
      try {
        katex.render(tex, target, { displayMode: display, throwOnError: false, strict: 'ignore', trust: false });
        target.classList.add('mdv-math');
        target.removeAttribute('data-math-style');
        mathRendered++;
      } catch (_) {
        target.textContent = tex;
      }
    }
  }

  function copyText(text) {
    const legacy = () => {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.cssText = 'position:fixed;top:0;left:0;opacity:0';
      document.body.appendChild(ta);
      ta.select();
      try { document.execCommand('copy'); } catch (_) { /* nothing else to try */ }
      ta.remove();
    };
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text).catch(legacy);
    }
    legacy();
    return Promise.resolve();
  }

  function addCodeTools(scope) {
    for (const pre of scope.querySelectorAll('pre')) {
      if (pre.parentElement && pre.parentElement.classList.contains('mdv-code')) continue;
      const wrap = document.createElement('div');
      wrap.className = 'mdv-code';
      pre.replaceWith(wrap);
      wrap.appendChild(pre);
      const tools = document.createElement('div');
      tools.className = 'mdv-code-tools';
      if (pre.dataset.lang) {
        const label = document.createElement('span');
        label.className = 'mdv-code-lang';
        label.textContent = pre.dataset.lang;
        tools.appendChild(label);
      }
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'mdv-copy';
      btn.title = L.copy;
      btn.setAttribute('aria-label', L.copy);
      btn.addEventListener('click', () => {
        copyText(pre.textContent.replace(/\n$/, '')).then(() => {
          btn.classList.add('copied');
          btn.title = L.copied;
          setTimeout(() => { btn.classList.remove('copied'); btn.title = L.copy; }, 1300);
        });
      });
      tools.appendChild(btn);
      wrap.appendChild(tools);
    }
  }

  function enhance(scope) {
    highlight(scope);
    renderMath(scope);
    if (mode !== 'print') addCodeTools(scope);
  }

  /* ------------------------------------------------------------- overlays */

  let toastEl = null;
  let toastTimer = 0;
  function toast(text) {
    if (!toastEl) {
      toastEl = document.createElement('div');
      toastEl.className = 'mdv-toast';
      toastEl.setAttribute('role', 'status');
      document.body.appendChild(toastEl);
    }
    toastEl.textContent = text;
    // Restart the transition when toasts come in quick succession.
    toastEl.classList.remove('show');
    void toastEl.offsetWidth;
    toastEl.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove('show'), 1400);
  }

  let helpEl = null;
  function toggleHelp() {
    if (helpEl) { helpEl.remove(); helpEl = null; return; }
    helpEl = document.createElement('div');
    helpEl.className = 'mdv-help';
    const card = document.createElement('div');
    card.className = 'mdv-help-card';
    const h = document.createElement('h2');
    h.textContent = L.help;
    card.appendChild(h);
    const table = document.createElement('table');
    for (const [key, what] of L.keys) {
      const tr = table.insertRow();
      const k = document.createElement('kbd');
      k.textContent = key;
      tr.insertCell().appendChild(k);
      tr.insertCell().textContent = what;
    }
    card.appendChild(table);
    helpEl.appendChild(card);
    helpEl.addEventListener('click', (e) => { if (e.target === helpEl) toggleHelp(); });
    document.body.appendChild(helpEl);
  }

  /* ---------------------------------------------------------------- theme */

  const darkQuery = matchMedia('(prefers-color-scheme: dark)');
  const THEMES = ['light', 'dark', 'blue', 'auto'];

  function effective(pref) {
    return pref === 'auto' ? (darkQuery.matches ? 'dark' : 'light') : pref;
  }

  function setTheme(pref, announce) {
    root.dataset.themePref = pref;
    root.dataset.theme = effective(pref);
    send('theme', pref, root.dataset.theme);
    if (announce) toast(`${L.theme}: ${L[pref] || pref}`);
  }

  function cycleTheme(step) {
    const i = THEMES.indexOf(root.dataset.themePref || 'auto');
    setTheme(THEMES[(i + step + THEMES.length) % THEMES.length], true);
  }

  darkQuery.addEventListener('change', () => {
    if (root.dataset.themePref === 'auto') setTheme('auto', false);
  });

  function toggleWide() {
    const on = root.classList.toggle('wide');
    send('wide', on ? '1' : '0');
    toast(on ? L.wide : L.narrow);
  }

  /* Printing from the viewer or an exported page (Ctrl+P) uses the light
   * theme: dark pages waste ink, and without "background graphics" they would
   * print light text on white paper. mdv-pdf keeps the theme it was given. */
  if (mode !== 'print') {
    let screenTheme = null;
    window.addEventListener('beforeprint', () => {
      screenTheme = root.dataset.theme;
      root.dataset.theme = 'light';
    });
    window.addEventListener('afterprint', () => {
      if (screenTheme) root.dataset.theme = screenTheme;
      screenTheme = null;
    });
  }

  /* --------------------------------------------------------------- reload */

  let reloadSeq = 0;

  /** Re-render from disk, keeping the scroll position (and open <details>). */
  async function reload(hard) {
    if (hard) { location.reload(); return; }
    const seq = ++reloadSeq;
    let html;
    try {
      const res = await fetch(location.href.split('#')[0], { cache: 'no-store' });
      if (!res.ok) return; // e.g. the file is briefly missing while an editor saves it
      html = await res.text();
    } catch (_) {
      location.reload(); // fetch is not available for this page: reload it whole
      return;
    }
    if (seq !== reloadSeq) return;
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const next = doc.getElementById('mdv-content');
    if (!next) return;
    if ((doc.documentElement.dataset.assets || '') !== (root.dataset.assets || '')) {
      location.reload(); // needs scripts this page does not have
      return;
    }
    const cur = content();
    const open = Array.from(cur.querySelectorAll('details'), (d) => d.open);
    const x = window.scrollX;
    const y = window.scrollY;
    const fresh = document.adoptNode(next);
    fresh.querySelectorAll('details').forEach((d, i) => { if (i < open.length) d.open = open[i]; });
    enhance(fresh);
    cur.replaceWith(fresh);
    if (doc.title) document.title = doc.title;
    const lang = doc.documentElement.getAttribute('lang');
    if (lang) root.setAttribute('lang', lang); else root.removeAttribute('lang');
    window.scrollTo(x, y);
    send('reloaded', stats());
  }

  /* ---------------------------------------------------------------- input */

  const DOC_RE = /\.(md|markdown|mdown|mkdn?|mdwn|mdtxt|mdtext|rmd|qmd)$/i;

  function sameSite(url) {
    return url.protocol === location.protocol && url.host === location.host;
  }

  function onLinkClick(e) {
    if (e.defaultPrevented || (e.button !== 0 && e.button !== 1)) return;
    const a = e.target instanceof Element ? e.target.closest('a[href]') : null;
    if (!a) return;
    const raw = a.getAttribute('href') || '';
    if (raw.startsWith('#')) return; // in-page anchor
    let url;
    try { url = new URL(a.href, location.href); } catch (_) { e.preventDefault(); return; }
    const newWindow = e.button === 1 || e.ctrlKey || e.shiftKey || e.metaKey || a.target === '_blank';
    if (sameSite(url)) {
      let path = url.pathname;
      try { path = decodeURIComponent(path); } catch (_) { /* keep raw */ }
      const isDoc = DOC_RE.test(path) || path.endsWith('/');
      const samePage = url.pathname === location.pathname;
      if (samePage && !newWindow) return; // just a fragment change
      if (isDoc && !newWindow) return; // navigate in this window
      e.preventDefault();
      send('open', url.href, isDoc ? 'window' : 'file');
      return;
    }
    e.preventDefault();
    send('open', url.href, 'external');
  }

  function scrollStep() {
    return Math.round((parseFloat(getComputedStyle(document.body).fontSize) || 15) * 3.2);
  }

  function onKey(e) {
    if (e.defaultPrevented || e.isComposing) return;
    const t = e.target;
    if (t instanceof Element && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;
    if (helpEl && (e.key === 'Escape' || e.key === '?')) { toggleHelp(); e.preventDefault(); return; }
    const k = e.key;
    if (e.ctrlKey || e.metaKey) {
      if (e.altKey) return;
      switch (k.toLowerCase()) {
        case 'w': send('close'); break;
        case 'o': send('open-dialog'); break;
        case 'r': reload(e.shiftKey); break;
        default: return;
      }
      e.preventDefault();
      return;
    }
    if (e.altKey) return;
    switch (k) {
      case 'j': window.scrollBy({ top: scrollStep(), behavior: 'smooth' }); break;
      case 'k': window.scrollBy({ top: -scrollStep(), behavior: 'smooth' }); break;
      case 'd': window.scrollBy({ top: window.innerHeight / 2, behavior: 'smooth' }); break;
      case 'u': window.scrollBy({ top: -window.innerHeight / 2, behavior: 'smooth' }); break;
      case 'g': window.scrollTo({ top: 0, behavior: 'smooth' }); break;
      case 'G': window.scrollTo({ top: root.scrollHeight, behavior: 'smooth' }); break;
      case 't': cycleTheme(1); break;
      case 'T': cycleTheme(-1); break;
      case 'w': toggleWide(); break;
      case 'r': reload(false); break;
      case 'F5': reload(e.shiftKey); break;
      case 'q': send('close'); break;
      case 'F11': send('fullscreen'); break;
      case '?': toggleHelp(); break;
      default: return;
    }
    e.preventDefault();
  }

  /* ---------------------------------------------------------------- ready */

  async function settled() {
    if (mode === 'print') {
      document.querySelectorAll('details').forEach((d) => { d.open = true; });
      document.querySelectorAll('img[loading="lazy"]').forEach((img) => { img.loading = 'eager'; });
    }
    // Lay the page out now so every font it uses is requested (a hidden
    // window, as mdv-pdf uses, may not have done so yet), then wait for them.
    void root.offsetHeight;
    try { await document.fonts.ready; } catch (_) { /* ignore */ }
    const pending = Array.from(document.images).filter((img) => !img.complete);
    const loads = pending.map((img) => new Promise((resolve) => {
      img.addEventListener('load', resolve, { once: true });
      img.addEventListener('error', resolve, { once: true });
    }));
    await Promise.race([Promise.all(loads), new Promise((r) => setTimeout(r, 15000))]);
  }

  function stats() {
    const c = content();
    const images = Array.from(document.images);
    return JSON.stringify({
      chars: c ? c.textContent.length : 0,
      images: images.length,
      brokenImages: images.filter((i) => i.complete && i.naturalWidth === 0).length,
      highlighted,
      math: mathRendered,
      theme: root.dataset.theme,
      scrollHeight: root.scrollHeight,
    });
  }

  /* ----------------------------------------------------------------- init */

  enhance(content());

  if (interactive) {
    document.addEventListener('keydown', onKey);
    document.addEventListener('click', onLinkClick);
    document.addEventListener('auxclick', (e) => { if (e.button === 1) onLinkClick(e); });
  }

  window.mdv = Object.freeze({ reload, setTheme, toast });

  if (mode !== 'export') {
    settled().then(() => send('ready', stats()));
  }
})();
