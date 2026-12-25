// The tooltips and the menus, in both pages, with no engine behind them and a real pointer.
//
// What is checked, for every menu of the page: with the menu open, a line of it shows its own tooltip where it has one
// and no tooltip where it has none, never the one of the part that opened the menu; the part that opened it shows none
// either, for it would lie over the menu; and with the menu closed again its tooltip is back. And a pointer that comes
// straight from a message of the chat, whose buttons fold away behind it, gets the tooltip of the part it comes to.
//
//   node menu-tip-check.js        AN_PAGE=web/page.html node menu-tip-check.js
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(root, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const shell = process.env.AN_SHELL_BIN || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// The tooltip comes 320 ms after the pointer: none has to come within this time, and one that should come is waited for.
const LATER = 480;

const said = (id, role, body) => ({ id, role, body, reasoning: '', reasoning_ms: 0, attachments: [], tool: '', mono: false, failed: false, when: '09:04', work: [] });
const long = 'A paragraph long enough to take a few lines of the chat. '.repeat(30);
const STATE = {
  rev: 1, unchanged: false, theme: 'light',
  model: { id: 'm1', name: 'Qwen3.5-4B', kind: 'GGUF', loaded: true }, models: [{ id: 'm1', name: 'Qwen3.5-4B', kind: 'GGUF' }, { id: 'm2', name: 'Gemma-4', kind: 'GGUF' }],
  repository: { id: 'r1', name: 'The Ledger' }, repositories: [{ id: 'r1', name: 'The Ledger' }, { id: 'r2', name: 'The Orchard' }],
  chat: { id: 'c1', title: 'A chat' }, chats: [{ id: 'c1', title: 'A chat', repo: 'r1', when: 'Today 09:04', active: true, preview: '' }],
  home: false, greeting: '', overview: false,
  messages: [said('1', 'You', 'The first question'), said('2', 'Assistant', long), said('3', 'You', 'The second question'), said('4', 'Assistant', long)],
  live: '', reasoning: '', reasoning_ms: 0, reasoning_done: false, progress: { percent: 0, active: false, what: 'text' }, chapters: [], live_tools: [],
  mcp: { servers: [] }, tool_switches: { commands: true, files: true }, thinking: { mode: 'on', available: true, modes: ['off', 'on'], preserve: true, preserve_available: true },
  chatting: { collapse_thinking: true, collapse_tools: true, highlight: true, chapters: true, userline: true, paste_limit: 6000, background: 'none' },
  context: { used: '412', total: '32,768', ratio: 0.05 }, queue: null, generating: false, busy: false, code: true, sandbox: true, sandbox_available: true, sandbox_note: '',
  status: 'ready', dark: false, data_dir: '/tmp/autumn-natter',
};
const chat = (id, repo, active) => ({ id, title: 'Chat ' + id, repo, when: '09:04', pinned: false, archived: false, active, messages: 4 });
const LISTS = { pinned: [], repositories: [{ id: 'r1', name: 'The Ledger', pinned: false, chats: [chat('c1', 'r1', true), chat('c2', 'r1', false)] }, { id: 'r2', name: 'The Orchard', pinned: false, chats: [] }],
  loose: [chat('l1', '', false)], archived: [] };

function bridges(state, lists) {
  const give = (value) => Promise.resolve({ ok: true, json: () => Promise.resolve(value), text: () => Promise.resolve('') });
  const answer = (where) => /state/.test(where) ? state : /lists/.test(where) ? lists : { ok: true };
  window.fetch = (url) => give(answer(String(url)));
  window.__TAURI__ = { core: { invoke: (command, args) => Promise.resolve(answer(command === 'action' ? String(args && args.path) : command)) }, event: { listen: () => Promise.resolve(() => {}) } };
}

// Each menu: what is clicked, the menu, and where the pointer is put on the part that opened it.
const MENUS = [
  ['the models', '#modelChoice', '#modelMenu', '#modelChoice'],
  ['the repositories', '#repoChoice', '#repoMenu', '#repoChoice'],
  ['the plus', '#plus', '#plusmenu', '#plus'],
  ['the tools', '#codemenu-caret', '#codemenu', '#codetext'],
  ['the sandbox', '#sandbox .down', '#sandboxmenu', '#sandboxtext'],
  ['the thinking', '#think', '#thinkmenu', '#thinktext'],
  ['a chat of the side bar', '.srow .sdots', '#sideMenu', '.sdots.open'],
  ['a repository of the side bar', '.shead .sdots', '#sideMenu', '.sdots.open'],
  ['the messages of the chat', '.mh-now', '.mh-list', '.mh-now'],
];

async function face(browser, file, menus) {
  const faults = [];
  const name = path.basename(path.dirname(file)) + '/' + path.basename(file);
  const page = await browser.newPage();
  await page.setViewport({ width: 1400, height: 860 });
  page.on('pageerror', (e) => faults.push('the page faulted: ' + e.message));
  await page.evaluateOnNewDocument(bridges, STATE, LISTS);
  await page.goto('file://' + file, { waitUntil: 'domcontentloaded' });
  await sleep(900);
  const tip = () => page.evaluate(() => { const one = document.querySelector('.tip.on'); return one ? one.textContent : ''; });
  // The pointer goes to the middle of a part, and a little further, as a hand does. What it shows there is given back.
  const put = async (at, words) => {
    await page.mouse.move(at.x, at.y); await sleep(40); await page.mouse.move(at.x + 2, at.y + 1);
    if (!words) { await sleep(LATER); return tip(); }
    for (let n = 0; n < 30 && await tip() !== words; n++) { await sleep(60); }
    return tip();
  };
  // The empty part of the side bar has no tooltip of its own.
  const away = async () => { await page.mouse.move(150, 760); await sleep(60); };
  const place = (sel) => page.evaluate((sel) => {
    const seen = [...document.querySelectorAll(sel)].find((n) => n.getClientRects().length);
    if (!seen) { return null; }
    const r = seen.getBoundingClientRect(); const owner = seen.closest('[data-tip]');
    return { x: r.left + r.width / 2, y: r.top + r.height / 2, words: owner ? owner.dataset.tip : '' };
  }, sel);
  const lines = (sel) => page.evaluate((sel) => {
    const menu = [...document.querySelectorAll(sel)].find((n) => n.getClientRects().length);
    if (!menu) { return null; }
    const box = menu.getBoundingClientRect();
    return [...menu.querySelectorAll('button, [role="option"], .cap, .menu-head')].map((n) => {
      const r = n.getBoundingClientRect(); const own = n.closest('[data-tip]');
      return { name: n.textContent.trim().slice(0, 40), x: r.left + r.width / 2, y: r.top + r.height / 2, words: own && menu.contains(own) ? own.dataset.tip : '', seen: r.width > 0 && r.top >= box.top - 1 && r.bottom <= box.bottom + 1 };
    }).filter((n) => n.seen);
  }, sel);

  let own = 0, none = 0;
  for (const [what, press, menu, opener] of menus) {
    // The marker of a row of the side bar is there once the pointer is on the row.
    const near = await place(press); if (near) { await page.mouse.move(near.x - 30, near.y); await sleep(300); }
    const at = await place(press);
    if (!at) { faults.push(what + ': there is nothing to open it with'); continue; }
    if (!at.words) { faults.push(what + ': the part that opens it has no tooltip, so nothing is tried here'); continue; }
    const first = await put(at, at.words);
    if (first !== at.words) { faults.push(what + ': closed, it has no tooltip: ' + JSON.stringify(first)); }
    await page.mouse.click(at.x, at.y); await sleep(260);
    const held = await lines(menu);
    if (!held || !held.length) { faults.push(what + ': the menu did not open'); continue; }
    // All the lines with no tooltip of their own up to four, and those that have one up to four: the last of them is
    // the one the most is above.
    const few = (list) => list.length > 4 ? [list[0], list[1], list[list.length - 2], list[list.length - 1]] : list;
    for (const line of few(held.filter((n) => !n.words)).concat(few(held.filter((n) => n.words)))) {
      await away();
      const got = await put(line, line.words);
      if (got !== line.words) { faults.push(what + ', on "' + line.name + '": shows ' + JSON.stringify(got.slice(0, 60)) + ' and not ' + JSON.stringify(line.words.slice(0, 60))); }
      if (line.words) { own++; } else { none++; }
    }
    const over = await place(opener);
    if (over) { await away(); const got = await put(over); if (got) { faults.push(what + ': open, the part that opened it shows ' + JSON.stringify(got.slice(0, 60))); } }
    else { faults.push(what + ': the part that opened it went'); }
    await page.mouse.click(150, 760); await page.keyboard.press('Escape'); await sleep(260);
    if (await page.evaluate((sel) => [...document.querySelectorAll(sel)].some((n) => n.getClientRects().length), menu)) { faults.push(what + ': it stayed open'); }
    await away(); if (near) { await page.mouse.move(near.x - 30, near.y); await sleep(300); }
    const again = await put(await place(press), at.words);
    if (again !== at.words) { faults.push(what + ': closed again, its tooltip is not back: ' + JSON.stringify(again)); }
    await away();
  }
  const bar = await place('#repoChoice');
  for (let n = 0; n < 2; n++) {
    await page.mouse.move(700, 300 + 120 * n); await sleep(350);
    const got = await put(bar, bar.words);
    if (got !== bar.words) { faults.push('straight from a message to the repositories: shows ' + JSON.stringify(got)); }
  }
  // A menu added later under a part with a tooltip has to be known to the tooltips.
  const unknown = await page.evaluate(() => [...document.querySelectorAll('[data-tip] [role="listbox"], [data-tip] [role="menu"]')].filter((n) => !n.matches(TIP_MENUS)).map((n) => n.id || n.className));
  if (unknown.length) { faults.push('menus the tooltips do not know: ' + unknown.join(', ')); }
  const keep = await page.evaluate(() => { document.getElementById('think').click(); const n = [...document.querySelectorAll('#thinkmenu button')].find((b) => /Preserve thinking/.test(b.textContent)); return !!(n && (n.dataset.tip || n.title)); });
  if (!keep) { faults.push('"Preserve thinking" has no tooltip of its own'); }
  await page.close();
  console.log('  ' + name + ': ' + menus.length + ' menus, ' + own + ' lines with a tooltip of their own and ' + none + ' without');
  return faults.map((one) => name + ': ' + one);
}

async function main() {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: shell || undefined, args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  let faults = [];
  // The menus are shared out between two views of each page, which halves the time.
  const parts = PAGES.flatMap((file) => [0, 1].map((half) => face(browser, file, MENUS.filter((one, n) => n % 2 === half))));
  try { faults = (await Promise.all(parts)).flat(); } finally { await browser.close(); }
  if (faults.length) { throw new Error(faults.length + ' fault(s)\n  ' + faults.join('\n  ')); }
  console.log('a menu shows the tooltips of its own lines and no other');
}

main().catch((e) => { console.error(e.message || String(e)); process.exit(1); });
