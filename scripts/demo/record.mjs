// Records the README / LinkedIn demo media from the real popup UI.
//
//   node scripts/demo/record.mjs              screenshots, video, chapter clips and og.png
//   node scripts/demo/record.mjs --shots      screenshots only
//   node scripts/demo/record.mjs --video      video only
//   node scripts/demo/record.mjs --clips      landing-page chapter clips and the link-preview image only
//
// Starts a Vite dev server for scripts/demo/ (the real src/ app plus a mocked Tauri IPC), drives a
// throwaway headless Chrome over the DevTools protocol, and writes PNGs, an MP4 and a GIF to
// docs/media/. Needs Chrome and ffmpeg; nothing else is installed and the Hikae app is never run.
// Env: CHROME_PATH (default: the standard Chrome install), DEMO_PROFILE_DIR (where the throwaway
// Chrome profile goes; default: a temp folder), DEMO_KEEP_FRAMES=1 keeps the video frames.
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createServer } from 'vite';
import { FAVICONS, IMAGES } from './data.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '../..');
const OUT = path.join(HERE, '.out');
const MEDIA = path.join(ROOT, 'docs', 'media');
const CHROME = process.env.CHROME_PATH || 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const argv = new Set(process.argv.slice(2));
const only = ['--shots', '--video', '--clips'].filter((f) => argv.has(f));
const wantShots = only.length === 0 || argv.has('--shots');
const wantVideo = only.length === 0 || argv.has('--video');
const wantClips = only.length === 0 || argv.has('--clips');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log('[demo]', ...a);

// ---------------------------------------------------------------- CDP

class Cdp {
  constructor(url) {
    this.url = url;
    this.seq = 0;
    this.pending = new Map();
    this.handlers = new Map();
  }
  async open() {
    this.ws = new WebSocket(this.url);
    await new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve, { once: true });
      this.ws.addEventListener('error', () => reject(new Error(`CDP connect failed: ${this.url}`)), { once: true });
    });
    this.ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(typeof ev.data === 'string' ? ev.data : ev.data.toString());
      if (msg.id) {
        const p = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (!p) return;
        if (msg.error) p.reject(new Error(`${p.method}: ${msg.error.message}`));
        else p.resolve(msg.result);
      } else {
        for (const h of this.handlers.get(msg.method) ?? []) h(msg.params);
      }
    });
    return this;
  }
  send(method, params = {}) {
    const id = ++this.seq;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject, method }));
  }
  on(method, fn) {
    if (!this.handlers.has(method)) this.handlers.set(method, []);
    this.handlers.get(method).push(fn);
    return () => this.handlers.set(method, this.handlers.get(method).filter((h) => h !== fn));
  }
  once(method) {
    return new Promise((resolve) => {
      const off = this.on(method, (p) => {
        off();
        resolve(p);
      });
    });
  }
  close() {
    this.ws.close();
  }
}

async function launchChrome() {
  const profile = fs.mkdtempSync(path.join(process.env.DEMO_PROFILE_DIR || os.tmpdir(), 'hikae-demo-chrome-'));
  const proc = spawn(
    CHROME,
    [
      '--headless=new',
      '--remote-debugging-port=0',
      `--user-data-dir=${profile}`,
      '--no-first-run',
      '--no-default-browser-check',
      '--disable-extensions',
      '--disable-background-networking',
      '--disable-component-update',
      '--disable-sync',
      '--disable-features=Translate,MediaRouter,OptimizationHints',
      '--mute-audio',
      '--force-color-profile=srgb',
      '--remote-allow-origins=http://127.0.0.1',
      'about:blank',
    ],
    { stdio: 'ignore' },
  );
  const portFile = path.join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 200 && !fs.existsSync(portFile); i++) await sleep(50);
  const [port, browserPath] = fs.readFileSync(portFile, 'utf8').trim().split(/\r?\n/);
  let page;
  for (let i = 0; i < 50 && !page; i++) {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    page = list.find((t) => t.type === 'page');
    if (!page) await sleep(100);
  }
  const cdp = await new Cdp(page.webSocketDebuggerUrl).open();
  const close = async () => {
    try {
      const browser = await new Cdp(`ws://127.0.0.1:${port}${browserPath}`).open();
      await Promise.race([browser.send('Browser.close'), sleep(3000)]);
    } catch {
      // already gone
    }
    cdp.close();
    for (let i = 0; i < 60 && proc.exitCode === null; i++) await sleep(100);
    if (proc.exitCode === null) proc.kill();
    for (let i = 0; i < 20; i++) {
      try {
        fs.rmSync(profile, { recursive: true, force: true });
        break;
      } catch {
        await sleep(250); // Chrome's children can hold files for a moment after exit
      }
    }
  };
  return { cdp, close };
}

