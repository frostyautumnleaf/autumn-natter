// Check the Loop adapter section of the Model tab: where it is, how it is filled from the
// settings of a model, that it is read back into the settings the tab saves, that it only works
// with Strata as the engine, and that a change of it asks for the command line again. The page
// is loaded as it is now, with no bridge and no engine, so the two pages are checked the same
// way and neither engine is run.
//
// node loop-adapter-check.js AN_PAGE=../web/page.html node loop-adapter-check.js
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
  var adapter = '/models/Qwen4-35B-A3B-Loop.safetensors';
  var settings = {
    ctx_size: 8192, kv_index: 1, load_index: 0, spec_index: 0, ctx_checkpoints: 32,
    cache_ram: 8192, cache_prompt: true, no_context_shift: false, temperature: 0.7,
    top_p: 0.95, top_k: 20, min_p: 0, repeat_penalty: 1, presence_penalty: 0,
    max_tokens: -1, seed: -1, draft_model: '', draft_tokens: 4, parallel: 1,
    batch_size: 512, ubatch_size: 128, vision: false, image_min_tokens: 0,
    image_max_tokens: 0, mmproj_cpu: false, reasoning_budget: -1,
    reasoning_message: '', split_mode: 'layer', chat_template: '', engine: 'strata',
    loop_adapter: adapter, extra_args: '', vram_budget: 90, gpu_enabled: [true]
  };
  var gpus = [{ name: 'A card', memory_text: '12 GiB', memory_mb: 12288, is_offload: true }];
  var previews = [];
  var held = JSON.parse(JSON.stringify(settings));

  var answer = function (name, body) {
    if (name === 'model_settings') {
      return {
        name: 'One', kind: 'q8_0', settings: JSON.parse(JSON.stringify(held)),
        kinds: ['f16', 'q8_0'], loads: ['auto', 'mmap'], specs: ['none', 'draft'],
        gpus: gpus, presets: []
      };
    }
    if (name === 'preview_command') {
      previews.push((body && body.settings) ? body.settings : {});
      return 'strata launch';
    }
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

  cur = { model: { id: '/models/one.gguf', name: 'One' }, dark: false };
  openSettings('model');
  await wait(150);

  var box = by('mLoop');
  if (!box) { return ['the tab holds no field of the loop adapter']; }
  if (!box.closest('#mForm')) { faults.push('the field is outside the form of the model'); }
  if (box.type !== 'text') { faults.push('the field is not a line of text'); }

  // Under a heading of its own, after the thinking budget and before the cards.
  var heads = Array.prototype.map.call(document.querySelectorAll('#mForm .sec'), function (n) { return n.textContent.trim(); });
  var at = heads.indexOf('Loop adapter');
  if (at < 0) { faults.push('no heading "Loop adapter"; the headings are ' + heads.join(', ')); }
  else if (heads.indexOf('Thinking') > at || heads.indexOf('Cards') < at) {
    faults.push('the heading is not between Thinking and Cards: ' + heads.join(', '));
  }

  // Filled from the settings, and read back whole.
  if (box.value !== adapter) { faults.push('the field holds "' + box.value + '", not the file of the settings'); }
  if (readModel().loop_adapter !== adapter) { faults.push('the settings read from the tab do not hold the file'); }

  // With Strata the field is on; with llama.cpp it is greyed out and cannot be typed in.
  if (box.disabled || box.closest('.fld').classList.contains('dim')) { faults.push('the field is off with Strata as the engine'); }
  by('mEngine').value = '';
  move('mEngine');
  await wait(60);
  if (!box.disabled || !box.closest('.fld').classList.contains('dim')) { faults.push('the field is on with llama.cpp as the engine'); }
  if (readModel().loop_adapter !== adapter) { faults.push('a field that is greyed out lost its file when the settings were read'); }
  by('mEngine').value = 'strata';
  move('mEngine');
  await wait(60);
  if (box.disabled) { faults.push('the field stayed off after Strata was chosen again'); }

  // Spaces around the path are dropped; an empty field is an empty setting; a change asks for the command line.
  var before = previews.length;
  box.value = '  /elsewhere/Loop.safetensors \n';
  move('mLoop');
  await wait(400);
  if (readModel().loop_adapter !== '/elsewhere/Loop.safetensors') { faults.push('the file was not trimmed: "' + readModel().loop_adapter + '"'); }
  if (previews.length <= before) { faults.push('a change of the field did not ask for the command line again'); }
  else if (previews[previews.length - 1].loop_adapter !== '/elsewhere/Loop.safetensors') {
    faults.push('the command line was asked for with "' + previews[previews.length - 1].loop_adapter + '"');
  }
  box.value = '';
  move('mLoop');
  await wait(50);
  if (readModel().loop_adapter !== '') { faults.push('an empty field is not an empty setting'); }

  // A model whose settings were written before the field existed shows it empty.
  delete held.loop_adapter;
  openSettings('model');
  await wait(150);
  if (by('mLoop').value !== '') { faults.push('a model with no word of the adapter shows "' + by('mLoop').value + '"'); }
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
  console.log('ok: the Loop adapter section of the Model tab');
})();
