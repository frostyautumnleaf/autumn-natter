// What the model does before the first word of an answer - it loads, it reads - checked in both pages
// with no engine behind them.
//
//   node reading-status-check.js [folder for pictures]      AN_PAGE=../web/page.html for one page
//
// What is checked, in each page, in both displays, and in the twig and the simple form: the words and
// the number of every situation; the number counts once for all images and the words; the images and the
// words of the message are uncovered as far as the reading is, and whole again afterwards; where the row
// stands (the end of the chat, the message, the heading of the work); a reading that is over at once
// shows no row; the row goes when the first word is there, the reading is stopped or another chat is
// opened; nothing is wider than the chat, in every theme and in a narrow window.
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(__dirname, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const THEMES = ['', 'dark', 'dark silver', 'dark corporate', 'dark neon', 'flat look-quiet', 'flat look-terminal', 'flat look-panels', 'flat look-bark', 'flat look-ledger'];

// ---- in the page

function setUp(corporate, simple) {
  document.body.classList.remove('home');
  window.post = () => Promise.resolve({});
  const paint = (a, b) => 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240"><rect width="240" height="240" fill="'
    + a + '"/><circle cx="120" cy="100" r="70" fill="' + b + '"/><rect x="108" y="150" width="24" height="80" fill="#4d3626"/></svg>');
  const held = typeof attPics !== 'undefined' ? attPics : attUrls;
  held.p1 = paint('#b9cfd8', '#e3b73c'); held.p2 = paint('#e6c9a0', '#c2401c'); held.p3 = paint('#9fb7c4', '#c9912c');
  const said = (id, role, body, more) => Object.assign({ id, role, body, when: '10:00', when_secs: 1000, when_full: '', tool: '', tool_name: '',
    mono: false, failed: false, reasoning: '', reasoning_ms: 0, attachments: [], work: [], work_head: '', thought_offsets: [] }, more);
  const block = (id) => ({ head: 'Read 3 files', lines: [], tool: 'read_file', id, call_id: id, done: true, failed: false, adds: 0, cuts: 0,
    command: '', file: 'a.txt', output: 'ok', sub: [], line: false, group: false });
  const pic = (id) => ({ id, name: 'garden-' + id + '.jpg', mime: 'image/jpeg', image: true });
  window.__chats = {
    text: [said('u1', 'You', 'Make this letter half as long, and keep the part about the heating.')],
    images: [said('u1', 'You', 'Which of these three trees is the maple?', { attachments: [pic('p1'), pic('p2'), pic('p3')] })],
    results: [said('u1', 'You', 'Why does the test fail?'),
      said('t1', 'Tool', 'a.txt', { tool: 'ok', tool_name: 'read_file', summary: 'Read 3 files', activity: corporate ? block('t1') : null })],
    more: [said('u1', 'You', 'Tell me a story.'), said('a1', 'Assistant', 'It was a dark night.')]
  };
  window.__put = (chat, progress, more) => {
    const state = Object.assign({
      chatting: { collapse_thinking: true, grow_thinking: true, tools_in_thinking: true, collapse_tools: true, corporate, send_anim: false, simple_reading: simple },
      chat: { id: chat, title: 'Export' }, messages: window.__chats[chat], model: { id: 'm', name: 'Model', kind: 'text' },
      context: { total: 0, used: 0 }, repository: { id: '', name: '' }, repositories: [], models: [], handoffs: [], compaction: {},
      generating: true, live: '', reasoning: '', live_tools: [], tool_previews: [], live_work: [], live_work_head: '',
      progress: Object.assign({ active: !!progress, percent: 0, what: 'text', image: 0, images: 0 }, progress || {}) }, more);
    cur = state;
    readChatting(state);
    drawThread(state);
  };
  window.__look = () => {
    const words = (one) => one ? one.textContent.replace(/\s+/g, ' ').trim() : '';
    const row = document.querySelector('.rd:not(.leaves)');
    const edge = el.thread.getBoundingClientRect().right;
    const message = document.querySelector('.turn.t-you .bubble');
    return { rows: document.querySelectorAll('.rd:not(.leaves)').length, falls: document.querySelectorAll('.rd.leaves').length,
      words: row ? words(row.querySelector('.rd-said > span')) : '', number: row ? words(row.querySelector('.rd-num')) : '',
      place: !row ? '' : row.id === 'reading' ? 'end' : row.classList.contains('head') ? 'head' : row.classList.contains('rd-cap') ? 'message' : '?',
      last: row && row.id === 'reading' ? !row.nextElementSibling || row.nextElementSibling.id === 'progresslist' : null,
      leaves: row ? Array.from(row.querySelectorAll('.leaf')).filter((one) => Number(one.style.opacity) > 0).length : 0,
      twig: !!(row && row.querySelector('.twig')),
      pics: Array.from(message.querySelectorAll('.part.image')).map((one) => one.classList.contains('rd-pic') ? Number(one.style.getPropertyValue('--rd')) : 1),
      lit: (message.querySelector('.rd-on') || message.querySelector('.body')).textContent, text: message.querySelector('.body').textContent,
      // Words painted with a background are not seen at all where the background is missing, and the
      // cover of an image has the corners of the image.
      unseen: Array.from(document.querySelectorAll('.rd-fill')).filter((one) => getComputedStyle(one).backgroundImage === 'none').length,
      corners: Array.from(document.querySelectorAll('.rd-pic')).filter((one) => getComputedStyle(one.querySelector('.pic')).borderRadius !== getComputedStyle(one.querySelector('.veil')).borderRadius).length,
      latest: words(document.querySelector('.rd-head > .work-turn-latest')),
      wide: Array.from(document.querySelectorAll('.rd *')).filter((one) => one.getBoundingClientRect().right > edge + 1).length,
      tall: el.thread.scrollHeight };
  };
}