// ---------------------------------------------------------------- page helpers

function pageApi(cdp) {
  const problems = [];
  cdp.on('Runtime.exceptionThrown', (p) =>
    problems.push(`exception: ${p.exceptionDetails.exception?.description ?? p.exceptionDetails.text}`),
  );
  cdp.on('Runtime.consoleAPICalled', (p) => {
    if (p.type === 'error' || p.type === 'warning') {
      problems.push(`console.${p.type}: ${p.args.map((a) => a.value ?? a.description ?? '').join(' ')}`);
    }
  });
  cdp.on('Log.entryAdded', ({ entry }) => {
    if (entry.level === 'error' && !entry.url?.includes('favicon.ico')) problems.push(`log: ${entry.text} ${entry.url ?? ''}`);
  });

  // Images and favicons: the app asks for http://img.localhost/<kind>/<id>, served here.
  cdp.on('Fetch.requestPaused', async ({ requestId, request }) => {
    const m = /^http:\/\/img\.localhost\/(thumb|full|favicon)\/(\d+)/.exec(request.url);
    let file;
    let type;
    if (m && m[1] === 'favicon' && FAVICONS[m[2]]) {
      file = path.join(HERE, 'icons', FAVICONS[m[2]]);
      type = 'image/svg+xml';
    } else if (m && IMAGES[m[2]]) {
      file = path.join(OUT, `${IMAGES[m[2]]}.png`);
      type = 'image/png';
    }
    if (!file || !fs.existsSync(file)) {
      problems.push(`no demo asset for ${request.url}`);
      await cdp.send('Fetch.fulfillRequest', { requestId, responseCode: 404, body: '' });
      return;
    }
    await cdp.send('Fetch.fulfillRequest', {
      requestId,
      responseCode: 200,
      responseHeaders: [
        { name: 'Content-Type', value: type },
        { name: 'Cache-Control', value: 'max-age=3600' },
      ],
      body: fs.readFileSync(file).toString('base64'),
    });
  });

  let lock = Promise.resolve();
  const api = {
    problems,
    /** Real ms per ms of page animation time (see recordVideo). */
    timeScale: 1,
    wait: (ms) => sleep(ms * api.timeScale),
    /**
     * Runs CDP calls one at a time. While Page.captureScreenshot is in flight, mouse coordinates
     * are mapped at the wrong scale, so video frames and mouse events never overlap.
     */
    exclusive(fn) {
      const run = lock.then(fn);
      lock = run.catch(() => {});
      return run;
    },
    async setup() {
      await cdp.send('Page.enable');
      await cdp.send('Runtime.enable');
      await cdp.send('Log.enable');
      await cdp.send('Fetch.enable', { patterns: [{ urlPattern: 'http://img.localhost/*' }] });
      await cdp.send('Emulation.setFocusEmulationEnabled', { enabled: true });
    },
    async viewport(width, height, deviceScaleFactor = 2) {
      await cdp.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
    },
    async goto(url) {
      const loaded = cdp.once('Page.loadEventFired');
      await cdp.send('Page.navigate', { url });
      await loaded;
    },
    async eval(expression) {
      const r = await cdp.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (r.exceptionDetails) throw new Error(`eval failed: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}\n${expression}`);
      return r.result.value;
    },
    /** Evaluates `expr` with `w` (the app window) and `d` (its document) in scope. */
    app(expr) {
      return api.eval(`(() => { const w = stage.frame.contentWindow; const d = w.document; return (${expr}); })()`);
    },
    async waitFor(expr, what, timeout = 10_000) {
      const end = Date.now() + timeout;
      while (Date.now() < end) {
        try {
          if (await api.app(`!!(${expr})`)) return;
        } catch {
          // frame not ready yet
        }
        await sleep(50);
      }
      throw new Error(`timed out waiting for ${what}`);
    },
    async shot(file) {
      const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
      fs.writeFileSync(file, Buffer.from(data, 'base64'));
      log('wrote', path.relative(ROOT, file), `${Math.round(fs.statSync(file).size / 1024)} KB`);
    },
    async key(key, modifiers = 0) {
      const map = {
        ArrowDown: [40, 'ArrowDown'],
        ArrowUp: [38, 'ArrowUp'],
        Escape: [27, 'Escape'],
        Enter: [13, 'Enter'],
        ' ': [32, 'Space'],
        t: [84, 'KeyT'],
        b: [66, 'KeyB'],
      };
      const [vk, code] = map[key];
      // With Ctrl (modifiers 2) a letter is a shortcut, not typed text.
      const text = key.length === 1 && !(modifiers & 2) ? key : undefined;
      await cdp.send('Input.dispatchKeyEvent', {
        type: text ? 'keyDown' : 'rawKeyDown',
        key,
        code,
        windowsVirtualKeyCode: vk,
        text,
        unmodifiedText: text,
        modifiers,
      });
      await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: vk, modifiers });
    },
    /** Types at a human pace (about 8 characters a second, slightly uneven). */
    async type(text, cps = 8) {
      const rhythm = [0.9, 1.15, 0.85, 1.05, 1.2, 0.8, 1.0, 1.1];
      let i = 0;
      for (const ch of text) {
        const upper = ch.toUpperCase();
        const isLetter = /[A-Z]/.test(upper);
        const isDigit = /[0-9]/.test(ch);
        const vk = isLetter || isDigit ? upper.charCodeAt(0) : ch === '-' ? 189 : ch === ' ' ? 32 : 0;
        const code = isLetter ? `Key${upper}` : isDigit ? `Digit${ch}` : ch === '-' ? 'Minus' : ch === ' ' ? 'Space' : '';
        await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, code, windowsVirtualKeyCode: vk, text: ch, unmodifiedText: ch });
        await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key: ch, code, windowsVirtualKeyCode: vk });
        await api.wait((1000 / cps) * rhythm[i++ % rhythm.length]);
      }
    },
    /** Page coordinates of the centre of `selector` inside the app (or of `rect` fractions of it). */
    async center(selector, fx = 0.5, fy = 0.5) {
      return api.eval(`(() => {
        const el = stage.frame.contentDocument.querySelector(${JSON.stringify(selector)});
        if (!el) throw new Error('not found: ' + ${JSON.stringify(selector)});
        const r = el.getBoundingClientRect();
        const o = stage.offset();
        return { x: o.x + r.left + r.width * ${fx}, y: o.y + r.top + r.height * ${fy} };
      })()`);
    },
    async mouse(type, x, y, { button = 'left', modifiers = 0 } = {}) {
      await api.exclusive(() => cdp.send('Input.dispatchMouseEvent', {
        type,
        x,
        y,
        modifiers,
        button: type === 'mouseMoved' ? 'none' : button,
        buttons: type === 'mousePressed' ? (button === 'right' ? 2 : 1) : 0,
        clickCount: type === 'mouseMoved' ? 0 : 1,
      }));
    },
    async click(x, y, opts = {}) {
      await api.mouse('mouseMoved', x, y, opts);
      await api.mouse('mousePressed', x, y, opts);
      await api.mouse('mouseReleased', x, y, opts);
    },
    /** Moves the visible pointer (video only) and then clicks for real. */
    async pointerClick(selector, opts = {}, moveMs = 650) {
      const { x, y } = await api.center(selector, opts.fx ?? 0.5, opts.fy ?? 0.5);
      await api.eval(`stage.moveCursor(${x}, ${y}, ${moveMs})`);
      await api.wait(moveMs + 120);
      await api.eval('stage.press()');
      await api.click(x, y, opts);
    },
    async focusSearch() {
      await api.app(`(w.focus(), d.querySelector('.search-input')?.focus(), true)`);
    },
    /** Loads the stage and waits until the list, icons and thumbnails have painted. */
    async openStage(stageUrl, { width, height, label = 'popup' }) {
      await api.viewport(width, height, 2);
      await api.goto(stageUrl);
      if (label === 'popup') {
        await api.waitFor(`d.querySelectorAll('[role=option]').length >= 6`, 'the history list');
        await api.waitFor(`d.querySelectorAll('.strip-chip').length >= 6`, 'the shelf and boards');
      } else {
        await api.waitFor(`d.body.innerText.includes('Secrets')`, 'the settings page');
      }
      await api.waitFor(`[...d.images].every((i) => i.complete && i.naturalWidth > 0)`, 'images');
      await api.app(`d.fonts.ready.then(() => true)`);
      await api.focusSearch();
    },
    async assertClean(context) {
      const appErrors = await api.app(`w.__demo?.errors ?? []`).catch(() => []);
      const text = await api.app(`d.body.innerText`).catch(() => '');
      const bad = [...problems, ...appErrors];
      if (/\bundefined\b|\bNaN\b|\[object Object\]/.test(text)) bad.push(`suspicious text in the UI: ${text.slice(0, 200)}`);
      if (bad.length) throw new Error(`${context}:\n  ${bad.join('\n  ')}`);
    },
  };
  return api;
}

