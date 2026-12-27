// The window for looking into a running model and changing it, checked in both pages of the program with an engine that is
// played in the page: live-weights.js.
//
// What is checked: the button in the side bar opens it in place of the chat, and a chat that is opened brings the chat back;
// it is off until it is turned on; for a model on llama.cpp, one that runs on another computer and one of another family it
// says why and offers no button; a tool the model cannot be used with is grey and says why, and a model with experts has the
// tools for them; a matrix can be found, read, changed, written into and taken back, and the numbers follow; a trace
// is asked for with the word to follow and drawn; the words an engine gives are shown as words and not as part of the page;
// the switch for repeatable answers of Strata; the mark beside the name of the model; and nothing is wider than a phone.
//
//   node live-weights-check.js        AN_PAGE=web/page.html node live-weights-check.js        AN_OUT=<folder> keeps pictures
const path = require('path');

const PAGES = process.env.AN_PAGE
  ? [{ name: 'the page named', file: path.resolve(path.join(__dirname, '..'), process.env.AN_PAGE) }]
  : [
    { name: 'the window', file: path.join(__dirname, '..', 'frontend', 'index.html') },
    { name: 'the browser page', file: path.join(__dirname, '..', 'web', 'page.html') }
  ];

const shell = process.env.AN_SHELL_BIN || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Before the page's own scripts: a program with one chat, and an engine with a model of three small matrices.
function played() {
  try { window.localStorage.clear(); } catch (e) { /* A page from a file may have none. */ }
  const EVIL = '<img src=x onerror=window.__broken=1>';
  const pack = (list) => btoa(String.fromCharCode(...new Uint8Array(new Float32Array(list).buffer)));
  const unpack = (text) => Array.from(new Float32Array(Uint8Array.from(atob(text), (c) => c.charCodeAt(0)).buffer));
  const state = {
    rev: 1, structure_rev: 1, unchanged: false, theme: 'light', model: { id: 'm1', name: 'Qwen3.5-4B', kind: 'GGUF' }, models: [{ id: 'm1', name: 'Qwen3.5-4B', kind: 'GGUF' }],
    repository: { id: '', name: 'No repository' }, repositories: [], chat: { id: 'c1', title: 'One', planning: false, planned: false },
    chats: [{ id: 'c1', title: 'One', repo: '', when: 'Today 09:04', active: true, preview: 'Hello' }, { id: 'c2', title: 'Two', repo: '', when: 'Today 09:03', active: false, preview: 'Hi' }],
    commands: [], home: false, greeting: '', overview: false,
    messages: [{ id: '1', role: 'You', body: 'Hello', reasoning: '', reasoning_ms: 0, attachments: [], tool: '', mono: false, failed: false, when: '09:04', work: [] }],
    live: '', reasoning: '', reasoning_ms: 0, reasoning_done: false, progress: { percent: 0, active: false, what: 'text' }, chapters: [], live_tools: [], mcp: { servers: [] },
    thinking: { mode: 'off', available: true, modes: ['off'] }, chatting: { highlight: true, chapters: true, paste_limit: 6000, background: 'none' },
    context: { used: '412', total: '32,768', ratio: 0.05 }, queue: null, generating: false, busy: false, code: true, sandbox: false, sandbox_available: true, sandbox_note: '',
    status: '', dark: false, data_dir: '/tmp/autumn-natter', weights: { open: false, rows: 0, directions: 0, job: false, kept: null },
  };
  const model = window.__model = { engine: 'Autumn Engine', repeatable: true, on: false, open: false, why: '', refused: '', experts: false, hold: false, calls: [], edits: [], lines: 0 };
  const weights = { 'blk.0.ffn_down.weight': [[1, 2, 3, 4], [5, 6, 7, 8]], 'blk.1.ffn_down.weight': [[1, 1, 1, 1], [2, 2, 2, 2]], 'output.weight': [[9, 8, 7, 6], [5, 4, 3, 2]] };
  let file = JSON.parse(JSON.stringify(weights));
  const names = () => Object.keys(weights).concat(model.experts ? ['blk.1.ffn_down_exps.weight'] : []);
  const changed = (name) => (weights[name] || []).filter((row, at) => String(row) !== String(file[name][at])).length;
  const all = () => names().reduce((sum, name) => sum + changed(name), 0);
  // The model is its file and the edits that are in it, one after another.
  const step = (body, what) => {
    const rows = weights[body.name];
    if (what === 'write') { body.cells.forEach((c) => { rows[c[0]][c[1]] = c[2]; }); return; }
    for (let r = body.first; r < body.first + body.count; r += 1) { rows[r] = what === 'restore' ? file[body.name][r].slice() : rows[r].map((x) => body.op === 'multiply' ? x * body.value : body.value); }
  };
  const again = () => { Object.assign(weights, JSON.parse(JSON.stringify(file))); model.edits.filter((one) => one.state === 'in').forEach((one) => step(one.body, one.what)); };
  model.again = again;
  const put = (list, to) => { model.edits.forEach((one) => { if (list.indexOf(one.n) >= 0) { one.state = to; one.since = 1700000100; } }); model.lines += 1; again(); return { edits: list, rows: list.length, says: to === 'undone' && list[0] === 1 && model.edits.length > 1 ? ['Edit 2 was made on top of it, and is worked out again without it.'] : [] }; };
  const now = (to) => model.edits.filter((one) => one.state === to).map((one) => one.n);
  const which = (asked) => asked.which === 'in' ? now('in') : asked.which === 'last' ? now('out') : asked.edits;
  const mark = () => { state.weights = { open: model.open, rows: all(), directions: 0, job: false, kept: null, edits: now('in').length, out: now('out').length, record: model.lines }; state.rev += 1; };
  const about = () => ({ version: 1, engine: model.engine, file: model.engine + (model.experts ? 'b.gguf' : 'a.gguf'), arch: 'qwen35', layers: 2, width: 4, vocab: 2, output: 'output.weight', can: ['trace', 'direction', 'remake'].concat(model.hold ? ['hold'] : []),
    cannot: model.hold ? {} : { hold: 'the layers run as one program on the card' }, changed_rows: all(), changes: model.edits.map((one) => one.state).join(), aside: false, directions: [] });
  const listed = () => ({ tensors: names().map((name) => { const exps = /exps/.test(name); return { name: name, type: 'Q8_0', stored: 'Q8_0', where: 'GPU', cols: 4, rows: exps ? 8 : 2, mats: exps ? 4 : 1, layer: Number((/\d+/.exec(name) || [-1])[0]), bytes: 8, changeable: true, changed_rows: changed(name) }; }) });
  const words = [{ id: 1, text: 'Paris', p: 0.8, logit: 9 }, { id: 0, text: EVIL, p: 0.1, logit: 7 }];
  const answers = {
    repeatable: (asked) => { model.repeatable = asked.on; return answers.state(); },
    state: () => ({ on: model.on, repeatable: model.repeatable, open: model.open, why: model.why, chosen: { id: 'm1', name: 'Qwen3.5-4B', engine: 'autumn' }, loaded: model.open, loading: false, answering: false, note: '', rows: all(), directions: 0, job: false, kept: null, edits: now('in').length, out: now('out').length, steps: now('in').map(() => 'a step'), tasks: [] }),
    switch: (asked) => { model.on = asked.on; model.open = model.open && asked.on; return answers.state(); },
    load: () => { model.open = true; return answers.state(); },
    get: (asked) => { if (model.refused) { throw new Error(model.refused); } return asked.path === '' ? about() : asked.path === '/tensors' ? listed() : asked.path === '/changes' ? { history: [], changed: [] } : { armed: false, held: false, layer: 0 }; },
    ask: (asked) => {
      const body = asked.body, of = (body.of === 'file' ? file : weights)[body.name] || [[0, 0, 0, 0]];
      if (asked.path === '/rows') { return { rows: pack(of.slice(body.first, body.first + body.count).flat()) }; }
      if (asked.path === '/look') { return { width: 4, height: of.length, min: 1, max: 9, rms: 5, zeros: 0, values: pack(of.flat()) }; }
      if (asked.path === '/trace') {
        const layer = (n) => ({ layer: n, size: 1 + n, words: words, follow: (body.follow || []).map((text) => ({ id: 1, text: text, p: 0.2 + 0.6 * n, logit: 1, rank: 1 })), experts: [] });
        return { tokens: 5, text: [], layers: [layer(0), layer(1)], answer: { words: words, follow: layer(1).follow } };
      }
      throw new Error('not played: ' + asked.path);
    },
    change: (asked) => {
      if (asked.what === 'undo') { return put(now('in').slice(-1), 'undone'); }
      const n = model.edits.length + 1, body = asked.body, was = (weights[body.name] || [])[body.first || 0];
      const told = { numbers_changed: asked.what === 'write' ? body.cells.length : body.count * 4, largest_gap: asked.what === 'write' ? 0 : 0.01, examples: [{ row: body.first || 0, col: 0, was: was && was[0], asked: 2, stored: 2 }] };
      model.edits.push({ n: n, at: 1700000000 + n, since: 1700000000 + n, tool: asked.from.tool, group: asked.from.group || '', run: asked.from.run || '', says: asked.from.says || '', what: asked.what, body: body, words: body.name + ', edit ' + EVIL, name: body.name, told: told, state: 'in', why: '', with: now('in') });
      model.lines += 1;
      step(body, asked.what);
      return Object.assign({ id: n, edit: n }, told);
    },
    record: () => ({ key: 'k', path: 'm', folder: '/tmp/autumn-natter/live-weights/record/m', earlier: model.earlier || 0, all: model.edits.length, in: now('in').length, undone: now('undone').length, out: now('out').length, last: now('out').length, more: false,
      edits: model.edits.slice().reverse(), tried: model.edits.length ? [{ run: 'r1', kind: 'pulse', at: 1700000000, count: 2 }] : [] }),
    record_tried: () => ({ of: 2, changes: [{ n: 1, words: 'output.weight: times 1.1 ' + EVIL, told: { numbers_changed: 8 }, back: 1700000001 }, { n: 2, words: 'output.weight: times 2', why: 'no room' }] }),
    edit_undo: (asked) => put(which(asked), 'undone'), edit_redo: (asked) => put(which(asked), 'in'),
    record_check: () => ({ off: 0, says: 'Every number of the model is the one its file and the edit in it give.' }),
    job: () => ({ running: false, ended: 0 }), runs: () => ({ runs: [{ id: 'r1', kind: 'pulse', record: 'k', edits: [2], begun: 1700000000, ended: 1700000009, model: 'm1', summary: 'Layer 1 decides it' }] }), kept: () => ({ kept: [] }),
  };
  const send = (path, body) => {
    const name = String(path).replace('/api/', '');
    if (name === 'lists') { return { repositories: [], loose: state.chats, archived: [] }; }
    if (name !== 'live') { model.calls.push({ op: name, body: body }); return { ok: true }; }
    model.calls.push(JSON.parse(JSON.stringify(body)));
    try { const told = answers[body.op](body); mark(); return { ok: true, told: told }; } catch (why) { return { ok: false, status: why.message }; }
  };
  const later = (value) => Promise.resolve(value);
  window.fetch = function (url, more) {
    const where = String(url);
    if (where.indexOf('/api/state') === 0) { return later({ ok: true, json: () => later(state) }); }
    let body = {};
    try { body = JSON.parse((more && more.body) || '{}'); } catch (e) { body = {}; }
    const told = where.indexOf('/api/') === 0 && !/config/.test(where) ? send(where, body) : { ok: true };
    return later({ ok: true, json: () => later(told) });
  };
  window.__TAURI__ = {
    core: { invoke: (command, args) => later(command === 'get_state' ? state : command === 'action' ? send(args.path, args.body || {}) : { ok: true }) },
    event: { listen: () => later(() => {}) }
  };
}

