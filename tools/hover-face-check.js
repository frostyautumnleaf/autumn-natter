// The hover animation of the icons, checked in both pages with no engine behind them: an icon
// animates as the pointer arrives and settles as it leaves, and nothing else on the page moves
// or changes size while that happens.
//
//   node hover-face-check.js
//   AN_PAGE=../web/page.html node hover-face-check.js   # one page only
//
// Six items are checked:
//   * an icon acts when the control it stands in is hovered and when the icon itself is hovered:
//     parts of its drawing move, and the icon itself stands still. What each icon does is its own
//     (see MARK_ACTS), so only that is measured and not what the movement is;
//   * the program icon in the top bar, which is an image and has no parts, is moved as a whole by
//     the style;
//   * leaving an icon is answered: it goes back, and once it is there nothing is left on it and it
//     is what it was before the pointer came;
//   * hovering the text of a control animates the icon of that control, so text and icon answer
//     as one;
//   * plain text starts no animation;
//   * with reduced motion requested there is no animation at all.
'use strict';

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

// How an icon stands now: acting, going back or at rest, how many of its parts move, and how far the
// icon itself is drawn from where it stands. `mat` is its transform as a 4x4 matrix in column order.
// `box` is the box of the control it stands in, so that the movement of an icon is not mistaken for
// a movement of the page.
const LOOK = `
// A transform as a 4x4 matrix in column order, so a transform of either kind - 2d, which the
// style writes, or 3d - can be compared with the same numbers. An icon with no transform is the
// identity: it is drawn exactly where it was drawn.
window.__mat = function (tr) {
  if (!tr || tr === 'none') { return [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]; }
  var n = tr.slice(tr.indexOf('(') + 1, tr.lastIndexOf(')')).split(',')
    .map(function (t) { return parseFloat(t) || 0; });
  if (tr.indexOf('matrix3d') === 0) { return n; }
  return [n[0], n[1], 0, 0, n[2], n[3], 0, 0, 0, 0, 1, 0, n[4], n[5], 0, 1];
};

window.__look = function (sel) {
  var one = document.querySelector(sel);
  if (!one) { return { gone: true }; }
  // A place named by its control is looked at through the mark of that control.
  if (!one.classList.contains('svg') && !one.matches('img.mark')) {
    one = one.querySelector('.svg, img.mark') || one;
  }
  var style = getComputedStyle(one);
  var host = one.closest('button, label, .bar, .hello') || one.parentElement;
  var box = host ? host.getBoundingClientRect() : null;
  var image = one.matches('img.mark');
  var on = image ? null : markActing.get(one);
  var parts = one.getAnimations({ subtree: true }).filter(function (run) {
    return run.effect.target !== one && run.effect.target.closest('.mk-act');
  });
  return {
    image: image,
    woke: image ? one.classList.contains('mark-in') : !!on && !on.back,
    set: image ? one.classList.contains('mark-out') : !!on && !!on.back,
    act: one.getAttribute('data-mk') || '',
    parts: parts.length,
    html: one.outerHTML,
    mat: window.__mat(style.transform),
    animation: style.animationName,
    box: box ? [Math.round(box.left), Math.round(box.top), Math.round(box.width),
        Math.round(box.height)] : null,
  };
};
`;

// The greatest distance between two transforms, in one number: the linear parts are ratios and
// the last column is in pixels, so a travel of 2 px, a turn of a few degrees, a widening of 2%
// and a skew all read here. Anything under a hundredth is the same place.
function shift(from, to) {
  if (!from || !to) { return null; }
  let far = 0;
  for (let n = 0; n < Math.max(from.length, to.length); n++) {
    const a = from[n] === undefined ? 0 : from[n];
    const b = to[n] === undefined ? 0 : to[n];
    far = Math.max(far, Math.abs(a - b));
  }
  return Math.round(far * 100) / 100;
}

const MOVED = 0.02;

// The places the check puts the pointer on. Each stands for a type of control in the program: a
// badge of the top bar, a button of the top bar, a field of the top bar with its icon at the
// left, and the program icon itself. The chat drawn for the check holds the blocks of a working
// conversation: a message of the user, an answer with its thinking, and a tool call. The headers
// of the thinking panel and of the tool block are open, so their icons answer to a hover over
// their text and not only to a hover over the icon itself.
function drawChat() {
  cur = { chatting: { tools: true, thinking: true, grow: false },
    chat: { id: 'chat-marks', title: 'Marks', home: false },
    messages: [
      { id: 'u1', role: 'You', body: 'Run the tests, and think about them first.',
        when: '11:04', when_full: 'today at 11:04', tool: '', mono: false, failed: false,
        reasoning: '', reasoning_ms: 0, attachments: [] },
      { id: 'm1', role: 'Assistant', body: 'The tests pass, all of them.', when: '11:05',
        when_full: 'today at 11:05', tool: '', mono: false, failed: false,
        reasoning: 'Because the conversation requested the tests, they are run and read.',
        reasoning_ms: 1200, attachments: [] },
      { id: 't1', role: 'Tool', body: 'cargo test\n\ntest result: ok', tool: 'ran in 3 s',
        tool_name: 'run_terminal', mono: true, when: '11:06', when_full: 'today at 11:06',
        reasoning: '', reasoning_ms: 0, failed: false, attachments: [] } ],
    chapters: [], handoffs: [], compaction: {}, generating: false, live: '', reasoning: '',
    live_tools: [] };
  readChatting(cur);
  drawThread(cur);
  return { heads: document.querySelectorAll('.thead').length,
    marks: document.querySelectorAll('.turn .svg').length };
}

// A point over the text of a clickable item, away from the icon inside it.
function wordPlace(sel) {
  var one = document.querySelector(sel);
  if (!one) { return { gone: true }; }
  var box = one.getBoundingClientRect();
  return { x: Math.round(box.right - 8), y: Math.round(box.top + box.height / 2),
    mark: (one.querySelector('.svg') || {}).className !== undefined ? 'yes' : 'no' };
}

const PLACES = [
  { sel: '#code', what: 'the tools badge' },
  { sel: '#themebtn', what: 'the theme icon' },
  { sel: '.field > .svg', what: 'the model field icon' },
  { sel: 'img.mark', what: 'the program icon' },
];