// ---- outside

(async () => {
  const shots = process.argv[2];
  const browser = await puppeteer.launch({ headless: true, executablePath: process.env.AN_CHROME || undefined, args: ['--no-sandbox', '--allow-file-access-from-files'] });
  const faults = [];
  let checks = 0;
  async function one(file, corporate, simple) {
    const name = path.basename(file, '.html') + (corporate ? ' corporate' : ' plain') + (simple ? ' simple' : ' twig');
    const ok = (good, what, saw) => { checks++; if (!good) { faults.push(name + ': ' + what + (saw === undefined ? '' : ', but ' + JSON.stringify(saw))); } };
    const page = await browser.newPage();
    page.on('pageerror', (e) => faults.push(name + ': the page failed: ' + e.message));
    await page.setViewport({ width: 1100, height: 700 });
    await page.evaluateOnNewDocument(() => {
      window.fetch = () => new Promise(() => {});
      window.__TAURI__ = { core: { invoke: () => new Promise(() => {}) }, event: { listen: () => Promise.resolve(() => {}) } };
    });
    await page.goto('file://' + file, { waitUntil: 'domcontentloaded' });
    await sleep(300);
    // The browser page asks the program for its scripts; opened as a file it has none beside it.
    for (const [part, script] of [['autumnWelcome', 'welcome.js'], ['autumnHeading', 'message-heading.js'], ['autumnProgress', 'progress-list.js'], ['autumnChanges', 'changed-files.js'], ['autumnReading', 'reading-status.js']]) {
      if (!await page.evaluate((part) => !!window[part], part)) { await page.addScriptTag({ path: path.join(root, 'frontend', script) }); }
    }
    await page.evaluate(setUp, corporate, simple);
    const put = async (chat, progress, more, wait) => { await page.evaluate((c, p, m) => window.__put(c, p, m), chat, progress, more || {}); await sleep(wait === undefined ? 1000 : wait);
      return page.evaluate(() => window.__look()); };
    const shot = async (what) => { if (shots) { await page.screenshot({ path: path.join(shots, 'rs-' + name.replace(/ /g, '-') + '-' + what + '.png') }); } };
    await page.evaluate(() => { document.body.className = 'flat look-bark'; });

    // A reading that is over at once shows no row, and the message is whole again.
    let saw = await put('text', { percent: 10 }, {}, 80);
    ok(saw.rows === 0 && saw.lit.length < saw.text.length, 'a reading of a moment should only dim the message', saw);
    saw = await put('text', null, { live: 'Here' }, 500);
    ok(saw.rows === 0 && saw.falls === 0 && saw.lit === saw.text, 'the message should be whole after it', saw);

    // The model loads, then it reads: one row, and the message lights up only while it is read.
    saw = await put('text', null, { loading: { percent: 42 } });
    ok(saw.words === 'Loading the model' && saw.number === '42%', 'the loading should be told', saw);
    ok(saw.leaves === 0 && saw.lit === '', 'nothing is read while the model loads', saw);
    ok(saw.place === (simple ? 'message' : 'end') && saw.twig === !simple, 'the row stands in the wrong place', saw);
    await shot('load');
    saw = await put('text', null, {}, 100);
    ok(saw.rows === 1, 'the row should stay in the moment between loading and reading', saw);
    saw = await put('text', { percent: 60 });
    ok(saw.words === 'Reading text' && saw.number === '60%' && saw.rows === 1, 'the reading of the text should be told', saw);
    ok(saw.text === 'Make this letter half as long, and keep the part about the heating.', 'the words of the message changed', saw);
    ok(Math.abs(saw.lit.length / saw.text.length - 0.6) < 0.15 && !/\S$/.test(saw.lit + (saw.text[saw.lit.length] === ' ' ? ' ' : '')), 'the words should light up as far as it is', saw);
    ok(simple || saw.leaves > 4, 'the twig should have leaves', saw);
    ok(saw.place !== 'end' || saw.last, 'the row should stand at the end', saw);
    await shot('text');
    const before = saw.tall;
    saw = await put('text', { active: false, percent: 100 }, { live: 'Here' }, 150);
    ok(saw.rows === 0 && saw.lit === saw.text && (simple || saw.falls === 1), 'the first word should end it', saw);
    ok(await page.evaluate(() => { const gone = document.getElementById('reading-gone'); return !gone || gone.getBoundingClientRect().top >= el.col.querySelector('[data-mid="live"]').getBoundingClientRect().bottom - 1; }),
      'the leaves should fall under the words');
    await shot('fall');
    await sleep(700);
    saw = await page.evaluate(() => window.__look());
    ok(saw.falls === 0 && saw.tall <= before, 'the leaves should be gone', saw);

    // A load that nobody tells of has no number.
    saw = await put('more', null, { loading: { percent: null } });
    ok(saw.words === 'Loading the model' && saw.number === '' && saw.place === 'end', 'a load without a number', saw);

    // The images one after the other, then the words: one count for all.
    saw = await put('images', { percent: 0, what: 'images', images: 3 });
    ok(saw.words === 'Reading 3 images' && saw.number === '0%' && saw.pics.every((n) => n === 0), 'before the server tells which image', saw);
    saw = await put('images', { percent: 50, what: 'images', image: 2, images: 3 });
    ok(saw.words === 'Reading image 2 of 3' && saw.number === '42%', 'the second image', saw);
    ok(saw.pics[0] === 1 && Math.abs(saw.pics[1] - 0.5) < 0.02 && saw.pics[2] === 0 && saw.lit === '', 'the images should be uncovered as far as it is', saw);
    await shot('images');
    if (shots && !simple && corporate) {
      for (const theme of THEMES) { await page.evaluate((t) => { document.body.className = t + ' corpwork'; }, theme); await sleep(80); await shot('theme-' + (theme || 'light').replace(/ /g, '-')); }
      await page.evaluate(() => { document.body.className = 'flat look-bark corpwork'; });
    }
    saw = await put('images', { percent: 50 });
    ok(saw.words === 'Reading text' && saw.number === '92%' && saw.pics.every((n) => n === 1) && saw.lit.length > 0 && saw.lit.length < saw.text.length, 'the words after the images', saw);
    saw = await put('images', null, { generating: false });
    ok(saw.rows === 0 && saw.falls === 0 && saw.lit === saw.text && saw.pics.every((n) => n === 1), 'a stopped reading should leave nothing', saw);
    // A server that tells one number for all of it.
    saw = await put('images', { percent: 50, what: 'images', images: 3 });
    ok(saw.words === 'Reading 3 images' && saw.number === '50%' && saw.pics[0] === 1 && Math.abs(saw.pics[1] - 0.8) < 0.02 && saw.pics[2] === 0, 'one number for three images', saw);

    // The results of calls: in the heading while the block is shut, at the end while it is open.
    saw = await put('results', { percent: 67 });
    ok(saw.words === 'Reading the results' && saw.number === '67%' && saw.place === 'head' && saw.rows === 1, 'the results should be told in the heading', saw);
    ok(saw.lit === saw.text, 'the message was read before the results', saw);
    ok(saw.unseen === 0 && (!corporate || saw.latest === 'Read 3 files'), 'what was read should light up in the heading', saw);
    await shot('results');
    await page.click('.work-turn-head');
    saw = await put('results', { percent: 70 });
    ok(saw.place === 'end' && saw.rows === 1 && saw.last, 'an open block should have the row at the end', saw);
    await page.click('.work-turn-head');
    saw = await put('results', { percent: 75 });
    ok(saw.place === 'head' && saw.rows === 1, 'a block that was shut again', saw);
    saw = await put('results', null, { reasoning: 'So.' }, 900);
    ok(saw.rows === 0 && saw.falls === 0 && !(await page.$('.rd-head, .rd-own, .rd-fill')), 'the heading should be as it was', saw);

    // The summary of a chat, and an answer that goes on.
    saw = await put('more', { percent: 30 }, { summarising: true });
    ok(saw.words === 'Reading the chat for a summary' && saw.place === 'end' && saw.lit === saw.text, 'the summary should be told at the end', saw);
    ok(await page.evaluate(() => document.body.classList.contains('rd-sums')), 'the pen waits until the reading is done');
    await shot('summary');
    saw = await put('more', { percent: 30 });
    ok(saw.words === 'Reading text' && saw.place === 'end' && saw.lit === saw.text && !(await page.evaluate(() => document.body.classList.contains('rd-sums'))), 'an answer that goes on', saw);

    // Another chat is opened while this one is read.
    saw = await put('text', null, { generating: false }, 50);
    ok(saw.rows === 0 && saw.falls === 0 && saw.lit === saw.text, 'another chat should not carry the row along', saw);

    // Narrow, and in every theme: nothing over the edge.
    for (const width of [1100, 390]) {
      await page.setViewport({ width, height: 700 });
      for (const chat of ['text', 'images', 'results']) {
        await put('more', null, { generating: false }, 20);
        for (const theme of width === 390 ? THEMES : [THEMES[8]]) {
          await page.evaluate((t, c) => { document.body.className = t + (c ? ' corpwork' : ''); }, theme, corporate);
          saw = await put(chat, { percent: 55, what: chat === 'images' ? 'images' : 'text', image: chat === 'images' ? 2 : 0, images: chat === 'images' ? 3 : 0 }, {}, 60);
          if (saw.rows === 0) { await sleep(420); saw = await page.evaluate(() => window.__look()); }
          ok(saw.rows === 1 && saw.wide === 0 && saw.unseen === 0 && saw.corners === 0, chat + ' at ' + width + ' in ' + (theme || 'light'), saw);
        }
        if (width === 390) { await page.evaluate((c) => { document.body.className = 'flat look-bark' + (c ? ' corpwork' : ''); }, corporate); await sleep(700); await shot('narrow-' + chat); }
      }
    }
    await page.close();
  }
  const all = [];
  for (const file of PAGES) { for (const corporate of [true, false]) { for (const simple of [false, true]) { all.push(one(file, corporate, simple)); } } }
  await Promise.all(all);
  await browser.close();
  if (faults.length) { console.error(faults.join('\n')); console.error(faults.length + ' of ' + checks + ' checks failed'); process.exit(1); }
  console.log('the reading before an answer is told right, ' + checks + ' checks');
})().catch((e) => { console.error(e); process.exit(1); });
