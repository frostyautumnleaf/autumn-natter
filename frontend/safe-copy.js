// The Safe copy tab of the general sidebar. The chat works in a copy of its project, and here stands what
// that would change in the real one: every file with its size before and after, and its lines. What has a tick
// is taken over: everything, some files, or single places of a file. Under it the program of the project runs
// twice, as it was and as it is in the copy. The work is done in src/safecopy, asked through `/api/safe_copy`.
(function () {
  'use strict';

  var sidebar = window.autumnSidebar;
  if (!sidebar) { return; }

  var style = document.createElement('style');
  style.textContent = `
    .sc { flex: 1 1 auto; min-height: 0; overflow: auto; padding: 14px 14px 28px; color: var(--text); font-size: 13px; line-height: 1.5; container-type: inline-size; }
    .sc [hidden] { display: none !important; }
    .sc p { margin: 0 0 10px; color: var(--dim); }
    .sc p b { color: var(--text); font-weight: 600; }
    .sc-h { display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px; margin: 22px 0 8px; color: var(--text); font-size: 13px; font-weight: 600; }
    .sc-h span { color: var(--dim); font-weight: 400; font-variant-numeric: tabular-nums; }
    .sc-h .sc-num { white-space: normal; }
    .sc-line { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
    .sc-b { min-height: 30px; padding: 4px 12px; border: 1px solid var(--line-strong); border-radius: 8px; background: none; color: var(--text); font: inherit; cursor: pointer; }
    .sc-b:hover:not(:disabled) { background: var(--hover); }
    .sc-b.sc-lead { border-color: var(--accent); background: var(--accent); color: var(--on-accent); font-weight: 600; }
    .sc-b.sc-lead:hover:not(:disabled) { background: var(--accent); filter: brightness(1.07); }
    .sc-b.sc-quiet { padding: 4px 6px; border-color: transparent; color: var(--dim); }
    .sc-b.sc-quiet:hover:not(:disabled) { color: var(--text); }
    .sc-b:disabled { opacity: .5; cursor: default; }
    .sc-b:focus-visible, .sc-open:focus-visible, .sc-tick:focus-visible, .sc-run input:focus-visible, .sc-pic:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
    .sc-note { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 10px; margin: 10px 0; padding: 9px 12px; border: 1px solid var(--line-strong); border-radius: 9px; background: var(--surface-2); }
    .sc-note > span { flex: 1 1 220px; min-width: 0; overflow-wrap: anywhere; }
    .sc-note.sc-alarm { border-color: color-mix(in srgb, var(--ink-fail) 45%, transparent); }
    .sc-bar { height: 4px; margin: 10px 0; border-radius: 99px; background: var(--surface-2); overflow: hidden; }
    .sc-bar i { display: block; height: 100%; width: 0; background: var(--accent); transition: width .3s; }
    .sc-list { border: 1px solid var(--line); border-radius: 10px; overflow: hidden; }
    .sc-list:empty { display: none; }
    .sc-file + .sc-file { border-top: 1px solid var(--line); }
    .sc-row { display: flex; align-items: center; gap: 9px; min-height: 37px; padding: 0 6px 0 11px; }
    .sc-row:hover { background: var(--hover); }
    .sc-tick { flex: 0 0 auto; width: 15px; height: 15px; margin: 0; accent-color: var(--accent); cursor: pointer; }
    .sc-tick:indeterminate { border-color: var(--accent); background: linear-gradient(var(--accent), var(--accent)) center / 7px 2px no-repeat; }
    .sc-open { flex: 1 1 auto; display: flex; flex-wrap: wrap; align-items: center; gap: 0 9px; min-width: 0; padding: 7px 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
    .sc-name { flex: 1 1 130px; min-width: 0; overflow-wrap: anywhere; }
    .sc-name i { color: var(--dim); font-style: normal; }
    .sc-gone .sc-name { text-decoration: line-through; text-decoration-color: var(--dim); }
    .sc-tag { flex: 0 0 auto; padding: 0 7px; border: 1px solid var(--line-strong); border-radius: 99px; color: var(--dim); font-size: 11.5px; }
    .sc-tag.sc-alarm { border-color: color-mix(in srgb, var(--ink-fail) 45%, transparent); color: var(--ink-fail); }
    .sc-num { flex: 0 0 auto; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; white-space: nowrap; }
    .sc-num b { color: var(--hunk-add); font-weight: 600; } .sc-num u { color: var(--hunk-cut); font-weight: 600; text-decoration: none; }
    .sc-x { flex: 0 0 auto; display: grid; place-items: center; width: 26px; height: 26px; padding: 0; border: 0; border-radius: 7px; background: none; color: var(--dim); cursor: pointer; opacity: .55; }
    .sc-row:hover .sc-x, .sc-x:focus-visible { opacity: 1; }
    .sc-x:hover { background: var(--surface-2); color: var(--text); }
    .sc-x svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }
    .sc-lines { max-height: min(460px, 62vh); overflow: auto; border-top: 1px solid var(--line); background: var(--code-bg); padding: 6px 0; scrollbar-width: thin; font: 12.5px/1.65 ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace; }
    .sc-lines > div { width: max-content; min-width: 100%; }
    .sc-lines .sc-word { padding: 6px 12px; color: var(--dim); font: 13px/1.5 var(--font, inherit); white-space: normal; width: auto; }
    .sc-ln { display: flex; padding-right: 14px; color: var(--text-2); }
    .sc-ln .t { flex: none; width: 30px; display: grid; place-items: center; }
    .sc-ln .t input { width: 13px; height: 13px; }
    .sc-ln i { flex: none; width: 42px; padding-right: 10px; text-align: right; font-style: normal; color: var(--faint); user-select: none; -webkit-user-select: none; }
    .sc-ln u { flex: none; width: 15px; text-decoration: none; user-select: none; -webkit-user-select: none; }
    .sc-ln span { white-space: pre; tab-size: 4; }
    .sc-ln.add { background: color-mix(in srgb, var(--hunk-add) 13%, transparent); } .sc-ln.add u { color: var(--hunk-add); }
    .sc-ln.cut { background: color-mix(in srgb, var(--hunk-cut) 13%, transparent); } .sc-ln.cut u { color: var(--hunk-cut); }
    .sc-ln.sc-not { opacity: .42; }
    .sc-gap { padding: 4px 14px 4px 30px; color: var(--faint); font-size: 11.5px; }
    .sc-run { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 10px; }
    .sc-run input { flex: 1 1 200px; min-width: 0; height: 32px; padding: 0 10px; border: 1px solid var(--line-strong); border-radius: 8px; background: var(--surface-2); color: var(--text); font: 12.5px ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace; }
    .sc-both { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 10px; }
    @container (max-width: 520px) { .sc-both { grid-template-columns: minmax(0, 1fr); } }
    .sc-side > div:first-child { margin-bottom: 5px; color: var(--dim); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .sc-side > div:first-child b { color: var(--text); font-weight: 600; }
    .sc-pic { position: relative; display: block; width: 100%; padding: 0; border: 1px solid var(--line-strong); border-radius: 9px; background: none; overflow: hidden; cursor: zoom-in; }
    .sc-pic img { display: block; width: 100%; }
    .sc-pic em { position: absolute; outline: 2px solid var(--accent); outline-offset: 4px; border-radius: 1px; pointer-events: none; }
    .sc-both.sc-wide { grid-template-columns: minmax(0, 1fr); } .sc-both.sc-wide .sc-pic { cursor: zoom-out; }
    .sc-out { max-height: 300px; overflow: auto; margin: 0; padding: 8px 0; border: 1px solid var(--line); border-radius: 9px; background: var(--code-bg); color: var(--text-2); font: 12px/1.6 ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace; scrollbar-width: thin; }
    .sc-out div { padding: 0 11px; white-space: pre-wrap; overflow-wrap: anywhere; min-height: 1.6em; }
    .sc-out .add { background: color-mix(in srgb, var(--hunk-add) 13%, transparent); } .sc-out .cut { background: color-mix(in srgb, var(--hunk-cut) 13%, transparent); }
    .sc-bad { margin: 6px 0; color: var(--ink-fail); overflow-wrap: anywhere; }
    .sc-steps > div { display: flex; align-items: center; gap: 10px; padding: 4px 0; }
    .sc-steps > div > span { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--dim); }
  `;
  document.head.appendChild(style);

  var BACK = 'M5.6 3.4 2.8 6.2 5.6 9M3 6.2h6.4a3.4 3.4 0 0 1 0 6.8H6.6';
  var state = null;    // the last state of the page
  var view = null;     // the parts of the tab
  var held = null;     // what the program said last of the copy
  var seen = '';       // the chat and the count that was for
  var off = {};        // the files without a tick, and those with only some of their places: path -> true or {blocks, mark, all}
  var on = {};         // the files git leaves out that have a tick
  var open = {};       // the files that show their lines
  var asking = false;
  var again = false;
  var closing = false;
  var command = null;  // what the user wrote as the command, while it is theirs
  var pictures = {};
  var wide = false;

  function el(tag, cls, words) {
    var node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined && words !== null) { node.textContent = words; }
    return node;
  }
  function press(cls, words, tip, act) {
    var node = el('button', cls, words);
    node.type = 'button';
    if (tip) { node.title = tip; node.setAttribute('aria-label', (words ? words + '. ' : '') + tip); }
    node.addEventListener('click', act);
    return node;
  }
  function icon(path) {
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    var line = document.createElementNS(svg.namespaceURI, 'path');
    line.setAttribute('d', path);
    svg.appendChild(line);
    return svg;
  }
  function many(n, one, more) { return n === 1 ? '1 ' + one : n.toLocaleString('en-US') + ' ' + (more || one + 's'); }
  function size(n) {
    if (n < 1000) { return n + ' B'; }
    var units = ['KB', 'MB', 'GB', 'TB'];
    var at = -1;
    do { n /= 1000; at += 1; } while (n >= 999.5 && at < 3);
    return (n < 9.95 ? n.toFixed(1) : Math.round(n)) + ' ' + units[at];
  }
  function names(list) {
    return list.slice(0, 4).join(', ') + (list.length > 4 ? ' and ' + (list.length - 4) + ' more' : '');
  }

  function now() { return (state && state.chat && state.chat.safe_copy) || { on: false, can: false, files: 0 }; }
  function chatId() { return (state && !state.home && (state.chat_id || (state.chat && state.chat.id))) || ''; }

  function send(what, more) {
    var body = Object.assign({ do: what, chat: chatId() }, more || {});
    return new Promise(function (done) {
      window.dispatchEvent(new CustomEvent('autumn-agentic-action', { detail: { path: '/api/safe_copy', body: body, onResult: done } }));
    }).then(function (answer) { return answer || { ok: false, status: 'The program did not answer' }; });
  }

  function shown() {
    var active = sidebar.active();
    return !!view && sidebar.isOpen() && !!active && active.safeCopy === true;
  }

  // ---- what has a tick

  function isOn(file) { return file.ignored ? !!on[file.path] : off[file.path] !== true; }
  function partOf(file) { var one = off[file.path]; return one && one !== true ? one : null; }
  function wanted() {
    return files().filter(isOn).map(function (file) {
      var part = partOf(file);
      return part ? { path: file.path, blocks: part.blocks, mark: part.mark } : { path: file.path };
    });
  }
  function files() { return (held && held.pending && held.pending.files) || []; }
  // Everything git knows of is wanted, and nothing beside it.
  function isAll() {
    return files().every(function (file) { return isOn(file) === !file.ignored && !partOf(file); });
  }

  // ---- asking the program

  function look() {
    if (!shown()) { return; }
    if (asking) { again = true; return; }
    asking = true;
    var chat = chatId();
    send('look').then(function (answer) {
      asking = false;
      if (chat === chatId()) {
        held = answer.ok === false ? { made: false, steps: [], problem: answer.status } : answer;
        var there = {};
        files().forEach(function (file) { there[file.path] = true; });
        [off, on, open].forEach(function (list) {
          Object.keys(list).forEach(function (path) { if (!there[path]) { delete list[path]; } });
        });
        draw();
      }
      if (again) { again = false; look(); }
    });
  }

  function follow() {
    if (!view) { return; }
    var copy = now();
    var mark = JSON.stringify([chatId(), copy.on, copy.rev, copy.making === null || copy.making === undefined]);
    if (chatId() !== view.chat) {
      view.chat = chatId();
      held = null; off = {}; on = {}; open = {}; pictures = {}; closing = false; command = null; wide = false;
      view.note.replaceChildren();
    }
    if (mark !== seen) { seen = mark; draw(); look(); } else { drawTop(); }
  }

  // ---- drawing

  function note(words, bad, ways) {
    var box = el('div', 'sc-note' + (bad ? ' sc-alarm' : ''));
    box.setAttribute('role', bad ? 'alert' : 'status');
    box.append(el('span', '', words));
    (ways || []).forEach(function (one) { box.append(one); });
    view.note.replaceChildren(box);
  }
  function clear() { view.note.replaceChildren(); }
  function never() { return press('sc-b sc-quiet', 'Cancel', '', clear); }

  function take(list, over) {
    clear();
    send('take', { files: list, over: !!over }).then(function (answer) {
      if (answer.ok === false) { note(answer.status, true); look(); return; }
      var made = answer.made;
      if (made.clash.length) {
        note('You changed the same lines in the project meanwhile: ' + names(made.clash) + '. Nothing was written.', true, [
          press('sc-b', 'Write over my version', 'It is kept, and can be taken back here', function () { take(list, true); }), never()]);
        return;
      }
      // What is left of a file that was taken over in part is what had no tick, so it has none now.
      made.done.forEach(function (path) { if (off[path] && off[path] !== true) { off[path] = true; delete on[path]; } });
      var words = made.done.length ? many(made.done.length, 'file') + ' taken over into the project.' : 'Nothing was left to take over.';
      if (made.merged.length) { words += ' Your own changes in ' + names(made.merged) + ' were kept as well.'; }
      if (made.failed.length) { words += ' Not written: ' + made.failed.map(function (one) { return one[0] + ' (' + one[1] + ')'; }).join(', ') + '.'; }
      note(words, made.failed.length > 0, made.step && made.done.length ? [press('sc-b', 'Take back', '', function () { back(made.step); })] : []);
      look();
    });
  }

  // Undoes one step: what was taken over leaves the project again, and with `again` a change that was dropped is in the copy again.
  function back(step, over, again) {
    clear();
    send('back', { step: step, over: !!over }).then(function (answer) {
      if (answer.ok === false) { note(answer.status, true); return; }
      if (answer.changed.length) {
        note('Changed again since then: ' + names(answer.changed.map(String)) + '. Nothing was done.', true,
          [press('sc-b', 'Take back anyway', 'The later change is lost', function () { back(step, true, again); }), never()]);
        return;
      }
      note((answer.failed || []).length ? 'Some files could not be put back: ' + names(answer.failed.map(function (one) { return Array.isArray(one) ? one[0] : String(one); })) : again ? 'The change is in the copy again.' : 'Taken back.', (answer.failed || []).length > 0);
      look();
    });
  }

  function drop(paths) {
    clear();
    send('drop', { paths: paths }).then(function (answer) {
      if (answer.ok === false) { note(answer.status, true); return; }
      note('The change of ' + names(paths) + ' is gone from the copy.', false, answer.made && answer.made.step ? [press('sc-b', 'Bring it back', '', function () { back(answer.made.step, false, true); })] : []);
      look();
    });
  }

  function refresh() {
    clear();
    send('refresh').then(function (answer) {
      if (answer.ok === false) { note(answer.status, true); return; }
      var clash = answer.made.clash;
      note((answer.made.done.length ? many(answer.made.done.length, 'file') + ' brought into the copy.' : 'Nothing was brought into the copy.')
        + (clash.length ? ' Changed on both sides in the same place, and left as they are: ' + names(clash) + '.' : ''), clash.length > 0);
      look();
    });
  }

  function end(takeAll, over) {
    send('close', { take: !!takeAll, over: !!over }).then(function (answer) {
      if (answer.ok === false) { note(answer.status, true); return; }
      if (answer.made && !answer.closed) {
        var clash = answer.made.clash;
        note(clash.length ? 'You changed the same lines in the project meanwhile: ' + names(clash) + '. The copy stays open.'
          : 'Not written: ' + answer.made.failed.map(function (one) { return one[0] + ' (' + one[1] + ')'; }).join(', ') + '. The copy stays open.', true,
        clash.length ? [press('sc-b', 'Write over my version', 'It is kept, and can be taken back here', function () { end(true, true); }), never()] : []);
        return;
      }
      closing = false;
      clear();
      look();
    });
  }

  function askClose() {
    var left = files().filter(function (file) { return !file.ignored; }).length || now().files;
    if (!left) { end(false); return; }
    closing = true;
    note(many(left, 'file') + (left === 1 ? ' is' : ' are') + ' not taken over. With the copy closed, ' + (left === 1 ? 'its changes are' : 'their changes are') + ' gone for good.', false, [
      press('sc-b sc-lead', 'Take over and close', '', function () { end(true); }),
      press('sc-b', 'Close without them', '', function () { end(false); }),
      press('sc-b sc-quiet', 'Cancel', '', function () { closing = false; clear(); })]);
    view.page.scrollTop = 0;
  }

  function begin() {
    clear();
    send('on').then(function (answer) { if (answer.ok === false) { note(answer.status, true); } });
  }

  function drawTop() {
    var copy = now();
    var making = copy.on && typeof copy.making === 'number';
    view.bar.hidden = !making;
    if (making) { view.bar.firstChild.style.width = Math.round(copy.making * 100) + '%'; }
    var words = !copy.can ? 'none' : !copy.on ? 'off' : making ? 'making' : state.home ? 'first' : 'on';
    if (view.words !== words) {
      view.words = words;
      view.say.replaceChildren();
      var say = {
        none: 'A safe copy is made of a repository. This chat has a folder of its own, with nothing of yours in it.',
        off: 'The model works in a copy of your project. Here you see what would change in the real one, and take over all of it or only the parts you like.',
        making: 'The project is being copied. Nothing of it is changed.',
        first: 'The copy is made with your first message.',
        on: 'The model works in a copy. Nothing below is in your project until you take it over.'
      }[words];
      view.say.append(say);
    }
    view.start.hidden = !copy.can || copy.on;
    view.body.hidden = !copy.on || making || state.home || !held || !held.made;
    view.quit.hidden = !copy.on;
  }

  function tick(file) {
    var box = el('input', 'sc-tick');
    box.type = 'checkbox';
    var part = partOf(file);
    box.checked = isOn(file);
    box.indeterminate = !!part;
    box.setAttribute('aria-label', 'Take over ' + file.path);
    box.addEventListener('change', function () {
      if (file.ignored) { on[file.path] = box.checked; } else if (box.checked) { delete off[file.path]; } else { off[file.path] = true; }
      draw();
    });
    return box;
  }

  var MEETS = { apart: ['also changed by you', 'You changed other lines of this file in the project. Both changes are kept.'],
    clash: ['changed by you in the same place', 'You changed the same lines in the project. You are asked before your version is written over.'] };

  function fileRow(file) {
    var node = el('div', 'sc-file' + (file.what === 'deleted' ? ' sc-gone' : ''));
    var row = el('div', 'sc-row');
    var name = el('span', 'sc-name');
    var cut = file.path.lastIndexOf('/') + 1;
    if (cut) { name.append(el('i', '', file.path.slice(0, cut))); }
    name.append(file.path.slice(cut));
    var way = press('sc-open', null, null, function () {
      if (open[file.path]) { delete open[file.path]; } else { open[file.path] = {}; }
      draw();
    });
    way.append(name);
    if (file.what !== 'edited') { way.append(el('span', 'sc-tag', file.what)); }
    if (file.runs !== null && file.runs !== undefined) { way.append(el('span', 'sc-tag', file.runs ? 'may be run' : 'may no longer be run')); }
    var met = MEETS[file.meets];
    if (met) { var tag = el('span', 'sc-tag' + (file.meets === 'clash' ? ' sc-alarm' : ''), met[0]); tag.title = met[1]; way.append(tag); }
    if (file.add || file.cut) {
      var lines = el('span', 'sc-num');
      if (file.add) { lines.append(el('b', '', '+' + file.add)); }
      if (file.add && file.cut) { lines.append(' '); }
      if (file.cut) { lines.append(el('u', '', '\u2212' + file.cut)); }
      way.append(lines);
    }
    var sizes = file.what === 'new' ? size(file.size) : file.what === 'deleted' ? size(file.was) : file.was === file.size ? size(file.size) : size(file.was) + ' \u2192 ' + size(file.size);
    way.append(el('span', 'sc-num', sizes));
    way.setAttribute('aria-expanded', String(!!open[file.path]));
    var away = press('sc-x', null, 'Undo this change in the copy', function () { drop([file.path]); });
    away.append(icon(BACK));
    row.append(tick(file), way, away);
    node.append(row);
    if (open[file.path]) { node.append(linesOf(file)); }
    return node;
  }

  function linesOf(file) {
    var room = el('div', 'sc-lines');
    room.tabIndex = 0;
    var mine = open[file.path];
    var mark = [file.size, file.add, file.cut, held.when].join();
    if (mine.mark !== mark || mine.rev !== now().rev) {
      mine.mark = mark;
      mine.rev = now().rev;
      send('lines', { path: file.path }).then(function (answer) {
        // What was ticked place by place was ticked in the lines as they were then.
        var part = partOf(file);
        if (part && part.mark !== answer.mark) {
          delete off[file.path];
          note(file.path + ' changed again, so all of it has its tick back.');
        }
        mine.answer = answer;
        draw();
      });
    }
    var answer = mine.answer;
    if (!answer) { room.append(el('div', 'sc-word', 'Reading')); return room; }
    if (answer.ok === false) { room.append(el('div', 'sc-word', answer.status)); return room; }
    var inner = el('div');
    var last = 0;
    var skipped = false;
    var before = 0;
    var part = partOf(file);
    answer.lines.forEach(function (line) {
      if (line[0] === '@') { skipped = true; return; }
      if (skipped && line[2]) {
        var between = line[2] - last - 1;
        if (between > 0) { inner.append(el('div', 'sc-gap', '\u22ef ' + many(between, 'line') + ' that did not change')); }
        skipped = false;
      }
      if (line[2]) { last = line[2]; }
      var block = line[4];
      var isIn = !block || (isOn(file) && (!part || part.blocks.indexOf(block) >= 0));
      var row = el('div', 'sc-ln' + (line[0] === '+' ? ' add' : line[0] === '-' ? ' cut' : '') + (isIn ? '' : ' sc-not'));
      var place = el('span', 't');
      if (block && block !== before && answer.blocks > 1 && !answer.left) {
        var box = el('input', 'sc-tick');
        box.type = 'checkbox';
        box.checked = isIn;
        box.setAttribute('aria-label', 'Take over place ' + block + ' of ' + answer.blocks);
        box.addEventListener('change', function () { choose(file, answer, block, box.checked); });
        place.append(box);
      }
      if (block) { before = block; }
      row.append(place, el('i', '', String(line[2] || line[1] || '')), el('u', '', line[0] === '-' ? '\u2212' : line[0] === '+' ? '+' : ''), el('span', '', line[3]));
      inner.append(row);
    });
    if (answer.left) { inner.append(el('div', 'sc-gap', '\u22ef ' + many(answer.left, 'more changed line'))); }
    if (!answer.lines.length) { inner.append(el('div', 'sc-word', 'No line changed')); }
    room.append(inner);
    return room;
  }

  function choose(file, answer, block, yes) {
    var part = partOf(file);
    var all = [];
    for (var n = 1; n <= answer.blocks; n += 1) { all.push(n); }
    var held = part ? part.blocks.slice() : isOn(file) ? all.slice() : [];
    held = held.filter(function (one) { return one !== block; });
    if (yes) { held.push(block); held.sort(function (a, b) { return a - b; }); }
    if (file.ignored) { on[file.path] = held.length > 0; }
    if (!held.length && !file.ignored) { off[file.path] = true;
    } else if (held.length === all.length || !held.length) { delete off[file.path];
    } else { off[file.path] = { blocks: held, mark: answer.mark }; }
    draw();
  }

  // The list keeps the place it was scrolled to, and the line with the keyboard keeps it.
  function put(list, all) {
    var scrolls = {};
    list.querySelectorAll('.sc-file').forEach(function (one) {
      var room = one.querySelector('.sc-lines');
      if (room) { scrolls[one.dataset.path] = [room.scrollTop, room.scrollLeft]; }
    });
    var active = document.activeElement;
    var within = active && list.contains(active) ? active.closest('.sc-file') : null;
    var at = within ? [within.dataset.path, Array.from(within.querySelectorAll('button, input, .sc-lines')).indexOf(active)] : null;
    list.replaceChildren.apply(list, all.map(function (file) {
      var node = fileRow(file);
      node.dataset.path = file.path;
      return node;
    }));
    list.querySelectorAll('.sc-file').forEach(function (one) {
      var room = one.querySelector('.sc-lines');
      var was = scrolls[one.dataset.path];
      if (room && was) { room.scrollTop = was[0]; room.scrollLeft = was[1]; }
      if (at && at[0] === one.dataset.path) {
        var back = one.querySelectorAll('button, input, .sc-lines')[at[1]];
        if (back) { back.focus({ preventScroll: true }); }
      }
    });
  }

  function draw() {
    if (!view) { return; }
    drawTop();
    drawSteps();
    if (!held || !held.made) {
      if (held && held.problem) { note(held.problem, true); }
      return;
    }
    var pending = held.pending;
    var known = files().filter(function (file) { return !file.ignored; });
    var beside = files().filter(function (file) { return file.ignored; });
    view.count.textContent = known.length || pending.more ? many(known.length + pending.more, 'file') : '';
    if (known.length) {
      var words = el('span', 'sc-num');
      words.append(' \u00b7 ', el('b', '', '+' + pending.add), ' ', el('u', '', '\u2212' + pending.cut), ' \u00b7 ' + size(pending.was) + ' \u2192 ' + size(pending.size));
      view.count.append(words);
    }
    view.none.hidden = !!(known.length || beside.length);
    view.none.textContent = pending.problem || 'Nothing changed yet.';
    put(view.list, known);
    view.besideHead.hidden = !beside.length;
    view.besideHead.lastChild.textContent = beside.length ? many(beside.length, 'file') + ', only taken over with a tick' : '';
    put(view.beside, beside);
    view.more.hidden = !pending.more;
    view.more.textContent = pending.more ? many(pending.more, 'more file') + ' changed that are not listed. They come along with \u201cTake over everything\u201d.' : '';

    var list = wanted();
    var all = isAll();
    view.take.hidden = !files().length;
    view.take.disabled = !list.length;
    view.take.textContent = all ? 'Take over everything' : list.length ? 'Take over ' + many(list.length, 'file') + (files().some(partOf) ? ', some in part' : '') : 'Take over';
    view.take.onclick = function () { take(isAll() ? null : wanted()); };

    view.newer.hidden = !pending.newer.length;
    view.newer.firstChild.textContent = pending.newer.length ? 'You changed ' + (pending.newer.length === 1 ? pending.newer[0] : many(pending.newer.length, 'file') + ' (' + names(pending.newer) + ')') + ' in the project meanwhile.' : '';
    var out = held.left_out || [];
    view.left.hidden = !out.length;
    view.left.textContent = out.length ? 'Too large to copy, so missing in the copy: ' + out.map(function (one) { return one.name + ' (' + size(one.size) + ')'; }).join(', ') + '.' : '';
    view.guard.hidden = held.guarded !== false;
    drawProgram();
  }

  function drawSteps() {
    var steps = ((held && held.steps) || []).filter(function (one) { return !one.back; }).slice().reverse();
    view.stepsHead.hidden = !steps.length;
    view.steps.replaceChildren.apply(view.steps, steps.slice(0, 20).map(function (one) {
      var row = el('div');
      var words = el('span', '', (one.dropped ? 'Undone in the copy: ' : 'Taken over: ') + names(one.files));
      words.title = one.files.join('\n');
      var when = new Date(one.when * 1000);
      row.append(el('time', 'sc-num', when.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })), words,
        press('sc-b sc-quiet', one.dropped ? 'Bring back' : 'Take back', '', function () { back(one.id, false, one.dropped); }));
      return row;
    }));
  }

  // ---- the program before and after

  function pictureOf(run, side, at, done) {
    var key = run.id + side + at;
    if (pictures[key]) { if (pictures[key] !== 'asked') { done(pictures[key]); } return; }
    pictures[key] = 'asked';
    send('picture', { side: side, at: at }).then(function (answer) {
      if (answer.ok === false) { delete pictures[key]; return; }
      pictures[key] = answer.data;
      drawProgram();
    });
  }

  function sideOf(run, side) {
    var one = run[side] || {};
    var node = el('div', 'sc-side');
    var head = el('div');
    head.append(el('b', '', side === 'before' ? 'Before' : 'After'));
    if (one.title || one.address) { head.append(' \u00b7 ' + (one.title || one.address)); }
    if (typeof one.exit === 'number' && one.exit !== 0) { head.append(' \u00b7 ended with ' + one.exit); }
    node.append(head);
    if (one.error) { node.append(el('div', 'sc-bad', one.error)); }
    if (one.shots) {
      var pic = press('sc-pic', null, wide ? 'Show both side by side' : 'Show it larger', function () { wide = !wide; drawProgram(true); });
      pictureOf(run, side, 0, function (data) {
        var image = el('img');
        image.src = data;
        image.alt = 'The program ' + (side === 'before' ? 'before' : 'after') + ' the changes';
        pic.append(image);
        var box = side === 'after' && run.compared && run.compared.box;
        if (box) {
          var frame = el('em');
          ['left', 'top', 'width', 'height'].forEach(function (name, n) { frame.style[name] = box[n] * 100 + '%'; });
          pic.append(frame);
        }
      });
      node.append(pic);
    } else if (one.output || !one.error) {
      var marks = (run.compared && run.compared[side === 'before' ? 'cut' : 'add']) || [];
      var out = el('div', 'sc-out');
      var lines = (one.output || '').replace(/\n$/, '').split('\n');
      var from = Math.max(0, lines.length - 1500);
      lines.slice(from).forEach(function (line, n) {
        out.append(el('div', marks.indexOf(from + n + 1) >= 0 ? (side === 'before' ? 'cut' : 'add') : '', line || (lines.length === 1 ? (one.state === 'running' ? 'Running' : 'No output') : '')));
      });
      node.append(out);
    }
    return node;
  }

  function drawProgram(force) {
    if (!view || !held) { return; }
    var run = held.program;
    var running = !!(run && run.running);
    if (document.activeElement !== view.input && command === null) { view.input.value = (run && run.command) || held.guess || ''; }
    view.go.textContent = running ? 'Stop' : run ? 'Run again' : 'Run both';
    var made = JSON.stringify([run, wide, run && Object.keys(pictures).filter(function (key) { return key.indexOf(run.id) === 0 && pictures[key] !== 'asked'; })]);
    if (!force && view.ran === made) { return; }
    view.ran = made;
    view.both.hidden = !run;
    view.both.classList.toggle('sc-wide', wide);
    view.said.hidden = !run || running;
    if (!run) { return; }
    var compared = run.compared || {};
    view.said.textContent = compared.same ? 'Both look the same.' : compared.size ? 'The two pictures have different sizes.'
      : typeof compared.share === 'number' ? (compared.share < 0.01 ? 'Less than 1%' : Math.round(compared.share * 100) + '%') + ' of the picture changed. The frame shows where.'
        : compared.cut ? many(compared.cut.length, 'line') + ' gone, ' + compared.add.length + ' new.' : '';
    if (!view.said.textContent) { view.said.hidden = true; }
    view.both.replaceChildren(sideOf(run, 'before'), sideOf(run, 'after'));
  }

  function start() {
    var run = held && held.program;
    if (run && run.running) { send('stop').then(look); return; }
    var words = view.input.value.trim();
    if (!words) { view.input.focus(); return; }
    command = null;
    wide = false;
    clear();
    send('run', { command: words }).then(function (answer) {
      if (answer.ok === false) { note(answer.status, true); return; }
      pace();
    });
  }

  var pacing = false;
  function pace() {
    if (pacing) { return; }
    pacing = true;
    (function step() {
      if (!shown()) { pacing = false; return; }
      send('program').then(function (answer) {
        if (held && answer.ok !== false) { held.program = answer.program; drawProgram(); }
        if (held && held.program && held.program.running) { window.setTimeout(step, 500); } else { pacing = false; }
      });
    })();
  }

  // ---- the tab

  function show(inPlaceOf) {
    var there = sidebar.find(function (one) { return one.safeCopy === true; });
    if (there) {
      if (inPlaceOf) { sidebar.close(inPlaceOf, there.id); }
      sidebar.select(there.id);
      return;
    }
    var record = sidebar.add({ label: 'Safe copy', icon: 'copy', safeCopy: true,
      onSelect: function () { seen = ''; follow(); if (held && held.program && held.program.running) { pace(); } },
      onClose: function () { view = null; seen = ''; } }, inPlaceOf);
    var page = el('div', 'sc');
    var say = el('p');
    var bar = el('div', 'sc-bar');
    bar.append(el('i'));
    var startIt = press('sc-b sc-lead', 'Work in a safe copy', '', begin);
    var told = el('div');
    var body = el('div');
    var newer = el('div', 'sc-note');
    newer.append(el('span'), press('sc-b', 'Bring into the copy', '', refresh));
    var guard = el('div', 'sc-note sc-alarm');
    guard.append(el('span', '', 'The sandbox is off, and nothing on this computer can keep a command away from the real project if it names the full path of it. The file tools stay in the copy.'));
    var changed = el('div', 'sc-h', 'What would change');
    var count = el('span');
    changed.append(count);
    var none = el('p');
    var list = el('div', 'sc-list');
    var besideHead = el('div', 'sc-h', 'Left out by git');
    besideHead.append(el('span'));
    var beside = el('div', 'sc-list');
    var more = el('p');
    var left = el('p');
    left.style.marginTop = '10px';
    var ways = el('div', 'sc-line');
    ways.style.marginTop = '12px';
    var takeIt = press('sc-b sc-lead', '', '', function () {});
    ways.append(takeIt);
    var input = el('input');
    input.type = 'text';
    input.spellcheck = false;
    input.placeholder = 'Command, address or page, such as npm start or index.html';
    input.setAttribute('aria-label', 'What starts the program');
    input.addEventListener('input', function () { command = input.value; });
    input.addEventListener('keydown', function (event) { if (event.key === 'Enter') { event.preventDefault(); start(); } });
    var go = press('sc-b', 'Run both', '', start);
    var run = el('div', 'sc-run');
    run.append(input, go);
    var said = el('p');
    var both = el('div', 'sc-both');
    body.append(newer, guard, changed, none, list, besideHead, beside, more, ways, left, el('div', 'sc-h', 'The program before and after'), run, said, both);
    var stepsHead = el('div', 'sc-h', 'Done so far');
    var steps = el('div', 'sc-steps');
    var quit = el('div', 'sc-line');
    quit.style.marginTop = '26px';
    quit.append(press('sc-b sc-quiet', 'Close the safe copy', 'Work in the project itself again', askClose));
    var first = el('div', 'sc-line');
    first.append(startIt);
    page.append(say, bar, first, told, body, stepsHead, steps, quit);
    record.pane.appendChild(page);
    view = { chat: null, page: page, say: say, bar: bar, start: startIt, note: told, body: body, newer: newer, guard: guard, count: count, none: none, list: list,
      besideHead: besideHead, beside: beside, more: more, left: left, take: takeIt, input: input, go: go, said: said, both: both,
      stepsHead: stepsHead, steps: steps, quit: quit };
    sidebar.select(record.id);
    seen = '';
    follow();
  }

  // The line of the menu and the tag over the message box: on, or away again, which asks when something would be lost.
  function toggle() {
    var copy = now();
    if (!copy.on) {
      begin();
      if (!state.home) { show(); }
    } else if (copy.files) {
      show();
      askClose();
    } else {
      send('close').then(function (answer) { if (answer.ok === false) { show(); note(answer.status, true); } });
    }
  }

  window.addEventListener('autumn-agentic-state', function (event) {
    state = event.detail || null;
    if (shown()) { follow(); }
  });

  window.autumnSafeCopy = { open: show, toggle: toggle };
})();
