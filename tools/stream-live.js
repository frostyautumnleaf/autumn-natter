// What the page shows while a running program answers: the meter of a long prompt and of an image, the two speeds,
// and a tool call while it is written. It needs a program with a model chosen that reads images (see
// message-heading-live.js for AN_COOKIE):
//
//   AN_URL=https://<address>:<port> AN_COOKIE=<cookie> AN_TEXT=<a long text file> AN_IMAGE=<a picture> node tools/stream-live.js
//
// The page is looked at twenty times a second. What is checked: the meter climbs in steps instead of standing still,
// names each image before the text, the speeds move, and the text of a call grows.
const fs = require('fs');
const puppeteer = require('puppeteer');

const URL = process.env.AN_URL || '';
const COOKIE = process.env.AN_COOKIE || '';
const KEY = COOKIE ? { cookie: COOKIE } : {};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ask = async (at, body) => (await fetch(URL + at, body ? { method: 'POST', headers: Object.assign({ 'content-type': 'application/json' }, KEY), body: JSON.stringify(body) } : { headers: KEY })).json();

async function main() {
  if (process.env.AN_PAGE || !URL) { console.log('SKIP stream-live: it needs a running program with a model chosen, named by AN_URL'); return 0; }
  let bad = 0;
  const is = (good, what, got) => { if (!good) { bad++; } console.log((good ? '  ok: ' : '  ERROR: ') + what + ' ' + JSON.stringify(got)); };
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined, args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu', '--ignore-certificate-errors'] });
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 800 });
  page.on('pageerror', (e) => is(false, 'the page faulted:', String(e)));
  if (COOKIE) { const [name, ...value] = COOKIE.split('='); await page.setCookie({ name, value: value.join('='), url: URL, secure: true, httpOnly: true, sameSite: 'Strict' }); }
  await page.goto(URL + '/', { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(() => window.autumnReading, { timeout: 15000 });
  await sleep(700);
  await page.evaluate(() => {
    window.seen = [];
    setInterval(() => {
      const row = document.querySelector('.rd:not(.leaves)');
      window.seen.push({ t: performance.now(), meter: row ? row.querySelector('.rd-said').firstChild.textContent + ' ' + row.querySelector('.rd-num').textContent : '',
        read: document.querySelector('#rate .rate-read').textContent, write: document.querySelector('#rate .rate-write').textContent,
        call: ink.toolHost ? ink.toolHost.textContent.length : 0 });
    }, 50);
  });
  // one message, and what the page showed until its answer was over: each change of a part, with its time
  const run = async (text, attachments, shot, tool) => {
    await ask('/api/new_chat', {});
    await sleep(400);
    if (tool) { await ask('/api/tool_switch', { part: tool, on: true }); await sleep(200); }
    await page.evaluate(() => { window.seen = []; });
    await ask('/api/send', { text, attachments });
    for (let n = 0; n < 1200; n++) {
      await sleep(100);
      if (shot && process.env.AN_OUT && await page.evaluate(shot.when)) { await page.screenshot({ path: process.env.AN_OUT + '/' + shot.name + '.png' }); shot = null; }
      if (n > 5 && !(await ask('/api/state')).generating) { break; }
    }
    const seen = await page.evaluate(() => window.seen);
    const steps = (part) => seen.filter((one, n) => one[part] && (!n || seen[n - 1][part] !== one[part])).map((one) => [Math.round(one.t - seen[0].t), one[part]]);
    return { meter: steps('meter'), read: steps('read'), write: steps('write'), call: steps('call') };
  };
  const longest = (list) => list.slice(1).reduce((most, one, n) => Math.max(most, one[0] - list[n][0]), 0);
  const few = (list) => list.filter((_, n) => n % Math.ceil(list.length / 8) === 0).map((one) => one[1]);

  const long = fs.readFileSync(process.env.AN_TEXT, 'utf8').slice(0, Number(process.env.AN_CHARS) || 100000);
  let s = await run(Date.now() + '\n' + long + '\n\nWhat is this text about? Two sentences.', [], { name: 'meter-text', when: () => parseInt((document.querySelector('.rd-num') || {}).textContent, 10) > 40 });
  is(s.meter.length > 20 && s.meter.every((one) => /^(Loading the model|Reading text)/.test(one[1])) && longest(s.meter) < 1500, 'the meter of a long text climbs:', [s.meter.length, few(s.meter)]);
  is(s.read.length > 10, 'the speed of the reading moves:', [s.read.length, few(s.read)]);
  is(s.write.length > 3, 'the speed of the writing moves:', [s.write.length, few(s.write)]);

  const image = fs.readFileSync(process.env.AN_IMAGE);
  const mime = image[0] === 0x89 ? 'image/png' : 'image/jpeg';
  const file = { name: mime === 'image/png' ? 'picture.png' : 'picture.jpg', mime, data: 'data:' + mime + ';base64,' + image.toString('base64') };
  s = await run('What do these images show? Two sentences. ' + Date.now(), [file, Object.assign({}, file, { name: 'second-' + file.name })], { name: 'meter-image', when: () => /image 2/.test((document.querySelector('.rd-said') || {}).textContent) });
  const words = [...new Set(s.meter.map((one) => one[1].replace(/ \d+%$/, '')))];
  is(words.join('|').replace('Reading 2 images|', '') === 'Reading image 1 of 2|Reading image 2 of 2|Reading text', 'the meter names what is read:', words);
  is(s.meter.length > 8, 'and climbs in each:', [s.meter.length, s.meter.map((one) => one[1]).slice(0, 14)]);

  // AN_DIR: a directory the model may write a file into
  s = await run('Write a complete terminal snake game in Python, about 80 lines, into the file ' + (process.env.AN_DIR || '/tmp') + '/snake.py. Do nothing else.', [], { name: 'call', when: () => ink.toolHost && ink.toolHost.textContent.length > 900 }, 'files');
  is(s.call.length > 30 && longest(s.call.filter((one) => one[1] > 60)) < 3000, 'a call is seen while it is written:', [s.call.length, few(s.call)]);
  is(s.write.length > 15, 'and the speed of the writing moves with it:', [s.write.length, few(s.write)]);
  await browser.close();
  console.log(bad ? bad + ' in trouble' : 'stream-live: all of it is seen as it happens');
  return bad ? 1 : 0;
}
main().then((code) => process.exit(code)).catch((e) => { console.error(e); process.exit(1); });
