// The side bar and the top bar in a narrow window and on a phone, checked in both pages of the program.
//
// What is checked: where there is room, the side bar stands beside the chat, and the chat begins where it ends; on a small
// screen it is shut when the page opens, lies over the chat, which keeps the whole width, and goes away when the user presses
// beside it, opens a chat or makes a new one; what is done with it there changes nothing about a wide window; and at every
// width the marker, the name of the model, the chip of the file type and the arrow stand one after another in their box with
// nothing over anything, the chip is there when the box has room for it, and the top bar is no wider than its place. In the
// settings the words of a row are not squeezed, and nothing is wider than its place.
//
//   node narrow-check.js        AN_PAGE=web/page.html node narrow-check.js        AN_OUT=<folder> keeps pictures
'use strict';
const path = require('path');

const PAGES = process.env.AN_PAGE
  ? [{ name: 'the page named', file: path.resolve(path.join(__dirname, '..'), process.env.AN_PAGE) }]
  : [
    { name: 'the window', file: path.join(__dirname, '..', 'frontend', 'index.html'), from: 620 },
    { name: 'the browser page', file: path.join(__dirname, '..', 'web', 'page.html') }
  ];
// The window of the program cannot be made narrower than 620.
const WIDTHS = [320, 360, 390, 480, 560, 620, 660, 720, 780, 781, 860, 1000, 1200, 1600];