// ---------------------------------------------------------------- demo screenshots (the images inside Hikae)

/** Splits rendered page text into OCR-like word boxes, in image pixels. */
const WORDS_JS = `(() => {
  const words = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.parentElement.closest('title, style, script')) continue;
    for (const m of n.data.matchAll(/\\S+/g)) {
      const r = document.createRange();
      r.setStart(n, m.index);
      r.setEnd(n, m.index + m[0].length);
      const b = r.getBoundingClientRect();
      if (b.width < 1) continue;
      words.push({ t: m[0], x: Math.round(b.left), y: Math.round(b.top), w: Math.round(b.width), h: Math.round(b.height) });
    }
  }
  return words;
})()`;

/** Groups words into lines the way OCR reads them: same baseline, left to right. */
function ocrLines(words) {
  const lines = [];
  let cur = null;
  for (const w of words) {
    const cy = w.y + w.h / 2;
    if (cur && Math.abs(cy - cur.cy) < w.h * 0.5 && w.x >= cur.right - 2) {
      cur.words.push(w);
      cur.right = w.x + w.w;
    } else {
      cur = { cy, right: w.x + w.w, words: [w] };
      lines.push(cur);
    }
  }
  return lines.map((l) => l.words.map((w) => w.t).join(' ')).join('\n');
}

