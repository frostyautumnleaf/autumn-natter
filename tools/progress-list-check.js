// The progress list at the end of the chat and the headings that write themselves in the corporate
// display, checked in both pages with no engine behind them.
//
//   node progress-list-check.js [folder for pictures]      AN_PAGE=../web/page.html for one page
//
// What is checked, in each page and in both displays: the list is the last thing of the chat whatever
// comes, ten items are seen at once, and its calls are drawn nowhere else; a finished item is struck
// through and the list goes on by itself, but not while the user scrolls in it; items are replaced,
// deleted and added in place; the clock stands while no answer is written; the circle of the current
// one turns on under the pointer; a finished list folds to one line that opens again; another chat
// brings its own list. A heading of the corporate display
// moves when its words change, and not when a chat is opened or when its words only grow.
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(__dirname, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const WORK = ['Run a quick smoke test on the staging build', 'Update the API documentation', 'Review the design for the next feature',
  'Fix the edge case in the data export', 'Add logging for failed background jobs', 'Check for memory leaks in the dashboard',
  'Merge the feature branch into main', 'Write a test for the export of empty tables', 'Shorten the loading time of the start page',
  'Check the page on a phone', 'Update the list of changes', 'Raise the version number', 'Build the packages', 'Write the release notes'];

// ---- in the page

function setUp(corporate) {
  document.body.classList.remove('home');
  window.post = () => Promise.resolve({});
  window.__corporate = corporate;
  const said = (id, role, body, more) => Object.assign({ id, role, body, when: '10:00', when_secs: 1000, when_full: '', tool: '', tool_name: '',
    mono: false, failed: false, reasoning: '', reasoning_ms: 0, attachments: [], work: [], work_head: '', thought_offsets: [] }, more);
  const block = (id, head, done) => ({ head, lines: [], tool: 'run_terminal', id, call_id: id, done, failed: false, adds: 0, cuts: 0,
    command: 'cargo test', file: '', output: done ? 'ok' : '', sub: [], line: false, group: false });
  window.__run = (id, head, done) => said(id, 'Tool', 'cargo test', { tool: done ? 'ok' : 'Running ...', tool_name: 'run_terminal', activity: corporate ? block(id, head, done) : null, summary: head });
  window.__talk = [said('u1', 'You', 'Get the export ready.'),
    said('q1', 'Tool', '{}', { tool: 'The progress list, 0 of 3 done', tool_name: 'show_progress', quiet: true, activity: null, reasoning: 'I set up a list first.', reasoning_ms: 900 }),
    window.__run('t1', 'Ran the first test', true),
    said('q2', 'Tool', '{}', { tool: 'There is no item 99.', tool_name: 'update_progress', quiet: true, activity: null, failed: true })];
  window.__said = said;
  window.__state = (list, more) => Object.assign({
    chatting: { collapse_thinking: true, grow_thinking: true, tools_in_thinking: true, collapse_tools: true, corporate, send_anim: false },
    chat: { id: 'c1', title: 'Export', progress_list: list }, messages: window.__talk, model: { id: 'm', name: 'Model', kind: 'text' },
    context: { total: 0, used: 0 }, repository: { id: '', name: '' }, repositories: [], models: [], handoffs: [], compaction: {},
    generating: true, live: '', reasoning: '', live_tools: [], tool_previews: [], live_work: [], live_work_head: '' }, more);
  window.__put = (list, more) => {
    const state = window.__state(list, more);
    cur = state;
    readChatting(state);
    drawThread(state);
    drawPlanAsks(state);
    window.autumnProgress.draw(state);
  };
  window.__list = (texts, done, more) => {
    const items = texts.map((text, n) => ({ number: n + 1, text, status: n < done ? 'done' : n === done ? 'in_progress' : 'to_do', ms: n < done ? 12000 * (n + 1) : n === done ? 5000 : 0 }));
    return Object.assign({ done, items }, more);
  };
  window.__look = () => {
    const node = document.getElementById('progresslist');
    if (!node) { return null; }
    const view = node.querySelector('.pl-view'), box = view.getBoundingClientRect();
    const rows = Array.from(node.querySelectorAll('.pl-it:not(.gone)'));
    const seen = rows.filter((row) => { const at = row.getBoundingClientRect(); return at.top >= box.top - 1 && at.bottom <= box.bottom + 1; });
    return { last: el.col.lastElementChild === node, rows: rows.length, seen: seen.length, first: seen[0] && Number(seen[0].dataset.number),
      now: rows.filter((row) => row.classList.contains('now')).map((row) => Number(row.dataset.number)),
      struck: rows.filter((row) => getComputedStyle(row.querySelector('.pl-t')).backgroundSize.startsWith('100%')).length,
      texts: rows.map((row) => row.querySelector('.pl-t:not(.leave)').textContent),
      sub: node.querySelector('.now .pl-sub')?.textContent, time: node.querySelector('.now .pl-ms')?.textContent,
      over: node.firstChild.classList.contains('over'), held: node.firstChild.classList.contains('held'),
      height: Math.round(view.getBoundingClientRect().height), count: node.querySelector('.pl-count').textContent,
      wide: document.documentElement.scrollWidth > innerWidth, end: el.thread.scrollHeight - el.thread.scrollTop - el.thread.clientHeight < 3 };
  };
  window.__moving = (choice) => Array.from(document.querySelectorAll('#col ' + choice + ', .col ' + choice))
    .filter((one) => one.getAnimations().some((run) => run.playState === 'running' && run.effect.getKeyframes()[0].maskPosition)).map((one) => one.textContent);
}

(async () => {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  let bad = 0;
  const look = async (name, corporate) => {
    const page = await browser.newPage();
    const where = path.basename(path.dirname(name)) + (corporate ? ' corporate' : ' plain');
    const is = (what, got, wanted) => {
      if (JSON.stringify(got) !== JSON.stringify(wanted)) { bad++; console.log('  ERROR ' + where + ', ' + what + ': ' + JSON.stringify(got) + ', not ' + JSON.stringify(wanted)); }
    };
    page.on('pageerror', (error) => { bad++; console.log('  ERROR ' + where + ': ' + error.message); });
    const picture = async (what) => { if (process.argv[2]) { await page.screenshot({ path: path.join(process.argv[2], where.replace(' ', '-') + '-' + what + '.png') }); } };
    await page.setViewport({ width: 900, height: 900 });
    await page.goto('file://' + name);
    // The browser page asks the program for its scripts; opened as a file it has none beside it.
    for (const [part, script] of [['autumnWelcome', 'welcome.js'], ['autumnHeading', 'message-heading.js'], ['autumnProgress', 'progress-list.js']]) {
      if (!await page.evaluate((part) => !!window[part], part)) { await page.addScriptTag({ path: path.join(root, 'frontend', script) }); }
    }
    await page.evaluate(setUp, corporate);
    const put = (texts, done, more, list) => page.evaluate((t, d, m, l) => { window.__put(t && window.__list(t, d, l), m); return window.__look(); }, texts, done, more, list);
    const now = () => page.evaluate(() => window.__look());

    // The list as it stands in a chat that is opened.
    let seen = await put(WORK, 5);
    is('the list is the last thing', seen.last, true);
    is('all items are there', seen.rows, 14);
    is('ten are seen, two finished ones above the current', [seen.seen, seen.first, seen.now], [10, 4, [6]]);
    is('the finished ones are struck through', seen.struck, 5);
    is('the time of the current one', seen.time, '5 s');
    is('the current one says what happens', seen.sub, 'Thinking');
    is('the chat is at its end', [seen.end, seen.wide], [true, false]);
    is('its calls are drawn nowhere else', await page.evaluate(() => /show_progress|update_progress|progress list,|no item 99/.test(el.col.textContent)), false);
    is('a thought before such a call is kept', await page.evaluate(() => el.col.querySelectorAll('.tool').length), corporate ? 0 : 1);
    await picture('open');
    // The time of a message opens under the pointer and moves what stands below it, so it is aimed at twice.
    for (let n = 0; n < 2; n++) {
      const spot = await page.evaluate(() => { const at = document.querySelector('.pl-it.now .pl-mk').getBoundingClientRect(); return [at.left + at.width / 2, at.top + at.height / 2]; });
      await page.mouse.move(spot[0], spot[1]);
      await sleep(300);
    }
    is('the circle turns on under the pointer', await page.evaluate(() => { const turn = document.querySelector('.pl-it.now .turn');
      return [getComputedStyle(turn).visibility, turn.getAnimations().map((run) => run.animationName + ' ' + run.playState).join(), document.querySelectorAll('.pl [data-mk]').length]; }), ['visible', 'pl-turn running', 0]);
    await page.mouse.move(2, 2);

    // An item is done: the same rows go on, and the list with them.
    await page.evaluate(() => { document.querySelector('.pl-it.now').dataset.mark = 'same'; window.__talk.push(window.__run('t2', 'Running the second test', false)); });
    seen = await put(WORK, 6);
    is('what the model runs is named', seen.sub, 'Running the second test');
    is('the row is the same one', await page.evaluate(() => document.querySelector('[data-mark]').className.includes('done')), true);
    await sleep(900);
    seen = await now();
    is('the list went on', [seen.seen, seen.first, seen.now, seen.struck], [10, 5, [7], 6]);
    await sleep(1200);
    is('the clock runs', ['6 s', '7 s'].includes((await now()).time), true);

    // The user reads up in it: it stays there until they are done, and the chat is followed on.
    await page.evaluate(() => { const view = document.querySelector('.pl-view'); view.dispatchEvent(new WheelEvent('wheel', { deltaY: -200, bubbles: true })); view.scrollTop = 0; });
    seen = await put(WORK, 7);
    await sleep(500);
    seen = await now();
    is('the list stays where the user scrolled it', [seen.first, await page.evaluate(() => stick)], [1, true]);
    is('a way back is shown', await page.evaluate(() => getComputedStyle(document.querySelector('.pl-back')).display), 'flex');
    await page.evaluate(() => document.querySelector('.pl-back').click());
    await sleep(600);
    // The end of the list is reached before two finished ones are all that stands above.
    is('and takes the user back', (await now()).first, 5);

    // Items are replaced, deleted and added.
    const texts = WORK.slice();
    await page.evaluate((texts) => {
      const list = window.__list(texts, 7);
      list.items[9].text = 'Check the page on a tablet';
      list.items.splice(11, 1);
      list.items.splice(9, 0, { number: 15, text: 'Ask for a second look', status: 'to_do', ms: 0 });
      window.__changed = list;
      window.__put(list);
    }, texts);
    await sleep(500);
    seen = await now();
    is('the items in their order', seen.texts.slice(8), ['Shorten the loading time of the start page', 'Ask for a second look', 'Check the page on a tablet', 'Update the list of changes', 'Build the packages', 'Write the release notes']);
    is('nothing of the old words is left', await page.evaluate(() => [document.querySelectorAll('.pl-t.leave').length, document.querySelectorAll('.pl-it').length]), [0, 14]);
    await picture('changed');

    // New messages and the questions of a plan come above it.
    await page.evaluate(() => {
      window.__talk.push(window.__said('a1', 'Assistant', 'Half of it is done.'), window.__said('u2', 'You', 'Go on.'));
      window.__put(window.__changed, { generating: false, ask: { id: 'k', plan: true, items: [{ question: 'Which one?', choices: ['a', 'b'] }] } });
      window.__put(window.__changed, { generating: false, ask: { id: 'k', plan: true, items: [{ question: 'Which one?', choices: ['a', 'b'] }] } });
    });
    seen = await now();
    is('it is still the last thing', [seen.last, await page.evaluate(() => el.col.lastElementChild.previousElementSibling.id)], [true, 'planask']);
    is('it is held while no answer is written', [seen.held, seen.sub, seen.time], [true, 'Waiting for your next message', '5 s']);
    await sleep(1200);
    is('and its clock stands', (await now()).time, '5 s');
    await picture('held');

    // Everything is done: it folds, and opens again.
    await page.evaluate(() => { window.__talk.splice(-2); });
    seen = await put(WORK, 14);
    is('the last item is seen struck through first', seen.over, false);
    await sleep(1700);
    seen = await now();
    is('the finished list is one line', [seen.over, seen.height, seen.count], [true, 0, 'All 14 done']);
    is('with the time of all of it', await page.evaluate(() => document.querySelector('.pl-all .pl-ms').textContent), '21 min');
    await page.evaluate(() => document.querySelector('.pl-all').click());
    await sleep(500);
    is('it opens again', [(await now()).height, (await now()).struck], [320, 14]);
    await put(WORK, 14);
    is('and stays open', await page.evaluate(() => document.querySelector('.pl').classList.contains('open')), true);
    await put(null, 0);
    is('no list, no block', await now(), null);
    // A short list, in a chat that is opened with all of it done.
    seen = await put(WORK.slice(0, 3), 3, { chat: { id: 'c2', title: 'Other', progress_list: null } });
    is('the state of the other chat has no list', seen, null);
    seen = await put(WORK.slice(0, 3), 3);
    is('a finished list that is opened is folded at once', [seen.over, seen.count], [true, 'All 3 done']);
    seen = await put(WORK.slice(0, 3), 1);
    await sleep(400);
    seen = await now();
    is('a list that has work again is open', [seen.over, seen.seen, seen.height], [false, 3, 120]);

    // On a phone.
    await page.setViewport({ width: 390, height: 800 });
    await put(WORK, 5);
    await sleep(500);
    seen = await now();
    is('on a phone', seen.seen, 10);
    is('nothing of it is wider than the chat', await page.evaluate(() => {
      const edge = el.col.getBoundingClientRect().right;
      return Array.from(document.querySelectorAll('.pl, .pl-it, .pl-t')).filter((one) => one.getBoundingClientRect().right > edge).length;
    }), 0);
    await picture('phone');
    await page.setViewport({ width: 900, height: 900 });

    if (corporate) {
      const moving = () => page.evaluate(() => ({ latest: window.__moving('.work-turn-latest'), main: window.__moving('.wtitle'), row: window.__moving('.wbtitle') }));
      const still = { latest: [], main: [], row: [] };
      await page.evaluate(() => { window.__talk = window.__talk.slice(0, 1); el.col.dataset.key = ''; window.__talk.push(window.__run('t1', 'Ran the first test', true)); window.__put(null); });
      is('a chat that is opened does not move', await moving(), still);
      await page.evaluate(() => { window.__talk.push(window.__run('t2', 'Running the second test', false)); window.__put(null); });
      is('new headings write themselves', await moving(), { latest: ['Running the second test'], main: ['Running the second test'], row: ['Running the second test'] });
      await sleep(550);
      await page.evaluate(() => window.__put(null));
      is('nothing moves when nothing changed', await moving(), still);
      await page.evaluate(() => { window.__talk[2] = window.__run('t2', 'Ran the second test', true); window.__put(null); });
      is('a heading that changes moves', await moving(), { latest: ['Ran the second test'], main: ['Ran the second test'], row: ['Ran the second test'] });
      await sleep(550);
      const writing = (head) => page.evaluate((head) => window.__put(null, { tool_previews: [{ ...window.__run('x', head, false).activity, id: 'stream:0', slot: 0 }] }), head);
      await writing('Editing src');
      await sleep(550);
      await writing('Editing src/export.rs');
      is('words that only grow stand still', await moving(), still);
    }
    await page.close();
  };
  await Promise.all(PAGES.flatMap((name) => [look(name, true), look(name, false)]));
  await browser.close();
  if (bad) { console.log(bad + ' fault(s)'); process.exit(1); }
  console.log('the progress list and the moving headings are right on ' + PAGES.length + ' page(s)');
})().catch((error) => { console.error(error); process.exit(1); });