const shell = process.env.AN_SHELL_BIN || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ------------------------------------------------------------------ in the page
// Before the page's own scripts: a program with two chats and a model with a long name.
function played() {
  const state = {
    rev: 1, structure_rev: 1, unchanged: false, theme: 'light',
    model: { id: 'm1', name: 'Qwen3.5-9B-Q4_K_M-of-the-long-name', kind: 'GGUF' }, models: [{ id: 'm1', name: 'Qwen3.5-9B-Q4_K_M-of-the-long-name', kind: 'GGUF' }],
    repository: { id: 'r1', name: 'Autumn Notes, the long one' }, repositories: [{ id: 'r1', name: 'Autumn Notes, the long one' }],
    chat: { id: 'c1', title: 'One chat with a title that is rather long', planning: false, planned: false },
    chats: [{ id: 'c1', title: 'One', repo: '', when: 'Today 09:04', active: true, preview: 'Hello' }, { id: 'c2', title: 'Two', repo: '', when: 'Today 09:03', active: false, preview: 'Hi' }],
    commands: [], home: false, greeting: '', overview: false,
    messages: [{ id: '1', role: 'You', body: 'Hello', reasoning: '', reasoning_ms: 0, attachments: [], tool: '', mono: false, failed: false, when: '09:04', work: [] }],
    live: '', reasoning: '', reasoning_ms: 0, reasoning_done: false, progress: { percent: 0, active: false, what: 'text' }, chapters: [], live_tools: [], mcp: { servers: [] },
    thinking: { mode: 'off', available: true, modes: ['off'] }, chatting: { highlight: true, chapters: true, paste_limit: 6000, background: 'none' },
    context: { used: '12,412', total: '65,536', ratio: 0.19 }, queue: null, generating: false, busy: false, code: true, sandbox: false, sandbox_available: true, sandbox_note: '',
    status: '', dark: false, data_dir: '/tmp/autumn-natter',
  };
  const one = (id, title) => ({ id: id, title: title, repo: '', when: '09:04', pinned: false, archived: false });
  const lists = { rev: 1, repositories: [], loose: [one('c1', 'One'), one('c2', 'Two')], archived: [], chats: [one('c1', 'One'), one('c2', 'Two')] };
  window.__posts = [];
  const answer = (where) => {
    const name = String(where).replace(/^\/?api\//, '').split('?')[0];
    if (/^(get_)?state$/.test(name)) { return state; }
    if (/lists/.test(name)) { return lists; }
    if (!/config/.test(name)) { window.__posts.push(name); }
    return { ok: true };
  };
  window.fetch = (url) => { const given = answer(url); return Promise.resolve({ ok: true, json: () => Promise.resolve(given) }); };
  window.__TAURI__ = {
    core: { invoke: (command, args) => Promise.resolve(answer(command === 'action' ? args.path : command)) },
    event: { listen: () => Promise.resolve(() => {}) }
  };
}

// The page as it stands at its width. `fresh` says that nothing was done in it yet.
async function inThePage(fresh) {
  const wrong = [], one = (q) => document.querySelector(q), nap = (ms) => new Promise((r) => setTimeout(r, ms));
  const is = (ok, words, found) => { if (!ok) { wrong.push(words + (found === undefined ? '' : ': ' + JSON.stringify(found))); } };
  const at = (q) => { const r = one(q).getBoundingClientRect(); return { left: r.left, right: r.right, width: r.width }; };
  const open = () => document.body.classList.contains('sideopen');
  const press = async (node) => { if (node) { node.click(); } await nap(420); };
  const small = innerWidth <= 780;

  const topBar = (when) => {
    const box = one('.bar .field.tagged'), marker = at('.bar .field.tagged > .svg:not(.arrow)'), arrow = at('.bar .field.tagged > .arrow');
    const name = at('#modelChoiceText'), chip = at('#kind'), bar = one('header.bar');
    const row = [marker.right, name.left, name.right, chip.left, chip.right, arrow.left].map(Math.round);
    is(row.every((x, n) => n === 0 || x >= row[n - 1] - 1), when + ', the parts of the box of the model lie on each other', row);
    is(chip.width === 0 || chip.width >= one('#kind').scrollWidth - 1, when + ', the chip is cut', [chip.width, one('#kind').scrollWidth]);
    is(chip.width > 0 || box.clientWidth < 150, when + ', the chip is left out of a box with room for it', box.clientWidth);
    is(bar.scrollWidth <= bar.clientWidth && document.documentElement.scrollWidth <= innerWidth, when + ', the top bar is wider than its place', [bar.scrollWidth, bar.clientWidth]);
  };

  if (fresh) { is(open() === !small, small ? 'the side bar is open on a small screen when the page opens' : 'the side bar is shut when the page opens for the first time'); }
  if (open()) { await press(one('#sidebtn')); }
  is(!open() && at('#side').right <= 0.5 && at('#main').left < 0.5, 'shut, the side bar leaves the whole window', [at('#side'), at('#main')]);
  topBar('shut');

  await press(one('#sidebtn'));
  is(open() && at('#side').left === 0, 'the button opens the side bar', at('#side'));
  topBar('open');
  // The settings: what a row says has most of the width of the row, or at least half of a wide one.
  const settings = async () => {
    await press(one('#settingsbtn')); await nap(500);
    const panes = [...document.querySelectorAll('.pane')], were = panes.map((pane) => pane.className);
    for (const pane of panes) {
      panes.forEach((other) => other.classList.toggle('hidden', other !== pane));
      const rows = [...pane.querySelectorAll('.fld')].filter((row) => row.offsetParent && row.querySelector('.sub') && row.querySelector('.sub').offsetParent);
      const thin = rows.filter((row) => row.querySelector('.sub').getBoundingClientRect().width < row.getBoundingClientRect().width * (small ? 0.75 : 0.45));
      is(rows.length > 0 && !thin.length, pane.id + ': the words of a row are squeezed', [thin.length, rows.length, thin.slice(0, 2).map((row) => row.querySelector('.lbl').textContent)]);
      is(pane.scrollWidth <= pane.clientWidth, pane.id + ' is wider than its place', [pane.scrollWidth, pane.clientWidth]);
    }
    panes.forEach((pane, n) => { pane.className = were[n]; });
    const head = one('.sheet-head'); is(head.scrollWidth <= head.clientWidth, 'the head of the settings is wider than its place', [head.scrollWidth, head.clientWidth]);
  };
  if (!small) {
    is(Math.abs(at('#main').left - at('#side').right) < 1, 'the chat begins where the side bar ends', [at('#main'), at('#side')]);
    is(one('#sideShade') && getComputedStyle(one('#sideShade')).display === 'none', 'nothing lies over the chat');
    await settings();
    return wrong;
  }

  is(at('#main').left === 0 && at('#main').width === innerWidth, 'the chat keeps the whole width under the side bar', at('#main'));
  is(innerWidth - at('#side').right >= 55, 'there is room to press beside the side bar', at('#side'));
  is(document.elementFromPoint(innerWidth - 12, innerHeight / 2) === one('#sideShade'), 'the chat beside the side bar shuts it');
  await press(one('#sideShade'));
  is(!open(), 'pressing beside the side bar shuts it');

  await press(one('#sidebtn'));
  const two = [...document.querySelectorAll('#sideBody *')].filter((n) => !n.children.length && n.textContent.trim() === 'Two').pop();
  is(!!two, 'the chats are in the side bar', one('#sideBody').textContent.slice(0, 80));
  if (two) { await press(two); is(!open() && window.__posts.includes('open_chat'), 'opening a chat shuts the side bar', window.__posts); }
  if (!open()) { await press(one('#sidebtn')); }
  await press(one('#sideNew'));
  is(!open() && window.__posts.includes('new_chat'), 'a new chat shuts the side bar', window.__posts);
  await settings();
  return wrong;
}

// ------------------------------------------------------------------ from outside
async function main() {
  const puppeteer = require('puppeteer');
  let trouble = 0;
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  for (const [face, one] of PAGES.entries()) {
    const context = await browser.createBrowserContext();
    const page = await context.newPage();
    const bad = (wide) => (words) => { trouble++; console.log('  ERROR ' + one.name + ', ' + wide + ' wide: ' + words); };
    page.on('pageerror', (e) => bad('any')('the page faulted ' + e.stack));
    await page.evaluateOnNewDocument(played);
    for (const wide of WIDTHS.filter((w) => w >= (one.from || 0))) {
      await page.setViewport({ width: wide, height: 800 });
      await page.goto('file://' + one.file, { waitUntil: 'domcontentloaded' });
      await page.evaluate(() => { try { window.localStorage.clear(); } catch (e) { /* A page from a file may have none. */ } });
      await page.reload({ waitUntil: 'domcontentloaded' });
      await sleep(700);
      (await page.evaluate(inThePage, true)).forEach(bad(wide));
      if (process.env.AN_OUT) { await page.screenshot({ path: process.env.AN_OUT + '/narrow-' + face + '-' + wide + '.png' }); }
    }
    // The side bar of a wide window is as the user left it, whatever was done with it on a small screen in between.
    for (const left of [false, true]) {
      const isOpen = () => page.evaluate(() => document.body.classList.contains('sideopen'));
      const to = async (wide) => { await page.setViewport({ width: wide, height: 800 }); await sleep(420); };
      await to(1280);
      if (await isOpen() !== left) { await page.click('#sidebtn'); await sleep(420); }
      await to(390);
      if (await isOpen()) { bad(390)('the side bar came along from the wide window'); }
      await page.click('#sidebtn'); await sleep(420);
      await to(1280);
      if (await isOpen() !== left) { bad(1280)('the side bar is not as it was left, ' + (left ? 'open' : 'shut')); }
    }
    await context.close();
  }
  await browser.close();
  console.log(trouble ? trouble + ' wrong' : 'narrow windows: all right');
  process.exit(trouble ? 1 : 0);
}

if (require.main === module) { main(); }
