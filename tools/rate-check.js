// Check the speeds that are beside the context meter. The page is loaded as it is now, with no
// bridge and no engine.
const path = require('path');
const puppeteer = require('puppeteer');

const PAGE = path.join(__dirname, '..', 'frontend', 'index.html');
const REMOTE = process.env.AN_PAGE ? path.resolve(process.env.AN_PAGE) : PAGE;

(async () => {
  const shell = process.env.AN_SHELL_BIN;
  const browser = await puppeteer.launch({
    headless: 'shell',
    executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu']
  });
  const page = await browser.newPage();
  await page.goto('file://' + REMOTE);
  const out = await page.evaluate(async () => {
    var faults = [];
    function said(state) {
      drawRate(state);
      return { shown: !el.rate.classList.contains('hidden'), words: el.rate.textContent };
    }
    // The reading of the text that was sent, then the writing of the answer beside it. The
    // numbers are those a run of the model really gave: 817 tokens read in 30.967 seconds, and
    // 16 tokens written in 2.772 seconds.
    var none = said({ chat: { id: 'a' }, generating: true });
    if (none.shown) { faults.push('a speed was shown though the state reports nothing of one'); }
    var read = said({ chat: { id: 'a' }, generating: true, progress: { reading: 26.4, writing: 0 } });
    if (!read.shown || read.words.indexOf('26 tok/s prompt') < 0
        || read.words.indexOf('gen') >= 0) {
      faults.push('the speed of the reading reads: ' + read.words);
    }
    var wrote = said({ chat: { id: 'a' }, generating: true,
      progress: { reading: 0, writing: 5.77 } });
    if (wrote.words.indexOf('26 tok/s prompt') < 0 || wrote.words.indexOf('5.8 tok/s gen') < 0) {
      faults.push('the two speeds read: ' + wrote.words);
    }
    var still = said({ chat: { id: 'a' }, generating: false, progress: { reading: 0, writing: 0 } });
    if (!still.shown || still.words.indexOf('5.8') < 0) {
      faults.push('the last speeds were lost when the answer ended: ' + still.words);
    }
    var other = said({ chat: { id: 'b' }, generating: false });
    if (other.shown) { faults.push('the speeds of one chat were shown for another'); }
    return faults;
  });
  await browser.close();
  if (out.length) {
    console.error(out.join('\n'));
    process.exit(1);
  }
  console.log('the speeds beside the context meter: reading and writing, kept for their chat');
})().catch(function (e) { console.error(e); process.exit(1); });
