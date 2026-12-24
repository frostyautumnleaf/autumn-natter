// Check the search over the arguments of an engine, under the extra arguments of the Model tab: it lists
// the arguments of the engine that is chosen and changes with it, finds them by name and by what they do,
// says under the pointer and with the arrow keys what one does and which values it takes, and puts one in
// the field with a click or Enter, with the caret where its value goes. The page is loaded as it is now,
// with no bridge and no engine, so the two pages are checked the same way.
//
// node arguments-check.js     AN_PAGE=../web/page.html node arguments-check.js
//   AN_LISTS=folder holds llama.json, strata.json and autumn.json to use in place of the small lists here
//   (the test `whole_lists` of src/arguments.rs writes them). AN_OUT=folder writes pictures; AN_THEME=name
//   draws them in a theme, AN_SIZE=390x800 in another size.
const fs = require('fs');
const path = require('path');
const puppeteer = require('puppeteer');

const PAGE = path.join(__dirname, '..', 'frontend', 'index.html');
const REMOTE = process.env.AN_PAGE ? path.resolve(process.env.AN_PAGE) : PAGE;
const OUT = process.env.AN_OUT;

function one(names, value, takes, about, group, insert, note) {
  return { names, value, takes, about, group, insert, note: note || '' };
}
const SMALL = {
  '': [
    one(['-t', '--threads'], 'N', 'a number', 'number of CPU threads to use during generation (default: -1)', 'General', '--threads '),
    one(['--swa-full'], '', 'no value', 'use full-size SWA cache', 'General', '--swa-full'),
    one(['--port'], 'PORT', 'a number', 'port to listen', 'Server', '', 'Natter sets this itself, so it cannot be used here.'),
    one(['-fa', '--flash-attn'], '[on|off|auto]', 'one of: on, off, auto', 'set Flash Attention use', 'General', '--flash-attn ')
  ].concat(Array.from({ length: 30 }, function (_, n) {
    return one(['--filler-' + n], 'N', 'a number', 'one of many, number ' + n, 'Server', '--filler-' + n + ' ');
  })),
  strata: [
    one(['--context'], 'SIZE', 'SIZE, as described above', 'how much text it remembers at once', 'strata launch', '--context '),
    one(['--adapt-every'], 'N', 'a number', 'Every N verify rounds, experts are swapped', 'The engine of Strata', '--set adapt-every='),
    one(['--ssd-experts'], '', 'no value', 'The experts are not kept in memory', 'The engine of Strata', '--set ssd-experts=on')
  ],
  autumn: [
    one(['--ngram'], 'N', 'a number', 'The most words copied ahead', 'Speculative decoding', '--ngram '),
    one(['--lora'], 'FILE', 'the path of a file', 'A LoRA adapter (.gguf). Write it again for each further adapter.', 'Adapters', '--lora ')
  ]
};
const LISTS = process.env.AN_LISTS ? {
  '': JSON.parse(fs.readFileSync(path.join(process.env.AN_LISTS, 'llama.json'), 'utf8')),
  strata: JSON.parse(fs.readFileSync(path.join(process.env.AN_LISTS, 'strata.json'), 'utf8')),
  autumn: JSON.parse(fs.readFileSync(path.join(process.env.AN_LISTS, 'autumn.json'), 'utf8'))
} : SMALL;