async function renderAssets(page, base) {
  const assets = {};
  for (const name of new Set(Object.values(IMAGES))) {
    await page.viewport(1400, 900, 1);
    await page.goto(`${base}scripts/demo/pages/${name}.html`);
    const size = await page.eval(`({ w: document.body.offsetWidth, h: document.body.offsetHeight })`);
    await page.viewport(size.w, size.h, 1);
    await page.eval(`document.fonts.ready.then(() => true)`);
    const words = await page.eval(WORDS_JS);
    const file = path.join(OUT, `${name}.png`);
    await page.shot(file);
    assets[name] = { width: size.w, height: size.h, bytes: fs.statSync(file).size, words, ocrText: ocrLines(words) };
  }
  return assets;
}

// ---------------------------------------------------------------- screenshots

const SHOT_STAGE = { width: 800, height: 580 };

async function takeShots(page, base) {
  const stageUrl = (q = '') => `${base}scripts/demo/stage.html${q}`;
  const fresh = async (q, size = SHOT_STAGE, label) => {
    await page.openStage(stageUrl(q), { ...size, label });
    await page.eval('stage.show()');
    await sleep(400);
  };

  // 01: the shelf, boards and smart cards.
  await fresh();
  await page.assertClean('01');
  await page.shot(path.join(MEDIA, '01-popup-overview.png'));

  // 02: search by the text inside a screenshot, then open it with the words boxed.
  await fresh();
  await page.type('INV-2041', 30);
  await page.waitFor(`d.querySelectorAll('[role=option]').length === 2`, 'two search results');
  await page.key('ArrowDown');
  await page.key(' ');
  await page.waitFor(`d.querySelectorAll('.viewer-hit').length >= 1`, 'hit boxes in the viewer');
  await page.waitFor(`d.querySelector('.viewer-image')?.complete`, 'the full image');
  // The T text panel is left out: it renders about 120 px wide (see scripts/demo/README.md).
  await sleep(600);
  await page.assertClean('02');
  await page.shot(path.join(MEDIA, '02-search-screenshot-text.png'));

  // 03: a masked secret: 🔒 label and "deletes in N min".
  await fresh();
  await page.key('ArrowDown');
  await page.key('ArrowDown');
  await page.waitFor(`d.querySelector('[aria-selected=true] .secret-expiry')`, 'the selected secret');
  await sleep(200);
  await page.assertClean('03');
  await page.shot(path.join(MEDIA, '03-secret-masked.png'));

  // 04: Ctrl+click three items: order badges and the selection bar.
  await fresh();
  for (const id of [4, 1, 6]) await page.click(...Object.values(await page.center(`#item-${id}`, 0.55)), { modifiers: 2 });
  await page.waitFor(`d.querySelector('.selection-bar')`, 'the selection bar');
  await page.mouse('mouseMoved', 790, 570);
  await sleep(300);
  await page.assertClean('04');
  await page.shot(path.join(MEDIA, '04-paste-queue.png'));

  // 05: link preview: "Cleaned 3 trackers · Show original".
  await fresh();
  await page.key(' ');
  await page.waitFor(`d.querySelector('.preview-cleaned')`, 'the cleaned-link note');
  await page.waitFor(`[...d.images].every((i) => i.complete && i.naturalWidth > 0)`, 'the preview favicon');
  await sleep(250);
  await page.assertClean('05');
  await page.shot(path.join(MEDIA, '05-clean-link.png'));

  // 06: right-click › Paste as.
  await fresh();
  const row = await page.center('#item-1', 0.3);
  await page.click(row.x, row.y, { button: 'right' });
  await page.waitFor(`d.querySelector('.ctx-menu')`, 'the context menu');
  const pasteAs = await page.eval(`(() => {
    const li = [...stage.frame.contentDocument.querySelectorAll('.ctx-item')].find((e) => e.textContent.startsWith('Paste as'));
    const r = li.getBoundingClientRect(); const o = stage.offset();
    return { x: o.x + r.left + 40, y: o.y + r.top + r.height / 2 };
  })()`);
  await page.mouse('mouseMoved', pasteAs.x, pasteAs.y);
  await page.waitFor(`d.querySelectorAll('.ctx-menu').length === 2`, 'the Paste as submenu');
  await sleep(250);
  await page.assertClean('06');
  await page.shot(path.join(MEDIA, '06-paste-as-menu.png'));

  // 07: Settings › Privacy.
  await fresh('?window=settings&hash=privacy', { width: 820, height: 600 }, 'settings');
  // Scroll to the Secrets and Links groups (the ignored-apps list is first).
  await page.app(`(() => {
    const h = [...d.querySelectorAll('h2, h3, legend')].find((e) => e.textContent.trim() === 'Pause recording');
    h?.scrollIntoView({ block: 'start' });
    return true;
  })()`);
  await sleep(300);
  await page.assertClean('07');
  await page.shot(path.join(MEDIA, '07-settings-privacy.png'));
}

