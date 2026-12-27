// The Players tab of the side bar and the settings of the players, checked in both pages of the program with no engine
// behind it: players-panel.js.
//
// What is checked: the tab opens by itself when the players are at work, and once only; it has a line for each with what
// it is doing, how much of its context is in use and how fast it reads and writes; a press on a line asks the engine for that player and lights it at
// once; the conversation of the one that is shown is drawn, and the chat beside it is left as it was; its part can be
// read; the tag over the box opens the tab again; the tab goes with the orchestration; on a phone it waits to be asked
// for; and the limit of the players is a row of its own under Compaction, which is read, shown and saved.
//
//   node players-check.js        AN_PAGE=web/page.html node players-check.js        AN_OUT=<folder> keeps pictures
const path = require('path');
const puppeteer = require('puppeteer');

const PAGES = process.env.AN_PAGE
  ? [{ name: 'the page named', file: path.resolve(path.join(__dirname, '..'), process.env.AN_PAGE) }]
  : [
    { name: 'the window', file: path.join(__dirname, '..', 'frontend', 'index.html') },
    { name: 'the browser page', file: path.join(__dirname, '..', 'web', 'page.html') }
  ];

const shell = process.env.AN_SHELL_BIN || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const said = (id, role, body, more) => Object.assign({ id: id, role: role, body: body, reasoning: '', reasoning_ms: 0, attachments: [], tool: '', mono: false, failed: false, when: '09:04', work: [] }, more);

function chatState(more) {
  return Object.assign({
    rev: 1, unchanged: false, theme: 'light',
    model: { id: 'm1', name: 'Qwen3.5-4B-Q6_K_XL', kind: 'GGUF' }, models: [{ id: 'm1', name: 'Qwen3.5-4B-Q6_K_XL', kind: 'GGUF' }],
    repository: { id: '', name: 'No repository' }, repositories: [],
    chat: { id: 'c1', title: 'Three ways to keep a cache', planning: false, planned: false,
      orchestra: { players: 3, context: 32768, assigned: true, words: '3 players, 32,768 tokens each' } },
    chats: [{ id: 'c1', title: 'Three ways to keep a cache', repo: '', when: 'Today 09:04', active: true, preview: 'Compare them.' }],
    commands: [{ name: '/orchestrate', words: '', title: 'Orchestrate', short: '', hint: '', find: '', kind: 'players' }],
    home: false, greeting: '', overview: false,
    messages: [said('1', 'You', 'Compare three ways to keep a cache.'),
      said('2', 'Tool', 'Ada, Ben, Cleo', { tool_name: 'assign_players', tool: 'Message from Ada:\n\nThe first draft.', summary: 'Ada, Ben, Cleo' })],
    live: '', reasoning: '', reasoning_ms: 0, reasoning_done: false, progress: { percent: 0, active: false, what: 'text' },
    chapters: [], live_tools: [], mcp: { servers: [] }, thinking: { mode: 'off', available: true, modes: ['off'] },
    chatting: { collapse_thinking: true, collapse_tools: true, highlight: true, chapters: true, paste_limit: 6000, background: 'none' },
    context: { used: '412', total: '32,768', ratio: 0.05 }, queue: null, generating: true, busy: true, code: true, sandbox: false,
    sandbox_available: true, sandbox_note: '', status: 'At work: Ben, Cleo', dark: false, data_dir: '/tmp/autumn-natter',
  }, more);
}

function playersOf(shown) {
  const names = { a: 'Ada', b: 'Ben', c: 'Cleo' };
  return {
    size: 32768,
    list: [
      { id: 'a', name: 'Ada', role: 'Researcher of eviction rules', phase: 'resting', unread: true, doing: '', used: 9120 },
      { id: 'b', name: 'Ben', role: 'Measures the cost of each way with small tests and reports only numbers', phase: 'working', unread: false, doing: 'Thinking', used: 14210 },
      { id: 'c', name: 'Cleo', role: 'Critic', phase: 'working', unread: false, doing: 'Writing', used: 640 },
    ],
    shown: { id: shown, role: 'Role of ' + names[shown], rules: 'Only numbers', shared: 'The cache of a browser', context: 'Only for ' + names[shown], task: 'Begin with the first way',
      state: { messages: [said('p1', 'You', 'Begin with the first way'), said('p2', 'Assistant', 'Written by ' + names[shown] + '.')],
        chat: { id: shown }, live: shown === 'c' ? 'Cleo is writing this now' : '', generating: shown === 'c', live_tools: [], live_work: [] } },
  };
}

