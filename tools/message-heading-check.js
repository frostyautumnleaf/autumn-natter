// The heading over the chat, checked in both pages with no engine behind them.
//
//   node message-heading-check.js            AN_PAGE=web/page.html for one page
//
// What is checked, in each page: the message being read and its count follow the scroll of the chat; the two
// steps, Alt+Up and Alt+Down, the strip and the list bring a message up; the list finds words of the messages, of
// the answers and names of files; Escape closes the list without reaching the composer; the row takes a place of
// its own above the chat; a failed answer is red and tools make no message; one message, the setting off and the
// first screen show no heading; a long chat and a phone hold it without a scroll sideways.
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(__dirname, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function talk(many) {
  const messages = [];
  const now = Math.floor(Date.now() / 1000);
  const add = (id, role, body, n, more) => messages.push(Object.assign({ id, role, body, when: '12:' + String(n % 60).padStart(2, '0'),
    when_secs: now - (many - n) * 5400, when_full: '', tool: '', mono: false, failed: false, reasoning: '', reasoning_ms: 0, attachments: [] }, more));
  const words = 'A paragraph of this answer, long enough to take a few lines of the chat and to be scrolled through. ';
  for (let n = 1; n <= many; n++) {
    add('u' + n, 'You', 'Question ' + n + ' about `thing' + n + '`', n, n === 2 ? { attachments: [
      { id: 'a1', name: 'cat.png', mime: 'image/png', image: true }, { id: 'a2', name: 'budget.csv', mime: 'text/csv', image: false }] } : {});
    if (n === 3) { add('n3', 'Note', 'The server went away.', n, { failed: true }); continue; }
    add('m' + n, 'Assistant', (n === 5 ? 'The word walrus is only here.\n\n' : '') + (words.repeat(3) + '\n\n').repeat(n === many ? 1 : 4), n);
  }
  return messages;
}

function put(messages, more) {
  document.body.classList.remove('home');
  window.__state = Object.assign({ chatting: { userline: true, send_anim: false }, chat: { id: 'c1', title: 'Long', home: false },
    messages, model: { id: 'm', name: 'Model', kind: 'text' }, context: { total: 0, used: 0 }, repository: { id: '', name: '' }, repositories: [], models: [], handoffs: [], compaction: {}, generating: false, live: '', reasoning: '', live_tools: [] }, more);
  readChatting(window.__state);
  drawThread(window.__state);
  window.autumnHeading.draw(window.__state);
  stick = true;
  el.thread.scrollTop = el.thread.scrollHeight;
}

function read() {
  const q = (s) => document.querySelector(s);
  const now = q('.mh-one.now');
  return { shown: !!q('#msghead').offsetParent, said: (q('.mh-said') || {}).textContent, count: (q('.mh-count') || {}).textContent,
    bars: document.querySelectorAll('.mh-strip i').length, bad: document.querySelectorAll('.mh-strip i.bad').length,
    at: [...document.querySelectorAll('.mh-strip i')].findIndex((b) => b.classList.contains('now')),
    open: !!q('.mh-list') && !q('.mh-list').classList.contains('hidden'), hits: (q('.mh-hits') || {}).textContent,
    rows: [...document.querySelectorAll('.mh-one')].map((r) => r.dataset.id), now: now && now.dataset.id,
    marks: [...document.querySelectorAll('.mh-one mark')].map((m) => m.textContent), focus: document.activeElement.className,
    under: Math.round(q('#msghead').getBoundingClientRect().bottom - q('#stage').getBoundingClientRect().top),
    wide: Math.max(q('#msghead').scrollWidth, q('#msghead').offsetWidth) - innerWidth };
}
function off(id) { return Math.round(el.col.querySelector('[data-mid="' + id + '"]').getBoundingClientRect().top - el.thread.getBoundingClientRect().top); }

async function one(browser, file) {
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 800 });
  let bad = 0;
  const is = (good, what, got) => { if (!good) { bad++; console.log('  ERROR: ' + what + ' ' + JSON.stringify(got)); } };
  page.on('pageerror', (e) => is(false, 'the page faulted:', e.stack));
  await page.evaluateOnNewDocument('window.talk=' + talk + ';window.put=' + put + ';window.read=' + read + ';window.off=' + off);
  await page.goto('file://' + file, { waitUntil: 'domcontentloaded' });
  // The browser page asks the program for its scripts; opened as a file it has none beside it.
  if (!await page.evaluate(() => !!window.autumnHeading)) { await page.addScriptTag({ path: path.join(__dirname, '..', 'frontend', 'message-heading.js') }); }
  const see = async (wait = 220) => { await sleep(wait); return page.evaluate(() => read()); };
  const alt = async (key) => { await page.keyboard.down('Alt'); await page.keyboard.press(key); await page.keyboard.up('Alt'); };

  await page.evaluate(() => put(talk(30)));
  let s = await see(900);
  is(s.shown && s.said === 'Question 30 about thing30' && s.count === '30 of 30', 'the end of the chat is the newest message', s);
  is(s.bars === 30 && s.bad === 1 && s.at === 29, 'a bar for each message, one failed', s);
  is(s.under === 0, 'the heading stands above the chat, not over it', s.under);

  await page.click('.mh-step'); s = await see();
  is(s.count === '29 of 30', 'the step before', s);
  await alt('ArrowUp'); s = await see();
  is(s.count === '28 of 30' && Math.abs(await page.evaluate(() => off('u28')) - 16) < 30, 'Alt+Up', s);
  await alt('ArrowDown'); await alt('ArrowDown'); s = await see();
  is(s.count === '30 of 30', 'Alt+Down', s);

  // A scroll of the user's own decides again what is read, also with the keys, and Up then goes to the start of it.
  await sleep(700);
  await page.evaluate(() => { el.thread.scrollTop += off('u10') + 200; }); s = await see();
  is(s.count === '10 of 30', 'the heading follows the scroll', s);
  await alt('ArrowUp'); s = await see();
  is(s.count === '10 of 30' && Math.abs(await page.evaluate(() => off('u10')) - 16) < 30, 'Up goes first to the start of the message', s);

  const strip = await (await page.$('.mh-strip')).boundingBox();
  await page.mouse.move(strip.x + strip.width * 1.5 / 30, strip.y + 6); await sleep(60);
  const card = await page.evaluate(() => { const c = document.querySelector('.mh-card'); return c.classList.contains('hidden') ? '' : c.textContent; });
  is(/Question 2 .*message 2 of 30, with 1 picture and 1 file/.test(card), 'the card of a bar', card);
  await page.mouse.click(strip.x + strip.width * 1.5 / 30, strip.y + 6); s = await see();
  is(s.count === '2 of 30', 'a click on the strip', s);

  // The list.
  await page.mouse.move(640, 500);
  await page.click('.mh-now'); s = await see();
  is(s.open && s.rows.length === 30 && s.now === 'u2' && s.focus === 'txt', 'the list opens at the message being read', s);
  await page.keyboard.type('walrus'); s = await see(80);
  is(s.rows.join() === 'u5' && s.marks.join() === 'walrus' && s.hits === '1 of 30', 'a word of an answer is found', s);
  await page.keyboard.press('Enter'); s = await see();
  is(!s.open && s.count === '5 of 30', 'Enter goes to it', s);
  await page.click('.mh-now'); await page.keyboard.type('budget'); s = await see(80);
  is(s.rows.join() === 'u2', 'the name of a file is found', s.rows);
  await page.evaluate(() => { document.querySelector('.mh-list .txt').value = ''; }); await page.keyboard.type('zzz'); s = await see(80);
  is(s.rows.length === 0 && await page.$('.mh-none'), 'nothing found is said', s.rows);
  await page.evaluate(() => { window.__esc = 0; window.addEventListener('keydown', (e) => { if (e.key === 'Escape') { window.__esc++; } }); });
  await page.keyboard.press('Escape'); s = await see(60);
  is(!s.open && s.focus === 'mh-now' && await page.evaluate(() => window.__esc) === 0, 'Escape closes the list and is kept', s);
  await page.click('.mh-now'); await page.keyboard.press('ArrowDown'); await page.keyboard.press('Enter'); s = await see();
  is(s.count === '6 of 30', 'the arrow keys start at the message being read', s);
  await page.click('.mh-now'); await page.mouse.click(640, 700); s = await see(60);
  is(!s.open, 'a click outside closes the list', s.open);

  // An answer that arrives keeps the chat where the user reads, and the open list keeps its search.
  await page.click('.mh-now'); await page.keyboard.type('question 1');
  await page.evaluate(() => { const m = talk(31); window.__state.messages = m; drawThread(window.__state); window.autumnHeading.draw(window.__state); }); s = await see(80);
  is(s.open && s.hits.endsWith('of 31') && s.count === '6 of 31', 'a new message while the list is open', s);
  await page.keyboard.press('Escape');

  // Where there is none.
  await page.evaluate(() => put(talk(1))); s = await see(60); is(!s.shown, 'one message shows no heading', s.shown);
  await page.evaluate(() => put(talk(4), { chatting: { userline: false } })); s = await see(60); is(!s.shown, 'the setting off', s.shown);
  await page.evaluate(() => { put(talk(4)); document.body.classList.add('home'); }); s = await see(60); is(!s.shown, 'the first screen', s.shown);

  await page.evaluate(() => put(talk(300), { chat: { id: 'c2' } })); s = await see(500);
  is(s.count === '300 of 300' && s.bars <= 120 && s.at === s.bars - 1, 'a chat of 300 messages', s);
  const cost = await page.evaluate(() => { const t = performance.now(); for (let n = 0; n < 20; n++) { window.autumnHeading.draw(window.__state); } return (performance.now() - t) / 20; });
  is(cost < 12, 'a draw of the heading is quick, ms:', cost);

  await page.setViewport({ width: 390, height: 780 }); await page.evaluate(() => put(talk(30), { chat: { id: 'c3' } })); s = await see(400);
  is(s.shown && s.wide <= 0, 'a phone', s);
  await page.click('.mh-now'); s = await see();
  const fits = await page.evaluate(() => { const b = document.querySelector('.mh-list').getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && b.bottom <= innerHeight; });
  is(s.open && fits, 'the list on a phone', s);
  console.log(path.basename(file) + ': ' + (bad ? bad + ' errors' : 'fine') + ', a draw with 300 messages takes ' + cost.toFixed(1) + ' ms');
  await page.close();
  return bad;
}

(async () => {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  let bad = 0;
  for (const file of PAGES) { bad += await one(browser, file); }
  await browser.close();
  process.exit(bad ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });
