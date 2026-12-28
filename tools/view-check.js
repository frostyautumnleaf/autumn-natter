// Check how the images the model looked at are shown in the chat: viewed-images.js.
//
// What is checked, in both pages and in both displays of the chat: a finished call is one line that says how many images were
// viewed, with the images small at its right end, each cut from its own place of the sheet; opened, a single call shows the
// sheet and the words of the result with no row for each file; calls that follow each other share a line in the corporate
// display and have a row each; a row stays open when the chat is drawn anew; a call that failed shows no image; the line that
// was opened stays where it was while the chat is followed to its end; a small picture opens in the viewer; and the bytes of
// an image are asked for once.
//
//   node view-check.js        AN_PAGE=web/page.html node view-check.js
const path = require('path');
const puppeteer = require('puppeteer');

const PAGES = process.env.AN_PAGE ? [process.env.AN_PAGE] : ['frontend/index.html', 'web/page.html'];

// The colours of the images, by their place on the sheet, and the names they have.
const COLOURS = ['rgb(200, 60, 50)', 'rgb(50, 110, 200)', 'rgb(60, 160, 80)'];
const NAMES = ['shots/coop.png', 'shots/first.png', 'shots/ffa.png'];

function stateOf(corporate) {
  const said = (id, role, body, more) => Object.assign({ id: id, role: role, body: body, reasoning: '', reasoning_ms: 0, attachments: [], tool: '', mono: false, failed: false, when: '09:04', work: [] }, more);
  const tool = (id, name, body, output, attachments, more) => said(id, 'Tool', body, Object.assign({ tool_name: name, tool: output, attachments: attachments,
    activity: { head: 'Viewed ' + body, done_head: '', lines: [], tool: name, id: id, call_id: 'call' + id, done: true, failed: !!(more || {}).failed, adds: 0, cuts: 0,
      reading: false, command: '', file: body, image_count: 1, output: output, sub: [], line: false, group: false } }, more));
  const image = (id, name, parts) => ({ id: id, name: name, mime: 'image/png', image: true, video: false, parts: parts || [] });
  const parts = NAMES.map((name, at) => ({ name: name, at: [2 + at * 104, 2, 100, 80] }));
  const together = 'Put 3 images together on one sheet (312 by 84 pixels), 3 in a row, counted from left to right and from top to bottom:';
  return {
    rev: 1, unchanged: false, theme: 'light', model: { id: 'm1', name: 'Qwen', kind: 'GGUF' }, models: [{ id: 'm1', name: 'Qwen', kind: 'GGUF' }],
    repository: { id: '', name: 'No repository' }, repositories: [], commands: [], home: false, greeting: '', overview: false,
    chat: { id: 'c1', title: 'The cameras', planning: false, planned: false },
    chats: [{ id: 'c1', title: 'The cameras', repo: '', when: 'Today 09:04', active: true, preview: '' }],
    messages: [said('1', 'You', 'Look at the cameras.'),
      tool('2', 'view_images', 'shots', together, [image('sheet', 'sheet.png', parts)], { answer_head: 'Viewed 3 images' }),
      said('3', 'Assistant', 'Now one by one.'),
      tool('4', 'view_images', NAMES[0], 'Opened an image: coop.png.', [image('one0', 'coop.png')]),
      tool('5', 'view_images', NAMES[1], 'Opened an image: first.png.', [image('one1', 'first.png')], { answer_head: 'Viewed 2 images' }),
      said('6', 'Assistant', 'And one that is not there.'),
      tool('7', 'view_images', 'shots/gone.png', "'shots/gone.png' does not exist.", [], { failed: true, answer_head: 'Viewed image (1 failed)' }),
      said('8', 'Assistant', 'Done.')],
    live: '', reasoning: '', reasoning_ms: 0, reasoning_done: false, progress: { percent: 0, active: false, what: 'text' }, chapters: [], live_tools: [],
    mcp: { servers: [] }, thinking: { mode: 'off', available: true, modes: ['off'] },
    chatting: { corporate: corporate, collapse_thinking: true, collapse_tools: true, highlight: true, chapters: true, paste_limit: 6000, background: 'none' },
    context: { used: '412', total: '8,192', ratio: 0.05 }, generating: false, busy: false, code: true, sandbox: false, sandbox_available: true, sandbox_note: '',
    status: 'Ready', data_dir: '/tmp/natter'
  };
}

// The engine, as far as the page asks it: the state, and the bytes of the images, which are drawn here.
function stub(state, colours) {
  window.__state = state;
  window.__asked = [];
  function bytes(id) {
    window.__asked.push(id);
    const canvas = document.createElement('canvas'), pen = canvas.getContext('2d');
    canvas.width = id === 'sheet' ? 312 : 100; canvas.height = id === 'sheet' ? 84 : 80;
    pen.fillStyle = 'white'; pen.fillRect(0, 0, 312, 84);
    (id === 'sheet' ? colours : [colours[Number(id.slice(3))]]).forEach(function (one, at) {
      pen.fillStyle = one; pen.fillRect(id === 'sheet' ? 2 + at * 104 : 0, id === 'sheet' ? 2 : 0, 100, 80);
    });
    return { name: id, mime: 'image/png', data: canvas.toDataURL('image/png'), text: '' };
  }
  const answer = (what) => Promise.resolve({ ok: true, json: () => Promise.resolve(what) });
  window.fetch = function (url) {
    const road = String(url);
    if (road.indexOf('/api/state') === 0) { return answer(state); }
    if (road.indexOf('/api/attachment?id=') === 0) { return answer(bytes(road.split('id=')[1])); }
    return answer({ ok: true });
  };
  window.__TAURI__ = {
    core: { invoke: function (command, args) {
      if (command === 'get_state') { return Promise.resolve(state); }
      if (command === 'get_attachment') { return Promise.resolve(bytes(args.id)); }
      return Promise.resolve(command === 'get_config' ? {} : { ok: true });
    } },
    event: { listen: () => Promise.resolve(function () {}) }
  };
}

