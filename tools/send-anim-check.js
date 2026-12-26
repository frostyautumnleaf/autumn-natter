// Check what is seen when a message is sent: the words leave the box to the right, and the message
// opens at its place in the chat (frontend/send-message.js).
//
// The program is played by this script: it takes the message, and has it in the chat a while later.
//
//   node send-anim-check.js      AN_PAGE=../web/page.html for one page
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const THEMES = ['flat look-bark', 'flat look-quiet', 'flat look-terminal', 'flat look-panels', 'flat look-ledger', 'dark', 'silver', 'corporate', 'neon', '', 'dark pixel'];
const LONG = 'Please go through the plan for the garden once more. The maple stays where it is, but the hedge along the street has to go, because the city wants to widen the path in spring.\n\nTwo things are still open: how much water the new beds need in a dry summer, and whether the shed can stay on the north side.\n\nKeep it short enough that I can read it to the others on Friday.';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// The program: `late` is how long it takes to have a message in the chat.
function setUp() {
  const said = (id, role, body, more) => Object.assign({ id, role, body, when: '09:00', when_full: 'today at 09:00', tool: '', mono: false, failed: false, reasoning: '', reasoning_ms: 0 }, more);
  const line = 'A line of the answer that goes on for a while, so that it takes a good part of the width of the chat, and then some more of it.';
  let count = 0;
  const pic = (colour) => { const c = document.createElement('canvas'); c.width = c.height = 200; const x = c.getContext('2d'); x.fillStyle = colour; x.fillRect(0, 0, 200, 200); return c.toDataURL(); };
  window.__pics = () => [{ name: 'one.png', mime: 'image/png', kind: 'image', data: pic('#b84a20'), url: pic('#b84a20'), text: '' },
    { name: 'notes.txt', mime: 'text/plain', kind: 'text', data: '', url: '', text: 'x' }];
  let state = null, rules = {}, version = 0;
  window.__chat = (what, more) => {
    rules = Object.assign({ late: 40, refuse: false, read: 0, word: '' }, more);
    const id = what === 'first' ? '' : 'c' + (++count);
    state = { rev: ++version, chatting: Object.assign({ send_anim: true, corporate: true }, rules.chatting), chat: { id, title: 'A chat' }, home: what === 'first', greeting: 'Good evening', model: { name: 'A model', kind: 'Ready' }, context: { total: 32000 }, repository: {}, generating: false, live: '', reasoning: '',
      messages: what === 'one' ? [said('a1', 'You', 'What is at the beginning?'), said('a4', 'Assistant', line)] : what === 'full' ? [said('a1', 'You', 'What is at the beginning?'), said('a2', 'Assistant', [line, line, line].join('\n\n')), said('a3', 'You', 'And then?'), said('a4', 'Assistant', [line, line, line, line].join('\n\n'))] : [] };
    window.__posts = [];
    show(); setChatWidth();
    el.thread.scrollTop = el.thread.scrollHeight; stick = true;
    el.draft.value = ''; heldFiles = []; drawParts(); grow();
  };
  const show = () => { cur = Object.assign({}, state, { messages: state.messages.slice() }); readChatting(cur); drawHome(cur); window.autumnCommands.draw(cur); drawThread(cur); window.autumnHeading.draw(cur); };
  window.__state = (more) => { Object.assign(state, more); show(); };
  window.post = post = (name, body, onResult) => {
    window.__posts.push({ name, body });
    if (name !== '/api/send') { return; }
    const chat = state.chat.id, late = rules.late;
    setTimeout(() => {
      if (state.chat.id !== chat) { return; }
      if (state.home) { state = Object.assign({}, state, { home: false, chat: { id: 'c' + (++count), title: 'New chat' } }); }
      if (rules.refuse) { state.messages = state.messages.concat([said('n' + count, 'Note', 'Choose a model in the top bar first')]); }
      if (onResult) { onResult(rules.broken ? { ok: false, status: 'gone' } : { ok: true, sent: !rules.refuse }); }
      show();
      if (rules.refuse || rules.broken) { return; }
      setTimeout(() => {
        const files = (body.attachments || []).map((one, n) => ({ id: 'f' + count + '-' + n + '-' + Date.now(), name: one.name, mime: one.mime, image: /^image/.test(one.mime) }));
        state = Object.assign({}, state, { generating: true, messages: state.messages.concat([said('m' + (++count), 'You', String(body.text).replace(/^\/plan /, ''), { attachments: files, tokens: 0 })]) });
        show();
        if (rules.read) { state.progress = { active: true, percent: 20 }; show(); setTimeout(() => { state.progress = { active: true, percent: 60 }; show(); }, 200); }
        if (rules.word) { setTimeout(() => { state.live = rules.word; state.progress = null; show(); }, rules.wordAt || 100); }
      }, late);
    }, 5);
  };
  // What is seen, frame by frame.
  window.__film = (text, files, ms) => new Promise((done) => {
    const frames = [], t0 = performance.now();
    el.draft.value = text; heldFiles = files || []; drawParts(); grow();
    const seen = () => {
      const rows = [...el.col.querySelectorAll(':scope > .turn.t-you')], last = rows[rows.length - 1], bubble = last && last.querySelector('.bubble');
      const clip = bubble ? /inset\((.*?)\)/.exec(getComputedStyle(bubble).clipPath) : null, r = bubble && bubble.getBoundingClientRect();
      const ghost = document.querySelector('.sent-words > div'), body = bubble && bubble.querySelector('.body'), skin = document.querySelector('.sent-box');
      const older = [...el.col.children].filter((one) => one.dataset.mid === 'a4')[0];
      return { t: performance.now() - t0, mid: last ? last.dataset.mid : '', shown: clip ? 1 - Math.max(0, parseFloat(clip[1].split(' ')[3])) / r.width : bubble ? 1 : 0,
        top: r ? Math.round(r.top) : null, right: r ? Math.round(r.right) : null, vis: bubble ? getComputedStyle(bubble).visibility : '', words: body ? body.textContent : '',
        ghost: ghost ? Number(getComputedStyle(ghost).opacity) : 0, mine: rows.filter((one) => /^(live-sent|m)/.test(one.dataset.mid)).length,
        box: Math.round((skin || el.box).getBoundingClientRect().top), dock: Math.round(el.box.getBoundingClientRect().bottom), older: older ? Math.round(older.getBoundingClientRect().top) : null,
        pics: bubble ? [...bubble.querySelectorAll('img.pic')].filter((one) => one.complete && one.naturalWidth && getComputedStyle(one).opacity === '1').length : 0,
        dim: !!(bubble && bubble.querySelector('.rd-off')), row: !!document.getElementById('reading'), over: document.getElementById('msghead').offsetHeight };
    };
    frames.push(seen());
    send();
    frames.push(seen());
    const step = () => { frames.push(seen()); if (performance.now() - t0 < ms) { requestAnimationFrame(step); } else { done(frames); } };
    requestAnimationFrame(step);
  });
  window.__left = () => ({ nodes: document.querySelectorAll('.sent-words, .sent-parts, .sent-box, .box.sent, #draft.sent').length, room: el.col.style.paddingBottom,
    running: document.getAnimations().filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('.bubble, .dock') && !(a instanceof CSSAnimation) && !(a instanceof CSSTransition)).length,
    draft: el.draft.value, files: heldFiles.length, home: document.body.classList.contains('home'), pics: Object.keys(typeof attPics === 'undefined' ? attUrls : attPics).filter((one) => /^live-sent/.test(one)).length,
    wide: document.documentElement.scrollWidth > innerWidth });
}