(async () => {
  const [width, height] = (process.env.AN_SIZE || '1180x900').split('x').map(Number);
  const browser = await puppeteer.launch({
    headless: 'shell',
    executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu']
  });
  const page = await browser.newPage();
  const faults = [];
  const same = function (what, got, wanted) {
    if (JSON.stringify(got) !== JSON.stringify(wanted)) {
      faults.push(what + ': ' + JSON.stringify(got) + ' and not ' + JSON.stringify(wanted));
    }
  };
  page.on('pageerror', function (fault) { if (/arg|hunt|engines-panel/.test(String(fault.stack))) { faults.push('page error: ' + fault); } });
  await page.setViewport({ width, height });
  await page.goto('file://' + REMOTE);
  await page.evaluate(async function (lists, theme) {
    window.asked = [];
    window.broken = false;
    var held = {
      ctx_size: 8192, kv_index: 1, load_index: 0, spec_index: 0, ctx_checkpoints: 32, cache_ram: 8192,
      cache_prompt: true, no_context_shift: false, temperature: 0.7, top_p: 0.95, top_k: 20, min_p: 0,
      repeat_penalty: 1, presence_penalty: 0, max_tokens: -1, seed: -1, draft_model: '', draft_tokens: 4,
      parallel: 1, batch_size: 512, ubatch_size: 128, vision: false, image_min_tokens: 0, image_max_tokens: 0,
      mmproj_cpu: false, reasoning_budget: -1, reasoning_message: '', split_mode: 'layer', chat_template: '',
      extra_args: '', engine: '', vram_budget: 90, gpu_enabled: [true]
    };
    var answer = function (name, body) {
      if (name === 'model_settings') {
        return { name: 'One', kind: 'q8_0', settings: JSON.parse(JSON.stringify(held)), kinds: ['f16', 'q8_0'],
          loads: ['auto', 'mmap'], specs: ['none', 'draft'], presets: [],
          gpus: [{ name: 'A card', memory_text: '12 GiB', memory_mb: 12288, is_offload: true }] };
      }
      if (name === 'engine_arguments') {
        window.asked.push(body);
        return window.broken ? { engine: body.engine, arguments: [], problem: 'Strata is not installed', note: '' }
          : { engine: body.engine, arguments: lists[body.engine], problem: '', note: body.engine === 'strata' ? 'Arguments of llama.cpp may be written here too.' : '' };
      }
      if (name === 'explain_args') { return []; }
      if (name === 'preview_command') { return 'the command'; }
      if (name === 'state') { return { rev: 0, unchanged: true, generating: false }; }
      return { ok: true };
    };
    var route = function (where, body) {
      var clean = String(where).split('?')[0].replace(/^\/api\//, '');
      if (clean.indexOf('get_') === 0) { clean = clean.slice(4); }
      return answer(clean, body || {});
    };
    invoke = function (name, args) {
      return Promise.resolve(name === 'action' && args && args.path ? route(args.path, args.body) : route(name, args));
    };
    ask = function (name, body) { return Promise.resolve(route(name, body)); };
    cur = { model: { id: '/models/one.gguf', name: 'One' }, dark: false, autumn_engine_offered: true };
    if (theme) { document.body.className = theme; }
    openSettings('model');
    await new Promise(function (r) { setTimeout(r, 400); });
    document.getElementById('argFind').scrollIntoView({ block: 'center' });
  }, LISTS, process.env.AN_THEME || '');

  const wait = function (ms) { return new Promise(function (r) { setTimeout(r, ms); }); };
  const look = function () {
    return page.evaluate(function () {
      var tip = document.getElementById('argTip');
      var shown = !!tip && !tip.classList.contains('hidden');
      var box = tip && tip.getBoundingClientRect();
      return {
        rows: Array.from(document.querySelectorAll('#argList .arg-row .arg-name')).map(function (n) { return n.textContent; }),
        count: (document.querySelector('.arg-count') || {}).textContent,
        none: (document.querySelector('.arg-none') || {}).textContent || '',
        tip: shown ? tip.textContent : '',
        inside: !shown || (box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight),
        field: document.getElementById('mExtra').value,
        caret: [document.getElementById('mExtra').selectionStart, document.getElementById('mExtra').selectionEnd],
        focus: document.activeElement.id,
        open: overlayOpen()
      };
    });
  };
  const find = async function (text) {
    await page.click('#argText', { clickCount: 3 });
    await page.keyboard.press('Backspace');
    if (text) { await page.keyboard.type(text); }
    await wait(60);
    return look();
  };
  const engine = async function (word) {
    await page.evaluate(function (word) {
      var field = document.getElementById('mEngine');
      field.value = word;
      field.dispatchEvent(new Event('change', { bubbles: true }));
    }, word);
    await wait(350);
    return look();
  };
  const field = function (text) {
    return page.evaluate(function (text) {
      var node = document.getElementById('mExtra');
      node.value = text;
      node.dispatchEvent(new Event('input', { bubbles: true }));
    }, text);
  };
  const row = function (name) {
    return page.evaluateHandle(function (name) {
      return Array.from(document.querySelectorAll('#argList .arg-row')).find(function (n) {
        return n.querySelector('code').textContent.split(', ').indexOf(name) >= 0;
      });
    }, name);
  };
  const picture = async function (name) { if (OUT) { await page.screenshot({ path: path.join(OUT, name + '.png') }); } };

  // All of the engine that is chosen, and of no other.
  let now = await look();
  same('the arguments of llama.cpp', now.rows.length, LISTS[''].length);
  same('the count', now.count, LISTS[''].length + ' arguments');

  // Under the pointer, all there is to say.
  now = await find('threads');
  if (now.rows[0].indexOf('-t, --threads') !== 0) { faults.push('the best answer to "threads" is ' + now.rows[0]); }
  await (await row('--threads')).hover();
  await wait(60);
  now = await look();
  ['-t, --threads N', 'number of CPU threads', 'Takes', 'a number', 'Adds--threads\u2026'].forEach(function (said) {
    if (now.tip.indexOf(said) < 0) { faults.push('the words over --threads leave out "' + said + '": ' + now.tip); }
  });
  if (!now.inside) { faults.push('the words over an argument are partly off the page'); }
  await picture('llama');
  await page.mouse.move(5, 5);
  await wait(60);
  same('the words after the pointer left', (await look()).tip, '');

  // By what it does, and by several words.
  now = await find('flash use');
  if (!now.rows.some(function (name) { return name.indexOf('--flash-attn') >= 0; })) { faults.push('"flash use" does not find --flash-attn'); }
  now = await find('nothingcalledthis');
  same('the rows of a search with no answer', now.rows.length, 0);
  if (now.none.indexOf('llama.cpp') < 0) { faults.push('a search with no answer says "' + now.none + '"'); }

  // A click puts it in, the caret ready for the value, and the line of the command is built again.
  await field('--mlock');
  await find('--threads');
  await (await row('--threads')).click();
  now = await look();
  same('the field after a click', now.field, '--mlock --threads ');
  same('the caret after a click', [now.focus, now.caret], ['mExtra', [18, 18]]);
  await page.keyboard.type('8');
  // It is not put in twice: its value is marked.
  await find('--threads');
  await (await row('--threads')).click();
  now = await look();
  same('the field after a second click', now.field, '--mlock --threads 8');
  same('what is marked after a second click', now.caret, [18, 19]);
  await field('-t 4 --mlock');
  await find('--threads');
  await (await row('--threads')).click();
  now = await look();
  same('an argument that is there by its short name', [now.field, now.caret], ['-t 4 --mlock', [3, 4]]);

  // One that Natter sets itself is described and not put in.
  await field('');
  await find('--port');
  await (await row('--port')).hover();
  await wait(60);
  if ((await look()).tip.indexOf('Natter sets this itself') < 0) { faults.push('--port does not say that Natter sets it'); }
  await (await row('--port')).click();
  same('the field after a click on --port', (await look()).field, '');

  // With the keys alone.
  await find('--swa-full');
  await page.keyboard.press('ArrowDown');
  await wait(120);
  now = await look();
  if (now.tip.indexOf('SWA') < 0) { faults.push('the arrow keys show nothing of an argument: ' + now.tip); }
  await page.keyboard.press('Enter');
  same('the field after Enter', (await look()).field, '--swa-full');
  // A row far down is brought into sight with its words.
  await find('');
  for (let n = 0; n < 14; n++) { await page.keyboard.press('ArrowDown'); await wait(40); }
  await wait(100);
  now = await look();
  if (!now.tip || !now.inside) { faults.push('no words, or words off the page, for a row further down'); }

  // Escape clears the search, and only then closes the settings.
  await find('threads');
  await page.keyboard.press('Escape');
  await wait(60);
  now = await look();
  same('after Escape in the search', [now.open, now.rows.length], [true, LISTS[''].length]);

  // Another engine, another list.
  await field('');
  now = await engine('strata');
  same('the arguments of Strata', now.rows.length, LISTS.strata.length);
  await find('--adapt-every');
  await (await row('--adapt-every')).hover();
  await wait(60);
  await picture('strata');
  await (await row('--adapt-every')).click();
  await page.keyboard.type('8');
  same('an option of the engine of Strata', (await look()).field, '--set adapt-every=8');
  await find('--ssd-experts');
  await (await row('--ssd-experts')).click();
  same('a second one', (await look()).field, '--set adapt-every=8 --set ssd-experts=on');
  await find('--adapt-every');
  await (await row('--adapt-every')).click();
  now = await look();
  same('its value is marked', now.field.slice(now.caret[0], now.caret[1]), '8');

  await field('');
  await find('');
  now = await engine('autumn');
  same('the arguments of Autumn Engine', now.rows.length, LISTS.autumn.length);
  await find('--lora');
  await (await row('--lora')).hover();
  await wait(60);
  await picture('autumn');
  await (await row('--lora')).click();
  await page.keyboard.type('a.gguf');
  await find('--lora');
  await (await row('--lora')).click();
  same('one that may be given again', (await look()).field, '--lora a.gguf --lora ');

  // A list that cannot be read says why.
  await page.evaluate(function () { window.broken = true; });
  await find('');
  now = await engine('strata');
  same('the words of a list that could not be read', now.none, 'Strata is not installed.');
  same('what was asked for', await page.evaluate(function () {
    return window.asked.map(function (one) { return one.engine; }).filter(function (word, n, all) { return word !== all[n - 1]; });
  }), ['', 'strata', 'autumn', 'strata']);

  await browser.close();
  if (faults.length) {
    console.log('FAULTS\n- ' + faults.join('\n- '));
    process.exit(1);
  }
  console.log('The search over the arguments works on ' + path.basename(REMOTE));
})();