// ---------------------------------------------------------------- video

const VIDEO_STAGE = { width: 880, height: 620 };
/**
 * Slow motion: CSS animations and transitions run this many times slower and the script waits
 * this many times longer, then frame times are divided by it. A full-size screenshot takes
 * ~120 ms, so real-time capture would give ~8 fps; slowed 4× it gives ~30 fps of video time.
 */
const DILATION = 4;

/**
 * Records the stage while `script` runs: back-to-back screenshots, each stamped with the time it
 * was asked for (headless Page.startScreencast only delivers CSS-size frames, which would lose
 * deviceScaleFactor 2). CSS animations run DILATION× slower and the page helpers wait DILATION×
 * longer, so frame times are divided by DILATION when encoding. `before` runs after the stage
 * loads and before the first counted frame (a clip starts with the popup already open).
 */
async function capture(page, cdp, base, name, script, { before } = {}) {
  const dir = path.join(OUT, `frames-${name}`);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });

  await page.openStage(`${base}scripts/demo/stage.html?captions=1`, { ...VIDEO_STAGE, label: 'popup' });
  await cdp.send('Animation.enable');
  await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 / DILATION });
  page.timeScale = DILATION;
  // JS timers are not slowed, so the caret would blink 4× too fast in the video; hide it.
  await page.app(`(() => {
    const s = d.createElement('style');
    s.textContent = '.search-input { caret-color: transparent; }';
    d.head.append(s);
    return true;
  })()`);
  if (before) await before();

  const frames = [];
  const writes = [];
  let recording = true;
  const loop = (async () => {
    while (recording) {
      const t = Date.now() / 1000;
      const { data } = await page.exclusive(() =>
        cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 92, optimizeForSpeed: true }),
      );
      const file = path.join(dir, `f${String(frames.length).padStart(5, '0')}.jpg`);
      frames.push({ file, t });
      writes.push(fs.promises.writeFile(file, Buffer.from(data, 'base64')));
    }
  })();
  await page.wait(300);
  const t0 = Date.now() / 1000;
  await script();
  const t1 = Date.now() / 1000;
  recording = false;
  await loop;
  await Promise.all(writes);
  await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 });
  page.timeScale = 1;
  await page.assertClean(name);
  const seconds = (t1 - t0) / DILATION;
  log(`${name}: captured ${frames.length} frames for ${seconds.toFixed(1)} s of video (${(frames.length / seconds).toFixed(1)} fps)`);
  return { frames, t0, t1, dir };
}

