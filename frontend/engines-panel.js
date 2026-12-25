// The engine controls of the Program tab: which llama.cpp is run, installing and updating it and
// Strata, building Autumn Engine where it is offered (--autumnengine), and how an installation
// goes. Both pages hold the same markup and share this script.
(function () {
  'use strict';
  var native = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
  function byId(id) { return document.getElementById(id); }
  if (!byId('fLlamaSource')) { return; }

  var held = null;        // the settings the fields were filled from
  var seen = null;        // what the program last said of the engines
  var chosen = false;     // the user picked which llama.cpp to run
  var refusal = { llama: '', strata: '', autumn: '' };
  var timer = 0;
  var looked = 0;         // when the newest versions were last asked for
  var autumnOffered = false;

  function ask() {
    return native ? native('get_engines')
      : window.fetch('/api/engines', { cache: 'no-store' }).then(function (r) { return r.json(); });
  }
  function tell(op, backend, dir) {
    var body = { op: op, backend: backend, dir: dir || '' };
    return native ? native('action', { path: '/api/engines', body: body })
      : window.fetch('/api/engines', { method: 'POST', headers: { 'content-type': 'application/json' },
          body: JSON.stringify(body) }).then(function (r) { return r.json(); });
  }

  // Ask for one thing, and show why when it is refused.
  function act(engine, op) {
    refusal[engine] = '';
    var dir = byId('fAutumnDir') ? byId('fAutumnDir').value : '';
    Promise.resolve(tell(op, byId('fLlamaBackend').value, dir)).then(function (answer) {
      if (answer && answer.ok === false) { refusal[engine] = answer.status || 'That could not be done'; }
      refresh();
    }, function (problem) { refusal[engine] = String(problem); draw(); });
  }

  function shown() {
    var pane = byId('paneProgram');
    return !!pane && pane.offsetParent !== null;
  }

  function refresh() {
    window.clearTimeout(timer);
    return Promise.resolve(ask()).then(function (answer) {
      if (!answer || !answer.llama) { return; }
      seen = answer;
      draw();
      if (answer.job.running && shown()) { timer = window.setTimeout(refresh, 1000); }
    }, function () {});
  }

  function words(parts) { return parts.filter(Boolean).join(' '); }
  function size(bytes) { return Math.round(bytes / 1048576) + ' MB'; }

  function draw() {
    if (held && !chosen && seen && !held.llama_source) {
      byId('fLlamaSource').value = seen.llama.managed ? 'managed' : 'custom';
    }
    var managed = byId('fLlamaSource').value === 'managed';
    document.querySelectorAll('.llama-own').forEach(function (row) { row.classList.toggle('hidden', !managed); });
    byId('llamaCustom').classList.toggle('hidden', managed);
    if (!seen) { return; }
    var job = seen.job;
    var llama = seen.llama;
    var have = llama.installed;
    byId('llamaState').textContent = words([
      have ? 'llama.cpp ' + have.tag + ' (' + have.variant + ').' : 'Not installed.',
      have && llama.update ? llama.latest + ' is out.' : '',
      have && llama.latest && !llama.update ? 'This is the newest.' : '',
      managed !== llama.managed ? 'Save the settings to change which is run.' : '',
      refusal.llama
    ]);
    var install = byId('llamaInstall');
    install.textContent = !have ? 'Install' : (llama.update ? 'Update to ' + llama.latest : 'Update');
    install.disabled = job.running;
    byId('llamaRestore').classList.toggle('hidden', !llama.previous);
    byId('llamaRestore').disabled = job.running;
    byId('llamaRestore').textContent = llama.previous ? 'Go back to ' + llama.previous.tag : '';

    var strata = seen.strata;
    var there = strata.installed;
    byId('strataState').textContent = words([
      strata.unsupported ? strata.unsupported + '.'
        : (there ? 'Installed, version ' + there.commit.slice(0, 7) + ' (' + there.backend + ').'
          : 'Not installed. It needs git, a C++ compiler, Python and, for NVIDIA, the CUDA toolkit; '
            + 'compiling takes 10 to 20 minutes.'),
      there && strata.update ? 'A newer version is out.' : '',
      there && strata.incomplete ? 'The engine for Qwen4-35B-A3B is not compiled yet: install again.' : '',
      refusal.strata
    ]);
    var add = byId('strataInstall');
    add.textContent = !there ? 'Install' : (strata.update ? 'Update' : 'Install again');
    add.disabled = job.running || !!strata.unsupported;
    byId('strataRemove').classList.toggle('hidden', !there);
    byId('strataRemove').disabled = job.running;

    drawAutumn(seen.autumn || { offered: false }, job);

    var failed = !job.running && !!job.error;
    byId('engineJob').classList.toggle('hidden', !job.engine || !(job.running || failed));
    byId('engineJobName').textContent = job.engine === 'autumn'
      ? 'Autumn Engine' + (failed ? ' was not built' : ' is being built')
      : (job.engine === 'strata' ? 'Strata' : 'llama.cpp') + (failed ? ' was not installed' : ' is being installed');
    byId('engineJobState').textContent = failed ? job.error
      : job.phase + (job.total ? ': ' + size(job.done) + ' of ' + size(job.total) : '');
    var lines = byId('engineJobLines');
    lines.textContent = (job.lines || []).join('\n');
    lines.scrollTop = lines.scrollHeight;
    byId('engineJobMore').classList.toggle('hidden', !(job.lines || []).length);
    byId('engineJobCancel').classList.toggle('hidden', !job.running);
  }

  // Autumn Engine: shown only when the program offers it.
  function drawAutumn(autumn, job) {
    var offered = !!autumn.offered;
    document.querySelectorAll('.autumn-only').forEach(function (row) { row.classList.toggle('hidden', !offered); });
    if (!offered) { return; }
    var made = autumn.built;
    var typed = byId('fAutumnDir').value.trim();
    byId('autumnState').textContent = words([
      made ? 'Built from ' + made.repo + ' at ' + made.commit + ' for ' + made.arch + '.' : 'Not built.',
      made && autumn.behind ? autumn.behind + '.' : '',
      autumn.needs ? autumn.needs + '.' : '',
      !typed ? 'Name the folder of your clone first.' : '',
      typed && typed === autumn.dir && autumn.problem ? autumn.problem + '.' : '',
      refusal.autumn
    ]);
    var build = byId('autumnBuild');
    build.textContent = made ? 'Build again' : 'Build';
    build.disabled = job.running || !!autumn.needs || !typed;
  }

  byId('fLlamaSource').addEventListener('change', function () { chosen = true; draw(); });
  if (byId('autumnBuild')) {
    byId('autumnBuild').addEventListener('click', function () { act('autumn', 'build_autumn'); });
    byId('fAutumnDir').addEventListener('input', function () { refusal.autumn = ''; draw(); });
  }
  byId('llamaInstall').addEventListener('click', function () { act('llama', 'install_llama'); });
  byId('llamaRestore').addEventListener('click', function () { act('llama', 'restore_llama'); });
  byId('strataInstall').addEventListener('click', function () { act('strata', 'install_strata'); });
  byId('strataRemove').addEventListener('click', function () { act('strata', 'remove_strata'); });
  byId('engineJobCancel').addEventListener('click', function () { act('llama', 'cancel'); });

  // ------------------------------------------------------------ the extra arguments
  //
  // With Strata as the engine, each argument in the field is underlined by what became of it,
  // and says so under the pointer. The marks lie over the field and take no pointer of their
  // own, so the field is typed in as before.
  var extra = byId('mExtra');
  var remaps = [];
  var marks = null;
  var tip = null;
  var turn = 0;
  var WHAT = { mapped: 'Told to Strata as', strata: 'Strata\u2019s own', covered: 'Nothing to tell Strata',
    dropped: 'Not applied' };

  function setUp() {
    if (marks || !extra) { return !!marks; }
    var style = document.createElement('style');
    style.textContent = '.extra-wrap { position: relative; display: block; width: 100%; }'
      + '.extra-wrap > textarea { width: 100%; }'
      + '.extra-marks { position: absolute; left: 0; top: 0; overflow: hidden; pointer-events: none;'
      + ' white-space: pre-wrap; overflow-wrap: break-word; color: transparent; border-style: solid;'
      + ' border-color: transparent; box-sizing: border-box; }'
      + '.extra-mark { border-radius: 3px; text-decoration-thickness: 2px; text-underline-offset: 3px; }'
      + '.extra-mark.mapped { background: color-mix(in srgb, var(--accent) 16%, transparent);'
      + ' text-decoration: underline solid var(--accent); }'
      + '.extra-mark.strata { text-decoration: underline dotted var(--accent); }'
      + '.extra-mark.covered { text-decoration: underline dotted var(--dim); }'
      + '.extra-mark.dropped { text-decoration: underline wavy #d9534f; }'
      + '.extra-tip { position: fixed; z-index: 200; max-width: min(380px, 92vw); padding: 8px 10px;'
      + ' border: 1px solid var(--line-strong); border-radius: 9px; background: var(--surface-2);'
      + ' color: var(--text); box-shadow: var(--shadow); font-size: 12px; line-height: 1.5;'
      + ' pointer-events: none; overflow-wrap: anywhere; }'
      + '.extra-tip code { font-size: 11.5px; } .extra-tip .extra-values { color: var(--dim); margin-top: 4px; }';
    document.head.appendChild(style);
    var wrap = document.createElement('span');
    wrap.className = 'extra-wrap';
    extra.parentNode.insertBefore(wrap, extra);
    wrap.appendChild(extra);
    marks = document.createElement('div');
    marks.className = 'extra-marks';
    marks.setAttribute('aria-hidden', 'true');
    wrap.appendChild(marks);
    tip = document.createElement('div');
    tip.className = 'extra-tip hidden';
    tip.id = 'extraTip';
    tip.setAttribute('role', 'tooltip');
    document.body.appendChild(tip);
    extra.addEventListener('scroll', place);
    extra.addEventListener('input', function () { hideTip(); drawMarks(); });
    extra.addEventListener('mousemove', point);
    extra.addEventListener('click', point);
    extra.addEventListener('mouseleave', hideTip);
    extra.addEventListener('keyup', atCaret);
    extra.addEventListener('blur', hideTip);
    if (window.ResizeObserver) { new ResizeObserver(place).observe(extra); }
    return true;
  }

  // The marks lie exactly on the words of the field.
  function place() {
    if (!marks) { return; }
    var look = window.getComputedStyle(extra);
    ['fontFamily', 'fontSize', 'fontWeight', 'fontStyle', 'letterSpacing', 'wordSpacing', 'lineHeight',
      'textIndent', 'textTransform', 'tabSize', 'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft',
      'borderTopWidth', 'borderRightWidth', 'borderBottomWidth', 'borderLeftWidth'].forEach(function (name) {
      marks.style[name] = look[name];
    });
    marks.style.left = extra.offsetLeft + 'px';
    marks.style.top = extra.offsetTop + 'px';
    // A scroll bar of the field takes from the width its words are set in.
    var bars = extra.offsetWidth - extra.clientWidth
      - parseFloat(look.borderLeftWidth) - parseFloat(look.borderRightWidth);
    marks.style.width = (extra.offsetWidth - Math.max(0, bars)) + 'px';
    marks.style.height = extra.offsetHeight + 'px';
    marks.scrollTop = extra.scrollTop;
  }

  function drawMarks() {
    if (!marks) { return; }
    var text = extra.value;
    var made = document.createDocumentFragment();
    var from = 0;
    remaps.forEach(function (one, n) {
      var at = text.indexOf(one.text, from);
      if (at < 0) { return; }
      made.appendChild(document.createTextNode(text.slice(from, at)));
      var span = document.createElement('span');
      span.className = 'extra-mark ' + one.kind;
      span.dataset.n = n;
      span.textContent = one.text;
      made.appendChild(span);
      from = at + one.text.length;
    });
    made.appendChild(document.createTextNode(text.slice(from) + '\u200b'));
    marks.replaceChildren(made);
    place();
  }

  function hideTip() { if (tip) { tip.classList.add('hidden'); extra.removeAttribute('aria-describedby'); } }

  function showTip(span, x, y) {
    var one = remaps[+span.dataset.n];
    if (!one) { hideTip(); return; }
    var head = document.createElement('div');
    var typed = document.createElement('code');
    typed.textContent = one.text;
    head.appendChild(typed);
    var said = document.createElement('div');
    if (one.kind === 'mapped') {
      said.appendChild(document.createTextNode('Strata: '));
      var to = document.createElement('code');
      to.textContent = one.to;
      said.appendChild(to);
    } else {
      said.textContent = WHAT[one.kind] + ': ' + one.to.replace(/^left out: /, '');
    }
    var values = document.createElement('div');
    values.className = 'extra-values';
    values.textContent = one.values ? 'Takes: ' + one.values : '';
    tip.replaceChildren(head, said, values);
    tip.classList.remove('hidden');
    extra.setAttribute('aria-describedby', 'extraTip');
    var box = tip.getBoundingClientRect();
    tip.style.left = Math.max(6, Math.min(x + 12, window.innerWidth - box.width - 6)) + 'px';
    tip.style.top = (y + 18 + box.height > window.innerHeight ? y - box.height - 12 : y + 18) + 'px';
  }

  function markAt(x, y) {
    var found = null;
    marks.querySelectorAll('.extra-mark').forEach(function (span) {
      Array.prototype.forEach.call(span.getClientRects(), function (r) {
        if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom + 4) { found = span; }
      });
    });
    return found;
  }

  function point(event) {
    var span = markAt(event.clientX, event.clientY);
    if (span) { showTip(span, event.clientX, event.clientY); } else { hideTip(); }
  }

  // With the keys alone, the argument the caret is in says what became of it.
  function atCaret(event) {
    if (!/^(Arrow|Home|End)/.test(event.key)) { return; }
    var caret = extra.selectionStart;
    var from = 0;
    var spans = marks.querySelectorAll('.extra-mark');
    for (var i = 0; i < spans.length; i++) {
      var at = extra.value.indexOf(spans[i].textContent, from);
      from = at + spans[i].textContent.length;
      if (caret >= at && caret <= from) {
        var r = spans[i].getBoundingClientRect();
        showTip(spans[i], r.left, r.bottom - 12);
        return;
      }
    }
    hideTip();
  }

  // ------------------------------------------------------------ the search over the arguments
  //
  // Every argument of the engine chosen in the Model tab, as the installed engine lists them. The
  // pointer or the arrow keys show the whole of one; a click or Enter puts it in the field.
  var shelf = byId('argFind');
  var hunt = null;          // the parts of the search, once they are made
  var list = { key: '', at: 0, arguments: [], problem: '', note: '' };
  var rows = [];            // the rows that show, in order
  var here = -1;            // the row that is pointed at
  var ENGINES = { '': 'llama.cpp', strata: 'Strata', autumn: 'Autumn Engine' };

  function part(kind, name, text) {
    var node = document.createElement(kind);
    if (name) { node.className = name; }
    if (text) { node.textContent = text; }
    return node;
  }

  function setUpSearch() {
    if (hunt || !shelf || !extra) { return !!hunt; }
    var style = document.createElement('style');
    style.textContent = '#argFind > .lbl, #argFind > .sub { grid-column: 1 / -1; max-width: 520px; }'
      + '.arg-find { flex: 1 1 auto; min-width: 0; }'
      + '.arg-top { display: flex; align-items: center; gap: 9px; }'
      + '.arg-top .txt { flex: 1 1 auto; min-width: 0; }'
      + '.arg-count { flex: 0 0 auto; font-size: 11.5px; color: var(--dim); font-variant-numeric: tabular-nums; }'
      + '.arg-list { margin-top: 8px; max-height: 264px; overflow: auto; border: 1px solid var(--line);'
      + ' border-radius: var(--r-s); background: var(--surface); scrollbar-width: thin; }'
      + '.arg-head { position: sticky; top: 0; padding: 6px 11px; font-size: 11px; font-weight: 650;'
      + ' color: var(--dim); background: var(--surface-2); border-bottom: 1px solid var(--line); }'
      + '.arg-row { content-visibility: auto; contain-intrinsic-size: auto 48px; padding: 6px 11px; cursor: pointer; border-bottom: 1px solid var(--line-soft); }'
      + '.arg-row:last-child { border-bottom: 0; }'
      + '.arg-row.on { background: var(--hover); }'
      + '.arg-row.fixed { cursor: default; }'
      + '.arg-row.fixed .arg-name { color: var(--dim); }'
      + '.arg-name { font-size: 12px; overflow-wrap: anywhere; }'
      + '.arg-name .arg-value { color: var(--dim); }'
      + '.arg-line { font-size: 11.5px; line-height: 1.45; color: var(--dim); overflow: hidden;'
      + ' white-space: nowrap; text-overflow: ellipsis; }'
      + '.arg-none { padding: 14px 11px; font-size: 12.5px; color: var(--dim); }'
      + '.arg-note { margin-top: 6px; font-size: 11.5px; color: var(--dim); }'
      + '.extra-tip.arg-tip { max-width: min(460px, 92vw); max-height: 70vh; overflow: hidden; }'
      + '.arg-tip .arg-about { margin-top: 5px; white-space: pre-line; }'
      + '.arg-tip dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 3px 10px; margin: 7px 0 0; }'
      + '.arg-tip dt { color: var(--dim); } .arg-tip dd { margin: 0; }'
      + '.arg-tip .arg-also { margin-top: 6px; color: var(--dim); }';
    document.head.appendChild(style);
    hunt = { box: part('div', 'arg-find'), top: part('div', 'arg-top'), text: part('input', 'txt'),
      count: part('span', 'arg-count'), list: part('div', 'arg-list'), note: part('div', 'arg-note'),
      tip: part('div', 'extra-tip arg-tip hidden') };
    hunt.text.id = 'argText';
    hunt.text.type = 'text';
    hunt.text.placeholder = 'Search by name or by what it does';
    hunt.text.spellcheck = false;
    hunt.text.autocomplete = 'off';
    hunt.text.setAttribute('role', 'combobox');
    hunt.text.setAttribute('aria-expanded', 'true');
    hunt.text.setAttribute('aria-controls', 'argList');
    hunt.text.setAttribute('aria-label', 'Search the arguments of the engine');
    hunt.count.setAttribute('role', 'status');
    hunt.list.id = 'argList';
    hunt.list.setAttribute('role', 'listbox');
    hunt.list.setAttribute('aria-label', 'Arguments of the engine');
    hunt.tip.id = 'argTip';
    hunt.tip.setAttribute('role', 'tooltip');
    hunt.top.append(hunt.text, hunt.count);
    hunt.box.append(hunt.top, hunt.list, hunt.note);
    shelf.querySelector('.ctl').appendChild(hunt.box);
    document.body.appendChild(hunt.tip);
    hunt.text.addEventListener('input', drawList);
    hunt.text.addEventListener('keydown', huntKey);
    hunt.text.addEventListener('blur', leave);
    // Escape clears the search first, and only then closes the settings, whose own listener is on the
    // document and would come before one of the field.
    window.addEventListener('keydown', function (event) {
      if (event.key !== 'Escape' || event.target !== hunt.text || (here < 0 && !hunt.text.value)) { return; }
      event.preventDefault();
      event.stopPropagation();
      if (here >= 0) { leave(); } else { hunt.text.value = ''; drawList(); }
    }, true);
    hunt.list.addEventListener('pointermove', function (event) {
      if (event.pointerType === 'touch') { return; }
      var row = event.target.closest('.arg-row');
      if (row) { stand(rows.indexOf(row), event); } else { leave(); }
    });
    hunt.list.addEventListener('pointerleave', function (event) {
      if (event.pointerType !== 'touch') { leave(); }
    });
    hunt.list.addEventListener('scroll', function () { hunt.tip.classList.add('hidden'); });
    // A finger cannot point: the first touch of a row shows it, and the second adds it.
    var touch = false;
    hunt.list.addEventListener('pointerdown', function (event) { touch = event.pointerType === 'touch'; });
    hunt.list.addEventListener('click', function (event) {
      var row = event.target.closest('.arg-row');
      if (!row) { return; }
      var n = rows.indexOf(row);
      if (touch && (here !== n || hunt.tip.classList.contains('hidden'))) { stand(n, null, true); return; }
      add(list.arguments[+row.dataset.n]);
    });
    document.addEventListener('pointerdown', function (event) {
      if (!hunt.box.contains(event.target)) { leave(); }
    });
    return true;
  }

  function leave() {
    if (rows[here]) { rows[here].classList.remove('on'); rows[here].setAttribute('aria-selected', 'false'); }
    here = -1;
    hunt.tip.classList.add('hidden');
    hunt.text.removeAttribute('aria-activedescendant');
  }

  function huntKey(event) {
    var step = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[event.key];
    if (step && rows.length) {
      event.preventDefault();
      var to = here < 0 ? (step > 0 ? 0 : rows.length - 1) : Math.max(0, Math.min(rows.length - 1, here + step));
      rows[to].scrollIntoView({ block: 'nearest' });
      // The scrolling puts the words of a row away, which is only for a row that was pointed at.
      window.requestAnimationFrame(function () { window.requestAnimationFrame(function () { stand(to, null); }); });
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      var row = rows[here] || (rows.length === 1 ? rows[0] : null);
      if (row) { add(list.arguments[+row.dataset.n]); }
      return;
    }
  }

  function pair(into, name, node) {
    into.appendChild(part('dt', '', name));
    var said = part('dd');
    said.appendChild(node);
    into.appendChild(said);
  }

  // Point at a row: light it, and say all there is to say of its argument beside it.
  function stand(n, event, touched) {
    var row = rows[n];
    if (!row) { return; }
    if (n !== here) {
      leave();
      here = n;
      row.classList.add('on');
      row.setAttribute('aria-selected', 'true');
      hunt.text.setAttribute('aria-activedescendant', row.id);
    }
    if (hunt.tip.classList.contains('hidden') || hunt.tip.dataset.n !== row.dataset.n) {
      var one = list.arguments[+row.dataset.n];
      var head = part('div');
      head.appendChild(part('code', '', one.names.join(', ') + (one.value ? ' ' + one.value : '')));
      var facts = part('dl');
      pair(facts, 'Takes', document.createTextNode(one.takes));
      if (one.insert) { pair(facts, 'Adds', part('code', '', one.insert.trim() + (/[ =]$/.test(one.insert) ? '\u2026' : ''))); }
      hunt.tip.replaceChildren(head);
      if (one.about) { hunt.tip.appendChild(part('div', 'arg-about', one.about)); }
      hunt.tip.appendChild(facts);
      if (one.note) { hunt.tip.appendChild(part('div', 'arg-also', one.note)); }
      if (touched && one.insert) { hunt.tip.appendChild(part('div', 'arg-also', 'Touch it again to add it.')); }
      hunt.tip.dataset.n = row.dataset.n;
      hunt.tip.classList.remove('hidden');
    }
    // Under the row, or over it where there is no room, so that no row beside it is hidden for long.
    // It is measured at the left edge, where nothing makes it narrower than it will be.
    hunt.tip.style.left = '0px';
    var at = row.getBoundingClientRect();
    var box = hunt.tip.getBoundingClientRect();
    var left = event ? event.clientX + 14 : at.left + 24;
    hunt.tip.style.left = Math.max(6, Math.min(left, window.innerWidth - box.width - 6)) + 'px';
    var under = at.bottom + 6;
    var top = under + box.height <= window.innerHeight - 6 ? under : at.top - box.height - 6;
    hunt.tip.style.top = Math.max(6, top) + 'px';
  }

  // How well an argument answers the words looked for: 0 is not at all. Its names come before what it does.
  function answers(one, words) {
    var names = one.names.join(' ').toLowerCase();
    var said = (one.about + ' ' + one.takes + ' ' + one.note).toLowerCase();
    var best = 4;
    for (var i = 0; i < words.length; i++) {
      var word = words[i];
      var bare = word.replace(/^-+/, '');
      var score = one.names.some(function (name) {
        return name.toLowerCase() === word || (bare === word && name.toLowerCase().replace(/^-+/, '') === word);
      }) ? 4
        : one.names.some(function (name) { return name.toLowerCase().replace(/^-+/, '').indexOf(bare) === 0; }) ? 3
          : names.indexOf(word) >= 0 ? 2 : said.indexOf(word) >= 0 ? 1 : 0;
      if (!score) { return 0; }
      best = Math.min(best, score);
    }
    return best;
  }

  function drawList() {
    leave();
    var words = hunt.text.value.toLowerCase().split(/\s+/).filter(function (word) { return word.replace(/^-+/, ''); });
    var found = [];
    list.arguments.forEach(function (one, n) {
      var score = words.length ? answers(one, words) : 1;
      if (score) { found.push({ one: one, n: n, score: score }); }
    });
    // The best first; those alike keep the order of the engine.
    if (words.length) { found.sort(function (a, b) { return b.score - a.score || a.n - b.n; }); }
    var made = document.createDocumentFragment();
    var group = null;
    rows = [];
    found.forEach(function (hit) {
      if (!words.length && hit.one.group !== group) {
        group = hit.one.group;
        var title = part('div', 'arg-head', group);
        title.setAttribute('role', 'presentation');
        made.appendChild(title);
      }
      var row = part('div', 'arg-row' + (hit.one.insert ? '' : ' fixed'));
      row.id = 'argRow' + hit.n;
      row.dataset.n = hit.n;
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', 'false');
      if (!hit.one.insert) { row.setAttribute('aria-disabled', 'true'); }
      var name = part('div', 'arg-name');
      name.appendChild(part('code', '', hit.one.names.join(', ')));
      if (hit.one.value) { name.appendChild(part('code', 'arg-value', ' ' + hit.one.value)); }
      row.append(name, part('div', 'arg-line', hit.one.about.split('\n')[0] || hit.one.note));
      made.appendChild(row);
      rows.push(row);
    });
    var name = ENGINES[list.engine || ''] || 'the engine';
    if (!rows.length) {
      made.appendChild(part('div', 'arg-none', list.problem ? list.problem + '.'
        : !list.arguments.length ? 'Reading the arguments of ' + name + '\u2026'
          : 'No argument of ' + name + ' matches \u201c' + hunt.text.value.trim() + '\u201d.'));
    }
    hunt.list.replaceChildren(made);
    hunt.list.scrollTop = 0;
    hunt.count.textContent = !list.arguments.length ? ''
      : words.length ? rows.length + ' of ' + list.arguments.length : list.arguments.length + ' arguments';
    hunt.note.textContent = list.arguments.length ? list.note : '';
  }

  // Put an argument at the end of the field, with the caret where its value goes. One that is there
  // already is not put in twice: its value is marked instead, unless it may be given several times.
  function add(one) {
    if (!one || !one.insert) { return; }
    leave();
    var text = extra.value;
    var many = one.names.indexOf('--set') >= 0
      || /again for|repeat for each|more than once|multiple times|several times/i.test(one.about);
    var open = /[ =]$/.test(one.insert);
    // Any of its names will do, for one that is written by its name alone.
    var ways = one.insert.indexOf('--set ') === 0 ? [one.insert.replace(/=.*$/, '=')]
      : one.names.map(function (name) { return name; });
    var held = null;
    if (!many) {
      ways.forEach(function (way) {
        var safe = way.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/ /, '\\s+');
        var hit = new RegExp('(^|\\s)(' + safe + ')' + (/=$/.test(way) ? '' : '(?=[\\s=]|$)')).exec(text);
        if (hit && !held) { held = { from: hit.index + hit[1].length, to: hit.index + hit[0].length }; }
      });
    }
    extra.focus();
    if (held) {
      var rest = /^(?:\s+|=)?("[^"]*"|'[^']*'|\S+)?/.exec(text.slice(held.to));
      var value = open && rest[1] && !/^--?[a-z]/i.test(rest[1]) ? rest[1] : '';
      var end = held.to + (value ? rest[0].length : 0);
      extra.setSelectionRange(value ? end - value.length : held.from, end);
      return;
    }
    var gap = text && !/\s$/.test(text) ? ' ' : '';
    extra.value = text + gap + one.insert;
    extra.setSelectionRange(extra.value.length, extra.value.length);
    extra.scrollTop = extra.scrollHeight;
    extra.dispatchEvent(new Event('input', { bubbles: true }));
  }

  // Read the list of an engine for a model. It is read again when either changes, when it could not
  // be read, and now and then, for an engine that was updated meanwhile.
  function readArguments(id, engine, ask) {
    if (!setUpSearch()) { return; }
    engine = engine || '';
    var key = engine + '\n' + id;
    var same = key === list.key;
    if (same && (list.asking || (!list.problem && Date.now() - list.at < 60000) || Date.now() - list.at < 3000)) { return; }
    if (!same) {
      list = { key: key, engine: engine, at: 0, arguments: [], problem: '', note: '' };
      drawList();
    }
    var mine = list;
    mine.asking = true;
    var done = function (answer) {
      mine.asking = false;
      mine.at = Date.now();
      if (mine !== list) { return; }
      var got = answer && Array.isArray(answer.arguments) ? answer : { arguments: [], problem: 'The arguments could not be read' };
      if (same && JSON.stringify(got.arguments) === JSON.stringify(mine.arguments) && (got.problem || '') === mine.problem) { return; }
      mine.arguments = got.arguments;
      mine.problem = got.problem || '';
      mine.note = got.note || '';
      drawList();
    };
    Promise.resolve(ask({ id: id, engine: engine })).then(done, function () { done(null); });
  }

  // ------------------------------------------------------------ the n-gram/lookup table
  //
  // One field for the engines, in the words of the one chosen. A model keeps a value for each,
  // so changing the engine and back loses nothing.
  var TABLE = {
    '': { key: 'table_offload', words: 'Whether the table some models have stays on the disk (-lzm). On '
        + 'reads it as it is needed, Auto does so only when it is over 4 GiB, Off loads it whole.',
      values: [['on', 'On'], ['auto', 'Auto'], ['off', 'Off']] },
    strata: { key: 'strata_table_offload', words: 'How the table some models have is read (--ple-io). '
        + 'Direct reads it from the SSD as it is needed, Mmap maps the file, RAM locks the whole table '
        + 'in memory.',
      values: [['direct', 'Direct'], ['mmap', 'Mmap'], ['ram', 'RAM']] },
    autumn: { key: 'autumn_table_offload', words: 'Whether the table some models have stays on the disk '
        + '(--offload-ngram-table). On reads it from the SSD as it is needed, Off holds it in memory when it fits.',
      values: [['on', 'On'], ['off', 'Off']] }
  };
  function tableOf() {
    var engine = byId('mEngine').value;
    return TABLE[engine] ? engine : '';
  }

  function drawTable(s) {
    var field = byId('mTable');
    var engine = tableOf();
    var one = TABLE[engine];
    field.replaceChildren.apply(field, one.values.map(function (value) {
      var option = document.createElement('option');
      option.value = value[0];
      option.textContent = value[1];
      return option;
    }));
    var held = s[one.key];
    field.value = one.values.some(function (value) { return value[0] === held; }) ? held : one.values[0][0];
    field.dataset.engine = engine;
    byId('mTableWords').textContent = one.words;
  }

  // ------------------------------------------------------------ the load mode
  //
  // The list of the program for llama.cpp, kept as a place in it. Autumn Engine has its own words,
  // kept apart, so changing the engine and back loses nothing. Strata has none: its row is greyed out.
  var LOADS = [['auto', 'auto'], ['none', 'none'], ['mmap', 'mmap'], ['mlock', 'mlock'],
    ['mmap+mlock', 'mmap+mlock'], ['dio', 'directio']];
  var loadNames = [];
  function drawLoad(s) {
    var field = byId('mLoad');
    var autumn = byId('mEngine').value === 'autumn';
    var values = autumn ? LOADS : loadNames.map(function (name, at) { return [String(at), name]; });
    field.replaceChildren.apply(field, values.map(function (value) {
      var option = document.createElement('option');
      option.value = value[0];
      option.textContent = value[1];
      return option;
    }));
    var held = autumn ? s.autumn_load_mode : String(s.load_index || 0);
    field.value = values.some(function (value) { return value[0] === held; }) ? held : (values[0] || [''])[0];
    field.dataset.engine = autumn ? 'autumn' : '';
    byId('mLoadWords').textContent = autumn
      ? 'Where the parts of the model that do not fit on the cards are kept (--load-mode). Auto holds them in memory '
        + 'when they fit beside your other programs, and otherwise reads the rarely used ones from the SSD as they '
        + 'are needed, which is what directio always does.'
      : 'Loads the model into memory, from disk, or both.';
  }

  window.autumnEngines = {
    table: drawTable,
    loads: function (s, names) {
      loadNames = names;
      drawLoad(s);
    },
    // As readTable: into the value of the engine the field shows, and then shown for the one chosen.
    readLoad: function (s) {
      var field = byId('mLoad');
      var shows = field.dataset.engine;
      if (shows === undefined) { return; }
      if (shows === 'autumn') { s.autumn_load_mode = field.value; }
      else { s.load_index = parseInt(field.value, 10) || 0; }
      if (shows !== (byId('mEngine').value === 'autumn' ? 'autumn' : '')) { drawLoad(s); }
    },
    arguments: readArguments,
    // The field is read into the value of the engine it shows, and then shown for the engine
    // chosen, which may have changed since.
    readTable: function (s) {
      var field = byId('mTable');
      var shows = field.dataset.engine;
      if (shows === undefined) { return; }
      s[TABLE[shows].key] = field.value;
      if (shows !== tableOf()) { drawTable(s); }
    },
    // Ask what becomes of the extra arguments and underline them by it. `ask` gives nothing for
    // a model on llama.cpp.
    explain: function (ask) {
      if (!setUp()) { return; }
      var mine = ++turn;
      Promise.resolve(ask()).then(function (answer) {
        if (mine !== turn) { return; }
        remaps = Array.isArray(answer) ? answer : [];
        drawMarks();
      }, function () {});
    },
    // Fill the fields from the settings, as the Program tab is opened.
    load: function (cfg) {
      held = cfg;
      chosen = false;
      refusal = { llama: '', strata: '', autumn: '' };
      byId('fLlamaSource').value = cfg.llama_source || (seen && !seen.llama.managed ? 'custom' : 'managed');
      byId('fLlamaBackend').value = cfg.llama_backend === 'auto' ? '' : (cfg.llama_backend || '');
      byId('fLlamaAuto').checked = cfg.llama_auto_update !== false;
      byId('fStrataData').value = cfg.strata_data_dir || '';
      byId('fAutumnDir').value = cfg.autumn_engine_dir || '';
      draw();
      refresh().then(function () {
        // The newest versions are asked for now and then, not at every look.
        if (!seen || Date.now() - looked < 600000) { return; }
        if (!seen.llama.installed && !seen.strata.installed) { return; }
        looked = Date.now();
        Promise.resolve(tell('check')).then(function () { window.setTimeout(refresh, 4000); });
      });
    },
    // Put the fields back into the settings that are about to be saved.
    read: function (cfg) {
      if (!held) { return; }
      if (chosen) { cfg.llama_source = byId('fLlamaSource').value; }
      cfg.llama_backend = byId('fLlamaBackend').value;
      cfg.llama_auto_update = byId('fLlamaAuto').checked;
      cfg.strata_data_dir = byId('fStrataData').value;
      cfg.autumn_engine_dir = byId('fAutumnDir').value.trim();
    },
    // The choice of Autumn Engine under Engine in the Model tab: there when the program offers it. A
    // model that is set to it while it is not offered shows it greyed out, so saving the tab does not
    // move the model to another engine unasked.
    offer: function (offered, engine) {
      autumnOffered = offered;
      var field = byId('mEngine');
      var option = field.querySelector('option[value="autumn"]');
      if (!offered && engine !== 'autumn') {
        if (option) { option.remove(); }
        return;
      }
      if (!option) {
        option = document.createElement('option');
        option.value = 'autumn';
        field.appendChild(option);
      }
      option.disabled = !offered;
      option.textContent = offered ? 'Autumn Engine' : 'Autumn Engine (start Natter with --autumnengine)';
    },
    offered: function () { return autumnOffered; },
    // The folder llama.cpp is run from, in words.
    where: function (cfg) {
      if (seen && seen.llama.managed) {
        return seen.llama.installed ? seen.llama.installed.dir : 'not installed yet';
      }
      return cfg.llama_dir || 'no folder is set';
    },
    // The folder Strata is installed in, with what was compiled there, in words.
    whereStrata: function () {
      var strata = seen && seen.strata;
      if (!strata) { return 'not read yet'; }
      var made = strata.installed;
      if (!made) { return strata.unsupported || 'not installed'; }
      return strata.folder + ' (' + made.backend + ', ' + String(made.commit).slice(0, 7) + ')';
    }
  };
})();
