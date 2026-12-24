// The commands of the chat composer, checked in both pages of the program with no engine behind it: commands.js.
//
// What is checked: a slash at the start of the message opens a list with one line for each command, and a slash in the
// middle of one does not; a command is found by its name and by what it is about; it is taken with Enter, Tab, a click,
// or by writing it out, stands in the line with the field it needs, and goes with a backspace or its cross; a message
// goes out with the command in front of it, and is held back when something is missing from it; what the user had written
// stays; a message that waits posts queue_plan with its words; what is on stands in tags over the box, whose cross stops
// it; planning, a goal and an orchestration are not begun beside one another; the waiting list holds the ordinary messages only; and on a
// phone nothing scrolls sideways.
//
//   node commands-check.js        AN_PAGE=web/page.html node commands-check.js        AN_OUT=<folder> keeps pictures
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

function stateOf(theme) {
  return {
    rev: 1, unchanged: false, theme: theme || 'light',
    model: { id: 'm1', name: 'Qwen3.5-0.8B-Q6_K_XL', kind: 'GGUF' },
    models: [{ id: 'm1', name: 'Qwen3.5-0.8B-Q6_K_XL', kind: 'GGUF' }],
    repository: { id: '', name: 'No repository' },
    repositories: [],
    chat: { id: 'c1', title: 'A chat with a rule written in it', planning: false, planned: false },
    chats: [{ id: 'c1', title: 'A chat with a rule written in it', repo: '', when: 'Today 09:04',
      active: true, preview: 'Write the rule.' }],
    // The commands of the chat composer, as the engine gives them: the word of the command and
    // what it is for.
    commands: [
      { name: '/plan', words: 'All of it.', title: 'Plan', short: 'Agree on a plan before any work starts', hint: 'What should be planned?', find: 'think design', kind: 'text' },
      { name: '/goal', words: 'All of it.', title: 'Goal', short: 'Keep working until something is done', hint: 'What has to be true at the end?', find: 'finish loop', kind: 'text' },
      { name: '/orchestrate', words: 'All of it.', title: 'Orchestrate', short: 'Several chats work on it at the same time', hint: 'What should they do together?', find: 'players parallel team', kind: 'players' },
      { name: '/evaluation', words: 'All of it.', title: 'Evaluation', short: 'Give the same answers every time', hint: 'Write a message, or press Enter to turn it on', find: 'repeat seed', kind: 'seed' },
      { name: '/program', words: 'All of it.', title: 'Send when', short: 'Hold a message until an answer has certain words', hint: 'The message to send then', find: 'later wait', kind: 'match' },
      { name: '/summarise', words: 'All of it.', title: 'Summarise', short: 'Shorten the chat for the model now', hint: 'Press Enter to summarise the chat now', find: 'compact', kind: 'now' },
    ],
    home: false, greeting: 'Still here, still ready.', overview: false,
    messages: [
      { id: '1', role: 'You', body: 'Write the rule.', reasoning: '', reasoning_ms: 0,
        attachments: [], tool: '', mono: false, failed: false, when: '09:04' },
      { id: '2', role: 'Assistant', body: 'The work is ALL DONE now.',
        reasoning: '', reasoning_ms: 0, attachments: [], tool: '', mono: false,
        failed: false, when: '09:05' },
    ],
    live: '', reasoning: '', reasoning_ms: 0, reasoning_done: false,
    progress: { percent: 0, active: false, what: 'text' },
    chapters: [], live_tools: [], mcp: { servers: [] },
    thinking: { mode: 'off', available: true, modes: ['off'] },
    chatting: { collapse_thinking: true, collapse_tools: true, highlight: true,
      chapters: true, paste_limit: 6000, background: 'none' },
    context: { used: '412', total: '8,192', ratio: 0.05 },
    // The waiting list. The programmed messages are in a list of their own, and each carries
    // the text it waits for.
    queue: null,
    generating: false, busy: false, code: true, sandbox: false,
    sandbox_available: true, sandbox_note: 'bubblewrap works.',
    status: 'ready', dark: false, data_dir: '/tmp/autumn-natter',
  };
}

