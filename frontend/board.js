// The Thinking board, in a tab of the general sidebar: cards with ideas, facts and questions, joined by threads. The user
// and the model work on it at the same time. Everything the user does goes to the program at once (`/api/board`,
// src/board), which holds the board, finds a place for new cards and tells the model what changed. The model's own
// changes come back with the state of the page. A press on a card offers what can be asked about it: that is a message
// of the user like any other.
(function () {
  'use strict';

  const sidebar = window.autumnSidebar;
  if (!sidebar) { return; }

  const NEAREST = 2, FARTHEST = 0.08;
  const PATHS = {
    plus: 'M8 3v10M3 8h10', undo: 'M5.6 3.4 2.8 6.2 5.6 9M3 6.2h6.4a3.4 3.4 0 0 1 0 6.8H6.6', redo: 'M10.4 3.4l2.8 2.8L10.4 9M13 6.2H6.6a3.4 3.4 0 0 0 0 6.8h2.8',
    tidy: 'M2.8 3h4v4h-4zM9.2 3h4v4h-4zM2.8 9h4v4h-4zM9.2 9h4v4h-4z', fit: 'M3 6V3h3M10 3h3v3M13 10v3h-3M6 13H3v-3', more: 'M3.6 8h.01M8 8h.01M12.4 8h.01',
    star: 'M8 2.6l1.6 3.4 3.7.5-2.7 2.6.7 3.7L8 11l-3.3 1.8.7-3.7L2.7 6.5l3.7-.5z', later: 'M8 2.6a5.4 5.4 0 1 0 0 10.8 5.4 5.4 0 0 0 0-10.8M8 5.2V8l2 1.4',
    out: 'M8 2.6a5.4 5.4 0 1 0 0 10.8 5.4 5.4 0 0 0 0-10.8M4.3 4.3l7.4 7.4', bin: 'M3 4.6h10M6.2 4.4V3h3.6v1.4M4.4 4.8l.6 8.4h6l.6-8.4M6.8 7v4M9.2 7v4',
    pen: 'M3 12.6h2.2l6-6-2.2-2.2-6 6v2.2zM10 3.6l2.2 2.2', ask: 'M8 2.6l1.3 3.9 4.1 1.5-4.1 1.5L8 13.4 6.7 9.5 2.6 8l4.1-1.5z',
    down: 'M4.5 6.5 8 10l3.5-3.5', link: 'M6.6 9.4 9.4 6.6M7.2 4.8l1.2-1.2a2.6 2.6 0 0 1 3.7 3.7l-1.2 1.2M8.8 11.2l-1.2 1.2a2.6 2.6 0 0 1-3.7-3.7l1.2-1.2'
  };
  const KINDS = [['idea', 'Idea'], ['fact', 'Fact'], ['question', 'Question']];
  const HOWS = [['supports', 'supports'], ['contradicts', 'contradicts'], ['leads_to', 'leads to'], ['relates', 'relates to']];
  const HOW = Object.fromEntries(HOWS);

  const style = document.createElement('style');
  style.textContent = `
    .bd { position: relative; flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; background: var(--bg); color: var(--text); font-size: 13px; }
    .bd [hidden] { display: none !important; }
    .bd svg, .bd-menu svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.4; stroke-linecap: round; stroke-linejoin: round; }
    .bd-bar { flex: 0 0 auto; display: flex; flex-wrap: wrap; align-items: center; gap: 2px; min-height: 42px; padding: 4px 8px; box-sizing: border-box; }
    .bd-title { flex: 1 1 110px; min-width: 0; height: 28px; padding: 0 8px; border: 1px solid transparent; border-radius: 7px; background: none; color: var(--ink); font: inherit; font-weight: 600; text-overflow: ellipsis; }
    .bd-title::placeholder { color: var(--dim); opacity: 1; }
    .bd-title:hover { background: var(--hover); } .bd-title:focus { outline: none; border-color: var(--accent); background: var(--surface); }
    .bd-ic { flex: 0 0 auto; display: inline-grid; place-items: center; min-width: 28px; height: 28px; padding: 0; border: 0; border-radius: 7px; background: none; color: var(--text-2); font: inherit; cursor: pointer; }
    .bd-ic:hover:not(:disabled) { background: var(--hover); color: var(--ink); } .bd-ic:disabled { opacity: .35; cursor: default; }
    .bd-ic[aria-pressed="true"] { background: var(--accent-soft); color: var(--accent); }
    .bd button:focus-visible, .bd-menu button:focus-visible, .bd-card:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
    .bd-stage { position: relative; flex: 1 1 auto; min-height: 0; overflow: hidden; outline: none; cursor: grab; touch-action: none; user-select: none; -webkit-user-select: none; }
    .bd-stage.moving { cursor: grabbing; } .bd-stage.joining { cursor: crosshair; }
    .bd-world { position: absolute; left: 0; top: 0; width: 0; height: 0; transform-origin: 0 0; }
    .bd-threads { position: absolute; left: 0; top: 0; width: 1px; height: 1px; overflow: visible; }
    .bd .bd-threads { width: 1px; height: 1px; stroke-width: 1.8; }
    .bd-threads path { fill: none; stroke: var(--dim); pointer-events: none; }
    .bd-threads path.bd-hit { stroke: transparent; stroke-width: 16; pointer-events: stroke; cursor: pointer; }
    .bd-threads .supports { stroke: var(--hunk-add); } .bd-threads .contradicts { stroke: var(--ink-fail); stroke-dasharray: 7 5; }
    .bd-threads g:hover path:not(.bd-hit), .bd-threads g.on path:not(.bd-hit) { stroke-width: 3; }
    .bd-threads .bd-pull { stroke: var(--accent); stroke-dasharray: 4 5; }
    .bd-word { position: absolute; padding: 0 7px; border-radius: 99px; background: var(--bg); color: var(--dim); font-size: 11.5px; line-height: 18px; white-space: pre; text-align: center; transform: translate(-50%, -50%); cursor: pointer; }
    .bd-word.bd-lines { padding: 1px 7px; border-radius: 10px; line-height: 15px; } .bd-word.bd-tall { padding: 7px 0; line-height: 16px; writing-mode: vertical-rl; }
    .bd-word.supports { color: var(--hunk-add); } .bd-word.contradicts { color: var(--ink-fail); font-weight: 600; }
    .bd-group { position: absolute; border: 1px solid var(--line); border-radius: 16px; background: color-mix(in srgb, var(--surface) 55%, transparent); }
    .bd-group.over { border-color: var(--accent); background: var(--accent-soft); }
    .bd-group > button { position: absolute; left: 12px; top: 8px; max-width: calc(100% - 24px); padding: 3px 8px; border: 0; border-radius: 6px; background: none; color: var(--ink); font: inherit; font-size: 14px; font-weight: 650;
      overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: text; }
    .bd-group > button:hover { background: var(--hover); }
    .bd-group > input { position: absolute; left: 12px; top: 8px; width: calc(100% - 24px); padding: 3px 8px; border: 1px solid var(--accent); border-radius: 6px; background: var(--surface); color: var(--ink); font: inherit; font-size: 14px; font-weight: 650; }
    .bd-card { position: absolute; padding: 9px 12px 10px; border: 1px solid var(--line-strong); border-radius: 11px; background: var(--surface); box-shadow: var(--shadow-1); cursor: pointer; transition: opacity .2s; }
    .bd-card.bd-slide { transition: left .32s cubic-bezier(.2, .8, .3, 1), top .32s cubic-bezier(.2, .8, .3, 1), opacity .2s; }
    .bd-card.bd-idea { background: color-mix(in srgb, var(--accent) 11%, var(--surface)); border-color: color-mix(in srgb, var(--accent) 26%, var(--surface)); }
    .bd-card.bd-fact { border-left: 4px solid var(--hunk-add); padding-left: 9px; }
    .bd-card.bd-question { border-style: dashed; border-color: var(--dim); }
    .bd-card.bd-on { box-shadow: 0 0 0 2px var(--accent), var(--shadow-1); z-index: 3; }
    .bd-card.bd-lift { box-shadow: 0 0 0 2px var(--accent), var(--shadow-2); z-index: 4; cursor: grabbing; }
    .bd-card.bd-aim { box-shadow: 0 0 0 3px var(--accent); }
    .bd-card.bd-out { background: var(--bg); box-shadow: none; } .bd-card.bd-out > *, .bd-card.bd-later > * { opacity: .55; } .bd-card.bd-out .bd-text { text-decoration: line-through; text-decoration-color: var(--dim); }
    .bd-card.bd-on > * { opacity: 1; }
    .bd-card.bd-come { animation: bd-come .34s cubic-bezier(.2, .9, .3, 1.2) backwards; }
    .bd-card.bd-fresh::after { content: ''; position: absolute; inset: -5px; border: 2px solid var(--accent); border-radius: 15px; pointer-events: none; animation: bd-fresh 2.6s ease-out forwards; }
    @keyframes bd-come { from { opacity: 0; transform: scale(.86); } }
    @keyframes bd-fresh { 0%, 45% { opacity: .9; } to { opacity: 0; } }
    .bd-head { display: flex; align-items: center; gap: 6px; height: 18px; margin-bottom: 4px; color: var(--dim); font-size: 11.5px; }
    .bd-head b { font-weight: 600; } .bd-head span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .bd-head .bd-id { margin-left: auto; color: var(--faint); font-variant-numeric: tabular-nums; }
    .bd-head svg { flex: none; width: 13px; height: 13px; } .bd-head .bd-star { color: var(--accent); } .bd-head .bd-star path { fill: currentColor; }
    .bd-text { max-height: 171px; overflow: hidden; color: var(--text); font-size: 13px; line-height: 19px; white-space: pre-wrap; overflow-wrap: anywhere; }
    .bd-card.bd-on .bd-text { max-height: none; }
    .bd-text:empty { display: none; }
    .bd-pic { display: block; width: 100%; height: 142px; margin-bottom: 8px; border-radius: 7px; object-fit: contain; background: var(--code-bg); }
    .bd-source { display: block; max-width: 100%; margin: 7px 0 0; padding: 0; border: 0; background: none; color: var(--accent); font: inherit; font-size: 12px; line-height: 17px; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; }
    .bd-source:hover { text-decoration: underline; } .bd-source.said { color: var(--dim); cursor: pointer; }
    .bd-card.bd-on .bd-source { white-space: pre-wrap; overflow-wrap: anywhere; }
    .bd-why { margin-top: 7px; color: var(--dim); font-size: 12px; line-height: 17px; overflow-wrap: anywhere; }
    .bd-edit { display: block; box-sizing: border-box; width: calc(100% + 10px); min-height: 48px; margin: -4px -5px; padding: 3px 4px; border: 1px solid var(--accent); border-radius: 6px; background: var(--surface); color: var(--text); font: inherit; font-size: 13px; line-height: 19px; resize: none; overflow: hidden; }
    .bd-edit:focus { outline: none; }
    .bd-knob { position: absolute; right: -9px; top: 50%; width: 18px; height: 18px; margin-top: -9px; padding: 0; border: 2px solid var(--surface); border-radius: 50%; background: var(--accent); opacity: 0; cursor: crosshair; touch-action: none; }
    .bd-card:hover .bd-knob, .bd-card.bd-on .bd-knob, .bd-knob:focus-visible { opacity: 1; }
    .bd-tools { position: absolute; z-index: 6; display: flex; flex-wrap: wrap; align-items: center; gap: 1px; max-width: calc(100% - 16px); padding: 4px; border: 1px solid var(--line-strong); border-radius: 11px; background: var(--surface); box-shadow: var(--shadow-2); cursor: default; }
    .bd-tools .bd-ic { padding: 0 6px; } .bd-tools .bd-say { padding: 0 9px; font-size: 12.5px; } .bd-tools .bd-say svg { width: 11px; height: 11px; }
    .bd-tools .bd-say { grid-auto-flow: column; gap: 5px; } .bd-tools .bd-ask { background: var(--accent); color: var(--on-accent); font-weight: 600; } .bd-tools .bd-ask:hover:not(:disabled) { background: var(--accent); color: var(--on-accent); filter: brightness(1.07); }
    .bd-tools i { width: 1px; height: 18px; margin: 0 4px; background: var(--line-strong); }
    .bd-band { position: absolute; z-index: 5; border: 1px solid var(--accent); background: var(--accent-soft); pointer-events: none; }
    .bd-foot { position: absolute; left: 10px; right: 10px; bottom: 10px; z-index: 5; display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; pointer-events: none; }
    .bd-pill { pointer-events: auto; display: flex; align-items: center; gap: 8px; max-width: 100%; min-height: 30px; padding: 3px 12px; border: 1px solid var(--line-strong); border-radius: 99px; background: var(--surface); box-shadow: var(--shadow-1); color: var(--text-2); font: inherit; font-size: 12.5px; }
    button.bd-pill { cursor: pointer; } button.bd-pill:hover { color: var(--ink); }
    .bd-pill > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .bd-pill > button { padding: 0; border: 0; background: none; color: var(--accent); font: inherit; font-weight: 600; cursor: pointer; }
    .bd-pill .bd-dot { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); animation: bd-beat 1.3s ease-in-out infinite; }
    @keyframes bd-beat { 50% { opacity: .25; } }
    .bd-none { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 12px; padding: 26px; color: var(--dim); text-align: center; line-height: 1.55; pointer-events: none; }
    .bd-none b { color: var(--ink); font-size: 15px; } .bd-none p { max-width: 400px; margin: 0; } .bd-none button { pointer-events: auto; }
    .bd-first { min-height: 32px; padding: 4px 14px; border: 0; border-radius: 8px; background: var(--accent); color: var(--on-accent); font: inherit; font-weight: 600; cursor: pointer; }
    .bd-ask-box { position: absolute; z-index: 7; width: min(330px, calc(100% - 16px)); padding: 10px; border: 1px solid var(--line-strong); border-radius: 12px; background: var(--surface); box-shadow: var(--shadow-2); cursor: default; }
    .bd-ask-box label { display: block; margin-bottom: 6px; color: var(--dim); font-size: 12px; }
    .bd-ask-box textarea { display: block; box-sizing: border-box; width: 100%; min-height: 56px; padding: 6px 8px; border: 1px solid var(--line-strong); border-radius: 8px; background: var(--bg); color: var(--text); font: inherit; line-height: 1.45; resize: vertical; }
    .bd-ask-box textarea:focus { outline: none; border-color: var(--accent); }
    .bd-ask-box div { display: flex; justify-content: flex-end; gap: 6px; margin-top: 8px; }
    .bd-ask-box button { min-height: 28px; padding: 2px 12px; border: 0; border-radius: 7px; background: none; color: var(--text-2); font: inherit; cursor: pointer; } .bd-ask-box button.go { background: var(--accent); color: var(--on-accent); font-weight: 600; }
    .bd-menu { position: fixed; z-index: 4000; min-width: 200px; max-width: 340px; max-height: 62vh; overflow: auto; padding: 4px; border: 1px solid var(--line-strong); border-radius: 11px; background: var(--surface); color: var(--text); box-shadow: var(--shadow-2); font-size: 13px; }
    .bd-menu button { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 32px; padding: 4px 10px; border: 0; border-radius: 7px; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
    .bd-menu button:hover, .bd-menu button:focus { background: var(--hover); outline: none; }
    .bd-menu button > span { flex: 1 1 auto; min-width: 0; } .bd-menu button small { display: block; color: var(--dim); font-size: 12px; line-height: 1.35; } .bd-menu button.on { color: var(--accent); font-weight: 600; }
    .bd-menu hr { margin: 4px 6px; border: 0; border-top: 1px solid var(--line); }
    a.link.card { white-space: nowrap; }
    @media (prefers-reduced-motion: reduce) { .bd-card.bd-come, .bd-card.bd-fresh::after, .bd-pill .bd-dot { animation: none; } .bd-card.bd-fresh::after { opacity: 0; } .bd-card.bd-slide { transition: none; } }
  `;
  document.head.appendChild(style);

  let latest = null;      // the last state of the page
  let ui = null;          // the parts of the tab, while it is open
  let chat = '';
  let board = null;       // the board as the program said it last
  let seenRev = -1;
  let view = { x: 0, y: 0, z: 1 };
  let moved = false;      // the user went somewhere, and the view stays there
  let chosen = new Set(); // the cards that are selected
  let editing = null;     // the card that is being written
  let nodes = new Map();
  let loading = false, again = false;
  let away = '';          // the answer in which the user closed the tab
  let unseen = [];        // new cards that are out of sight
  const pictures = new Map();
  const views = new Map();

  const clamp = (n, least, most) => Math.min(most, Math.max(least, n));
  function el(tag, cls, words) {
    const node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined && words !== null) { node.textContent = words; }
    return node;
  }
  function drawn(name) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS(svg.namespaceURI, 'path');
    path.setAttribute('d', PATHS[name]);
    if (name === 'more') { path.setAttribute('stroke-width', '2.4'); }
    svg.appendChild(path);
    return svg;
  }
  function press(cls, icon, tip, done) {
    const button = el('button', cls);
    button.type = 'button';
    if (icon) { button.appendChild(drawn(icon)); }
    if (tip) { button.title = tip; button.setAttribute('aria-label', tip); }
    button.addEventListener('click', done);
    return button;
  }
  function send(what, more) {
    const body = Object.assign({ do: what, chat }, more || {});
    return new Promise(done => {
      window.dispatchEvent(new CustomEvent('autumn-agentic-action', { detail: { path: '/api/board', body, onResult: done } }));
    }).then(answer => answer || { ok: false, status: 'The program did not answer' });
  }
  // Do something to the board, and show what came of it.
  function act(what, more) {
    return send(what, more).then(answer => {
      if (answer.ok === false) { say(answer.status); }
      return load().then(() => answer);
    });
  }

  const cards = () => (board ? board.board.cards : []);
  const cardOf = id => cards().find(one => one.id === id);
  const picked = () => cards().filter(one => chosen.has(one.id));
  const framed = () => !!board && board.board.layout !== 'flow';
  function chatNow() { return (latest && !latest.home && latest.chat && latest.chat.id) || ''; }

  // ---------------------------------------------------------------- the tab

  function build() {
    const box = el('div', 'bd');
    const bar = el('div', 'bd-bar');
    const title = el('input', 'bd-title');
    title.type = 'text';
    title.placeholder = 'Name this board';
    title.setAttribute('aria-label', 'Name of the board');
    title.addEventListener('keydown', event => { if (event.key === 'Enter' || event.key === 'Escape') { event.preventDefault(); if (event.key === 'Escape') { title.value = board ? board.board.title : ''; } title.blur(); } event.stopPropagation(); });
    title.addEventListener('change', () => { act('title', { title: title.value }); });
    const tidy = press('bd-ic', 'tidy', 'Tidy up', () => layoutMenu(tidy));
    const more = press('bd-ic', 'more', 'More', () => moreMenu(more));
    const undo = press('bd-ic', 'undo', 'Undo what you did last (Ctrl+Z)', () => act('undo'));
    const redo = press('bd-ic', 'redo', 'Do it again (Ctrl+Shift+Z)', () => act('redo'));
    bar.append(title, press('bd-ic', 'plus', 'New card (or press twice on the board)', () => fresh()), undo, redo, tidy, press('bd-ic', 'fit', 'Show everything (1)', () => { moved = false; fitAll(true, true); }), more);
    const stage = el('div', 'bd-stage');
    stage.tabIndex = 0;
    stage.setAttribute('role', 'application');
    stage.setAttribute('aria-label', 'The board. Arrow keys move, plus and minus zoom, Tab goes through the cards.');
    const world = el('div', 'bd-world');
    const threads = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    threads.setAttribute('class', 'bd-threads');
    const words = el('div');
    const frames = el('div');
    const places = el('div');
    world.append(frames, threads, words, places);
    const none = el('div', 'bd-none');
    const first = press('bd-first', '', '', () => fresh());
    first.textContent = 'Put up the first card';
    none.append(el('b', '', 'A board for thinking'), el('p', '', 'Collect ideas, facts and questions, and join what belongs together. Press twice anywhere to write a card, or paste text, links and pictures. The model works on the same board.'), first);
    const tools = el('div', 'bd-tools');
    tools.hidden = true;
    const foot = el('div', 'bd-foot');
    const ends = press('bd-pill', '', '', () => endsMenu(ends));
    ends.appendChild(el('span'));
    const come = press('bd-pill', '', '', () => { goTo(unseen); });
    come.appendChild(el('span'));
    const work = el('div', 'bd-pill');
    work.append(el('i', 'bd-dot'), el('span'));
    const said = el('div', 'bd-pill');
    said.setAttribute('role', 'status');
    foot.append(work, come, ends, said);
    [ends, come, work, said].forEach(one => { one.hidden = true; });
    stage.append(world, none, tools, foot);
    box.append(bar, stage);
    ui = { box, title, stage, world, threads, words, frames, places, none, tools, ends, come, work, said, undo, redo, record: null,
      watch: new ResizeObserver(() => { if (!moved) { fitAll(false); } else { placeTools(); } }) };
    ui.watch.observe(stage);
    wire(stage);
  }

  function open(inPlaceOf, quiet) {
    if (!ui) {
      build();
      const mine = ui;
      ui.record = sidebar.add({ label: 'Board', title: 'The thinking board of this chat', icon: 'board', board: true,
        onSelect: () => { if (ui === mine) { load().then(() => { if (!moved) { fitAll(false); } }); } },
        onClose: () => { if (ui === mine) { closed(); } } }, inPlaceOf);
      ui.record.pane.appendChild(ui.box);
      nodes.clear();
      chat = chatNow();
      board = null;
    } else if (inPlaceOf) { sidebar.close(inPlaceOf); }
    sidebar.select(ui.record.id);
    if (!quiet) { ui.stage.focus({ preventScroll: true }); }
    return load();
  }
  function closed() {
    views.set(chat, { view, moved });
    ui.watch.disconnect();
    ui = null;
    nodes.clear();
    chosen.clear();
    editing = null;
    away = answerKey();
  }
  function shown() {
    const active = sidebar.active();
    return !!ui && sidebar.isOpen() && !!active && active.id === ui.record.id;
  }
  // The last message of the user, which is what an answer belongs to.
  function answerKey() {
    const all = (latest && latest.messages) || [];
    for (let n = all.length - 1; n >= 0; n--) { if (all[n].role === 'You') { return chatNow() + '/' + (all[n].id || n); } }
    return chatNow();
  }

  function load() {
    if (loading) { again = true; return new Promise(done => { const wait = () => (loading ? setTimeout(wait, 30) : done()); wait(); }); }
    loading = true;
    const asked = chat;
    return send('look').then(answer => {
      loading = false;
      if (asked === chat && answer.ok !== false) {
        const before = board;
        board = answer;
        seenRev = answer.rev;
        draw(before);
      }
      if (again) { again = false; return load(); }
    });
  }

  // ---------------------------------------------------------------- drawing

  function draw(before) {
    if (!ui || !board) { return; }
    const there = new Set(cards().map(one => one.id));
    chosen.forEach(id => { if (!there.has(id)) { chosen.delete(id); } });
    const was = before && before.chat === board.chat ? new Set(before.board.cards.map(one => one.id)) : null;
    const fromOthers = [];
    nodes.forEach((node, id) => { if (!there.has(id)) { node.remove(); nodes.delete(id); } });
    cards().forEach((card, n) => {
      let node = nodes.get(card.id);
      const isNew = !node;
      if (isNew) { node = cardNode(card.id); nodes.set(card.id, node); ui.places.appendChild(node); }
      if (isNew && was && !was.has(card.id)) {
        node.classList.add('bd-come');
        if (card.by !== 'you') { fromOthers.push(card.id); node.classList.add('bd-fresh'); setTimeout(() => node.classList.remove('bd-fresh'), 2700); }
      }
      fill(node, card);
      node.classList.toggle('bd-slide', !isNew && !node.classList.contains('bd-lift'));
      if (!node.classList.contains('bd-lift')) { node.style.left = card.x + 'px'; node.style.top = card.y + 'px'; }
    });
    ui.none.hidden = cards().length > 0;
    if (document.activeElement !== ui.title) { ui.title.value = board.board.title; }
    ui.title.hidden = false;
    drawFrames();
    drawThreads();
    const open = board.open || [];
    ui.ends.hidden = !open.length;
    ui.ends.firstChild.textContent = open.length === 1 ? '1 open end' : open.length + ' open ends';
    ui.ends.title = 'Where evidence is missing or does not fit together';
    if (!before || before.chat !== board.chat) {
      const kept = views.get(chat);
      if (kept && kept.moved) { view = kept.view; moved = true; place(); } else { moved = false; fitAll(false); }
    } else if (!moved && (fromOthers.length || !was || !was.size)) {
      fitAll(true);
    } else if (fromOthers.length) {
      unseen = unseen.concat(fromOthers).filter(id => !inSight(id));
    }
    drawCome();
    placeTools();
  }

  function cardNode(id) {
    const node = el('div', 'bd-card');
    node.dataset.card = id;
    node.tabIndex = 0;
    node.setAttribute('role', 'button');
    return node;
  }

  function fill(node, card) {
    const mark = JSON.stringify([card.kind, card.text, card.source, card.mark, card.why, card.by, card.picture, framed() ? '' : card.group]);
    node.style.width = (board.wide - 0) + 'px';
    node.classList.toggle('bd-on', chosen.has(card.id));
    node.setAttribute('aria-pressed', String(chosen.has(card.id)));
    if (node.dataset.mark === mark || editing === card.id) { return; }
    node.dataset.mark = mark;
    const keep = ['bd-come', 'bd-fresh', 'bd-lift', 'bd-on', 'bd-slide'].filter(one => node.classList.contains(one));
    node.className = ['bd-card', 'bd-' + card.kind, card.mark === 'none' ? '' : 'bd-' + card.mark].concat(keep).filter(Boolean).join(' ');
    const kind = KINDS.find(one => one[0] === card.kind)[1];
    node.setAttribute('aria-label', kind + (card.mark === 'out' ? ', ruled out' : card.mark === 'favourite' ? ', favourite' : card.mark === 'later' ? ', for later' : '') + ': ' + (card.text || 'a picture'));
    const head = el('div', 'bd-head');
    if (card.mark === 'favourite') { const star = drawn('star'); star.setAttribute('class', 'bd-star'); head.appendChild(star); }
    head.appendChild(el('b', '', card.mark === 'out' ? 'Ruled out' : card.mark === 'later' ? kind + ', later' : kind));
    const by = [card.by === 'you' ? 'yours' : card.by, framed() ? '' : card.group].filter(Boolean).join(' \u00b7 ');
    if (by) { head.appendChild(el('span', '', by)); }
    head.appendChild(el('span', 'bd-id', card.id));
    const knob = el('button', 'bd-knob');
    knob.type = 'button';
    knob.title = 'Pull a thread to another card, or to an empty place for a new one';
    knob.setAttribute('aria-label', knob.title);
    knob.tabIndex = -1;
    const parts = [head];
    if (card.picture) {
      const image = el('img', 'bd-pic');
      image.alt = card.text || 'A picture on the board';
      image.draggable = false;
      pictureOf(card.picture).then(data => { if (data) { image.src = data; } });
      parts.push(image);
    }
    parts.push(el('div', 'bd-text', card.text));
    if (card.source) {
      const said = !opens(card.source);
      const source = press('bd-source' + (said ? ' said' : ''), '', said ? card.source : 'Open ' + card.source, () => { openSource(card.source); });
      source.textContent = card.source;
      parts.push(source);
    }
    if (card.mark === 'out' && card.why) { parts.push(el('div', 'bd-why', 'Because: ' + card.why)); }
    parts.push(knob);
    node.replaceChildren.apply(node, parts);
  }

  function pictureOf(name) {
    if (!pictures.has(name)) { pictures.set(name, send('picture', { name }).then(answer => (answer.ok === false ? '' : answer.data))); }
    return pictures.get(name);
  }
  function opens(source) { return /^(https?:\/\/|www\.)/i.test(source) || (!/\s/.test(source) && (/[\\/]/.test(source) || /\.[A-Za-z]\w{0,4}(:\d[\d:,L-]*)?$/.test(source))); }
  function openSource(source) {
    if (/^(https?:\/\/|www\.)/i.test(source)) { sidebar.browse(/^www/i.test(source) ? 'https://' + source : source); return; }
    if (opens(source) && window.autumnFiles) { window.autumnFiles.follow(source.replace(/(:\d+)[-,:L].*$/, '$1')); return; }
    say(source);
  }

  function sizeOf(id) {
    const node = nodes.get(id), card = cardOf(id);
    if (!node || !card) { return null; }
    const x = parseFloat(node.style.left), y = parseFloat(node.style.top);
    return { x, y, w: node.offsetWidth || board.wide, h: node.offsetHeight || card.h, r: x + (node.offsetWidth || board.wide), l: y + (node.offsetHeight || card.h) };
  }
  // The frame of a group, without the cards that are being dragged.
  function frameOf(group, without) {
    let made = null;
    cards().forEach(card => {
      if (card.group !== group || (without && without.has(card.id))) { return; }
      const at = sizeOf(card.id);
      if (!at) { return; }
      made = made ? { x: Math.min(made.x, at.x), y: Math.min(made.y, at.y), r: Math.max(made.r, at.r), l: Math.max(made.l, at.l) } : { x: at.x, y: at.y, r: at.r, l: at.l };
    });
    return made && { x: made.x - 20, y: made.y - 46, r: made.r + 20, l: made.l + 20 };
  }
  function groups() {
    const out = [];
    cards().forEach(card => { if (card.group && !out.includes(card.group)) { out.push(card.group); } });
    return out;
  }
  function drawFrames(without) {
    const want = framed() ? groups() : [];
    const there = new Map(Array.from(ui.frames.children).map(node => [node.dataset.group, node]));
    there.forEach((node, name) => { if (!want.includes(name)) { node.remove(); } });
    want.forEach(name => {
      const at = frameOf(name, without);
      let node = there.get(name);
      if (!node) {
        node = el('div', 'bd-group');
        node.dataset.group = name;
        const label = press('', '', 'Rename this group', () => renameGroup(node, name));
        label.textContent = name;
        node.appendChild(label);
        ui.frames.appendChild(node);
      }
      node.hidden = !at;
      if (at) { Object.assign(node.style, { left: at.x + 'px', top: at.y + 'px', width: at.r - at.x + 'px', height: at.l - at.y + 'px' }); }
    });
  }
  function renameGroup(node, name) {
    const field = el('input');
    field.type = 'text';
    field.value = name;
    field.setAttribute('aria-label', 'Name of the group');
    const label = node.firstChild;
    let over = false;
    const finish = keep => {
      if (over) { return; }
      over = true;
      field.replaceWith(label);
      if (keep && field.value.trim() && field.value.trim() !== name) { act('rename_group', { group: name, to: field.value }); }
    };
    field.addEventListener('keydown', event => { event.stopPropagation(); if (event.key === 'Enter' || event.key === 'Escape') { event.preventDefault(); finish(event.key === 'Enter'); } });
    field.addEventListener('blur', () => finish(true));
    label.replaceWith(field);
    field.focus();
    field.select();
  }

  // Whether a curve (its four points) stays off all these boxes.
  function runsFree(c, boxes) {
    for (let n = 1; n < 24; n++) {
      const t = n / 24, u = 1 - t, at = k => u * u * u * c[0][k] + 3 * u * u * t * c[1][k] + 3 * u * t * t * c[2][k] + t * t * t * c[3][k];
      const x = at(0), y = at(1);
      if (boxes.some(one => x > one.x - 4 && x < one.r + 4 && y > one.y - 4 && y < one.l + 4)) { return false; }
    }
    return true;
  }
  const asPath = c => `M${c[0].join(' ')}C${c[1].join(' ')} ${c[2].join(' ')} ${c[3].join(' ')}`;

  // A way around the cards that stand between two others: a bow over or under them, or beside them.
  function around(a, b, others, flat) {
    const reach = [a, b].concat(others.filter(one => flat ? one.r > Math.min(a.x, b.x) && one.x < Math.max(a.r, b.r) : one.l > Math.min(a.y, b.y) && one.y < Math.max(a.l, b.l)));
    const from = flat ? (a.x + a.r) / 2 : (a.y + a.l) / 2, to = flat ? (b.x + b.r) / 2 : (b.y + b.l) / 2;
    for (const off of [24, 48, 90, 150]) {
      const ways = [-1, 1].map(side => {
        const edge = box => side < 0 ? (flat ? box.y : box.x) : (flat ? box.l : box.r);
        // The cards right between them count, not everything far above or below.
        const near = reach.filter(box => box === a || box === b || (flat ? box.y < Math.max(a.l, b.l) + 40 && box.l > Math.min(a.y, b.y) - 40 : box.x < Math.max(a.r, b.r) + 40 && box.r > Math.min(a.x, b.x) - 40));
        // Above a card is the name of its group.
        const rim = flat && side < 0 ? 34 : 0;
        const top = side < 0 ? Math.min.apply(null, near.map(edge)) - off - rim : Math.max.apply(null, near.map(edge)) + off;
        const p = edge(a) + 4 * side, q = edge(b) + 5 * side, high = (top - (p + q) / 8) / .75;
        const at = (along, across) => flat ? [along, across] : [across, along];
        return { side, c: [at(from, p), at(from, high), at(to, high), at(to, q)], long: Math.abs(top - p) + Math.abs(top - q), mid: at((from + to) / 2, top) };
      }).filter(way => runsFree(way.c, others)).sort((one, two) => one.long - two.long);
      if (ways.length) {
        const way = ways[0], q = way.c[3], s = way.side;
        const tip = flat ? `M${q[0] - 5} ${q[1] + 8 * s}L${q[0]} ${q[1]}L${q[0] + 5} ${q[1] + 8 * s}` : `M${q[0] + 8 * s} ${q[1] - 5}L${q[0]} ${q[1]}L${q[0] + 8 * s} ${q[1] + 5}`;
        return { d: asPath(way.c), tip, c: way.c, flat, mid: way.mid };
      }
    }
    return null;
  }

  // The line between two cards: straight across where they face each other, curved where they do not,
  // and around the cards that stand in between.
  function lineOf(a, b, others) {
    const beside = Math.max(b.x - a.r, a.x - b.r), under = Math.max(b.y - a.l, a.y - b.l);
    const middle = (lo, hi, l, h) => { const low = Math.max(lo, l), high = Math.min(hi, h); return high - low > 24 ? [(low + high) / 2, (low + high) / 2] : [(lo + hi) / 2, (l + h) / 2]; };
    let p, q, bend, way, flat = beside >= under;
    if (flat) {
      way = b.x > a.x ? 1 : -1;
      const [y1, y2] = middle(a.y, a.l, b.y, b.l);
      p = [way > 0 ? a.r + 4 : a.x - 4, y1]; q = [way > 0 ? b.x - 5 : b.r + 5, y2];
    } else {
      way = b.y > a.y ? 1 : -1;
      const [x1, x2] = middle(a.x, a.r, b.x, b.r);
      p = [x1, way > 0 ? a.l + 4 : a.y - 4]; q = [x2, way > 0 ? b.y - 5 : b.l + 5];
    }
    const far = Math.max(8, Math.abs(flat ? q[0] - p[0] : q[1] - p[1]) / 2) * way;
    bend = flat ? [p[0] + far, p[1], q[0] - far, q[1]] : [p[0], p[1] + far, q[0], q[1] - far];
    const tip = flat ? `M${q[0] - 8 * way} ${q[1] - 5}L${q[0]} ${q[1]}L${q[0] - 8 * way} ${q[1] + 5}` : `M${q[0] - 5} ${q[1] - 8 * way}L${q[0]} ${q[1]}L${q[0] + 5} ${q[1] - 8 * way}`;
    const curve = [p, bend.slice(0, 2), bend.slice(2), q];
    return (!runsFree(curve, others) && around(a, b, others, flat)) || { d: asPath(curve), tip, c: curve, flat, mid: [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2] };
  }

  // How the words of a thread can be set: in one line, in several, and at last from top to bottom, for the narrow gap
  // between two cards that stand side by side.
  let pen = null;
  const shapes = new Map();
  function shapesOf(text, bold) {
    const key = (bold ? '1' : '0') + text;
    if (shapes.has(key)) { return shapes.get(key); }
    if (!pen) { pen = document.createElement('canvas').getContext('2d'); }
    pen.font = (bold ? '600 ' : '') + '11.5px ' + getComputedStyle(ui.box).fontFamily;
    const wide = words => Math.ceil(pen.measureText(words).width) + 1, parts = text.split(/\s+/).filter(Boolean), out = [];
    [1e9, 130, 95, 70, 0].forEach(most => {
      const lines = [];
      parts.forEach(word => {
        const longer = lines.length ? lines[lines.length - 1] + ' ' + word : '';
        if (longer && wide(longer) <= most) { lines[lines.length - 1] = longer; } else { lines.push(word); }
      });
      const words = lines.join('\n');
      if (!out.some(one => one.words === words)) { out.push({ words, cls: lines.length > 1 ? ' bd-lines' : '', w: Math.max.apply(null, lines.map(wide)) + 14, h: lines.length > 1 ? lines.length * 15 + 2 : 18 }); }
    });
    out.push({ words: parts.join(' '), cls: ' bd-tall', w: 16, h: wide(parts.join(' ')) + 14 });
    if (shapes.size > 400) { shapes.clear(); }
    shapes.set(key, out);
    return out;
  }
  // Where the words of a thread stand: on their line, or right beside it where it is too short to be seen under them,
  // and never on a card, the name of a group or other words.
  function wordAt(made, all, taken) {
    const [a, b, c, d] = made.c, { flat, mid } = made;
    const point = t => { const u = 1 - t, at = k => u * u * u * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t * t * t * d[k]; return [at(0), at(1)]; };
    const free = (x, y, one) => !taken.some(box => x - one.w / 2 < box.r + 1 && x + one.w / 2 > box.x - 1 && y - one.h / 2 < box.l + 1 && y + one.h / 2 > box.y - 1);
    const run = Math.max(flat ? Math.abs(d[0] - a[0]) : Math.abs(d[1] - a[1]), flat ? Math.abs(mid[1] - a[1]) : Math.abs(mid[0] - a[0]));
    for (const one of all) {
      const ways = run >= (flat ? one.w : one.h) + 14
        ? [mid].concat([.5, .4, .6, .3, .7, .22, .78].map(point))
        : [1, -1].map(side => flat ? [mid[0], mid[1] + side * (one.h / 2 + 9)] : [mid[0] + side * (one.w / 2 + 9), mid[1]]);
      const at = ways.find(([x, y]) => free(x, y, one));
      if (at) { return { one, x: at[0], y: at[1] }; }
    }
    // The nearest free place around it.
    for (let far = 14; far < 420; far += 14) {
      for (const one of all) {
        for (let n = 0; n < 12; n++) {
          const x = mid[0] + far * Math.cos(n * Math.PI / 6), y = mid[1] + far * Math.sin(n * Math.PI / 6);
          if (free(x, y, one)) { return { one, x, y }; }
        }
      }
    }
    return { one: all[0], x: mid[0], y: mid[1] };
  }

  function drawThreads() {
    const SVG = 'http://www.w3.org/2000/svg';
    const lines = [], words = [], boxes = new Map();
    (board ? board.board.cards : []).forEach(card => { const box = sizeOf(card.id); if (box) { boxes.set(card.id, box); } });
    // What the words may not lie on.
    const taken = Array.from(boxes.values());
    Array.from(ui.frames.children).forEach(node => {
      const x = parseFloat(node.style.left) + 12, y = parseFloat(node.style.top) + 8, name = node.firstChild;
      if (!node.hidden && name) { taken.push({ x, y, r: x + name.offsetWidth, l: y + name.offsetHeight }); }
    });
    (board ? board.board.threads : []).forEach(one => {
      const from = boxes.get(one.from), to = boxes.get(one.to);
      if (!from || !to) { return; }
      const made = lineOf(from, to, Array.from(boxes.values()).filter(box => box !== from && box !== to));
      const hold = document.createElementNS(SVG, 'g');
      const path = (d, cls) => { const node = document.createElementNS(SVG, 'path'); node.setAttribute('d', d); if (cls) { node.setAttribute('class', cls); } hold.appendChild(node); return node; };
      path(made.d, one.how);
      if (one.how !== 'relates') { path(made.tip, one.how === 'contradicts' ? '' : one.how).style.stroke = one.how === 'contradicts' ? 'var(--ink-fail)' : ''; }
      const pressed = event => { event.stopPropagation(); threadMenu(one, event); };
      path(made.d, 'bd-hit').addEventListener('click', pressed);
      const both = chosen.has(one.from) || chosen.has(one.to);
      hold.setAttribute('class', both ? 'on' : '');
      lines.push(hold);
      if (one.how !== 'relates' || one.label) {
        const at = wordAt(made, shapesOf(one.label || HOW[one.how], one.how === 'contradicts'), taken);
        taken.push({ x: at.x - at.one.w / 2, y: at.y - at.one.h / 2, r: at.x + at.one.w / 2, l: at.y + at.one.h / 2 });
        const word = el('span', 'bd-word ' + one.how + at.one.cls, at.one.words);
        word.title = one.from + ' ' + HOW[one.how] + ' ' + one.to;
        word.style.left = at.x + 'px';
        word.style.top = at.y + 'px';
        word.addEventListener('click', pressed);
        words.push(word);
      }
    });
    ui.threads.replaceChildren.apply(ui.threads, lines);
    ui.words.replaceChildren.apply(ui.words, words);
  }

  // ---------------------------------------------------------------- the view

  let gliding = 0;
  function place() {
    if (!ui) { return; }
    ui.world.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.z})`;
    // From far away the words on the threads say nothing any more.
    ui.words.hidden = view.z < 0.5;
    if (unseen.length) { unseen = unseen.filter(id => !inSight(id)); drawCome(); }
    placeTools();
  }
  function glide(to, smooth) {
    cancelAnimationFrame(gliding);
    if (!smooth || matchMedia('(prefers-reduced-motion: reduce)').matches || document.hidden) { view = to; place(); return; }
    const from = Object.assign({}, view), began = performance.now();
    const step = now => {
      const t = clamp((now - began) / 260, 0, 1), k = 1 - Math.pow(1 - t, 3), z = from.z * Math.pow(to.z / from.z, k);
      const part = Math.abs(to.z - from.z) < 1e-6 ? k : (z - from.z) / (to.z - from.z);
      view = t >= 1 ? to : { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part, z };
      place();
      if (t < 1) { gliding = requestAnimationFrame(step); }
    };
    gliding = requestAnimationFrame(step);
  }
  // By itself the board goes no smaller than its words can still be told apart; `all` shows everything.
  function fit(box, smooth, most, all) {
    const wide = ui.stage.clientWidth, high = ui.stage.clientHeight;
    if (wide < 40 || high < 40) { return; }
    const z = clamp(Math.min((wide - 48) / (box.r - box.x), (high - 90) / (box.l - box.y)), all ? FARTHEST : 0.34, most || 1);
    glide({ z, x: Math.max(12, (wide - (box.r - box.x) * z) / 2) - box.x * z, y: Math.max(20, (high - 40 - (box.l - box.y) * z) / 2) - box.y * z }, smooth);
  }
  function whole(ids) {
    let made = null;
    const put = at => { if (at) { made = made ? { x: Math.min(made.x, at.x), y: Math.min(made.y, at.y), r: Math.max(made.r, at.r), l: Math.max(made.l, at.l) } : { x: at.x, y: at.y, r: at.r, l: at.l }; } };
    ids.forEach(id => put(sizeOf(id)));
    return { made, put };
  }
  function fitAll(smooth, every) {
    if (!ui || !board) { return; }
    const all = whole(cards().map(one => one.id));
    if (framed()) { groups().forEach(name => all.put(frameOf(name))); }
    if (!all.made) { view = { x: ui.stage.clientWidth / 2, y: ui.stage.clientHeight / 2, z: 1 }; place(); return; }
    fit(all.made, smooth, 1, every);
  }
  function goTo(ids) {
    const all = whole(ids);
    unseen = [];
    drawCome();
    if (all.made) { moved = true; fit(all.made, true, 1); }
  }
  function inSight(id) {
    const at = sizeOf(id);
    if (!at) { return true; }
    const x = at.x * view.z + view.x, y = at.y * view.z + view.y;
    return x < ui.stage.clientWidth - 20 && y < ui.stage.clientHeight - 20 && x + at.w * view.z > 20 && y + at.h * view.z > 20;
  }
  function drawCome() {
    if (!ui) { return; }
    ui.come.hidden = !unseen.length;
    ui.come.firstChild.textContent = unseen.length === 1 ? '1 new card. Show it' : unseen.length + ' new cards. Show them';
  }
  function zoomTo(z, x, y, smooth) {
    if (x === undefined) { x = ui.stage.clientWidth / 2; y = ui.stage.clientHeight / 2; smooth = true; }
    z = clamp(z, FARTHEST, NEAREST);
    moved = true;
    const k = z / view.z;
    glide({ z, x: x - (x - view.x) * k, y: y - (y - view.y) * k }, smooth);
  }
  function pan(x, y) {
    moved = true;
    cancelAnimationFrame(gliding);
    view = { x: view.x + x, y: view.y + y, z: view.z };
    place();
  }

  // ---------------------------------------------------------------- the hand

  function choose(ids, more) {
    if (!more) { chosen.clear(); }
    ids.forEach(id => { if (more && chosen.has(id)) { chosen.delete(id); } else { chosen.add(id); } });
    shutAsk();
    nodes.forEach((node, id) => { node.classList.toggle('bd-on', chosen.has(id)); node.setAttribute('aria-pressed', String(chosen.has(id))); });
    drawFrames();
    drawThreads();
    drawTools();
  }

  function wire(stage) {
    const hands = new Map();
    let did = null;
    let last = null;    // the last press, to see two in a row
    const at = event => { const box = stage.getBoundingClientRect(); return { x: event.clientX - box.left, y: event.clientY - box.top }; };
    const inWorld = here => ({ x: (here.x - view.x) / view.z, y: (here.y - view.y) / view.z });
    const cardAt = event => {
      const node = document.elementFromPoint(event.clientX, event.clientY);
      const card = node && node.closest && node.closest('.bd-card');
      return card && stage.contains(card) ? card.dataset.card : '';
    };
    stage.addEventListener('pointerdown', event => {
      if (event.button > 1 || event.target.closest('.bd-tools, .bd-foot, .bd-ask-box, .bd-source, .bd-edit, .bd-first, .bd-group > button, .bd-group > input, .bd-word, .bd-hit')) { return; }
      if (editing) { endEdit(true); }
      const here = at(event);
      hands.set(event.pointerId, here);
      try { stage.setPointerCapture(event.pointerId); } catch (e) { /* It is gone already. */ }
      if (event.button === 1) { event.preventDefault(); }
      cancelAnimationFrame(gliding);
      if (hands.size === 2) {
        if (did && did.kind === 'card') { drop(true); }
        const [a, b] = hands.values();
        did = { kind: 'pinch', far: Math.hypot(a.x - b.x, a.y - b.y) || 1, z: view.z, mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
        return;
      }
      const node = event.target.closest('.bd-card');
      const knob = event.target.closest('.bd-knob');
      did = { kind: event.button === 1 ? 'pan' : knob ? 'join' : node ? 'card' : event.shiftKey ? 'band' : 'pan', from: here, last: here, id: node ? node.dataset.card : '', far: false, more: event.shiftKey || event.ctrlKey || event.metaKey };
    });
    stage.addEventListener('pointermove', event => {
      if (!hands.has(event.pointerId) || !did) { return; }
      const here = at(event);
      hands.set(event.pointerId, here);
      if (did.kind === 'pinch') {
        if (hands.size < 2) { return; }
        const [a, b] = hands.values(), mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
        pan(mid.x - did.mid.x, mid.y - did.mid.y);
        did.mid = mid;
        zoomTo(did.z * Math.hypot(a.x - b.x, a.y - b.y) / did.far, mid.x, mid.y);
        return;
      }
      if (!did.far && Math.hypot(here.x - did.from.x, here.y - did.from.y) < (event.pointerType === 'touch' ? 8 : 4)) { return; }
      if (!did.far) {
        did.far = true;
        if (did.kind === 'card') {
          if (!chosen.has(did.id)) { choose([did.id], did.more); }
          did.ids = Array.from(chosen);
          did.ids.forEach(id => { const node = nodes.get(id); node.classList.add('bd-lift'); node.classList.remove('bd-slide'); });
          ui.tools.hidden = true;
        }
        if (did.kind === 'band') { did.box = el('div', 'bd-band'); stage.appendChild(did.box); }
        stage.classList.add(did.kind === 'join' ? 'joining' : 'moving');
      }
      const by = { x: here.x - did.last.x, y: here.y - did.last.y };
      did.last = here;
      if (did.kind === 'pan') { pan(by.x, by.y); return; }
      if (did.kind === 'band') {
        Object.assign(did.box.style, { left: Math.min(here.x, did.from.x) + 'px', top: Math.min(here.y, did.from.y) + 'px', width: Math.abs(here.x - did.from.x) + 'px', height: Math.abs(here.y - did.from.y) + 'px' });
        return;
      }
      if (did.kind === 'join') { pull(did, inWorld(here), cardAt(event)); return; }
      moved = true;
      did.ids.forEach(id => { const node = nodes.get(id); if (node) { node.style.left = parseFloat(node.style.left) + by.x / view.z + 'px'; node.style.top = parseFloat(node.style.top) + by.y / view.z + 'px'; } });
      const over = groupUnder(did.ids);
      const lifted = new Set(did.ids);
      drawFrames(lifted);
      Array.from(ui.frames.children).forEach(node => node.classList.toggle('over', node.dataset.group === over));
      drawThreads();
    });
    const drop = given => {
      const mine = did;
      did = null;
      stage.classList.remove('moving', 'joining');
      ui.threads.querySelectorAll('.bd-pull').forEach(node => node.remove());
      nodes.forEach(node => node.classList.remove('bd-lift', 'bd-aim'));
      Array.from(ui.frames.children).forEach(node => node.classList.remove('over'));
      if (mine && mine.box) { mine.box.remove(); }
      if (given) { draw(board); }
      return mine;
    };
    const up = event => {
      if (!hands.delete(event.pointerId)) { return; }
      if (hands.size) { did = null; return; }
      const lost = event.type === 'pointercancel';
      const lifted = did && did.kind === 'card' && did.far ? groupUnder(did.ids) : '';
      const mine = drop(lost);
      if (!mine || lost || mine.kind === 'pinch') { return; }
      if (mine.far) {
        if (mine.kind === 'card') {
          const list = mine.ids.map(id => { const node = nodes.get(id); return { card: id, x: Math.round(parseFloat(node.style.left)), y: Math.round(parseFloat(node.style.top)) }; });
          list.forEach(one => { const card = cardOf(one.card); if (card) { card.x = one.x; card.y = one.y; if (framed()) { card.group = lifted; } } });
          drawFrames();
          placeTools();
          act('move', Object.assign({ cards: list }, framed() ? { group: lifted } : {}));
        } else if (mine.kind === 'band') {
          const a = inWorld({ x: Math.min(mine.from.x, mine.last.x), y: Math.min(mine.from.y, mine.last.y) }), b = inWorld({ x: Math.max(mine.from.x, mine.last.x), y: Math.max(mine.from.y, mine.last.y) });
          choose(cards().map(one => one.id).filter(id => { const s = sizeOf(id); return s && s.x < b.x && s.r > a.x && s.y < b.y && s.l > a.y; }));
        } else if (mine.kind === 'join') {
          const to = cardAt(event), spot = inWorld(mine.last);
          drawThreads();
          if (to && to !== mine.id) { howMenu(event, how => act('connect', { from: mine.id, to, how })); }
          else if (!to) { fresh(spot, mine.id); }
        }
        return;
      }
      if (event.button === 1) { return; }
      const twice = last && Date.now() - last.when < 420 && Math.hypot(last.x - mine.from.x, last.y - mine.from.y) < 8 && last.id === mine.id;
      last = { when: Date.now(), x: mine.from.x, y: mine.from.y, id: mine.id };
      if (mine.kind === 'join') { return; }
      if (mine.id) {
        if (twice && !mine.more) { edit(mine.id); } else { choose([mine.id], mine.more); }
      } else if (twice) { fresh(inWorld(mine.from)); } else if (chosen.size && !mine.more) { choose([]); }
    };
    stage.addEventListener('pointerup', up);
    stage.addEventListener('pointercancel', up);
    stage.addEventListener('auxclick', event => { if (event.button === 1) { event.preventDefault(); } });
    stage.addEventListener('mouseup', event => { if (event.button === 1) { event.preventDefault(); } });
    stage.addEventListener('wheel', event => {
      if (event.target.closest('.bd-ask-box')) { return; }
      event.preventDefault();
      const line = event.deltaMode === 1 ? 32 : event.deltaMode === 2 ? stage.clientHeight : 1;
      if (event.ctrlKey || event.metaKey) { const here = at(event); zoomTo(view.z * Math.exp(-clamp(event.deltaY * line, -240, 240) * 0.0035), here.x, here.y); return; }
      const sideways = event.shiftKey && !event.deltaX;
      pan(-(sideways ? event.deltaY : event.deltaX) * line, sideways ? 0 : -event.deltaY * line);
    }, { passive: false });
    stage.addEventListener('focusin', event => { const node = event.target.closest('.bd-card'); if (node && event.target === node && node.matches(':focus-visible') && !inSight(node.dataset.card)) { goTo([node.dataset.card]); } });
    ui.box.addEventListener('keydown', event => {
      if (event.target.closest('input, textarea')) { return; }
      const card = event.target.closest('.bd-card');
      const strong = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (strong && key === 'z') { act(event.shiftKey ? 'redo' : 'undo'); }
      else if (strong && key === 'y') { act('redo'); }
      else if (strong && key === 'a') { choose(cards().map(one => one.id)); }
      else if (strong || event.altKey) { return; }
      else if (card && (event.key === 'Enter' || event.key === ' ') && event.target === card) { if (event.key === 'Enter' && chosen.has(card.dataset.card)) { edit(card.dataset.card); } else { choose([card.dataset.card], event.shiftKey); } }
      else if ((event.key === 'Delete' || event.key === 'Backspace') && chosen.size) { remove(); }
      else if (event.key === 'Escape' && chosen.size) { choose([]); }
      else if (event.target !== stage && !card) { return; }
      else if (event.key === '+' || event.key === '=') { zoomTo(view.z * 1.25); }
      else if (event.key === '-') { zoomTo(view.z / 1.25); }
      else if (event.key === '0') { zoomTo(1); }
      else if (event.key === '1') { moved = false; fitAll(true, true); }
      else if (key === 'n') { fresh(); }
      else {
        const step = event.shiftKey ? 240 : 80;
        const way = { ArrowLeft: [step, 0], ArrowRight: [-step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] }[event.key];
        if (!way) { return; }
        pan(way[0], way[1]);
      }
      event.preventDefault();
      event.stopPropagation();
    });
    // What is pasted or dropped on the board is put up.
    ui.box.addEventListener('paste', event => {
      if (event.target.closest('input, textarea')) { return; }
      if (take(event.clipboardData)) { event.preventDefault(); event.stopPropagation(); }
    });
    stage.addEventListener('dragover', event => { event.preventDefault(); event.stopPropagation(); event.dataTransfer.dropEffect = 'copy'; });
    stage.addEventListener('drop', event => { event.preventDefault(); event.stopPropagation(); take(event.dataTransfer, inWorld(at(event))); });
  }

  // The group whose frame the middle of the dragged cards is over.
  function groupUnder(ids) {
    if (!framed()) { return ''; }
    const lifted = new Set(ids);
    const all = whole(ids).made;
    if (!all) { return ''; }
    const x = (all.x + all.r) / 2, y = (all.y + all.l) / 2;
    return groups().find(name => { const at = frameOf(name, lifted); return at && x > at.x - 20 && x < at.r + 20 && y > at.y - 20 && y < at.l + 40; }) || '';
  }

  function pull(did, here, over) {
    const from = sizeOf(did.id);
    if (!from) { return; }
    nodes.forEach((node, id) => node.classList.toggle('bd-aim', id === over && over !== did.id));
    let line = ui.threads.querySelector('.bd-pull');
    if (!line) { line = document.createElementNS('http://www.w3.org/2000/svg', 'path'); line.setAttribute('class', 'bd-pull'); ui.threads.appendChild(line); }
    const x = from.r, y = (from.y + from.l) / 2, far = Math.max(30, Math.abs(here.x - x) / 2);
    line.setAttribute('d', `M${x} ${y}C${x + far} ${y} ${here.x - far} ${here.y} ${here.x} ${here.y}`);
  }

  // ---------------------------------------------------------------- writing

  // A new card, where the user pressed, or in the middle of what they see.
  function fresh(spot, from) {
    if (!ui) { return; }
    const at = spot || { x: (ui.stage.clientWidth / 2 - view.x) / view.z - 122, y: (ui.stage.clientHeight / 2 - view.y) / view.z - 40 };
    const id = 'new';
    if (nodes.has(id)) { return; }
    choose([]);
    const node = cardNode(id);
    node.className = 'bd-card bd-idea bd-on';
    Object.assign(node.style, { left: at.x + 'px', top: at.y + 'px', width: (board && board.wide || 244) + 'px' });
    ui.places.appendChild(node);
    ui.none.hidden = true;
    write(node, '', (words, next) => {
      node.remove();
      if (!words) { ui.none.hidden = cards().length > 0; return; }
      const over = framed() && groups().find(name => { const f = frameOf(name); return f && at.x + 122 > f.x && at.x + 122 < f.r && at.y > f.y && at.y < f.l; });
      put([{ text: words, x: Math.round(at.x), y: Math.round(at.y), group: over || '', from: from || undefined, how: 'relates' }]).then(ids => {
        if (next) { fresh({ x: at.x, y: at.y + (sizeOf(ids[0]) || { h: 90 }).h + 20 }); } else { ui.stage.focus({ preventScroll: true }); }
      });
    });
  }
  function put(list) {
    moved = moved || cards().length > 0;
    return act('add', { cards: list }).then(answer => {
      const ids = answer.cards || [];
      if (!chat) { chat = chatNow(); }
      return ids;
    });
  }

  let endEdit = () => {};
  function write(node, words, done) {
    const field = el('textarea', 'bd-edit');
    field.value = words;
    field.rows = 2;
    field.setAttribute('aria-label', 'The words of the card');
    field.placeholder = 'One thought. Enter keeps it';
    let over = false;
    const finish = (keep, next) => {
      if (over) { return; }
      over = true;
      editing = null;
      endEdit = () => {};
      done(keep ? field.value.trim() : words, next);
    };
    const grow = () => { field.style.height = 'auto'; field.style.height = field.scrollHeight + 2 + 'px'; };
    field.addEventListener('input', grow);
    field.addEventListener('keydown', event => {
      event.stopPropagation();
      if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); finish(true, event.ctrlKey || event.metaKey); }
      if (event.key === 'Escape') { event.preventDefault(); finish(false); }
    });
    field.addEventListener('blur', () => finish(true));
    endEdit = finish;
    const text = node.querySelector('.bd-text');
    if (text) { text.replaceWith(field); } else { node.appendChild(field); }
    grow();
    field.focus({ preventScroll: true });
    field.setSelectionRange(field.value.length, field.value.length);
  }
  function edit(id) {
    const node = nodes.get(id), card = cardOf(id);
    if (!node || !card || editing === id) { return; }
    if (!chosen.has(id)) { choose([id]); }
    ui.tools.hidden = true;
    editing = id;
    write(node, card.text, words => {
      node.dataset.mark = '';
      if (words && words !== card.text) { act('change', { cards: [id], text: words }); } else { draw(board); drawTools(); }
      ui.stage.focus({ preventScroll: true });
    });
  }

  // What was pasted or dropped: pictures, a link, a list with a card for every line, or words.
  function take(data, spot) {
    if (!data) { return false; }
    const images = Array.from(data.files || []).filter(one => /^image\//.test(one.type));
    if (images.length) {
      images.slice(0, 12).forEach((file, n) => {
        const reader = new FileReader();
        reader.onload = () => send('keep', { data: reader.result }).then(answer => {
          if (answer.ok === false) { say(answer.status); return; }
          put([Object.assign({ picture: answer.picture, text: '', kind: 'fact', source: file.name && !/^image\.\w+$/.test(file.name) ? 'the picture ' + file.name : 'a picture of the user' }, spot ? { x: Math.round(spot.x + n * 30), y: Math.round(spot.y + n * 30) } : {})]);
        });
        reader.readAsDataURL(file);
      });
      return true;
    }
    const words = (data.getData('text/plain') || '').trim();
    if (!words) { return false; }
    const where = spot ? { x: Math.round(spot.x), y: Math.round(spot.y) } : {};
    if (/^https?:\/\/\S+$/.test(words)) {
      put([Object.assign({ kind: 'fact', text: decodeURI(words.replace(/^https?:\/\/(www\.)?/, '').replace(/[?#].*$/, '').replace(/\/$/, '')).slice(0, 300), source: words }, where)]);
      return true;
    }
    const lines = words.split('\n').map(line => line.trim()).filter(Boolean);
    const list = lines.map(line => /^(?:[-*\u2022]|\d{1,2}[.)])\s+(.+)$/.exec(line));
    if (lines.length > 1 && lines.length <= 30 && list.every(Boolean)) { put(list.map(one => ({ text: one[1] }))); return true; }
    put([Object.assign({ text: words }, where)]);
    return true;
  }

  function remove() {
    const ids = Array.from(chosen);
    act('remove', { cards: ids }).then(answer => { if (answer.ok) { say(ids.length === 1 ? 'Card removed' : ids.length + ' cards removed', 'Undo', () => act('undo')); } });
  }

  // ---------------------------------------------------------------- what can be done with the cards that are selected

  function drawTools() {
    const list = picked();
    ui.tools.replaceChildren();
    ui.tools.hidden = !list.length;
    if (!list.length) { return; }
    const ids = list.map(one => one.id);
    const same = key => (list.every(one => one[key] === list[0][key]) ? list[0][key] : '');
    const kind = same('kind');
    const wordly = (words, tip, done, cls) => { const button = press('bd-ic bd-say ' + (cls || ''), '', tip, done); button.append(words, drawn('down')); return button; };
    const what = wordly(kind ? KINDS.find(one => one[0] === kind)[1] : 'Kind', 'What kind of card this is', () => menu(what, KINDS.map(one => ({ words: one[1], on: one[0] === kind,
      more: { idea: 'A guess, a suggestion, a possibility', fact: 'Something that holds, with its source', question: 'Something nobody knows yet' }[one[0]], done: () => act('change', { cards: ids, kind: one[0] }).then(drawTools) }))));
    const mark = same('mark');
    const marking = (icon, name, tip, off) => {
      const button = press('bd-ic', icon, mark === name ? off : tip, () => act('change', { cards: ids, mark: mark === name ? 'none' : name }).then(drawTools));
      button.setAttribute('aria-pressed', String(mark === name));
      return button;
    };
    const out = press('bd-ic', 'out', mark === 'out' ? 'Open it again' : 'Rule it out', () => {
      if (mark === 'out') { act('change', { cards: ids, mark: 'none' }).then(drawTools); return; }
      askBox('Why is this ruled out? The model will not suggest it again.', 'Rule out', words => act('change', { cards: ids, mark: 'out', why: words }).then(drawTools), true);
    });
    out.setAttribute('aria-pressed', String(mark === 'out'));
    const ask = wordly('Ask', 'Ask the model about it', () => askMenu(ask, list), 'bd-ask');
    const more = press('bd-ic', 'more', 'More', () => cardMenu(more, list));
    ui.tools.append(ask, el('i'), what, marking('star', 'favourite', 'Favourite', 'No favourite any more'), marking('later', 'later', 'Good, but for later', 'Not for later any more'), out, el('i'),
      press('bd-ic', 'bin', 'Remove (Delete)', remove), more);
    placeTools();
  }
  function placeTools() {
    if (!ui || ui.tools.hidden && !ui.askBox) { return; }
    const box = ui.askBox || ui.tools;
    const all = whole(Array.from(chosen)).made;
    if (!all) { return; }
    const wide = ui.stage.clientWidth, high = ui.stage.clientHeight, w = box.offsetWidth, h = box.offsetHeight;
    const x = (all.x + all.r) / 2 * view.z + view.x - w / 2, top = all.y * view.z + view.y - h - 10, low = all.l * view.z + view.y + 10;
    box.style.left = clamp(x, 8, Math.max(8, wide - w - 8)) + 'px';
    box.style.top = clamp(top < 8 ? (low + h < high - 8 ? low : 8) : top, 8, Math.max(8, high - h - 8)) + 'px';
  }

  function askMenu(anchor, list) {
    const ids = list.map(one => one.id), one = list.length === 1;
    const go = what => () => ask(what, ids);
    const question = list.every(card => card.kind === 'question');
    const items = [];
    if (question) { items.push({ words: 'Find an answer', more: 'Looks it up and joins what it finds', done: go('answer') }); }
    items.push({ words: 'More like this', more: 'New ideas in the same direction', done: go('more') });
    if (!one) { items.push({ words: 'Combine', more: 'Better ideas made of these', done: go('combine') }); }
    if (one) { items.push({ words: 'Grow', more: 'What it is, who it is for, the hardest part, the smallest version', done: go('grow') }); }
    items.push({ words: 'Challenge', more: 'The strongest reasons against it', done: go('challenge') });
    if (!question) { items.push({ words: 'Find evidence', more: 'Facts for and against, with their sources', done: go('evidence') }); }
    items.push(null, { words: 'Something else \u2026', done: () => askBox('What do you want to know about ' + (one ? list[0].id : 'these ' + list.length + ' cards') + '?', 'Send', words => ask('words', ids, words)) });
    menu(anchor, items);
  }
  function ask(what, cardsAsked, words) {
    send('ask', { what, cards: cardsAsked, words: words || '' }).then(answer => {
      if (answer.ok === false) { say(answer.status || 'The message could not be sent'); return; }
      say(latest && latest.generating ? 'The model reads it at its next step' : 'Sent to the model');
    });
  }
  function shutAsk() { if (ui && ui.askBox) { ui.askBox.remove(); ui.askBox = null; } }
  function askBox(question, word, done, may) {
    shutAsk();
    ui.tools.hidden = true;
    const box = el('div', 'bd-ask-box');
    const label = el('label', '', question);
    const field = el('textarea');
    field.id = 'bdAskWords';
    label.htmlFor = field.id;
    const finish = keep => {
      const words = field.value.trim();
      if (keep && !words && !may) { field.focus(); return; }
      shutAsk();
      drawTools();
      ui.stage.focus({ preventScroll: true });
      if (keep) { done(words); }
    };
    field.addEventListener('keydown', event => {
      event.stopPropagation();
      if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); finish(true); }
      if (event.key === 'Escape') { event.preventDefault(); finish(false); }
    });
    const go = press('go', '', '', () => finish(true));
    go.textContent = word;
    const no = press('', '', '', () => finish(false));
    no.textContent = 'Cancel';
    const ways = el('div');
    ways.append(no, go);
    box.append(label, field, ways);
    ui.askBox = box;
    ui.stage.appendChild(box);
    placeTools();
    field.focus({ preventScroll: true });
  }

  function cardMenu(anchor, list) {
    const ids = list.map(one => one.id), one = list.length === 1 ? list[0] : null;
    const items = [];
    if (one) { items.push({ icon: 'pen', words: 'Edit the words', done: () => edit(one.id) }); }
    if (one) { items.push({ icon: 'link', words: one.source ? 'Change the source' : 'Add a source', done: () => { askBox('Where is it from? A link, a file and line, or the words themselves.', 'Keep', words => act('change', { cards: ids, source: words }).then(drawTools), true); ui.askBox.querySelector('textarea').value = one.source; } }); }
    items.push(null);
    groups().filter(name => !list.every(card => card.group === name)).slice(0, 12).forEach(name => items.push({ words: 'Move to \u201c' + name + '\u201d', done: () => regroup(ids, name) }));
    items.push({ words: 'New group \u2026', done: () => askBox('Name of the group', 'Make it', words => regroup(ids, words)) });
    if (list.some(card => card.group)) { items.push({ words: 'Take out of the group', done: () => regroup(ids, '') }); }
    if (one) { items.push(null, { icon: 'ask', words: 'Start a project from it', more: 'A new repository, with a plan request from this card and everything joined to it', done: () => project(one.id) }); }
    menu(anchor, items);
  }
  function regroup(ids, name) {
    // The program finds the place in the group when none is given.
    act('change', { cards: ids, group: name }).then(() => { if (!moved) { fitAll(true); } drawTools(); });
  }
  function project(card) {
    send('project', { card }).then(answer => {
      if (answer.ok === false) { say(answer.status); return; }
      const post = (path, body) => new Promise(done => window.dispatchEvent(new CustomEvent('autumn-agentic-action', { detail: { path, body, onResult: done } })));
      post('/api/create_repository', { name: answer.name }).then(() => post('/api/new_chat', {})).then(() => {
        setTimeout(() => {
          const field = document.getElementById('draft');
          if (field && window.autumnDraft) { field.focus(); field.setSelectionRange(0, field.value.length); window.autumnDraft.paste(answer.text); }
        }, 500);
      });
    });
  }

  function howMenu(event, done) { menu(event, HOWS.map(([name, words]) => ({ words: words.charAt(0).toUpperCase() + words.slice(1), done: () => done(name) }))); }
  function threadMenu(one, event) {
    menu(event, HOWS.map(([name, words]) => ({ words: one.from + ' ' + words + ' ' + one.to, on: one.how === name, done: () => act('connect', { from: one.from, to: one.to, how: name }) }))
      .concat([null, { words: 'Turn it around', done: () => act('connect', { from: one.to, to: one.from, how: one.how }) }, { icon: 'bin', words: 'Cut the thread', done: () => act('disconnect', { from: one.from, to: one.to }) }]));
  }
  function layoutMenu(anchor) {
    const now = board ? board.board.layout : '';
    menu(anchor, [['clusters', 'In groups', 'Every group a patch of cards'], ['columns', 'In columns', 'The groups side by side, to compare'], ['flow', 'Along the threads', 'Causes on the left, what follows on the right']]
      .map(one => ({ words: one[1], more: one[2], on: one[0] === now, done: () => { moved = false; act('tidy', { layout: one[0] }).then(() => fitAll(true)); } })));
  }
  function moreMenu(anchor) {
    const some = cards().length > 0;
    menu(anchor, [
      some && { words: 'Copy as Markdown', done: () => send('markdown').then(answer => copy(answer.text)) },
      some && { words: 'Save as board.md in the working folder', done: () => send('save').then(answer => say(answer.ok === false ? answer.status : 'Saved as ' + answer.path)) },
      { words: 'Bring cards from another board \u2026', done: () => others(anchor) },
      some && null,
      some && { icon: 'bin', words: 'Clear the board', done: () => act('clear').then(() => say('The board is empty', 'Undo', () => act('undo'))) }
    ].filter(one => one !== false));
  }
  function copy(words) {
    navigator.clipboard.writeText(words).then(() => say('Copied'), () => say('The clipboard cannot be reached here'));
  }
  function others(anchor) {
    send('others').then(answer => {
      const all = answer.boards || [];
      if (!all.length) { say('No other chat has a board yet'); return; }
      menu(anchor, all.map(one => ({ words: one.title, more: (one.cards === 1 ? '1 card' : one.cards + ' cards') + (one.here ? '' : ', another place'),
        done: () => act('bring', { from: one.chat }).then(made => { if (made.ok) { moved = false; fitAll(true); say(made.cards === 1 ? '1 card came over' : made.cards + ' cards came over', 'Undo', () => act('undo')); } }) })));
    });
  }
  function endsMenu(anchor) {
    menu(anchor, (board.open || []).map(words => ({ words: words.charAt(0).toUpperCase() + words.slice(1), done: () => {
      const ids = (words.match(/c\d+/g) || []).filter(cardOf);
      choose(ids);
      goTo(ids);
    } })));
  }

  let openMenu = null;
  function shutMenu() { if (openMenu) { openMenu.stop(); openMenu.remove(); openMenu = null; } }
  // `anchor` is a button, or the press where the menu opens.
  function menu(anchor, items) {
    shutMenu();
    const box = el('div', 'bd-menu');
    box.setAttribute('role', 'menu');
    items.forEach(item => {
      if (!item) { if (box.lastChild && box.lastChild.tagName !== 'HR') { box.appendChild(el('hr')); } return; }
      const button = press(item.on ? 'on' : '', item.icon || '', '', () => { shutMenu(); item.done(); });
      button.setAttribute('role', 'menuitem');
      const words = el('span', '', item.words);
      if (item.more) { words.appendChild(el('small', '', item.more)); }
      button.appendChild(words);
      box.appendChild(button);
    });
    if (box.lastChild && box.lastChild.tagName === 'HR') { box.lastChild.remove(); }
    document.body.appendChild(box);
    const at = anchor.getBoundingClientRect ? anchor.getBoundingClientRect() : { left: anchor.clientX, top: anchor.clientY, bottom: anchor.clientY };
    box.style.left = clamp(at.left, 8, Math.max(8, innerWidth - box.offsetWidth - 8)) + 'px';
    box.style.top = (at.bottom + 4 + box.offsetHeight > innerHeight - 8 ? Math.max(8, at.top - 4 - box.offsetHeight) : at.bottom + 4) + 'px';
    const list = Array.from(box.querySelectorAll('button'));
    box.addEventListener('keydown', event => {
      const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
      if (step) { event.preventDefault(); list[(list.indexOf(document.activeElement) + step + list.length) % list.length].focus(); }
      if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); shutMenu(); if (ui) { ui.stage.focus({ preventScroll: true }); } }
    });
    const outside = event => { if (!box.contains(event.target)) { shutMenu(); } };
    // The press that opened the menu is still under way.
    setTimeout(() => { if (box.isConnected) { addEventListener('pointerdown', outside, true); addEventListener('blur', shutMenu); } });
    box.stop = () => { removeEventListener('pointerdown', outside, true); removeEventListener('blur', shutMenu); };
    if (list[0]) { list[0].focus({ preventScroll: true }); }
    openMenu = box;
  }

  let quiet = 0;
  function say(words, more, done) {
    if (!ui || !words) { return; }
    clearTimeout(quiet);
    ui.said.replaceChildren(el('span', '', words));
    if (more) {
      const button = press('', '', '', () => { ui.said.hidden = true; done(); });
      button.textContent = more;
      ui.said.appendChild(button);
    }
    ui.said.hidden = false;
    quiet = setTimeout(() => { if (ui) { ui.said.hidden = true; } }, more ? 9000 : 4000);
  }

  // ---------------------------------------------------------------- keeping up

  // What the model is writing for the board right now, from the call as far as it has come.
  function working(state) {
    const call = state.generating ? (state.live_tools || []).filter(one => one.name === 'board_add' || one.name === 'board_change').pop() : null;
    if (!call || call.done) { return ''; }
    const texts = String(call.command || '').match(/(?:"text"\s*:\s*"|(?:^|\n)\s*-?\s*text: )((?:[^"\\\n]|\\.)*)/g) || [];
    const last = texts.length ? texts[texts.length - 1].replace(/^[\s\S]*?(?:"text"\s*:\s*"|text: )/, '').replace(/\\"/g, '"') : '';
    return (texts.length > 1 ? 'Card ' + texts.length + ': ' : 'Writing: ') + (last || '\u2026');
  }
  // How many cards each chat had at the last look, and whether this answer put any up.
  const counts = new Map();
  function byModel(state) {
    const all = state.messages || [];
    for (let n = all.length - 1; n >= 0 && all[n].role !== 'You'; n--) { if (all[n].tool_name === 'board_add') { return true; } }
    return false;
  }
  window.addEventListener('autumn-agentic-state', event => {
    const state = event.detail;
    if (!state) { return; }
    latest = state;
    const now = chatNow();
    const brief = (state.chat && state.chat.board) || { cards: 0, rev: 0 };
    if (now !== chat) {
      if (ui) { views.set(chat, { view, moved }); }
      chat = now;
      board = null;
      seenRev = -1;
      chosen.clear();
      unseen = [];
      if (ui) { shutAsk(); shutMenu(); nodes.forEach(node => node.remove()); nodes.clear(); ui.frames.replaceChildren(); ui.threads.replaceChildren(); ui.words.replaceChildren(); ui.tools.hidden = true; ui.come.hidden = ui.ends.hidden = true; }
    }
    const work = working(state);
    // The board opens by itself when the model puts something up, unless the user closed it during this answer.
    const grew = brief.cards > (counts.has(now) ? counts.get(now) : brief.cards) && byModel(state);
    counts.set(now, brief.cards);
    if ((work || grew) && !ui && away !== answerKey()) { open(null, true); }
    if (ui) {
      ui.work.hidden = !work;
      if (work) { ui.work.lastChild.textContent = work; }
    }
    if (shown() && brief.rev !== seenRev && !loading && !(ui.stage.classList.contains('moving') && ui.places.querySelector('.bd-lift'))) { load(); }
  });

  // A card named in an answer is a press away.
  document.addEventListener('click', event => {
    const link = event.target.closest && event.target.closest('a.link.card');
    if (!link) { return; }
    event.preventDefault();
    showCard(link.dataset.card);
  });
  document.addEventListener('keydown', event => {
    if (event.key === 'Enter' && event.target.matches && event.target.matches('a.link.card')) { event.preventDefault(); showCard(event.target.dataset.card); }
  });
  function showCard(id) {
    open(null, true).then(() => {
      if (!cardOf(id)) { say(id + ' is not on the board any more'); return; }
      choose([id]);
      goTo([id]);
    });
  }

  window.autumnBoard = {
    open,
    // Whether the words of a chat may name cards.
    any: () => !!(latest && latest.chat && latest.chat.board && latest.chat.board.cards)
  };
})();
