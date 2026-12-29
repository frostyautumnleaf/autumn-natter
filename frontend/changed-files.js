// The files an answer changed, as a branch at its end: the folders stand on the branch, and every
// file hangs from it by an autumn leaf. The bigger the leaf, the more lines changed; the redder, the
// more of them were taken out. A file opens in its place and shows its lines. The program counts the
// changes and gives them with the messages (`changes`); the lines are asked for when a file is opened.
// Beside every file, and beside all of them, stands the way to take the change back, and to bring it
// again: the program puts the files as they were (`/api/take_back`, src/undo.rs).
(function () {
  'use strict';
  var native = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;

  // The most that hang on the branch, and in one folder, before the rest waits behind a button.
  var ON_BRANCH = 14;
  var IN_FOLDER = 40;
  // A folder of no more files than this may stand open from the start.
  var OPEN_UP_TO = 8;

  var style = document.createElement('style');
  style.textContent = `
    .cf { --cf-1: #eeae3e; --cf-2: #e8711c; --cf-3: #b3301a; --cf-line: var(--line-strong); --cf-r: 12px;
      width: 100%; min-width: 0; font-size: 14px; line-height: 1.5; }
    body:not(.dark):not(.silver):not(.corporate):not(.neon):not(.flat) .cf { --cf-1: #d98c0f; --cf-2: #d95f0a; --cf-3: #a12410; }
    body.look-terminal .cf { --cf-r: 7px; }
    body.look-panels .cf { --cf-r: 10px; }
    body.look-ledger .cf { --cf-r: 0px; }
    .cf button { display: flex; align-items: center; gap: 10px; width: 100%; min-width: 0; min-height: 31px; margin: 0; padding: 0;
      border: 0; border-radius: 6px; background: none; box-shadow: none; color: var(--dim); font: inherit; text-align: left; cursor: pointer; }
    .cf button:focus-visible { outline: none; }
    .cf button:focus-visible > .cf-name, .cf .cf-more:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; border-radius: 3px; }
    .cf svg { flex: none; width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.6;
      stroke-linecap: round; stroke-linejoin: round; }
    .cf .cf-fold { width: 11px; height: 11px; transition: transform .16s; }
    .cf [aria-expanded="true"] > .cf-fold { transform: rotate(90deg); }
    .cf .cf-p { color: var(--hunk-add); }
    .cf .cf-m { color: var(--hunk-cut); }
    .cf .cf-p, .cf .cf-m { font-variant-numeric: tabular-nums; white-space: nowrap; }
    .cf-tag { flex: none; font-size: 12px; color: var(--faint); white-space: nowrap; }

    .cf .cf-top { width: fit-content; max-width: 100%; color: var(--text); }
    .cf .cf-top > svg { color: var(--dim); }
    .cf-top > .cf-name { color: var(--text); }
    .cf-tree { position: relative; padding-left: 27px; }
    .cf-one { position: relative; }
    /* The branch is drawn piece by piece, so it ends at the last thing that hangs on it. */
    .cf-one::after { content: ''; position: absolute; left: -20px; top: 0; width: 1px; height: 100%; background: var(--cf-line);
      transform-origin: top; }
    .cf-one:last-child::after { height: 15px; }
    .cf .cf-dir, .cf .cf-more { position: relative; font-size: 13px; }
    .cf .cf-more { width: fit-content; }
    .cf-one > .cf-dir::before, .cf-one > .cf-more::before { content: ''; position: absolute; left: -20px; top: 15px; width: 14px;
      height: 1px; background: var(--cf-line); }
    .cf-files { position: relative; padding-left: 22px; }
    .cf-files::before { content: ''; position: absolute; left: 3px; top: 0; width: 1px; height: calc(100% - 15px); background: var(--cf-line); }
    /* An open file is the last: the branch goes past its lines no further than its leaf. */
    .cf-files:has(> .cf-lines:last-child)::before { height: calc(100% - var(--cf-last, 0px) - 15px); }
    .cf .cf-file { position: relative; padding-left: 17px; }
    .cf-one > .cf-row > .cf-file { padding-left: 15px; }
    .cf-row { display: flex; align-items: center; gap: 6px; min-width: 0; }
    .cf .cf-row > .cf-file { flex: 1 1 auto; width: auto; }
    .cf .cf-undo { flex: none; justify-content: center; width: 28px; min-height: 28px; color: var(--dim); opacity: 0; }
    .cf .cf-undo svg { width: 14px; height: 14px; }
    .cf .cf-undo:hover { color: var(--text); background: var(--hover); }
    .cf .cf-row:hover > .cf-undo, .cf .cf-undo:focus-visible, .cf .cf-undo.on { opacity: 1; }
    .cf .cf-undo:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
    .cf .cf-undo[disabled] { visibility: hidden; }
    .cf .cf-dir { padding-right: 34px; }
    .cf .cf-all { flex: none; width: auto; min-height: 26px; padding: 0 9px; border-radius: 7px; font-size: 12.5px; color: var(--dim); gap: 6px; }
    .cf .cf-all svg { width: 13px; height: 13px; }
    .cf .cf-all:hover { background: var(--hover); color: var(--text); }
    .cf .cf-all:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
    .cf .cf-head { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; }
    .cf .cf-was .cf-name span:last-child, .cf .cf-was .cf-p, .cf .cf-was .cf-m { color: var(--faint); text-decoration: line-through; }
    .cf .cf-was .cf-leaf { opacity: .4; }
    .cf-ask { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; margin: 4px 0 8px; padding: 9px 12px; border: 1px solid var(--line);
      border-radius: var(--cf-r); background: var(--surface-2); color: var(--text-2); font-size: 13px; }
    .cf-ask > span { flex: 1 1 260px; min-width: 0; overflow-wrap: anywhere; }
    .cf .cf-ask button { width: auto; min-height: 28px; padding: 0 11px; border: 1px solid var(--line); border-radius: 7px; color: var(--text); font-size: 12.5px; }
    .cf .cf-ask button:hover { background: var(--hover); }
    .cf .cf-ask button:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
    @media (hover: none) { .cf .cf-undo { opacity: 1; } }
    .cf .cf-leaf { position: absolute; left: -19px; top: 1px; width: 28px; height: 28px; overflow: visible; transform-origin: 0 50%; }
    .cf-one > .cf-row > .cf-file .cf-leaf { left: -20px; }
    .cf .cf-leaf .blade { fill: currentColor; stroke: none; }
    .cf .cf-leaf .stalk { stroke: color-mix(in oklab, currentColor 62%, #3a1408); stroke-width: 7; }
    .cf .cf-leaf .rib { stroke: color-mix(in oklab, currentColor 45%, #3a1408); stroke-width: 3.6; opacity: .55; }
    .cf-name { display: flex; min-width: 0; color: var(--text-2); }
    .cf-name span { flex: none; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .cf-name .cf-in { flex: 0 1 auto; min-width: 0; color: var(--dim); }
    .cf-name:has(.cf-in) span:last-child { max-width: 100%; }
    .cf .cf-gone .cf-name span:last-child { text-decoration: line-through; color: var(--dim); }
    .cf-nums { flex: none; margin-left: auto; display: grid; grid-template-columns: minmax(48px, auto) minmax(40px, auto); gap: 4px;
      text-align: right; font-size: 13px; }
    .cf .cf-top .cf-nums { margin: 0; display: flex; gap: 10px; font-size: 14px; }
    .cf button:hover .cf-name, .cf button[aria-expanded="true"] .cf-name, .cf .cf-more:hover { color: var(--text); }

    .cf-lines { padding: 4px 0 10px 17px; }
    .cf-one > .cf-lines { padding-left: 15px; }
    .cf > .cf-lines { padding: 6px 0 0 27px; }
    .cf-diff { border: 1px solid var(--code-line); border-radius: var(--cf-r); background: var(--code-bg); overflow: hidden; }
    .cf-room { font: 12.5px/1.65 ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace;
      max-height: min(440px, 62vh); overflow: auto; padding: 7px 0; scrollbar-width: thin; }
    .cf-room > div { width: max-content; min-width: 100%; }
    .cf-ln { display: flex; padding-right: 14px; color: var(--text-2); }
    .cf-ln i { flex: none; width: 52px; padding-right: 12px; text-align: right; font-style: normal; color: var(--faint);
      -webkit-user-select: none; user-select: none; }
    .cf-ln u { flex: none; width: 16px; text-decoration: none; -webkit-user-select: none; user-select: none; }
    .cf-ln span { white-space: pre; tab-size: 4; }
    .cf-ln.add { background: color-mix(in srgb, var(--hunk-add) 13%, transparent); }
    .cf-ln.add u { color: var(--hunk-add); }
    .cf-ln.cut { background: color-mix(in srgb, var(--hunk-cut) 13%, transparent); }
    .cf-ln.cut u { color: var(--hunk-cut); }
    .cf-gap { padding: 5px 14px; color: var(--faint); font-size: 11.5px; }
    .cf-word { padding: 9px 14px; color: var(--dim); font-size: 13px; }

    /* The branch grows once, when the answer has just ended, and a leaf sways under the pointer. */
    .cf.new .cf-one::after { animation: cf-down .18s linear both; animation-delay: calc(var(--g) * 45ms); }
    .cf.new .cf-files::before { transform-origin: top; animation: cf-down .3s ease both; }
    .cf.new .cf-leaf { animation: cf-leaf .42s cubic-bezier(.2, .9, .3, 1.25) both; animation-delay: calc(160ms + var(--i) * 45ms); }
    .cf:not(.new) button:hover > .cf-leaf, .cf:not(.new) button:focus-visible > .cf-leaf { animation: cf-sway .9s ease-in-out; }
    @keyframes cf-down { from { transform: scaleY(0); } }
    @keyframes cf-leaf { from { transform: scale(0) rotate(-50deg); } }
    @keyframes cf-sway { 30% { transform: rotate(9deg); } 62% { transform: rotate(-6deg); } 84% { transform: rotate(2deg); } }
    @media (prefers-reduced-motion: reduce) {
      .cf *, .cf *::before, .cf *::after { animation: none !important; transition: none !important; }
    }
    @media (max-width: 560px) { .cf-nums { grid-template-columns: minmax(38px, auto) minmax(32px, auto); } }`;
  document.head.appendChild(style);

  var FILES = 'M5.2 4.4V2.4h5.2L13 5v6.4h-2.4M3 4.6h4.9l2.6 2.6v6.4H3z';
  var FOLD = 'M6 3.5 10.5 8 6 12.5';
  var UNDO = 'M5.6 3 2.6 6l3 3M2.9 6h6.6a3.6 3.6 0 0 1 0 7.2H6.4';
  var REDO = 'M10.4 3l3 3-3 3M13.1 6H6.5a3.6 3.6 0 0 0 0 7.2h3.1';
  // The leaf of the program icon, in the square of 128 it is drawn in, on a longer stalk.
  var BLADE = 'M64 14C72 16 84 24 92 34 90 40 84 42 78 44 88 48 104 50 112 58 110 64 100 66 92 68 100 74 96 84 98 90 '
    + '94 96 78 100 70 96 67 94 65 91 64 88 63 91 61 94 58 96 50 100 34 96 30 90 32 84 28 74 36 68 28 66 18 64 16 58 '
    + '24 50 40 48 50 44 44 42 38 40 36 34 44 24 56 16 64 14Z';
  // How the leaves hang, one after the other, so that no two neighbours hang alike.
  var HANG = [95, 86, 99, 91, 83, 97, 88];
  var SAID = { edited: '', 'new': 'new', deleted: 'deleted' };
  var PICTURE = /\.(png|jpe?g|gif|webp|bmp|ico|svg|avif)$/i;

  // What the user opened and closed, by the first set of an answer, for a row may be made again.
  var kept = {};
  // The chat that was being answered when it was last drawn, so that a branch grows only then.
  var answering = '';
  var seen = {};

  function part(tag, cls, words) {
    var node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined) { node.textContent = words; }
    return node;
  }
  function drawing(cls, inside, box) {
    var made = part('span');
    made.innerHTML = '<svg viewBox="' + (box || '0 0 16 16') + '"' + (cls ? ' class="' + cls + '"' : '') + ' aria-hidden="true">' + inside + '</svg>';
    return made.firstChild;
  }
  function count(n) { return Number(n || 0).toLocaleString('en'); }

  function leaf(file, most, i) {
    var all = file.add + file.cut;
    var size = all ? 0.165 + 0.085 * Math.sqrt(all / most) : 0.16;
    var red = all ? Math.sqrt(file.cut / all) : 0;
    var tone = !all ? 'var(--faint)'
      : red < 0.4 ? 'color-mix(in oklab, var(--cf-2) ' + Math.round(red * 250) + '%, var(--cf-1))'
        : 'color-mix(in oklab, var(--cf-3) ' + Math.round((red - 0.4) / 0.6 * 100) + '%, var(--cf-2))';
    var made = drawing('cf-leaf', '<g transform="translate(0 14) rotate(' + HANG[i % HANG.length] + ') scale(' + size.toFixed(3)
      + ') translate(-58 -130)"><path class="stalk" d="M64 86C64 100 62 116 58 130"/><path class="blade" d="' + BLADE
      + '"/><path class="rib" d="M64 92V34M64 80 94 60M64 80 34 60"/></g>', '0 0 28 28');
    made.style.color = tone;
    made.style.setProperty('--i', Math.min(i, 30));
    return made;
  }

  function numbers(one) {
    var box = part('span', 'cf-nums');
    var plus = part('span', 'cf-p', one.add ? '+' + count(one.add) : '');
    var minus = part('span', 'cf-m', one.cut ? '\u2212' + count(one.cut) : '');
    box.append(plus, minus);
    return box;
  }

  // ---- what an answer changed, over all of its messages

  // An answer gone on with after the program was closed carries two sets, so they are put together.
  function gather(items, from, to) {
    var out = null;
    var at = {};
    for (var n = from; n < to; n++) {
      var set = items[n].changes;
      if (!set || !set.files || !set.files.length) { continue; }
      if (!out) { out = { sets: [], files: [], more: 0, add: 0, cut: 0 }; at = {}; }
      out.sets.push(set.id);
      out.more += set.more || 0;
      out.add += set.add;
      out.cut += set.cut;
      set.files.forEach(function (file) {
        var one = at['/' + file.path];
        if (!one) {
          one = at['/' + file.path] = { path: file.path, what: file.what, add: 0, cut: 0, sets: [], back: true, lost: false };
          var cutAt = file.path.lastIndexOf('/');
          one.dir = file.path.slice(0, Math.max(cutAt, 0));
          one.name = file.path.slice(cutAt + 1);
          out.files.push(one);
        } else if (file.what === 'deleted' || one.what === 'deleted') { one.what = file.what === 'new' ? 'edited' : file.what; }
        one.add += file.add || 0;
        one.cut += file.cut || 0;
        one.sets.push(set.id);
        one.back = one.back && !!file.back;
        one.lost = one.lost || !!file.lost;
      });
    }
    if (out) { out.files.sort(function (a, b) { return b.add + b.cut - a.add - a.cut; }); }
    return out;
  }

  function key(changed) {
    return changed ? changed.sets.join('+') + '=' + changed.files.length + '+' + changed.more + ':' + changed.add + '-' + changed.cut
      + changed.files.map(function (one) { return one.path + one.what + one.add + '-' + one.cut + (one.back ? 'b' : ''); }).join('|') : '';
  }

  // The folders, those with the most changes first. A folder with one file in it is that file.
  function branch(changed) {
    var dirs = {};
    var out = [];
    changed.files.forEach(function (file) {
      if (!file.dir) { out.push({ file: file, add: file.add, cut: file.cut }); return; }
      var held = dirs['/' + file.dir];
      if (!held) { held = dirs['/' + file.dir] = { dir: file.dir, files: [], add: 0, cut: 0 }; out.push(held); }
      held.files.push(file);
      held.add += file.add;
      held.cut += file.cut;
    });
    out.forEach(function (one) { if (one.files && one.files.length === 1) { one.file = one.files[0]; } });
    return out.sort(function (a, b) { return b.add + b.cut - a.add - a.cut; });
  }

  // ---- the lines of a file

  function ask(chat, set, path) {
    var asked = native
      ? native('workspace', { what: 'changed', chat: chat, path: set + '\n' + path })
      : window.fetch('/api/workspace?what=changed&chat=' + encodeURIComponent(chat) + '&path=' + encodeURIComponent(set + '\n' + path),
        { cache: 'no-store' }).then(function (answer) { return answer.json(); });
    return asked.then(function (answer) { return answer || { ok: false }; }, function (problem) {
      return { ok: false, status: String(problem) };
    });
  }

  function takeBack(chat, set, path, again, over) {
    var body = { chat: chat, set: set, path: path, again: again, over: over };
    return new Promise(function (done) {
      window.dispatchEvent(new CustomEvent('autumn-agentic-action', { detail: { path: '/api/take_back', body: body, onResult: done } }));
    }).then(function (answer) { return answer || { ok: false }; });
  }

  function gap(words) { return part('div', 'cf-gap', '\u22ef ' + words); }

  function rows(answers) {
    var inner = part('div');
    answers.forEach(function (answer, n) {
      if (n) { inner.append(gap('changed again later')); }
      var last = 0;
      var skipped = false;
      (answer.lines || []).forEach(function (line) {
        var kind = line[0];
        if (kind === '@') { skipped = true; return; }
        if (skipped && line[2]) {
          var between = line[2] - last - 1;
          inner.append(gap(between === 1 ? '1 line that did not change' : count(between) + ' lines that did not change'));
          skipped = false;
        }
        if (line[2]) { last = line[2]; }
        var row = part('div', 'cf-ln' + (kind === '+' ? ' add' : kind === '-' ? ' cut' : ''));
        row.append(part('i', '', String(line[2] || line[1] || '')), part('u', '', kind === '-' ? '\u2212' : kind === '+' ? '+' : ''),
          part('span', '', line[3]));
        inner.append(row);
      });
      if (answer.left) { inner.append(gap(answer.left === 1 ? '1 more changed line' : count(answer.left) + ' more changed lines')); }
    });
    return inner;
  }

  // The lines under a file that is open. What was asked for once is kept while the page is open.
  function linesOf(file, hold, chat) {
    var place = part('div', 'cf-lines');
    var box = part('div', 'cf-diff');
    place.append(box);
    function word(words) { box.replaceChildren(part('div', 'cf-word', words)); }
    function put(answers) {
      var good = answers.filter(function (one) { return one.ok !== false; });
      if (!good.length) { word(answers[0] && answers[0].status || 'The lines cannot be read'); return; }
      var room = part('div', 'cf-room');
      room.tabIndex = 0;
      room.setAttribute('role', 'group');
      room.setAttribute('aria-label', 'The changed lines of ' + file.name);
      room.append(rows(good));
      box.replaceChildren(room);
    }
    if (!(file.add + file.cut)) {
      word(PICTURE.test(file.name) ? 'A picture has no lines to compare.'
        : 'There are no lines to show: the file is empty, not text, or too long to compare.');
      return place;
    }
    var had = hold.lines[file.path];
    if (had) { put(had); return place; }
    word('Reading the lines');
    Promise.all(file.sets.map(function (set) { return ask(chat, set, file.path); })).then(function (answers) {
      if (answers.every(function (one) { return one.ok !== false; })) { hold.lines[file.path] = answers; }
      settled(place, function () { put(answers); });
    });
    return place;
  }

  // The chat stays where the user reads it when something in it grows.
  function settled(node, work) {
    work();
    var files = node.closest('.cf-files');
    if (files && files.lastElementChild === node) { files.style.setProperty('--cf-last', node.offsetHeight + 'px'); }
    if (el.thread) { stick = el.thread.scrollHeight - el.thread.scrollTop - el.thread.clientHeight < 3; }
    if (typeof toBottom === 'object' && toBottom.look) { toBottom.look(); }
  }

  // ---- the block

  function block(changed, chat) {
    var id = changed.sets[0];
    var groups = branch(changed);
    var single = changed.files.length === 1 && !changed.more;
    var most = Math.max.apply(null, changed.files.map(function (one) { return one.add + one.cut; }).concat(1));
    var hold = kept[id];
    if (!hold) {
      hold = kept[id] = { shut: false, open: {}, dirs: {}, all: {}, lines: {}, key: '' };
      // The folder with the most changes stands open, and all of them when they are few.
      var first = groups.find(function (one) { return !one.file; });
      groups.forEach(function (one) {
        if (!one.file) { hold.dirs[one.dir] = one.files.length <= OPEN_UP_TO && (changed.files.length <= 4 || one === first); }
      });
    }
    // The answer went on and changed more: the lines that were read are old.
    if (hold.key !== key(changed)) { hold.key = key(changed); hold.lines = {}; }

    var box = part('section', 'cf');
    box.setAttribute('aria-label', 'Files changed in this answer');
    if (!seen[id] && answering === chat) {
      box.classList.add('new');
      window.setTimeout(function () { box.classList.remove('new'); }, 800 + 45 * Math.min(changed.files.length, 30));
    }
    seen[id] = true;

    function button(cls, name, expanded, press) {
      var made = part('button', cls);
      made.type = 'button';
      made.dataset.name = name;
      if (expanded !== null) { made.setAttribute('aria-expanded', String(expanded)); }
      made.addEventListener('click', function () {
        var held = document.activeElement === made;
        var ring = held && made.matches(':focus-visible');
        press();
        box.classList.remove('new');
        settled(box, paint);
        // The row is made anew, so the keyboard is given back to it.
        var again = held && Array.from(box.querySelectorAll('button')).find(function (one) { return one.dataset.name === name; });
        if (again) { again.focus({ preventScroll: true, focusVisible: ring }); }
      });
      return made;
    }

    var hung = 0;
    function fileRow(file, alone) {
      var open = !!hold.open[file.path];
      var made = button('cf-file' + (file.what === 'deleted' ? ' cf-gone' : ''), 'file ' + file.path, open, function () {
        if (open) { delete hold.open[file.path]; } else { hold.open[file.path] = true; }
      });
      var name = part('span', 'cf-name');
      if (alone && file.dir) { name.append(part('span', 'cf-in', file.dir), part('span', '', '/' + file.name)); }
      else { name.append(part('span', '', file.name)); }
      made.append(leaf(file, most, hung++), name);
      if (SAID[file.what]) { made.append(part('span', 'cf-tag', SAID[file.what] + (PICTURE.test(file.name) ? ' picture' : ''))); }
      if (file.back) { made.append(part('span', 'cf-tag', 'taken back')); }
      made.append(drawing('cf-fold', '<path d="' + FOLD + '"/>'), numbers(file));
      made.classList.toggle('cf-was', file.back);
      made.setAttribute('aria-label', file.path + (SAID[file.what] ? ', ' + SAID[file.what] : '') + ', ' + count(file.add) + ' lines added, '
        + count(file.cut) + ' removed. ' + (open ? 'Hide' : 'Show') + ' the lines.');
      var row = part('div', 'cf-row');
      row.append(made, undo(file, 'cf-undo' + (file.back ? ' on' : ''), ''));
      var out = [row];
      if (hold.ask && hold.ask.path === file.path) { out.push(question()); }
      if (open) { out.push(linesOf(file, hold, chat)); }
      return out;
    }

    // Take back one file, or all when none is named; and once that was done, bring it again.
    function undo(file, cls, words) {
      var again = file ? file.back : changed.files.every(function (one) { return one.back || one.lost; });
      var what = again ? 'Bring back' : 'Take back';
      var made = button(cls, 'undo ' + (file ? file.path : ''), null, function () { move(file ? file.path : '', again, false); });
      made.append(drawing('', '<path d="' + (again ? REDO : UNDO) + '"/>'));
      if (words) { made.append(what + words); }
      made.title = again ? (file ? 'Bring this change back again' : 'Bring all of these changes back again')
        : file ? 'Take this change back: the file is put as it was before the answer' : 'Take everything back: the files are put as they were before the answer';
      made.setAttribute('aria-label', what + (file ? ' ' + file.path : ' all changed files'));
      if (file ? file.lost : changed.files.every(function (one) { return one.lost; })) {
        made.disabled = true;
      }
      return made;
    }
    // An answer that went on after the program was closed has two sets: the later one is taken back first.
    function move(path, again, over) {
      var sets = changed.sets.slice();
      if (!again) { sets.reverse(); }
      if (path) {
        var file = changed.files.find(function (one) { return one.path === path; });
        sets = sets.filter(function (set) { return file && file.sets.indexOf(set) >= 0; });
      }
      hold.ask = null;
      var all = { changed: [], failed: [], status: '' };
      sets.reduce(function (before, set) {
        return before.then(function (going) {
          if (!going) { return false; }
          return takeBack(chat, set, path, again, over).then(function (answer) {
            if (answer.ok === false) { all.status = answer.status || 'This did not work'; return false; }
            all.changed = all.changed.concat(answer.changed || []);
            all.failed = all.failed.concat(answer.failed || []);
            return !(answer.changed || []).length;
          });
        });
      }, Promise.resolve(true)).then(function () {
        if (all.changed.length || all.failed.length || all.status) {
          hold.ask = { path: path, again: again, changed: all.changed, failed: all.failed, status: all.status };
          settled(box, paint);
        }
      });
    }
    // What stands in the way, with what the user can do about it.
    function question() {
      var ask = hold.ask;
      var made = part('div', 'cf-ask');
      made.setAttribute('role', 'alert');
      var some = function (paths) { return paths.length > 3 ? paths.slice(0, 3).join(', ') + ' and ' + (paths.length - 3) + ' more' : paths.join(', '); };
      made.append(part('span', '', ask.changed.length
        ? some(ask.changed) + (ask.changed.length === 1 ? ' was' : ' were') + ' changed after this answer, in the same place. Write over that? It can be brought back.'
        : ask.status || 'Not moved: ' + some(ask.failed.map(function (one) { return one.path + ' (' + one.why + ')'; })) + '.'));
      if (ask.changed.length) {
        var yes = button('', 'over', null, function () { move(ask.path, ask.again, true); });
        yes.textContent = ask.again ? 'Bring back anyway' : 'Take back anyway';
        made.append(yes);
      }
      var no = button('', 'leave', null, function () { hold.ask = null; });
      no.textContent = ask.changed.length ? 'Leave it' : 'Close';
      made.append(no);
      return made;
    }
    function rest(name, left, what) {
      var made = button('cf-more', 'more ' + name, null, function () { hold.all[name] = true; });
      made.textContent = 'Show ' + count(left) + ' more' + (what || '');
      return made;
    }

    function top() {
      var file = changed.files[0];
      var made = button('cf-top', 'top', single ? !!hold.open[file.path] : !hold.shut, function () {
        if (!single) { hold.shut = !hold.shut; }
        else if (hold.open[file.path]) { delete hold.open[file.path]; }
        else { hold.open[file.path] = true; }
      });
      var name = part('span', 'cf-name');
      name.append(part('span', '', single
        ? { 'new': 'Created ', deleted: 'Deleted ' }[file.what] || 'Changed '
        : 'Changed ' + count(changed.files.length + changed.more) + ' files'));
      if (single) {
        name.firstChild.style.whiteSpace = 'pre';
        name.append(part('span', 'cf-in', file.name));
        name.lastChild.style.color = 'inherit';
        made.title = file.path;
      }
      made.append(drawing('', '<path d="' + FILES + '"/>'), name, numbers(changed), drawing('cf-fold', '<path d="' + FOLD + '"/>'));
      made.classList.toggle('cf-was', single && file.back);
      var head = part('div', 'cf-head');
      head.append(made, undo(single ? file : null, 'cf-all', single ? '' : ' all'));
      return head;
    }

    function paint() {
      hung = 0;
      var parts = [top()];
      if (hold.ask && (single || !hold.ask.path)) { parts.push(question()); }
      if (single) {
        if (hold.open[changed.files[0].path]) { parts.push(linesOf(changed.files[0], hold, chat)); }
      } else if (!hold.shut) {
        var tree = part('div', 'cf-tree');
        var shown = hold.all[''] || groups.length <= ON_BRANCH + 1 ? groups : groups.slice(0, ON_BRANCH);
        shown.forEach(function (one, n) {
          var piece = part('div', 'cf-one');
          piece.style.setProperty('--g', Math.min(n, 30));
          tree.append(piece);
          if (one.file) { piece.append.apply(piece, fileRow(one.file, true)); return; }
          var open = !!hold.dirs[one.dir];
          var made = button('cf-dir', 'dir ' + one.dir, open, function () { hold.dirs[one.dir] = !open; });
          var name = part('span', 'cf-name');
          name.append(part('span', '', one.dir));
          made.append(name);
          if (!open) { made.append(part('span', 'cf-tag', count(one.files.length) + ' files')); }
          made.append(drawing('cf-fold', '<path d="' + FOLD + '"/>'));
          if (!open) { made.append(numbers(one)); }
          piece.append(made);
          if (open) {
            var files = part('div', 'cf-files');
            var some = hold.all[one.dir] || one.files.length <= IN_FOLDER + 1 ? one.files : one.files.slice(0, IN_FOLDER);
            some.forEach(function (file) { files.append.apply(files, fileRow(file, false)); });
            if (some.length < one.files.length) { files.append(rest(one.dir, one.files.length - some.length)); }
            piece.append(files);
          }
        });
        if (shown.length < groups.length || changed.more) {
          var last = part('div', 'cf-one');
          last.style.setProperty('--g', Math.min(shown.length, 30));
          tree.append(last);
          var hidden = groups.slice(shown.length).reduce(function (sum, one) { return sum + (one.file ? 1 : one.files.length); }, 0);
          if (hidden) { last.append(rest('', hidden + changed.more)); }
          else {
            var words = part('div', 'cf-more', 'and ' + count(changed.more) + ' more files');
            words.style.cssText = 'position:relative;color:var(--dim);line-height:31px';
            last.append(words);
          }
        }
        parts.push(tree);
      }
      box.replaceChildren.apply(box, parts);
      box.querySelectorAll('.cf-files').forEach(function (files) {
        var end = files.lastElementChild;
        if (end.classList.contains('cf-lines')) {
          window.requestAnimationFrame(function () { files.style.setProperty('--cf-last', end.offsetHeight + 'px'); });
        }
      });
    }
    paint();
    return box;
  }

  // Told with every state before the chat is drawn: whether this chat is being answered, or was
  // until just now.
  function told(state) {
    var chat = state && state.chat && state.chat.id || '';
    if (state && state.generating) { answering = chat; } else if (answering !== chat) { answering = ''; }
  }

  window.autumnChanges = { gather: gather, key: key, block: block, told: told, blade: BLADE };
})();