// What is put into the page before it runs: the two bridges, and a book of the actions the page
// requests, so the check can read what was sent instead of watching for an answer that no
// engine would send.
function bridges(given) {
  window.__state = given;
  window.__posts = [];
  var note = function (name, body) { window.__posts.push({ name: name, body: body }); };
  window.fetch = function (url, opts) {
    var where = String(url);
    if (where.indexOf('/api/state') === 0) {
      return Promise.resolve({ json: function () { return Promise.resolve(window.__state); } });
    }
    if (where.indexOf('/api/') === 0) {
      var body = {};
      try { body = JSON.parse((opts && opts.body) || '{}'); } catch (e) { body = {}; }
      note(where.slice(5), body);
    }
    return Promise.resolve({ json: function () { return Promise.resolve({ ok: true }); } });
  };
  window.__TAURI__ = {
    core: {
      invoke: function (command, args) {
        if (command === 'get_state') { return Promise.resolve(window.__state); }
        if (command === 'get_config') { return Promise.resolve({}); }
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
    await page.setViewport({ width: 1100, height: 760 });
    const is = (good, what, got) => { if (!good) { trouble++; console.log('  ERROR ' + one.name + ': ' + what + ' ' + JSON.stringify(got)); } };
    page.on('pageerror', (e) => is(false, 'the page faulted', e.stack));
    await page.evaluateOnNewDocument(bridges, stateOf('light'));
    await page.goto('file://' + one.file, { waitUntil: 'domcontentloaded' });
    await sleep(600);
    const k = page.keyboard;
    const see = async (ms) => { await sleep(ms || 60); return page.evaluate(() => {
      const seen = (q) => [...document.querySelectorAll(q)].filter((n) => n.offsetParent);
      const input = document.querySelector('.cm-tok input');
      return { list: seen('#commands li[data-cmd]').map((n) => n.dataset.cmd.slice(1)).join(), open: !document.getElementById('commands').classList.contains('hidden'),
        names: seen('#commands .cmd').map((n) => n.textContent).join('|'), says: seen('#commands .cdesc').map((n) => n.textContent).join('|'),
        tok: seen('.cm-tok').map((n) => n.textContent).join(), field: input ? input.value : null, draft: document.getElementById('draft').value, hint: document.getElementById('draft').placeholder,
        focus: document.activeElement.id || document.activeElement.className, tags: seen('.cm-tag, .goalbar').map((n) => n.classList.contains('goalbar') ? 'Goal ' + n.querySelector('.goalrequest').textContent : [...n.querySelectorAll('b, span')].map((x) => x.textContent).join(' ')),
        sent: window.__posts.filter((p) => /^(send|queue_add|queue_plan|queue_remove|queue_edit|goal|command_stop)$/.test(p.name.replace('/api/', ''))).map((p) => p.name.replace('/api/', '') + ' ' + JSON.stringify(p.body)),
        wide: document.documentElement.scrollWidth - innerWidth }; }); };
    // The next step begins with an empty box and nothing sent.
    const clear = () => page.evaluate(() => { const d = document.getElementById('draft'); const x = document.querySelector('.cm-tok .cm-x'); if (x) { x.click(); } d.value = ''; d.dispatchEvent(new Event('input')); d.focus(); window.__posts.length = 0; });
    const set = async (more) => { await page.evaluate((more) => { Object.assign(window.__state.chat, more.chat || {}); delete more.chat; Object.assign(window.__state, more); window.__state.rev++; }, more); await sleep(900); };
    const picture = async (name) => { if (process.env.AN_OUT) { await page.screenshot({ path: process.env.AN_OUT + '/cmd-' + face + '-' + name + '.png' }); } };
    let s;

    // The list.
    await clear(); await k.type('/'); s = await see();
    is(s.list === 'plan,goal,orchestrate,evaluation,program,summarise' && s.names === 'Plan|Goal|Orchestrate|Evaluation|Send when|Summarise', 'the list', s); await picture('list');
    await k.type('repeat'); s = await see(); is(s.list === 'evaluation', 'found by what it is about', s.list);
    await clear(); await k.type('/zzz'); s = await see(); is(s.open && !s.list && /No command/.test(s.says), 'nothing found', s);
    await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/zzz"}' && !s.open, 'and it is sent as it is', s.sent);
    await clear(); await k.type('/usr/bin is empty'); s = await see(); is(!s.open && !s.tok, 'a path is no command', s);
    await clear(); await k.type('either /plan or this'); s = await see(); is(!s.open && !s.tok, 'a slash in the middle is no command', s);
    await clear(); await k.type('/'); await k.press('Escape'); s = await see(); is(!s.open && s.draft === '/', 'Escape closes it', s);
    await clear(); await k.type('/'); await k.press('ArrowDown'); await k.press('Tab'); s = await see();
    is(s.tok === 'Goal' && s.draft === '' && s.hint === 'What has to be true at the end?', 'the arrow and Tab', s);

    // A goal: nothing goes without its words.
    await k.press('Enter'); s = await see(); is(!s.sent.length && s.tok === 'Goal', 'a goal with no words is held back', s);
    await k.type('All tests pass'); await k.press('Enter'); s = await see();
    is(s.sent.join() === 'send {"text":"/goal All tests pass"}' && !s.tok && !s.draft, 'a goal', s);
    await clear(); await k.type('/goal Written out'); s = await see(); is(s.tok === 'Goal' && s.draft === 'Written out', 'a command that is written out', s);
    await page.evaluate(() => { el.draft.selectionStart = el.draft.selectionEnd = 0; }); await k.press('Backspace'); s = await see(); is(!s.tok && s.draft === 'Written out', 'a backspace takes it away and leaves the words', s);
    await page.evaluate(() => { el.draft.selectionStart = el.draft.selectionEnd = 0; }); await k.type('/pl'); await k.press('Enter'); s = await see(); is(s.tok === 'Plan' && s.draft === 'Written out', 'a command put before the words', s);
    await clear(); await k.type('My words'); await page.click('.cm-slash'); s = await see(); is(s.open && s.draft === 'My words', 'the button', s);
    await page.click('#commands li[data-cmd="/plan"]'); s = await see(); is(s.tok === 'Plan' && s.draft === 'My words' && s.focus === 'draft', 'a click', s);
    await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/plan My words"}', 'the plan', s.sent);

    // An evaluation: the seed is a field, and all it needs.
    await clear(); await k.type('/evaluation 42 hello'); s = await see(); is(s.field === '42' && s.draft === 'hello' && /seed/.test(s.tok), 'the seed written out', s); await picture('seed');
    await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/evaluation 42 hello"}', 'an evaluation', s.sent);
    await clear(); await k.type('/eval'); await k.press('Enter'); await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/evaluation 0"}', 'with nothing but Enter', s.sent);
    await clear(); await k.type('/evaluation abc'); await k.press('Enter'); s = await see(); is(!s.sent.length && s.field === 'abc', 'a seed that is no number is held back', s);

    // An orchestration: how many players, and how large each is.
    const pair = () => page.evaluate(() => [...document.querySelectorAll('.cm-tok input')].map((n) => n.value).join());
    await clear(); await k.type('/orch'); await k.press('Enter'); s = await see(); is(await pair() === '3,32768' && s.focus === 'players' && s.tok === 'Orchestrateplayers,tokens each', 'the two numbers', s); await picture('players');
    await k.press('Enter'); s = await see(); is(s.focus === 'context', 'Enter goes on to the context', s.focus);
    await k.press('Enter'); await k.press('Enter'); s = await see(); is(s.focus === 'draft cm-miss' || s.focus === 'draft', 'and on to the message', s.focus); is(!s.sent.length && s.tok, 'held back without a message', s);
    await k.type('Compare them'); await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/orchestrate 3 32768 Compare them"}' && !s.tok && !s.draft, 'an orchestration', s);
    await clear(); await k.type('/orchestrate 5 16k Read it all'); s = await see(); is(await pair() === '5,16k' && s.draft === 'Read it all', 'written out from the first letter to the last', [await pair(), s]);
    await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/orchestrate 5 16k Read it all"}', 'and sent', s.sent);
    await clear(); await page.evaluate(() => { el.draft.value = '/orchestrate 4 8192 Pasted'; el.draft.selectionStart = el.draft.value.length; el.draft.dispatchEvent(new Event('input')); }); s = await see(); is(await pair() === '4,8192' && s.draft === 'Pasted', 'pasted', [await pair(), s]);
    await clear(); await k.type('/orchestrate many '); await k.press('Enter'); await k.type('Go'); await k.press('Enter'); s = await see(); is(!s.sent.length && s.focus.indexOf('players') === 0, 'a number that is none is held back', s);
    await clear(); await k.type('/orchestrate '); await k.press('Backspace'); await k.press('Backspace'); s = await see(); is(!s.tok && s.focus === 'draft', 'two backspaces take it away', s);

    // A message that waits.
    await clear(); await k.type('/later'); await k.press('Enter'); s = await see(); is(/Send when/.test(s.tok) && s.focus === 'match', 'the words to wait for', s);
    await k.press('Enter'); await k.type('say it'); await k.press('Enter'); s = await see(); is(!s.sent.length && s.focus.indexOf('match') === 0 && s.draft === 'say it', 'held back with no words', s);
    await k.type('All done'); await k.press('Enter'); s = await see(); is(s.focus === 'draft' && !s.sent.length, 'Enter goes on to the message', s); await picture('match');
    await k.press('Enter'); s = await see(); is(s.sent.join() === 'queue_plan {"text":"say it","match":"All done"}' && !s.tok && !s.draft, 'a message that waits', s);

    // A summary, which leaves the words that were there.
    await clear(); await k.type('/summarise'); await k.press('Enter'); s = await see(); is(s.sent.join() === 'send {"text":"/summarise"}' && !s.draft && !s.tok, 'a summary by its name', s);
    await clear(); await k.type('Not yet sent'); await page.click('.cm-slash'); await page.click('#commands li[data-cmd="/summarise"]'); await k.press('Enter'); s = await see();
    is(s.sent.join() === 'send {"text":"/summarise"}' && s.draft === 'Not yet sent', 'a summary leaves the words', s);

    // What is on.
    await clear(); await set({ chat: { goal: { request: 'Every test passes', elapsed: 75, paused: false, criteria: [] }, evaluation: { seed: 7, words: 'Evaluation chat.' } },
      queue: { chat: 'c1', items: [{ id: 3, text: 'the plain one', files: [], matches: '' }], planned: [{ id: 4, text: 'the held one', files: [], matches: 'All done' }], held: false } });
    s = await see(); is(s.tags.join('|') === 'Goal Every test passes|Evaluation seed 7|Waits for \u201cAll done\u201d the held one', 'the tags', s.tags); await picture('tags');
    is(await page.evaluate(() => document.getElementById('queuecount').textContent) === '1', 'the waiting list holds the plain one alone', '');
    await k.type('/'); s = await see(); is(/Stop goal\|Orchestrate\|Stop evaluation/.test(s.names) && /Stop the goal first/.test(s.says), 'the list stops what is on', s); await picture('stop');
    await k.press('ArrowUp'); await k.press('Enter'); s = await see(); is(s.open && !s.tok && !s.sent.length, 'a plan is not begun beside a goal', s);
    await k.press('ArrowDown'); await k.press('Enter'); s = await see(); is(s.sent.join() === 'goal {"op":"clear"}' && !s.draft, 'the goal stopped from the list', s);
    await clear(); await k.type('/plan now'); await k.press('Enter'); s = await see(); is(!s.sent.length || s.open, 'nor when it is written out', s);
    await clear(); await page.evaluate(() => { document.querySelectorAll('.cm-tag .cm-x').forEach((b) => { if (/ordinary|Do not/.test(b.getAttribute('aria-label'))) { b.click(); } }); }); s = await see();
    is(s.sent.join() === 'command_stop {"name":"/evaluation"},queue_remove {"id":4}', 'the crosses', s.sent);
    await clear(); await page.evaluate(() => [...document.querySelectorAll('.cm-tag .cm-x')].find((b) => /again/.test(b.getAttribute('aria-label')) && !/ordinary/.test(b.getAttribute('aria-label'))).click()); await sleep(80); await k.type('Newer: '); await sleep(900); await k.press('Enter'); s = await see();
    is(s.sent.length === 1 && /^queue_edit \{"id":4,"text":".*Newer:/.test(s.sent[0]) && s.tags.length === 3, 'a message that waits written again', s);
    await set({ generating: true }); is(await page.evaluate(() => [...document.querySelectorAll('.cm-tag .cm-x')].some((b) => b.disabled && /Wait/.test(b.getAttribute('aria-label')))), 'an evaluation is not stopped in an answer', '');
    await set({ generating: false, queue: null, chat: { goal: null, evaluation: null, planning: true } }); s = await see(); is(s.tags.join() === 'Planning' && await page.evaluate(() => document.querySelector('.cm-tag').textContent) === 'PlanningRead the plan', 'planning', s.tags);
    await clear(); await page.click('.cm-tag .cm-x'); s = await see(); is(s.sent.join() === 'command_stop {"name":"/plan"}', 'planning stopped', s.sent);

    // An orchestration that is on: none of the others beside it, and its cross ends it, also in the middle of an answer.
    await set({ generating: true, chat: { planning: false, orchestra: { players: 3, context: 32768, assigned: false, words: '3 players, 32,768 tokens each' } } });
    s = await see(); is(s.tags.join() === 'Orchestrating 3 players, 32,768 tokens each', 'the tag of an orchestration', s.tags); await picture('orchestrating');
    await clear(); await k.type('/'); s = await see(); is(/Stop orchestration/.test(s.names) && (s.says.match(/Stop the orchestration first/g) || []).length === 3, 'the others wait for its end', s);
    await clear(); await page.click('.cm-tag .cm-x'); s = await see(); is(s.sent.join() === 'command_stop {"name":"/orchestrate"}', 'an orchestration stopped', s.sent);
    await set({ generating: false, chat: { orchestra: null, goal: { request: 'x', elapsed: 1, paused: false, criteria: [] } } }); await clear(); await k.type('/orch'); s = await see(); is(/Stop the goal first/.test(s.says), 'not beside a goal', s);
    await set({ chat: { goal: null } });

    // Another chat has nothing of this one.
    await clear(); await k.type('/plan'); await k.press('Enter'); await set({ chat: { id: 'c2', planning: false } }); s = await see(); is(!s.tok && !s.tags.length, 'another chat', s);

    // A phone, which begins with the side bar shut.
    await page.setViewport({ width: 390, height: 760, hasTouch: true });
    await sleep(700); await page.evaluate(() => { if (document.body.classList.contains('sideopen')) { document.getElementById('sidebtn').click(); } }); await sleep(600);
    await set({ chat: { goal: { request: 'Every test passes twice in a row on both machines', elapsed: 75, paused: true, criteria: [] }, evaluation: { seed: 7, words: '' } }, queue: { chat: 'c2', items: [], planned: [{ id: 4, text: 'a held message that is rather long for a phone', files: [], matches: 'All done' }], held: false } });
    await clear(); await k.type('/'); s = await see(); is(s.wide <= 0, 'the list on a phone', s.wide); await picture('phone-list');
    await k.type('orch'); s = await see(); is(/Stop the goal first/.test(s.says), 'not beside a goal on a phone', s);
    await set({ chat: { goal: null, evaluation: null, orchestra: null } }); await clear(); await k.type('/orch'); await k.press('Enter'); s = await see(); is(s.wide <= 0 && await page.evaluate(() => document.querySelector('.cm-tok').getBoundingClientRect().right <= innerWidth && document.getElementById('draft').offsetWidth > 150), 'the two numbers on a phone', s.wide); await picture('phone-players');
    await clear(); await k.type('/later'); await k.press('Enter'); s = await see(); is(s.wide <= 0 && await page.evaluate(() => { const r = document.querySelector('.cm-tok').getBoundingClientRect(); return r.right <= innerWidth && document.getElementById('draft').offsetWidth > 150; }), 'the line on a phone', s.wide); await picture('phone');
    await page.close();
  }));
  await browser.close();
  if (trouble) { throw new Error(trouble + ' fault(s) across ' + PAGES.length + ' faces'); }
  console.log('the commands are found, written, sent and stopped');
}

main().catch((e) => { console.error(String(e)); process.exit(1); });
