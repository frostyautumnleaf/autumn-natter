// The progress list: what the model says it is doing in this chat, in a block that is always the last
// thing of the chat. The program keeps the list and gives it with the state (`chat.progress_list`);
// this draws it. The circles of the items hang on one line that fills as the work goes on, the item
// being worked on is opened and says what the model does at this moment, and a finished item is
// struck through. A list whose items are all done folds to one line.
(function () {
  'use strict';

  // The most items that are seen at once, and how long the list stays where the user scrolled it.
  const SHOWN = 10;
  const HELD_MS = 8000;
  // How long the last item is seen struck through before the finished list folds.
  const FOLD_MS = 1100;

  const style = document.createElement('style');
  style.textContent = `
    #progresslist { container-type: inline-size; margin: 18px 0 0; --pl-r: 14px; --pl-row: 32px; --pl-now: 56px; }
    body.look-terminal #progresslist { --pl-r: 7px; }
    body.look-panels #progresslist { --pl-r: 10px; }
    body.look-bark #progresslist { --pl-r: 18px; }
    body.look-ledger #progresslist { --pl-r: 0px; }
    .pl { position: relative; padding: 8px; border: 1px solid var(--line); border-radius: var(--pl-r);
      background: color-mix(in srgb, var(--surface) 72%, transparent); font-size: 14.5px; line-height: 1.5; }
    body.look-ledger .pl { border-width: 1px 0; background: none; }
    .pl svg { fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round;
      flex: none; }
    .pl-view { position: relative; overflow-y: auto; scrollbar-width: thin;
      scrollbar-color: var(--line-strong) transparent; outline: 0; border-radius: calc(var(--pl-r) - 5px);
      max-height: calc(var(--pl-row) * ${SHOWN - 1} + var(--pl-now)); transition: max-height .35s ease; }
    .pl-view:focus-visible { box-shadow: 0 0 0 2px var(--accent); }
    .pl-view.up { -webkit-mask-image: linear-gradient(transparent, #000 22px); mask-image: linear-gradient(transparent, #000 22px); }
    .pl-view.down { -webkit-mask-image: linear-gradient(#000 calc(100% - 22px), transparent);
      mask-image: linear-gradient(#000 calc(100% - 22px), transparent); }
    .pl-view.up.down { -webkit-mask-image: linear-gradient(transparent, #000 22px, #000 calc(100% - 22px), transparent);
      mask-image: linear-gradient(transparent, #000 22px, #000 calc(100% - 22px), transparent); }
    .pl-view ol { list-style: none; margin: 0; padding: 0; }

    .pl-it { position: relative; display: flex; align-items: flex-start; gap: 14px; height: var(--pl-row);
      margin: 0; padding: 0 12px; overflow: hidden; color: var(--dim); border-radius: calc(var(--pl-r) - 5px);
      transition: height .3s ease, opacity .3s ease, color .3s ease; }
    .pl-it.now { height: var(--pl-now); color: var(--text); background: var(--accent-soft); }
    body.look-ledger .pl-it.now { border-radius: 0; }
    .pl-it.gone { height: 0; opacity: 0; }
    .pl-words { position: relative; flex: 1; min-width: 0; }
    /* The status in words, for who hears the page. */
    .pl-said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
    /* The line through a finished item is drawn from its first letter to its last. */
    .pl-t { display: block; width: fit-content; max-width: 100%; line-height: 32px; overflow: hidden;
      text-overflow: ellipsis; white-space: nowrap;
      background: linear-gradient(currentColor, currentColor) 0 calc(50% + 1px) / 0 1px no-repeat;
      transition: background-size .45s ease .15s; }
    .pl-it.done .pl-t { background-size: 100% 1px; }
    .pl-it.now .pl-t { font-weight: 600; }
    .pl-t.leave { position: absolute; inset: 0 auto auto 0; animation: pl-leave .34s ease both; }
    .pl-t.enter { animation: pl-enter .34s ease both; }
    @keyframes pl-leave { to { transform: translateY(-90%); opacity: 0; } }
    @keyframes pl-enter { from { transform: translateY(90%); opacity: 0; } }
    .pl-it.lit::after { content: ''; position: absolute; inset: 2px 0; border-radius: 8px; background: var(--accent-soft);
      animation: pl-lit 1.6s ease both; pointer-events: none; }
    @keyframes pl-lit { from { opacity: 1; } to { opacity: 0; } }
    .pl-sub { display: none; margin-top: -5px; font-size: 12.5px; line-height: 20px; color: var(--dim);
      width: fit-content; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .pl-it.now .pl-sub { display: block; }
    .pl-ms { flex: none; font-size: 12.5px; line-height: 32px; color: var(--faint); white-space: nowrap;
      font-variant-numeric: tabular-nums; }
    .pl-it.now .pl-ms { color: var(--dim); }

    /* The line the circles hang on: whole behind the work, dashed before it. */
    .pl-it::before, .pl-it > i { content: ''; display: block; position: absolute; left: 20.5px; width: 1.5px; }
    .pl-it::before { top: 0; height: 5px; }
    .pl-it > i { top: 27px; bottom: 0; }
    .pl-it.todo::before, .pl-it.todo > i, .pl-it.now > i {
      background: repeating-linear-gradient(var(--line-strong) 0 2.5px, transparent 2.5px 5px); }
    .pl-it.done::before, .pl-it.done > i, .pl-it.now::before { background: color-mix(in srgb, var(--ink) 55%, transparent); }
    .pl-it:first-child::before, .pl-it:last-child > i { display: none; }

    /* The circle of an item: dashed, turning, closed with a check, or held. */
    .pl .pl-mk { position: relative; z-index: 1; width: 18px; height: 18px; margin-top: 7px; stroke-width: 1.5; }
    .pl-mk .dash, .pl-mk .turn { stroke-linecap: butt; }
    .pl-mk > * { transition: opacity .25s ease; }
    .pl-mk .turn, .pl-mk .full, .pl-mk .chk, .pl-mk .held { opacity: 0; }
    .pl-mk .turn { transform-origin: 8px 8px; }
    .now .pl-mk, .pl-all .pl-mk { color: var(--ink); }
    .done .pl-mk { color: color-mix(in srgb, var(--ink) 70%, var(--dim)); }
    .now .pl-mk .dash, .done .pl-mk .dash { opacity: 0; }
    .now .pl-mk .turn { opacity: 1; animation: pl-turn 2.6s linear infinite; }
    @keyframes pl-turn { to { transform: rotate(360deg); } }
    .done .pl-mk .full, .done .pl-mk .chk { opacity: 1; }
    .pl-mk .chk { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset .35s ease .12s; }
    .done .pl-mk .chk { stroke-dashoffset: 0; }
    .pl.held .now .pl-mk .turn { animation: none; opacity: .55; }
    .pl.held .now .pl-mk .held { opacity: 1; }

    .pl-back { position: absolute; left: 50%; bottom: 10px; z-index: 2; display: none; align-items: center; gap: 6px;
      height: 28px; padding: 0 12px 0 9px; border: 1px solid var(--line-strong); border-radius: 99px;
      background: var(--surface); color: var(--text); font: inherit; font-size: 12.5px; white-space: nowrap;
      box-shadow: var(--shadow-2); transform: translateX(-50%); cursor: pointer; }
    .pl-back svg { width: 13px; height: 13px; }
    .pl.reading:not(.over) .pl-back { display: flex; }

    /* All items done: one line, which opens the list again. */
    .pl-all { display: none; align-items: center; gap: 14px; width: 100%; min-height: 34px; padding: 4px 12px; border: 0;
      border-radius: calc(var(--pl-r) - 5px); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
    .pl-all .pl-mk { margin-top: 0; }
    .pl-all .pl-count { flex: 1; min-width: 0; }
    .pl-all .pl-ms { line-height: 1.5; color: var(--dim); }
    .pl-all .chev { width: 14px; height: 14px; color: var(--dim); transition: transform .2s; }
    .pl.open .pl-all .chev { transform: rotate(180deg); }
    .pl.over .pl-all { display: flex; }
    .pl.over .pl-view { max-height: 0; visibility: hidden; transition: max-height .35s ease, visibility 0s .35s; }
    .pl.over.open .pl-view { max-height: calc(var(--pl-row) * ${SHOWN}); visibility: visible; transition: max-height .35s ease; }

    @container (max-width: 560px) {
      .pl-it.now .pl-ms { position: absolute; right: 12px; bottom: 4px; line-height: 20px; }
      .pl-it.now .pl-sub { max-width: calc(100% - 64px); }
      .pl-it.now .pl-t { font-weight: 500; }
    }
    @media (prefers-reduced-motion: reduce) {
      .pl *, .pl *::before, .pl *::after { animation: none !important; transition: none !important; }
    }`;
  document.head.appendChild(style);

  const CLASS = { to_do: 'todo', in_progress: 'now', done: 'done' };
  const SAID = { to_do: 'To do: ', in_progress: 'In progress: ', done: 'Done: ' };

  let node = null;         // the block, while there is one
  let chat = '';           // the chat it belongs to
  let list = null;         // the list it shows, and when the page was given it
  let given = 0;
  let busy = false;        // the model is at work, so the clock runs
  let held = 0;            // the user scrolled in it: the timer that lets go again
  let folding = 0;
  let clock = 0;

  const part = name => node.querySelector(name);
  const still = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  function circle() {
    let turn = '';
    for (let n = 0; n < 8; n++) {
      turn += `<circle cx="8" cy="8" r="6.6" pathLength="8" stroke-dasharray=".6 7.4" stroke-dashoffset="${-n}" opacity="${(0.25 + 0.75 * (n + 1) / 8).toFixed(2)}"/>`;
    }
    return '<svg class="pl-mk" viewBox="0 0 16 16" aria-hidden="true">'
      + '<circle class="dash" cx="8" cy="8" r="6.6" pathLength="8" stroke-dasharray=".6 .4"/>'
      + `<g class="turn">${turn}</g><circle class="full" cx="8" cy="8" r="6.6"/>`
      + '<path class="chk" pathLength="1" d="M5.1 8.2 7.1 10.2 11 6"/>'
      + '<path class="held" d="M6.6 6.1v3.8M9.4 6.1v3.8"/></svg>';
  }

  function build() {
    node = make('section');
    node.id = 'progresslist';
    node.setAttribute('aria-label', 'Progress of the AI');
    node.innerHTML = '<div class="pl">'
      + `<button type="button" class="pl-all"><span class="done" style="display:grid">${circle()}</span>`
      + '<span class="pl-count"></span><span class="pl-ms"></span>'
      + '<svg class="chev" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6.4 8 10.4 12 6.4"/></svg></button>'
      + '<div class="pl-view" tabindex="0" role="group" aria-label="Items"><ol></ol></div>'
      + '<button type="button" class="pl-back"><svg viewBox="0 0 16 16" aria-hidden="true">'
      + '<path d="M8 3v9M4.5 8.8 8 12.3l3.5-3.5"/></svg>Back to the current item</button></div>';
    const view = part('.pl-view');
    // Turning the wheel in the list reads the list, and does not stop the chat from being followed.
    view.addEventListener('wheel', event => {
      if (event.deltaY < 0 ? view.scrollTop > 0 : view.scrollTop + view.clientHeight < view.scrollHeight - 1) {
        event.stopPropagation();
      }
      hold();
    }, { passive: true });
    view.addEventListener('touchmove', hold, { passive: true });
    view.addEventListener('pointerdown', event => { if (event.offsetX > view.clientWidth - 2) { hold(); } });
    view.addEventListener('keydown', event => { if (/^(Arrow|Page|Home|End)/.test(event.key)) { hold(); } });
    view.addEventListener('scroll', edges, { passive: true });
    part('.pl-back').addEventListener('click', () => { letGo(); toCurrent(false); });
    part('.pl-all').addEventListener('click', () => {
      const open = node.firstChild.classList.toggle('open');
      part('.pl-all').setAttribute('aria-expanded', String(open));
      if (open) { view.scrollTop = 0; }
      setTimeout(edges, 380);
    });
    // The block grows and folds after the chat was taken to its end.
    new ResizeObserver(() => { if (stick) { el.thread.scrollTop = el.thread.scrollHeight; } }).observe(node);
  }

  // ---- the place of the list: two finished items stay above the current one

  function edges() {
    if (!node) { return; }
    const view = part('.pl-view');
    view.classList.toggle('up', view.scrollTop > 4);
    view.classList.toggle('down', view.scrollTop + view.clientHeight < view.scrollHeight - 4);
  }
  function toCurrent(jump) {
    if (!node || held) { return; }
    const view = part('.pl-view');
    const at = list.items.findIndex(one => one.status === 'in_progress');
    let top = 0;
    if (list.items.length > SHOWN) { top = at < 0 ? view.scrollHeight : Math.max(0, at - 2) * 32; }
    view.scrollTo({ top, behavior: jump || still() ? 'auto' : 'smooth' });
    edges();
    setTimeout(edges, 420);
  }
  function hold() {
    const view = part('.pl-view');
    if (view.scrollHeight <= view.clientHeight + 2) { return; }
    clearTimeout(held);
    held = setTimeout(() => { letGo(); toCurrent(false); }, HELD_MS);
    node.firstChild.classList.add('reading');
  }
  function letGo() {
    clearTimeout(held);
    held = 0;
    if (node) { node.firstChild.classList.remove('reading'); }
  }

  // ---- the words

  function span(ms) {
    const seconds = Math.floor(ms / 1000);
    if (seconds < 60) { return seconds + ' s'; }
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) { return minutes + ' min' + (seconds % 60 ? ' ' + (seconds % 60) + ' s' : ''); }
    return Math.floor(minutes / 60) + ' h' + (minutes % 60 ? ' ' + (minutes % 60) + ' min' : '');
  }
  const spent = one => one.ms + (busy && one.status === 'in_progress' ? performance.now() - given : 0);
  // Items that were marked together took no time of their own.
  const timeOf = one => (one.status === 'in_progress' || (one.status === 'done' && one.ms >= 1000) ? span(spent(one)) : '');

  // What the model is doing at this moment, in the words the chat has for it.
  function doing(s) {
    if (!busy) { return 'Waiting for your next message'; }
    if (s.loading) { return 'The model is loading'; }
    if (s.summarising) { return 'Writing a summary of the chat'; }
    if (s.ask) { return 'Waiting for your answer'; }
    const last = (s.messages || []).findLast(one => one.role === 'Tool' && !one.quiet);
    if (last && /^running \.\.\.$/i.test(last.tool)) {
      return last.activity && last.activity.head || toolBox(last).querySelector('.cmd').textContent;
    }
    const preview = (s.tool_previews || []).at(-1);
    if (preview) { return preview.head; }
    const writing = (s.live_tools || []).at(-1);
    if (writing) { return writing.summary || (toolShape(writing.name).head || '') + (writing.target || ''); }
    if (String(s.live || '').trim() && (s.reasoning_done || !String(s.reasoning || '').trim())) { return 'Writing'; }
    return 'Thinking';
  }

  // ---- drawing

  function row(one) {
    const item = make('li', 'pl-it');
    item.dataset.number = one.number;
    item.innerHTML = circle() + '<i></i><span class="pl-words"><span class="pl-said"></span>'
      + '<span class="pl-t"></span><span class="pl-sub"></span></span><span class="pl-ms"></span>';
    item.querySelector('.pl-t').textContent = one.text;
    return item;
  }

  function reword(item, words) {
    const text = item.querySelector('.pl-t:not(.leave)');
    if (text.textContent === words) { return false; }
    const old = text.cloneNode(true);
    old.className = 'pl-t leave';
    old.setAttribute('aria-hidden', 'true');
    text.after(old);
    setTimeout(() => old.remove(), 340);
    text.textContent = words;
    text.classList.add('enter');
    setTimeout(() => text.classList.remove('enter'), 340);
    return true;
  }

  function light(item) {
    item.classList.add('lit');
    setTimeout(() => item.classList.remove('lit'), 1600);
  }

  function rows(jump, words) {
    const box = part('ol');
    const old = new Map(Array.from(box.children).filter(item => !item.classList.contains('gone'))
      .map(item => [item.dataset.number, item]));
    let before = null;
    for (const one of list.items) {
      let item = old.get(String(one.number));
      let fresh = false;
      if (item) { old.delete(String(one.number)); } else {
        item = row(one);
        fresh = !jump;
        if (fresh) { item.classList.add('gone'); }
      }
      // An item that is leaving keeps its place until it is gone.
      let next = before ? before.nextElementSibling : box.firstElementChild;
      while (next && next !== item && next.classList.contains('gone')) { next = next.nextElementSibling; }
      if (next !== item) { box.insertBefore(item, next); }
      if (fresh) { item.offsetHeight; item.classList.remove('gone'); light(item); }
      if (reword(item, one.text)) { light(item); }
      for (const word of ['todo', 'now', 'done']) { item.classList.toggle(word, CLASS[one.status] === word); }
      item.toggleAttribute('aria-current', one.status === 'in_progress');
      item.querySelector('.pl-said').textContent = SAID[one.status];
      const text = item.querySelector('.pl-t:not(.leave)');
      if (text.dataset.full !== one.text) { text.dataset.full = one.text; text.title = one.text; }
      if (one.status === 'in_progress') { textAppears(item.querySelector('.pl-sub'), words, !jump); }
      item.querySelector('.pl-ms').textContent = timeOf(one);
      before = item;
    }
    for (const item of old.values()) {
      item.classList.add('gone');
      setTimeout(() => item.remove(), 320);
    }
  }

  function tick() {
    if (!node || !busy) { clearInterval(clock); clock = 0; return; }
    const one = list.items.find(item => item.status === 'in_progress');
    const item = one && part(`.pl-it[data-number="${one.number}"]:not(.gone)`);
    if (item) { item.querySelector('.pl-ms').textContent = timeOf(one); }
  }

  function away() {
    clearTimeout(folding);
    folding = 0;
    letGo();
    if (node) { node.remove(); }
    node = null;
    list = null;
  }

  function draw(s) {
    const now = s && s.chat && s.chat.progress_list;
    const id = s && s.chat && s.chat.id || '';
    if (!now || !now.items.length || !(s.messages || []).length) { away(); chat = id; return; }
    // Another chat, or another list in this one: nothing of the old one moves over into it.
    const another = !node || !node.isConnected || chat !== id
      || !now.items.some(one => list.items.some(old => old.number === one.number && old.text === one.text));
    if (another) { away(); build(); chat = id; }
    if (now !== list) { list = now; given = performance.now(); }
    busy = !!(s.generating || s.summarising);
    rows(another, doing(s));

    const box = node.firstChild;
    const over = list.done === list.items.length;
    box.classList.toggle('held', !busy);
    part('.pl-count').textContent = 'All ' + list.items.length + ' done';
    part('.pl-all .pl-ms').textContent = span(list.items.reduce((sum, one) => sum + one.ms, 0));
    if (!over) {
      clearTimeout(folding);
      folding = 0;
      box.classList.remove('over', 'open');
    } else if (!box.classList.contains('over') && !folding) {
      const fold = () => { folding = 0; box.classList.add('over'); part('.pl-all').setAttribute('aria-expanded', 'false'); };
      if (another) { fold(); } else { folding = setTimeout(fold, FOLD_MS); }
    }
    // It is the last thing of the chat, whatever came.
    if (el.col.lastElementChild !== node) { el.col.appendChild(node); }
    toCurrent(another);
    if (busy && !clock) { clock = setInterval(tick, 1000); }
    if (stick) { el.thread.scrollTop = el.thread.scrollHeight; }
  }

  window.autumnProgress = { draw };
})();