function bridges(given) {
  window.__state = given;
  window.__posts = [];
  window.__config = { chat_compaction: 'handoff', chat_compact_by: 'percent', chat_compact_percent: 80, chat_players_compact_by: 'tokens', chat_players_compact_percent: 70, chat_players_compact_reserve: 12000 };
  var note = function (name, body) { window.__posts.push({ name: String(name).replace('/api/', ''), body: body }); };
  window.fetch = function (url, opts) {
    var where = String(url);
    if (where.indexOf('/api/state') === 0) { return Promise.resolve({ ok: true, json: function () { return Promise.resolve(window.__state); } }); }
    var body = {};
    try { body = JSON.parse((opts && opts.body) || '{}'); } catch (e) { body = {}; }
    if (/config/.test(where)) { note(where, body); return Promise.resolve({ ok: true, json: function () { return Promise.resolve(window.__config); } }); }
    if (where.indexOf('/api/') === 0) { note(where, body); }
    return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ ok: true }); } });
  };
  window.__TAURI__ = {
    core: {
      invoke: function (command, args) {
        if (command === 'get_state') { return Promise.resolve(window.__state); }
        if (/config/.test(command)) { note(command, args || {}); return Promise.resolve(window.__config); }
        if (command === 'action') { note((args && args.path) || '', (args && args.body) || {}); }
        return Promise.resolve({ ok: true });
      }
    },
    event: { listen: function () { return Promise.resolve(function () {}); } }
  };
}

