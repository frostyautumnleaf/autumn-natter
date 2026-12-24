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
    // The meter of the prompt: the images one after another where the server tells which, then
    // the text, each with a number of its own.
    [[{ active: true, percent: 40, what: 'images', image: 2, images: 3 }, 'Processing image 2 of 3...', '40%'],
      [{ active: true, percent: 0, what: 'images', image: 0, images: 2 }, 'Processing images...', '0%'],
      [{ active: true, percent: 70, what: 'image', image: 1, images: 1 }, 'Processing image...', '70%'],
      [{ active: true, percent: 5, what: 'text', image: 0, images: 0 }, 'Processing text...', '5%']
    ].forEach(function (one) {
      drawProgress({ progress: one[0] });
      if (el.gaugeText.textContent !== one[1] || el.gaugeNum.textContent !== one[2] || !el.gauge.classList.contains('on')) {
        faults.push('the meter reads: ' + el.gaugeText.textContent + ' ' + el.gaugeNum.textContent + ', not ' + one[1] + ' ' + one[2]);
      }
    });
    drawProgress({ progress: { active: false } });
    if (el.gauge.classList.contains('on')) { faults.push('the meter stayed after the prompt'); }
    return faults;
  });
  await browser.close();
  if (out.length) {
    console.error(out.join('\n'));
    process.exit(1);
  }
  console.log('the speeds beside the context meter and the meter of the prompt read right');
})().catch(function (e) { console.error(e); process.exit(1); });
