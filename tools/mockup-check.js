// The canvas of the designs (frontend/mockup-canvas.js), checked in both pages with no engine behind them.
//
//   node mockup-check.js [folder for pictures]      AN_PAGE=../web/page.html for one page
//
// What is checked, in each page: the boards, headings, words and arrows stand where the program says, the boards run, keep things and have the values of their settings; the
// plane is moved, zoomed and pinched; a press makes a board live and Escape leaves it; a label moves its board; a board leads
// to another; pointing marks an element and brings it into the message; a setting changes its board at once and is kept; a
// board is taken off, put back, presented and saved; a board grows while the model writes it, in a tab that opens by itself
// once, and its finished page takes its place without a blank; on a small screen the tab does not open by itself; and a page
// cannot leave its frame for an address.
const fs = require('fs');
const http = require('http');
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(__dirname, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
// The script the program puts into every board, and what it lets a board load.
const GIVEN = { FRAME: fs.readFileSync(path.join(root, 'src/mockup/frame.js'), 'utf8').trim(),
  RULES: /RULES: &str = "([^"]*)"/.exec(fs.readFileSync(path.join(root, 'src/mockup/page.rs'), 'utf8'))[1] };

// ---- in the page

// Two designs, the first with five boards in two rows, and what the program answers about them.
function setUp(given) {
  const CHAT = `<!doctype html><html><head><style>:root{--accent:#7c5cff;--round:12px;--bg:#16161a;--ink:#ececf1;--dim:#8b8b97;--card:#212128}
:root[data-look=light]{--bg:#fbfaf8;--ink:#1c1b19;--dim:#76726b;--card:#fff}
*{box-sizing:border-box;min-width:0}body{margin:0;height:100vh;display:grid;grid-template-columns:230px minmax(0,1fr);background:var(--bg);color:var(--ink);font:14px/1.5 Inter,system-ui,sans-serif}
nav{padding:16px 10px;border-right:1px solid #8883}nav a{display:block;padding:8px 10px;border-radius:var(--round);color:inherit;text-decoration:none}nav a.on{background:var(--card)}
main{display:grid;grid-template-rows:auto minmax(0,1fr) auto}header{padding:16px 24px;font-weight:650;font-size:18px}section{padding:0 24px;overflow:auto}.msg{max-width:60ch;margin:0 0 12px;padding:12px 16px;border-radius:var(--round);background:var(--card)}
.msg.me{margin-left:auto;background:var(--accent);color:#fff}form{display:flex;gap:8px;padding:16px 24px}input{flex:1;height:42px;padding:0 14px;border:1px solid #8885;border-radius:var(--round);background:none;color:inherit;font:inherit}button{height:42px;padding:0 18px;border:0;border-radius:var(--round);background:var(--accent);color:#fff;font:inherit;font-weight:600}
:root[data-density=compact] .msg{padding:6px 12px;margin-bottom:6px}</style></head><body><nav><a class=on href="#A1">Harbour survey</a><a href="#A2">Attachments</a><a data-go="A3">On the phone</a></nav>
<main><header>Harbour survey</header><section id=log></section><form><input id=box placeholder="Write a message"><button class=send>Send</button></form></main>
<script>{const all=[['','The north quay is measured. Twelve moorings are free.'],['me','Which of them take a boat of 14 metres?'],['','Four of them: 3, 7, 8 and 11. Number 7 has power.']];
const draw=()=>{log.innerHTML=all.map(([c],n)=>\`<p class="msg \${c}"></p>\`).join('');[...log.children].forEach((p,n)=>p.textContent=all[n][1])};draw();
document.forms[0].onsubmit=e=>{e.preventDefault();if(box.value){all.push(['me',box.value]);box.value='';draw()}};
addEventListener('message',e=>{if(e.data&&e.data.test==='look')top.postMessage({answer:'look',board:window.natter.board,accent:getComputedStyle(document.documentElement).getPropertyValue('--accent').trim(),density:document.documentElement.dataset.density||'',round:getComputedStyle(document.querySelector('.msg')).borderRadius,stored:(localStorage.setItem('a','1'),localStorage.getItem('a')),marks:document.querySelectorAll('div[style*="2147483647"] div').length,n:log.children.length},'*');
 if(e.data&&e.data.test==='press')document.querySelector(e.data.at).click();
 if(e.data&&e.data.test==='away')location.href=e.data.to;})}</` + `script></body></html>`;
  const SHOP = `<!doctype html><html><head><style>*{box-sizing:border-box}body{margin:0;background:#f2c14e;color:#1b2a41;font:16px/1.5 Georgia,serif}h1{margin:0;padding:80px 60px 20px;font-size:96px;line-height:1}p{padding:0 60px;max-width:50ch}i{display:block;height:320px;margin:40px 0 0;background:#d1495b;border-radius:50% 50% 0 0}footer{padding:60px;background:#1b2a41;color:#f2c14e}</style></head><body><h1>Oranges, picked on Tuesday</h1><p>From Vila Nova to your kitchen in two days. A crate feeds a family of four for a week.</p><i></i><footer>Closed on Sundays</footer><script>nothingHere()</` + `script></body></html>`;
  const PHONE = CHAT.replace('grid-template-columns:230px minmax(0,1fr)', 'grid-template-columns:minmax(0,1fr)').replace('nav{', 'nav{display:none;');
  const A = 'A. Workspace: everything in reach of a sidebar', B = 'B. Market stall: one loud page';
  const tweaks = () => [{ name: '--accent', label: 'Accent', kind: 'color', value: '#7c5cff' },
    { name: '--round', label: 'Corners', kind: 'range', value: '12', min: 0, max: 28, unit: 'px' },
    { name: 'density', label: 'Density', kind: 'choice', value: 'cosy', options: ['cosy', 'compact'] },
    { name: 'help', label: 'Show help', kind: 'switch', value: 'off' },
    { name: 'font', label: 'Type', kind: 'choice', value: 'Inter, as the system has it', options: ['Inter, as the system has it', 'Libre Franklin 800'] }];
  const board = (id, title, section, width, height, html, more) => Object.assign({ id, title, section, width, height, html, stamp: 's1', before: false,
    file: id.toLowerCase() + '.html', path: 'designs/x/' + id.toLowerCase() + '.html' }, more);
  const D = window.__designs = [
    { slug: 'harbour-chat', name: 'Harbour chat options', touched: 2, path: 'designs/harbour-chat', boards: [
      board('A1', 'Conversation', A, 1280, 800, CHAT, { tweaks: tweaks(), before: true }),
      board('A2', 'Attachments, on the iMac, light', A, 1280, 800, CHAT.replace('<html>', '<html data-look=light>'), { tweaks: tweaks().slice(0, 2) }),
      board('A3', 'On the phone', A, 390, 844, PHONE), board('B1', 'Front page', B, 1280, 1500, SHOP),
      board('B2', 'Front page on a phone', B, 390, 844, SHOP.replace('96px', '52px').replace(/60px/g, '22px'))] },
    { slug: 'poster', name: 'Poster', touched: 1, path: 'designs/poster', boards: [board('1', 'Poster', '', 800, 1100, SHOP)] },
    // A way through three screens, composed by the model: placed one by one, under a title, with arrows.
    { slug: 'checkout', name: 'Checkout', touched: 0, path: 'designs/checkout', boards: [board('cart', 'Cart', '', 390, 844, PHONE, { place: [0, 400] }),
      board('pay', 'Payment', '', 390, 844, PHONE, { place: [740, 400] }), board('declined', 'Card declined', '', 390, 844, PHONE, { place: [740, 1500] })],
      notes: [{ id: 'title', text: 'From the cart to the paid order', size: 'title', letters: 96, line: 1.1, above: false, at: { x: 0, y: 0, w: 1500, h: 106 } },
        { id: 'why', text: 'Nobody has to type the card again here.', size: 'text', letters: 30, line: 1.5, above: false, at: { x: 1200, y: 1500, w: 560, h: 90 } }],
      arrows: [{ from: 'cart', to: 'pay', text: 'pays' }, { from: 'PAY', to: 'declined', text: 'bank says no' }, { from: 'declined', to: 'pay' }, { from: 'pay', to: 'nowhere' }] }];
  const said = (id, role, body, more) => Object.assign({ id, role, body, when: '10:00', when_secs: 1000, when_full: '', tool: '', tool_name: '', mono: false,
    failed: false, reasoning: '', reasoning_ms: 0, attachments: [], work: [], work_head: '', thought_offsets: [] }, more);
  const S = window.__state = {
    rev: 1, chatting: { collapse_thinking: true, grow_thinking: true, tools_in_thinking: true, collapse_tools: true, corporate: false, send_anim: false },
    chat: { id: 'c1', title: 'Harbour' }, model: { id: 'm', name: 'Model', kind: 'text' }, context: { total: 0, used: 0 }, repository: { id: '', name: '' },
    repositories: [], models: [], handoffs: [], compaction: {}, generating: false, live: '', reasoning: '', live_tools: [], tool_previews: [], live_work: [],
    live_work_head: '', messages: [said('1', 'You', 'Give me two directions for the chat window of the harbour app.'),
      said('2', 'Tool', 'design: Harbour chat options\nid: A1\nhtml: <b>x</b>', { tool: 'Board A1 is on the canvas.', tool_name: 'mockup_board' }),
      said('4', 'Assistant', 'Two directions stand on the canvas.')] };
  window.__done = [];
  window.__fetched = [];
  const answer = (value, wait) => new Promise(go => setTimeout(() => go({ ok: true, json: () => Promise.resolve(value), blob: () => Promise.resolve(new Blob(['x'])) }), wait || 0));
  // Where everything stands, as src/mockup/plane.rs says it: groups in rows, or boards at the place they have.
  const lay = design => {
    let y = 0;
    design.heads = [];
    Array.from(new Set(design.boards.map(one => one.section))).forEach(section => {
      let x = 0, high = 0;
      design.boards.filter(one => one.section === section).forEach(one => {
        one.at = typeof one.x === 'number' ? { x: one.x, y: one.y } : one.place ? { x: one.place[0], y: one.place[1] } : { x, y };
        one.called = /\d/.test(one.id) ? one.id + ' ' + one.title : one.title;
        x += one.width + 96;
        high = Math.max(high, one.height);
      });
      if (section) { design.heads.push({ title: section, x: 0, y, w: null }); }
      y += high + 250;
    });
    return Object.assign({ notes: [], arrows: [] }, design);
  };
  const listed = writing => {
    const all = JSON.parse(JSON.stringify(D, (key, value) => (key === 'html' ? undefined : value)));
    writing.forEach(head => {
      let design = head.design ? all.find(one => one.name === head.design) : all[0];
      if (!design) { all.unshift(design = { slug: head.design.toLowerCase().replace(/ /g, '-'), name: head.design, boards: [] }); }
      const there = design.boards.find(one => one.id === head.id), wide = head.width || (there ? there.width : 1280);
      const made = Object.assign(there || { id: head.id, title: '', section: '', stamp: '', tweaks: [] }, { draft: true, width: wide, height: head.height || (there ? there.height : wide < 1000 ? 1100 : 800) });
      if (head.title) { made.title = head.title; }
      if (head.section) { made.section = head.section; }
      if (!there) { design.boards.push(made); }
    });
    return all.map(lay);
  };
  const work = (what, asked) => {
    if (what === 'mockups') { return { ok: true, rules: given.RULES, designs: listed(asked ? JSON.parse(asked) : []) }; }
    if (what !== 'mockup') { return { ok: false }; }
    const [slug, id] = asked.split('/'), design = D.find(one => one.slug === slug), one = design && design.boards.find(each => each.id === id);
    if (!one) { return { ok: false, status: 'That board is not there any more' }; }
    const values = {};
    (one.tweaks || []).forEach(each => { values[each.name] = ((one.values || {})[each.name] || each.value) + (each.kind === 'range' ? each.unit : ''); });
    const told = { id: one.id, boards: design.boards.map(each => ({ id: each.id, title: each.title })), values, lines: 0 };
    return { ok: true, page: one.html.replace('<head>', () => '<head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="' + given.RULES
      + '"><script>(' + given.FRAME + ')(' + JSON.stringify(told) + ');</' + 'script>') };
  };
  const act = asked => {
    window.__done.push(asked);
    const design = D.find(one => one.slug === asked.design), one = design.boards.find(each => each.id === asked.board);
    if (asked.op === 'move') { one.x = asked.x; one.y = asked.y; }
    if (asked.op === 'tidy') { design.boards.forEach(each => { delete each.x; delete each.y; }); }
    if (asked.op === 'set') { asked.boards.forEach(id => { const each = design.boards.find(held => held.id === id); (each.values = each.values || {})[asked.name] = asked.value; }); }
    if (asked.op === 'remove') { window.__gone = one; design.boards.splice(design.boards.indexOf(one), 1); }
    if (asked.op === 'restore') { design.boards.push(window.__gone); }
    return { ok: true };
  };
  window.post = () => Promise.resolve({});
  window.fetch = (url, more) => {
    window.__fetched.push(String(url));
    const [where, query] = String(url).split('?'), asked = new URLSearchParams(query);
    if (where === '/api/workspace') { return answer(work(asked.get('what'), asked.get('path')), 20); }
    if (where === '/api/mockup') { return answer(act(JSON.parse(more.body))); }
    return where === '/api/state' ? new Promise(() => {}) : answer({ ok: true });
  };
  window.__push = more => {
    Object.assign(S, more);
    S.rev += 1;
    cur = S;
    dispatchEvent(new CustomEvent('autumn-agentic-state', { detail: S }));
  };
  document.body.classList.remove('home');
  cur = S;
  readChatting(S);
  drawThread(S);
  window.__push({});
}

