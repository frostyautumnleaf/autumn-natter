// The heading over the chat: the message of the user whose answer is being read, the steps to the one before it
// and the one after, a strip with a bar for each message, and a list of all of them to search. Both pages load it.
// It is a row of its own above the chat, so nothing of the chat is under it. It calls the page's own `el`, `cur`,
// `chatting`, `make`, `mark`, `gotoPlace` and `overlayOpen`, which are there by the time the first chat is drawn.
(function () {
  'use strict';

  var MOST_BARS = 120;   // more messages than this share a bar with their neighbours
  var parts = null;      // what the heading is made of, once it is made
  var turns = [];        // one for each message of the user: what it says, and what came after it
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
      .replace(/[#*_`>~]/g, '')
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

  // The messages of the user, each with the answers up to the next one. The runs of tools and the notes of the
  // program are no answers; a note that reports a fault says that the answer failed.
  function readTurns(s) {
    var out = [], one = null;
    ((s && s.messages) || []).forEach(function (m) {
      if (m.role === 'You') {
        var files = fileWords(m.attachments);
        one = { id: m.id, body: m.body, said: '', files: files, when: m.when || '', day: dayOf(m.when_secs),
          answers: [], failed: false,
          names: (m.attachments || []).map(function (file) { return file.name || ''; }).join(' ') };
        out.push(one);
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

  function setUp() {
    if (parts) { return true; }
    var box = document.getElementById('msghead');
    if (!box) { return false; }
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
      + '@media (max-width: 620px) { .mh-when { display: none; } .mh-count { min-width: 52px; } }';
    document.head.appendChild(style);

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
    p.row.append(p.now, p.up, p.count, p.down);
    // The strip is for the pointer: the two steps and the list do the same with the keys.
    p.strip.setAttribute('aria-hidden', 'true');
    p.edge.appendChild(p.strip);
    p.text.id = 'msgFind';
    p.text.type = 'text';
    p.text.placeholder = 'Search your messages and the answers';
    p.text.spellcheck = false;
    p.text.autocomplete = 'off';
    p.text.setAttribute('role', 'combobox');
    p.text.setAttribute('aria-label', p.text.placeholder);
    p.text.setAttribute('aria-expanded', 'true');
    p.text.setAttribute('aria-controls', 'msgRows');
    p.hits.setAttribute('role', 'status');
    p.rows.id = 'msgRows';
    p.rows.setAttribute('role', 'listbox');
    p.rows.setAttribute('aria-label', 'Your messages');
    p.find.append(p.text, p.hits);
    p.list.append(p.find, p.rows);
    box.append(p.row, p.edge, p.card, p.list);
    parts = p;

    p.now.addEventListener('click', function () { if (p.list.classList.contains('hidden')) { open(); } else { shut(); } });
    p.strip.addEventListener('pointermove', function (event) {
      if (event.pointerType !== 'touch') { showCard(under(event)); }
    });
    p.strip.addEventListener('pointerleave', hideCard);
    p.strip.addEventListener('click', function (event) { hideCard(); go(under(event)); });
    p.text.addEventListener('input', function () { drawList(false); });
    p.text.addEventListener('keydown', listKey);
    p.rows.addEventListener('click', function (event) {
      var row = event.target.closest('.mh-one');
      if (row) { shut(); go(find(row.dataset.id)); }
    });
    document.addEventListener('pointerdown', function (event) {
      if (!p.list.contains(event.target) && !p.now.contains(event.target)) { shut(); }
    }, true);
    // Escape closes the list and nothing else: the composer would stop an answer with it.
    window.addEventListener('keydown', function (event) {
      if (event.key === 'Escape' && !p.list.classList.contains('hidden')) {
        event.preventDefault();
        event.stopPropagation();
        shut();
        p.now.focus();
      }
      if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey
          && (event.key === 'ArrowUp' || event.key === 'ArrowDown')
          && !box.classList.contains('hidden') && box.offsetParent && !overlayOpen()) {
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
    var bars = parts.strip.children;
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
    node.classList.remove('mh-lit');
    void node.offsetWidth;
    node.classList.add('mh-lit');
    setTimeout(function () { node.classList.remove('mh-lit'); }, 950);
    see();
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
    var share = Math.ceil(turns.length / MOST_BARS);
    var bad = [];
    turns.forEach(function (one, n) { if (one.failed) { bad[Math.floor(n / share)] = true; } });
    var many = Math.ceil(turns.length / share);
    var made = many + '|' + Object.keys(bad).join();
    if (made === barsMark) { return; }
    barsMark = made;
    var all = document.createDocumentFragment();
    for (var i = 0; i < many; i++) { all.appendChild(make('i', bad[i] ? 'bad' : '')); }
    parts.strip.replaceChildren(all);
    parts.strip.classList.toggle('many', many > 60);
  }

  function under(event) {
    var box = parts.strip.getBoundingClientRect();
    var n = Math.floor((event.clientX - box.left) / box.width * turns.length);
    return Math.max(0, Math.min(turns.length - 1, n));
  }

  function showCard(n) {
    var one = turns[n];
    if (!one || !parts.list.classList.contains('hidden')) { return; }
    var card = parts.card;
    var bars = parts.strip.children;
    var bar = Math.floor(n / Math.ceil(turns.length / MOST_BARS));
    for (var i = 0; i < bars.length; i++) { bars[i].classList.toggle('at', i === bar); }
    if (card.dataset.id !== one.id || card.classList.contains('hidden')) {
      card.dataset.id = one.id;
      var name = make('b'), when = make('small'), said = make('span');
      name.textContent = title(one);
      when.textContent = [whenOf(one), 'message ' + (n + 1) + ' of ' + turns.length, one.files ? 'with ' + one.files : ''].filter(Boolean).join(', ');
      said.textContent = one.failed ? 'This answer failed.' : answer(one).slice(0, 400);
      card.replaceChildren(name, when, said);
      card.classList.remove('hidden');
    }
    var all = parts.box.getBoundingClientRect();
    var strip = parts.strip.getBoundingClientRect();
    var middle = strip.left - all.left + (n + 0.5) / turns.length * strip.width;
    card.style.left = Math.max(6, Math.min(all.width - card.offsetWidth - 6, middle - card.offsetWidth / 2)) + 'px';
  }

  function hideCard() {
    parts.card.classList.add('hidden');
    parts.strip.querySelectorAll('.at').forEach(function (bar) { bar.classList.remove('at'); });
  }

  // ---------------------------------------------------------------- the list

  function open() {
    hideCard();
    parts.text.value = '';
    parts.list.classList.remove('hidden');
    parts.now.setAttribute('aria-expanded', 'true');
    drawList(false);
    var row = parts.rows.querySelector('.mh-one.now');
    if (row) { parts.rows.scrollTop = row.offsetTop - parts.rows.clientHeight / 2; }
    // On a touch screen the keyboard would cover the list, so it waits to be asked for.
    if (!window.matchMedia('(pointer: coarse)').matches) { parts.text.focus(); }
  }

  function shut() {
    if (!parts || parts.list.classList.contains('hidden')) { return; }
    var had = parts.list.contains(document.activeElement);
    parts.list.classList.add('hidden');
    parts.now.setAttribute('aria-expanded', 'false');
    parts.rows.replaceChildren();
    rows = []; on = -1; listMark = '';
    if (had) { parts.now.focus({ preventScroll: true }); }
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

  // What the list was made of: it is made again when a message or an answer has come.
  function listOf() { return turns.map(function (one) { return one.id + (one.failed ? '!' : '') + one.answers.length; }).join('|'); }

  function drawList(keep) {
    listMark = listOf();
    var words = parts.text.value.toLowerCase().split(/\s+/).filter(Boolean);
    var was = keep ? parts.rows.scrollTop : 0;
    var kept = keep && rows[on] ? rows[on].dataset.id : '';
    var made = document.createDocumentFragment();
    var day = null;
    rows = []; on = -1;
    parts.text.removeAttribute('aria-activedescendant');
    turns.forEach(function (one, n) {
      var said = '';
      if (words.length) {
        var asked = (title(one) + ' ' + one.names).toLowerCase();
        var missing = words.filter(function (word) { return asked.indexOf(word) < 0; });
        if (missing.length || !words.some(function (word) { return title(one).toLowerCase().indexOf(word) >= 0; })) {
          var all = brief(one.answers.join('\n'));
          var low = all.toLowerCase();
          if (missing.some(function (word) { return low.indexOf(word) < 0; })) { return; }
          if (missing.length) { said = all; }
        }
      }
      if (one.day !== day) {
        day = one.day;
        if (day) { var head = make('div', 'mh-day'); head.textContent = day; head.setAttribute('role', 'presentation'); made.appendChild(head); }
      }
      var row = make('div', 'mh-one' + (n === here ? ' now' : '') + (one.failed ? ' bad' : ''));
      row.id = 'msgRow' + n;
      row.dataset.id = one.id;
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', 'false');
      var name = make('b'), when = make('small'), line = make('span');
      lit(name, title(one), words, true);
      when.textContent = one.when;
      if (said) { lit(line, said, words, true); } else {
        line.textContent = [one.files && title(one).indexOf('With ') ? 'With ' + one.files : '', one.failed ? 'This answer failed.' : answer(one).slice(0, 200)].filter(Boolean).join('. ');
      }
      row.append(name, when, line);
      made.appendChild(row);
      if (one.id === kept) { on = rows.length; row.classList.add('on'); }
      rows.push(row);
    });
    if (!rows.length) {
      var none = make('div', 'mh-none');
      none.textContent = 'No message matches \u201c' + parts.text.value.trim() + '\u201d.';
      made.appendChild(none);
    }
    parts.rows.replaceChildren(made);
    parts.rows.scrollTop = was;
    put(parts.hits, words.length ? rows.length + ' of ' + turns.length : '');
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
      if (row) { var id = row.dataset.id; shut(); go(find(id)); }
    }
  }

  // ---------------------------------------------------------------- drawn with the chat

  function draw(s) {
    if (!setUp()) { return; }
    var now = (s && s.chat && s.chat.id) || '';
    if (now !== chat) { chat = now; held = null; shut(); hideCard(); }
    turns = chatting.userline === false ? [] : readTurns(s);
    // One message needs no way to it.
    var shown = turns.length > 1;
    if (!shown) { shut(); hideCard(); }
    if (parts.box.classList.contains('hidden') === shown) {
      parts.box.classList.toggle('hidden', !shown);
      // The chat has just become shorter or taller: one that is followed stays at its end.
      if (stick) { el.thread.scrollTop = el.thread.scrollHeight; }
    }
    if (!shown) { return; }
    if (held && s.generating && stick) { held = null; }
    drawStrip();
    if (!parts.list.classList.contains('hidden') && listOf() !== listMark) { drawList(true); }
    see();
  }

  window.autumnHeading = { draw: draw, go: function (id) { go(find(id)); }, step: step, reading: function () { return here; } };
})();
