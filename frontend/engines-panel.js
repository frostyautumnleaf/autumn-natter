// The engine controls of the Program tab: which llama.cpp is run, installing and updating it and
// Strata, and how an installation goes. Both pages hold the same markup and share this script.
(function () {
  'use strict';
  var native = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
  function byId(id) { return document.getElementById(id); }
  if (!byId('fLlamaSource')) { return; }

  var held = null;        // the settings the fields were filled from
  var seen = null;        // what the program last said of the engines
  var chosen = false;     // the user picked which llama.cpp to run
  var refusal = { llama: '', strata: '' };
  var timer = 0;
  var looked = 0;         // when the newest versions were last asked for

  function ask() {
    return native ? native('get_engines')
      : window.fetch('/api/engines', { cache: 'no-store' }).then(function (r) { return r.json(); });
  }
  function tell(op, backend) {
    var body = { op: op, backend: backend };
    return native ? native('action', { path: '/api/engines', body: body })
      : window.fetch('/api/engines', { method: 'POST', headers: { 'content-type': 'application/json' },
          body: JSON.stringify(body) }).then(function (r) { return r.json(); });
  }

  // Ask for one thing, and show why when it is refused.
  function act(engine, op) {
    refusal[engine] = '';
    Promise.resolve(tell(op, byId('fLlamaBackend').value)).then(function (answer) {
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
      refusal.strata
    ]);
    var add = byId('strataInstall');
    add.textContent = !there ? 'Install' : (strata.update ? 'Update' : 'Install again');
    add.disabled = job.running || !!strata.unsupported;
    byId('strataRemove').classList.toggle('hidden', !there);
    byId('strataRemove').disabled = job.running;

    var failed = !job.running && !!job.error;
    byId('engineJob').classList.toggle('hidden', !job.engine || !(job.running || failed));
    byId('engineJobName').textContent = (job.engine === 'strata' ? 'Strata' : 'llama.cpp')
      + (failed ? ' was not installed' : ' is being installed');
    byId('engineJobState').textContent = failed ? job.error
      : job.phase + (job.total ? ': ' + size(job.done) + ' of ' + size(job.total) : '');
    var lines = byId('engineJobLines');
    lines.textContent = (job.lines || []).join('\n');
    lines.scrollTop = lines.scrollHeight;
    byId('engineJobMore').classList.toggle('hidden', !(job.lines || []).length);
    byId('engineJobCancel').classList.toggle('hidden', !job.running);
  }

  byId('fLlamaSource').addEventListener('change', function () { chosen = true; draw(); });
  byId('llamaInstall').addEventListener('click', function () { act('llama', 'install_llama'); });
  byId('llamaRestore').addEventListener('click', function () { act('llama', 'restore_llama'); });
  byId('strataInstall').addEventListener('click', function () { act('strata', 'install_strata'); });
  byId('strataRemove').addEventListener('click', function () { act('strata', 'remove_strata'); });
  byId('engineJobCancel').addEventListener('click', function () { act('llama', 'cancel'); });

  window.autumnEngines = {
    // Fill the fields from the settings, as the Program tab is opened.
    load: function (cfg) {
      held = cfg;
      chosen = false;
      refusal = { llama: '', strata: '' };
      byId('fLlamaSource').value = cfg.llama_source || (seen && !seen.llama.managed ? 'custom' : 'managed');
      byId('fLlamaBackend').value = cfg.llama_backend === 'auto' ? '' : (cfg.llama_backend || '');
      byId('fLlamaAuto').checked = cfg.llama_auto_update !== false;
      byId('fStrataData').value = cfg.strata_data_dir || '';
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
    },
    // The folder llama.cpp is run from, in words.
    where: function (cfg) {
      if (seen && seen.llama.managed) {
        return seen.llama.installed ? seen.llama.installed.dir : 'not installed yet';
      }
      return cfg.llama_dir || 'no folder is set';
    }
  };
})();