/** Variable-rate frames → constant 30 fps H.264. Each frame lasts until the next one arrived. */
function encode(cap, outFile, { width, crf = 20 } = {}) {
  const { frames, t0, t1, dir } = cap;
  const usable = frames.filter((f) => f.t >= t0);
  const first = frames.filter((f) => f.t < t0).at(-1);
  const list = first ? [{ ...first, t: t0 }, ...usable] : usable;
  let concat = 'ffconcat version 1.0\n';
  list.forEach((f, i) => {
    const next = i + 1 < list.length ? list[i + 1].t : t1;
    const duration = (next - f.t) / DILATION;
    concat += `file '${path.basename(f.file)}'\nduration ${Math.max(0.001, duration).toFixed(4)}\n`;
  });
  concat += `file '${path.basename(list.at(-1).file)}'\n`;
  const listFile = path.join(dir, 'frames.ffconcat');
  fs.writeFileSync(listFile, concat);

  const scale = width ? `scale=${width}:-2:flags=lanczos,` : '';
  ffmpeg([
    '-f', 'concat', '-safe', '0', '-i', listFile,
    '-vf', `fps=30,${scale}scale=in_range=full:out_range=tv,format=yuv420p`,
    '-pix_fmt', 'yuv420p', '-color_range', 'tv',
    '-c:v', 'libx264', '-preset', 'slow', '-crf', String(crf), '-tune', 'stillimage',
    '-movflags', '+faststart', '-an', outFile,
  ]);
  log('wrote', path.relative(ROOT, outFile), `${(fs.statSync(outFile).size / 1048576).toFixed(2)} MB`);
  if (process.env.DEMO_KEEP_FRAMES !== '1') fs.rmSync(dir, { recursive: true, force: true });
}

const caption = (page) => (keys, text) => page.eval(`stage.caption(${JSON.stringify(keys)}, ${JSON.stringify(text)})`);

async function recordVideo(page, cdp, base) {
  const cap = caption(page);
  const shot = await capture(page, cdp, base, 'demo', async () => {
    // Summon.
    await cap(['Win', '+', 'Alt', '+', 'V'], 'open Hikae');
    await page.wait(1100);
    await page.eval('stage.show()');
    await page.app(`w.__demo.emit('popup-shown')`);
    await page.wait(1700);

    // Arrow through the history.
    await cap(['↓'], 'move through your history');
    for (let i = 0; i < 4; i++) {
      await page.key('ArrowDown');
      await page.wait(560);
    }
    await page.wait(500);

    // Search finds the invoice by the text inside the screenshot.
    await cap(null, 'type to search, even the text inside screenshots');
    await page.wait(500);
    await page.type('INV-2041');
    await page.wait(1500);

    // Open it in the viewer.
    await cap(['↓', 'then', 'Space'], 'open the screenshot, matches boxed');
    await page.wait(500);
    await page.key('ArrowDown');
    await page.wait(600);
    await page.key(' ');
    await page.waitFor(`d.querySelectorAll('.viewer-hit').length >= 1`, 'hit boxes');
    await page.wait(3600);

    // Back to the list.
    await cap(['Esc'], 'back');
    await page.key('Escape');
    await page.wait(900);
    await page.key('Escape');
    await page.wait(900);

    // Pick three items for the paste queue.
    await cap(['Ctrl', '+', 'click'], 'pick items to paste together');
    await page.eval('stage.cursor(true)');
    await page.wait(300);
    for (const id of [4, 1, 6]) {
      await page.pointerClick(`#item-${id}`, { fx: 0.55, modifiers: 2 });
      await page.wait(650);
    }
    await cap(['Enter'], 'pastes all · Ctrl+Enter pastes one by one');
    await page.wait(2900);
    await cap(['Esc'], 'clear');
    await page.key('Escape');
    await page.eval(`stage.moveCursor(${VIDEO_STAGE.width - 60}, ${VIDEO_STAGE.height - 30}, 500)`);
    await page.wait(900);

    // Link preview with trackers removed.
    await cap(['↑'], null);
    for (let i = 0; i < 4; i++) {
      await page.key('ArrowUp');
      await page.wait(260);
    }
    await page.wait(300);
    await cap(['Space'], 'preview: tracking removed from links');
    await page.key(' ');
    await page.wait(2000);
    await page.pointerClick('.preview-cleaned-toggle');
    await cap(null, 'the original is kept, one click away');
    await page.wait(2600);
    await page.eval('stage.cursor(false)');
    await cap(['Space'], 'close');
    await page.key(' ');
    await page.wait(1000);
    await cap(null, null);
    await page.eval('stage.hide()');
    await page.wait(900);
  });

  const mp4 = path.join(MEDIA, 'hikae-demo.mp4');
  encode(shot, mp4);

  const gif = path.join(MEDIA, 'hikae-demo.gif');
  for (const fps of [15, 12, 10]) {
    ffmpeg([
      '-i', mp4,
      '-vf',
      `fps=${fps},scale=720:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=256:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle`,
      '-loop', '0', gif,
    ]);
    const mb = fs.statSync(gif).size / 1048576;
    log('wrote', path.relative(ROOT, gif), `${mb.toFixed(2)} MB at ${fps} fps`);
    if (mb <= 8) break;
  }
}