async function main() {
  let trouble = 0;
  const browser = await puppeteer.launch({
    headless: 'shell',
    executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'],
  });
  for (const one of PAGES) {
    const page = await browser.newPage();
    await page.setViewport({ width: 1180, height: 900 });
    const faults = [];
    page.on('pageerror', (e) => faults.push(String(e)));
    await page.evaluateOnNewDocument(LOOK);
    await page.evaluateOnNewDocument('window.__drawChat = ' + drawChat.toString()
      + '\nwindow.__wordPlace = ' + wordPlace.toString());
    await page.goto('file://' + one.file, { waitUntil: 'domcontentloaded' });
    // The badges take their places as the page starts, and the places are measured when they stand.
    await page.evaluate(() => new Promise((done) => {
      var last = '';
      var same = 0;
      var from = performance.now();
      (function look() {
        var box = document.querySelector('#code').getBoundingClientRect();
        var now = [box.left, box.top, box.width].join();
        same = now === last ? same + 1 : 0;
        last = now;
        if (same > 5 || performance.now() - from > 5000) { return done(); }
        setTimeout(look, 60);
      })();
    }));
    const notes = [];
    const note = (what) => { notes.push(what); console.log('  ERROR: ' + what); };

    for (const place of PLACES) {
      const rest = await page.evaluate((sel) => window.__look(sel), place.sel);
      if (rest.gone) { note(place.what + ' is not on the page'); continue; }
      const where = await page.evaluate((sel) => {
        const box = document.querySelector(sel).getBoundingClientRect();
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
      }, place.sel);
      await page.mouse.move(where.x, where.y);
      // A busy computer shows the first picture of a movement late, so it is waited for.
      let woke = null;
      for (let n = 0; n < 12; n++) {
        await sleep(40);
        woke = await page.evaluate((sel) => window.__look(sel), place.sel);
        if (woke.woke && (woke.parts || shift(rest.mat, woke.mat) > MOVED)) { break; }
      }
      if (!woke.woke) { note(place.what + ' did not animate on hover'); }
      // The program icon moves itself. Every other icon stands still, and parts of it move.
      const moved = shift(rest.mat, woke.mat);
      if (woke.image && !(moved > MOVED)) { note(place.what + ' has the class but does not move: ' + moved); }
      if (!woke.image && moved > MOVED) { note(place.what + ' moves as a whole: ' + moved); }
      if (!woke.image && !woke.parts) { note(place.what + ' acts, but no part of it moves'); }
      if (!woke.image && (!woke.act || woke.act === 'redrawn')) { note(place.what + ' has no act of its own'); }
      if (rest.box && woke.box && String(rest.box) !== String(woke.box)) {
        note(place.what + ' moved the control it stands in: ' + rest.box + ' -> ' + woke.box);
      }
      // The pointer leaves: the icon settles and is left as it was drawn.
      await page.mouse.move(6, 6);
      await sleep(40);
      const settling = await page.evaluate((sel) => window.__look(sel), place.sel);
      if (!settling.set) { note(place.what + ' was left without a settle animation'); }
      await sleep(420);
      const back = await page.evaluate((sel) => window.__look(sel), place.sel);
      if (back.woke || back.set) { note(place.what + ' did not come to rest'); }
      if (!back.image && back.html !== rest.html) { note(place.what + ' is not what it was before'); }
      const left = shift(rest.mat, back.mat);
      if (left > MOVED) { note(place.what + ' did not return to where it was drawn: ' + left); }
      console.log('  ' + one.name + ' ' + place.what + ': ' + JSON.stringify({
        woke: woke.woke, move: moved, act: woke.act || woke.animation, parts: woke.parts,
        set: settling.set, back: left,
      }));
    }

    // Text with no icon in it starts no animation.
    const idle = await page.evaluate(() => {
      var words = null;
      var all = document.querySelectorAll('.bar span, .hello .greet, .hello .where');
      for (var n = 0; n < all.length; n++) {
        if (!all[n].querySelector('.svg, img.mark') && (all[n].textContent || '').trim().length > 3) {
          words = all[n]; break;
        }
      }
      return words ? { found: true, x: words.getBoundingClientRect().left + 4,
        y: words.getBoundingClientRect().top + 2 } : { found: false };
    });
    if (!idle.found) {
      note('no place of plain text was found to put the pointer on');
    } else {
      await page.mouse.move(idle.x, idle.y);
      await sleep(80);
      const woken = await page.evaluate(() => document.querySelectorAll('svg[data-mk], .mark-in').length);
      if (woken) { note('plain text started ' + woken + ' icon animations'); }
      await page.mouse.move(6, 6);
      await sleep(400);
    }

    // The blocks of a working chat: the header of a tool call and the header of the thinking
    // panel answer to a hover over their text, because hovering the text of a header is
    // hovering the header.
    const chat = await page.evaluate(() => {
      document.querySelector('#draft').value = '';
      return window.__drawChat ? window.__drawChat() : { skipped: true };
    });
    if (!chat.skipped) {
      // The calls stand in blocks of work, and what is shut is opened.
      for (let round = 0; round < 4; round++) {
        await sleep(120);
        chat.heads = await page.evaluate(() => {
          document.querySelectorAll('.work-turn-head[aria-expanded="false"], .whead[aria-expanded="false"]')
            .forEach((one) => one.click());
          return Array.from(document.querySelectorAll('.turn .thead'))
            .filter((one) => one.getBoundingClientRect().width > 0).length;
        });
      }
      console.log('  ' + one.name + ' blocks of the chat: ' + JSON.stringify(chat));
      if (!chat.heads) {
        note('the chat drew no header to put the pointer on');
      } else {
        const head = await page.evaluate(() => window.__wordPlace('.turn .thead'));
        if (head.gone) {
          note('the header of the tool block is not on the page');
        } else {
          await page.mouse.move(head.x, head.y);
          await sleep(70);
          const woke = await page.evaluate(() => {
            var one = document.querySelector('.turn .thead .svg');
            return { woke: !!one && one.hasAttribute('data-mk'), marks: document.querySelectorAll('svg[data-mk], .mark-in').length };
          });
          if (!woke.woke) { note('the header of the tool block did not animate its icon: ' + JSON.stringify(woke)); }
          await page.mouse.move(6, 6);
          await sleep(400);
        }
        // Text with nothing clickable in it starts no animation in its block.
        const said = await page.evaluate(() => window.__wordPlace('.turn .said, .turn .words, .bubble'));
        console.log('  ' + one.name + ' text of a block: ' + JSON.stringify(said));
        if (!said.gone) {
          await page.mouse.move(said.x, said.y);
          await sleep(80);
          const woken = await page.evaluate(() => document.querySelectorAll('svg[data-mk], .mark-in').length);
          if (woken) { note('text of a block started ' + woken + ' icon animations'); }
          await page.mouse.move(6, 6);
          await sleep(400);
        }
      }
    }

    // With reduced motion requested, neither animation runs.
    await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
    await sleep(60);
    for (const place of PLACES) {
      const where = await page.evaluate((sel) => {
        const box = document.querySelector(sel).getBoundingClientRect();
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
      }, place.sel);
      await page.mouse.move(where.x, where.y);
      await sleep(60);
      const quiet = await page.evaluate((sel) => window.__look(sel), place.sel);
      if (quiet.woke || quiet.parts || quiet.animation !== 'none') {
        note(place.what + ' still moves with reduced motion requested');
      }
    }

    if (faults.length) { note('page faults: ' + faults.slice(0, 2).join(' | ')); }
    await page.close();
    trouble += notes.length;
  }
  await browser.close();
  console.log(trouble ? '\n' + trouble + ' errors' : '\nthe hover animation is correct in both pages');
  return trouble;
}

main().then((n) => process.exit(n ? 1 : 0), (e) => { console.error(e); process.exit(2); });
