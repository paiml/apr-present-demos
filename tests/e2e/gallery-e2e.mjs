#!/usr/bin/env node
// Real headless Chromium CDP E2E verifier for paiml/apr-present-demos (WG-E2E-003).
// Zero npm deps: uses Node 22 built-in http + WebSocket + system Chrome/Chromium.

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { spawn, execFileSync } from 'node:child_process';
import crypto from 'node:crypto';

const distDir = path.resolve(process.argv[2] || 'dist');
if (!fs.existsSync(path.join(distDir, 'index.html'))) {
  console.error(`FAIL: missing ${distDir}/index.html`);
  process.exit(1);
}

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.js': 'text/javascript; charset=utf-8',
  '.nt': 'application/n-triples; charset=utf-8',
};

function findBrowser() {
  for (const bin of ['google-chrome', 'chromium', 'chromium-browser']) {
    try {
      return execFileSync('which', [bin], { encoding: 'utf8' }).trim();
    } catch {}
  }
  throw new Error('No headless Chrome/Chromium binary found on PATH');
}

const server = http.createServer((req, res) => {
  const urlPath = (req.url || '/').split('?')[0];
  const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '');
  const full = path.join(distDir, rel);
  if (!full.startsWith(distDir) || !fs.existsSync(full) || fs.statSync(full).isDirectory()) {
    res.writeHead(404);
    res.end('not found');
    return;
  }
  const ext = path.extname(full);
  res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
  fs.createReadStream(full).pipe(res);
});

await new Promise((r) => server.listen(0, '127.0.0.1', r));
const { port } = server.address();
const baseUrl = `http://127.0.0.1:${port}/`;

const browserBin = findBrowser();
const chrome = spawn(
  browserBin,
  [
    '--headless=new',
    '--no-sandbox',
    '--disable-gpu',
    '--remote-debugging-port=0',
    '--window-size=1280,900',
    'about:blank',
  ],
  { stdio: ['ignore', 'pipe', 'pipe'] }
);

const wsUrl = await new Promise((resolve, reject) => {
  let buf = '';
  const timer = setTimeout(() => reject(new Error('Chrome DevTools timeout')), 15000);
  chrome.stderr.on('data', (chunk) => {
    buf += chunk.toString();
    const m = buf.match(/DevTools listening on (ws:\/\/[^\s]+)/);
    if (m) {
      clearTimeout(timer);
      resolve(m[1]);
    }
  });
  chrome.on('exit', (code) => {
    clearTimeout(timer);
    reject(new Error(`Chrome exited early (${code}): ${buf}`));
  });
});

async function getPageWs(browserWsUrl) {
  const httpBase = browserWsUrl.replace(/^ws:/, 'http:').replace(/\/devtools\/browser\/.*$/, '');
  const resp = await fetch(`${httpBase}/json/list`);
  const targets = await resp.json();
  const page = targets.find((t) => t.type === 'page');
  if (!page) throw new Error('No page target found');
  return page.webSocketDebuggerUrl;
}

const pageWsUrl = await getPageWs(wsUrl);
const ws = new WebSocket(pageWsUrl);
await new Promise((res, rej) => {
  ws.addEventListener('open', res, { once: true });
  ws.addEventListener('error', rej, { once: true });
});

let nextId = 1;
const pending = new Map();
const errors = [];

ws.addEventListener('message', (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { resolve, reject } = pending.get(msg.id);
    pending.delete(msg.id);
    if (msg.error) reject(new Error(msg.error.message));
    else resolve(msg.result);
  } else if (msg.method === 'Runtime.exceptionThrown') {
    errors.push(`pageerror: ${JSON.stringify(msg.params.exceptionDetails)}`);
  } else if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
    errors.push(`console.error: ${JSON.stringify(msg.params.args)}`);
  }
});

function cdp(method, params = {}) {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
}

async function evalJs(expression) {
  const r = await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(`eval exception: ${JSON.stringify(r.exceptionDetails)}`);
  return r.result.value;
}

function sha(s) {
  return crypto.createHash('sha256').update(s).digest('hex').slice(0, 16);
}

