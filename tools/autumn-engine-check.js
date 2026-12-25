// Check the Autumn Engine choices of the pages: without --autumnengine the Model tab offers no such
// engine and the Program tab shows nothing of it; a model already set to it shows it greyed out, so
// saving the tab does not move it to another engine; with the flag it is a choice, it greys out the
// settings it has nothing like and takes a loop adapter, and the Program tab names the folder of the
// clone, reads it back into the settings and builds from it. The page is loaded as it is now, with
// no bridge and no engine, so the two pages are checked the same way and nothing is built or run.
//
// node autumn-engine-check.js     AN_PAGE=../web/page.html node autumn-engine-check.js
const path = require('path');
const puppeteer = require('puppeteer');

const PAGE = path.join(__dirname, '..', 'frontend', 'index.html');
const REMOTE = process.env.AN_PAGE ? path.resolve(process.env.AN_PAGE) : PAGE;

// The check itself, a function of the page. It is kept apart so that it can be run in any
// browser that has the page open.
// CHECK-BEGIN
async function check() {
  var faults = [];
  var wait = function (ms) { return new Promise(function (r) { setTimeout(r, ms); }); };
  var by = function (id) { return document.getElementById(id); };
  var move = function (id) {
    by(id).dispatchEvent(new Event('input', { bubbles: true }));
    by(id).dispatchEvent(new Event('change', { bubbles: true }));
  };
  var settings = {
    ctx_size: 524288, kv_index: 1, load_index: 1, spec_index: 11, ctx_checkpoints: 32,
    cache_ram: 8192, cache_prompt: true, no_context_shift: false, temperature: 1,
    top_p: 0.95, top_k: 20, min_p: 0, repeat_penalty: 1, presence_penalty: 0,
    max_tokens: -1, seed: -1, draft_model: '', draft_tokens: 2, parallel: 1,
    batch_size: 512, ubatch_size: 128, vision: true, image_min_tokens: 1024,
    image_max_tokens: 4096, mmproj_cpu: false, reasoning_budget: 4096,
    reasoning_message: '', split_mode: 'layer', chat_template: '', engine: 'strata',
    loop_adapter: '/models/Qwen4-35B-A3B-Loop.safetensors', extra_args: '', vram_budget: 95,
    gpu_enabled: [true, true, true]
  };
  var gpus = [0, 1, 2].map(function (n) {
    return { name: 'RTX 3060', device: 'CUDA' + n, memory_text: '12 GiB', memory_mb: 12288, is_offload: true };
  });
  var held = JSON.parse(JSON.stringify(settings));
  var cfg = { llama_source: 'managed', llama_backend: '', llama_auto_update: true, strata_data_dir: '',
    autumn_engine_dir: '/home/me/autumn-engine', models_dir: '/models' };
  var offered = false;
  var asked = [];
  var engines = function () {
    return {
      ok: true,
      llama: { managed: true, installed: null, previous: null, latest: null, update: false, found: false },
      strata: { unsupported: null, installed: null, folder: '/d/engines/strata', incomplete: false, update: false },
      autumn: offered
        ? { offered: true, dir: cfg.autumn_engine_dir, problem: null, needs: null, behind: null,
            built: { repo: '/home/me/autumn-engine', commit: '3cfac18a1b2c', arch: 'sm_86', nvcc: '/usr/local/cuda-13.5/bin/nvcc' },
            folder: '/d/engines/autumn' }
        : { offered: false },
      job: { engine: '', running: false, phase: '', done: 0, total: 0, lines: [], error: '' }
    };
  };

  var answer = function (name, body) {
    if (name === 'model_settings') {
      return {
        name: 'Swift', kind: 'q8_0', settings: JSON.parse(JSON.stringify(held)),
        kinds: ['f32', 'f16', 'bf16', 'q8_0'], loads: ['auto', 'mmap'],
        specs: ['none', 'draft-simple', 'draft-eagle3', 'draft-mtp', 'draft-dflash', 'draft-dspark', 'ngram-simple',
          'ngram-map-k', 'ngram-map-k4v', 'ngram-mod', 'ngram-cache', 'ngram-mod + MTP'],
        gpus: gpus, presets: []
      };
    }
    if (name === 'config') { return JSON.parse(JSON.stringify(cfg)); }
    if (name === 'repositories' || name === 'list_repositories') { return []; }
    if (name === 'engines') {
      if (body && body.op) { asked.push(body); return { ok: true }; }
      return engines();
    }
    if (name === 'preview_command') { return 'autumn-engine serve'; }
    if (name === 'explain_args') { return []; }
    if (name === 'state') { return { rev: 0, unchanged: true, generating: false }; }
    return { ok: true };
  };
  var route = function (where, body) {
    var clean = String(where).split('?')[0].replace(/^\/api\//, '');
    if (clean.indexOf('get_') === 0) { clean = clean.slice(4); }
    return answer(clean, body || {});
  };
  invoke = function (name, args) {
    if (name === 'action' && args && args.path) {
      return Promise.resolve(route(args.path, args.body || {}));
    }
    return Promise.resolve(route(name, args || {}));
  };
  ask = function (name, body) { return Promise.resolve(route(name, body || {})); };
  window.fetch = function (where, how) {
    var body = how && how.body ? JSON.parse(how.body) : {};
    var said = route(where, body);
    return Promise.resolve({ json: function () { return Promise.resolve(said); } });
  };
  var option = function () { return by('mEngine').querySelector('option[value="autumn"]'); };
  var shownRows = function () {
    return Array.prototype.filter.call(document.querySelectorAll('.autumn-only'), function (row) {
      return !row.classList.contains('hidden');
    }).length;
  };

  // Started without --autumnengine.
  cur = { model: { id: '/models/swift.gguf', name: 'Swift' }, dark: false, autumn_engine_offered: false };
  openSettings('model');
  await wait(150);
  if (option()) { faults.push('without the flag the Model tab offers Autumn Engine'); }
  openSettings('program');
  await wait(200);
  if (document.querySelectorAll('.autumn-only').length !== 2) { faults.push('the Program tab has no two rows of Autumn Engine'); }
  if (shownRows()) { faults.push('without the flag ' + shownRows() + ' rows of Autumn Engine show on the Program tab'); }
  var saved = {};
  window.autumnEngines.read(saved);
  if (saved.autumn_engine_dir !== cfg.autumn_engine_dir) { faults.push('the folder was not kept with the settings: "' + saved.autumn_engine_dir + '"'); }

  // A model set to it while it is not offered keeps its choice, which cannot be picked again.
  held.engine = 'autumn';
  mdlDirty = false;
  openSettings('model');
  await wait(150);
  if (!option()) { faults.push('a model set to Autumn Engine shows no such choice without the flag'); }
  else {
    if (!option().disabled) { faults.push('without the flag Autumn Engine can be chosen'); }
    if (option().textContent.indexOf('--autumnengine') < 0) { faults.push('the greyed choice does not say how to offer it: ' + option().textContent); }
    if (readModel().engine !== 'autumn') { faults.push('reading the tab moved the model to "' + readModel().engine + '"'); }
  }

  // Started with --autumnengine.
  offered = true;
  cur.autumn_engine_offered = true;
  held.engine = 'strata';
  mdlDirty = false;
  openSettings('model');
  await wait(150);
  if (!option() || option().disabled) { faults.push('with the flag Autumn Engine is no choice'); }
  else if (option().textContent !== 'Autumn Engine') { faults.push('the choice reads "' + option().textContent + '"'); }
  by('mEngine').value = 'autumn';
  move('mEngine');
  await wait(80);
  if (readModel().engine !== 'autumn') { faults.push('choosing it does not set the engine: ' + readModel().engine); }
  ['mKv', 'mBatch', 'mUbatch'].forEach(function (id) {
    if (!by(id).disabled || !by(id).closest('.fld').classList.contains('dim')) { faults.push(id + ' is not greyed out for Autumn Engine'); }
  });
  var tipNow = by('mKv').closest('.fld').getAttribute('data-tip') || by('mKv').closest('.fld').title;
  if (tipNow !== 'Autumn Engine has nothing like this setting') { faults.push('the KV type row says "' + tipNow + '"'); }
  if (by('mTable').disabled || [...by('mTable').options].map(function (o) { return o.value; }).join() !== 'on,off') { faults.push('the n-gram table is not On or Off for Autumn Engine'); }
  by('mTable').value = 'off';
  move('mTable');
  if (readModel().autumn_table_offload !== 'off') { faults.push('Off for the n-gram table is not kept: ' + readModel().autumn_table_offload); }
  // The load mode has the words of Autumn Engine, and the one of llama.cpp stays what it was.
  if (by('mLoad').disabled || [...by('mLoad').options].map(function (o) { return o.value; }).join() !== 'auto,none,mmap,mlock,mmap+mlock,dio') { faults.push('the load modes are not those of Autumn Engine'); }
  if (by('mLoad').value !== 'auto') { faults.push('the load mode starts at ' + by('mLoad').value); }
  by('mLoad').value = 'dio';
  move('mLoad');
  if (readModel().autumn_load_mode !== 'dio' || readModel().load_index !== 1) { faults.push('the load mode is not kept: ' + readModel().autumn_load_mode + ', ' + readModel().load_index); }
  by('mEngine').value = '';
  move('mEngine');
  if (readModel().load_index !== 1 || readModel().autumn_load_mode !== 'dio' || by('mLoad').options.length !== 2) { faults.push('back on llama.cpp the load mode is ' + readModel().load_index + ' of ' + by('mLoad').options.length); }
  by('mEngine').value = 'autumn';
  move('mEngine');
  if (readModel().autumn_load_mode !== 'dio' || by('mLoad').value !== 'dio') { faults.push('the load mode of Autumn Engine is forgotten: ' + by('mLoad').value); }
  ['mCtx', 'mTemp', 'mTopK', 'mSpec', 'mDraftTokens', 'mBudget', 'mLoop', 'mTemplate', 'mExtra'].forEach(function (id) {
    if (by(id).disabled) { faults.push(id + ' is greyed out for Autumn Engine'); }
  });
  by('mEngine').value = '';
  move('mEngine');
  await wait(80);
  if (by('mKv').disabled) { faults.push('the KV type stayed greyed out with llama.cpp'); }
  if (!by('mLoop').disabled) { faults.push('the loop adapter is on with llama.cpp'); }
  var tipOf = function (id) { var row = by(id).closest('.fld'); return row.getAttribute('data-tip') || row.title || ''; };
  if (tipOf('mLoop').indexOf('Autumn Engine') < 0) { faults.push('the loop adapter does not say Autumn Engine runs one: ' + tipOf('mLoop')); }
  if (tipOf('mKv')) { faults.push('the KV type still says "' + tipOf('mKv') + '" with llama.cpp'); }

  progDirty = false;
  openSettings('program');
  await wait(250);
  if (shownRows() !== 2) { faults.push('with the flag ' + shownRows() + ' of the two rows of Autumn Engine show'); }
  if (by('fAutumnDir').value !== cfg.autumn_engine_dir) { faults.push('the folder field holds "' + by('fAutumnDir').value + '"'); }
  var state = by('autumnState').textContent;
  if (state.indexOf('3cfac18a1b2c') < 0 || state.indexOf('sm_86') < 0) { faults.push('the state does not name the build: ' + state); }
  if (by('autumnBuild').textContent !== 'Build again' || by('autumnBuild').disabled) { faults.push('the button reads "' + by('autumnBuild').textContent + '", disabled ' + by('autumnBuild').disabled); }
  by('fAutumnDir').value = '/srv/clones/autumn-engine';
  move('fAutumnDir');
  by('autumnBuild').click();
  await wait(100);
  var build = asked.filter(function (one) { return one.op === 'build_autumn'; });
  if (build.length !== 1) { faults.push('Build asked ' + build.length + ' times'); }
  else if (build[0].dir !== '/srv/clones/autumn-engine') { faults.push('Build named the folder "' + build[0].dir + '"'); }
  saved = {};
  window.autumnEngines.read(saved);
  if (saved.autumn_engine_dir !== '/srv/clones/autumn-engine') { faults.push('the typed folder is not read into the settings'); }
  by('fAutumnDir').value = '';
  move('fAutumnDir');
  await wait(50);
  if (!by('autumnBuild').disabled) { faults.push('Build can be pressed with no folder named'); }
  return faults;
}
// CHECK-END

(async () => {
  const shell = process.env.AN_SHELL_BIN;
  const browser = await puppeteer.launch({
    headless: 'shell',
    executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu']
  });
  const page = await browser.newPage();
  await page.setViewport({ width: 1180, height: 1100 });
  await page.goto('file://' + REMOTE);
  const faults = await page.evaluate(check);
  await browser.close();
  if (faults.length) {
    console.log('FAULTS:\n' + faults.join('\n'));
    process.exit(1);
  }
  console.log('autumn engine: all checks pass');
})();
