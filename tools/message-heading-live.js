// The heading of the user's messages against a running program, so its messages are real ones. The rest of the
// heading is checked with no program by message-heading-check.js. live-run.sh starts a program for it.
//
//   AN_URL=http://<address>:<port> node tools/message-heading-live.js
//
// What is checked: a real chat of four messages gives four of them, with the time, the day and the files; the steps
// and the search work on it; the setting takes the heading away and brings it back.
const puppeteer = require('puppeteer');

const URL = process.env.AN_URL || '';
// The program serves only a browser that is let in, over a certificate of its own: AN_COOKIE is the cookie of one
// (NODE_TLS_REJECT_UNAUTHORIZED=0 lets this check read the certificate).
const COOKIE = process.env.AN_COOKIE || '';
const KEY = COOKIE ? { cookie: COOKIE } : {};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ask = async (at, body) => (await fetch(URL + at, body ? { method: 'POST', headers: Object.assign({ 'content-type': 'application/json' }, KEY), body: JSON.stringify(body) } : { headers: KEY })).json();

async function main() {
  if (process.env.AN_PAGE || !URL) { console.log('SKIP message-heading-live: it needs a running program with a model chosen, named by AN_URL'); return 0; }
  let bad = 0;
  const is = (good, what, got) => { if (!good) { bad++; console.log('  ERROR: ' + what + ' ' + JSON.stringify(got)); } };
  await ask('/api/new_chat', {});
  const said = ['First question about the harbour', 'Second question', 'Third question', 'Fourth question'];
  for (const text of said) {
    await ask('/api/send', { text, attachments: text === said[1] ? [{ name: 'notes.md', mime: 'text/markdown', text: 'a text file' }] : [] });
    for (let n = 0; n < 240 && (await ask('/api/state')).generating; n++) { await sleep(250); }
  }
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined, args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu', '--ignore-certificate-errors'] });
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 640 });
  page.on('pageerror', (e) => is(false, 'the page faulted:', String(e)));
  if (COOKIE) { const [name, ...value] = COOKIE.split('='); await page.setCookie({ name, value: value.join('='), url: URL, secure: true, httpOnly: true, sameSite: 'Strict' }); }
  await page.goto(URL + '/', { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('.turn', { timeout: 15000 });
  await sleep(900);
  const read = () => page.evaluate(() => ({ shown: !!document.querySelector('#msghead').offsetParent, said: document.querySelector('.mh-said').textContent,
    when: document.querySelector('.mh-when').textContent, count: document.querySelector('.mh-count').textContent, rows: [...document.querySelectorAll('.mh-one')].map((r) => r.textContent) }));
  let s = await read();
  is(s.shown && s.said === said[3] && s.count === '4 of 4' && /^Today \d\d:\d\d$/.test(s.when), 'the newest message', s);
  if (process.env.AN_OUT) { await page.screenshot({ path: process.env.AN_OUT + '/mh-live.png' }); }
  await page.click('.mh-step'); await sleep(300); s = await read();
  is(s.count === '3 of 4', 'the step before', s);
  await page.click('.mh-now'); await sleep(100); s = await read();
  is(s.rows.length === 4 && /With 1 file/.test(s.rows[1]), 'the list, with the file', s.rows);
  await page.keyboard.type('harbour'); await sleep(100); await page.keyboard.press('Enter'); await sleep(300); s = await read();
  is(s.said === said[0], 'the search', s);
  for (const want of [false, true]) {
    const cfg = await ask('/api/config');
    cfg.chat_userline = want;
    await ask('/api/config', { config: cfg });
    await sleep(1600); s = await read();
    is(s.shown === want, 'the setting ' + (want ? 'on' : 'off'), s.shown);
  }
  await browser.close();
  console.log(bad ? bad + ' errors' : 'fine: ' + JSON.stringify(s));
  return bad;
}
main().then((n) => process.exit(n ? 1 : 0), (e) => { console.error(e); process.exit(2); });