async function useIt(leak) {
  const sleep = ms => new Promise(go => setTimeout(go, ms));
  const out = [], $ = s => document.querySelector(s), $$ = s => Array.from(document.querySelectorAll(s));
  const ok = (good, words, more) => out.push((good ? 'ok ' : 'BAD ') + words + (good ? '' : ' :: ' + JSON.stringify(more)));
  const S = window.__state, D = window.__designs, push = window.__push;
  const done = window.__done;
  const heard = []; addEventListener('message', e => { if (e.data && e.data.answer) heard.push(e.data); });
  const ptr = (el, type, x, y, more) => el.dispatchEvent(new PointerEvent(type, Object.assign({ bubbles: true, cancelable: true, clientX: x, clientY: y, pointerId: 1, button: 0, pointerType: 'mouse' }, more)));
  const middle = el => { const b = el.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; };
  const drag = async (el, dx, dy) => { const [x, y] = middle(el); ptr(el, 'pointerdown', x, y); ptr(el, 'pointermove', x + dx / 2, y + dy / 2); ptr(el, 'pointermove', x + dx, y + dy); ptr(el, 'pointerup', x + dx, y + dy); await sleep(30); };
  const click = async el => { const [x, y] = middle(el); ptr(el, 'pointerdown', x, y); ptr(el, 'pointerup', x, y); await sleep(30); };
  const shield = id => $(`.mk-shield[data-board="${id}"]`), label = id => $(`.mk-label[data-board="${id}"]`), box = id => shield(id).parentNode;
  const frame = id => box(id).querySelector('iframe').contentWindow[0];
  const look = async id => { heard.length = 0; frame(id).postMessage({ test: 'look' }, '*'); for (let n = 0; n < 40 && !heard.length; n++) await sleep(25); return heard[0] || {}; };
  const world = () => $('.mk-world').style.transform.match(/-?[\d.]+(?:e-?\d+)?/g).map(Number);
  const key = (el, k) => el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
  const live = () => { const one = $('.mk-label.live'); return one ? one.dataset.board : ''; };
  const stage = () => $('.mk-stage');

  autumnMockups.open();
  await sleep(1300);
  for (let n = 0; n < 40 && $('.mk-label[data-board="B1"] .mk-bad').hidden; n++) { await sleep(50); }
  ok($$('.mk-board').length === 5 && $$('.mk-row').map(r => r.textContent[0]).join('') === 'AB', 'five boards in two rows');
  ok($('.general-sidebar-tab.active .general-sidebar-tab-label').textContent === 'Harbour chat options', 'the tab has the name of the design');
  ok($$('.answer-end .mk-open').length === 1, 'the answer ends with a button to the canvas');
  const first = await look('A1');
  ok(first.board === 'A1' && first.accent === '#7c5cff' && first.round === '12px' && first.density === 'cosy' && first.stored === '1', 'the page runs, has storage and the values', first);
  ok(!label('B1').querySelector('.mk-bad').hidden && label('A1').querySelector('.mk-bad').hidden, 'a fault of a page is marked');

  let was = world();
  await drag(stage(), 0, 0);
  await drag(shield('A1'), 60, 30);
  let now = world();
  ok(Math.abs(now[0] - was[0] - 60) < 1 && Math.abs(now[1] - was[1] - 30) < 1 && !live(), 'a drag over a board moves the plane', [was, now]);
  await click(shield('A1'));
  ok(live() === 'A1' && getComputedStyle(shield('A1')).display === 'none', 'a press makes a board live');
  key(stage(), 'Escape');
  ok(!live() && autumnSidebar.isOpen(), 'Escape leaves it and the sidebar stays');
  const r = stage().getBoundingClientRect(), px = 200, py = 150;
  was = world();
  stage().dispatchEvent(new WheelEvent('wheel', { deltaY: -120, ctrlKey: true, clientX: r.x + px, clientY: r.y + py, bubbles: true, cancelable: true }));
  now = world();
  ok(now[2] > was[2] * 1.3 && Math.abs((px - was[0]) / was[2] - (px - now[0]) / now[2]) < 1 && Math.abs((py - was[1]) / was[2] - (py - now[1]) / now[2]) < 1, 'the wheel zooms at the pointer', [was, now]);
  was = world();
  stage().dispatchEvent(new WheelEvent('wheel', { deltaY: 40, deltaX: 10, bubbles: true, cancelable: true }));
  now = world();
  ok(now[0] - was[0] === -10 && now[1] - was[1] === -40, 'the wheel moves the plane', [was, now]);
  ptr(stage(), 'pointerdown', r.x + 100, r.y + 100, { pointerId: 5, pointerType: 'touch' });
  ptr(stage(), 'pointerdown', r.x + 200, r.y + 100, { pointerId: 6, pointerType: 'touch' });
  was = world();
  ptr(stage(), 'pointermove', r.x + 300, r.y + 100, { pointerId: 6, pointerType: 'touch' });
  now = world();
  ok(Math.abs(now[2] / was[2] - 2) < 0.02, 'two fingers zoom', [was, now]);
  ptr(stage(), 'pointerup', r.x + 100, r.y + 100, { pointerId: 5 });
  ptr(stage(), 'pointerup', r.x + 300, r.y + 100, { pointerId: 6 });
  key(stage(), '1');
  await sleep(400);

  await drag(label('A2').querySelector('.mk-name'), 0, 50);
  let last = done[done.length - 1];
  ok(last && last.op === 'move' && last.board === 'A2' && last.y > 200 && last.design === 'harbour-chat' && last.chat === 'c1', 'a label moves its board', last);
  $('.mk-pick').click();
  await sleep(30);
  ok($$('.mk-menu button').length === 5, 'the menu has the designs, rename and tidy', $$('.mk-menu button').map(b => b.textContent));
  $$('.mk-menu button')[4].click();
  await sleep(500);
  ok(done[done.length - 1].op === 'tidy' && box('A2').style.top === '0px', 'the boards go back in rows', box('A2').style.top);

  frame('A1').postMessage({ test: 'press', at: '[data-go]' }, '*');
  await sleep(500);
  ok(live() === 'A3', 'data-go leads to another board', live());
  frame('A1').postMessage({ test: 'press', at: 'a[href="#A2"]' }, '*');
  await sleep(500);
  ok(live() === 'A2', 'a link to a board does too', live());
  frame('A1').postMessage({ test: 'press', at: '.send' }, '*');
  await sleep(100);
  ok((await look('A1')).n === 3, 'a form does not leave the page');

  await click(stage());
  key(stage(), '1');
  await sleep(400);
  $$('.mk-bar .mk-ic')[0].click();
  let [x, y] = middle(shield('A1')); const b = shield('A1').getBoundingClientRect();
  x = b.x + b.width * .27; y = b.y + b.height * .1;
  ptr(shield('A1'), 'pointermove', x, y);
  const marked = await look('A1');
  ok(marked.marks === 2, 'pointing marks the element and those alike', marked);
  ptr(shield('A1'), 'pointerdown', x, y);
  ptr(shield('A1'), 'pointerup', x, y);
  await sleep(250);
  ok(!$('.mk-note').hidden && /north quay/.test($('.mk-note code').textContent), 'a press asks what should change', $('.mk-note code') && $('.mk-note code').textContent);
  $('.mk-note textarea').value = 'make it larger';
  $('.mk-note textarea').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  await sleep(60);
  const draft = document.getElementById('draft').value;
  ok(/^Board A1 “Conversation” of “Harbour chat options”, `<p class="msg ">` “The north quay.*” \(one of 2 alike\): make it larger$/.test(draft), 'the words stand in the message box', draft);
  key(stage(), 'Escape');
  ok(!stage().classList.contains('point') && (await look('A1')).marks === 0, 'Escape ends the pointing');

  await click(shield('A1'));
  $$('.mk-bar .mk-ic')[2].click();
  await sleep(350);
  const fields = $$('.mk-field'); ok(fields.length === 6, 'the panel has five settings and the switch for the row', fields.map(f => f.textContent));
  const well = $('.mk-side input[type=color]'); well.value = '#ff0000'; well.dispatchEvent(new Event('input'));
  let seen = await look('A1');
  ok(seen.accent === '#ff0000' && (await look('A2')).accent === '#7c5cff', 'a setting changes its board at once and no other', seen);
  $$('.mk-flip')[1].click();
  const slide = $('.mk-side input[type=range]'); slide.value = 20; slide.dispatchEvent(new Event('input'));
  $$('.mk-ways button')[1].click();
  await sleep(500);
  seen = await look('A1');
  const other = await look('A2');
  ok(seen.round === '20px' && other.round === '20px' && seen.density === 'compact', 'and with the switch the whole row', [seen, other]);
  const sets = done.filter(d => d.op === 'set'); ok(sets.length === 3 && sets.some(d => d.name === '--round' && d.value === '20' && d.boards.join() === 'A1,A2') && sets.some(d => d.name === 'density' && d.boards.length === 1 || d.boards.length === 2), 'what was set is kept', sets);
  $$('.mk-field.set .mk-undo')[0].click();
  await sleep(500);
  ok((await look('A1')).accent === '#7c5cff' && done[done.length - 1].value === '#7c5cff', 'and put back', done[done.length - 1]);
  $$('.mk-do').find(b => /Take off/.test(b.textContent)).click();
  await sleep(400);
  ok(!shield('A1') && /off the canvas/.test($('.mk-said').textContent), 'a board is taken off');
  $('.mk-said button').click();
  await sleep(500);
  ok(!!shield('A1') && done[done.length - 1].op === 'restore', 'and put back');

  await click(shield('A2'));
  $$('.mk-bar .mk-ic')[1].click();
  await sleep(500);
  ok($('.mk-show') && /A2/.test($('.mk-show b').textContent) && $('.mk-show iframe'), 'a board is presented alone');
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
  await sleep(300);
  ok(/A3/.test($('.mk-show b').textContent), 'the arrow goes on', $('.mk-show b').textContent);
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  ok(!$('.mk-show') && autumnSidebar.isOpen(), 'Escape ends it');

  // The model writes a new board, and one anew.
  const page = '<!doctype html><html><head><style>body{background:#0a7}</style></head><body><h1>Growing</h1>';
  push({ generating: true, live_tools: [{ name: 'mockup_board', command: 'design: Harbour chat options\nid: A4\ntitle: Late\nsection: ' + D[0].boards[0].section + '\nwidth: 600\nhtml: ' + page, done: false }] });
  await sleep(500);
  ok(label('A4') && label('A4').classList.contains('writing') && box('A4').style.width === '600px' && box('A4').style.height === '1100px', 'a board that is written stands on the plane', label('A4') && box('A4').style.cssText);
  const drafted = box('A4').querySelector('iframe');
  push({ live_tools: [{ name: 'mockup_board', command: S.live_tools[0].command + '<p>more</p></body></html>', done: true }, { name: 'mockup_board', command: 'design: Harbour chat options\nid: B1\ntitle: Front page\nhtml: ' + page, done: false }] });
  await sleep(500);
  ok(box('A4').querySelector('iframe') === drafted && !label('A4').classList.contains('writing') && label('B1').classList.contains('writing') && box('B1').style.width === '1280px', 'the next one is written beside it');
  D[0].boards.push({ id: 'A4', title: 'Late', section: D[0].boards[0].section, width: 600, height: 1100, stamp: 'n1', html: page + '</body></html>', tweaks: [] }); D[0].boards.find(b => b.id === 'B1').stamp = 's2';
  S.messages.push(Object.assign({}, S.messages[1], { id: '9' }), Object.assign({}, S.messages[1], { id: '10' }));
  push({ generating: false, live_tools: [] });
  await sleep(900);
  ok(box('A4') && box('A4').querySelectorAll('iframe').length === 1 && box('A4').querySelector('iframe') !== drafted && !$('.mk-label.writing'), 'the finished pages take their places', box('A4') && box('A4').querySelectorAll('iframe').length);

  $('.mk-pick').click();
  await sleep(30);
  $$('.mk-menu button').find(b => /Poster/.test(b.textContent)).click();
  await sleep(400);
  ok($$('.mk-board').length === 1 && !!shield('1'), 'the other design is shown');

  // A canvas the model laid out in its own way.
  $('.mk-pick').click();
  await sleep(30);
  $$('.mk-menu button').find(b => /Checkout/.test(b.textContent)).click();
  await sleep(700);
  ok($$('.mk-board').length === 3 && box('pay').style.left === '740px' && box('declined').style.top === '1500px' && !$('.mk-row'), 'boards stand where they were placed, without headings', $$('.mk-board').map(b => b.style.cssText));
  ok(label('cart').textContent === 'Cart' && label('declined').textContent === 'Card declined', 'a board is called by its title', label('cart').textContent);
  const notes = $$('.mk-words');
  ok(notes.length === 2 && notes.some(n => n.classList.contains('title') && getComputedStyle(n).fontSize === '96px') && notes.every(n => n.firstChild.offsetHeight <= n.offsetHeight + 1), 'the words are on the canvas and fit their room',
    notes.map(n => [n.firstChild.offsetHeight, n.offsetHeight]));
  const lines = $$('.mk-ways-on path'), first3 = lines.map(l => l.getBoundingClientRect()), from = box('cart').getBoundingClientRect(), to = box('pay').getBoundingClientRect();
  ok(lines.length === 3 && Math.abs(first3[0].left - from.right) < 8 && Math.abs(first3[0].right - to.left) < 8 && $$('.mk-ways-on text').length === 2, 'arrows go from board to board', [first3, from, to]);
  ok(Math.abs(first3[1].left - first3[2].left) > 10, 'and two that go there and back lie beside each other');
  const [cx, cy] = middle(label('pay').querySelector('.mk-name'));
  ptr(label('pay').querySelector('.mk-name'), 'pointerdown', cx, cy);
  ptr(label('pay').querySelector('.mk-name'), 'pointermove', cx + 40, cy + 10);
  ok(Math.abs($('.mk-ways-on path').getBoundingClientRect().right - box('pay').getBoundingClientRect().left) < 8, 'an arrow follows a board that is moved');
  ptr(label('pay').querySelector('.mk-name'), 'pointerup', cx + 40, cy + 10);
  push({ chat: { id: 'c2', title: 'x' } });
  await sleep(300);

  const inner = $('.mk-board iframe');
  ok(!!inner, 'a chat shows its designs');
  $$('.mk-label .mk-ic')[1].click();
  await sleep(50);
  ok($$('.mk-menu button').length === 2, 'a board can be saved in two ways');
  $$('.mk-menu button')[1].click();
  await sleep(300);
  ok(/Saved/.test($('.mk-said').textContent) && window.__fetched.some(u => /mockup_file\?chat=c2|save_mockup/.test(u)), 'and is saved', $('.mk-said').textContent);

  frame('A1').postMessage({ test: 'away', to: leak }, '*');
  await sleep(500);
  return out;
}

