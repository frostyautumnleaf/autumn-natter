'use strict';
// The first-run screen: ten pages, one question on each, with the leaves of the chat falling behind
// them. It stands over the window when the program is started for the first time, asks the choices
// the program has to ask, and writes them into the settings whole when the user presses Start. The
// pages are drawn here for the window and for the page of the remote mode alike; the page that
// loads this file gives it `showWelcome` and `hideWelcome` and the helpers named below.
//
// What it needs of the page: `make`, `byId`, `getConfig`, `post`, `poll`, `chooseTheme`,
// `chooseThemeArt`, `themeWord`, `pixelArt`, `cur`, `reduce`, and the leaves of the chat
// (`fall`, `fallTones`, `fallFrame`), which this screen uses so its leaves fall as the chat's do.
(function () {
  var TOTAL = 10;
  var LEAF = '<svg viewBox="0 0 128 128" aria-hidden="true"><defs><linearGradient id="wzLeaf" x1="18" y1="14" x2="104" y2="98" gradientUnits="userSpaceOnUse">'
    + '<stop offset="0" stop-color="#ED7401"/><stop offset=".4" stop-color="#DF6101"/><stop offset=".74" stop-color="#C53C01"/><stop offset="1" stop-color="#AC4422"/></linearGradient></defs>'
    + '<path d="M64 86 C63 96 62 106 59 115" stroke="#AC4422" stroke-width="4.4" stroke-linecap="round" fill="none"/>'
    + '<path d="M64 14 C72 16 84 24 92 34 C90 40 84 42 78 44 C88 48 104 50 112 58 C110 64 100 66 92 68 C100 74 96 84 98 90 C94 96 78 100 70 96 C67 94 65 91 64 88 C63 91 61 94 58 96 C50 100 34 96 30 90 C32 84 28 74 36 68 C28 66 18 64 16 58 C24 50 40 48 50 44 C44 42 38 40 36 34 C44 24 56 16 64 14 Z" fill="url(#wzLeaf)"/>'
    + '<g stroke="#AF2600" stroke-linecap="round" opacity=".55" fill="none"><path d="M64 86 L64 21" stroke-width="2.4"/><path d="M64 74 L89 37 M64 74 L39 37 M64 79 L107 58 M64 79 L21 58 M64 84 L95 88 M64 84 L33 88" stroke-width="1.9"/></g></svg>';
  // Each theme with its ground, its bubble, its words, its quiet words and its accent, for a small picture of it.
  var THEMES = [
    ['light', 'Light', '#faf2e6', '#fbe6d1', '#241b12', '#7c6b58', '#ed7401'],
    ['dark', 'Dark', '#0a0400', '#2c221a', '#f2ebe2', '#a4998c', '#ed7401'],
    ['silver', 'Silver', '#1f1f1f', '#343434', '#ffffff', '#ababab', '#6f6f6f'],
    ['corporate', 'Corporate', '#080808', '#1c1c1c', '#ffffff', '#a8a8a8', '#8a8a8a'],
    ['neon', 'Neon', '#05060f', '#141833', '#e9f4ff', '#8ea2c6', '#22c8ff'],
    ['quiet', 'Quiet', '#181818', '#262626', '#ededed', '#989898', '#cfcfcf'],
    ['terminal', 'Terminal', '#0f0f0f', '#191919', '#e6e6e6', '#8f8f8f', '#c6c6c6'],
    ['panels', 'Panels', '#1f1f1f', '#333333', '#f0f0f0', '#a5a5a5', '#d2d2d2'],
    ['bark', 'Bark', '#1a1715', '#2a2521', '#efeae4', '#a39a90', '#d3cbc2'],
    ['ledger', 'Ledger', '#17181a', '#25272a', '#eceef0', '#989ca2', '#cdd0d4']];
  // The tools that only work inside the chat, by the names the Tools menu gives them.
  var HELPERS = [
    ['progress', 'Show progress', 'A list of what the model is doing, at the end of the chat'],
    ['tasks', 'Track tasks', 'A task list of the work folder that outlives the chat'],
    ['title', 'Name the chat', 'A short name for the side bar'],
    ['hand_out', 'Offer files', 'Files it made, as download blocks'],
    ['steps', 'Step-by-step list', 'Instructions for you, one step at a time'],
    ['suggest', 'Suggest next steps', 'Up to three buttons under an answer'],
    ['ask', 'Ask questions', 'It may stop and ask you, with answers to choose from'],
    ['picture', 'View images', 'Look at images, videos and GIFs in the work folder, many at once on one sheet'],
    ['media', 'Media management', 'Cut and join videos, make infographics'],
    ['board', 'Thinking board', 'Ideas, facts and questions as cards you both work on'],
    ['python', 'Live Python', 'Exact maths and plots in a sandbox, 80 MB on first use']];
  var FALLS = [['leaves', 'Leaves'], ['rain', 'Rain'], ['none', 'Nothing']];
  var CONTEXTS = [[8192, '8K'], [16384, '16K'], [32768, '32K'], [65536, '64K'], [131072, '128K']];

  var W = null;        // what the screen holds: the page, the choices, the config it was started from
  var root = null;     // the screen
  var sky = null;      // the leaves behind it
  var over = false;    // the first run is done, and a state from before that must not open it again

  var CSS = '.wz { position: fixed; inset: 0; z-index: 90; display: flex; align-items: center; justify-content: center; padding: 16px; overflow: hidden;'
    + ' background: var(--bg); color: var(--text); font-size: 14px; line-height: 1.45; }'
    + '.wz-glow { position: absolute; inset: 0; pointer-events: none; background: radial-gradient(60% 55% at 90% 8%, var(--accent-soft), transparent 70%), radial-gradient(55% 50% at 6% 96%, var(--accent-soft), transparent 70%); }'
    + '.wz-sky { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }'
    + '.wz-panel { position: relative; width: min(660px, 100%); max-height: 100%; display: flex; flex-direction: column; border-radius: 20px;'
    + ' background: color-mix(in srgb, var(--surface) 92%, transparent); border: 1px solid var(--line); box-shadow: 0 18px 60px rgba(0, 0, 0, .22); }'
    + '.wz-top { display: flex; align-items: center; justify-content: space-between; padding: 20px 28px 0; }'
    + '.wz-brand { display: flex; align-items: center; gap: 10px; font-weight: 650; }'
    + '.wz-brand svg { width: 34px; height: 34px; display: block; }'
    + '.wz-dots { display: flex; gap: 6px; align-items: center; }'
    + '.wz-dots i { width: 7px; height: 7px; border-radius: 50%; background: var(--line); }'
    + '.wz-dots i.done { background: color-mix(in srgb, var(--accent) 45%, var(--line)); }'
    + '.wz-dots i.on { background: var(--accent); width: 20px; border-radius: 99px; }'
    + '.wz-body { padding: 16px 28px 8px; overflow: auto; display: flex; flex-direction: column; gap: 14px; min-height: 0; }'
    + '.wz-body h1 { margin: 0; font-size: 26px; line-height: 1.15; font-weight: 650; }'
    + '.wz-sub { color: var(--dim); margin-top: 4px; }'
    + '.wz-nav { display: flex; align-items: center; justify-content: space-between; padding: 12px 28px 22px; }'
    + '.wz-skip { color: var(--dim); background: none; border: 0; cursor: pointer; font: inherit; padding: 6px 10px; }'
    + '.wz-skip:hover { color: var(--text); }'
    + '.wz-btn { font: inherit; font-weight: 600; cursor: pointer; padding: 9px 22px; border-radius: 10px; border: 1px solid var(--line); background: var(--surface); color: var(--text); }'
    + '.wz-btn:hover { border-color: var(--line-strong, var(--line)); background: var(--hover, var(--surface-2)); }'
    + '.wz-btn.go { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }'
    + '.wz-btn.go:hover { background: var(--warm, var(--accent)); }'
    + '.wz-btn.sm { padding: 6px 12px; font-weight: 500; }'
    + '.wz-big { align-items: center; text-align: center; padding-top: 10px; }'
    + '.wz-big .wz-mark svg { width: 92px; height: 92px; }'
    + '.wz-big h1 { font-size: 34px; }'
    + '.wz-cards { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }'
    + '.wz-card { position: relative; text-align: left; font: inherit; color: inherit; cursor: pointer; display: flex; flex-direction: column; gap: 6px; padding: 12px;'
    + ' border: 1px solid var(--line); border-radius: 12px; background: var(--surface); }'
    + '.wz-card:hover { border-color: var(--accent-line, var(--accent)); }'
    + '.wz-card.on { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }'
    + '.wz-card small { color: var(--dim); }'
    + '.wz-card b { font-weight: 650; }'
    + '.wz-card .wz-tick { position: absolute; top: 9px; right: 9px; width: 20px; height: 20px; border-radius: 50%; background: var(--accent); color: var(--on-accent); display: none; place-items: center; font-size: 12px; font-weight: 700; }'
    + '.wz-card.on .wz-tick { display: grid; }'
    + '.wz-mini { border: 1px solid var(--line); border-radius: 8px; background: var(--bg); padding: 8px; display: flex; flex-direction: column; gap: 5px; }'
    + '.wz-mini i { display: block; height: 5px; border-radius: 3px; background: var(--dim); opacity: .35; }'
    + '.wz-mini .blk { border: 1px solid var(--line); border-radius: 6px; padding: 6px; background: var(--surface-2); display: flex; flex-direction: column; gap: 4px; }'
    + '.wz-mini .pill { align-self: flex-start; font-size: 11px; font-weight: 600; padding: 2px 9px; border-radius: 99px; background: var(--accent-soft); color: var(--ink, var(--accent)); }'
    + '.wz-list { border-top: 1px solid var(--line); display: flex; flex-direction: column; }'
    + '.wz-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 10px 0; border-bottom: 1px solid var(--line); }'
    + '.wz-row .wz-l { display: flex; flex-direction: column; min-width: 0; }'
    + '.wz-row small, .wz-note small { color: var(--dim); }'
    + '.wz-row label { cursor: pointer; }'
    + '.wz-tog { position: relative; flex: 0 0 auto; width: 40px; height: 22px; border-radius: 99px; background: var(--line); border: 0; cursor: pointer; padding: 0; transition: background .15s; }'
    + '.wz-tog::after { content: ""; position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: #fff; transition: left .15s; }'
    + '.wz-tog.on { background: var(--accent); }'
    + '.wz-tog.on::after { left: 21px; }'
    + '.wz-seg { display: inline-flex; flex: 0 0 auto; padding: 3px; gap: 2px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--line); }'
    + '.wz-seg button { font: inherit; border: 0; background: none; color: var(--dim); padding: 4px 13px; border-radius: 99px; cursor: pointer; white-space: nowrap; }'
    + '.wz-seg button.on { background: var(--accent); color: var(--on-accent); font-weight: 600; }'
    + '.wz-field { display: flex; flex-direction: column; gap: 5px; }'
    + '.wz-field input[type=text], .wz-num { font: inherit; font-family: ui-monospace, "SF Mono", Menlo, monospace; font-size: 13px; padding: 8px 11px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); color: var(--text); min-width: 0; width: 100%; }'
    + '.wz-num { width: 110px; text-align: right; }'
    + '.wz-field input:focus, .wz-num:focus { outline: 2px solid var(--accent-soft); border-color: var(--accent); }'
    + '.wz-range { display: flex; align-items: center; gap: 12px; flex: 0 0 auto; }'
    + '.wz-range input { width: 170px; accent-color: var(--accent); }'
    + '.wz-val { min-width: 62px; text-align: right; font-weight: 650; color: var(--ink, var(--accent)); font-variant-numeric: tabular-nums; }'
    + '.wz-note { display: flex; gap: 9px; padding: 10px 12px; border-radius: 10px; background: var(--accent-soft); color: var(--text); }'
    + '.wz-note b { color: var(--ink, var(--accent)); }'
    + '.wz-themes { display: grid; grid-template-columns: repeat(5, 1fr); gap: 10px; }'
    + '.wz-theme { font: inherit; font-size: 12.5px; color: var(--dim); background: none; border: 0; padding: 0; cursor: pointer; display: flex; flex-direction: column; gap: 5px; align-items: center; min-width: 0; }'
    + '.wz-theme:hover, .wz-theme.on { color: var(--text); }'
    + '.wz-theme.on { font-weight: 600; }'
    + '.wz-shot { width: 100%; height: 58px; padding: 8px; border-radius: 9px; border: 1px solid var(--line-strong, var(--line)); display: flex; flex-direction: column; gap: 5px; }'
    + '.wz-shot i { display: block; height: 4px; border-radius: 3px; }'
    + '.wz-shot i:first-child { height: 11px; border-radius: 5px; align-self: flex-end; }'
    + '.wz-theme:hover .wz-shot { border-color: var(--accent); }'
    + '.wz-theme.on .wz-shot { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent); }'
    + '.wz-two { display: grid; grid-template-columns: 1fr 1fr; column-gap: 26px; border-top: 1px solid var(--line); }'
    + '.wz-h { font-weight: 650; margin-bottom: -6px; }'
    + '.wz-picks { display: flex; flex-wrap: wrap; gap: 7px; }'
    + '.wz-pick { font: inherit; font-size: 13px; padding: 4px 12px; border-radius: 99px; border: 1px solid var(--line); background: none; color: var(--dim); cursor: pointer; }'
    + '.wz-pick:hover { border-color: var(--accent); color: var(--text); }'
    + '.wz-pick.on { background: var(--accent-soft); border-color: var(--accent-line, var(--accent)); color: var(--text); font-weight: 500; }'
    + '.wz-pick.on::before { content: "\\2713"; margin-right: 6px; }'
    + '.wz code { font-family: ui-monospace, "SF Mono", Menlo, monospace; font-size: 12.5px; padding: 2px 7px; border-radius: 6px; background: var(--surface-2); border: 1px solid var(--line); color: var(--text); overflow-wrap: anywhere; }'
    + '.wz-cmd { display: flex; align-items: baseline; gap: 10px; padding: 8px 0; border-bottom: 1px solid var(--line); }'
    + '.wz-cmd code { flex: 0 0 auto; }'
    + '.wz-cmd small { color: var(--dim); }'
    + '.wz-ways { margin: 0; padding: 0; list-style: none; counter-reset: way; display: flex; flex-direction: column; gap: 11px; }'
    + '.wz-ways li { counter-increment: way; display: flex; gap: 11px; align-items: baseline; }'
    + '.wz-ways li::before { content: counter(way); flex: 0 0 auto; width: 21px; height: 21px; line-height: 21px; border-radius: 50%; text-align: center; font-size: 12px; font-weight: 650; background: var(--accent-soft); color: var(--ink, var(--accent)); }'
    + '.wz-chips { display: flex; flex-wrap: wrap; gap: 7px; }'
    + '.wz-chips span { padding: 4px 12px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--line); }'
    + '.wz-chips span b { color: var(--dim); font-weight: 500; margin-right: 5px; }'
    + '.wz-err { color: var(--ink-fail, #b04a35); }'
    + '@media (max-width: 560px) { .wz-cards, .wz-two { grid-template-columns: 1fr; } .wz-themes { gap: 10px 6px; } .wz-theme { font-size: 11px; } .wz-shot { padding: 6px; } .wz-row:has(.wz-seg) { flex-wrap: wrap; } .wz-seg { flex-wrap: wrap; border-radius: 16px; } .wz-body, .wz-top, .wz-nav { padding-left: 18px; padding-right: 18px; } .wz-range input { width: 110px; } }';

  function el(tag, cls, html) {
    var node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (html !== undefined) { node.innerHTML = html; }
    return node;
  }

  function addStyle() {
    if (document.getElementById('wzStyle')) { return; }
    var style = document.createElement('style');
    style.id = 'wzStyle';
    style.textContent = CSS;
    document.head.appendChild(style);
  }

  // What the choices start as: the settings the program has now, so a screen that is left as it
  // is changes nothing.
  function startChoices(cfg, revisit) {
    cfg = cfg || {};
    var tools = (window.cur && window.cur.tool_switches) || {};
    var s = {
      page: 1,
      models_dir: cfg.models_dir || '',
      repositories_dir: cfg.repositories_dir || '',
      ctx: cfg.default_ctx_size >= 256 ? cfg.default_ctx_size : 8192,
      llama_auto_update: cfg.llama_auto_update !== false,
      commands: tools.commands === true,
      sandbox: !window.cur || window.cur.sandbox !== false,
      files: tools.files === true,
      search: !!(window.cur && window.cur.search),
      browser_use: tools.browser_use === true,
      subchats: tools.subchats === true,
      display: cfg.chat_display === 'corporate' ? 'corporate' : 'plain',
      grow_thinking: cfg.chat_grow_thinking !== false,
      tools_in_thinking: cfg.chat_tools_in_thinking !== false,
      seamless: !!cfg.chat_seamless,
      summary: cfg.chat_compaction !== 'off',
      compact_by: cfg.chat_compact_by === 'tokens' ? 'tokens' : 'percent',
      compact_percent: cfg.chat_compact_percent || 85,
      compact_reserve: cfg.chat_compact_reserve || 10240,
      date_new_chat: cfg.chat_date_new_chat !== false,
      context_files: cfg.chat_context_files !== false,
      theme: window.themeWord || 'bark',
      theme_pixel: !!window.pixelArt,
      grid: cfg.chat_grid !== false,
      // The leaves are on from the first start: they are what makes the chat the chat.
      falls: revisit ? (cfg.chat_background || 'none') : 'leaves',
      width: cfg.chat_width || 780,
      share: !!cfg.upnp_enabled,
      port: cfg.remote_port || 8723
    };
    HELPERS.forEach(function (one) { s[one[0]] = tools[one[0]] === true; });
    return s;
  }

  // ------------------------------------------------------------------ the pieces of a page

  function toggle(key, onChange) {
    var button = el('button', 'wz-tog' + (W.s[key] ? ' on' : ''));
    button.type = 'button';
    button.setAttribute('role', 'switch');
    button.setAttribute('aria-checked', String(!!W.s[key]));
    button.addEventListener('click', function () {
      W.s[key] = !W.s[key];
      button.classList.toggle('on', !!W.s[key]);
      button.setAttribute('aria-checked', String(!!W.s[key]));
      if (onChange) { onChange(W.s[key]); }
    });
    return button;
  }

  function row(label, hint, control) {
    var line = el('div', 'wz-row');
    var text = el('span', 'wz-l');
    text.appendChild(el('span', '', label));
    text.appendChild(el('small', '', hint));
    line.appendChild(text);
    line.appendChild(control);
    return line;
  }

  function seg(key, items, onChange) {
    var box = el('span', 'wz-seg');
    items.forEach(function (item) {
      var button = el('button', W.s[key] === item[0] ? 'on' : '', item[1]);
      button.type = 'button';
      button.addEventListener('click', function () {
        W.s[key] = item[0];
        if (onChange) { onChange(item[0]); } else { Array.prototype.forEach.call(box.children, function (b) { b.classList.toggle('on', b === button); }); }
      });
      box.appendChild(button);
    });
    return box;
  }

  function folder(key, label, hint, placeholder) {
    var box = el('div', 'wz-field');
    var head = el('div', '', '<b>' + label + '</b> <small style="color:var(--dim)">' + hint + '</small>');
    var input = el('input');
    input.type = 'text';
    input.value = W.s[key] || '';
    input.placeholder = placeholder;
    input.spellcheck = false;
    input.addEventListener('input', function () { W.s[key] = input.value; });
    box.appendChild(head);
    box.appendChild(input);
    return box;
  }

  function range(key, min, max, step, format) {
    var box = el('span', 'wz-range');
    var input = el('input');
    input.type = 'range';
    input.min = min; input.max = max; input.step = step; input.value = W.s[key];
    var value = el('span', 'wz-val', format(W.s[key]));
    input.addEventListener('input', function () { W.s[key] = Number(input.value); value.textContent = format(W.s[key]); });
    box.appendChild(input);
    box.appendChild(value);
    return box;
  }

  function number(key, min, max) {
    var input = el('input', 'wz-num');
    input.type = 'text';
    input.inputMode = 'numeric';
    input.value = String(W.s[key]);
    input.addEventListener('input', function () {
      var n = parseInt(input.value.replace(/[^0-9]/g, ''), 10);
      if (!isNaN(n)) { W.s[key] = Math.max(min, Math.min(max, n)); }
    });
    input.addEventListener('blur', function () { input.value = String(W.s[key]); });
    return input;
  }

  function note(html) { return el('div', 'wz-note', '<span>&#9432;</span><span>' + html + '</span>'); }
  function list() { return el('div', 'wz-list'); }

  var MINI_PLAIN = '<div class="wz-mini"><div class="blk"><i style="width:40%"></i><i style="width:88%"></i></div><div class="blk"><i style="width:52%"></i><i style="width:30%"></i></div><i style="width:80%"></i><i style="width:60%"></i></div>';
  var MINI_CORP = '<div class="wz-mini"><i style="width:84%"></i><i style="width:66%"></i><span class="pill">&#9662; Worked for 22 seconds</span><i style="width:80%"></i><i style="width:58%"></i></div>';

  function card(key, value, html, onPick) {
    var button = el('button', 'wz-card' + (W.s[key] === value ? ' on' : ''), '<span class="wz-tick">&#10003;</span>' + html);
    button.type = 'button';
    button.addEventListener('click', function () { W.s[key] = value; onPick(); });
    return button;
  }

  // The tools inside the chat, as words to switch on and off.
  function picks(items) {
    var box = el('div', 'wz-picks');
    items.forEach(function (item) {
      var button = el('button', 'wz-pick' + (W.s[item[0]] ? ' on' : ''), item[1]);
      button.type = 'button';
      button.title = item[2];
      button.setAttribute('aria-pressed', String(!!W.s[item[0]]));
      button.addEventListener('click', function () {
        W.s[item[0]] = !W.s[item[0]];
        button.classList.toggle('on', W.s[item[0]]);
        button.setAttribute('aria-pressed', String(W.s[item[0]]));
      });
      box.appendChild(button);
    });
    return box;
  }

  // Each theme as a small picture of a chat in its colours, with its name under it.
  function themes() {
    var box = el('div', 'wz-themes');
    THEMES.forEach(function (t) {
      var bar = function (wide, colour) { return '<i style="width:' + wide + '%;background:' + colour + '"></i>'; };
      var button = el('button', 'wz-theme' + (W.s.theme === t[0] ? ' on' : ''),
        '<span class="wz-shot" style="background:' + t[2] + '">' + bar(46, t[3]) + bar(34, t[6]) + bar(86, t[4]) + bar(62, t[5]) + '</span>' + t[1]);
      button.type = 'button';
      button.setAttribute('aria-pressed', String(W.s.theme === t[0]));
      button.addEventListener('click', function () { W.s.theme = t[0]; chooseTheme(t[0]); if (window.fallTones) { fallTones(); } draw(); });
      box.appendChild(button);
    });
    return box;
  }

  // ------------------------------------------------------------------ the ten pages

  var PAGES = [
    function welcome(body) {
      body.className = 'wz-body wz-big';
      body.appendChild(el('div', 'wz-mark', LEAF));
      body.appendChild(el('h1', '', W.revisit ? 'Your choices' : 'Welcome to Autumn Natter'));
      body.appendChild(el('div', 'wz-sub', W.revisit
        ? 'Go through the pages and change what you like. The theme changes as you click it, everything else when you save on the last page.'
        : 'A few quick steps, about a minute. Every choice can be changed later, and Skip setup leaves things as they are.'));
    },
    function places(body) {
      body.appendChild(title('Where should things live?', 'The defaults are fine for most people.'));
      body.appendChild(folder('models_dir', 'Models folder', 'where you put your model files (GGUF)', 'the folder of the models'));
      body.appendChild(folder('repositories_dir', 'Repositories folder', 'where your work folders are made. Empty uses the usual place.', 'the usual place'));
      body.appendChild(note('<b>The program downloads no chat model for you.</b> Put one in the models folder and pick it in the top bar. Chats and settings are kept in the data folder, which you can move under Settings, Program.'));
    },
    function memory(body) {
      body.appendChild(title('How much should the model remember?', 'Applies to models you have not set up yet.'));
      var l = list();
      l.appendChild(row('Context size', 'How much of a chat the model can read at once. More uses more memory.',
        seg('ctx', CONTEXTS.map(function (c) { return [c[0], c[1]]; }))));
      l.appendChild(row('Keep llama.cpp up to date', 'Install a newer build when the program starts and one is out.', toggle('llama_auto_update')));
      body.appendChild(l);
      body.appendChild(note('The instructions for the tools alone can take 7K. With tools on, take 32K or more if your memory allows it.'));
      body.appendChild(note('Every model can have its own engine, llama.cpp' + (window.cur && window.cur.autumn_engine_offered ? ', Strata or Autumn Engine' : ' or Strata')
        + ', and its own settings, under Settings, Model.'));
    },
    function tools(body) {
      body.appendChild(title('What may the model do?', 'How a new chat starts. Its Tools menu changes it any time.'));
      var l = el('div', 'wz-two');
      l.appendChild(row('Terminal commands', 'Run commands and whole scripts.', toggle('commands')));
      l.appendChild(row('Sandbox', window.cur && window.cur.sandbox_available === false ? 'Not possible here: bubblewrap is missing.' : 'Commands see the work folder only, no network.', toggle('sandbox')));
      l.appendChild(row('File management', 'Make and change files in the work folder.', toggle('files')));
      l.appendChild(row('Search', 'Search the web and read pages.', toggle('search')));
      l.appendChild(row('Browser use', 'Open pages and click, in the side bar.', toggle('browser_use')));
      l.appendChild(row('Subchats', 'Hand long reading jobs to a helper chat.', toggle('subchats')));
      body.appendChild(l);
      body.appendChild(el('div', 'wz-h', 'Inside the chat'));
      body.appendChild(picks(HELPERS));
      body.appendChild(note('<b>Computer use</b>, where the model works on your own desktop, is a window of its own in the side bar. Nothing of it runs until you write a task there.'));
    },
    function display(body) {
      body.appendChild(title('How should the work be shown?', 'What the model does between its messages.'));
      var cards = el('div', 'wz-cards');
      var redraw = function () { draw(); };
      cards.appendChild(card('display', 'plain', MINI_PLAIN + '<b>Plain</b><small>Every thought and every command, search and edit, in its own block.</small>', redraw));
      cards.appendChild(card('display', 'corporate', MINI_CORP + '<b>Corporate</b><small>Messages in the chat, with the work folded into one activity card.</small>', redraw));
      body.appendChild(cards);
      var l = list();
      l.appendChild(row('Thinking panels grow', 'The chat moves to read a long thought.', toggle('grow_thinking')));
      l.appendChild(row('Tools inside the thinking panel', 'A thought and its tool read as one.', toggle('tools_in_thinking')));
      l.appendChild(row('Seamless chat', 'No ground or line about the panels.', toggle('seamless')));
      body.appendChild(l);
    },
    function memoryLong(body) {
      body.appendChild(title('A chat that runs long', 'A summary makes room, and nothing leaves the chat you see.'));
      var l = list();
      l.appendChild(row('Summarise a chat when its room runs low', 'The conversation is written into a short handoff summary and the chat goes on.', toggle('summary', function () { draw(); })));
      if (W.s.summary) {
        l.appendChild(row('Start summarising', W.s.compact_by === 'tokens' ? 'When the space left is this small or smaller.' : 'When this share of the context is used up.',
          seg('compact_by', [['percent', 'Share of the context'], ['tokens', 'Little space left']], function () { draw(); })));
        l.appendChild(W.s.compact_by === 'tokens'
          ? row('Space to keep free', 'Enough for the next answer to be written. In tokens.', numberWithUnit('compact_reserve', 1, 1000000, 'tokens'))
          : row('Share of the context', 'Of the model&rsquo;s context window.', range('compact_percent', 10, 99, 1, function (v) { return v + '%'; })));
      }
      l.appendChild(row('Tell the model the date and time', 'Sent once at the start of a chat.', toggle('date_new_chat')));
      l.appendChild(row('Keep each chat&rsquo;s saved context', 'Lets a reopened chat answer fast, and uses disk.', toggle('context_files')));
      body.appendChild(l);
    },
    function look(body) {
      body.appendChild(title('Choose the look', 'A click shows it at once.'));
      body.appendChild(themes());
      var l = list();
      l.appendChild(row('Pixel-art look', 'The theme drawn with square pixels instead of smooth edges.', toggle('theme_pixel', function (on) { chooseThemeArt(on); })));
      l.appendChild(row('Soft gradient and grid behind the chat', 'A faint grid on a gradient instead of a solid colour.', toggle('grid')));
      l.appendChild(row('Behind the chat', 'What falls while the model writes. The leaves fall as they do here.', seg('falls', FALLS)));
      l.appendChild(row('Width of the chat', 'How wide the text column is.', range('width', 780, 1600, 20, function (v) { return v + ' px'; })));
      body.appendChild(l);
    },
    function share(body) {
      var there = typeof window.ask === 'function';   // this is the page in a browser already
      body.appendChild(title('Use it from other devices?', 'A phone or another computer can use the chat in its browser.'));
      body.appendChild(el('ol', 'wz-ways', (there
        ? '<li><span>Open the address of this page on the other device.</span></li>'
        : '<li><span>Start the program on this computer with <code>./autumn-natter --remote</code></span></li><li><span>Open the address it prints on the other device. The browser warns once, because the program made its certificate itself.</span></li>')
        + '<li><span>The page shows a code. Type it in the terminal where the program runs, and that browser is let in from then on.</span></li>'));
      var l = list();
      l.appendChild(row('Port', 'The number at the end of the address.', numberWithUnit('port', 1, 65535, '')));
      l.appendChild(row('Reach it from outside your network', 'Asks your router to open the port to the internet. Leave it off if you are not sure.', toggle('share')));
      body.appendChild(l);
      body.appendChild(note('Everything between the browser and the program is encrypted.' + (there ? '' : ' The connect button at the top right does the reverse: it uses a model that runs on another computer.')));
    },
    function commands(body) {
      body.appendChild(title('Good to know', 'Type <code>/</code> at the start of a message for the commands.'));
      var given = (window.cur && window.cur.commands) || [];
      if (given.length) {
        var box = el('div', 'wz-two');
        given.forEach(function (one) {
          var line = el('div', 'wz-cmd', '<code></code><small></small>');
          line.firstChild.textContent = one.name;
          line.lastChild.textContent = one.short;
          box.appendChild(line);
        });
        body.appendChild(box);
      }
      var l = list();
      l.style.borderTop = '0';
      l.appendChild(row('The row over the chat', 'Names the message whose answer you are reading. Click it to search all your messages, answers and summaries.', el('span')));
      l.appendChild(row('The list at the end of the chat', 'What the model is doing now, when a request takes several steps. Finished steps are struck out.', el('span')));
      l.appendChild(row('The side bar', 'Your repositories and chats. Each repository has its own work folder.', el('span')));
      body.appendChild(l);
    },
    function ready(body) {
      body.appendChild(title('You are ready', 'Here is what will be set. You can change all of it later.'));
      var s = W.s;
      var chips = [['Engine updates', s.llama_auto_update ? 'on' : 'off'], ['Context', CONTEXTS.filter(function (c) { return c[0] === s.ctx; }).map(function (c) { return c[1]; })[0] || s.ctx],
        ['Commands', s.commands ? (s.sandbox ? 'sandboxed' : 'not sandboxed') : 'off'], ['Files', s.files ? 'on' : 'off'], ['Web search', s.search ? 'on' : 'off'], ['Browser', s.browser_use ? 'on' : 'off'],
        ['Subchats', s.subchats ? 'on' : 'off'], ['Inside the chat', HELPERS.filter(function (one) { return s[one[0]]; }).map(function (one) { return one[1]; }).join(', ') || 'nothing'],
        ['Work shown', s.display === 'corporate' ? 'Corporate' : 'Plain'], ['Summaries', s.summary ? (s.compact_by === 'tokens' ? s.compact_reserve + ' tokens left' : 'at ' + s.compact_percent + '%') : 'off'],
        ['Theme', THEMES.filter(function (t) { return t[0] === s.theme; })[0][1] + (s.theme_pixel ? ', pixel art' : '')], ['Behind the chat', FALLS.filter(function (f) { return f[0] === s.falls; }).map(function (f) { return f[1]; })[0]],
        ['Browser page', 'port ' + s.port + (s.share ? ', open to the internet' : '')]];
      body.appendChild(el('div', 'wz-chips', chips.map(function (c) { return '<span><b>' + c[0] + '</b>' + c[1] + '</span>'; }).join('')));
      var error = el('div', 'wz-err');
      error.id = 'wzError';
      body.appendChild(error);
    }
  ];

  function numberWithUnit(key, min, max, unit) {
    var box = el('span', 'wz-range');
    box.appendChild(number(key, min, max));
    if (unit) { box.appendChild(el('span', '', '<span style="color:var(--dim)">' + unit + '</span>')); }
    return box;
  }

  // The first page and the last are no steps.
  function title(text, sub) {
    var box = el('div');
    box.appendChild(el('h1', '', text));
    box.appendChild(el('div', 'wz-sub', (W.page > 1 && W.page < TOTAL ? 'Step ' + (W.page - 1) + ' of ' + (TOTAL - 2) + '. ' : '') + sub));
    return box;
  }

  // ------------------------------------------------------------------ drawing and moving

  function dots() {
    var box = el('div', 'wz-dots');
    for (var i = 1; i <= TOTAL; i++) { box.appendChild(el('i', i < W.page ? 'done' : (i === W.page ? 'on' : ''))); }
    return box;
  }

  function draw() {
    var panel = root.querySelector('.wz-panel');
    if (!panel) { return; }
    var keep = panel.querySelector('.wz-body');
    var scrolled = keep ? keep.scrollTop : 0;
    panel.innerHTML = '';
    var top = el('div', 'wz-top');
    top.appendChild(el('div', 'wz-brand', LEAF.replace('wzLeaf', 'wzLeaf2').replace('url(#wzLeaf)', 'url(#wzLeaf2)') + '<span>Autumn Natter</span>'));
    top.appendChild(dots());
    panel.appendChild(top);
    var body = el('div', 'wz-body');
    PAGES[W.page - 1](body);
    panel.appendChild(body);
    var nav = el('div', 'wz-nav');
    var back = el('button', 'wz-btn', 'Back');
    back.type = 'button';
    back.style.visibility = W.page > 1 ? 'visible' : 'hidden';
    back.addEventListener('click', function () { go(-1); });
    var skip = el('button', 'wz-skip', 'Skip setup');
    skip.type = 'button';
    skip.addEventListener('click', function () { W.skipped = true; finish(true); });
    skip.style.visibility = W.page < TOTAL ? 'visible' : 'hidden';
    var next = el('button', 'wz-btn go', W.page === 1 ? 'Get started &rarr;' : (W.page === TOTAL ? (W.revisit ? 'Save these choices' : 'Start using the chat') : 'Next &rarr;'));
    next.type = 'button';
    next.addEventListener('click', function () { if (W.page === TOTAL) { finish(false); } else { go(1); } });
    nav.appendChild(back); nav.appendChild(skip); nav.appendChild(next);
    panel.appendChild(nav);
    if (scrolled && keep) { body.scrollTop = scrolled; }
  }

  function go(by) {
    W.page = Math.max(1, Math.min(TOTAL, W.page + by));
    draw();
    var body = root.querySelector('.wz-body');
    if (body) { body.scrollTop = 0; }
  }

  // ------------------------------------------------------------------ the leaves behind

  function skyStart() {
    if (window.reduce || !window.fall || !window.fallFrame) { return; }
    var canvas = root.querySelector('.wz-sky');
    sky = { canvas: canvas, ctx: null, w: 0, h: 0, dpr: 1, leaves: [], grown: 0, raf: 0, last: 0 };
    var step = function (now) {
      if (!sky) { return; }
      sky.raf = 0;
      var wide = window.innerWidth, tall = window.innerHeight;
      var dpr = Math.max(1, Math.min(3, window.devicePixelRatio || 1));
      if (wide !== sky.w || tall !== sky.h || dpr !== sky.dpr) {
        sky.w = wide; sky.h = tall; sky.dpr = dpr;
        canvas.width = Math.round(wide * dpr); canvas.height = Math.round(tall * dpr);
        sky.ctx = canvas.getContext('2d');
        sky.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      }
      var gone = sky.last ? (now - sky.last) / 1000 : 1 / 60;
      sky.last = now;
      if (!fall.tones) { fallTones(); }
      // The leaves fall while the choice of them is on, and the last of them fall out of the window
      // when it is turned off.
      var more = fallFrame(sky, !!(W && W.s.falls === 'leaves'), Math.max(1 / 240, Math.min(0.05, gone)));
      if (more) { sky.raf = requestAnimationFrame(step); } else { sky.last = 0; sky.idle = true; }
    };
    sky.step = step;
    sky.raf = requestAnimationFrame(step);
  }

  // The toggle of the leaves was moved, or the theme: wake the leaves if they had gone to sleep.
  function skyWake() {
    if (sky && !sky.raf) { sky.idle = false; sky.raf = requestAnimationFrame(sky.step); }
  }

  function skyStop() {
    if (sky && sky.raf) { cancelAnimationFrame(sky.raf); }
    sky = null;
  }

  // ------------------------------------------------------------------ writing the choices

  function saveConfig(cfg) {
    if (typeof window.ask === 'function') { return window.ask('config', { config: cfg }); }
    return window.invoke('save_config', { config: cfg });
  }

  function apply(cfg) {
    var s = W.s;
    cfg.models_dir = s.models_dir.trim() || cfg.models_dir;
    cfg.repositories_dir = s.repositories_dir.trim();
    cfg.default_ctx_size = s.ctx;
    cfg.llama_auto_update = !!s.llama_auto_update;
    cfg.chat_display = s.display;
    cfg.chat_seamless = !!s.seamless;
    cfg.chat_grow_thinking = !!s.grow_thinking;
    cfg.chat_tools_in_thinking = !!s.tools_in_thinking;
    cfg.chat_compaction = s.summary ? 'handoff' : 'off';
    cfg.chat_compact_by = s.compact_by;
    cfg.chat_compact_percent = s.compact_percent;
    cfg.chat_compact_reserve = s.compact_reserve;
    cfg.chat_date_new_chat = !!s.date_new_chat;
    cfg.chat_context_files = !!s.context_files;
    cfg.theme = s.theme;
    cfg.dark_mode = s.theme === 'dark';
    cfg.theme_pixel = !!s.theme_pixel;
    cfg.chat_grid = !!s.grid;
    cfg.chat_background = s.falls;
    cfg.chat_width = s.width;
    cfg.upnp_enabled = !!s.share;
    cfg.remote_port = s.port;
    cfg.welcomed = true;
    return cfg;
  }

  // The starting choices of a new chat: the tools, the web, the sandbox. They are what the next chat
  // opens with, so they are written after the settings.
  function applyTools() {
    var s = W.s;
    var sent = [];
    sent.push(['/api/code', { on: true }]);
    ['commands', 'files', 'browser_use', 'subchats'].concat(HELPERS.map(function (one) { return one[0]; }))
      .forEach(function (part) { sent.push(['/api/tool_switch', { part: part, on: !!s[part] }]); });
    sent.push(['/api/search', { on: !!s.search }]);
    if (window.cur && window.cur.sandbox_available !== false && (!!window.cur.sandbox) !== !!s.sandbox) { sent.push(['/api/sandbox', { on: !!s.sandbox }]); }
    return sent;
  }

  function finish(skipped) {
    var button = root && root.querySelector('.wz-btn.go');
    if (button) { button.disabled = true; }
    getConfig().then(function (was) {
      var cfg = was || {};
      if (skipped) { cfg.welcomed = true; } else { apply(cfg); }
      var done = W.onDone;
      W.after = done;
      return saveConfig(cfg);
    }).then(function () {
      if (!skipped) { applyTools().forEach(function (one) { window.post(one[0], one[1]); }); }
      var after = W && W.after;
      over = true;
      hide();
      window.poll();
      if (after) { after(); }
    }, function (problem) {
      if (button) { button.disabled = false; }
      var error = document.getElementById('wzError');
      if (error) { error.textContent = 'The choices could not be saved: ' + problem; }
    });
  }

  // ------------------------------------------------------------------ showing and hiding

  // `options.revisit` opens it again from the settings, with the settings now in force, and
  // `options.config` is those settings; `options.onDone` is called once they are written.
  function show(options) {
    options = options || {};
    if (root || (over && !options.revisit)) { return; }
    addStyle();
    root = el('div', 'wz');
    root.id = 'welcome';
    root.appendChild(el('div', 'wz-glow'));
    root.appendChild(el('canvas', 'wz-sky'));
    root.appendChild(el('div', 'wz-panel'));
    (document.body || document.documentElement).appendChild(root);
    W = { s: startChoices(options.config || null, !!options.revisit), page: 1, skipped: false, revisit: !!options.revisit, onDone: options.onDone };
    draw();
    skyStart();
    // The settings the program has now are read, and the screen is drawn again from them, on
    // the first page where nothing has been touched yet.
    if (!options.config) {
      getConfig().then(function (cfg) {
        if (!root || W.page !== 1) { return; }
        W.s = startChoices(cfg, false);
        draw();
      }, function () {});
    }
    // A choice of the theme or the leaves wakes the leaves.
    root.addEventListener('click', function () { skyWake(); });
  }

  function hide() {
    skyStop();
    if (root && root.parentNode) { root.parentNode.removeChild(root); }
    root = null;
    W = null;
  }

  window.autumnWelcome = {
    show: show,
    // The page asks for this with every state of a program that was set up before. A screen that
    // the user opened again from the settings stays until they are done with it.
    hide: function () { if (!W || !W.revisit) { hide(); } }
  };
})();
