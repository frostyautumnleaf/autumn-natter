'use strict';
// The first-run screen: nine pages, one question on each, with the leaves of the chat falling behind
// them. It stands over the window when the program is started for the first time, asks the choices
// the program has to ask, and writes them into the settings whole when the user presses Start. The
// pages are drawn here for the window and for the page of the remote mode alike; the page that
// loads this file gives it `showWelcome` and `hideWelcome` and the helpers named below.
//
// What it needs of the page: `make`, `byId`, `getConfig`, `post`, `poll`, `chooseTheme`,
// `showPixelArt`, `themeWord`, `pixelArt`, `cur`, `reduce`, and the leaves of the chat
// (`fall`, `fallTones`, `fallFrame`), which this screen uses so its leaves fall as the chat's do.
(function () {
  var TOTAL = 9;
  var LEAF = '<svg viewBox="0 0 128 128" aria-hidden="true"><defs><linearGradient id="wzLeaf" x1="18" y1="14" x2="104" y2="98" gradientUnits="userSpaceOnUse">'
    + '<stop offset="0" stop-color="#ED7401"/><stop offset=".4" stop-color="#DF6101"/><stop offset=".74" stop-color="#C53C01"/><stop offset="1" stop-color="#AC4422"/></linearGradient></defs>'
    + '<path d="M64 86 C63 96 62 106 59 115" stroke="#AC4422" stroke-width="4.4" stroke-linecap="round" fill="none"/>'
    + '<path d="M64 14 C72 16 84 24 92 34 C90 40 84 42 78 44 C88 48 104 50 112 58 C110 64 100 66 92 68 C100 74 96 84 98 90 C94 96 78 100 70 96 C67 94 65 91 64 88 C63 91 61 94 58 96 C50 100 34 96 30 90 C32 84 28 74 36 68 C28 66 18 64 16 58 C24 50 40 48 50 44 C44 42 38 40 36 34 C44 24 56 16 64 14 Z" fill="url(#wzLeaf)"/>'
    + '<g stroke="#AF2600" stroke-linecap="round" opacity=".55" fill="none"><path d="M64 86 L64 21" stroke-width="2.4"/><path d="M64 74 L89 37 M64 74 L39 37 M64 79 L107 58 M64 79 L21 58 M64 84 L95 88 M64 84 L33 88" stroke-width="1.9"/></g></svg>';
  var THEMES = [['light', 'Light', '#faf2e6'], ['dark', 'Dark', '#0a0400'], ['silver', 'Silver', '#1f1f1f'],
    ['corporate', 'Corporate', '#080808'], ['neon', 'Neon', '#05060f'],
    ['quiet', 'Quiet', '#181818'], ['terminal', 'Terminal', '#0f0f0f'], ['panels', 'Panels', '#262626'],
    ['bark', 'Bark', '#2a2521'], ['ledger', 'Ledger', '#17181a']];
  var CONTEXTS = [[8192, '8K'], [16384, '16K'], [32768, '32K'], [65536, '64K'], [131072, '128K']];

  var W = null;        // what the screen holds: the page, the choices, the config it was started from
  var root = null;     // the screen
  var sky = null;      // the leaves behind it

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
    + '.wz-swatches { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 10px; align-items: center; }'
    + '.wz-sw { width: 30px; height: 30px; border-radius: 50%; border: 1px solid var(--line-strong, var(--line)); cursor: pointer; padding: 0; }'
    + '.wz-sw.on { outline: 3px solid var(--accent); outline-offset: 3px; }'
    + '.wz-chips { display: flex; flex-wrap: wrap; gap: 7px; }'
    + '.wz-chips span { padding: 4px 12px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--line); }'
    + '.wz-chips span b { color: var(--dim); font-weight: 500; margin-right: 5px; }'
    + '.wz-err { color: var(--ink-fail, #b04a35); }'
    + '@media (max-width: 560px) { .wz-cards { grid-template-columns: 1fr; } .wz-body, .wz-top, .wz-nav { padding-left: 18px; padding-right: 18px; } .wz-range input { width: 110px; } }';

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
    return {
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
      offer: tools.hand_out !== false,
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
      theme: window.themeWord || 'light',
      theme_pixel: !!window.pixelArt,
      grid: cfg.chat_grid !== false,
      // The leaves are on from the first start: they are what makes the chat the chat.
      leaves: revisit ? cfg.chat_background === 'leaves' : true,
      width: cfg.chat_width || 780,
      share: !!cfg.upnp_enabled,
      port: cfg.remote_port || 8723
    };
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

  // ------------------------------------------------------------------ the nine pages

  var PAGES = [
    function welcome(body) {
      body.className = 'wz-body wz-big';
      body.appendChild(el('div', 'wz-mark', LEAF));
      body.appendChild(el('h1', '', W.revisit ? 'Your choices' : 'Welcome to Autumn Natter'));
      body.appendChild(el('div', 'wz-sub', W.revisit
        ? 'Go through the pages and change what you like. Nothing changes until you press Save on the last page.'
        : 'Eight quick pages, about a minute. Every choice can be changed later in Settings, and your choices are saved when you press Start.'));
    },
    function places(body) {
      body.appendChild(title('Where should things live?', 'Step 2 of 8. The defaults are fine for most people.'));
      body.appendChild(folder('models_dir', 'Models folder', 'where your model files are kept', 'the folder of the models'));
      body.appendChild(folder('repositories_dir', 'Repositories folder', 'where your work folders are made. Empty uses the usual place.', 'the usual place'));
      body.appendChild(note('<span><b>Data folder:</b> chosen by the program. Chats, settings and the MCP database live there. You can move it under Settings.</span>'));
    },
    function memory(body) {
      body.appendChild(title('How much should the model remember?', 'Step 3 of 8. Applies to models you have not set up yet.'));
      var l = list();
      l.appendChild(row('Context size', 'How much of a chat the model can read at once. More uses more memory.',
        seg('ctx', CONTEXTS.map(function (c) { return [c[0], c[1]]; }))));
      l.appendChild(row('Keep llama.cpp up to date', 'Install a newer build when the program starts and one is out.', toggle('llama_auto_update')));
      body.appendChild(l);
      body.appendChild(note('You choose the engine for each model, llama.cpp or Strata, under Settings, Model.'));
    },
    function tools(body) {
      body.appendChild(title('What may the model do?', 'Step 4 of 8. These become the starting choices for every new chat.'));
      var l = list();
      l.appendChild(row('Run terminal commands', 'Commands the model writes, run on this computer.', toggle('commands')));
      l.appendChild(row('Run them in a sandbox', 'The command sees only the work folder, with no network.', toggle('sandbox')));
      l.appendChild(row('Change and make files', 'Edit files in the work folder.', toggle('files')));
      l.appendChild(row('Search the web', 'Read pages from the internet. Never touches your files.', toggle('search')));
      l.appendChild(row('Use a browser', 'Open pages and click through them, shown in the side bar.', toggle('browser_use')));
      l.appendChild(row('Subchats', 'Hand long reading jobs to a helper chat.', toggle('subchats')));
      l.appendChild(row('Offer files and next steps', 'Download blocks and suggestion buttons under an answer.', toggle('offer')));
      body.appendChild(l);
      body.appendChild(note('<b>Computer use</b>, controlling the mouse and keyboard, is not offered here. Turn it on from the Tools menu when you want it.'));
    },
    function display(body) {
      body.appendChild(title('How should the work be shown?', 'Step 5 of 8. You can change this later in Settings.'));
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
      body.appendChild(title('A chat that runs long', 'Step 6 of 8. Summaries cost the model a little of its room.'));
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
      body.appendChild(title('Choose the look', 'Step 7 of 8. Light, dark, or one of eight more.'));
      var swatches = el('div', 'wz-swatches');
      THEMES.forEach(function (t) {
        var b = el('button', 'wz-sw' + (W.s.theme === t[0] ? ' on' : ''));
        b.type = 'button'; b.title = t[1]; b.style.background = t[2];
        b.addEventListener('click', function () { W.s.theme = t[0]; chooseTheme(t[0]); if (window.fallTones) { fallTones(); } draw(); });
        swatches.appendChild(b);
      });
      var themeRow = el('div', 'wz-row');
      themeRow.style.borderBottom = '0'; themeRow.style.borderTop = '0'; themeRow.style.paddingTop = '0';
      themeRow.appendChild(el('span', '', '<b>Theme</b>'));
      themeRow.appendChild(swatches);
      body.appendChild(themeRow);
      var l = list();
      l.appendChild(row('Pixel-art look', 'The theme drawn with square pixels instead of smooth edges.', toggle('theme_pixel', function (on) { showPixelArt(on); })));
      l.appendChild(row('Soft gradient and grid behind the chat', 'A faint grid on a gradient instead of a solid colour.', toggle('grid')));
      l.appendChild(row('Falling leaves while the model writes', 'Autumn leaves drift behind the chat, as they do here.', toggle('leaves')));
      l.appendChild(row('Width of the chat', 'How wide the text column is.', range('width', 780, 1600, 20, function (v) { return v + ' px'; })));
      body.appendChild(l);
    },
    function share(body) {
      body.appendChild(title('Use it from other devices?', 'Step 8 of 8. Off keeps everything on this computer.'));
      var cards = el('div', 'wz-cards');
      var redraw = function () { W.s.share = W.s.share === true; draw(); };
      var off = card('share', false, '<b>Only this computer</b><small>Nothing is reachable from the network. The safest choice.</small>', redraw);
      var on = card('share', true, '<b>Share on my network</b><small>Open the chat in a browser on a phone or another computer on your network.</small>', redraw);
      cards.appendChild(off); cards.appendChild(on);
      body.appendChild(cards);
      var l = list();
      l.appendChild(row('Port', 'Used only when sharing is on.', numberWithUnit('port', 1, 65535, '')));
      body.appendChild(l);
      body.appendChild(note('<b>Sharing has no password.</b> Anyone on your network could use the chat, so turn it on only on a network you trust.'));
    },
    function ready(body) {
      body.appendChild(title('You are ready', 'Here is what will be set. You can change all of it later in Settings.'));
      var s = W.s;
      var chips = [['Engine updates', s.llama_auto_update ? 'on' : 'off'], ['Context', CONTEXTS.filter(function (c) { return c[0] === s.ctx; }).map(function (c) { return c[1]; })[0] || s.ctx],
        ['Commands', s.commands ? (s.sandbox ? 'sandboxed' : 'not sandboxed') : 'off'], ['Files', s.files ? 'on' : 'off'], ['Web search', s.search ? 'on' : 'off'], ['Browser', s.browser_use ? 'on' : 'off'],
        ['Work shown', s.display === 'corporate' ? 'Corporate' : 'Plain'], ['Summaries', s.summary ? (s.compact_by === 'tokens' ? s.compact_reserve + ' tokens left' : 'at ' + s.compact_percent + '%') : 'off'],
        ['Theme', THEMES.filter(function (t) { return t[0] === s.theme; })[0][1] + (s.theme_pixel ? ', pixel art' : '')], ['Leaves', s.leaves ? 'on' : 'off'],
        ['Sharing', s.share ? 'port ' + s.port : 'this computer only']];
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

  function title(text, sub) {
    var box = el('div');
    box.appendChild(el('h1', '', text));
    box.appendChild(el('div', 'wz-sub', sub));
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
      var more = fallFrame(sky, !!(W && W.s.leaves), Math.max(1 / 240, Math.min(0.05, gone)));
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
    cfg.chat_background = s.leaves ? 'leaves' : 'none';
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
    [['commands', s.commands], ['files', s.files], ['browser_use', s.browser_use], ['subchats', s.subchats], ['hand_out', s.offer], ['suggest', s.offer]]
      .forEach(function (one) { sent.push(['/api/tool_switch', { part: one[0], on: !!one[1] }]); });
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
    if (root) { return; }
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

  window.autumnWelcome = { show: show, hide: hide };
})();