// The model writes the first design of a chat.
async function writeIt() {
  const sleep = ms => new Promise(go => setTimeout(go, ms));
  const out = [], $ = s => document.querySelector(s), $$ = s => Array.from(document.querySelectorAll(s));
  const ok = (good, words, more) => out.push((good ? 'ok ' : 'BAD ') + words + (good ? '' : ' :: ' + JSON.stringify(more)));
  const S = window.__state, D = window.__designs, push = window.__push;
  const small = innerWidth <= 760;
  const page = `<!doctype html><html><head><style>:root{--a:#e4572e}body{margin:0;font:17px/1.5 Georgia,serif;background:#f7f1e3;color:#23180d}header{padding:26px 48px;display:flex;gap:28px}h1{margin:0;padding:40px 48px;font-size:86px;line-height:1;max-width:12ch}section{display:grid;grid-template-columns:repeat(3,1fr);gap:20px;padding:48px}article{height:220px;border-radius:14px;background:var(--a);color:#fff;padding:20px}</style></head><body><header><b>Vila Nova</b><a>Crates</a><a>Recipes</a><a>Visit</a></header><h1>Oranges, picked on Tuesday</h1><section><article>Small crate, 5 kg</article><article>Family crate, 12 kg</article><article>`;
  D.length = 0;
  S.messages = [S.messages[0]];
  push({ generating: true });
  const call = (html, done) => [{ name: 'mockup_board', command: 'design: Orange shop\nid: A1\ntitle: Front page\nsection: A. Poster: one loud page' + (html === null ? '' : '\nhtml: ' + html), done: !!done }];
  push({ live_tools: call(null) });
  await sleep(200);
  if (small) {
    ok(!$('.mk'), 'on a small screen the canvas does not lie over the chat'); autumnMockups.open();
    await sleep(300);
    push({ live_tools: call(page) });
    await sleep(700);
    ok($('.mk').classList.contains('narrow'), 'the tab is laid out for a small screen');
  } else {
    ok($('.mk') && autumnSidebar.isOpen() && document.activeElement !== $('.mk-stage'), 'the canvas opens by itself and leaves the keyboard alone');
    for (let n = 60; n < page.length; n += 90) { push({ live_tools: call(page.slice(0, n)) });
    await sleep(20); }
    push({ live_tools: call(page) });
    await sleep(600);
    ok($$('.mk-board').length === 1 && $('.mk-label.writing') && $('.mk-none').hidden && $('.mk-pick span').textContent === 'Orange shop', 'the first board grows on it', $('.mk-pick span').textContent);
  }
  const drafted = $('.mk-board iframe');
    S.messages.push({ id: 't', role: 'Tool', body: '', tool: 'Running ...', tool_name: 'mockup_board', attachments: [], work: [], when: '' });
    push({ live_tools: [] });
    await sleep(150);
    ok($('.mk-board iframe') === drafted, 'and stays until its call has run');
    D.push({ slug: 'orange-shop', name: 'Orange shop', touched: 9, path: 'designs/orange-shop', boards: [{ id: 'A1', title: 'Front page', section: 'A. Poster: one loud page', width: 1280, height: 800, stamp: 'z', html: page + 'Gift crate</article></section></body></html>', tweaks: [{ name: '--a', label: 'Accent', kind: 'color', value: '#e4572e' }] }] });
    S.messages[1].tool = 'Board A1 is on the canvas';
    push({});
    let blank = 0; for (let n = 0; n < 40; n++) { if (!$('.mk-board iframe')) blank++;
    await sleep(20); }
    ok(!blank && $$('.mk-board iframe').length === 1 && $('.mk-board iframe') !== drafted && !$('.mk-label.writing'), 'the finished page takes its place without a blank', [blank, $$('.mk-board iframe').length]);
    const id = autumnSidebar.active().id; autumnSidebar.close(id); push({ live_tools: call(page).map(c => Object.assign(c, { command: c.command.replace('A1', 'A2') })) }); await sleep(200); ok(!$('.mk'), 'closed by the user, it stays closed for this answer');
    autumnMockups.open();
    await sleep(700);
    push({ live_tools: [], generating: false });
    await sleep(600);
    ok($$('.mk-board').length === 1, 'a board that was given up is gone', $$('.mk-board').length);
  return out;
}

