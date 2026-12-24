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

  // ------------------------------------------------------------ the n-gram/lookup table
  //
  // One field for both engines, in the words of the one chosen. A model keeps a value for each,
  // so changing the engine and back loses nothing.
  var TABLE = {
    '': { key: 'table_offload', words: 'Whether the table some models have stays on the disk (-lzm). On '
        + 'reads it as it is needed, Auto does so only when it is over 4 GiB, Off loads it whole.',
      values: [['on', 'On'], ['auto', 'Auto'], ['off', 'Off']] },
    strata: { key: 'strata_table_offload', words: 'How the table some models have is read (--ple-io). '
        + 'Direct reads it from the SSD as it is needed, Mmap maps the file, RAM locks the whole table '
        + 'in memory.',
      values: [['direct', 'Direct'], ['mmap', 'Mmap'], ['ram', 'RAM']] }
  };

  function drawTable(s) {
    var field = byId('mTable');
    var engine = byId('mEngine').value === 'strata' ? 'strata' : '';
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

  window.autumnEngines = {
    table: drawTable,
    // The field is read into the value of the engine it shows, and then shown for the engine
    // chosen, which may have changed since.
    readTable: function (s) {
      var field = byId('mTable');
      var shows = field.dataset.engine;
      if (shows === undefined) { return; }
      s[TABLE[shows].key] = field.value;
      if (shows !== (byId('mEngine').value === 'strata' ? 'strata' : '')) { drawTable(s); }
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