// The check itself, run in the page. It gives the faults it found.
async function look(corporate, colours) {
  const faults = [];
  const check = (good, words) => { if (!good) { faults.push(words); } };
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const all = (query, node) => [...(node || document).querySelectorAll(query)];
  const seen = (node) => !!(node && node.offsetParent);
  const words = (head) => head.querySelector(corporate ? '.wtitle' : '.cmd').textContent;
  const heads = () => all(corporate ? '.work > .whead' : '.tool > .thead');
  const line = (said) => heads().find((one) => words(one) === said);
  const colour = (canvas) => 'rgb(' + [...canvas.getContext('2d').getImageData(canvas.width / 2, canvas.height / 2, 1, 1).data].slice(0, 3).join(', ') + ')';

  document.querySelector('.work-turn-head').click();
  await wait(700);
  const said = heads().map(words);
  const want = corporate ? ['Viewed 3 images', 'Viewed 2 images'] : ['Viewed 3 images', 'Viewed coop.png', 'Viewed first.png'];
  check(want.every((one, at) => said[at] === one), 'the lines say ' + JSON.stringify(said));

  const three = line('Viewed 3 images');
  const small = all('.vi-thumb', three);
  check(small.length === 3 && small.every(seen), 'the line has ' + small.length + ' small pictures, not three');
  check(small.map(colour).join() === colours.join(), 'the small pictures are not the parts of the sheet: ' + small.map(colour).join());
  check(small.length && three.getBoundingClientRect().right - small[2].getBoundingClientRect().right < 16, 'the small pictures do not stand at the right end');

  // One call has no rows, whatever it named: the sheet and the words stand there.
  const top = three.getBoundingClientRect().top;
  three.click();
  await wait(700);
  const block = three.parentElement;
  check(Math.abs(three.getBoundingClientRect().top - top) < 3, 'the line that was opened moved away');
  check(!all('.vi-row', block).length, 'a single call has a row for each file');
  const large = all('.vi-pic.there', block);
  check(large.length === 1 && large[0].width === 312 && seen(large[0]), 'the sheet is not shown');
  check(all('.vi-text', block).some((one) => seen(one) && one.textContent.startsWith('Put 3 images')), 'the words of the result are missing');
  check(!small.some(seen), 'the small pictures stay beside the large one');
  three.click();
  await wait(300);
  check(!seen(large[0]) && small.every(seen), 'the block does not close');

  if (corporate) {
    const rows = () => all('.vi-row', line('Viewed 2 images').parentElement);
    line('Viewed 2 images').click();
    await wait(300);
    check(rows().map((one) => one.firstChild.textContent).join() === 'Viewedcoop.png,Viewedfirst.png', 'two calls do not have a row each');
    rows()[1].firstChild.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await wait(500);
    check(all('.vi-pic.there', rows()[1]).length === 1 && !rows()[0].classList.contains('open'), 'Enter does not open the one row');
    const message = window.__state.messages.find((one) => one.id === '5');
    message.tool += ' Again.';
    message.activity.output = message.tool;
    window.__state.rev += 1;
    await wait(1800);
    check(rows()[1].classList.contains('open') && rows()[1].textContent.includes('Again.'), 'a row closes when the chat is drawn anew');
  }
  const failed = heads().find((one) => /failed/.test(one.textContent));
  check(failed && !failed.querySelector('.vi-thumb'), 'the call that failed is not shown as one');

  const asked = window.__asked.slice().sort().join();
  check(asked === 'one0,one1,sheet', 'the bytes were asked for as ' + asked);
  all('.vi-thumb', line('Viewed 3 images'))[2].click();
  await wait(900);
  const shown = all('img').filter((one) => seen(one) && one.naturalWidth === 100 && one.naturalHeight === 80);
  check(shown.length === 1, 'a small picture does not open in the viewer');
  check(!seen(large[0]), 'a press on a small picture opens the block');
  return faults;
}

async function main() {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu', '--allow-file-access-from-files'] });
  let bad = 0;
  for (const file of PAGES) {
    for (const corporate of [true, false]) {
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.setViewport({ width: 1180, height: 560 });
      await page.evaluateOnNewDocument(stub, stateOf(corporate), COLOURS);
      await page.goto('file://' + path.join(__dirname, '..', file));
      await new Promise((r) => setTimeout(r, 700));
      const faults = (await page.evaluate(look, corporate, COLOURS)).concat(errors);
      bad += faults.length;
      console.log((faults.length ? 'FAIL ' : 'ok   ') + file + (corporate ? ', corporate' : ', plain') + faults.map((one) => '\n  ' + one).join(''));
      await page.close();
    }
  }
  await browser.close();
  process.exit(bad ? 1 : 0);
}

main().catch(function (e) { console.log('FAIL ' + (e && e.stack || e)); process.exit(1); });