// ---- from outside

(async () => {
  const leaks = [];
  const server = http.createServer((request, reply) => { leaks.push(request.url); reply.end('x'); }).listen(0, '127.0.0.1');
  await new Promise(go => server.once('listening', go));
  const leak = 'http://127.0.0.1:' + server.address().port + '/leak';
  const browser = await puppeteer.launch({ headless: 'new', args: ['--no-sandbox', '--allow-file-access-from-files'] });
  let bad = 0;
  for (const file of PAGES) {
    const name = path.basename(path.dirname(file));
    for (const [what, wide, high, run] of [['use', 1700, 900, useIt], ['write', 1700, 900, writeIt], ['write-small', 390, 800, writeIt]]) {
      const page = await browser.newPage();
      await page.setViewport({ width: wide, height: high });
      await page.goto('file://' + file);
      await page.evaluate(setUp, GIVEN);
      const lines = await page.evaluate(run, leak);
      if (process.argv[2]) { await page.screenshot({ path: path.join(process.argv[2], 'mockup-' + name + '-' + what + '.png') }); }
      lines.forEach(line => { if (!line.startsWith('ok')) { bad += 1; } console.log(name + ' ' + what + ': ' + line); });
      await page.close();
    }
  }
  if (leaks.length) { bad += 1; console.log('BAD a page left its frame for ' + leaks.join(', ')); }
  await browser.close();
  server.close();
  console.log(bad ? bad + ' faults' : 'all good');
  process.exit(bad ? 1 : 0);
})();