// ---------------------------------------------------------------- chapter clips (landing page)

/** Each clip starts with the popup open and shows one chapter's headline feature in 5–8 s. */
const CLIPS = {
  async find(page) {
    const cap = caption(page);
    await cap(null, 'type to search, even the text inside screenshots');
    await page.wait(400);
    await page.type('INV-2041');
    await page.wait(1200);
    await cap(['↓', 'then', 'Space'], 'open it, the matches are boxed');
    await page.key('ArrowDown');
    await page.wait(500);
    await page.key(' ');
    await page.waitFor(`d.querySelectorAll('.viewer-hit').length >= 1`, 'hit boxes');
    await page.wait(2600);
  },
  async keep(page) {
    const cap = caption(page);
    await page.key('ArrowDown');
    await page.wait(500);
    await cap(['Ctrl', '+', 'B'], 'file it into a board');
    await page.key('b', 2);
    await page.waitFor(`d.querySelector('.picker-input, .picker input')`, 'the board picker');
    await page.wait(600);
    await page.type('Work');
    await page.wait(500);
    await page.key('Enter');
    await page.waitFor(`!d.querySelector('.picker-input, .picker input')`, 'the picker to close');
    await page.wait(500);
    await cap(null, 'boards keep it forever');
    await page.eval('stage.cursor(true)');
    const chip = await page.app(`(() => {
      const c = [...d.querySelectorAll('.strip-chip')].find((e) => e.textContent.startsWith('Work'));
      c.id = 'chip-work';
      return true;
    })()`);
    if (!chip) throw new Error('no Work board chip');
    await page.pointerClick('#chip-work');
    await page.waitFor(`d.querySelector('#chip-work[aria-pressed=true]')`, 'the Work board');
    await page.wait(2200);
    await page.eval('stage.cursor(false)');
  },
  async paste(page) {
    const cap = caption(page);
    await cap(['Ctrl', '+', 'click'], 'pick items to paste together');
    await page.eval('stage.cursor(true)');
    await page.wait(300);
    for (const id of [4, 1, 6]) {
      await page.pointerClick(`#item-${id}`, { fx: 0.55, modifiers: 2 });
      await page.wait(420);
    }
    await page.waitFor(`d.querySelector('.selection-bar')`, 'the selection bar');
    await page.wait(600);
    await page.key('Escape');
    await page.wait(400);
    await cap(['right-click'], 'paste as plain text, UPPERCASE, Markdown…');
    const row = await page.center('#item-1', 0.3);
    await page.eval(`stage.moveCursor(${row.x}, ${row.y}, 500)`);
    await page.wait(620);
    await page.click(row.x, row.y, { button: 'right' });
    await page.waitFor(`d.querySelector('.ctx-menu')`, 'the context menu');
    const pasteAs = await page.eval(`(() => {
      const li = [...stage.frame.contentDocument.querySelectorAll('.ctx-item')].find((e) => e.textContent.startsWith('Paste as'));
      const r = li.getBoundingClientRect(); const o = stage.offset();
      return { x: o.x + r.left + 40, y: o.y + r.top + r.height / 2 };
    })()`);
    await page.eval(`stage.moveCursor(${pasteAs.x}, ${pasteAs.y}, 400)`);
    await page.wait(500);
    await page.mouse('mouseMoved', pasteAs.x, pasteAs.y);
    await page.waitFor(`d.querySelectorAll('.ctx-menu').length === 2`, 'the Paste as submenu');
    await page.wait(1500);
    await page.eval('stage.cursor(false)');
  },
  async private(page) {
    const cap = caption(page);
    await cap(['↓'], 'API keys are masked and deleted after 10 minutes');
    await page.key('ArrowDown');
    await page.wait(400);
    await page.key('ArrowDown');
    await page.waitFor(`d.querySelector('[aria-selected=true] .secret-expiry')`, 'the selected secret');
    await page.wait(2000);
    await cap(['↑', 'then', 'Space'], 'tracking removed from links');
    await page.key('ArrowUp');
    await page.wait(300);
    await page.key('ArrowUp');
    await page.wait(300);
    await page.key(' ');
    await page.waitFor(`d.querySelector('.preview-cleaned')`, 'the cleaned-link note');
    await page.wait(1200);
    await page.eval('stage.cursor(true)');
    await page.pointerClick('.preview-cleaned-toggle');
    await cap(null, 'the original is kept, one click away');
    await page.wait(1800);
    await page.eval('stage.cursor(false)');
  },
};

