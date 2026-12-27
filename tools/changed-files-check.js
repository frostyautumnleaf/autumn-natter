// The files an answer changed, the branch at its end, checked in both pages with no engine behind them.
//
//   node changed-files-check.js [folder for pictures]      AN_PAGE=../web/page.html for one page
//
// What is checked, in each page and in both displays: the branch stands under the finished answer
// and not between two steps of the work; its counts, folders and leaves are those of the files; a
// folder and a file open and close, and stay as they were left when the chat is drawn again; the
// lines are asked for once, by the set and the path; one file, many files and files without lines;
// it grows only when the answer has just ended; a leaf sways under the pointer and stays in sight;
// nothing is wider than the chat, in every theme.
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(__dirname, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const file = (path, add, cut, what, plain) => ({ path, what: what || 'edited', add, cut, plain: !!plain });
const total = (files, more) => ({ files, more: more || 0, add: files.reduce((n, one) => n + one.add, 0), cut: files.reduce((n, one) => n + one.cut, 0) });
const MANY = Object.assign({ id: 's1' }, total([
  file('src/changes.rs', 412, 0, 'new'), file('src/engine.rs', 96, 14), file('src/store.rs', 9, 31), file('src/workspace.rs', 4, 22),
  file('frontend/changed-files.js', 187, 0, 'new'), file('frontend/index.html', 21, 3), file('web/page.html', 21, 3),
  file('tests/data/export of empty tables/with a rather long folder name/expected.json', 8, 0), file('README.md', 0, 6),
  file('docs/branch.png', 0, 0, 'new', true), file('docs/old.md', 0, 18, 'deleted')]));
const ONE = Object.assign({ id: 's2' }, total([file('src/deep/engine.rs', 3, 1)]));
const CROWD = Object.assign({ id: 's3' }, total(Array.from({ length: 90 }, (_, n) => file(n < 60 ? 'big/f' + n + '.txt' : 'd' + n + '/a.txt', 100 - n, n % 7)), 12));

// ---- in the page

function setUp(corporate) {
  document.body.classList.remove('home');
  window.post = () => Promise.resolve({});
  window.__asked = [];
  const real = window.fetch;
  window.fetch = (url, more) => {
    if (!String(url).startsWith('/api/workspace')) { return real ? real(url, more) : Promise.reject(new Error('no')); }
    const asked = new URLSearchParams(String(url).split('?')[1]);
    window.__asked.push([asked.get('what'), asked.get('chat'), asked.get('path')]);
    const answer = window.__none ? { ok: false, status: 'The lines of this change were not kept' }
      : { ok: true, left: 40, lines: [[' ', 10, 10, 'fn one() {'], ['-', 11, null, '    old();'], ['+', null, 11, '    new(' + 'x'.repeat(200) + ');'],
        [' ', 12, 12, '}'], ['@', null, null, ''], [' ', 80, 80, '<b>not a mark</b>'], ['+', null, 81, 'last']] };
    return new Promise((r) => setTimeout(() => r({ json: () => Promise.resolve(answer) }), 30));
  };
  const said = (id, role, body, more) => Object.assign({ id, role, body, when: '10:00', when_secs: 1000, when_full: '', tool: '', tool_name: '',
    mono: false, failed: false, reasoning: '', reasoning_ms: 0, attachments: [], work: [], work_head: '', thought_offsets: [] }, more);
  const block = (id) => ({ head: 'Ran the build', lines: [], tool: 'run_terminal', id, call_id: id, done: true, failed: false, adds: 0, cuts: 0,
    command: 'cargo build', file: '', output: 'ok', sub: [], line: false, group: false });
  window.__talk = (changes) => [said('u1', 'You', 'Add the export.'),
    said('t1', 'Tool', 'cargo build', { tool: 'ok', tool_name: 'run_terminal', summary: 'Ran the build', activity: corporate ? block('t1') : null, changes }),
    said('a1', 'Assistant', 'The export is ready.')];
  window.__put = (changes, more, extra) => {
    const state = Object.assign({
      chatting: { collapse_thinking: true, grow_thinking: true, tools_in_thinking: true, collapse_tools: true, corporate, send_anim: false },
      chat: { id: 'c1', title: 'Export' }, messages: window.__talk(changes).concat(extra || []), model: { id: 'm', name: 'Model', kind: 'text' },
      context: { total: 0, used: 0 }, repository: { id: '', name: '' }, repositories: [], models: [], handoffs: [], compaction: {},
      generating: false, live: '', reasoning: '', live_tools: [], tool_previews: [], live_work: [], live_work_head: '' }, more);
    cur = state;
    readChatting(state);
    window.autumnChanges.told(state);
    drawThread(state);
    return window.__look();
  };
  window.__look = () => {
    const node = document.querySelector('.cf');
    if (!node) { return null; }
    const words = (one) => one.textContent.replace(/\s+/g, ' ').trim();
    const edge = el.col.getBoundingClientRect().right + 1;
    return { many: document.querySelectorAll('.cf').length, top: words(node.querySelector('.cf-top')),
      dirs: Array.from(node.querySelectorAll('.cf-dir')).map(words), files: Array.from(node.querySelectorAll('.cf-file')).map(words),
      leaves: node.querySelectorAll('.cf-leaf').length, grows: node.classList.contains('new'), open: node.querySelectorAll('.cf-diff').length,
      wide: Array.from(node.querySelectorAll('button, .cf-diff, .cf-nums')).filter((one) => one.getBoundingClientRect().right > edge).length,
      after: Array.from(el.col.querySelectorAll('*')).filter((one) => !one.childElementCount && words(one) === 'The export is ready.')
        .every((one) => one.getBoundingClientRect().bottom <= node.getBoundingClientRect().top) };
  };
  window.__press = (name) => {
    const one = Array.from(document.querySelectorAll('.cf button')).find((one) => one.dataset.name === name);
    one.focus();
    one.click();
  };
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
    for (const [part, script] of [['autumnWelcome', 'welcome.js'], ['autumnHeading', 'message-heading.js'], ['autumnProgress', 'progress-list.js'], ['autumnChanges', 'changed-files.js']]) {
      if (!await page.evaluate((part) => !!window[part], part)) { await page.addScriptTag({ path: path.join(root, 'frontend', script) }); }
    }
    await page.evaluate(setUp, corporate);
    const put = (changes, more, extra) => page.evaluate((c, m, e) => window.__put(c, m, e), changes, more, extra);
    const press = async (name) => { await page.evaluate((name) => window.__press(name), name); await sleep(80); return page.evaluate(() => window.__look()); };

    is('nothing changed, no branch', await put(null), null);
    is('no branch while the answer goes on', await put(MANY, { generating: true }), null);
    let seen = await put(MANY);
    is('one branch, under the answer', [seen.many, seen.after], [1, true]);
    is('it grows when the answer has just ended', seen.grows, true);
    is('the count of all of it', seen.top, 'Changed 11 files+758\u221297');
    is('the folders, the biggest open', seen.dirs, ['src', 'frontend2 files+208\u22123', 'docs2 files\u221218']);
    is('the files on the branch', seen.files, ['changes.rsnew+412', 'engine.rs+96\u221214', 'store.rs+9\u221231', 'workspace.rs+4\u221222',
      'web/page.html+21\u22123', 'tests/data/export of empty tables/with a rather long folder name/expected.json+8', 'README.md\u22126']);
    is('a leaf for each', [seen.leaves, seen.wide], [7, 0]);
    await sleep(1400);
    await picture('many');
    is('it is done growing', await page.evaluate(() => document.querySelector('.cf').classList.contains('new')), false);
    const leaves = await page.evaluate(() => Array.from(document.querySelectorAll('.cf-leaf')).slice(0, 3).map((one) => [getComputedStyle(one).color, one.querySelector('.blade').getBoundingClientRect().width]));
    is('more lines, a bigger leaf', leaves[0][1] > leaves[1][1] && leaves[1][1] > leaves[2][1], true);
    is('more taken out, another colour', new Set(leaves.map((one) => one[0])).size, 3);

    // Under the pointer a leaf sways, and nothing else takes its place.
    // The time of a message opens under the pointer and moves what stands below it, so it is aimed at twice.
    for (let n = 0; n < 2; n++) {
      const spot = await page.evaluate(() => { const at = document.querySelector('.cf-leaf').getBoundingClientRect(); return [at.left + at.width / 2, at.top + at.height / 2]; });
      await page.mouse.move(spot[0], spot[1]);
      await sleep(300);
    }
    is('a leaf under the pointer', await page.evaluate(() => { const one = document.querySelector('.cf-leaf');
      return [getComputedStyle(one.querySelector('.blade')).visibility, one.getAnimations().map((run) => run.animationName).join(), document.querySelectorAll('.cf [data-mk]').length]; }), ['visible', 'cf-sway', 0]);
    await page.mouse.move(2, 2);

    // A folder, a file, and the lines of it.
    seen = await press('dir docs');
    is('a folder opens', seen.files.slice(-3), ['branch.pngnew picture', 'tests/data/export of empty tables/with a rather long folder name/expected.json+8', 'README.md\u22126']);
    await page.evaluate(() => { el.thread.scrollTop = 0; });
    seen = await press('file src/engine.rs');
    is('its lines are asked for by set and path', await page.evaluate(() => window.__asked), [['changed', 'c1', 's1\nsrc/engine.rs']]);
    is('the lines stand under the file', await page.evaluate(() => [document.querySelector('.cf-lines').previousElementSibling.dataset.name,
      Array.from(document.querySelectorAll('.cf-diff .cf-ln, .cf-diff .cf-gap')).map((one) => one.textContent.replace(/x{9,}/, '..'))]),
    ['file src/engine.rs', ['10fn one() {', '11\u2212    old();', '11+    new(..);', '12}', '\u22ef 67 lines that did not change', '80<b>not a mark</b>', '81+last', '\u22ef 40 more changed lines']]);
    is('a long line is scrolled in its box', [seen.wide, await page.evaluate(() => { const room = document.querySelector('.cf-room'); return room.scrollWidth > room.clientWidth && document.documentElement.scrollWidth <= innerWidth; })], [0, true]);
    is('the button keeps the keyboard', await page.evaluate(() => document.activeElement.dataset.name), 'file src/engine.rs');
    is('the chat stays where it is read', await page.evaluate(() => el.thread.scrollTop), 0);
    await picture('lines');
    // The chat is drawn again with something new in it, and the branch is as it was left.
    const more = [{ id: 'u2', role: 'You', body: 'Thanks.', when: '10:01', when_secs: 1001, when_full: '', tool: '', tool_name: '', attachments: [], work: [], thought_offsets: [] }];
    seen = await put(MANY, { generating: true }, more);
    await sleep(60);
    is('it is left as it was', [seen.open, seen.dirs.length, seen.files.length, seen.grows, (await page.evaluate(() => window.__asked)).length], [1, 3, 9, false, 1]);
    seen = await press('file docs/branch.png');
    is('a picture has no lines', await page.evaluate(() => Array.from(document.querySelectorAll('.cf-word')).map((one) => one.textContent)), ['A picture has no lines to compare.']);
    seen = await press('file src/engine.rs');
    is('a file closes', seen.open, 1);
    seen = await press('top');
    is('all of it folds', [seen.top, seen.files.length, seen.dirs.length], ['Changed 11 files+758\u221297', 0, 0]);
    seen = await press('top');
    is('and opens as it was', [seen.files.length, seen.open], [9, 1]);

    // One file is one line. Lines that were not kept say so.
    await page.evaluate(() => { window.__none = true; });
    seen = await put(ONE, { chat: { id: 'c2', title: 'Other' } });
    is('one file', [seen.top, seen.files.length, seen.grows], ['Changed engine.rs+3\u22121', 0, false]);
    seen = await press('top');
    is('lines that are not there', await page.evaluate(() => document.querySelector('.cf-word').textContent), 'The lines of this change were not kept');
    await page.evaluate(() => { window.__none = false; });
    await press('top');
    await press('top');
    is('are asked for again', await page.evaluate(() => document.querySelectorAll('.cf-ln').length), 6);
    await picture('one');

    // Two sets of one answer, after a restart of the program, are one branch.
    seen = await page.evaluate((a, b) => {
      const talk = window.__talk;
      window.__talk = (changes) => { const all = talk(changes); all.splice(1, 0, Object.assign({}, all[1], { id: 't0', changes: b })); return all; };
      const made = window.__put(a, { chat: { id: 'c3', title: 'Third' } });
      window.__talk = talk;
      return made;
    }, ONE, Object.assign({}, MANY, { id: 's9', files: [file('src/deep/engine.rs', 2, 2), file('a.txt', 1, 0)], more: 0, add: 3, cut: 2 }));
    is('two sets are put together', [seen.top, seen.files], ['Changed 2 files+6\u22123', ['src/deep/engine.rs+5\u22123', 'a.txt+1']]);

    // A crowd waits behind a button.
    seen = await put(CROWD, { chat: { id: 'c4', title: 'Crowd' } });
    is('many files', [seen.top.slice(0, 17), seen.dirs, seen.files.length], ['Changed 102 files', ['big60 files+4,230\u2212174'], 13]);
    is('the rest is offered', await page.evaluate(() => Array.from(document.querySelectorAll('.cf-more')).map((one) => one.textContent)), ['Show 29 more']);
    seen = await press('dir big');
    is('a big folder too', [seen.files.length, await page.evaluate(() => Array.from(document.querySelectorAll('.cf-more')).map((one) => one.textContent))], [53, ['Show 20 more', 'Show 29 more']]);
    seen = await press('more big');
    seen = await press('more ');
    is('all of them', [seen.files.length, await page.evaluate(() => document.querySelector('.cf-more').textContent)], [90, 'and 12 more files']);

    // On a phone and in every theme.
    await page.setViewport({ width: 390, height: 800 });
    await page.evaluate(() => { if (document.body.classList.contains('sideopen')) { document.getElementById('sidebtn').click(); } });
    await sleep(500);
    seen = await put(MANY);
    is('on a phone', [seen.wide, await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)], [0, true]);
    await picture('phone');
    await page.setViewport({ width: 900, height: 900 });
    for (const theme of ['light', 'dark', 'silver', 'corporate', 'neon', 'quiet', 'terminal', 'panels', 'bark', 'ledger']) {
      await page.evaluate((theme) => showTheme(theme), theme);
      seen = await put(MANY);
      is('in ' + theme, [seen.files.length, seen.wide], [9, 0]);
      if (process.argv[2]) { await press('file src/engine.rs'); }
      await picture('theme-' + theme);
      if (process.argv[2]) { await press('file src/engine.rs'); }
    }
    await page.close();
  };
  await Promise.all(PAGES.flatMap((name) => [look(name, true), look(name, false)]));
  await browser.close();
  if (bad) { console.log(bad + ' fault(s)'); process.exit(1); }
  console.log('the branch of changed files is right on ' + PAGES.length + ' page(s)');
})().catch((error) => { console.error(error); process.exit(1); });