async function main() {
  let trouble = 0;
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  await Promise.all(PAGES.map(async (one, face) => {
    const page = await browser.newPage();
    await page.setViewport({ width: 1400, height: 820 });
    const is = (good, what, got) => { if (!good) { trouble++; console.log('  ERROR ' + one.name + ': ' + what + ' ' + JSON.stringify(got)); } };
    page.on('pageerror', (e) => is(false, 'the page faulted', e.stack));
    await page.evaluateOnNewDocument(bridges, chatState());
    await page.goto('file://' + one.file, { waitUntil: 'domcontentloaded' });
    await sleep(700);
    const set = async (more) => { await page.evaluate((more) => { Object.assign(window.__state, more); window.__state.rev++; }, more); await sleep(900); };
    const picture = async (name) => { if (process.env.AN_OUT) { await page.screenshot({ path: process.env.AN_OUT + '/players-' + face + '-' + name + '.png' }); } };
    const see = () => page.evaluate(() => {
      const text = (n) => n ? n.textContent : '';
      return { tab: [...document.querySelectorAll('[data-sidebar-tab]')].filter((n) => /Players/.test(n.textContent)).length,
        open: !document.getElementById('agenticBrowser') || document.querySelector('.pl-list') !== null && document.querySelector('.pl-list').offsetParent !== null,
        rows: [...document.querySelectorAll('.pl-row')].map((n) => [...n.querySelectorAll('.pl-name, .pl-does, .pl-used')].map(text).join(' ')),
        lit: [...document.querySelectorAll('.pl-row[aria-selected="true"]')].map((n) => n.dataset.player).join(), thread: text(document.querySelector('.pl-list ~ .sc-thread')),
        part: text(document.querySelector('.pl-list ~ .sc-head .sc-task')), main: text(document.getElementById('col')).replace(/for \d+ seconds?/, ''), tags: [...document.querySelectorAll('.cm-tag')].map(text).join('|'),
        posts: window.__posts.filter((p) => p.name === 'player_show').map((p) => p.body.id).join(), wide: document.documentElement.scrollWidth - innerWidth };
    });
    let s = await see();
    is(!s.tab && s.tags === 'Orchestrating3 players, 32,768 tokens each', 'no tab before there are players', s);
    const before = s.main;
    is(/Ada, Ben, Cleo/.test(before) && /Message from Ada/.test(before), 'the block of the call', before);

    // The players come, and the tab with them.
    await set({ players: playersOf('a') }); s = await see();
    is(s.tab === 1 && s.open, 'the tab opens by itself', s);
    is(s.rows.join('|') === 'Ada Wrote back 9,120 of 32,768|Ben Thinking 14,210 of 32,768|Cleo Writing 640 of 32,768', 'a line for each', s.rows);
    is(await page.evaluate(() => new Set([...document.querySelectorAll('.pl-row')].map((n) => n.offsetHeight)).size) === 1, 'all of one height', '');
    is(s.lit === 'a' && /Written by Ada/.test(s.thread) && !/Written by Ada/.test(s.main), 'the first is shown, and in the tab alone', s);
    is(s.main === before, 'the chat beside it is as it was', [before, s.main]); await picture('first');

    // The speeds of each: none until one is told, and then on every row, which stay of one height. A step that begins
    // knows neither, so the last ones stay.
    const rates = () => page.evaluate(() => ({ seen: document.querySelector('.pl-rate').offsetParent !== null, heights: new Set([...document.querySelectorAll('.pl-row')].map((n) => n.offsetHeight)).size,
      words: [...document.querySelectorAll('.pl-rate')].map((n) => [...n.children].map((one) => one.textContent).join(', ')).join('|') }));
    const rated = (speeds) => { const given = playersOf('a'); given.list.forEach((one, n) => { [one.reading, one.writing] = speeds[n]; }); return set({ players: given }); };
    is(!(await rates()).seen, 'no speed is made up', await rates());
    await rated([[0, 0], [801.3, 5.77], [26.4, 0]]); let told = await rates();
    is(told.seen && told.words === ', |801 tok/s prompt, 5.8 tok/s gen|26 tok/s prompt, ' && told.heights === 1, 'the speeds of each player', told); await picture('speeds');
    await rated([[900, 41.4], [0, 0], [0, 38]]); told = await rates();
    is(told.words === '900 tok/s prompt, 41 tok/s gen|801 tok/s prompt, 5.8 tok/s gen|26 tok/s prompt, 38 tok/s gen', 'the last speeds stay', told);

    // Another one.
    await page.click('.pl-row[data-player="c"]'); s = await see(); is(s.posts === 'c' && s.lit === 'c', 'a press asks for it and lights it', s);
    await set({ players: playersOf('c') }); s = await see();
    is(s.lit === 'c' && /Written by Cleo/.test(s.thread) && /Cleo is writing this now/.test(s.thread) && !/Written by Ada/.test(s.thread), 'its conversation, with what it is writing', s.thread);
    await page.focus('.pl-row[data-player="c"]'); await page.keyboard.press('ArrowUp'); s = await see(); is(s.posts === 'c,b' && s.lit === 'b', 'the arrow keys', s);
    await set({ players: playersOf('b') });
    await page.click('.pl-list ~ .sc-head .sc-read'); s = await see(); is(s.part === 'RoleRole of BenRulesOnly numbersWhat every player knowsThe cache of a browserWhat only this one knowsOnly for BenFirst taskBegin with the first way', 'its part', s.part);
    is(await page.evaluate(() => document.querySelector('.pl-list ~ .sc-head .sc-task').offsetHeight) > 40, 'which can be read', ''); await picture('part');

    // Closed by the user, it stays closed until the tag is pressed.
    await page.evaluate(() => [...document.querySelectorAll('.general-sidebar-tab-close')].find((n) => /Players/.test(n.getAttribute('aria-label'))).click()); await set({ status: 'x' }); s = await see(); is(!s.tab, 'closed by the user', s);
    await page.evaluate(() => [...document.querySelectorAll('.cm-tag .word')].find((n) => n.textContent === 'Show players').click()); await sleep(100); s = await see(); is(s.tab === 1 && s.open && /Written by Ben/.test(s.thread), 'opened from the tag', s);
    for (const theme of ['dark', 'silver']) { await set({ theme: theme, dark: theme === 'dark' }); await picture(theme); }
    await set({ theme: 'light', dark: false });

    // The end of it.
    await page.evaluate(() => { window.__state.chat.orchestra = null; }); await set({ players: null, generating: false }); s = await see(); is(!s.tab && !s.tags, 'gone with the orchestration', s);

    // The limit of the players, among the settings.
    const rows = () => page.evaluate(() => ['fPlayersRow', 'fPlayersPercentRow', 'fPlayersReserveRow'].map((id) => document.getElementById(id).style.display === 'none' ? 0 : 1).join(''));
    await page.evaluate(() => { openSettings('general'); }).catch(() => {});
    await sleep(900);
    is(await page.evaluate(() => [byId('fPlayersBy').value, byId('fPlayersPercent').value, byId('fPlayersReserve').value].join()) === 'tokens,70,12000', 'the settings are read', await page.evaluate(() => [byId('fPlayersBy').value, byId('fPlayersPercent').value, byId('fPlayersReserve').value].join()));
    is(await rows() === '101', 'the row of the space to keep free', await rows());
    await page.evaluate(() => { byId('fPlayersRow').scrollIntoView({ block: 'center' }); }); await sleep(200); await picture('settings');
    await page.select('#fPlayersBy', 'percent'); is(await rows() === '110', 'the row of the share', await rows());
    await page.select('#fCompaction', 'off'); is(await rows() === '000', 'none of them with the summaries off', await rows());
    await page.select('#fCompaction', 'handoff');

    // A phone: the side bar would lie over the chat, so the tab waits for the tag.
    const phone = await browser.newPage();
    phone.on('pageerror', (e) => is(false, 'the page faulted on a phone', e.stack));
    await phone.setViewport({ width: 390, height: 780, hasTouch: true });
    await phone.evaluateOnNewDocument(bridges, chatState({ players: playersOf('b') }));
    await phone.goto('file://' + one.file, { waitUntil: 'domcontentloaded' }); await sleep(1500);
    is(await phone.evaluate(() => !document.querySelector('.pl-list')), 'it does not cover the chat of a phone by itself', '');
    // The list of the chats is shut, as it is when a chat is read on a phone.
    await phone.evaluate(() => { if (document.body.classList.contains('sideopen')) { document.getElementById('sidebtn').click(); } }); await sleep(600);
    await phone.evaluate(() => [...document.querySelectorAll('.cm-tag .word')].find((n) => n.textContent === 'Show players').click()); await sleep(500);
    is(await phone.evaluate(() => document.querySelector('.pl-list').offsetParent !== null && document.documentElement.scrollWidth <= innerWidth), 'and opens from the tag', '');
    if (process.env.AN_OUT) { await phone.screenshot({ path: process.env.AN_OUT + '/players-' + face + '-phone.png' }); }
    await phone.close();
    await page.close();
  }));
  await browser.close();
  if (trouble) { throw new Error(trouble + ' fault(s) across ' + PAGES.length + ' faces'); }
  console.log('the players are listed, shown and closed, and their limit is a setting');
}

main().catch((e) => { console.error(e.stack || String(e)); process.exit(1); });