async function recordClips(page, cdp, base) {
  for (const [name, script] of Object.entries(CLIPS)) {
    const shot = await capture(page, cdp, base, `clip-${name}`, () => script(page), {
      before: async () => {
        await page.eval('stage.show()');
        await page.app(`w.__demo.emit('popup-shown')`);
        await sleep(600);
        await page.focusSearch();
      },
    });
    const mp4 = path.join(MEDIA, `clip-${name}.mp4`);
    encode(shot, mp4, { width: 1280, crf: CLIP_CRF });
    const kb = fs.statSync(mp4).size / 1024;
    if (kb > 700) throw new Error(`clip-${name}.mp4 is ${Math.round(kb)} KB; the landing page allows 700 KB`);
    // The poster is a JPEG: browsers fetch posters on page load whatever `preload` says, so it
    // must stay small (the landing page allows 120 KB).
    const jpg = path.join(MEDIA, `clip-${name}.jpg`);
    ffmpeg(['-sseof', '-0.1', '-i', mp4, '-frames:v', '1', '-q:v', '5', '-update', '1', jpg]);
    const posterKb = fs.statSync(jpg).size / 1024;
    log('wrote', path.relative(ROOT, jpg), `${Math.round(posterKb)} KB`);
    if (posterKb > 120) throw new Error(`clip-${name}.jpg is ${Math.round(posterKb)} KB; the landing page allows 120 KB`);
  }
}

/** Constant-quality setting for the clips; raised if a clip goes over the page's 700 KB budget. */
const CLIP_CRF = 23;

/** The 1200×630 image link previews show (Open Graph / Twitter card). */
async function renderOg(page, base) {
  await page.viewport(1200, 630, 1);
  await page.goto(`${base}scripts/demo/pages/og.html`);
  await page.eval(`Promise.all([document.fonts.ready, ...[...document.images].map((i) => i.decode())]).then(() => true)`);
  await page.shot(path.join(MEDIA, 'og.png'));
}

function ffmpeg(args) {
  const r = spawnSync('ffmpeg', ['-y', '-hide_banner', '-loglevel', 'error', ...args], { stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`ffmpeg failed: ${args.join(' ')}`);
}

// ---------------------------------------------------------------- main

async function main() {
  fs.mkdirSync(OUT, { recursive: true });
  fs.mkdirSync(MEDIA, { recursive: true });
  const server = await createServer({ configFile: path.join(HERE, 'vite.config.mjs'), root: ROOT });
  await server.listen();
  const base = server.resolvedUrls.local[0];
  log('vite at', base);
  const chrome = await launchChrome();
  try {
    const page = pageApi(chrome.cdp);
    await page.setup();
    const assets = await renderAssets(page, base);
    await chrome.cdp.send('Page.addScriptToEvaluateOnNewDocument', {
      source: `window.__DEMO_ASSETS__ = ${JSON.stringify(assets)};`,
    });
    try {
      if (wantShots) await takeShots(page, base);
      if (wantVideo) await recordVideo(page, chrome.cdp, base);
      if (wantClips) {
        await recordClips(page, chrome.cdp, base);
        await renderOg(page, base);
      }
    } catch (err) {
      await page.shot(path.join(OUT, 'failure.png')).catch(() => {});
      if (page.problems.length) console.error('[demo] page problems:\n  ' + page.problems.join('\n  '));
      throw err;
    }
  } finally {
    await chrome.close();
    await server.close();
  }
}

export { launchChrome, pageApi, renderAssets };

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((err) => {
    console.error(err);
    process.exitCode = 1;
  });
}