// In the page. What is wrong, as words; nothing when all is well.
async function inThePage() {
  const wrong = [];
  const is = (good, what, got) => { if (!good) { wrong.push(what + ' ' + JSON.stringify(got === undefined ? null : got)); } };
  const nap = (ms) => new Promise((r) => setTimeout(r, ms));
  const one = (what) => document.querySelector(what), all = (what) => [...document.querySelectorAll(what)];
  const seen = (node) => !!node && node.offsetParent !== null;
  const press = async (label, within) => { const node = [...(within || one('.lw')).querySelectorAll('button')].find((b) => b.textContent === label && seen(b)); if (!node) { wrong.push('no button ' + label); return; } node.click(); await nap(120); };
  const tool = async (name) => { all('.lw-nav button').find((b) => b.textContent === name).click(); await nap(120); };
  const model = window.__model, last = (op) => model.calls.filter((c) => c.op === op).pop();
  const again = async () => { one('#sideLive').click(); await nap(60); one('#sideLive').click(); await nap(200); };
  const page = () => one('.lw-page').textContent;

  // Off, and the ways a model cannot be looked into.
  is(seen(one('#area')) && !seen(one('.lw')), 'the chat is there first');
  one('#sideLive').click(); await nap(200);
  is(!seen(one('#area')) && seen(one('.lw')) && one('#sideLive').getAttribute('aria-pressed') === 'true', 'the window takes the place of the chat');
  is(!seen(one('.lw-nav')) && /Turn on/.test(page()), 'off until it is turned on', page());
  await press('Turn on'); is(last('switch').on === true && /Load the model/.test(page()), 'then a model is loaded', page());
  model.why = 'This model runs on llama.cpp'; await again();
  is(/runs on llama\.cpp/.test(page()) && !seen(one('.lw-page button')), 'a model on llama.cpp: the reason, and no button', page());
  model.why = ''; model.open = true; model.refused = 'live weights work with the Qwen models only'; await again();
  is(/Live weights work with the Qwen models only/.test(page()) && !seen(one('.lw-page button')) && !/loaded once more/.test(page()), 'a model of another family: the same', page());
  model.refused = ''; await again();

  // The tools.
  const greys = () => all('.lw-nav button.no').map((b) => b.textContent).join();
  is(all('.lw-nav button').length === 18 && greys() === 'Experts,Debugger,Turn experts off', 'the tools, and the grey ones', greys());
  await tool('Debugger'); is(/Not available for this model: the layers run as one program/.test(page()), 'a grey one says why', page());

  // The editor.
  await tool('Weights'); is(all('.lw-list button').length === 3, 'the matrices', all('.lw-list button').length);
  const filter = one('.lw-page input'); filter.value = 'blk.1'; filter.dispatchEvent(new Event('input')); await nap(60);
  is(all('.lw-list button').length === 1, 'found by a part of the name', all('.lw-list button').length);
  one('.lw-list button').click(); await nap(200);
  const cells = () => all('.lw-cells input').map((c) => c.value).join(' ');
  is(cells() === '1 1 1 1', 'its numbers', cells());
  all('.lw-page input[type=number]').find((n) => n.value === '1.1').value = '3'; await press('Change'); await nap(200);
  const asked = last('change');
  is(asked.what === 'change' && asked.body.name === 'blk.1.ffn_down.weight' && asked.body.op === 'multiply' && asked.body.value === 3 && asked.body.count === 2, 'what is asked for', asked);
  is(cells() === '3 3 3 3' && /2 rows changed/.test(one('.lw-head').textContent) && /cannot hold every number/.test(page()), 'the numbers follow, and what could not be stored is told', [cells(), one('.lw-head').textContent]);
  await nap(900); is(seen(one('.lw-chip')) && one('.lw-chip').textContent === 'Edited weights', 'the mark beside the model', one('.lw-chip').textContent);
  await press('Undo the last edit'); await nap(200); is(cells() === '1 1 1 1' && !/rows changed/.test(one('.lw-head').textContent), 'undone', cells());
  one('.lw-cells input').value = '0.5'; await press('Write the numbers'); await nap(200); is(cells() === '0.5 1 1 1' && all('.lw-cells input.changed').length === 1, 'one number written', cells());
  is(JSON.stringify(last('change').body.cells) === '[[0,0,0.5]]' && last('change').from.tool === 'weights', 'only that number is sent, and where it is from', last('change'));
  { const calls = model.calls.length; await press('Write the numbers'); is(/No number is changed yet/.test(page()) && !model.calls.slice(calls).some((c) => c.op === 'change'), 'nothing is sent when nothing is changed'); }
  one('.lw-cells input').value = 'x'; const before = model.calls.length; await press('Write the numbers'); is(/not a number/.test(page()) && !model.calls.slice(before).some((c) => c.op === 'change'), 'what is no number is not sent', page().slice(-80));
  // All edits: the first one is undone, and the second stays.
  await press('Undo the last edit'); await nap(100); model.edits.length = 0; await again();
  all('.lw-page input[type=number]').find((n) => /First row/.test(n.parentNode.textContent)).value = '0';
  all('.lw-page input[type=number]').find((n) => n.parentNode.textContent === 'Number').value = '3'; await press('Change'); await nap(200);
  one('.lw-cells input').value = '7'; await press('Write the numbers'); await nap(200);
  is(cells() === '7 3 3 3', 'two edits of one row', cells());
  await press('All edits'); await nap(200);
  const eds = () => all('.lw-ed'), text = (n) => eds()[n].textContent;
  is(eds().length === 2 && /^2/.test(text(0)) && /^1/.test(text(1)) && /By hand/.test(text(0)) && /In the model/.test(text(1)) && /2 edits: 2 in the model/.test(page()), 'every edit, the newest first', eds().map((n) => n.textContent));
  eds()[1].querySelector('summary').click(); await nap(80);
  is(eds()[1].querySelectorAll('td').length === 5 && /as it is in its file/.test(text(1)), 'what it did to its numbers', text(1));
  await press('Undo', eds()[1]); await nap(250);
  is(JSON.stringify(last('edit_undo').edits) === '[1]' && String(model.edits.map((one) => one.state)) === 'undone,in', 'the first one alone is undone', last('edit_undo'));
  is(/Edit 2 was made on top of it/.test(page()) && /Undone/.test(text(1)) && /In the model/.test(text(0)) && !!eds()[1].querySelector('details[open]'), 'what that means for the later one, and nothing folds up', page().slice(0, 500));
  eds()[0].querySelector('summary').click(); await nap(80); is(/Run while it was in the model/.test(text(0)) && /Layer 1 decides it/.test(text(0)), 'what was tested with it', text(0));
  await tool('Weights'); await nap(150); is(cells() === '7 1 1 1', 'the other one stays', cells());
  await tool('All edits'); await nap(150); await press('Put it in again', eds()[1]); await nap(250); await tool('Weights'); await nap(150); is(cells() === '7 3 3 3', 'it comes back below the later one', cells());
  await tool('All edits'); await nap(150); await press('Check the model'); await nap(150); is(/Every number of the model/.test(page()), 'the model is compared with the record');
  const tries = all('.lw-eds > details').pop(); tries.querySelector('summary').click(); await nap(150);
  is(/Where it is decided/.test(tries.textContent) && /Taken back/.test(tries.textContent) && /Refused: no room/.test(tries.textContent), 'what an experiment tried', tries.textContent);
  // Edits of one press, and a model that was unloaded with edits in it.
  model.edits.forEach((e) => { e.group = 'g'; e.tool = 'answer'; e.says = 'It answers Lyon'; e.state = 'out'; }); model.again(); model.earlier = 1; await again(); await nap(150);
  is(eds().length === 0 && /Change an answer, 2 edits \(1 to 2\)/.test(page()) && /It answers Lyon/.test(page()) && /None in the model/.test(page()) && /was another one before/.test(page()), 'edits of one press are one line', page().slice(0, 600));
  is(!!all('.lw-head button').find((b) => b.textContent === 'Put back 2 edits'), 'the edits that went with the model are offered', one('.lw-head').textContent);
  await press('Put back what was in the model'); await nap(250); is(last('edit_redo').which === 'last' && /All in the model/.test(page()), 'and are put back', last('edit_redo'));
  one('.lw-eds summary').click(); await nap(80); is(eds().length === 2, 'the edits of the group', eds().length);
  is(!window.__broken && !one('.lw-page img'), 'a name is only a name', window.__broken);
  await press('Undo all', one('.lw-page > .lw-tool > .lw-row')); await nap(250); is(last('edit_undo').which === 'in' && all('.lw-head button').every((b) => b.textContent !== 'All edits'), 'all of them undone', last('edit_undo'));
  await tool('Weights'); await nap(150); is(cells() === '1 1 1 1', 'as in the file again', cells());

  // A trace.
  await tool('Trace'); one('.lw-page textarea').value = 'The capital of France?'; const follow = one('.lw-page input[type=text]'); follow.value = 'Paris'; await press('Trace', one('.lw-page')); await nap(200);
  const trace = model.calls.filter((c) => c.op === 'ask' && c.path === '/trace').pop();
  is(trace && JSON.stringify(trace.body).includes('capital of France') && JSON.stringify(trace.body.follow).includes('Paris'), 'what a trace asks', trace);
  is(all('.lw-page table tr').length === 3 && /Paris/.test(page()), 'a line for each layer', all('.lw-page table tr').length);
  is(!window.__broken && !one('.lw-page img') && page().includes('<img src=x'), 'a word of the model is only a word', window.__broken);

  // A model with experts, another one than before.
  model.experts = true; model.hold = true; await again(); is(greys() === '', 'with experts, nothing is grey', greys());

  // Strata alone has the switch for answers that repeat, and the experiments warn while it is off.
  is(!/Repeatable answers/.test(one('.lw-head').textContent), 'no such switch for the other engine');
  model.engine = 'strata'; await again();
  is(/Repeatable answers/.test(one('.lw-head').textContent) && one('.lw-head input').checked, 'the switch, which is on', one('.lw-head').textContent);
  one('.lw-head input').click(); await nap(200); is(last('repeatable').on === false, 'it is sent', last('repeatable'));
  model.engine = 'Strata '; await again(); model.engine = 'strata'; await again();
  await tool('Test an edit'); is(/may be chance/.test(page()), 'an experiment says that it may be chance', page().slice(0, 200));
  model.engine = 'Autumn Engine'; await again();

  // Every tool opens, at the width there is, and is no wider than it.
  for (const name of all('.lw-nav button').map((b) => b.textContent)) {
    await tool(name);
    const box = one('.lw-page'); is(box.scrollWidth <= box.clientWidth && document.documentElement.scrollWidth <= innerWidth, name + ' is wider than the page', [box.scrollWidth, box.clientWidth]);
    is(box.textContent.length > 40 && !/undefined|NaN|\[object/.test(box.textContent), name + ' is drawn', box.textContent.slice(0, 200));
  }

  // Back to a chat.
  if (innerWidth <= 720) { is(!document.body.classList.contains('sideopen'), 'on a phone the side bar makes room'); return wrong; }
  const chat = all('#side *').filter((n) => n.textContent.trim().startsWith('Two') && seen(n)).pop();
  is(!!chat, 'a chat in the side bar'); if (chat) { chat.click(); }
  await nap(300); is(seen(one('#area')) && !seen(one('.lw')), 'opening a chat brings the chat back');
  return wrong;
}

async function main() {
  const puppeteer = require('puppeteer');
  let trouble = 0;
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  for (const [face, one] of PAGES.entries()) {
    for (const [wide, high] of [[1400, 820], [390, 780]]) {
      const page = await browser.newPage();
      await page.setViewport({ width: wide, height: high });
      const bad = (words) => { trouble++; console.log('  ERROR ' + one.name + ', ' + wide + ' wide: ' + words); };
      page.on('pageerror', (e) => bad('the page faulted ' + e.stack));
      await page.evaluateOnNewDocument(played);
      await page.goto('file://' + one.file, { waitUntil: 'domcontentloaded' });
      // The browser page asks the program for its scripts; opened as a file it has none beside it.
      if (!await page.evaluate(() => !!document.getElementById('liveWeights'))) { await page.addScriptTag({ path: path.join(__dirname, '..', 'frontend', 'live-weights.js') }); }
      await sleep(900);
      (await page.evaluate(inThePage)).forEach(bad);
      if (process.env.AN_OUT) { await page.screenshot({ path: process.env.AN_OUT + '/live-weights-' + face + '-' + wide + '.png' }); }
      await page.close();
    }
  }
  await browser.close();
  console.log(trouble ? trouble + ' wrong' : 'live weights: all right');
  process.exit(trouble ? 1 : 0);
}

if (require.main === module) { main(); }