(async () => {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined, args: ['--no-sandbox', '--disable-dev-shm-usage', '--allow-file-access-from-files'] });
  const faults = [];
  let checks = 0;
  async function load(file, name, width) {
    const page = await browser.newPage();
    page.on('pageerror', (e) => faults.push(name + ': the page failed: ' + e.message));
    await page.setViewport({ width, height: 760 });
    await page.evaluateOnNewDocument(() => {
      window.fetch = () => new Promise(() => {});
      window.__TAURI__ = { core: { invoke: () => new Promise(() => {}) }, event: { listen: () => Promise.resolve(() => {}) } };
    });
    await page.goto('file://' + file, { waitUntil: 'domcontentloaded' });
    await sleep(300);
    // The browser page asks the program for its scripts; opened as a file it has none beside it.
    for (const [part, script] of [['autumnWelcome', 'welcome.js'], ['autumnHeading', 'message-heading.js'], ['autumnProgress', 'progress-list.js'], ['autumnChanges', 'changed-files.js'],
      ['autumnReading', 'reading-status.js'], ['autumnSend', 'send-message.js'], ['autumnCommands', 'commands.js']]) {
      if (!await page.evaluate((part) => !!window[part], part)) { await page.addScriptTag({ path: path.join(root, 'frontend', script) }); }
    }
    await page.evaluate(setUp);
    await page.evaluate(() => { document.body.className = 'flat look-bark'; });
    // The side bar slides away with its class.
    await sleep(600);
    return page;
  }

  // The movement itself, in one page after the other: the frames of the browser count.
  async function moves(file) {
    const name = path.basename(file), page = await load(file, name, 1100);
    const ok = (good, what, saw) => { checks++; if (!good) { faults.push(name + ': ' + what + (saw === undefined ? '' : ', but ' + JSON.stringify(saw))); } };
    const film = async (what, rules, text, pics, ms, top) => {
      await page.evaluate((w, r) => window.__chat(w, r), what, rules || {});
      await sleep(what === 'first' ? 480 : 80);
      if (top) { await page.evaluate(() => { el.thread.scrollTop = 0; stick = true; }); }
      const all = await page.evaluate((t, p, m) => window.__film(t, p ? window.__pics() : [], m), text, !!pics, ms || 800);
      return { before: all[0], frames: all.slice(1), end: all[all.length - 1], left: await page.evaluate(() => window.__left()) };
    };
    const calm = (saw, what, pics) => {
      const f = saw.frames;
      ok(f.length > 12, what + ': too few frames to tell', f.length);
      ok(f[0].mine === 1 && f[0].mid.startsWith('live-sent'), what + ': the message is in the chat at once', f[0]);
      ok(f.every((one) => one.mine === 1), what + ': the message is there once, all the time', f.find((one) => one.mine !== 1));
      ok(f.every((one, n) => !n || one.shown >= f[n - 1].shown - 0.02), what + ': it only ever opens further', f.map((one) => one.shown.toFixed(2)).join(' '));
      ok(f.some((one) => one.shown > 0.05 && one.shown < 0.95), what + ': it is seen opening', f.map((one) => one.shown.toFixed(2)).join(' '));
      ok(f.filter((one) => one.t > 420).every((one) => one.shown === 1), what + ': it is open after its time');
      ok(f.every((one) => Math.abs(one.right - f[0].right) <= 1), what + ': it stays at its place', [f[0].right, saw.end.right]);
      ok(f.every((one, n) => !n || one.ghost <= f[n - 1].ghost + 0.01) && f.filter((one) => one.t > 230).every((one) => one.ghost < 0.45), what + ': the words leave the box and do not come back');
      ok(/^m/.test(saw.end.mid), what + ': the message of the program took the place', saw.end.mid);
      ok(!saw.left.nodes && !saw.left.running && !saw.left.draft && !saw.left.files && !saw.left.pics && !saw.left.wide, what + ': nothing is left over', saw.left);
      // The first is before anything is painted.
      if (pics) { ok(f.slice(1).every((one) => one.pics === 1), what + ': the picture is there all the time', f.map((one) => one.pics).join('')); }
    };
    const still = (saw, what) => { const tops = saw.frames.map((one) => one.top); ok(Math.max(...tops) - Math.min(...tops) <= 1, what + ': the message does not jump', [Math.min(...tops), Math.max(...tops)]); };

    let saw = await film('full', {}, 'And which of the two is easier to look after?');
    calm(saw, 'one line'); still(saw, 'one line');
    ok(Math.abs(saw.frames[0].older - saw.before.older) <= 1, 'the chat begins to move from where it was', [saw.before.older, saw.frames[0].older]);
    ok(saw.end.older < saw.before.older - 40, 'the chat makes room', [saw.before.older, saw.end.older]);
    ok(saw.frames.every((one, n) => !n || one.older <= saw.frames[n - 1].older + 1), 'the chat moves one way only', saw.frames.map((one) => one.older).join(' '));

    // The reading of the message opens a row under it, which must not push it up.
    saw = await film('full', { read: 1 }, 'And which of the two is easier to look after?', false, 1300);
    calm(saw, 'read'); still(saw, 'read');
    ok(saw.end.row && saw.left.room === '', 'the row about the reading took the space that was kept', [saw.end.row, saw.left.room]);
    ok(saw.frames.filter((one) => one.shown < 1).every((one) => !one.dim) && saw.end.dim, 'it opens bright and is dimmed after that');
    saw = await film('full', { read: 1, chatting: { simple_reading: true } }, 'And which of the two is easier to look after?', false, 1300);
    calm(saw, 'read, simple'); still(saw, 'read, simple');
    // An answer that is there at once.
    saw = await film('full', { word: 'The field maple.', wordAt: 60 }, 'And which of the two is easier to look after?', false, 1000);
    calm(saw, 'quick answer');
    ok(saw.left.room === '', 'the space that was kept is given up', saw.left.room);

    saw = await film('full', {}, LONG);
    calm(saw, 'long'); still(saw, 'long');
    ok(Math.abs(saw.frames[0].box - saw.before.box) <= 1 && saw.end.box > saw.before.box + 60, 'the box gives up its height from where it was', [saw.before.box, saw.frames[0].box, saw.end.box]);
    ok(saw.frames.every((one, n) => !n || one.box >= saw.frames[n - 1].box - 1), 'the box only ever gets lower');
    saw = await film('full', {}, 'Which of these is the maple?', true);
    calm(saw, 'pictures', true); still(saw, 'pictures');
    saw = await film('full', {}, '', true);
    calm(saw, 'pictures alone', true);

    // The first message of a chat: the box comes down from the middle.
    saw = await film('first', {}, LONG, true);
    calm(saw, 'first message', true);
    ok(Math.abs(saw.frames[0].dock - saw.before.dock) <= 1 && saw.end.dock > saw.before.dock + 60, 'the box starts from where it was', [saw.before.dock, saw.frames[0].dock, saw.end.dock]);
    ok(!saw.left.home, 'the first screen is left');

    // The first message fills the page: its place is right from the start as well.
    saw = await film('first', { read: 1 }, [LONG, LONG, LONG, LONG].join('\n\n'), false, 1300);
    calm(saw, 'long first message'); still(saw, 'long first message');

    // A program that takes its time: the message waits in the chat, whole.
    saw = await film('full', { late: 900 }, 'And which of the two is easier to look after?', true, 1500);
    calm(saw, 'late', true); still(saw, 'late');

    // It may wait for minutes, while the model is busy elsewhere: it is not given back.
    await page.evaluate(() => { window.__chat('full', { late: 100000 }); el.draft.value = 'Whenever you can'; send(); });
    await sleep(100);
    const waits = await page.evaluate(async () => { const was = performance.now; performance.now = () => was.call(performance) + 600000; window.__state({}); await new Promise((r) => setTimeout(r, 60)); performance.now = was;
      return [el.draft.value, [...el.col.querySelectorAll('.turn.t-you .body')].pop().textContent]; });
    ok(waits[0] === '' && waits[1] === 'Whenever you can', 'a message that has to wait stays in the chat', waits);

    // A first message that the program words otherwise, and then the first screen again.
    await page.evaluate(() => { window.__chat('first', {}); const was = window.autumnCommands.sending; window.autumnCommands.sending = () => '/goal'; el.draft.value = 'The shed is painted'; send(); window.autumnCommands.sending = was; });
    await sleep(500);
    const goal = await page.evaluate(async () => { const words = [...el.col.querySelectorAll('.turn.t-you .body')].map((one) => one.textContent).join('|'); window.__chat('first', {}); await new Promise((r) => setTimeout(r, 100)); return [words, document.body.classList.contains('home')]; });
    ok(goal[0] === '/goal The shed is painted' && goal[1], 'a first message in other words, and the first screen after it', goal);

    // Two at once.
    await page.evaluate(() => { window.__chat('full', { late: 300 }); });
    const two = await page.evaluate(async () => {
      el.draft.value = 'One'; grow(); send(); el.draft.value = 'Two'; grow(); send();
      const mine = () => [...el.col.querySelectorAll('.turn.t-you .body')].map((one) => one.textContent).slice(2).join();
      const first = mine(); await new Promise((r) => setTimeout(r, 900)); return [first, mine()];
    });
    ok(two[0] === 'One,Two' && two[1] === 'One,Two', 'two messages one after the other', two);

    // A command in front of the words is not a part of the message.
    saw = await film('full', {}, 'Repaint the shed', false, 60);
    await page.evaluate(() => { window.__chat('full', {}); });
    const plan = await page.evaluate(async () => { const was = window.autumnCommands.sending; window.autumnCommands.sending = () => '/plan'; el.draft.value = 'Repaint the shed'; send(); window.autumnCommands.sending = was;
      const words = () => [...el.col.querySelectorAll('.turn.t-you .body')].pop().textContent; const first = words(); await new Promise((r) => setTimeout(r, 600)); return [first, words(), window.__posts[0].body.text]; });
    ok(plan[0] === 'Repaint the shed' && plan[1] === 'Repaint the shed' && plan[2] === '/plan Repaint the shed', 'a message with a command', plan);

    // A message that does not go out is in the box again.
    for (const [rules, what, where] of [[{ refuse: true }, 'refused', 'full'], [{ broken: true }, 'no answer', 'full'], [{ refuse: true }, 'refused on the first screen', 'first']]) {
      saw = await film(where, rules, 'Is anybody there?', true, 600);
      ok(saw.left.draft === 'Is anybody there?' && saw.left.files === 2 && saw.end.mine === 0 && !saw.left.nodes, what + ': the message is in the box again', [saw.left, saw.end.mine]);
    }

    // Without the movement, and while the model is writing.
    saw = await film('full', { chatting: { send_anim: false } }, LONG, true, 300);
    ok(saw.frames.every((one) => one.shown === 1 && one.ghost === 0 && one.mine === 1 && one.pics === 1), 'turned off, the message is simply there');
    await page.evaluate(() => { window.__chat('full', {}); window.__state({ generating: true }); });
    const put = await page.evaluate(() => { el.draft.value = 'For later'; send(); return [window.__posts.map((one) => one.name).join(), document.querySelectorAll('.sent-words, [data-mid^="live-sent"]').length]; });
    ok(put[0] === '/api/queue_add' && put[1] === 0, 'a message for later goes to the list', put);

    // Another chat is opened before the program has the message.
    await page.evaluate(() => { window.__chat('full', { late: 5000 }); el.draft.value = 'Only for the first chat'; send(); window.__chat('full', {}); });
    await sleep(500);
    ok(await page.evaluate(() => !document.querySelector('[data-mid^="live-sent"]') && !/Only for/.test(el.col.textContent)), 'a message stays in its chat');
    // The message goes out even when it cannot be drawn.
    ok(await page.evaluate(() => { window.__chat('full', {}); const was = drawThread, said = console.error; console.error = () => {}; drawThread = () => { throw new Error('no'); }; el.draft.value = 'All the same'; send(); drawThread = was; console.error = said;
      return window.__posts.length === 1 && window.__posts[0].body.text === 'All the same'; }), 'a message that cannot be drawn is still sent');
    // The second message brings the row over the chat, and that row comes with it.
    saw = await film('one', { late: 120, read: 1 }, 'And the second one?', false, 1000);
    ok(!saw.before.over && saw.frames.every((one) => one.over > 20), 'the row over the chat comes with the second message', [saw.before.over, saw.frames[0].over]);
    calm(saw, 'second message'); still(saw, 'second message');
    // The chat is followed, but was not at its end: it goes there at once and stays there.
    saw = await film('full', { late: 60 }, 'From the top', false, 700, true);
    calm(saw, 'from the top'); still(saw, 'from the top');
    // The user reads further up: the chat stays where it is.
    const up = await page.evaluate(async () => { window.__chat('full', {}); el.thread.scrollTop = 0; stick = false; const was = el.thread.scrollTop; el.draft.value = 'From above'; send(); await new Promise((r) => setTimeout(r, 500)); return [was, el.thread.scrollTop, el.col.style.paddingBottom]; });
    ok(up[0] === up[1] && up[2] === '', 'a chat that is read further up does not move', up);
    await page.close();
  }

  // Every theme, wide and narrow: the words leave from the very place they were written in, and
  // the box looks as it did.
  async function looks(file, width) {
    const name = path.basename(file) + ' at ' + width, page = await load(file, name, width);
    for (const theme of THEMES) {
      await page.evaluate((t) => { document.body.className = t; window.__chat('full', { late: 30, read: 1 }); }, theme);
      await sleep(350);
      const saw = await page.evaluate(async (text) => {
        el.draft.value = text; heldFiles = window.__pics(); drawParts(); grow(); await new Promise((r) => setTimeout(r, 40));
        const at = (one) => { const r = one.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(Math.round); }, far = (a, b) => Math.max(...a.map((x, n) => Math.abs(x - b[n])));
        const draft = at(el.draft), parts = at(el.parts.firstChild), box = at(el.box), colour = getComputedStyle(el.box).backgroundColor;
        send();
        const words = document.querySelector('.sent-words'), skin = document.querySelector('.sent-box'), style = getComputedStyle(words.firstChild), like = getComputedStyle(el.draft);
        const out = { words: far(draft, at(words)), parts: far(parts, at(document.querySelector('.sent-parts > .part'))), box: far(box, at(skin)), colour: [colour, getComputedStyle(skin).backgroundColor],
          font: style.fontSize === like.fontSize && style.fontFamily === like.fontFamily && style.lineHeight === like.lineHeight };
        const top = () => Math.round([...el.col.querySelectorAll('.turn.t-you .bubble')].pop().getBoundingClientRect().top), first = top();
        await new Promise((r) => setTimeout(r, 850));
        out.jump = top() - first; out.left = window.__left(); out.row = !!document.getElementById('reading');
        return out;
      }, LONG);
      checks++;
      if (saw.words > 1 || saw.parts > 1 || saw.box > 1 || !saw.font || Math.abs(saw.jump) > 1 || saw.left.nodes || saw.left.wide || saw.left.room || !saw.row
        || (saw.colour[0] !== saw.colour[1] && !/, 0\)$/.test(saw.colour[0]))) { faults.push(name + ' in ' + (theme || 'light') + ': ' + JSON.stringify(saw)); }
    }
    await page.close();
  }
  const all = [];
  for (const file of PAGES) { all.push(looks(file, 1100), looks(file, 390)); }
  await Promise.all(all);
  for (const file of PAGES) { await moves(file); }
  await browser.close();
  if (faults.length) { console.error(faults.join('\n')); console.error(faults.length + ' of ' + checks + ' checks failed'); process.exit(1); }
  console.log('a sent message goes into the chat as it should, ' + checks + ' checks');
})().catch((e) => { console.error(e); process.exit(1); });
