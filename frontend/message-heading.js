// The heading over the chat: the message of the user whose answer is being read, the steps to the one before it
// and the one after, a strip with a bar for each message, and a list of all of them to search. The summaries the
// chat was shortened to are in it too: a tall mark in the strip where each one stands, a button that lists them, and
// their words in the search. The row of a summary in the chat, which opens to all of its text, is made here as well.
// Both pages load it. The heading is a row of its own above the chat, so nothing of the chat is under it. It calls
// the page's own `el`, `cur`, `chatting`, `make`, `mark`, `blocks`, `blockNode`, `commas`, `post`, `gotoPlace` and
// `overlayOpen`, which are there by the time the first chat is drawn.
(function () {
  'use strict';

  var FOLDED = 'M2.5 3.5h11M4.5 7h7M6 10.5h4M7.3 13.5h1.4';
  var MOST_BARS = 120;   // more messages than this share a bar with their neighbours
  var parts = null;      // what the heading is made of, once it is made
  var turns = [];        // one for each message of the user: what it says, and what came after it
  var sums = [];         // one for each summary: what it says, and how many messages came before it
  var order = [];        // both of them, in the order of the chat
  var named = true;      // whether the messages are shown, or only the summaries
  var opened = {};       // the summaries that are open in the chat
  var kind = 'all';      // what the list holds: all of it, or the summaries
  var opener = null;     // the button the list was opened with
  var bars = [];         // the bars of the strip, and the marks of the summaries between them
  var cuts = [];
  var chat = null;       // the chat that is shown
  var barsMark = '';     // what the strip was made of last
  var listMark = '';     // what the list was made of last
  var rows = [];         // the rows of the list that show, and the one the arrow keys are on
  var on = -1;
  var held = null;       // the message the user went to, until they scroll away from it
  var heldAt = 0;        // when they went there, and where the chat came to stand
  var heldTop = 0;
  var here = -1;         // the message being read
  var asked = 0;

  // The text of a message on one line, with the marks of its writing gone.
  function brief(text) {
    return String(text || '')
      .replace(/```[\s\S]*?(```|$)/g, ' ')
      .replace(/\n\s*[-+]\s+/g, ' ')
      .replace(/[#*`>~]/g, '')
      // Around a word they are marks, inside of one (run_terminal) they are a part of its name.
      .replace(/(^|[^A-Za-z0-9_])_+|_+(?![A-Za-z0-9_])/g, '$1')
      .replace(/\s+/g, ' ')
      .trim();
  }

  // What was attached to a message, in a few words.
  function fileWords(files) {
    var pictures = 0, films = 0;
    (files || []).forEach(function (one) { if (one.image) { pictures++; } else if (one.video) { films++; } });
    var rest = (files || []).length - pictures - films;
    var said = [];
    if (pictures) { said.push(pictures + (pictures === 1 ? ' picture' : ' pictures')); }
    if (films) { said.push(films + (films === 1 ? ' video' : ' videos')); }
    if (rest) { said.push(rest + (rest === 1 ? ' file' : ' files')); }
    return said.join(' and ');
  }

  // Naming a day is slow, and a long chat asks for the same few again and again while an answer arrives.
  var days = {};
  function dayOf(secs) {
    if (!secs) { return ''; }
    var day = new Date(secs * 1000);
    var today = new Date();
    var key = day.toDateString() + '|' + today.toDateString();
    if (!days[key]) { days[key] = nameOf(day, today); }
    return days[key];
  }

  function nameOf(day, today) {
    var start = function (d) { return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(); };
    var ago = Math.round((start(today) - start(day)) / 86400000);
    if (ago === 0) { return 'Today'; }
    if (ago === 1) { return 'Yesterday'; }
    var how = { weekday: 'long', day: 'numeric', month: 'long' };
    if (day.getFullYear() !== today.getFullYear()) { how.year = 'numeric'; }
    return day.toLocaleDateString(undefined, how);
  }

  // The messages of the user, each with the answers up to the next one, and the summaries among them. The runs of
  // tools and the notes of the program are no answers; a note that reports a fault says that the answer failed. A
  // summary may stand in the middle of an answer, so it is told by the messages that came before it.
  function readChat(s) {
    var out = { turns: [], sums: [], order: [] }, one = null, before = 0;
    var known = {};
    ((s && s.handoffs) || []).forEach(function (cut) { known[cut.id] = cut; });
    // A message that was just sent counts at once, and not only when the program has it in the chat.
    var all = (s && s.messages) || [];
    if (window.autumnSend) { all = window.autumnSend.items(s, all); }
    all.forEach(function (m) {
      if (m.role === 'You') {
        var files = fileWords(m.attachments);
        one = { id: m.id, body: m.body, said: '', files: files, when: m.when || '', day: dayOf(m.when_secs),
          answers: [], failed: false,
          names: (m.attachments || []).map(function (file) { return file.name || ''; }).join(' ') };
        out.order.push(one);
        out.turns.push(one);
      } else if (m.role === 'Summary' && known[m.id]) {
        var cut = known[m.id];
        var sum = { id: m.id, sum: true, number: cut.number, state: cut.state, short: !!cut.short, why: cut.why || '',
          body: m.body || '', before: cut.before || 0, after: cut.after || 0, when: m.when || '', day: dayOf(m.when_secs),
          at: out.turns.length, covers: coverOf(before, out.turns.length) };
        before = out.turns.length;
        out.order.push(sum);
        out.sums.push(sum);
      } else if (one && m.role === 'Assistant' && String(m.body || '').trim()) {
        one.answers.push(m.body);
        one.failed = false;
      } else if (one && m.role === 'Note' && m.failed) {
        one.failed = true;
      }
    });
    if (one && s.live) { one.answers.push(s.live); }
    return out;
  }

  function coverOf(before, at) {
    if (!at) { return ''; }
    if (at <= before) { return 'message ' + at + ', continued'; }
    return at === before + 1 ? 'message ' + at : 'messages ' + (before + 1) + ' to ' + at;
  }

  function sumName(one) {
    if (one.state === 'owed') { return 'Summary ' + one.number + ' was not written'; }
    if (one.state === 'writing') { return 'Writing summary ' + one.number; }
    return (one.short ? 'Short summary ' : 'Summary ') + one.number;
  }
  function sumTitle(one) { return sumName(one) + (one.state === 'done' && one.covers ? ': ' + one.covers : ''); }
  function sumSize(one) { return one.before ? commas(one.before) + (one.state === 'done' ? ' to ' + commas(one.after) : '') + ' tokens' : ''; }
  function sumWords(one) {
    if (one.state === 'owed') { return one.why || 'The summary was never written.'; }
    if (one.state === 'writing') { return 'The model is writing it now.'; }
    if (!one.said) { one.said = brief(one.body); }
    return one.said;
  }

  // The words are made ready only when they are shown: a long chat is drawn many times while an answer arrives.
  function title(one) {
    if (!one.said) { one.said = brief(String(one.body || '').slice(0, 4000)) || (one.files ? 'With ' + one.files : 'No words were written there.'); }
    return one.said;
  }
  function answer(one) {
    return one.answers.length ? brief(one.answers[one.answers.length - 1].slice(0, 4000)) : '';
  }
  function whenOf(one) { return [one.day, one.when].filter(Boolean).join(' '); }

  function button(path, words, does) {
    var node = make('button', 'mh-step');
    node.type = 'button';
    node.title = words;
    node.setAttribute('aria-label', words);
    node.appendChild(mark(path));
    node.addEventListener('click', does);
    return node;
  }

  // A quill whose feather is an autumn leaf, writing a line. It stands wherever a summary is being written.
  function quill(cls) {
    var node = make('span', 'mh-quill ' + (cls || ''));
    node.setAttribute('aria-hidden', 'true');
    node.innerHTML = '<svg viewBox="0 0 36 24"><path class="ink" pathLength="1" d="M2.5 21.2q1.3-2.6 2.6 0t2.6 0 2.6 0 2.6 0 2.6 0 2.6 0"/>'
      + '<g class="hand"><g class="nib"><g transform="rotate(36)">'
      + '<path class="leaf" d="M0-5.6C-1.6-5.7-2.9-6.4-3.2-7.6L-5.6-8 -4.3-10.1 -6.4-12.4 -3.9-13.3 -4.5-16.3 -2-15.9 0-20.6 2-15.9 4.5-16.3 3.9-13.3 6.4-12.4 4.3-10.1 5.6-8 3.2-7.6C2.9-6.4 1.6-5.7 0-5.6Z"/>'
      + '<path class="vein" d="M0-5.6V-16.8M0-8.2L-3.4-10.2M0-8.2L3.4-10.2M0-11.4L-2.9-13.6M0-11.4L2.9-13.6"/>'
      + '<path class="stem" d="M0 0V-6"/></g></g></g></svg>';
    return node;
  }

  // The style is there from the start, for the rows of the summaries are drawn before the heading.
  (function () {
    var style = document.createElement('style');
    style.textContent = '.msghead { position: relative; z-index: 12; flex: 0 0 auto; background: var(--side-bg);'
      + ' border-bottom: 1px solid var(--side-line, var(--line)); font-family: var(--ui); line-height: 1.45; }'
      + 'body.home .msghead, .msghead.hidden { display: none; }'
      + '.mh-in { max-width: calc(var(--colw, var(--col)) - 2 * var(--chat-inset)); margin: 0 auto; }'
      + '.mh-row { display: flex; align-items: center; gap: 2px; padding-top: 4px; }'
      + '.mh-now { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 9px; height: 32px; margin-left: -9px;'
      + ' padding: 0 9px; border: 0; border-radius: var(--r-s); background: none; color: var(--text); text-align: left; cursor: pointer; }'
      + '.mh-now:hover, .mh-now[aria-expanded="true"], .mh-step:hover { background: var(--hover); }'
      + '.mh-now .svg, .mh-step .svg { flex: 0 0 auto; width: 14px; height: 14px; stroke: currentColor; }'
      + '.mh-now .svg { color: var(--dim); }'
      + '.mh-said { flex: 0 1 auto; min-width: 0; font-size: 13px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }'
      + '.mh-when { flex: 0 0 auto; font-size: 12px; color: var(--faint); font-variant-numeric: tabular-nums; }'
      + '.mh-step { flex: 0 0 auto; display: inline-flex; align-items: center; justify-content: center; width: 32px; height: 32px;'
      + ' padding: 0; border: 0; border-radius: var(--r-s); background: none; color: var(--dim); cursor: pointer; }'
      + '.mh-step:hover { color: var(--text); }'
      + '.mh-now:focus-visible, .mh-step:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }'
      + '.mh-count { flex: 0 0 auto; min-width: 62px; text-align: center; font-size: 12px; color: var(--dim); font-variant-numeric: tabular-nums; }'
      + '.mh-strip { position: relative; display: flex; align-items: center; gap: 2px; height: 14px; cursor: pointer; }'
      + '.mh-strip.many { gap: 1px; }'
      + '.mh-strip i { flex: 1 1 0; min-width: 1px; height: 3px; border-radius: 2px; background: var(--line-strong); }'
      + '.mh-strip i.past { background: var(--faint); }'
      + '.mh-strip i.bad { background: var(--ink-fail); }'
      + '.mh-strip i.now { height: 7px; background: var(--accent); }'
      + '.mh-strip i.at { height: 7px; background: var(--text); }'
      + '.mh-strip u { flex: 0 0 auto; display: grid; place-items: center; width: 7px; height: 14px; }'
      + '.mh-strip u::before { content: ""; width: 3px; height: 13px; border-radius: 2px; background: var(--text-2, var(--text)); }'
      + '.mh-strip u.at::before { background: var(--accent); }'
      + '.mh-strip u.owed::before { background: var(--ink-fail); }'
      + '.mh-strip u.writing::before { background: var(--accent); }'
      + '.mh-chip { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 6px; height: 26px; margin-right: 4px; padding: 0 10px;'
      + ' border: 1px solid var(--line-strong); border-radius: 999px; background: none; color: var(--dim); font-size: 12px; white-space: nowrap; cursor: pointer; }'
      + '.mh-chip:hover, .mh-chip[aria-expanded="true"] { background: var(--hover); color: var(--text); }'
      + '.mh-chip:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }'
      + '.mh-chip .svg { flex: 0 0 auto; width: 13px; height: 13px; stroke: currentColor; }'
      + '.mh-chip .long { margin-left: -2px; }'
      + '.mh-chip.owed { color: var(--ink-fail); border-color: var(--ink-fail); }'
      + '.mh-quill { display: inline-block; flex: 0 0 auto; width: 27px; height: 18px; }'
      + '.mh-quill svg { display: block; width: 100%; height: 100%; overflow: visible; fill: none; stroke-linecap: round; stroke-linejoin: round; }'
      + '.mh-quill .ink { stroke: currentColor; stroke-width: 1.5; stroke-dasharray: 1 1; animation: mh-ink 2.2s linear infinite; }'
      + '.mh-quill .hand { transform: translate(18px, 21px); animation: mh-hand 2.2s linear infinite; }'
      + '.mh-quill .nib { animation: mh-nib 260ms ease-in-out infinite alternate; }'
      // The colours of an autumn leaf in every theme, as the leaf of the program has them.
      + '.mh-quill .leaf { fill: #e8711c; stroke: #c04f0c; stroke-width: .7; }'
      + '.mh-quill .vein { stroke: #8f3606; stroke-width: .8; }'
      + '.mh-quill .stem { stroke: #a8480f; stroke-width: 1.7; }'
      + '.mh-quill.big { width: 60px; height: 40px; }'
      + '.sumwait { display: flex; justify-content: center; margin: -14px 0 14px; color: var(--dim); }'
      + 'body.flat .sumwait { justify-content: flex-start; }'
      + '@keyframes mh-hand { 0% { transform: translate(2.5px, 21px); } 78% { transform: translate(18px, 21px); } 86% { transform: translate(17px, 17.5px); } 96% { transform: translate(4px, 18px); } 100% { transform: translate(2.5px, 21px); } }'
      + '@keyframes mh-nib { from { transform: rotate(-5deg); } to { transform: rotate(6deg) translateY(-.8px); } }'
      + '@keyframes mh-ink { 0% { stroke-dashoffset: 1; opacity: 1; } 78% { stroke-dashoffset: 0; opacity: 1; } 96% { stroke-dashoffset: 0; opacity: 0; } 100% { stroke-dashoffset: 1; opacity: 0; } }'
      + '@media (prefers-reduced-motion: reduce) { .mh-quill * { animation: none !important; } }'
      + '.msghead.bare .mh-now, .msghead.bare .mh-step, .msghead.bare .mh-count, .msghead.bare .mh-strip, .msghead.bare .seg { display: none; }'
      + '.msghead.bare .mh-row { justify-content: flex-end; padding: 4px 0; }'
      + '.mh-find .seg { flex: 0 0 auto; }'
      + '.mh-find .seg button { padding: 3px 10px; font-size: 12px; }'
      + '.mh-one.sum { margin: 4px 0; border: 1px solid var(--line); background: var(--surface-2); }'
      + '.mh-one.sum:hover, .mh-one.sum.on { background: var(--hover); }'
      + '.mh-one.sum b { font-weight: 650; }'
      + '.mh-one.sum b .svg { width: 13px; height: 13px; margin-right: 7px; vertical-align: -2px; stroke: currentColor; color: var(--dim); }'
      + '.mh-quill.row { width: 21px; height: 14px; margin-right: 7px; vertical-align: -2px; }'
      + '.mh-one.sum.owed b, .mh-one.sum.owed span { color: var(--ink-fail); }'
      // The row of a summary in the chat. The page gives it the wave at its sides.
      + '.sumhead button.slabel { display: inline-flex; align-items: center; gap: 7px; margin: 0; padding: 4px 10px; border: 0; border-radius: 999px; background: none; cursor: pointer; }'
      + '.sumhead button.slabel:hover, .sumhead button.slabel[aria-expanded="true"] { background: var(--hover); color: var(--text); }'
      + '.sumhead button.slabel:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }'
      + '.sumhead .slabel small { font-size: inherit; font-weight: 500; letter-spacing: 0; text-transform: none; font-variant-numeric: tabular-nums; }'
      + '.sumhead .turner { display: inline-flex; transition: transform 140ms; }'
      + '.sumhead .turner .svg { width: 12px; height: 12px; stroke: currentColor; }'
      + '.sumhead .slabel[aria-expanded="true"] .turner { transform: rotate(180deg); }'
      + '.sumhead + .sumline { margin-top: -16px; }'
      + '.sumline { margin: 0 4px 14px; text-align: center; font-size: 12px; line-height: 1.5; color: var(--faint); }'
      + '.sumline.owed { color: var(--ink-fail); overflow-wrap: anywhere; }'
      // The report of a server may be a long one, so it scrolls in a space of its own.
      + '.sumline .told { max-height: 96px; overflow-y: auto; white-space: pre-line; }'
      + '.sumline button { display: block; margin: 8px auto 0; padding: 5px 12px; border: 1px solid var(--line-strong); border-radius: var(--r-s); background: var(--surface); color: var(--text); font: 12.5px/1.5 var(--ui); cursor: pointer; }'
      + '.sumline button:hover { background: var(--hover); }'
      + 'body.flat .sumline { text-align: left; margin-left: 0; }'
      + 'body.flat .sumline button { margin-left: 0; }'
      + 'body.flat .sumhead button.slabel { margin-left: -10px; }'
      + '.sumpaper { margin: -8px 0 18px; padding: 12px 18px 14px; border: 1px solid var(--line-strong); border-radius: var(--r-m); background: var(--surface); font-size: 13.5px; line-height: 1.6; overflow-wrap: anywhere; }'
      + '.sumpaper .h { font-size: 13.5px; }'
      + '.sumpaper > small { display: block; margin-bottom: 8px; font-size: 12px; color: var(--faint); }'
      // In a theme of greys the accent is a grey among greys, so there the bar is told by the colour of the text.
      + 'body.silver .mh-strip i.now, body.corporate .mh-strip i.now { background: var(--text); }'
      + '.mh-card, .mh-list { background: var(--surface); border: 1px solid var(--line-strong); box-shadow: var(--shadow-2); }'
      + '.mh-card { position: absolute; top: calc(100% - 2px); z-index: 2; width: 290px; max-width: calc(100% - 12px); padding: 9px 12px;'
      + ' border-radius: 10px; pointer-events: none; }'
      + '.mh-card b, .mh-card span { display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }'
      + '.mh-card b { -webkit-line-clamp: 2; font-size: 12.5px; font-weight: 600; color: var(--text); }'
      + '.mh-card small { display: block; margin: 2px 0 4px; font-size: 11.5px; color: var(--faint); }'
      + '.mh-card span { -webkit-line-clamp: 3; font-size: 12px; color: var(--dim); }'
      + '.mh-list { position: absolute; left: 0; right: 0; top: 40px; z-index: 3; display: flex; flex-direction: column;'
      + ' width: min(calc(var(--colw, var(--col)) - 2 * var(--chat-inset)), calc(100% - 20px)); margin: 0 auto; max-height: min(460px, 62vh);'
      + ' border-radius: var(--r-m); overflow: hidden; }'
      + '.mh-find { flex: 0 0 auto; display: flex; align-items: center; gap: 9px; padding: 9px 10px; border-bottom: 1px solid var(--line); }'
      + '.mh-find .txt { flex: 1 1 auto; min-width: 0; height: 32px; padding: 0 10px; border: 1px solid var(--line-strong); border-radius: var(--r-s);'
      + ' background: var(--surface-2); color: var(--text); font: 13px/1.4 var(--ui); outline: none; }'
      + '.mh-find .txt::placeholder { color: var(--faint); }'
      + '.mh-find .txt:focus { border-color: var(--accent); }'
      // There the bar over the chat and the chat are one panel, and the heading is a part of it.
      + 'body.look-panels .msghead { background: none; }'
      + '.mh-hits { flex: 0 0 auto; font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }'
      + '.mh-rows { flex: 1 1 auto; min-height: 0; overflow: auto; overscroll-behavior: contain; padding: 0 6px 6px; scrollbar-width: thin; }'
      + '.mh-day { position: sticky; top: 0; z-index: 1; padding: 7px 8px 4px; font-size: 11.5px; font-weight: 600; color: var(--faint); background: var(--surface); }'
      + '.mh-one { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0 10px; padding: 6px 8px; border-radius: var(--r-s); cursor: pointer; }'
      + '.mh-one.now { background: var(--accent-soft); }'
      + '.mh-one:hover, .mh-one.on { background: var(--hover); }'
      + '.mh-one b, .mh-one span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }'
      + '.mh-one b { font-size: 13px; font-weight: 500; color: var(--text); }'
      + '.mh-one.now b { font-weight: 650; }'
      + '.mh-one small { font-size: 11.5px; color: var(--faint); font-variant-numeric: tabular-nums; }'
      + '.mh-one span { grid-column: 1 / -1; font-size: 12px; color: var(--dim); }'
      + '.mh-one.bad span { color: var(--ink-fail); }'
      + '.mh-one mark { background: var(--accent-line); color: inherit; border-radius: 2px; }'
      + '.mh-none { padding: 18px 8px; font-size: 12.5px; color: var(--dim); }'
      + '.turn.mh-lit { animation: mh-lit 900ms ease-out; border-radius: var(--r-m); }'
      + '@keyframes mh-lit { from { background: var(--accent-soft); } to { background: transparent; } }'
      + '@media (prefers-reduced-motion: reduce) { .turn.mh-lit { animation: none; } }'
      + '@media (max-width: 860px) { .mh-in { padding: 0 16px; } }'
      + '@media (max-width: 620px) { .mh-when { display: none; } .mh-count { min-width: 52px; } .mh-chip .long, .sumhead .slabel small { display: none; } .mh-hits { display: none; } }';
    document.head.appendChild(style);
  })();

  function setUp() {
    if (parts) { return true; }
    var box = document.getElementById('msghead');
    if (!box) { return false; }

    var p = { box: box, row: make('div', 'mh-in mh-row'), now: make('button', 'mh-now'), said: make('span', 'mh-said'),
      when: make('span', 'mh-when'), count: make('span', 'mh-count'), edge: make('div', 'mh-in'), strip: make('div', 'mh-strip'),
      card: make('div', 'mh-card hidden'), list: make('div', 'mh-list hidden'), find: make('div', 'mh-find'),
      text: make('input', 'txt'), hits: make('span', 'mh-hits'), rows: make('div', 'mh-rows') };
    p.now.type = 'button';
    p.now.title = 'All your messages';
    p.now.setAttribute('aria-haspopup', 'listbox');
    p.now.setAttribute('aria-expanded', 'false');
    p.now.append(mark('M2.5 4h11M2.5 8h11M2.5 12h7'), p.said, p.when);
    p.up = button('M4 10 8 6 12 10', 'Your message before this one (Alt+Up)', function () { step(-1); });
    p.down = button('M4 6 8 10 12 6', 'Your next message (Alt+Down)', function () { step(1); });
    p.chip = make('button', 'mh-chip hidden');
    p.chip.type = 'button';
    p.chip.setAttribute('aria-haspopup', 'listbox');
    p.chip.setAttribute('aria-expanded', 'false');
    p.chipSaid = make('span');
    p.chipLong = make('span', 'long');
    p.quill = quill();
    p.fold = mark(FOLDED);
    p.chip.append(p.fold, p.quill, p.chipSaid, p.chipLong);
    p.row.append(p.now, p.chip, p.up, p.count, p.down);
    // The strip is for the pointer: the two steps and the list do the same with the keys.
    p.strip.setAttribute('aria-hidden', 'true');
    p.edge.appendChild(p.strip);
    p.text.id = 'msgFind';
    p.text.type = 'text';
    p.text.spellcheck = false;
    p.text.autocomplete = 'off';
    p.text.setAttribute('role', 'combobox');
    p.text.setAttribute('aria-expanded', 'true');
    p.text.setAttribute('aria-controls', 'msgRows');
    p.hits.setAttribute('role', 'status');
    p.rows.id = 'msgRows';
    p.rows.setAttribute('role', 'listbox');
    p.seg = make('div', 'seg');
    p.seg.setAttribute('role', 'group');
    p.seg.setAttribute('aria-label', 'What to list');
    [['all', 'All'], ['sum', 'Summaries']].forEach(function (one) {
      var pick = make('button');
      pick.type = 'button';
      pick.textContent = one[1];
      pick.dataset.kind = one[0];
      pick.addEventListener('click', function () { setKind(one[0]); drawList(false); toPlace(); p.text.focus(); });
      p.seg.appendChild(pick);
    });
    p.find.append(p.text, p.hits, p.seg);
    p.list.append(p.find, p.rows);
    box.append(p.row, p.edge, p.card, p.list);
    parts = p;

    p.now.addEventListener('click', function () { toggle('all', p.now); });
    p.chip.addEventListener('click', function () {
      // One that was not written is waited for, so the button goes to it: the way to write it again is there.
      var last = sums[sums.length - 1];
      if (last && last.state !== 'done') { shut(); goSum(last.id, false); } else { toggle('sum', p.chip); }
    });
    p.strip.addEventListener('pointermove', function (event) {
      if (event.pointerType !== 'touch') { showCard(under(event)); }
    });
    p.strip.addEventListener('pointerleave', hideCard);
    p.strip.addEventListener('click', function (event) { var one = under(event); hideCard(); pick(one); });
    p.text.addEventListener('input', function () { drawList(false); });
    p.text.addEventListener('keydown', listKey);
    p.rows.addEventListener('click', function (event) {
      var row = event.target.closest('.mh-one');
      if (row) { shut(); pickRow(row); }
    });
    document.addEventListener('pointerdown', function (event) {
      if (!p.list.contains(event.target) && !p.now.contains(event.target) && !p.chip.contains(event.target)) { shut(); }
    }, true);
    // Escape closes the list and nothing else: the composer would stop an answer with it.
    window.addEventListener('keydown', function (event) {
      if (event.key === 'Escape' && !p.list.classList.contains('hidden')) {
        event.preventDefault();
        event.stopPropagation();
        shut();
        if (opener) { opener.focus(); }
      }
      if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey
          && (event.key === 'ArrowUp' || event.key === 'ArrowDown')
          && named && !box.classList.contains('hidden') && box.offsetParent && !overlayOpen()) {
        event.preventDefault();
        event.stopPropagation();
        shut();
        step(event.key === 'ArrowUp' ? -1 : 1);
      }
    }, true);
    el.thread.addEventListener('scroll', function () {
      // The going itself scrolls too, so only a scroll after it has come to rest lets the message go.
      if (held) {
        if (Date.now() - heldAt < 700) { heldTop = el.thread.scrollTop; }
        else if (Math.abs(el.thread.scrollTop - heldTop) > 40) { held = null; }
      }
      soon();
    }, { passive: true });
    ['wheel', 'touchmove', 'pointerdown'].forEach(function (name) {
      el.thread.addEventListener(name, function () { held = null; }, { passive: true });
    });
    if (window.ResizeObserver) { new ResizeObserver(soon).observe(el.thread); }
    return true;
  }

  function pick(one) {
    if (!one) { return; }
    if (one.sum) { goSum(one.id, true); } else { go(find(one.id)); }
  }
  function pickRow(row) { if (row.dataset.sum) { goSum(row.dataset.id, true); } else { go(find(row.dataset.id)); } }

  function find(id) {
    for (var n = 0; n < turns.length; n++) { if (turns[n].id === id) { return n; } }
    return -1;
  }

  // ---------------------------------------------------------------- where the user is

  function soon() {
    if (asked) { return; }
    asked = requestAnimationFrame(function () { asked = 0; see(); });
  }

  function places() {
    var out = {};
    el.col.querySelectorAll('.turn[data-mid]').forEach(function (node) { out[node.dataset.mid] = node; });
    return out;
  }

  // The message being read: the last one that begins over the upper third of the chat. At the very end it is the
  // newest, however short its answer is. One the user went to holds until they scroll, for near the end of the chat
  // it cannot come up to the top.
  function reading() {
    if (!turns.length) { return -1; }
    if (held) {
      var kept = find(held);
      if (kept >= 0) { return kept; }
      held = null;
    }
    var box = el.thread;
    if (box.scrollHeight - box.scrollTop - box.clientHeight < 4) { return turns.length - 1; }
    var line = box.getBoundingClientRect().top + box.clientHeight / 3;
    var at = places();
    var low = 0, high = turns.length - 1, best = 0;
    while (low <= high) {
      var mid = (low + high) >> 1;
      var node = at[turns[mid].id];
      // One that is not drawn yet is after everything that is.
      if (node && node.getBoundingClientRect().top <= line) { best = mid; low = mid + 1; } else { high = mid - 1; }
    }
    return best;
  }

  function put(node, words) { if (node.textContent !== words) { node.textContent = words; } }

  function see() {
    if (!parts || parts.box.classList.contains('hidden') || !turns.length) { return; }
    var n = reading();
    var one = turns[n];
    here = n;
    put(parts.said, title(one));
    put(parts.when, whenOf(one));
    put(parts.count, (n + 1) + ' of ' + turns.length);
    var share = Math.ceil(turns.length / MOST_BARS);
    for (var i = 0; i < bars.length; i++) {
      var place = Math.floor(n / share);
      bars[i].classList.toggle('now', i === place);
      bars[i].classList.toggle('past', i < place);
    }
    parts.rows.querySelectorAll('.mh-one').forEach(function (row) { row.classList.toggle('now', row.dataset.id === one.id); });
  }

  function go(n) {
    var one = turns[n];
    if (!one) { return; }
    var node = places()[one.id];
    if (!node) { return; }
    held = one.id;
    heldAt = Date.now();
    gotoPlace(node);
    heldTop = el.thread.scrollTop;
    light(node);
    see();
  }

  function light(node) {
    node.classList.remove('mh-lit');
    void node.offsetWidth;
    node.classList.add('mh-lit');
    setTimeout(function () { node.classList.remove('mh-lit'); }, 950);
  }

  // To a summary in the chat, opened when it is there to be read.
  function goSum(id, toRead) {
    var node = places()[id];
    if (!node) { return; }
    held = null;
    var head = node.querySelector('button.slabel');
    if (toRead && head && head.getAttribute('aria-expanded') !== 'true') { head.click(); }
    gotoPlace(node);
    light(node);
    soon();
  }

  // Up goes first to the start of the message whose answer is being read, and from there to the one before.
  function step(way) {
    if (!turns.length) { return; }
    var n = reading();
    if (way < 0 && !held) {
      var node = places()[turns[n].id];
      if (node && node.getBoundingClientRect().top < el.thread.getBoundingClientRect().top - 60) { go(n); return; }
    }
    go(Math.max(0, Math.min(turns.length - 1, n + way)));
  }

  // ---------------------------------------------------------------- the strip

  function drawStrip() {
    var share = Math.ceil(turns.length / MOST_BARS) || 1;
    var bad = [];
    turns.forEach(function (one, n) { if (one.failed) { bad[Math.floor(n / share)] = true; } });
    var many = Math.ceil(turns.length / share);
    // Summaries that come to stand at one place of the strip share a mark, which is of the newest of them.
    var at = [];
    sums.forEach(function (one) { at[one.at ? Math.floor((one.at - 1) / share) + 1 : 0] = one; });
    var made = many + '|' + Object.keys(bad).join() + '|' + Object.keys(at).map(function (n) { return n + at[n].id + at[n].state; }).join();
    if (made === barsMark) { return; }
    barsMark = made;
    var all = document.createDocumentFragment();
    bars = []; cuts = [];
    for (var i = 0; i <= many; i++) {
      if (at[i]) {
        var cut = make('u', at[i].state === 'done' ? '' : at[i].state);
        cut.dataset.id = at[i].id;
        cuts.push(cut);
        all.appendChild(cut);
      }
      if (i < many) { bars.push(all.appendChild(make('i', bad[i] ? 'bad' : ''))); }
    }
    parts.strip.replaceChildren(all);
    parts.strip.classList.toggle('many', many > 60);
  }

  // What is under the pointer: a summary when it is on a mark, else the message of the nearest bar.
  function under(event) {
    var cut = event.target.closest('u');
    if (cut) { return sums.find(function (one) { return one.id === cut.dataset.id; }); }
    var share = Math.ceil(turns.length / MOST_BARS) || 1;
    for (var i = 0; i < bars.length; i++) {
      var box = bars[i].getBoundingClientRect();
      if (event.clientX <= box.right + 1 || i === bars.length - 1) {
        var part = Math.max(0, Math.min(0.999, (event.clientX - box.left) / (box.width || 1)));
        return turns[Math.min(turns.length - 1, i * share + Math.floor(part * share))];
      }
    }
    return null;
  }

  function showCard(one) {
    if (!one || !parts.list.classList.contains('hidden')) { return; }
    var card = parts.card;
    var n = one.sum ? -1 : find(one.id);
    var share = Math.ceil(turns.length / MOST_BARS) || 1;
    var mine = one.sum ? cuts.find(function (cut) { return cut.dataset.id === one.id; }) : bars[Math.floor(n / share)];
    if (!mine) { return; }
    bars.concat(cuts).forEach(function (bar) { bar.classList.toggle('at', bar === mine); });
    if (card.dataset.id !== one.id || card.classList.contains('hidden')) {
      card.dataset.id = one.id;
      var name = make('b'), when = make('small'), said = make('span');
      name.textContent = one.sum ? sumTitle(one) : title(one);
      when.textContent = (one.sum ? [whenOf(one), sumSize(one)]
        : [whenOf(one), 'message ' + (n + 1) + ' of ' + turns.length, one.files ? 'with ' + one.files : '']).filter(Boolean).join(', ');
      said.textContent = one.sum ? sumWords(one).slice(0, 400) : one.failed ? 'This answer failed.' : answer(one).slice(0, 400);
      card.replaceChildren(name, when, said);
      card.classList.remove('hidden');
    }
    var all = parts.box.getBoundingClientRect();
    var box = mine.getBoundingClientRect();
    var middle = box.left - all.left + box.width / 2;
    card.style.left = Math.max(6, Math.min(all.width - card.offsetWidth - 6, middle - card.offsetWidth / 2)) + 'px';
  }

  function hideCard() {
    parts.card.classList.add('hidden');
    parts.strip.querySelectorAll('.at').forEach(function (bar) { bar.classList.remove('at'); });
  }

  // ---------------------------------------------------------------- the list

  function setKind(word) {
    kind = !named || !turns.length ? 'sum' : sums.length ? word : 'all';
    parts.seg.classList.toggle('hidden', !sums.length || !named);
    parts.seg.querySelectorAll('button').forEach(function (one) {
      one.classList.toggle('on', one.dataset.kind === kind);
      one.setAttribute('aria-pressed', String(one.dataset.kind === kind));
    });
    var words = kind === 'sum' ? 'Search the summaries' : sums.length ? 'Search messages, answers and summaries' : 'Search your messages and the answers';
    parts.text.placeholder = words;
    parts.text.setAttribute('aria-label', words);
    parts.rows.setAttribute('aria-label', kind === 'sum' ? 'Summaries' : 'Your messages');
  }

  function toggle(word, by) {
    if (parts.list.classList.contains('hidden')) { open(word, by); return; }
    if (opener === by) { shut(); return; }
    open(word, by);
  }

  function open(word, by) {
    hideCard();
    opener = by;
    setKind(word);
    parts.text.value = '';
    parts.list.classList.remove('hidden');
    parts.now.setAttribute('aria-expanded', String(by === parts.now));
    parts.chip.setAttribute('aria-expanded', String(by === parts.chip));
    drawList(false);
    toPlace();
    // On a touch screen the keyboard would cover the list, so it waits to be asked for.
    if (!window.matchMedia('(pointer: coarse)').matches) { parts.text.focus(); }
  }

  // The list begins where the user reads; the summaries begin at the newest, which the model goes on from.
  function toPlace() {
    var row = parts.rows.querySelector('.mh-one.now');
    parts.rows.scrollTop = kind === 'sum' ? parts.rows.scrollHeight : row ? row.offsetTop - parts.rows.clientHeight / 2 : 0;
  }

  function shut() {
    if (!parts || parts.list.classList.contains('hidden')) { return; }
    var had = parts.list.contains(document.activeElement);
    parts.list.classList.add('hidden');
    parts.now.setAttribute('aria-expanded', 'false');
    parts.chip.setAttribute('aria-expanded', 'false');
    parts.rows.replaceChildren();
    rows = []; on = -1; listMark = '';
    if (had && opener) { opener.focus({ preventScroll: true }); }
  }

  // The words with what was looked for marked, from a little before it when it stands far in.
  function lit(node, text, words, cut) {
    var low = text.toLowerCase();
    var spots = [];
    words.forEach(function (word) { var at = low.indexOf(word); if (at >= 0) { spots.push([at, at + word.length]); } });
    spots.sort(function (a, b) { return a[0] - b[0]; });
    var from = 0;
    if (cut && spots.length && spots[0][0] > 30) {
      from = text.lastIndexOf(' ', spots[0][0] - 20) + 1;
      if (from > 0) { node.append('\u2026'); }
    }
    spots.forEach(function (spot) {
      if (spot[0] < from) { return; }
      var hit = document.createElement('mark');
      hit.textContent = text.slice(spot[0], spot[1]);
      node.append(text.slice(from, spot[0]), hit);
      from = spot[1];
    });
    node.append(text.slice(from, from + 300));
  }

  // What the list was made of: it is made again when a message, an answer or a summary has come.
  function listOf() {
    return order.map(function (one) { return one.id + (one.sum ? one.state : (one.failed ? '!' : '') + one.answers.length); }).join('|');
  }

  // Whether every word is in what a row shows or in the rest of it, and the rest when a word is only there.
  function match(words, shown, rest) {
    var low = shown.toLowerCase();
    var missing = words.filter(function (word) { return low.indexOf(word) < 0; });
    if (!missing.length) { return { said: '' }; }
    var all = rest();
    low = all.toLowerCase();
    return missing.some(function (word) { return low.indexOf(word) < 0; }) ? null : { said: all };
  }

  function drawList(keep) {
    listMark = listOf();
    var words = parts.text.value.toLowerCase().split(/\s+/).filter(Boolean);
    var was = keep ? parts.rows.scrollTop : 0;
    var kept = keep && rows[on] ? rows[on].dataset.id : '';
    var made = document.createDocumentFragment();
    var day = null, n = -1, of = 0;
    rows = []; on = -1;
    parts.text.removeAttribute('aria-activedescendant');
    order.forEach(function (one) {
      if (!one.sum) { n++; }
      if (one.sum ? !sums.length : kind === 'sum') { return; }
      of++;
      var found = { said: '' };
      if (words.length) {
        found = one.sum ? match(words, sumTitle(one), function () { return sumWords(one); })
          : match(words, title(one) + ' ' + one.names, function () { return brief(one.answers.join('\n')); });
        if (!found) { return; }
      }
      if (one.day !== day) {
        day = one.day;
        if (day) { var head = make('div', 'mh-day'); head.textContent = day; head.setAttribute('role', 'presentation'); made.appendChild(head); }
      }
      var row = make('div', 'mh-one');
      row.id = 'msgRow' + rows.length;
      row.dataset.id = one.id;
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', 'false');
      var name = make('b'), when = make('small'), line = make('span');
      if (one.sum) {
        row.classList.add('sum');
        if (one.state !== 'done') { row.classList.add(one.state); }
        row.dataset.sum = '1';
        name.appendChild(one.state === 'writing' ? quill('row') : mark(FOLDED));
        lit(name, sumTitle(one), words, false);
        when.textContent = [one.state === 'done' ? sumSize(one).replace(' tokens', '') : '', one.when].filter(Boolean).join(', ');
        lit(line, sumWords(one), words, true);
      } else {
        row.classList.toggle('now', n === here);
        row.classList.toggle('bad', one.failed);
        lit(name, title(one), words, true);
        when.textContent = one.when;
        if (found.said) { lit(line, found.said, words, true); } else {
          line.textContent = [one.files && title(one).indexOf('With ') ? 'With ' + one.files : '', one.failed ? 'This answer failed.' : answer(one).slice(0, 200)].filter(Boolean).join('. ');
        }
      }
      row.append(name, when, line);
      made.appendChild(row);
      if (one.id === kept) { on = rows.length; row.classList.add('on'); }
      rows.push(row);
    });
    if (!rows.length) {
      var none = make('div', 'mh-none');
      none.textContent = 'Nothing matches \u201c' + parts.text.value.trim() + '\u201d.';
      made.appendChild(none);
    }
    parts.rows.replaceChildren(made);
    parts.rows.scrollTop = was;
    put(parts.hits, words.length ? rows.length + ' of ' + of : '');
  }

  function listKey(event) {
    var way = { ArrowDown: 1, ArrowUp: -1, PageDown: 7, PageUp: -7 }[event.key];
    if (way && !event.altKey && rows.length) {
      event.preventDefault();
      if (on < 0) {
        // The keys begin at the message being read, when the list holds it.
        var now = rows.findIndex(function (row) { return row.classList.contains('now'); });
        on = now >= 0 ? now + way : way > 0 ? 0 : rows.length - 1;
      } else { on += way; }
      on = Math.max(0, Math.min(rows.length - 1, on));
      rows.forEach(function (row, n) { row.classList.toggle('on', n === on); row.setAttribute('aria-selected', String(n === on)); });
      rows[on].scrollIntoView({ block: 'nearest' });
      parts.text.setAttribute('aria-activedescendant', rows[on].id);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      event.stopPropagation();
      var row = rows[on] || (parts.text.value.trim() ? rows[0] : null);
      if (row) { shut(); pickRow(row); }
    }
  }

  // ---------------------------------------------------------------- a summary in the chat

  // The row of a summary, in the turn the page made for it. All of the text opens under it, and a summary that was
  // never written is asked for again here.
  function summary(turn, m, one) {
    var state = one ? one.state : 'done';
    var number = one ? one.number : 1;
    var all = (cur && cur.handoffs) || [];
    var newest = !!one && all.length > 0 && all[all.length - 1].id === one.id;
    var full = String(m.body || '').trim();
    var head = make('div', 'sumhead' + (state === 'done' ? '' : ' ' + state));
    var label = make(state === 'done' && full ? 'button' : 'span', 'slabel');
    label.append(sumName({ state: state, number: number, short: !!(one && one.short) }));
    head.appendChild(label);
    turn.appendChild(head);
    if (state === 'done' && one && one.before) {
      var size = make('small');
      size.textContent = commas(one.before) + ' to ' + commas(one.after || 0) + ' tokens';
      label.appendChild(size);
    }
    if (label.type === 'submit') {
      label.type = 'button';
      var arrow = make('span', 'turner');
      arrow.appendChild(mark('M4 6 8 10 12 6'));
      label.appendChild(arrow);
      var paper = null;
      var show = function (open) {
        label.setAttribute('aria-expanded', String(open));
        label.title = open ? 'Close the summary' : 'Read the summary';
        if (paper) { paper.remove(); paper = null; }
        if (!open) { return; }
        paper = make('div', 'sumpaper');
        var mine = readChat(cur).sums.find(function (sum) { return sum.id === m.id; });
        var meta = make('small');
        meta.textContent = [mine ? whenOf(mine) : m.when_full, mine && mine.covers ? 'covers ' + mine.covers : ''].filter(Boolean).join(', ');
        paper.appendChild(meta);
        blocks(full).forEach(function (block) { paper.appendChild(blockNode(block)); });
        turn.appendChild(paper);
      };
      label.addEventListener('click', function () {
        opened[m.id] = !opened[m.id];
        // The user is reading here, so an answer that arrives does not take the chat to its end.
        if (opened[m.id]) { stick = false; }
        show(opened[m.id]);
        soon();
      });
      show(!!opened[m.id]);
    }
    if (state === 'writing') {
      var wait = make('div', 'sumwait');
      wait.appendChild(quill('big'));
      turn.appendChild(wait);
    } else if (state === 'owed') {
      var why = make('div', 'sumline owed');
      var told = make('div', 'told');
      told.textContent = (one && one.why) || m.tool || 'The summary was never written.';
      why.appendChild(told);
      var again = make('button');
      again.type = 'button';
      again.textContent = 'Write the summary again';
      again.title = 'Ask the model to write this summary again, from the point where the chat was cut';
      again.addEventListener('click', function () { post('/api/handoff', {}); });
      why.appendChild(again);
      turn.appendChild(why);
    } else if (newest) {
      var from = make('div', 'sumline');
      from.textContent = 'The model goes on from this summary and what is below it.';
      head.after(from);
    }
  }

  // What the row of a summary is made of, for the page to know when to make it again.
  function summaryStamp(id) {
    var all = (cur && cur.handoffs) || [];
    for (var n = 0; n < all.length; n++) {
      if (all[n].id === id) { return [all[n].state, all[n].number, n === all.length - 1, all[n].after || 0].join(); }
    }
    return '';
  }

  // ---------------------------------------------------------------- drawn with the chat

  function drawChip() {
    var last = sums[sums.length - 1];
    parts.chip.classList.toggle('hidden', !last);
    if (!last) { return; }
    var state = last.state;
    parts.chip.classList.toggle('owed', state === 'owed');
    parts.quill.classList.toggle('hidden', state !== 'writing');
    parts.fold.classList.toggle('hidden', state === 'writing');
    put(parts.chipSaid, state === 'owed' ? 'Summary ' + last.number : state === 'writing' ? 'Writing' : String(sums.length));
    put(parts.chipLong, state === 'owed' ? 'failed' : state === 'writing' ? 'summary ' + last.number : sums.length === 1 ? 'summary' : 'summaries');
    parts.chip.title = state === 'owed' ? 'Go to it, to write it again' : state === 'writing' ? 'Go to it' : 'All the summaries of this chat';
    parts.chip.setAttribute('aria-label', state === 'done' ? sums.length + (sums.length === 1 ? ' summary' : ' summaries') : sumName(last));
  }

  function draw(s) {
    if (!setUp()) { return; }
    var now = (s && s.chat && s.chat.id) || '';
    if (now !== chat) { chat = now; held = null; opened = {}; shut(); hideCard(); }
    var read = readChat(s);
    turns = read.turns;
    sums = ((s && s.compaction) || {}).timeline === false ? [] : read.sums;
    order = read.order;
    named = chatting.userline !== false;
    // One message needs no way to it.
    var shown = (named && turns.length > 1) || sums.length > 0;
    if (!shown) { shut(); hideCard(); }
    parts.box.classList.toggle('bare', !named);
    if (parts.box.classList.contains('hidden') === shown) {
      parts.box.classList.toggle('hidden', !shown);
      // The chat has just become shorter or taller: one that is followed stays at its end.
      if (stick) { el.thread.scrollTop = el.thread.scrollHeight; }
    }
    if (!shown) { return; }
    if (held && s.generating && stick) { held = null; }
    drawStrip();
    drawChip();
    if (!parts.list.classList.contains('hidden') && listOf() !== listMark) { setKind(kind); drawList(true); }
    see();
  }

  window.autumnHeading = { draw: draw, go: function (id) { go(find(id)); }, step: step, summary: summary, summaryStamp: summaryStamp, goSummary: goSum, reading: function () { return here; } };
})();
