// The canvas of the designs, in a tab of the general sidebar.
//
// A design is made by the model with the tools of "Mock-up designing" (src/mockup). Its boards are pages, and stand here on a
// plane the user moves and zooms, laid out as the model composed it: in groups under headings or placed one by one, with words
// and arrows between them. Where everything stands is asked from the program (src/mockup/plane.rs). A press on a board makes it
// live, so that it can be used as the page it is; everywhere else a drag moves the plane. The settings a board offers, its size
// and its versions are in the panel at the side. In the mode for pointing, a press picks an element of a board, and what the
// user writes about it goes into the message box with the words the model finds the element by.
//
// Every page runs in a frame with no origin, inside another one. The page may set its own address, and from inside its frame
// nothing stops that; the frame around it has a rule that lets no address of the web into it. So a page cannot carry what
// stands in it out of the computer.
(function () {
  'use strict';

  const sidebar = window.autumnSidebar;
  if (!sidebar) { return; }
  const native = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;

  const BOARD = 'mockup_board';
  const TOOLS = [BOARD, 'mockup_edit', 'mockup_canvas'];

  const NEAREST = 3, FARTHEST = 0.04;
  // The pages kept while they are out of sight.
  const KEPT = 10;

  const style = document.createElement('style');
  style.textContent = `
    .mk { position: relative; flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; background: var(--bg); color: var(--text);
      font-size: 13px; }
    .mk-bar { flex: 0 0 auto; display: flex; align-items: center; gap: 2px; height: 42px; padding: 0 8px; }
    .mk-bar .mk-space { flex: 1 1 auto; }
    .mk-pick { display: flex; align-items: center; gap: 6px; min-width: 0; height: 28px; padding: 0 8px; border: 0; border-radius: 7px;
      background: none; color: var(--ink); font: inherit; font-weight: 550; cursor: pointer; }
    .mk-pick span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .mk-pick svg { width: 10px; height: 10px; }
    .mk-ic { flex: 0 0 auto; display: inline-grid; place-items: center; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 7px;
      background: none; color: var(--text-2); cursor: pointer; }
    .mk svg, .mk-show svg, .mk-menu svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.35; stroke-linecap: round;
      stroke-linejoin: round; }
    .mk-ic:hover, .mk-pick:hover { background: var(--hover); color: var(--ink); }
    .mk-ic[aria-pressed="true"] { background: var(--accent-soft); color: var(--accent); }
    .mk button:focus-visible, .mk input:focus-visible, .mk-show button:focus-visible, .mk-menu button:focus-visible {
      outline: 2px solid var(--accent); outline-offset: 1px; }
    .mk button:disabled { opacity: .4; cursor: default; }
    .mk-stage { position: relative; flex: 1 1 auto; min-height: 0; overflow: hidden; outline: none; cursor: grab; touch-action: none;
      user-select: none; -webkit-user-select: none; }
    .mk-stage.moving { cursor: grabbing; }
    .mk-stage.point { cursor: crosshair; }
    .mk-world, .mk-over { position: absolute; left: 0; top: 0; width: 0; height: 0; transform-origin: 0 0; }
    .mk-board { position: absolute; background: #fff; border-radius: 4px; overflow: hidden; box-shadow: 0 0 0 calc(1px / var(--z)) var(--line); }
    .mk-board.live { box-shadow: 0 0 0 calc(2px / var(--z)) var(--accent); }
    .mk-board.lift { box-shadow: 0 0 0 calc(2px / var(--z)) var(--accent), 0 18px 60px rgba(0, 0, 0, .35); z-index: 3; }
    .mk-board iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; background: #fff; }
    .mk-board iframe.coming { visibility: hidden; }
    .mk-shield { position: absolute; inset: 0; z-index: 2; }
    .mk-board.live .mk-shield { display: none; }
    .mk-blank { position: absolute; inset: 0; background: var(--surface); }
    .mk-row { position: absolute; left: 0; top: 0; overflow: hidden; text-overflow: ellipsis; color: var(--ink); font-weight: 680; letter-spacing: -.01em;
      line-height: 1.2; white-space: nowrap; transform-origin: 0 100%; pointer-events: none; }
    .mk-words { position: absolute; display: flex; flex-direction: column; color: var(--text); white-space: pre-wrap; overflow-wrap: anywhere; pointer-events: none; }
    .mk-words.above { justify-content: flex-end; }
    .mk-words.title, .mk-words.heading { color: var(--ink); font-weight: 700; letter-spacing: -.015em; }
    .mk-over .mk-ways-on { position: absolute; left: 0; top: 0; width: 1px; height: 1px; overflow: visible; color: var(--accent); stroke-width: 1.6; pointer-events: none; }
    .mk-ways-on text { fill: var(--text); stroke: var(--bg); stroke-width: 4px; paint-order: stroke; text-anchor: middle; font-size: 11.5px; }
    .mk-label { position: absolute; left: 0; top: 0; display: flex; align-items: center; gap: 4px; height: 24px; color: var(--text-2);
      font-size: 12px; white-space: nowrap; cursor: grab; }
    .mk-label .mk-name { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
    .mk-label .mk-gap { flex: 1 1 0; }
    .mk-label .mk-ic { width: 22px; height: 22px; border-radius: 6px; color: var(--dim); }
    .mk-label .mk-ic svg { width: 13px; height: 13px; }
    .mk-label .mk-ic:hover { color: var(--ink); }
    .mk-label .mk-ic.only { display: none; }
    .mk-label.live { z-index: 2; min-width: max-content; background: var(--bg); color: var(--accent); font-weight: 600; }
    .mk-label.live .mk-name { flex-shrink: 0; max-width: 220px; }
    .mk-label.live .mk-ic { color: var(--accent); }
    .mk-label.live .mk-ic.only { display: inline-grid; }
    .mk-label.short:not(.live) .mk-ic { display: none; }
    .mk-label.writing { color: var(--accent); }
    .mk-label.writing::before { content: ''; flex: 0 0 auto; width: 7px; height: 7px; margin-right: 3px; border-radius: 50%; background: var(--accent);
      animation: mk-beat 1.1s ease-in-out infinite alternate; }
    @keyframes mk-beat { from { opacity: .25; } to { opacity: 1; } }
    .mk-bad { flex: 0 0 auto; width: 7px; height: 7px; border-radius: 50%; background: var(--ink-fail, #d9534f); }
    .mk-bad[hidden] { display: none; }
    .mk-zoom { position: absolute; right: 12px; bottom: 12px; z-index: 5; display: flex; align-items: center; padding: 2px; border-radius: 9px;
      background: var(--surface); box-shadow: 0 0 0 1px var(--line), 0 4px 14px rgba(0, 0, 0, .14); cursor: default; }
    .mk-zoom .mk-much { min-width: 46px; height: 28px; padding: 0 4px; border: 0; border-radius: 7px; background: none; color: var(--text-2);
      font: inherit; font-size: 12px; font-variant-numeric: tabular-nums; cursor: pointer; }
    .mk-zoom .mk-much:hover { background: var(--hover); color: var(--ink); }
    .mk-none { position: absolute; inset: 0; display: grid; place-content: center; gap: 6px; padding: 24px; text-align: center; color: var(--dim);
      line-height: 1.5; cursor: default; }
    .mk-none b { color: var(--ink); font-size: 14px; font-weight: 600; }
    .mk-none span { max-width: 34ch; margin: auto; }
    .mk-none[hidden], .mk-said[hidden], .mk-side[hidden], .mk-note[hidden] { display: none; }
    .mk-said { position: absolute; left: 50%; bottom: 58px; z-index: 6; transform: translateX(-50%); display: flex; align-items: center; gap: 10px;
      max-width: calc(100% - 32px); padding: 8px 12px; border-radius: 9px; background: var(--ink); color: var(--bg); font-size: 12.5px; cursor: default; }
    .mk-said button { flex: 0 0 auto; border: 0; background: none; color: inherit; font: inherit; font-weight: 650; text-decoration: underline;
      text-underline-offset: 2px; cursor: pointer; }
    .mk-hint { position: absolute; left: 50%; top: 10px; z-index: 5; transform: translateX(-50%); padding: 6px 12px; border-radius: 8px; background: var(--accent);
      color: var(--on-accent, #fff); font-size: 12px; white-space: nowrap; pointer-events: none; }
    .mk-hint[hidden] { display: none; }

    .mk-side { position: absolute; right: 0; top: 0; bottom: 0; z-index: 7; width: 264px; overflow: auto; padding: 12px 14px 20px; background: var(--surface);
      border-left: 1px solid var(--line); cursor: default; touch-action: auto; user-select: text; -webkit-user-select: text; }
    .mk.narrow .mk-side { width: auto; left: 0; top: auto; max-height: 62%; border-left: 0; border-top: 1px solid var(--line); }
    .mk-side header { display: flex; align-items: center; gap: 8px; margin: 0 -6px 10px 0; }
    .mk-side header b { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink); font-weight: 620; }
    .mk-side h3 { margin: 18px 0 8px; color: var(--dim); font-size: 12px; font-weight: 550; }
    .mk-side p { margin: 0 0 8px; color: var(--dim); font-size: 12px; line-height: 1.5; }
    .mk-field { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 4px 10px; min-height: 32px; margin-bottom: 6px; }
    .mk-field > span { min-width: 0; color: var(--text); font-size: 12.5px; overflow-wrap: anywhere; }
    .mk-field .mk-undo { display: none; width: 20px; height: 20px; margin: -4px 0 -4px 4px; vertical-align: middle; }
    .mk-field.set .mk-undo { display: inline-grid; }
    .mk-field .mk-undo svg { width: 12px; height: 12px; }
    .mk-field output { color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
    .mk-field input[type="range"] { grid-column: 1 / -1; width: 100%; margin: 0; accent-color: var(--accent); }
    .mk-field input[type="color"] { width: 40px; height: 26px; padding: 2px; border: 1px solid var(--line-strong); border-radius: 7px; background: none; cursor: pointer; }
    .mk-field input[type="text"], .mk-field select, .mk-text { box-sizing: border-box; width: 100%; height: 30px; padding: 0 9px; border: 1px solid var(--line-strong);
      border-radius: 7px; background: var(--bg); color: var(--ink); font: inherit; font-size: 12.5px; }
    .mk-field.wide > :not(span) { grid-column: 1 / -1; }
    .mk-ways { display: flex; flex-wrap: wrap; gap: 2px; padding: 2px; border-radius: 8px; background: var(--surface-2); }
    .mk-ways button { flex: 1 1 auto; min-height: 26px; padding: 0 9px; border: 0; border-radius: 6px; background: none; color: var(--text-2); font: inherit;
      font-size: 12px; cursor: pointer; }
    .mk-ways button[aria-pressed="true"] { background: var(--bg); color: var(--ink); box-shadow: 0 0 0 1px var(--line); }
    .mk-flip { position: relative; width: 34px; height: 20px; padding: 0; border: 0; border-radius: 10px; background: var(--line-strong); cursor: pointer; }
    .mk-flip::after { content: ''; position: absolute; left: 2px; top: 2px; width: 16px; height: 16px; border-radius: 50%; background: #fff; transition: left 120ms; }
    .mk-flip[aria-checked="true"] { background: var(--accent); }
    .mk-flip[aria-checked="true"]::after { left: 16px; }
    .mk-do { display: flex; align-items: center; gap: 9px; width: 100%; min-height: 32px; padding: 0 8px; margin: 0 -8px; border: 0; border-radius: 7px; background: none;
      color: var(--text); font: inherit; font-size: 12.5px; text-align: left; cursor: pointer; }
    .mk-do:hover { background: var(--hover); }
    .mk-do svg { flex: 0 0 auto; color: var(--dim); }
    .mk-fault { margin: 10px 0; padding: 9px 11px; border-radius: 8px; background: var(--surface-2); color: var(--text); font-size: 12px; line-height: 1.5;
      overflow-wrap: anywhere; }

    .mk-note { position: absolute; z-index: 8; width: 270px; padding: 10px; border-radius: 11px; background: var(--surface); box-shadow: 0 0 0 1px var(--line-strong), 0 10px 30px rgba(0, 0, 0, .25);
      cursor: default; user-select: text; -webkit-user-select: text; }
    .mk-note code { display: block; margin-bottom: 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--dim); font: 11.5px/1.4 ui-monospace, monospace; }
    .mk-note textarea { box-sizing: border-box; display: block; width: 100%; height: 62px; padding: 7px 9px; border: 1px solid var(--line-strong); border-radius: 8px; resize: none;
      background: var(--bg); color: var(--ink); font: inherit; font-size: 13px; line-height: 1.45; }
    .mk-note div { display: flex; justify-content: flex-end; gap: 6px; margin-top: 8px; }
    .mk-push { min-height: 28px; padding: 0 12px; border: 0; border-radius: 7px; background: var(--surface-2); color: var(--text); font: inherit; font-size: 12.5px; cursor: pointer; }
    .mk-push.mk-first { background: var(--accent); color: var(--on-accent, #fff); font-weight: 600; }

    .mk-menu { position: fixed; z-index: 4000; min-width: 190px; max-width: 320px; max-height: 60vh; overflow: auto; padding: 4px; border-radius: 10px; background: var(--surface);
      color: var(--text); box-shadow: 0 0 0 1px var(--line-strong), 0 10px 30px rgba(0, 0, 0, .25); font-size: 13px; }
    .mk-menu button { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 32px; padding: 0 10px; border: 0; border-radius: 7px; background: none; color: inherit;
      font: inherit; text-align: left; cursor: pointer; }
    .mk-menu button:hover, .mk-menu button:focus { background: var(--hover); outline: none; }
    .mk-menu button span { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .mk-menu button i { color: var(--dim); font-style: normal; font-size: 12px; }
    .mk-menu button.on { color: var(--accent); font-weight: 600; }
    .mk-menu hr { margin: 4px 6px; border: 0; border-top: 1px solid var(--line); }

    .mk-show { position: fixed; inset: 0; z-index: 3900; display: flex; flex-direction: column; background: var(--bg); color: var(--text); font-size: 13px; }
    .mk-show header { flex: 0 0 auto; display: flex; align-items: center; gap: 4px; height: 44px; padding: 0 10px; }
    .mk-show header b { flex: 1 1 0; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink); font-weight: 600; }
    .mk-show header .mk-end { flex: 1 1 0; display: flex; justify-content: flex-end; }
    .mk-show .mk-ways { flex-wrap: nowrap; }
    .mk-show .mk-floor { position: relative; flex: 1 1 auto; min-height: 0; overflow: hidden; }
    .mk-show iframe { position: absolute; left: 0; top: 0; border: 0; background: #fff; transform-origin: 0 0; }
    .mk-show .mk-many { min-width: 44px; text-align: center; color: var(--dim); font-variant-numeric: tabular-nums; }
    @media (max-width: 700px) { .mk-show .mk-ways { display: none; } }

    .mk-open { display: inline-flex; align-items: center; gap: 8px; min-height: 32px; margin: 2px 0; padding: 0 12px; border: 1px solid var(--line-strong); border-radius: 9px;
      background: none; color: var(--text); font: inherit; font-size: 13px; cursor: pointer; }
    .mk-open:hover { background: var(--hover); color: var(--ink); }
    .mk-open svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.3; stroke-linecap: round; stroke-linejoin: round; }
    @media (prefers-reduced-motion: reduce) { .mk-label.writing::before { animation: none; } .mk-flip::after { transition: none; } }`;
  document.head.appendChild(style);

  const DRAWN = {
    down: 'M4 6.3 8 10.2l4-3.9',
    point: 'M3 3l4.2 10 1.6-4.2L13 7.2z',
    play: 'M5 3.2v9.6L12.8 8z',
    sliders: 'M2.5 5h6.2M11.7 5h1.8M2.5 11h1.8M7.3 11h6.2M10.2 3.4a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2M5.8 9.4a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2',
    save: 'M8 2.5v7.6M4.8 7.2 8 10.3l3.2-3.1M3 13.2h10',
    again: 'M13 8a5 5 0 1 1-1.6-3.7M13 2.6v2.6h-2.6',
    corners: 'M2.8 6V2.8H6M10 2.8h3.2V6M13.2 10v3.2H10M6 13.2H2.8V10',
    less: 'M3.5 8h9', more: 'M8 3.5v9M3.5 8h9',
    close: 'M4 4l8 8M12 4l-8 8',
    left: 'M10 3.5 5.5 8l4.5 4.5', right: 'M6 3.5 10.5 8 6 12.5',
    copy: 'M5.5 5.5v-3h8v8h-3M2.5 5.5h8v8h-8z',
    back: 'M3 6.5h6.5a3.5 3.5 0 0 1 0 7H6M5.5 3.8 2.8 6.5l2.7 2.7',
    bin: 'M3 4.5h10M6.5 4.5v-2h3v2M4.2 4.5l.7 9h6.2l.7-9',
    pen: 'M3 13l.7-3L10.6 3 13 5.4 6 12.3z',
    tidy: 'M2.5 3h4.5v4H2.5zM9 3h4.5v4H9zM2.5 9h4.5v4H2.5zM9 9h4.5v4H9z',
    palette: 'M8 2.2a5.8 5.8 0 1 0 0 11.6c1.2 0 1.5-.8 1.1-1.6-.5-1 .1-1.9 1.2-1.9h1.4c1.3 0 2.1-.9 2.1-2.2C13.8 4.7 11.2 2.2 8 2.2M5 7.6v.01M7 5.1v.01M10 5.1v.01M5.6 10.2v.01'
  };

  // ---------------------------------------------------------------- small helpers

  function el(tag, cls, words) {
    const node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined) { node.textContent = words; }
    return node;
  }
  function drawn(name) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS(svg.namespaceURI, 'path');
    path.setAttribute('d', DRAWN[name]);
    svg.appendChild(path);
    return svg;
  }
  function press(cls, name, title, done) {
    const button = el('button', cls);
    button.type = 'button';
    if (name) { button.appendChild(drawn(name)); }
    if (title) { button.title = title; button.setAttribute('aria-label', title); }
    button.addEventListener('click', event => { event.stopPropagation(); done(event); });
    return button;
  }
  const clamp = (n, least, most) => Math.min(most, Math.max(least, n));

  function ask(what, path) {
    const asked = native ? native('workspace', { what, chat, path: path || '' })
      : fetch('/api/workspace?what=' + what + '&chat=' + encodeURIComponent(chat) + '&path=' + encodeURIComponent(path || ''), { cache: 'no-store' })
        .then(answer => answer.json());
    return asked.then(answer => answer || { ok: false, status: 'No answer' }, problem => ({ ok: false, status: String(problem) }));
  }
  function change(more) {
    const body = Object.assign({ chat, design: design ? design.slug : '' }, more);
    const asked = native ? native('action', { path: '/api/mockup', body })
      : fetch('/api/mockup', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }).then(answer => answer.json());
    return asked.then(answer => answer || { ok: false, status: 'No answer' }, problem => ({ ok: false, status: String(problem) }))
      .then(answer => { if (!answer.ok) { say(answer.status || 'That did not work'); } return answer; });
  }

  // ---------------------------------------------------------------- what is held

  let latest = null;          // the last state of the program
  let chat = '';
  let designs = [];
  let design = null;          // the one that is shown
  let rules = '';             // what a page may load, in the words of a browser
  let ui = null;              // the tab, while it is open
  const chosen = new Map();   // the design the user went to, by chat
  const views = new Map();    // where the user left each canvas
  let view = { x: 0, y: 0, z: 1 };
  let moved = false;          // the user moved the plane, so it is not moved for them any more
  const boards = new Map();   // the boards on the plane, by id
  let live = '';              // the board that is in use
  let side = false;           // whether the panel is open
  let point = false;
  let picked = null;
  const drafts = new Map();   // the boards the model is writing in this step, by id in small letters
  let draft = null;           // the one of them it writes now
  let away = '';              // the answer in which the user went to another design
  let opened = '';            // the answer the tab was opened for by itself
  let turn = 0;

  const keyOf = one => chat + '/' + (one ? one.slug : '');

  // ---------------------------------------------------------------- the frames

  // A page inside a frame that keeps it from the web: see the head of this file.
  function frameOf(page) {
    const frame = el('iframe');
    frame.setAttribute('sandbox', 'allow-scripts allow-forms');
    frame.setAttribute('title', 'Board');
    frame.srcdoc = '<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="' + rules + '; frame-src about:">'
      + '<style>html,body,iframe{display:block;margin:0;border:0;width:100%;height:100%;overflow:hidden}</style>'
      + '<iframe sandbox="allow-scripts allow-forms" srcdoc="' + page.replace(/&/g, '&amp;').replace(/"/g, '&quot;') + '"></iframe>';
    return frame;
  }
  function innerOf(frame) {
    try { return frame && frame.contentWindow ? frame.contentWindow[0] || null : null; } catch (e) { return null; }
  }
  function tell(frame, words) {
    const inner = innerOf(frame);
    if (inner) { inner.postMessage(words, '*'); }
  }

  // The page of a board that is being written. Its scripts do not run, for they are not whole, and only what is new is put into
  // the page, so that it grows and does not flicker.
  const DRAFT = '<!doctype html><html><head><style>img:not([src^="data:"]){visibility:hidden}</style></head><body><script>(' + (function () {
    'use strict';
    const canvas = parent.parent;
    function same(a, b) { return a.nodeType === b.nodeType && a.nodeName === b.nodeName; }
    function marks(old, now) {
      Array.from(old.attributes).forEach(one => { if (!now.hasAttribute(one.name)) { old.removeAttribute(one.name); } });
      Array.from(now.attributes).forEach(one => { if (old.getAttribute(one.name) !== one.value) { try { old.setAttribute(one.name, one.value); } catch (e) { /* no name */ } } });
    }
    function grow(old, now) {
      const next = Array.from(now.childNodes).filter(one => one.nodeName !== 'SCRIPT');
      const have = Array.from(old.childNodes);
      next.forEach((one, n) => {
        const held = have[n];
        if (!held) { old.appendChild(document.importNode(one, true)); return; }
        if (!same(held, one)) { old.replaceChild(document.importNode(one, true), held); return; }
        if (one.nodeType !== 1) { if (held.data !== one.data) { held.data = one.data; } return; }
        if (held.isEqualNode(one)) { return; }
        marks(held, one);
        grow(held, one);
      });
      have.slice(next.length).forEach(one => one.remove());
    }
    addEventListener('message', event => {
      if (event.source !== canvas || typeof event.data !== 'string') { return; }
      const made = new DOMParser().parseFromString(event.data, 'text/html');
      marks(document.documentElement, made.documentElement);
      grow(document.head, made.head);
      marks(document.body, made.body);
      grow(document.body, made.body);
    });
    document.currentScript.remove();
  }).toString() + ')();</' + 'script></body></html>';

  // ---------------------------------------------------------------- the tab

  function build() {
    const box = el('div', 'mk');
    const bar = el('div', 'mk-bar');
    const pick = press('mk-pick', '', 'The designs of this chat', () => designMenu(pick));
    const name = el('span');
    pick.append(name, drawn('down'));
    const pointing = press('mk-ic', 'point', 'Point at an element and write what should change', () => setPoint(!point));
    const present = press('mk-ic', 'play', 'Present', () => show(live || firstId()));
    const panel = press('mk-ic', 'sliders', 'Settings of the board', () => setSide(!side));
    bar.append(pick, el('span', 'mk-space'), pointing, present, panel);

    const stage = el('div', 'mk-stage');
    stage.tabIndex = 0;
    stage.setAttribute('role', 'region');
    stage.setAttribute('aria-label', 'Design canvas');
    const world = el('div', 'mk-world');
    const over = el('div', 'mk-over');
    const arrows = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    arrows.setAttribute('class', 'mk-ways-on');
    over.appendChild(arrows);
    const none = el('div', 'mk-none');
    none.append(el('b', '', 'No designs in this chat yet'), el('span', '', 'Turn on Mock-up designing under Tools, and ask for a screen, a page or a few directions to choose from.'));
    const zoom = el('div', 'mk-zoom');
    const much = press('mk-much', '', 'Back to full size', () => zoomTo(1));
    zoom.append(press('mk-ic', 'less', 'Zoom out', () => zoomTo(view.z / 1.25)), much, press('mk-ic', 'more', 'Zoom in', () => zoomTo(view.z * 1.25)),
      press('mk-ic', 'corners', 'Show everything', () => { moved = false; fitAll(true); }));
    const said = el('div', 'mk-said');
    said.hidden = true;
    said.setAttribute('role', 'status');
    const hint = el('div', 'mk-hint', 'Press what should change');
    hint.hidden = true;
    const panelBox = el('aside', 'mk-side');
    panelBox.hidden = true;
    const note = el('form', 'mk-note');
    note.hidden = true;
    stage.append(world, over, none, zoom, hint, note, said, panelBox);
    box.append(bar, stage);
    ui = { box, name, pick, pointing, present, panel, stage, world, over, arrows, heads: [], notes: [], none, zoom, much, said, hint, side: panelBox, note, record: null };
    [zoom, panelBox, note, said].forEach(one => {
      ['pointerdown', 'wheel', 'dblclick'].forEach(kind => one.addEventListener(kind, event => event.stopPropagation()));
    });
    wire(stage);
    ui.watch = new ResizeObserver(() => requestAnimationFrame(() => {
      if (!ui || !ui.stage.clientWidth) { return; }
      ui.box.classList.toggle('narrow', ui.stage.clientWidth < 520);
      if (!moved) { fitAll(false); } else { place(); }
    }));
    ui.watch.observe(stage);
  }

  // `quiet` opens the tab for the model: the user keeps the keyboard where it is.
  function open(inPlaceOf, quiet) {
    if (!ui) {
      build();
      const mine = ui;
      ui.record = sidebar.add({ label: 'Designs', title: 'The designs of this chat', icon: 'palette', mockups: true,
        onSelect: () => { if (ui === mine) { load(); } },
        onClose: () => { if (ui === mine) { closed(); } } }, inPlaceOf);
      ui.record.pane.appendChild(ui.box);
      boards.clear();
      live = '';
      side = point = false;
    } else if (inPlaceOf) { sidebar.close(inPlaceOf); }
    sidebar.select(ui.record.id);
    if (!quiet) { ui.stage.focus({ preventScroll: true }); }
    title();
    return load();
  }

  function closed() {
    keepView();
    ui.watch.disconnect();
    ui = null;
    boards.clear();
    noDrafts();
    live = '';
  }
  function noDrafts() { drafts.clear(); draft = null; clearTimeout(sending); }

  function title() {
    if (!ui) { return; }
    const words = design ? design.name : 'Designs';
    ui.name.textContent = words;
    if (ui.record.setLabel) { ui.record.setLabel(words); }
    const empty = !design && !drafts.size;
    ui.none.hidden = !empty;
    ui.zoom.style.display = empty ? 'none' : '';
    [ui.pointing, ui.present, ui.panel].forEach(one => { one.disabled = !firstId(); });
    ui.pick.disabled = !design;
  }

  function keepView() { if (design) { views.set(keyOf(design), { x: view.x, y: view.y, z: view.z, moved, live }); } }

  // Bring the list of the designs, and draw what changed in it.
  function load() {
    if (!ui) { return Promise.resolve(); }
    const mine = ++turn, asked = chat;
    // The boards that are being written have their places from the program as well. When the step is over, what was written stands in
    // the list, or was given up.
    const over = drafts.size && !busy() ? Array.from(drafts.keys()) : null;
    const heads = over ? [] : Array.from(drafts.values(), one => one.head);
    return ask('mockups', heads.length ? JSON.stringify(heads) : '').then(answer => {
      if (!ui || mine !== turn || asked !== chat || !answer.ok) { return; }
      designs = answer.designs || [];
      rules = answer.rules || '';
      if (over) {
        noDrafts();
        boards.forEach(one => { if (over.includes(one.id.toLowerCase())) { one.stamp = ''; } });
      }
      const wanted = chosen.get(chat);
      go((draft && designs.find(one => one.boards.some(each => each.draft && draftOver(each.id) === draft))) || designs.find(one => one.slug === wanted) || designs[0] || null);
    });
  }

  // Show a design, or the same one as it is now.
  function go(next) {
    const other = keyOf(next) !== keyOf(design) || !design !== !next;
    if (other) {
      keepView();
      leave();
      shutNote();
      boards.forEach(one => one.gone());
      boards.clear();
      if (!next || !next.boards.some(one => one.draft)) { noDrafts(); }
      const kept = next && views.get(keyOf(next));
      moved = !!(kept && kept.moved);
      if (kept) { view = { x: kept.x, y: kept.y, z: kept.z }; }
    }
    design = next;
    title();
    draw();
    if (!moved) { fitAll(!other && boards.size > 0); }
    if (side) { drawSide(); }
  }

  // The boards that are written, in their order.
  function finished() { return design ? design.boards.filter(one => one.stamp) : []; }
  function firstId() { const first = finished()[0]; return first ? first.id : ''; }
  function boardOf(id) { return design ? design.boards.find(one => one.id.toLowerCase() === String(id).toLowerCase()) : null; }

  // ---------------------------------------------------------------- the boards

  // What the model is writing in the place of this board.
  function draftOver(id) { return drafts.get(String(id).toLowerCase()) || null; }

  function draw() {
    if (!ui) { return; }
    const list = design ? design.boards : [];
    list.forEach(one => { Object.assign(one.at, { w: one.width, h: one.height }); });
    const here = new Set(list.map(one => one.id));
    boards.forEach((one, id) => { if (!here.has(id)) { one.gone(); boards.delete(id); } });
    list.forEach(one => {
      let held = boards.get(one.id);
      if (!held) { held = makeBoard(one.id); boards.set(one.id, held); }
      held.take(one);
      begin(held);
    });
    const as = (held, wanted, make) => {
      while (held.length > wanted.length) { held.pop().remove(); }
      while (held.length < wanted.length) { held.push(make()); }
    };
    const heads = design ? design.heads : [], notes = design ? design.notes : [];
    as(ui.heads, heads, () => ui.over.appendChild(el('div', 'mk-row')));
    heads.forEach((one, n) => { if (ui.heads[n].textContent !== one.title) { ui.heads[n].textContent = one.title; } });
    as(ui.notes, notes, () => { const box = el('div', 'mk-words'); box.appendChild(el('span')); ui.world.insertBefore(box, ui.world.firstChild); return box; });
    notes.forEach((one, n) => {
      const box = ui.notes[n], at = one.at;
      box.className = 'mk-words ' + one.size + (one.above ? ' above' : '');
      box.style.cssText = `left:${at.x}px;top:${at.y}px;width:${at.w}px;height:${at.h}px;font-size:${one.letters}px;line-height:${one.line}`;
      if (box.firstChild.textContent !== one.text) { box.firstChild.textContent = one.text; }
    });
    if (live && !boards.has(live)) { live = ''; }
    place();
  }

  function makeBoard(id) {
    const box = el('div', 'mk-board');
    const blank = el('div', 'mk-blank');
    const shield = el('div', 'mk-shield');
    box.append(blank, shield);
    const label = el('div', 'mk-label');
    const name = el('span', 'mk-name');
    const bad = el('i', 'mk-bad');
    bad.hidden = true;
    const one = { id, box, label, name, bad, frame: null, coming: null, stamp: '', asked: '', seen: 0, faults: [], data: null, scroll: 0 };
    const act = (icon, words, done, cls) => press('mk-ic' + (cls ? ' ' + cls : ''), icon, words, event => done(event));
    label.append(name, bad, el('span', 'mk-gap'),
      act('sliders', 'Settings of this board', () => { use(id); setSide(true); }, 'only'),
      act('save', 'Save this board', event => saveMenu(event.currentTarget, id)),
      act('again', 'Start this board again', () => { one.stamp = ''; one.faults = []; fill(one); }),
      act('play', 'Present from here', () => show(id)),
      act('corners', 'Zoom to this board', () => { moved = true; fitBoard(id, true); }));
    label.dataset.board = shield.dataset.board = id;
    ui.world.appendChild(box);
    ui.over.appendChild(label);
    one.gone = () => { box.remove(); label.remove(); };
    one.take = data => {
      one.data = data;
      const at = data.at;
      box.style.cssText = `left:${at.x}px;top:${at.y}px;width:${at.w}px;height:${at.h}px`;
      const words = data.called || id;
      if (name.textContent !== words) { name.textContent = words; label.title = words; }
      label.classList.toggle('writing', !!draft && draft === draftOver(id));
      if (one.frame && data.stamp && one.stamp && one.stamp !== data.stamp && !draftOver(id)) { one.faults = []; fill(one); }
      bad.hidden = !one.faults.length;
    };
    return one;
  }

  // Put the page of a board into its frame. The page before stays until the new one is drawn, so nothing blinks.
  function fill(one) {
    const data = one.data;
    if (!data || !data.stamp || draftOver(one.id)) { return; }
    one.stamp = data.stamp;
    const mine = one.asked = data.stamp + '/' + (++turnOf);
    const from = design.slug;
    ask('mockup', from + '/' + one.id).then(answer => {
      if (!ui || one.asked !== mine || boards.get(one.id) !== one || !design || design.slug !== from) { return; }
      if (!answer.ok) { one.stamp = ''; return; }
      swap(one, frameOf(answer.page));
    });
  }
  let turnOf = 0;

  function swap(one, frame) {
    const old = one.frame;
    if (one.coming) { one.coming.remove(); }
    one.coming = frame;
    if (old) { frame.className = 'coming'; }
    let done = false;
    const ready = () => {
      if (done) { return; }
      done = true;
      frame.className = '';
      if (one.coming === frame) { one.coming = null; }
      if (old && old !== frame) { old.remove(); }
    };
    frame.addEventListener('load', () => setTimeout(ready, 30));
    // A font that does not come must not hold the page back.
    setTimeout(ready, 2500);
    one.frame = frame;
    one.box.insertBefore(frame, one.box.querySelector('.mk-shield'));
  }

  // Load the pages that are in sight or near it, and let go of those that were out of sight the longest.
  function tend() {
    if (!ui || !ui.stage.clientWidth) { return; }
    const wide = ui.stage.clientWidth, high = ui.stage.clientHeight, now = Date.now();
    const away = [];
    boards.forEach(one => {
      const at = one.data && one.data.at;
      if (!at) { return; }
      const x = at.x * view.z + view.x, y = at.y * view.z + view.y;
      const near = x < wide * 1.4 && x + at.w * view.z > -wide * 0.4 && y < high * 1.4 && y + at.h * view.z > -high * 0.4;
      if (near) { one.seen = now; if (!one.stamp) { fill(one); } }
      else if (one.frame && one.id !== live && !draftOver(one.id)) { away.push(one); }
    });
    away.sort((a, b) => b.seen - a.seen).slice(KEPT).forEach(one => { one.frame.remove(); one.frame = null; one.stamp = one.asked = ''; });
  }

  // ---------------------------------------------------------------- the view

  let waiting = 0;
  function place() {
    if (!ui) { return; }
    const z = view.z;
    ui.world.style.transform = `translate(${view.x}px,${view.y}px) scale(${z})`;
    ui.world.style.setProperty('--z', z);
    ui.over.style.transform = `translate(${view.x}px,${view.y}px)`;
    ui.much.textContent = Math.round(z * 100) + '%';
    // Names keep their size on the screen; the headings grow and shrink with the plane, but stay readable.
    const names = z >= 0.13;
    const size = clamp(58 * z, 13, 46);
    boards.forEach(one => {
      const at = one.data && one.data.at;
      if (!at) { return; }
      const wide = at.w * z;
      one.label.style.display = names || one.id === live ? '' : 'none';
      one.label.style.transform = `translate(${at.x * z}px,${at.y * z - 27}px)`;
      one.label.style.width = Math.max(wide, 30) + 'px';
      one.label.classList.toggle('short', wide < 170);
      one.label.classList.toggle('live', one.id === live);
      one.box.classList.toggle('live', one.id === live && !point);
    });
    const using = live && boards.get(live) ? boards.get(live).data.section : null;
    (design ? design.heads : []).forEach((one, n) => {
      const line = ui.heads[n];
      line.style.fontSize = size + 'px';
      line.style.maxWidth = one.w ? Math.max(one.w * z, 40) + 'px' : '';
      line.style.transform = `translate(${one.x * z}px,${one.y * z - (names || using === one.title ? 31 : 5)}px) translateY(-100%)`;
    });
    drawArrows(z, names);
    if (!waiting) { waiting = setTimeout(() => { waiting = 0; tend(); }, 90); }
  }

  // The arrows, from the side of a board to the side of the next that faces it. They keep their weight on the screen.
  function drawArrows(z, names) {
    const list = design ? design.arrows : [];
    const ways = list.map(one => (one.from + '>' + one.to).toLowerCase());
    let made = '';
    list.forEach(one => {
      const from = boards.get((boardOf(one.from) || {}).id), to = boards.get((boardOf(one.to) || {}).id);
      if (!from || !to || from === to) { return; }
      const [a, b] = [from, to].map(each => { const at = each.data.at; return { x: at.x * z, y: at.y * z, r: (at.x + at.w) * z, l: (at.y + at.h) * z }; });
      const beside = Math.max(b.x - a.r, a.x - b.r), under = Math.max(b.y - a.l, a.y - b.l);
      // Two that go there and back do not lie on each other.
      const apart = ways.includes((one.to + '>' + one.from).toLowerCase()) ? (one.from.toLowerCase() < one.to.toLowerCase() ? -9 : 9) : 0;
      // A straight line where the two face each other, and a curve from middle to middle where they do not.
      const middle = (lo, hi, l, h) => { const low = Math.max(lo, l), high = Math.min(hi, h); return high - low > 24 ? [(low + high) / 2, (low + high) / 2] : [(lo + hi) / 2, (l + h) / 2]; };
      let p, q, way;
      if (beside >= under) {
        way = b.x >= a.r || b.x > a.x ? 1 : -1;
        const [y1, y2] = middle(a.y, a.l, b.y, b.l);
        p = [way > 0 ? a.r + 5 : a.x - 5, y1 + apart];
        q = [way > 0 ? b.x - 5 : b.r + 5, y2 + apart];
      } else {
        way = b.y > a.y ? 1 : -1;
        const [x1, x2] = middle(a.x, a.r, b.x, b.r);
        // The name of a board stands over it.
        p = [x1 + apart, way > 0 ? a.l + 5 : a.y - 30];
        q = [x2 + apart, way > 0 ? b.y - 30 : b.l + 5];
      }
      const far = Math.max(8, Math.abs(beside >= under ? q[0] - p[0] : q[1] - p[1]) / 2) * way;
      const bend = beside >= under ? [p[0] + far, p[1], q[0] - far, q[1]] : [p[0], p[1] + far, q[0], q[1] - far];
      const head = beside >= under ? `M${q[0] - 6 * way} ${q[1] - 4}L${q[0]} ${q[1]}L${q[0] - 6 * way} ${q[1] + 4}` : `M${q[0] - 4} ${q[1] - 6 * way}L${q[0]} ${q[1]}L${q[0] + 4} ${q[1] - 6 * way}`;
      made += `<path d="M${p[0]} ${p[1]}C${bend.join(' ')} ${q[0]} ${q[1]}${head}"/>`;
      if (one.text && names) {
        const words = one.text.replace(/&/g, '&amp;').replace(/</g, '&lt;');
        // Over a line that lies, beside one that stands, and on the outer side of two that go there and back.
        const stands = beside < under, outer = apart > 0;
        const x = (p[0] + q[0]) / 2 + (stands ? (apart < 0 ? -8 : 8) : 0), y = (p[1] + q[1]) / 2 + (stands ? 4 : outer ? 17 : -7);
        made += `<text x="${x}" y="${y}"${stands ? ` style="text-anchor:${apart < 0 ? 'end' : 'start'}"` : ''}>${words}</text>`;
      }
    });
    if (ui.arrows.innerHTML !== made) { ui.arrows.innerHTML = made; }
  }

  let gliding = 0;
  function glide(to, smooth) {
    cancelAnimationFrame(gliding);
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (!smooth || still || document.hidden) { view = to; place(); return; }
    const from = Object.assign({}, view), began = performance.now();
    const step = now => {
      const t = clamp((now - began) / 240, 0, 1), k = 1 - Math.pow(1 - t, 3);
      // The zoom is moved by its ratio, so that near and far take the same time.
      const z = from.z * Math.pow(to.z / from.z, k);
      const part = Math.abs(to.z - from.z) < 1e-6 ? k : (z - from.z) / (to.z - from.z);
      view = { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part, z };
      if (t >= 1) { view = to; }
      place();
      if (t < 1) { gliding = requestAnimationFrame(step); }
    };
    gliding = requestAnimationFrame(step);
  }

  // The part of the stage that nothing stands over.
  function room() {
    const wide = ui.stage.clientWidth, high = ui.stage.clientHeight;
    if (!side) { return { wide, high }; }
    return ui.box.classList.contains('narrow') ? { wide, high: high - ui.side.offsetHeight } : { wide: wide - ui.side.offsetWidth, high };
  }

  function fit(box, head, smooth, most) {
    const { wide, high } = room();
    if (wide < 40 || high < 40) { return; }
    const edge = Math.min(28, wide * 0.05);
    const z = clamp(Math.min((wide - edge * 2) / box.w, (high - head - edge) / box.h), FARTHEST, most || 1);
    glide({ z, x: (wide - box.w * z) / 2 - box.x * z, y: Math.max(head, (high + head - edge - box.h * z) / 2) - box.y * z }, smooth);
  }

  function fitAll(smooth) {
    if (!ui) { return; }
    const now = draft && boardOf(draft.head.id);
    if (now) { fitBoard(now.id, smooth); return; }
    let left = Infinity, top = Infinity, right = -Infinity, low = -Infinity;
    boards.forEach(one => {
      const at = one.data.at;
      left = Math.min(left, at.x); top = Math.min(top, at.y); right = Math.max(right, at.x + at.w); low = Math.max(low, at.y + at.h);
    });
    (design ? design.notes : []).forEach(one => {
      left = Math.min(left, one.at.x); top = Math.min(top, one.at.y); right = Math.max(right, one.at.x + one.at.w); low = Math.max(low, one.at.y + one.at.h);
    });
    if (left < right) { fit({ x: left, y: top, w: right - left, h: low - top }, 74, smooth); }
  }

  function fitBoard(id, smooth) {
    const one = boards.get(id);
    if (one && one.data) { const at = one.data.at; fit({ x: at.x, y: at.y, w: at.w, h: at.h }, 44, smooth, 1.5); }
  }

  // Zoom, and keep what is under this point of the stage where it is.
  function zoomTo(z, x, y, smooth) {
    if (x === undefined) { const free = room(); x = free.wide / 2; y = free.high / 2; smooth = true; }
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

  function use(id) {
    if (live === id) { return; }
    live = id;
    place();
    if (side) { drawSide(); }
  }
  function leave() {
    if (!live) { return; }
    live = '';
    if (!ui) { return; }
    if (document.activeElement && document.activeElement.tagName === 'IFRAME') { document.activeElement.blur(); ui.stage.focus({ preventScroll: true }); }
    place();
    if (side) { drawSide(); }
  }

  function wire(stage) {
    const hands = new Map();
    let act = null;
    const at = event => {
      const box = stage.getBoundingClientRect();
      return { x: event.clientX - box.left, y: event.clientY - box.top };
    };
    stage.addEventListener('pointerdown', event => {
      if (event.button > 1 || event.target.closest('.mk-ic')) { return; }
      const label = event.target.closest('.mk-label'), shield = event.target.closest('.mk-shield');
      const here = at(event);
      hands.set(event.pointerId, here);
      try { stage.setPointerCapture(event.pointerId); } catch (e) { /* It is gone already. */ }
      if (event.button === 1) { event.preventDefault(); }
      if (hands.size === 2) {
        const [a, b] = hands.values();
        act = { kind: 'pinch', far: Math.hypot(a.x - b.x, a.y - b.y) || 1, z: view.z, mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
        return;
      }
      act = { kind: label && event.button === 0 && !draftOver(label.dataset.board) ? 'board' : 'pan', from: here, last: here,
        id: label ? label.dataset.board : shield ? shield.dataset.board : '', far: false, label: !!label };
      cancelAnimationFrame(gliding);
    });
    stage.addEventListener('pointermove', event => {
      const here = at(event);
      if (!hands.has(event.pointerId)) {
        if (point) { hover(event); }
        return;
      }
      hands.set(event.pointerId, here);
      if (!act) { return; }
      if (act.kind === 'pinch') {
        if (hands.size < 2) { return; }
        const [a, b] = hands.values();
        const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
        pan(mid.x - act.mid.x, mid.y - act.mid.y);
        act.mid = mid;
        zoomTo(act.z * Math.hypot(a.x - b.x, a.y - b.y) / act.far, mid.x, mid.y);
        return;
      }
      if (!act.far && Math.hypot(here.x - act.from.x, here.y - act.from.y) < (event.pointerType === 'touch' ? 8 : 4)) { return; }
      if (!act.far) { act.far = true; stage.classList.add('moving'); shutNote(); }
      const by = { x: here.x - act.last.x, y: here.y - act.last.y };
      act.last = here;
      if (act.kind === 'pan') { pan(by.x, by.y); return; }
      const one = boards.get(act.id);
      if (!one) { return; }
      one.data.x = (typeof one.data.x === 'number' ? one.data.x : one.data.at.x) + by.x / view.z;
      one.data.y = (typeof one.data.y === 'number' ? one.data.y : one.data.at.y) + by.y / view.z;
      Object.assign(one.data.at, { x: one.data.x, y: one.data.y });
      one.box.style.left = one.data.x + 'px';
      one.box.style.top = one.data.y + 'px';
      one.box.classList.add('lift');
      moved = true;
      place();
    });
    const up = event => {
      if (!hands.delete(event.pointerId)) { return; }
      const did = act;
      if (hands.size) { act = null; return; }
      act = null;
      stage.classList.remove('moving');
      if (!did || did.kind === 'pinch') { return; }
      if (did.kind === 'board' && did.far) {
        const one = boards.get(did.id);
        if (one) { one.box.classList.remove('lift'); change({ op: 'move', board: did.id, x: one.data.x, y: one.data.y }); }
        return;
      }
      if (did.far || event.type === 'pointercancel' || event.button === 1) { return; }
      // A press that did not move anything.
      if (point && did.id && !did.label) { pickAt(did.id, event); return; }
      if (did.id && !draftOver(did.id)) { use(did.id); } else { leave(); shutNote(); }
    };
    stage.addEventListener('pointerup', up);
    stage.addEventListener('pointercancel', up);
    stage.addEventListener('auxclick', event => { if (event.button === 1) { event.preventDefault(); } });
    stage.addEventListener('mouseup', event => { if (event.button === 1) { event.preventDefault(); } });
    stage.addEventListener('dblclick', event => {
      const label = event.target.closest('.mk-label');
      if (label && !event.target.closest('.mk-ic')) { moved = true; fitBoard(label.dataset.board, true); }
    });
    stage.addEventListener('wheel', event => {
      event.preventDefault();
      const line = event.deltaMode === 1 ? 32 : event.deltaMode === 2 ? stage.clientHeight : 1;
      if (event.ctrlKey || event.metaKey) { const here = at(event); wheelZoom(event.deltaY * line, here.x, here.y); return; }
      const sideways = event.shiftKey && !event.deltaX;
      pan(-(sideways ? event.deltaY : event.deltaX) * line, sideways ? 0 : -event.deltaY * line);
    }, { passive: false });
    ui.box.addEventListener('keydown', event => {
      if (event.target.closest('input, textarea, select') && event.key !== 'Escape') { return; }
      const step = event.shiftKey ? 240 : 80;
      const way = { ArrowLeft: [step, 0], ArrowRight: [-step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] }[event.key];
      if (event.ctrlKey || event.metaKey || event.altKey) { return; }
      if (way) { pan(way[0], way[1]); }
      else if (event.key === '+' || event.key === '=') { zoomTo(view.z * 1.25); }
      else if (event.key === '-') { zoomTo(view.z / 1.25); }
      else if (event.key === '0') { zoomTo(1); }
      else if (event.key === '1') { moved = false; fitAll(true); }
      else if (event.key === 'Enter' && event.target === stage && firstId()) { show(live || firstId()); }
      else if (event.key === 'Escape') { if (!back()) { return; } }
      else { return; }
      event.preventDefault();
      event.stopPropagation();
    });
    stage.addEventListener('pointerleave', () => { if (point) { hover(null); } });
  }
  function wheelZoom(by, x, y) { zoomTo(view.z * Math.exp(-clamp(by, -240, 240) * 0.0035), x, y); }

  // One step back out of what is open on the canvas. False when nothing was.
  function back() {
    if (!ui.note.hidden) { shutNote(); }
    else if (point) { setPoint(false); }
    else if (live) { leave(); }
    else if (side) { setSide(false); }
    else { return false; }
    return true;
  }

  // ---------------------------------------------------------------- pointing at an element

  function setPoint(on) {
    point = on;
    if (on) { leave(); }
    ui.pointing.setAttribute('aria-pressed', String(on));
    ui.stage.classList.toggle('point', on);
    ui.hint.hidden = !on;
    if (!on) { boards.forEach(one => tell(one.frame, { what: 'off' })); shutNote(); }
    place();
  }
  let hovered = null;
  function spot(one, event) {
    const box = one.box.getBoundingClientRect();
    return { x: (event.clientX - box.left) / view.z, y: (event.clientY - box.top) / view.z, scale: view.z };
  }
  function hover(event) {
    if (!ui.note.hidden) { return; }
    const shield = event && event.target.closest ? event.target.closest('.mk-shield') : null;
    const one = shield ? boards.get(shield.dataset.board) : null;
    if (hovered && hovered !== one) { tell(hovered.frame, { what: 'off' }); }
    hovered = one || null;
    if (one) { tell(one.frame, Object.assign({ what: 'over' }, spot(one, event))); }
  }
  function pickAt(id, event) {
    const one = boards.get(id);
    if (!one || draftOver(id)) { return; }
    const stage = ui.stage.getBoundingClientRect();
    picked = { id, x: event.clientX - stage.left, y: event.clientY - stage.top };
    tell(one.frame, Object.assign({ what: 'pick' }, spot(one, event)));
  }
  function shutNote() {
    if (!ui || ui.note.hidden) { return; }
    ui.note.hidden = true;
    const one = picked && boards.get(picked.id);
    if (one) { tell(one.frame, { what: 'off' }); }
    picked = null;
  }
  // What was picked, and a line for what should become of it.
  function noteOn(found) {
    const words = el('textarea');
    words.placeholder = 'What should change here?';
    words.setAttribute('aria-label', words.placeholder);
    const where = el('code', '', found ? (found.text ? '“' + found.text + '”  ' : '') + found.tag : 'The whole board');
    where.title = where.textContent;
    const send = el('button', 'mk-push mk-first', 'Add to message');
    send.type = 'submit';
    const line = el('div');
    line.append(press('mk-push', '', '', shutNote), send);
    line.firstChild.textContent = 'Cancel';
    ui.note.replaceChildren(where, words, line);
    ui.note.hidden = false;
    const wide = ui.stage.clientWidth, high = ui.stage.clientHeight;
    ui.note.style.left = clamp(picked.x + 12, 8, Math.max(8, wide - 278)) + 'px';
    ui.note.style.top = clamp(picked.y + 12, 8, Math.max(8, high - ui.note.offsetHeight - 8)) + 'px';
    const id = picked.id;
    const done = event => {
      event.preventDefault();
      write(id, found, words.value.trim());
      shutNote();
    };
    ui.note.onsubmit = done;
    words.addEventListener('keydown', event => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { done(event); } });
    words.focus({ preventScroll: true });
  }
  // Put the words into the message box, with those the model finds the element by.
  function write(id, found, words) {
    const data = boardOf(id);
    const code = text => { const fence = text.includes('`') ? '``' : '`'; return fence + text + fence; };
    let line = 'Board ' + id + (data && data.title ? ' “' + data.title + '”' : '') + ' of “' + design.name + '”';
    if (found) { line += ', ' + code(found.tag) + (found.text ? ' “' + found.text + '”' : '') + (found.alike ? ' (one of ' + (found.alike + 1) + ' alike)' : ''); }
    compose(line + ': ' + words);
  }
  function compose(words) {
    const field = document.getElementById('draft');
    if (!field || !window.autumnDraft) { return; }
    const end = field.value.length;
    field.setSelectionRange(end, end);
    window.autumnDraft.paste((field.value && !field.value.endsWith('\n') ? '\n' : '') + words);
    say('Added to your message');
  }

  // ---------------------------------------------------------------- what the pages say

  addEventListener('message', event => {
    const said = event.data;
    if (!said || typeof said !== 'object' || !said.natterBoard || !event.source) { return; }
    if (showing && event.source === innerOf(showing.frame)) {
      if (said.what === 'go') { show(String(said.to)); } else if (said.what === 'leave') { unshow(); }
      return;
    }
    if (!ui) { return; }
    const one = Array.from(boards.values()).find(each => innerOf(each.frame) === event.source);
    if (!one) { return; }
    if (said.what === 'go') {
      const to = boardOf(said.to);
      if (to) { moved = true; use(to.id); fitBoard(to.id, true); }
    } else if (said.what === 'leave') { leave(); ui.stage.focus({ preventScroll: true }); }
    else if (said.what === 'zoom') {
      const at = one.data.at;
      wheelZoom(Number(said.by) * (said.mode === 1 ? 32 : 1) || 0, view.x + (at.x + Number(said.x)) * view.z, view.y + (at.y + Number(said.y)) * view.z);
    } else if (said.what === 'fault') {
      // Some browsers do not say what went wrong in a page without an origin.
      const words = String(said.words || '').slice(0, 300).replace(/^Script error\.?$/, 'a script stopped with an error');
      if (one.faults.length < 5 && !one.faults.includes(words)) { one.faults.push(words); }
      one.bad.hidden = false;
      one.bad.title = one.faults.join('\n');
      if (side && live === one.id) { drawSide(); }
    } else if (said.what === 'picked' && picked && picked.id === one.id) {
      const found = said.found && typeof said.found === 'object' ? { tag: String(said.found.tag || '').slice(0, 200), text: String(said.found.text || '').slice(0, 100),
        alike: Number(said.found.alike) || 0 } : null;
      noteOn(found);
    }
  });

  // ---------------------------------------------------------------- the panel at the side

  function setSide(on) {
    side = on;
    ui.side.hidden = !on;
    ui.panel.setAttribute('aria-pressed', String(on));
    if (on) {
      if (!live && firstId()) { use(firstId()); }
      drawSide();
      // The board whose settings are open is seen beside them.
      if (live) { fitBoard(live, true); }
    } else if (!moved) { fitAll(true); }
  }

  function drawSide() {
    // A slider that is being moved is not made anew under the hand.
    if (!ui || ui.side.contains(document.activeElement) && ui.side.dataset.board === live && ui.side.dataset.stamp === sideStamp()) { return; }
    const data = boardOf(live);
    ui.side.dataset.board = live;
    ui.side.dataset.stamp = sideStamp();
    const head = el('header');
    head.append(el('b', '', data ? data.called : 'Settings'), press('mk-ic', 'close', 'Close the panel', () => setSide(false)));
    const parts = [head];
    if (!data) {
      parts.push(el('p', '', 'Press a board to see its settings.'));
      ui.side.replaceChildren(...parts);
      return;
    }
    const name = el('input', 'mk-text');
    name.type = 'text';
    name.value = data.title;
    name.setAttribute('aria-label', 'Name of the board');
    name.addEventListener('change', () => { if (name.value.trim()) { change({ op: 'title', board: data.id, title: name.value.trim() }).then(load); } });
    parts.push(name);
    const one = boards.get(data.id);
    if (one && one.faults.length) {
      const fault = el('div', 'mk-fault', 'Something went wrong in this page: ' + one.faults[0]);
      parts.push(fault, push('pen', 'Ask to have it mended', () => write(data.id, null, 'something goes wrong in this page (' + one.faults[0] + '). Please look at it and mend it.')));
    }
    const tweaks = data.tweaks || [];
    if (tweaks.length) {
      parts.push(el('h3', '', 'Look'));
      const alike = design.boards.filter(each => each.section === data.section && each !== data && (each.tweaks || []).some(tweak => tweaks.some(mine => mine.name === tweak.name)));
      const all = () => (together && alike.length ? [data].concat(alike) : [data]);
      tweaks.forEach(tweak => parts.push(fieldOf(data, tweak, all)));
      if (alike.length) {
        const line = el('div', 'mk-field');
        const words = data.section ? 'Change the whole group' : 'Change all of these boards';
        line.append(el('span', '', words), flip(together, words, on => { together = on; }));
        parts.push(line);
      }
    }
    parts.push(el('h3', '', 'Board'), el('p', '', data.width + ' × ' + data.height + ' pixels'));
    if (data.before) { parts.push(push('back', 'Swap with the version before', () => change({ op: 'swap', board: data.id }).then(load))); }
    parts.push(push('copy', 'Make a copy', () => change({ op: 'copy', board: data.id }).then(load)),
      push('bin', 'Take off the canvas', () => {
        const from = design.slug;
        change({ op: 'remove', board: data.id }).then(answer => {
          if (answer.ok) { say(data.called + ' is off the canvas', 'Undo', () => change({ op: 'restore', design: from, board: data.id }).then(load)); }
          load();
        });
      }));
    ui.side.replaceChildren(...parts);
  }
  function sideStamp() { const data = boardOf(live); return data ? JSON.stringify([data.stamp, data.title, data.before, data.width, data.height, data.tweaks]) : ''; }
  let together = false;

  function push(icon, words, done) {
    const button = press('mk-do', icon, '', done);
    button.appendChild(el('span', '', words));
    return button;
  }
  function flip(on, words, done) {
    const button = press('mk-flip', '', words, () => {
      const now = button.getAttribute('aria-checked') !== 'true';
      button.setAttribute('aria-checked', String(now));
      done(now);
    });
    button.setAttribute('role', 'switch');
    button.setAttribute('aria-checked', String(on));
    return button;
  }

  // One setting: the page follows while it is moved, and it is kept a moment after the last move.
  function fieldOf(data, tweak, all) {
    const line = el('div', 'mk-field');
    const values = data.values || (data.values = {});
    const now = () => (tweak.name in values ? values[tweak.name] : tweak.value);
    const name = el('span', '', tweak.label);
    const undo = press('mk-ic mk-undo', 'back', 'Put back what the design had', () => { set(tweak.value); line.replaceWith(fieldOf(data, tweak, all)); });
    name.appendChild(undo);
    line.appendChild(name);
    const mark = () => line.classList.toggle('set', now() !== tweak.value);
    let clock = 0;
    const set = value => {
      const which = all();
      which.forEach(each => {
        const own = (each.tweaks || []).find(one => one.name === tweak.name);
        if (!own) { return; }
        (each.values || (each.values = {}))[tweak.name] = value;
        const held = boards.get(each.id);
        if (held) { tell(held.frame, { what: 'values', values: { [tweak.name]: value + (own.kind === 'range' ? own.unit || '' : '') } }); }
      });
      mark();
      clearTimeout(clock);
      const from = design.slug;
      clock = setTimeout(() => change({ op: 'set', design: from, boards: which.map(one => one.id), name: tweak.name, value }), 350);
    };
    if (tweak.kind === 'range') {
      const said = el('output');
      const slider = el('input');
      slider.type = 'range';
      slider.setAttribute('aria-label', tweak.label);
      slider.min = tweak.min; slider.max = tweak.max;
      slider.step = tweak.step || (tweak.max - tweak.min <= 2 ? 0.01 : 1);
      slider.value = now();
      const tellIt = () => { said.textContent = slider.value + (tweak.unit || ''); };
      slider.addEventListener('input', () => { tellIt(); set(slider.value); });
      tellIt();
      line.append(said, slider);
    } else if (tweak.kind === 'color') {
      const well = el('input');
      well.type = 'color';
      well.setAttribute('aria-label', tweak.label);
      const long = now().replace(/^#(.)(.)(.)$/, '#$1$1$2$2$3$3');
      well.value = /^#[0-9a-f]{6}/i.test(long) ? long.slice(0, 7) : '#000000';
      well.addEventListener('input', () => set(well.value));
      line.appendChild(well);
    } else if (tweak.kind === 'switch') {
      line.appendChild(flip(now() === 'on', tweak.label, on => set(on ? 'on' : 'off')));
    } else if (tweak.kind === 'choice') {
      line.classList.add('wide');
      if ((tweak.options || []).join('').length <= 26) {
        const ways = el('span', 'mk-ways');
        tweak.options.forEach(option => {
          const button = press('', '', '', () => {
            ways.querySelectorAll('button').forEach(each => each.setAttribute('aria-pressed', String(each === button)));
            set(option);
          });
          button.textContent = option;
          button.setAttribute('aria-pressed', String(option === now()));
          ways.appendChild(button);
        });
        const holder = el('div');
        holder.appendChild(ways);
        line.appendChild(holder);
      } else {
        const list = el('select');
        list.setAttribute('aria-label', tweak.label);
        tweak.options.forEach(option => { const one = el('option', '', option); one.value = option; list.appendChild(one); });
        list.value = now();
        list.addEventListener('change', () => set(list.value));
        line.appendChild(list);
      }
    } else {
      line.classList.add('wide');
      const field = el('input');
      field.type = 'text';
      field.setAttribute('aria-label', tweak.label);
      field.value = now();
      field.addEventListener('input', () => set(field.value));
      line.appendChild(field);
    }
    mark();
    return line;
  }

  // ---------------------------------------------------------------- menus and messages

  function menu(anchor, items) {
    shutMenu();
    const box = el('div', 'mk-menu');
    box.setAttribute('role', 'menu');
    items.forEach(item => {
      if (!item) { box.appendChild(el('hr')); return; }
      const button = press(item.on ? 'on' : '', item.icon || '', '', () => { shutMenu(); item.done(); });
      button.setAttribute('role', 'menuitem');
      button.appendChild(el('span', '', item.words));
      if (item.more) { button.appendChild(el('i', '', item.more)); }
      box.appendChild(button);
    });
    document.body.appendChild(box);
    const at = anchor.getBoundingClientRect();
    box.style.left = clamp(at.left, 8, Math.max(8, innerWidth - box.offsetWidth - 8)) + 'px';
    box.style.top = (at.bottom + 4 + box.offsetHeight > innerHeight - 8 ? Math.max(8, at.top - 4 - box.offsetHeight) : at.bottom + 4) + 'px';
    const list = Array.from(box.querySelectorAll('button'));
    box.addEventListener('keydown', event => {
      const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
      if (step) { event.preventDefault(); list[(list.indexOf(document.activeElement) + step + list.length) % list.length].focus(); }
      if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); shutMenu(); anchor.focus(); }
    });
    const away = event => { if (!box.contains(event.target)) { shutMenu(); } };
    // The press that opened the menu is still under way.
    setTimeout(() => { if (box.isConnected) { addEventListener('pointerdown', away, true); addEventListener('blur', shutMenu); } });
    box.stop = () => { removeEventListener('pointerdown', away, true); removeEventListener('blur', shutMenu); };
    if (list[0]) { list[0].focus({ preventScroll: true }); }
    openMenu = box;
  }
  let openMenu = null;
  function shutMenu() { if (openMenu) { openMenu.stop(); openMenu.remove(); openMenu = null; } }

  function designMenu(anchor) {
    const items = designs.map(one => ({ words: one.name, more: one.boards.length + (one.boards.length === 1 ? ' board' : ' boards'), on: design && one.slug === design.slug,
      done: () => { chosen.set(chat, one.slug); away = answerKey(); go(one); } }));
    items.push(null, { icon: 'pen', words: 'Rename', done: rename });
    if (design.boards.some(one => typeof one.x === 'number')) {
      items.push({ icon: 'tidy', words: 'Put the boards back in their places', done: () => { moved = false; change({ op: 'tidy' }).then(load); } });
    }
    menu(anchor, items);
  }
  function rename() {
    const field = el('input', 'mk-text');
    field.type = 'text';
    field.value = design.name;
    field.style.width = '220px';
    field.setAttribute('aria-label', 'Name of the design');
    let over = false;
    const end = keep => {
      if (over) { return; }
      over = true;
      const words = field.value.trim();
      field.replaceWith(ui ? ui.pick : '');
      if (keep && words && words !== design.name) { change({ op: 'name', name: words }).then(load); }
    };
    field.addEventListener('keydown', event => {
      if (event.key !== 'Enter' && event.key !== 'Escape') { return; }
      event.preventDefault();
      event.stopPropagation();
      end(event.key === 'Enter');
    });
    field.addEventListener('blur', () => end(true));
    ui.pick.replaceWith(field);
    field.focus();
    field.select();
  }

  function saveMenu(anchor, id) {
    menu(anchor, [
      { words: 'Save as a web page', more: '.html', done: () => save(id, 'html') },
      { words: 'Save as a picture', more: '.png', done: () => save(id, 'png') }
    ]);
  }
  function save(id, kind) {
    if (kind === 'png') { say('Drawing the picture …', '', null, 60000); }
    const from = design.slug;
    if (native) {
      native('save_mockup', { chat, design: from, board: id, kind }).then(answer => say(answer.ok ? 'Saved in Downloads as ' + answer.name : answer.status), problem => say(String(problem)));
      return;
    }
    fetch('/api/mockup_file?chat=' + encodeURIComponent(chat) + '&design=' + encodeURIComponent(from) + '&board=' + encodeURIComponent(id) + '&kind=' + kind, { cache: 'no-store' })
      .then(answer => answer.ok ? answer.blob() : answer.json().then(told => { throw new Error(told.status); }))
      .then(blob => {
        const data = boardOf(id);
        const link = el('a');
        link.href = URL.createObjectURL(blob);
        link.download = (data ? data.called : id).replace(/[\\/:*?"<>|]/g, '-') + '.' + kind;
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(() => URL.revokeObjectURL(link.href), 60000);
        say('Saved ' + link.download);
      })
      .catch(problem => say(problem.message || 'It could not be saved'));
  }

  let quiet = 0;
  function say(words, act, done, long) {
    if (!ui) { return; }
    clearTimeout(quiet);
    ui.said.replaceChildren(el('span', '', words));
    if (act) {
      const button = press('', '', '', () => { ui.said.hidden = true; done(); });
      button.textContent = act;
      ui.said.appendChild(button);
    }
    ui.said.hidden = false;
    quiet = setTimeout(() => { if (ui) { ui.said.hidden = true; } }, long || (act ? 9000 : 3600));
  }

  // ---------------------------------------------------------------- one board alone, over the whole window

  let showing = null;
  const WIDTHS = [['As designed', 0], ['Phone', 390], ['Tablet', 820], ['Computer', 1280], ['Fill', -1]];
  function show(id) {
    const data = boardOf(id);
    if (!data || !data.stamp) { return; }
    if (!showing) {
      const box = el('div', 'mk-show');
      box.setAttribute('role', 'dialog');
      box.setAttribute('aria-modal', 'true');
      box.setAttribute('aria-label', 'Presentation');
      const head = el('header');
      const name = el('b');
      const many = el('span', 'mk-many');
      const ways = el('div', 'mk-ways');
      WIDTHS.forEach(([words, wide]) => {
        const button = press('', '', '', () => { showing.wide = wide; seat(); });
        button.textContent = words;
        button.dataset.wide = wide;
        ways.appendChild(button);
      });
      const end = el('div', 'mk-end');
      end.append(press('mk-ic', 'again', 'Start this board again', () => show(showing.id)), press('mk-ic', 'close', 'Close', unshow));
      head.append(name, press('mk-ic', 'left', 'The board before', () => turnTo(-1)), many, press('mk-ic', 'right', 'The next board', () => turnTo(1)), ways, end);
      const floor = el('div', 'mk-floor');
      box.append(head, floor);
      box.tabIndex = -1;
      document.body.appendChild(box);
      showing = { box, name, many, ways, floor, frame: null, id: '', wide: 0, was: document.activeElement, watch: new ResizeObserver(() => requestAnimationFrame(seat)) };
      showing.watch.observe(floor);
      document.addEventListener('keydown', showKeys, true);
      box.focus();
    }
    showing.id = data.id;
    showing.name.textContent = data.called;
    showing.many.textContent = (finished().indexOf(data) + 1) + ' / ' + finished().length;
    const mine = showing;
    ask('mockup', design.slug + '/' + data.id).then(answer => {
      if (showing !== mine || mine.id !== data.id) { return; }
      if (mine.frame) { mine.frame.remove(); mine.frame = null; }
      if (!answer.ok) { mine.name.textContent = answer.status; return; }
      mine.frame = frameOf(answer.page);
      mine.floor.appendChild(mine.frame);
      seat();
    });
  }
  // The size of the page: that of the board, smaller where it does not fit. A long page keeps its width and is scrolled.
  function seat() {
    if (!showing) { return; }
    const data = boardOf(showing.id), frame = showing.frame;
    showing.ways.querySelectorAll('button').forEach(one => one.setAttribute('aria-pressed', String(Number(one.dataset.wide) === showing.wide)));
    if (!data || !frame) { return; }
    const W = showing.floor.clientWidth, H = showing.floor.clientHeight;
    const wide = showing.wide === 0 ? data.width : showing.wide < 0 ? W : showing.wide;
    let z = Math.min(1, W / wide), high = H / z;
    if (showing.wide === 0 && data.height <= 1200) { z = Math.min(1, W / wide, H / data.height); high = data.height; }
    else if (showing.wide === 390) { high = Math.min(high, 844); }
    frame.style.width = wide + 'px';
    frame.style.height = high + 'px';
    frame.style.transform = `translate(${Math.max(0, (W - wide * z) / 2)}px,${Math.max(0, (H - high * z) / 2)}px) scale(${z})`;
  }
  function turnTo(step) {
    const all = finished(), at = all.findIndex(one => one.id === showing.id), many = all.length;
    if (many) { show(all[(at + step + many) % many].id); }
  }
  function showKeys(event) {
    if (event.key === 'Escape') { unshow(); }
    else if (event.key === 'ArrowRight' || event.key === 'PageDown') { turnTo(1); }
    else if (event.key === 'ArrowLeft' || event.key === 'PageUp') { turnTo(-1); }
    else { return; }
    event.preventDefault();
    event.stopPropagation();
  }
  function unshow() {
    if (!showing) { return; }
    const was = showing.was;
    showing.watch.disconnect();
    showing.box.remove();
    showing = null;
    document.removeEventListener('keydown', showKeys, true);
    if (was && was.isConnected) { was.focus({ preventScroll: true }); }
  }

  // ---------------------------------------------------------------- the model at work

  // The answer that is being written: the message it answers.
  function answerKey() {
    const all = (latest && latest.messages) || [];
    for (let n = all.length - 1; n >= 0; n--) { if (all[n].role === 'You') { return chat + '/' + (all[n].id || n); } }
    return chat;
  }
  // The parts of a call, as the program lays out what has come of it: a line for each, and the page last.
  function partsOf(command) {
    const text = String(command || '');
    const at = /(^|\n)html: ?/.exec(text);
    const head = at ? text.slice(0, at.index) : text;
    const value = key => { const found = new RegExp('(?:^|\\n)' + key + ': (.*)').exec(head); return found ? found[1].trim() : ''; };
    // A page written before its size says itself when it is meant for a phone.
    const meant = at && !value('width') && /<meta[^>]*viewport[^>]*width=(\d{3,4})\b/i.exec(text);
    return { design: value('design'), id: value('id').replace(/\.html$/i, ''), title: value('title'), section: value('section'), at: value('at'), width: Number(value('width')) || (meant ? Number(meant[1]) : 0),
      height: Number(value('height')) || 0, html: at ? text.slice(at.index + at[0].length) : null, whole: !!at };
  }

  let sent = 0, sending = 0;
  function follow(state) {
    const calls = (state.live_tools || []).filter(one => one.name === BOARD);
    const call = state.generating ? calls.filter(one => !one.done).pop() || calls[calls.length - 1] : null;
    const parts = call && partsOf(call.command);
    if (!call && draft) { draft = null; draw(); }
    if (!call && drafts.size && !busy()) { load().then(() => { if (ui && !moved) { fitAll(true); } }); }
    // Which board it is stands before the page of it, and until that comes there is nothing to draw.
    if (!parts || !parts.whole || !parts.id || away === answerKey()) { return; }
    const key = parts.id.toLowerCase();
    if (!drafts.has(key)) {
      // Another design is begun: what is written for the one before is in its files.
      if (Array.from(drafts.values()).some(one => one.head.design !== parts.design)) { noDrafts(); }
      drafts.set(key, { head: {}, page: '' });
      chosen.delete(chat);
    }
    draft = drafts.get(key);
    const head = { design: parts.design || undefined, id: parts.id, title: parts.title || undefined, section: parts.section || undefined, at: parts.at || undefined,
      width: parts.width || undefined, height: parts.height || undefined };
    const anew = JSON.stringify(head) !== JSON.stringify(draft.head);
    draft.head = head;
    draft.page = parts.html;
    // Where it stands and how large it is, the program says.
    if (anew) { load(); } else { draw(); }
    paint();
  }
  // Put the frame for a page that is being written on its board.
  function begin(one) {
    const mine = draftOver(one.id);
    if (!mine || mine.frame) { return; }
    if (live === one.id) { leave(); }
    one.stamp = one.asked = '';
    one.faults = [];
    swap(one, frameOf(DRAFT));
    mine.frame = one.frame;
    mine.styles = new Map();
    one.frame.addEventListener('load', () => { if (draft === mine) { paint(true); } });
  }
  // Whether a board is still being written, or waits for its call to run.
  function busy() {
    if (!latest || !latest.generating) { return false; }
    return (latest.live_tools || []).some(one => one.name === BOARD)
      || (latest.messages || []).some(one => one.tool_name === BOARD && /^running \.\.\.$/i.test(one.tool || ''));
  }
  // Send what has come to the frame, a few times a second.
  function paint(now) {
    if (!draft || !draft.frame) { return; }
    clearTimeout(sending);
    const wait = now ? 0 : Math.max(0, 260 - (Date.now() - sent));
    sending = setTimeout(() => {
      if (!draft || !draft.frame) { return; }
      sent = Date.now();
      tell(draft.frame, styled(draft.page.replace(/^\s*```\w*\n/, '')));
    }, wait);
  }
  // A style the boards share is a file of the design, which the frame cannot read. It is put into the page here.
  function styled(page) {
    const mine = draft;
    return page.replace(/<link\b[^>]*?href=["']?([\w-]+\.css)["']?[^>]*>/gi, (whole, name) => {
      if (!mine.styles.has(name)) {
        mine.styles.set(name, '');
        if (design) {
          ask('read', design.path + '/' + name).then(answer => {
            if (answer.ok && draft === mine) { mine.styles.set(name, String(answer.text || '')); paint(true); }
          });
        }
      }
      return '<style>' + mine.styles.get(name).replace(/<\//g, '<\\/') + '</style>';
    });
  }
  let doneKey = '';
  addEventListener('autumn-agentic-state', event => {
    const state = event.detail;
    if (!state || typeof state !== 'object') { return; }
    latest = state;
    const now = (state.chat || {}).id || '';
    if (now !== chat) {
      keepView();
      chat = now;
      doneKey = '';
      designs = [];
      unshow();
      if (ui) { go(null); noDrafts(); load(); }
    }
    const messages = state.messages || [];
    const made = messages.filter(one => TOOLS.includes(one.tool_name));
    const finished = made.filter(one => !/^running \.\.\.$/i.test(one.tool || ''));
    const writing = state.generating && ((state.live_tools || []).some(one => one.name === BOARD) || made.length > finished.length);
    // The tab opens once for an answer, when the first board of it is written, and not on a small screen, where it would lie
    // over the chat.
    if (writing && opened !== answerKey()) {
      opened = answerKey();
      if (!matchMedia('(max-width: 760px)').matches) { open('', true); }
    }
    if (!ui) { return; }
    const last = finished[finished.length - 1];
    const key = [finished.length, last ? last.id : '', !!state.generating].join('/');
    if (key !== doneKey) {
      const first = !doneKey;
      doneKey = key;
      if (!first) { chosen.delete(chat); load(); }
    }
    follow(state);
  });

  window.autumnMockups = {
    open,
    /// Whether these messages worked on a design, for the button at the end of an answer.
    made: (messages, from, to) => messages.slice(from, to).some(one => TOOLS.includes(one.tool_name) && !one.failed
      || (one.work || []).some(each => TOOLS.includes(each.tool) && !each.failed)),
    button: () => {
      const button = press('mk-open', 'palette', '', () => open());
      button.appendChild(el('span', '', 'Open the canvas'));
      return button;
    }
  };
})();