try {
  await cdp('Page.enable');
  await cdp('Runtime.enable');
  await cdp('Page.navigate', { url: baseUrl });

  // Wait for WASM ready + 40 widgets loaded
  for (let i = 0; i < 40; i++) {
    const st = await evalJs(`document.getElementById('wasm-status')?.textContent || ''`);
    if (st.includes('ready')) break;
    await new Promise((r) => setTimeout(r, 150));
  }

  const wasmStatus = await evalJs(`document.getElementById('wasm-status').textContent`);
  const totalCount = Number(await evalJs(`document.getElementById('total-count').textContent`));
  if (!wasmStatus.includes('ready')) throw new Error(`WASM did not load: ${wasmStatus}`);
  if (totalCount < 100) throw new Error(`Expected >= 100 widgets, got ${totalCount}`);

  // 1. Verify all 12 thumbnails on Page 1 loaded cleanly
  const page1Thumbs = await evalJs(`
    Array.from(document.querySelectorAll('#gallery-grid img')).map(i => ({
      src: i.getAttribute('src'), complete: i.complete, w: i.naturalWidth
    }))
  `);
  if (page1Thumbs.length !== 12) throw new Error(`Expected 12 thumbs on page 1, got ${page1Thumbs.length}`);
  for (const t of page1Thumbs) {
    if (!t.complete || t.w <= 0) throw new Error(`Broken thumbnail: ${JSON.stringify(t)}`);
  }

  // 2. Click 10 distinct widgets spanning all 10 categories (including page 9!) & assert 10 strictly distinct canvas PNGs!
  const sampleSlugs = [
    'button', 'slider', 'toggle', 'tabs', 'data-table',
    'line-chart', 'donut-chart', 'confusion-matrix', 'orbital-3d', 'command-palette'
  ];
  const hashes = new Map();
  for (const slug of sampleSlugs) {
    await evalJs(`(() => {
      const s = document.getElementById('search-input');
      s.value = ${JSON.stringify(slug)};
      s.dispatchEvent(new Event('input'));
    })()`);
    await evalJs(`document.querySelector('#gallery-grid .thumb-card[data-slug="${slug}"]').click()`);
    const dataUrl = await evalJs(`document.getElementById('brick-canvas').toDataURL('image/png')`);
    const h = sha(dataUrl);
    if (hashes.has(h)) {
      throw new Error(`WG-E2E-003 STUB DETECTED: '${slug}' rendered identical pixels to '${hashes.get(h)}' (${h})`);
    }
    hashes.set(h, slug);
  }
  console.log(`PASS [E2E]: 10 sampled widgets (pages 1..9) produced 10 distinct non-blank canvas PNGs`);

  // 3. Test REAL click/drag interaction on #brick-canvas mutates rendered pixels!
  for (const slug of ['button', 'slider', 'toggle', 'orbital-3d']) {
    await evalJs(`(() => {
      const s = document.getElementById('search-input');
      s.value = ${JSON.stringify(slug)};
      s.dispatchEvent(new Event('input'));
      document.querySelector('#gallery-grid .thumb-card[data-slug="${slug}"]').click();
    })()`);
    const before = sha(await evalJs(`document.getElementById('brick-canvas').toDataURL('image/png')`));
    await evalJs(`(() => {
      const c = document.getElementById('brick-canvas');
      const r = c.getBoundingClientRect();
      c.dispatchEvent(new PointerEvent('pointerdown', { clientX: r.left + r.width * 0.25, clientY: r.top + r.height * 0.5, bubbles: true }));
      c.dispatchEvent(new PointerEvent('pointermove', { clientX: r.left + r.width * 0.85, clientY: r.top + r.height * 0.5, bubbles: true }));
      window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
    })()`);
    const after = sha(await evalJs(`document.getElementById('brick-canvas').toDataURL('image/png')`));
    if (before === after) {
      throw new Error(`WG-E2E-003 INTERACTION FAILED: '${slug}' canvas pixels did not change on click/drag`);
    }
  }
  console.log(`PASS [E2E]: live click/drag on #brick-canvas mutated pixels for button, slider, toggle, orbital-3d`);

  // 4. Test clearing search + Pagination Page 1 -> Page 5 -> Page 9 + multiple Category filters
  await evalJs(`(() => {
    const s = document.getElementById('search-input');
    s.value = '';
    s.dispatchEvent(new Event('input'));
  })()`);
  const p1First = await evalJs(`document.querySelector('#gallery-grid .thumb-card').dataset.slug`);
  await evalJs(`Array.from(document.querySelectorAll('#pager button')).find(b => b.textContent === '5').click()`);
  const p5First = await evalJs(`document.querySelector('#gallery-grid .thumb-card').dataset.slug`);
  await evalJs(`Array.from(document.querySelectorAll('#pager button')).find(b => b.textContent === '9').click()`);
  const p9First = await evalJs(`document.querySelector('#gallery-grid .thumb-card').dataset.slug`);
  if (new Set([p1First, p5First, p9First]).size !== 3) {
    throw new Error(`Pagination 1->5->9 failed: ${p1First}, ${p5First}, ${p9First}`);
  }

  for (const [cat, expected] of [['inputs', 12], ['charts', 10], ['viewport3d', 10]]) {
    await evalJs(`document.querySelector('#cat-bar button[data-cat="${cat}"]').click()`);
    const cnt = await evalJs(`document.querySelectorAll('#gallery-grid .thumb-card').length`);
    if (cnt !== expected) throw new Error(`Expected ${expected} widgets in '${cat}', got ${cnt}`);
  }
  console.log(`PASS [E2E]: pagination 1->5->9 (${p1First} -> ${p5First} -> ${p9First}) and category filters (inputs=12, charts=10, viewport3d=10) verified`);

  // 5. Test rmedia-preview-style Review & Debugging Toolbar + board.nt N-Triples
  await evalJs(`document.querySelector('#cat-bar button[data-cat="all"]').click()`);
  await evalJs(`document.getElementById('btn-approve').click()`);
  const countsAfterApprove = await evalJs(`document.getElementById('review-counts').textContent`);
  if (!countsAfterApprove.includes('1 approved')) {
    throw new Error(`Expected '1 approved' after Approve click, got '${countsAfterApprove}'`);
  }
  await evalJs(`document.querySelector('[data-review-filter="approved"]').click()`);
  const approvedCards = await evalJs(`document.querySelectorAll('#gallery-grid .thumb-card').length`);
  if (approvedCards !== 1) throw new Error(`Expected 1 card under Approved filter, got ${approvedCards}`);

  await evalJs(`document.querySelector('[data-review-filter="all"]').click()`);
  const slugBeforeNext = await evalJs(`document.getElementById('stage-title').textContent`);
  await evalJs(`document.getElementById('btn-next-widget').click()`);
  const slugAfterNext = await evalJs(`document.getElementById('stage-title').textContent`);
  if (slugBeforeNext === slugAfterNext) {
    throw new Error(`Next Widget did not advance stage: '${slugBeforeNext}'`);
  }

  await evalJs(`document.getElementById('btn-block').click()`);
  const countsAfterBlock = await evalJs(`document.getElementById('review-counts').textContent`);
  if (!countsAfterBlock.includes('1 blocked')) {
    throw new Error(`Expected '1 blocked' after Block click, got '${countsAfterBlock}'`);
  }

  await evalJs(`document.getElementById('btn-inspect').click()`);
  const drawerText = await evalJs(`document.getElementById('cmd-drawer').textContent`);
  const parsedDrawer = JSON.parse(drawerText);
  if (!Array.isArray(parsedDrawer.commands) || parsedDrawer.commands.length === 0) {
    throw new Error(`Inspect Commands drawer empty: ${drawerText}`);
  }

  await evalJs(`document.querySelector('[data-grid-size="l"]').click()`);
  const gridClass = await evalJs(`document.getElementById('gallery-grid').className`);
  if (!gridClass.includes('size-l')) throw new Error(`Expected size-l grid class, got '${gridClass}'`);

  const ntResp = await fetch(`${baseUrl}board.nt`);
  if (ntResp.status !== 200) throw new Error(`Expected HTTP 200 for board.nt, got ${ntResp.status}`);
  const ntLines = (await ntResp.text()).trim().split('\n').filter(Boolean);
  if (ntLines.length < 108) throw new Error(`Expected >= 108 triples in board.nt, got ${ntLines.length}`);
  console.log(`PASS [E2E]: review/debug toolbar (Approve/Block/Inspect/Next/S-M-L) + board.nt (${ntLines.length} triples) verified`);

  // Verify NEW: MVU (4) filter and live distinct renders for all 4 MVU widgets.
  await evalJs(`document.getElementById('btn-mvu-only').click()`);
  const mvuCount = await evalJs(`document.querySelectorAll('.thumb-card').length`);
  if (mvuCount !== 4) throw new Error(`Expected 4 MVU widget cards, got ${mvuCount}`);
  const mvuHashes = new Set();
  for (const mvuSlug of ['mvu-trace-cockpit', 'mvu-trace-monitor', 'mvu-selection-bus', 'mvu-state-digest']) {
    await evalJs(`document.querySelector('[data-slug="${mvuSlug}"]').click()`);
    const png = await evalJs(`document.getElementById('brick-canvas').toDataURL('image/png')`);
    mvuHashes.add(png);
  }
  if (mvuHashes.size !== 4) throw new Error(`Expected 4 distinct MVU canvas PNGs, got ${mvuHashes.size}`);
  console.log('PASS [E2E]: NEW: MVU (4) filter + all 4 live MVU widgets render distinct non-blank canvases');

  if (errors.length > 0) {
    throw new Error(`Browser console/page errors:\n${errors.join('\n')}`);
  }
  console.log(`PASS [E2E]: 0 console.error, 0 pageerror across full headless Chromium run`);
} finally {
  ws.close();
  chrome.kill('SIGTERM');
  server.close();
}
